//! Turning the text read off the chat window into chat messages: which
//! visual lines belong to one message, who wrote it, in which channel, and
//! whether it was already seen in an earlier capture.
//!
//! Chat lines look like this in the Simplified Chinese client (from the
//! game's GlobalStrings; the name is a link shown in brackets):
//!   03:45 [小队] [Bob]：need a tank        party, with a timestamp
//!   [2. 交易 - 暴风城] [Bob]：WTS stuff     a numbered channel
//!   [Bob]说：hello / [Bob]喊道：… / [Bob]悄悄地说：…
//!   发送给[Bob]：…                           the player's own whisper
//! and in the English client: "[Party] [Bob]: …", "[Bob] says: …", "To [Bob]: …".

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::glossary::is_cjk;

/// A piece of text found in a capture, in coordinates from 0 to 1 with the
/// origin at the top left of the region.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OcrLine {
    pub text: String,
    pub confidence: f32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Message {
    pub time: Option<String>,
    pub channel: Option<String>,
    pub author: Option<String>,
    pub body: String,
    /// Sent by the player: their own whisper.
    pub outgoing: bool,
}

impl Message {
    /// The line as the AI sees it.
    pub fn display(&self) -> String {
        let mut line = String::new();
        if let Some(channel) = &self.channel {
            line.push_str(&format!("[{channel}] "));
        }
        if let Some(author) = &self.author {
            line.push_str(&format!("[{author}]: "));
        }
        line.push_str(&self.body);
        line
    }
}

/// Pieces whose vertical middles are this close (in line heights) are on
/// the same line.
const SAME_LINE: f64 = 0.5;
const MIN_CONFIDENCE: f32 = 0.3;

/// Joins pieces on the same visual line, top to bottom.
pub fn visual_lines(pieces: &[OcrLine]) -> Vec<String> {
    let mut pieces: Vec<&OcrLine> = pieces
        .iter()
        .filter(|p| p.confidence >= MIN_CONFIDENCE && !p.text.trim().is_empty())
        .collect();
    pieces.sort_by(|a, b| (a.y + a.height / 2.0).total_cmp(&(b.y + b.height / 2.0)));
    let mut lines: Vec<Vec<&OcrLine>> = Vec::new();
    for piece in pieces {
        let middle = piece.y + piece.height / 2.0;
        let joined = lines.last_mut().filter(|line| {
            let last = line[line.len() - 1];
            let last_middle = last.y + last.height / 2.0;
            (middle - last_middle).abs() < SAME_LINE * last.height.min(piece.height)
        });
        match joined {
            Some(line) => line.push(piece),
            None => lines.push(vec![piece]),
        }
    }
    lines
        .into_iter()
        .map(|mut line| {
            line.sort_by(|a, b| a.x.total_cmp(&b.x));
            line.iter().map(|p| p.text.trim()).collect::<Vec<_>>().join(" ")
        })
        .collect()
}

/// Text recognition sometimes reads the Chinese brackets and colon as other
/// characters.
fn normalize(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '【' | '〔' | '［' => '[',
            '】' | '〕' | '］' => ']',
            '：' => ':',
            '\u{a0}' => ' ',
            _ => c,
        })
        .collect()
}

/// "03:45", "3:45:12 PM", "[15:45]" at the start: the timestamp and the rest.
fn split_time(text: &str) -> (Option<String>, &str) {
    let s = text.trim_start();
    let (inner, bracketed) = match s.strip_prefix('[') {
        Some(rest) => (rest, true),
        None => (s, false),
    };
    let bytes = inner.as_bytes();
    let digits = |from: usize| bytes[from..].iter().take_while(|b| b.is_ascii_digit()).count();
    let hour = digits(0);
    if !(1..=2).contains(&hour) || bytes.get(hour) != Some(&b':') {
        return (None, text);
    }
    let mut end = hour + 1;
    if digits(end) != 2 {
        return (None, text);
    }
    end += 2;
    if bytes.get(end) == Some(&b':') && digits(end + 1) == 2 {
        end += 3;
    }
    let after = &inner[end..];
    let trimmed = after.trim_start();
    let mut rest = after;
    if trimmed.get(..2).is_some_and(|m| m.eq_ignore_ascii_case("AM") || m.eq_ignore_ascii_case("PM")) {
        let next = trimmed[2..].chars().next();
        if next.is_none_or(|c| !c.is_alphanumeric()) {
            end += after.len() - trimmed.len() + 2;
            rest = &inner[end..];
        }
    }
    let time = inner[..end].trim().to_string();
    if bracketed {
        match rest.trim_start().strip_prefix(']') {
            Some(after) => rest = after,
            None => return (None, text),
        }
    }
    // A timestamp is followed by a space; "3:45pm" glued to text is not one.
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('[') {
        return (None, text);
    }
    (Some(time), rest.trim_start())
}

