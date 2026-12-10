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

#[cfg(test)]
pub fn visual_lines(pieces: &[OcrLine]) -> Vec<String> {
    rows(pieces).into_iter().map(|(text, _)| text).collect()
}

/// Joins pieces on the same visual line, top to bottom, with where the line
/// begins.
fn rows(pieces: &[OcrLine]) -> Vec<(String, f64)> {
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
            (line.iter().map(|p| p.text.trim()).collect::<Vec<_>>().join(" "), line[0].x)
        })
        .collect()
}

/// Text recognition sometimes reads the Chinese brackets and colon as other
/// characters.
fn normalize(text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| match c {
            '【' | '〔' | '［' => '[',
            '】' | '〕' | '］' => ']',
            '：' => ':',
            '\u{a0}' => ' ',
            _ => c,
        })
        .collect();
    let mut text = text.replace("讠兑", "说");
    if !text.contains(':') {
        for dot in ["说·", "说．", "说•"] {
            text = text.replacen(dot, "说:", 1);
        }
    }
    text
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

/// The channel, author and message of a line whose brackets were misread:
/// in the game's font "Monti]:" is often read as "Montil:".
fn split_misread(text: &str) -> Option<(Option<String>, String, bool, &str)> {
    const BRACKET: [char; 8] = ['l', 'I', '1', '|', 'J', 'j', ')', '!'];
    let colon = text.find(':')?;
    let head = &text[..colon];
    if head.chars().count() > 70 {
        return None;
    }
    let open = head.rfind('[')?;
    let prefix = head[..open].trim();
    let outgoing = prefix == "发送给" || prefix == "To";
    if !prefix.is_empty() && !outgoing && !prefix.starts_with(['[', '<']) {
        return None;
    }
    let inside = &head[open + 1..];
    let name = match inside.find(']') {
        Some(end) if inside[end + 1..].chars().count() <= 6 => &inside[..end],
        Some(_) => return None,
        None => {
            // "Montil" or "Montil说": the name ends where Chinese begins.
            let end = match inside.chars().next() {
                Some(c) if !is_cjk(c) => inside.find(is_cjk).unwrap_or(inside.len()),
                _ => inside.len(),
            };
            let mut name = inside[..end].trim_end();
            for verb in [" whispers", " says", " yells"] {
                name = name.strip_suffix(verb).unwrap_or(name).trim_end();
            }
            name.strip_suffix(BRACKET).unwrap_or(name)
        }
    };
    let name = name.trim();
    if !is_name(name) || !name.chars().any(char::is_alphabetic) {
        return None;
    }
    let channel = prefix.strip_prefix('[').map(|c| c.trim_end_matches(']').trim_end_matches(BRACKET).trim().to_string());
    Some((channel, name.to_string(), outgoing, text[colon + 1..].trim_start_matches(':').trim()))
}