const CHANNELS: &[&str] = &[
    "小队", "队长", "团队", "团队领袖", "团队通知", "公会", "官员", "副本", "副本向导",
    "Party", "Party Leader", "Raid", "Raid Leader", "Raid Warning", "Guild", "Officer", "Instance", "Instance Leader",
];

fn is_channel(inside: &str) -> bool {
    let inside = inside.trim();
    if CHANNELS.iter().any(|c| c.eq_ignore_ascii_case(inside)) {
        return true;
    }
    // "2. 交易 - 暴风城", "1. General - Elwynn Forest"
    let digits = inside.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && inside[digits..].trim_start().starts_with('.')
}

/// "<离开>", "<AFK>" before a name.
fn strip_flag(text: &str) -> &str {
    let t = text.trim_start();
    if let Some(rest) = t.strip_prefix('<') {
        if let Some(end) = rest.find('>') {
            if end <= 12 {
                return rest[end + 1..].trim_start();
            }
        }
    }
    t
}

const SPEECH: &[&str] = &["悄悄地说", "喊道", "说", " whispers", " says", " yells"];

/// What follows a name before the colon.
fn strip_speech(text: &str) -> &str {
    let t = text.trim_start();
    for verb in SPEECH {
        let verb = verb.trim_start();
        if let Some(rest) = t.strip_prefix(verb) {
            return rest;
        }
    }
    t
}

fn is_name(name: &str) -> bool {
    let count = name.chars().count();
    (2..=40).contains(&count) && !name.chars().any(|c| c == ':' || c == '[' || c == ']')
}

/// The author at the start of text and the message after the colon.
fn split_author(text: &str) -> Option<(String, bool, &str)> {
    let mut t = strip_flag(text);
    let mut outgoing = false;
    for prefix in ["发送给", "To "] {
        if let Some(rest) = t.strip_prefix(prefix) {
            t = rest.trim_start();
            outgoing = true;
        }
    }
    if let Some(rest) = t.strip_prefix('[') {
        let end = rest.find(']')?;
        let name = rest[..end].trim();
        let after = strip_speech(&rest[end + 1..]);
        let body = after.trim_start().strip_prefix(':')?;
        return is_name(name).then(|| (name.to_string(), outgoing, body.trim()));
    }
    // Without brackets (the brackets were not read): a single word, then
    // the colon within a few characters.
    let colon = t.find(':')?;
    let head = &t[..colon];
    let name_end = head.find(|c: char| c.is_whitespace() || SPEECH.iter().any(|v| v.trim_start().starts_with(c))).unwrap_or(head.len());
    let name = &head[..name_end];
    let between = strip_speech(&head[name_end..]);
    if !between.trim().is_empty() || !is_name(name) || name.chars().any(is_cjk) && name.chars().count() > 12 {
        return None;
    }
    Some((name.to_string(), outgoing, t[colon + 1..].trim()))
}

/// One visual line read as the start of a message, if it is one.
fn parse_start(line: &str) -> Option<Message> {
    let text = normalize(line);
    let (time, mut rest) = split_time(&text);
    let mut channel = None;
    if let Some(inner) = rest.strip_prefix('[') {
        if let Some(end) = inner.find(']') {
            if is_channel(&inner[..end]) {
                channel = Some(inner[..end].trim().to_string());
                rest = inner[end + 1..].trim_start();
            }
        }
    }
    let author = split_author(rest);
    if time.is_none() && channel.is_none() && author.is_none() {
        return None;
    }
    let (author, outgoing, body) = match author {
        Some((name, outgoing, body)) => (Some(name), outgoing, body.to_string()),
        None => (None, false, rest.trim().to_string()),
    };
    Some(Message { time, channel, author, body, outgoing })
}

/// The messages in a capture, oldest first. A message's wrapped lines are
/// joined to it; lines at the top that continue a message whose start has
/// scrolled away are dropped.
pub fn messages(lines: &[String]) -> Vec<Message> {
    let starts: Vec<Option<Message>> = lines.iter().map(|l| parse_start(l)).collect();
    if starts.iter().all(Option::is_none) {
        // Nothing looks like a chat line (no timestamps, no names): each
        // line is taken on its own.
        return lines
            .iter()
            .filter(|l| !l.trim().is_empty())
            .map(|l| Message { body: normalize(l).trim().to_string(), ..Message::default() })
            .collect();
    }
    let mut out: Vec<Message> = Vec::new();
    for (line, start) in lines.iter().zip(starts) {
        match start {
            Some(message) => out.push(message),
            None => {
                if let Some(last) = out.last_mut() {
                    let more = normalize(line);
                    let more = more.trim();
                    if !more.is_empty() {
                        if !last.body.is_empty() {
                            last.body.push(' ');
                        }
                        last.body.push_str(more);
                    }
                }
            }
        }
    }
    out
}

/// Whether a message is worth translating: written by someone else, mostly
/// in a Latin alphabet.
pub fn wants_translation(message: &Message, own_names: &[String]) -> bool {
    if message.outgoing {
        return false;
    }
    if let Some(author) = &message.author {
        let base = author.split('-').next().unwrap_or(author);
        if own_names.iter().any(|n| n.eq_ignore_ascii_case(author) || n.eq_ignore_ascii_case(base)) {
            return false;
        }
    }
    let letters = message.body.chars().filter(|c| c.is_alphabetic() && !is_cjk(*c)).count();
    let chinese = message.body.chars().filter(|c| is_cjk(*c) && c.is_alphabetic()).count();
    letters >= 2 && letters > chinese
}