/// One visual line read as the start of a message, if it is one.
fn parse_start(line: &str) -> Option<Message> {
    let text = normalize(line);
    let (time, mut rest) = split_time(&text);
    let mut channel = None;
    if let Some(inner) = rest.strip_prefix('[') {
        if let Some(end) = inner.find(']') {
            // Brackets before the author are a channel, even misread.
            let after = inner[end + 1..].trim_start();
            if is_channel(&inner[..end]) || after.starts_with('[') && split_author(after).is_some() {
                channel = Some(inner[..end].trim().to_string());
                rest = inner[end + 1..].trim_start();
            }
        }
    }
    let mut author = split_author(rest);
    if author.is_none() {
        if let Some((misread, name, outgoing, body)) = split_misread(rest) {
            channel = channel.or(misread);
            author = Some((name, outgoing, body));
        }
    }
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
pub fn read_messages(pieces: &[OcrLine]) -> Vec<Message> {
    let (lines, lefts): (Vec<String>, Vec<f64>) = rows(pieces).into_iter().unzip();
    group(&lines, Some(&lefts))
}

#[cfg(test)]
pub fn messages(lines: &[String]) -> Vec<Message> {
    group(lines, None)
}

/// The game indents wrapped lines. With `lefts`, where each line begins, a
/// line that is not indented is never joined to the message above it.
fn group(lines: &[String], lefts: Option<&[f64]>) -> Vec<Message> {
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
    // Where messages begin: the middle one of the lines that are starts.
    let margin = lefts.map(|lefts| {
        let mut at: Vec<f64> = lefts.iter().zip(&starts).filter(|(_, s)| s.is_some()).map(|(x, _)| *x).collect();
        at.sort_by(f64::total_cmp);
        at[at.len() / 2]
    });
    let mut out: Vec<Message> = Vec::new();
    for (i, (line, start)) in lines.iter().zip(starts).enumerate() {
        let indented = match (lefts, margin) {
            (Some(lefts), Some(margin)) => lefts[i] > margin + 0.008,
            _ => true,
        };
        match start {
            Some(message) => out.push(message),
            // A system message ("你拾取了4银币").
            None if !indented => out.push(Message { body: normalize(line).trim().to_string(), ..Message::default() }),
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
        // Loot ("你获得了战利品：") and NPCs; players' names are not Chinese.
        if is_own(author, own_names) || message.channel.is_none() && author.chars().any(is_cjk) {
            return false;
        }
    }
    // Neither said by anyone nor in a channel: loot, system messages, or the
    // game world behind the chat misread as text.
    let someone = message.author.as_ref().is_some_and(|a| a.chars().any(char::is_alphabetic));
    if !someone && message.channel.is_none() {
        return false;
    }
    let letters = message.body.chars().filter(|c| c.is_alphabetic() && !is_cjk(*c)).count();
    letters >= 2 && !is_chinese(spoken(message))
}

/// Whether a name read off the screen is one of the player's.
fn is_own(author: &str, own_names: &[String]) -> bool {
    let bare = |name: &str| fingerprint(name.split('-').next().unwrap_or(name));
    let author = bare(author);
    own_names.iter().any(|n| similarity(&bare(n), &author) >= 0.85)
}

/// What was said: without the channel and name, should they be left in the
/// body because they were misread.
fn spoken(message: &Message) -> &str {
    match message.body.split_once(':') {
        Some((_, after)) if message.author.is_none() => after,
        _ => &message.body,
    }
}

/// Whether what was said has any Chinese in it. Three things do not count:
/// the notes the addon adds to English, like "UBRS(黑上)"; links, which the
/// game shows in Chinese whoever sent them; and strokes that l, I and | are
/// misread as.
fn is_chinese(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let rest = &chars[i..];
        let skip = match chars[i] {
            '[' => rest.iter().position(|c| *c == ']'),
            '(' | '（' => {
                let mut depth = 0;
                let end = rest.iter().position(|c| {
                    match c {
                        '(' | '（' => depth += 1,
                        ')' | '）' => depth -= 1,
                        _ => {}
                    }
                    depth == 0
                });
                // Its end was not read: up to the next space.
                end.or_else(|| rest.iter().position(|c| c.is_whitespace())).or(Some(rest.len() - 1))
            }
            _ => None,
        };
        if let Some(skip) = skip {
            i += skip + 1;
            continue;
        }
        if is_cjk(chars[i]) && chars[i].is_alphabetic() && !"丨亅丿刂".contains(chars[i]) {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether a message is another player's Chinese, shown as it is. A Chinese
/// name outside a channel is an NPC, or a system message with a colon.
pub fn shown_as_is(message: &Message, own_names: &[String]) -> bool {
    let Some(author) = &message.author else { return false };
    let own = is_own(author, own_names);
    let player = message.channel.is_some() || !author.chars().any(is_cjk);
    !message.outgoing && !own && player && author.chars().any(char::is_alphabetic) && is_chinese(spoken(message))
}

/// What is compared to tell messages apart: letters and digits only, in
/// lower case, with those that text recognition mixes up made the same. The
/// Chinese notes the addon adds are left out; they are read unreliably.
fn fingerprint(text: &str) -> Vec<char> {
    let chinese = is_chinese(text);
    text.chars()
        .filter(|c| c.is_alphanumeric() && (chinese || !is_cjk(*c)))
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'l' | '1' | 'j' => 'i',
            '0' => 'o',
            '5' => 's',
            _ => c,
        })
        .collect()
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
    author: Vec<char>,
    body: Vec<char>,
    at: Instant,
}

impl Seen {
    fn new(message: &Message, at: Instant) -> Seen {
        let author = message.author.as_deref().unwrap_or("");
        let name = author.split('-').next().unwrap_or(author);
        Seen { author: fingerprint(name), body: fingerprint(&message.body), at }
    }

    /// The same message, give or take misread letters, or with its end not
    /// read (or the line after it read as part of it).
    fn same(&self, other: &Seen) -> bool {
        const LONG: usize = 12;
        let one_unknown = self.author.is_empty() || other.author.is_empty();
        if !one_unknown && similarity(&self.author, &other.author) < 0.6 {
            return false;
        }
        if similarity(&self.body, &other.body) >= 0.75 {
            return true;
        }
        let shorter = self.body.len().min(other.body.len());
        shorter >= LONG && similarity(&self.body[..shorter], &other.body[..shorter]) >= 0.8
    }
}

/// Finds the new messages of one region, so that each is translated once
/// although it stays in the chat window, and is read slightly differently
/// each time.
#[derive(Default)]
pub struct Tracker {
    seen: Vec<Seen>,
    /// New in the last capture; it counts once the next one has it too.
    pending: Vec<Seen>,
    last: Vec<Message>,
}

impl Tracker {
    const KEEP: Duration = Duration::from_secs(10 * 60);
    const MOST: usize = 400;

    /// The messages in a new capture, oldest first; returns the new ones.
    pub fn update(&mut self, frame: Vec<Message>) -> Vec<Message> {
        self.update_at(frame, Instant::now())
    }

    /// Whether a line seen once waits for the next capture to count.
    pub fn is_waiting(&self) -> bool {
        !self.pending.is_empty()
    }

    /// The capture looks the same as the last one.
    pub fn unchanged(&mut self) -> Vec<Message> {
        let last = std::mem::take(&mut self.last);
        self.update(last)
    }

    fn known(&mut self, message: &Seen) -> bool {
        match self.seen.iter_mut().find(|s| s.same(message)) {
            Some(seen) => {
                seen.at = message.at;
                true
            }
            None => false,
        }
    }

    fn update_at(&mut self, frame: Vec<Message>, now: Instant) -> Vec<Message> {
        self.seen.retain(|s| now.duration_since(s.at) <= Self::KEEP);
        if self.seen.len() > Self::MOST {
            let extra = self.seen.len() - Self::MOST;
            self.seen.drain(..extra);
        }
        let keys: Vec<Seen> = frame.iter().map(|m| Seen::new(m, now)).collect();
        // Chat only grows at the bottom: what is above a known message is
        // not new, but misread, or scrolled back to.
        let mut anchor = 0;
        for (i, key) in keys.iter().enumerate() {
            if self.known(key) {
                anchor = i;
            }
        }
        let was_pending = std::mem::take(&mut self.pending);
        let mut new = Vec::new();
        for (i, (key, message)) in keys.into_iter().zip(&frame).enumerate() {
            if key.body.is_empty() || self.known(&key) {
                continue;
            }
            if was_pending.iter().any(|p| p.same(&key)) {
                new.push(message.clone());
                self.seen.push(key);
            } else if i < anchor {
                self.seen.push(key);
            } else {
                self.pending.push(key);
            }
        }
        self.last = frame;
        new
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

    /// As read off a real chat window.
    #[test]
    fn a_real_chat_window() {
        let text = [
            (0.076, "[公会] [Tamari Kestrelol: ok那我小号牧"),
            (0.098, "师了我本来"),
            (0.076, "Dana 引ack下纟戋了 0"),
            (0.077, "[Dana Blackl上线了 。"),
            (0.076, "你获得了战利品： [巨型蚌壳](Big-mouth"),
            (0.097, "Clam)"),
            (0.076, "你拾取了4银币， 8铜币"),
            (0.076, "[Galdren Moredaciousl讠兑： test test one to"),
            (0.096, "three test test"),
            (0.076, "[Galdren MoredaciousI讠兑· another test"),
            (0.076, "你拾取了4银币， 93铜币"),
            (0.076, "[公会I [Greyhand Montil: 10 to 100 please"),
            (0.077, "[厶 ] [Erwin Ares]: 我连续2周10G了"),
        ];
        let pieces: Vec<OcrLine> = text
            .iter()
            .enumerate()
            .map(|(i, (x, t))| OcrLine { text: t.to_string(), confidence: 1.0, x: *x, y: i as f64 * 0.05, width: 0.8, height: 0.04 })
            .collect();
        let found = read_messages(&pieces);
        let english: Vec<(&str, &str)> = found
            .iter()
            .filter(|m| wants_translation(m, &[]))
            .map(|m| (m.author.as_deref().unwrap_or(""), m.body.as_str()))
            .collect();
        assert_eq!(
            english,
            [
                ("Galdren Moredacious", "test test one to three test test"),
                ("Galdren Moredacious", "another test"),
                ("Greyhand Monti", "10 to 100 please"),
            ],
            "{found:?}"
        );
        let chinese: Vec<&str> = found.iter().filter(|m| shown_as_is(m, &[])).filter_map(|m| m.author.as_deref()).collect();
        assert_eq!(chinese, ["Tamari Kestrelo", "Erwin Ares"]);
        let own = ["Galdren Moredacious".to_string()];
        assert_eq!(found.iter().filter(|m| wants_translation(m, &own)).count(), 1);
    }

    #[test]
    fn chinese_is_shown_as_it_is() {
        for body in ["有人组队吗", "来个T打UBRS", "黑上 LF 治疗", "好", "need a tank for UBRS asap please 谢谢"] {
            let m = said("Ann", body);
            assert!(shown_as_is(&m, &[]) && !wants_translation(&m, &[]), "{body}");
            assert!(!shown_as_is(&m, &["Ann".to_string()]));
        }
        for body in ["LF1M(缺1人) UBRS(黑上) need heals(治疗)", "can you heal LFIM（缺1人 UBRS(黑上）", "hello", "WTS [黑莲花] 50g", "go EPL(东瘟疫之地（血色团队）) now", "on 丨level丨 60"] {
            let m = said("Ann", body);
            assert!(!shown_as_is(&m, &[]) && wants_translation(&m, &[]), "{body}");
        }
        // Prefixes do not count, even misread ones.
        for line in ["03:45 [小队] [Bob]：hello all", "[2. 交易 - 暴风城] [Bob]：hello all", "[Bob]悄悄地说：hello all", "[公会] Bob：hello all", "03:45 [小队 Bob x：hello all"] {
            let found = messages(&lines(line));
            assert!(!is_chinese(spoken(&found[0])), "{found:?}");
        }
        assert!(!shown_as_is(&said("你获得了物品", "亚麻布"), &[]));
        // And once.
        let mut t = Tracker::default();
        let (a, b) = (said("Ann", "有人组队吗"), said("Ann", "打黑上的来"));
        t.update(vec![a.clone(), b.clone()]);
        assert_eq!(t.unchanged(), vec![a, b]);
        assert!(t.unchanged().is_empty());
    }

    fn said(author: &str, body: &str) -> Message {
        Message { author: Some(author.into()), body: body.into(), ..Message::default() }
    }

    #[test]
    fn a_message_is_new_once() {
        let mut t = Tracker::default();
        let a = said("Bob", "need a tank for UBRS");
        // Only when read twice.
        assert!(!t.is_waiting());
        assert!(t.update(vec![a.clone()]).is_empty());
        assert!(t.is_waiting());
        assert_eq!(t.unchanged(), vec![a.clone()]);
        assert!(!t.is_waiting());
        assert!(t.unchanged().is_empty());
        // Misread, cut short, or with noise after it: still the same.
        for (author, body) in [
            ("B0b", "need a tank for IJBRS"),
            ("Bob", "need a tank for"),
            ("Bob", "need a tank for UBRS xq zv wrr pl"),
        ] {
            for _ in 0..3 {
                assert!(t.update(vec![said(author, body)]).is_empty(), "{body}");
            }
        }
        // The next message, in two captures.
        let b = said("Bob", "nvm found one");
        assert!(t.update(vec![a.clone(), b.clone()]).is_empty());
        assert_eq!(t.update(vec![a.clone(), b.clone()]), vec![b]);
    }

    #[test]
    fn noise_and_old_messages_are_not_new() {
        let mut t = Tracker::default();
        let (a, b) = (said("Bob", "need a tank for UBRS"), said("Ann", "wts black lotus"));
        t.update(vec![a.clone(), b.clone()]);
        assert_eq!(t.unchanged().len(), 2);
        // Text that differs at every reading.
        for noise in ["qwe rty", "zxc vbn mm", "pp lkj", "uuu ghty"] {
            assert!(t.update(vec![a.clone(), b.clone(), said("Xx", noise)]).is_empty());
        }
        // Scrolling back.
        for _ in 0..3 {
            assert!(t.update(vec![said("Cid", "an older message"), a.clone(), b.clone()]).is_empty());
        }
    }

    #[test]
    fn short_messages_by_long_names_differ() {
        let mut t = Tracker::default();
        let (a, b) = (said("Bobbylongname-Whitemane", "hi"), said("Bobbylongname-Whitemane", "ok"));
        t.update(vec![a.clone()]);
        t.unchanged();
        t.update(vec![a.clone(), b.clone()]);
        assert_eq!(t.unchanged(), vec![b]);
    }

    #[test]
    fn a_quiet_chat_stays_quiet() {
        let mut t = Tracker::default();
        let now = Instant::now();
        let a = said("Bob", "need a tank for UBRS");
        let mut new = 0;
        for minute in 0..60 {
            new += t.update_at(vec![a.clone()], now + Duration::from_secs(60 * minute)).len();
        }
        assert_eq!(new, 1);
    }

    #[test]
    fn loot_and_noise_are_not_chat() {
        let no_one = Message { time: Some("03:45".into()), body: "You receive loot".into(), ..Message::default() };
        assert!(!wants_translation(&no_one, &[]));
        assert!(!wants_translation(&said("03", "45 hello"), &[]));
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