/// What is compared to tell messages apart: letters and digits only, in
/// lower case, since text recognition varies in spaces and punctuation.
fn fingerprint(text: &str) -> Vec<char> {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Similarity from 0 to 1, from the edit distance.
fn similarity(a: &[char], b: &[char]) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let longest = a.len().max(b.len());
    if a.len().abs_diff(b.len()) * 5 > longest {
        return 0.0;
    }
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        current[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            current[j + 1] = (previous[j] + cost).min(previous[j + 1] + 1).min(current[j] + 1);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    1.0 - previous[b.len()] as f64 / longest as f64
}

struct Seen {
    time: Option<String>,
    author: Vec<char>,
    body: Vec<char>,
    at: Instant,
}

/// Messages seen recently, so a message is translated once although it
/// stays in the chat window for many captures.
pub struct Recent {
    seen: VecDeque<Seen>,
    keep: Duration,
    most: usize,
}

impl Default for Recent {
    fn default() -> Self {
        Recent { seen: VecDeque::new(), keep: Duration::from_secs(20 * 60), most: 600 }
    }
}

impl Recent {
    /// True the first time a message is seen. The same timestamp and author
    /// with nearly the same text counts as the same message, since text
    /// recognition can read a line slightly differently each time.
    pub fn first_time(&mut self, message: &Message) -> bool {
        self.first_time_at(message, Instant::now())
    }

    fn first_time_at(&mut self, message: &Message, now: Instant) -> bool {
        while let Some(old) = self.seen.front() {
            if now.duration_since(old.at) > self.keep || self.seen.len() > self.most {
                self.seen.pop_front();
            } else {
                break;
            }
        }
        let author = fingerprint(message.author.as_deref().unwrap_or(""));
        let body = fingerprint(&message.body);
        let known = self
            .seen
            .iter()
            .any(|s| s.time == message.time && s.author == author && similarity(&s.body, &body) >= 0.85);
        if known {
            return false;
        }
        self.seen.push_back(Seen { time: message.time.clone(), author, body, at: now });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn chinese_client_lines() {
        let found = messages(&lines(
            "03:45 [小队] [Bob]：need a tank for\nUBRS asap\n[2. 交易 - 暴风城] [Ann-Realm]：WTS [Black Lotus]\n[Cid]说：hello there\n发送给[Bob]：ok\n<离开>[Dee]悄悄地说：u there?",
        ));
        assert_eq!(found.len(), 5, "{found:?}");
        assert_eq!(found[0].time.as_deref(), Some("03:45"));
        assert_eq!(found[0].channel.as_deref(), Some("小队"));
        assert_eq!(found[0].author.as_deref(), Some("Bob"));
        assert_eq!(found[0].body, "need a tank for UBRS asap");
        assert_eq!(found[1].channel.as_deref(), Some("2. 交易 - 暴风城"));
        assert_eq!(found[1].author.as_deref(), Some("Ann-Realm"));
        assert_eq!(found[2].author.as_deref(), Some("Cid"));
        assert_eq!(found[2].body, "hello there");
        assert!(found[3].outgoing);
        assert_eq!(found[4].author.as_deref(), Some("Dee"));
        assert_eq!(found[4].body, "u there?");
    }

    #[test]
    fn english_client_lines() {
        let found = messages(&lines("[3:45:12 PM] [Raid Leader] [Bob]: pull in 5\n[Cid] says: hi\nTo [Bob]: ok"));
        assert_eq!(found.len(), 3, "{found:?}");
        assert_eq!(found[0].time.as_deref(), Some("3:45:12 PM"));
        assert_eq!(found[0].channel.as_deref(), Some("Raid Leader"));
        assert_eq!(found[0].body, "pull in 5");
        assert_eq!(found[1].author.as_deref(), Some("Cid"));
        assert!(found[2].outgoing);
    }

    #[test]
    fn brackets_and_colons_misread() {
        let found = messages(&lines("【小队】 Bob： lf healer"));
        assert_eq!(found[0].channel.as_deref(), Some("小队"));
        assert_eq!(found[0].author.as_deref(), Some("Bob"));
        assert_eq!(found[0].body, "lf healer");
    }

    #[test]
    fn continuation_at_top_is_dropped() {
        let found = messages(&lines("of the old message\n03:46 [公会] [Bob]：new one"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].body, "new one");
    }

    #[test]
    fn plain_text_is_taken_line_by_line() {
        let found = messages(&lines("hello there\ngeneral kenobi"));
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].body, "general kenobi");
    }

    #[test]
    fn what_gets_translated() {
        let own = vec!["Bob".to_string()];
        let msg = |author: &str, body: &str| Message { author: Some(author.into()), body: body.into(), ..Message::default() };
        assert!(wants_translation(&msg("Ann", "LF1M UBRS"), &own));
        assert!(!wants_translation(&msg("Bob", "LF1M UBRS"), &own));
        assert!(!wants_translation(&msg("Bob-Realm", "LF1M UBRS"), &own));
        assert!(!wants_translation(&msg("Ann", "黑上缺坦"), &own));
        assert!(!wants_translation(&msg("Ann", "123"), &own));
        assert!(wants_translation(&msg("Ann", "¿alguien para RFC?"), &own));
    }

    #[test]
    fn timestamps() {
        assert_eq!(split_time("03:45 hi"), (Some("03:45".into()), "hi"));
        assert_eq!(split_time("[15:45:01] hi"), (Some("15:45:01".into()), "hi"));
        assert_eq!(split_time("3:45 PM [Party]"), (Some("3:45 PM".into()), "[Party]"));
        assert_eq!(split_time("3:45pmish"), (None, "3:45pmish"));
        assert_eq!(split_time("345 hi"), (None, "345 hi"));
    }

    #[test]
    fn same_line_pieces_are_joined() {
        let piece = |text: &str, x: f64, y: f64| OcrLine { text: text.into(), confidence: 0.9, x, y, width: 0.2, height: 0.05 };
        let joined = visual_lines(&[piece("world", 0.5, 0.101), piece("second", 0.0, 0.3), piece("hello", 0.0, 0.1)]);
        assert_eq!(joined, vec!["hello world".to_string(), "second".to_string()]);
    }

    #[test]
    fn recent_messages() {
        let mut recent = Recent::default();
        let a = Message { time: Some("03:45".into()), author: Some("Bob".into()), body: "need a tank for UBRS".into(), ..Message::default() };
        let misread = Message { body: "need a tank f0r UBRS".into(), ..a.clone() };
        let later = Message { time: Some("03:47".into()), ..a.clone() };
        assert!(recent.first_time(&a));
        assert!(!recent.first_time(&a));
        assert!(!recent.first_time(&misread));
        assert!(recent.first_time(&later));
        let now = Instant::now();
        assert!(recent.first_time_at(&Message { body: "x y z".into(), ..Message::default() }, now));
        assert!(recent.first_time_at(&Message { body: "x y z".into(), ..Message::default() }, now + Duration::from_secs(21 * 60)));
    }

    #[test]
    fn similarity_values() {
        let s = |a: &str, b: &str| similarity(&fingerprint(a), &fingerprint(b));
        assert_eq!(s("abc", "abc"), 1.0);
        assert!(s("need a tank", "need a tonk") > 0.85);
        assert!(s("LF1M UBRS need tank", "LF2M UBRS need tank") > 0.85);
        assert_eq!(s("short", "a much longer text"), 0.0);
    }
}
