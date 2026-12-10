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

/// A colour: red, green, blue.
pub type Rgb = [u8; 3];

/// A piece of text found in a capture, in coordinates from 0 to 1 with the
/// origin at the top left of the region.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct OcrLine {
    pub text: String,
    pub confidence: f32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// The colour of each character of `text`, where it is known; empty
    /// when the reader does not say.
    #[serde(skip)]
    pub colors: Vec<Option<Rgb>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Message {
    pub time: Option<String>,
    pub channel: Option<String>,
    pub author: Option<String>,
    pub body: String,
    /// Sent by the player: their own whisper.
    pub outgoing: bool,
    /// As the game shows them, where they could be seen.
    #[serde(skip)]
    pub colors: Colors,
}

/// The colours of a message's parts in the game's chat window: a channel's,
/// a class's, an item's quality.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Colors {
    pub channel: Option<Rgb>,
    pub author: Option<Rgb>,
    /// Of each [link] in the message, in order.
    pub links: Vec<Option<Rgb>>,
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
    rows(pieces).into_iter().map(|row| row.text).collect()
}

/// A visual line: its text, where it begins, and the colour of each
/// character (empty when not known).
struct Row {
    text: String,
    left: f64,
    colors: Vec<Option<Rgb>>,
}

/// Joins pieces on the same visual line, top to bottom.
fn rows(pieces: &[OcrLine]) -> Vec<Row> {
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
            let mut text = String::new();
            let mut colors = Vec::new();
            let known = line.iter().all(|p| p.colors.len() == p.text.chars().count());
            for (i, piece) in line.iter().enumerate() {
                if i > 0 {
                    text.push(' ');
                    colors.push(None);
                }
                // Trimmed, as the text is.
                let skip = piece.text.chars().take_while(|c| c.is_whitespace()).count();
                let trimmed = piece.text.trim();
                text.push_str(trimmed);
                if known {
                    colors.extend(piece.colors.iter().skip(skip).take(trimmed.chars().count()).copied());
                }
            }
            Row { text, left: line[0].x, colors: if known { colors } else { Vec::new() } }
        })
        .collect()
}

/// Where `part` is in `line` at or after the character `from`: its first
/// character and the one after its last.
fn find_part(line: &str, part: &str, from: usize) -> Option<(usize, usize)> {
    if part.trim().is_empty() {
        return None;
    }
    let skip: usize = line.chars().take(from).map(char::len_utf8).sum();
    let at = skip + line.get(skip..)?.find(part)?;
    let start = line[..at].chars().count();
    Some((start, start + part.chars().count()))
}

/// The colour of the first character in a span that has one.
fn span_color(colors: &[Option<Rgb>], (start, end): (usize, usize)) -> Option<Rgb> {
    colors.get(start..end)?.iter().flatten().next().copied()
}

const OPEN: [char; 4] = ['[', '【', '〔', '［'];
const CLOSE: [char; 4] = [']', '】', '〕', '］'];

/// The colours of the [links] in a line, from the character `from` on: of
/// the first letter inside each bracket, or None where it has none, so
/// that the colours stay in order.
fn link_colors(line: &str, colors: &[Option<Rgb>], from: usize) -> Vec<Option<Rgb>> {
    if colors.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = line.chars().collect();
    let mut found = Vec::new();
    let mut i = from;
    while i < chars.len() {
        if OPEN.contains(&chars[i]) {
            let inside = (i + 1..chars.len()).take_while(|&j| !CLOSE.contains(&chars[j]));
            found.push(inside.clone().filter(|&j| chars[j].is_alphanumeric()).find_map(|j| colors.get(j).copied().flatten()));
            i = inside.last().unwrap_or(i) + 1;
        }
        i += 1;
    }
    found
}

/// The colours of a message's channel, author and links in its first line.
/// Links are looked for after the colon that follows the name, so the
/// brackets of the channel and the name are never taken for links.
fn start_colors(line: &str, colors: &[Option<Rgb>], message: &Message) -> Colors {
    if colors.is_empty() {
        return Colors::default();
    }
    let channel = message.channel.as_deref().and_then(|c| find_part(line, c, 0));
    let from = channel.map_or(0, |(_, end)| end);
    let author = message.author.as_deref().and_then(|a| find_part(line, a, from));
    let from = author.map_or(from, |(_, end)| end);
    let chars: Vec<char> = line.chars().collect();
    let body = (from..chars.len()).find(|&i| matches!(chars[i], ':' | '：')).map_or(from, |colon| colon + 1);
    Colors {
        channel: channel.and_then(|span| span_color(colors, span)),
        author: author.and_then(|span| span_color(colors, span)),
        links: link_colors(line, colors, body),
    }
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
    // "l]" or "i]" at the end of a name, taken for one character.
    for speech in ["说", "悄悄地说", "喊道", ":"] {
        text = text.replace(&format!("刂{speech}"), &format!("]{speech}"));
    }
    if !text.contains(':') {
        for dot in ["说·", "说．", "说•", "说'", "说’", "说,", "说，"] {
            // Only right after a name ("Bob]说，"), not in Chinese prose
            // ("老王说，走吧").
            let after_name = text.find(dot).filter(|&at| {
                text[..at].chars().next_back().is_some_and(|c| c == ']' || c.is_ascii_alphanumeric())
            });
            if let Some(at) = after_name {
                text.replace_range(at..at + dot.len(), "说:");
                break;
            }
        }
    }
    text
}

/// Whether a line has a player speaking in it ("[Bob]说：", "[Bob]喊道：").
fn has_speaker(line: &str) -> bool {
    let line = normalize(line);
    SPEECH.iter().map(|verb| verb.trim()).any(|verb| line.contains(&format!("]{verb}:")) || line.contains(&format!("] {verb}:")))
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

/// Past letters that are Chinese misread, between a name and what it says:
/// "tBtBiU说：" for "悄悄地说：".
fn past_misread(text: &str) -> &str {
    let t = text.trim_start();
    for verb in ["悄悄地说", "喊道", "说"] {
        if let Some(at) = t.find(verb) {
            let junk = &t[..at];
            let colon = t[at + verb.len()..].trim_start().starts_with(':');
            if colon && junk.chars().count() <= 8 && junk.chars().all(|c| c.is_ascii_alphanumeric()) {
                return &t[at..];
            }
        }
    }
    t
}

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
        let after = strip_speech(past_misread(&rest[end + 1..]));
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
    if !between.trim().is_empty() || !is_name(name) || is_npc(name) && name.chars().count() > 12 {
        return None;
    }
    Some((name.to_string(), outgoing, t[colon + 1..].trim()))
}

/// The channel, author and message of a line whose brackets were misread:
/// in the game's font "Monti Vale]:" is often read as "Monti Valel:". Only
/// a full name, first and last, as all players have in Forever: a single
/// word may be a link ("[Alchemy: Transmute: …]").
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
    // Guessed without its brackets: only a full name, as players in Forever
    // have (first and last). "Alchemy" in "[Alchemy: Transmute: …]" is not one.
    if !is_name(name) || !name.chars().any(char::is_alphabetic) || !name.contains(' ') {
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
            // The channel's "]" misread: "[2. 交易 - 英语 61 [Bob]：".
            let misread = inner[..end].find(" [").and_then(|open| {
                let read = inner[..open].trim_end();
                let name = without_misread_bracket(read);
                is_channel(name).then(|| (name.to_string(), &inner[open..]))
            });
            if let Some((name, after)) = misread {
                channel = Some(name);
                rest = after.trim_start();
            } else if is_channel(&inner[..end]) || after.starts_with('[') && split_author(after).is_some() {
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
    Some(Message { time, channel, author, body, outgoing, colors: Colors::default() })
}

/// The messages in a capture, oldest first. A message's wrapped lines are
/// joined to it; lines at the top that continue a message whose start has
/// scrolled away are dropped.
pub fn read_messages(pieces: &[OcrLine]) -> Vec<Message> {
    let rows = rows(pieces);
    let lines: Vec<String> = rows.iter().map(|r| r.text.clone()).collect();
    let lefts: Vec<f64> = rows.iter().map(|r| r.left).collect();
    let colors: Vec<Vec<Option<Rgb>>> = rows.into_iter().map(|r| r.colors).collect();
    group(&lines, Some(&lefts), Some(&colors))
}

#[cfg(test)]
pub fn messages(lines: &[String]) -> Vec<Message> {
    group(lines, None, None)
}

/// The colours of the classes' names in chat (RAID_CLASS_COLORS): druid,
/// hunter, mage, paladin, rogue, shaman, warlock, warrior. Priests' white
/// is left out: most chat text is white too.
const CLASS_COLORS: [Rgb; 8] = [
    [255, 125, 10],
    [171, 212, 115],
    [105, 204, 240],
    [245, 140, 186],
    [255, 245, 105],
    [0, 112, 222],
    [148, 130, 201],
    [199, 156, 110],
];

/// Colours read off a streamed, scaled picture are a little off.
fn close(a: Rgb, b: Rgb) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 45)
}

/// A player's name in a line, found by its class colour where its
/// brackets were not read: the name, where in the line (in characters) it
/// begins and ends, and what the player says. Only a run of one class
/// colour before the line's first colon, followed by nothing but a closing
/// bracket, a speech verb or a few misread letters before that colon, and
/// then by text of another colour. So a [link] in a class's colour (a rare
/// item is shaman blue) after the colon is not a name, nor a player named
/// in a loot line ("Bob Hale获得了物品："), nor a raid channel, whose orange
/// (a druid's, nearly) is the colour of the raid's text too.
fn name_by_color(line: &str, colors: &[Option<Rgb>]) -> Option<(String, usize, usize, String)> {
    let chars: Vec<char> = line.chars().collect();
    if colors.len() != chars.len() {
        return None;
    }
    // The first colon that is not in a timestamp.
    let digit = |i: Option<usize>| i.and_then(|i| chars.get(i)).is_some_and(char::is_ascii_digit);
    let first_colon = (0..chars.len()).find(|&i| matches!(chars[i], ':' | '：') && !(digit(i.checked_sub(1)) && digit(Some(i + 1))));
    let same = |i: usize, color: Rgb| colors.get(i).copied().flatten().is_some_and(|c| close(c, color));
    let mut i = 0;
    while i < chars.len() && first_colon.is_none_or(|colon| i < colon) {
        let color = match colors[i] {
            Some(c) if CLASS_COLORS.iter().any(|k| close(c, *k)) => c,
            _ => {
                i += 1;
                continue;
            }
        };
        // The run, with the space between first and last name.
        let mut end = i + 1;
        while end < chars.len() && (same(end, color) || colors[end].is_none() && same(end + 1, color)) {
            end += 1;
        }
        let run: String = chars[i..end].iter().collect();
        let name = run.trim_matches(|c: char| !c.is_alphanumeric()).trim();
        // Between the name and the colon, what may be: as in split_author.
        let rest = normalize(&format!("]{}", chars[end..].iter().collect::<String>()));
        let said = strip_speech(past_misread(rest.trim_start().trim_start_matches(']'))).trim_start();
        if let (true, Some(said)) = (is_name(name), said.strip_prefix(':')) {
            // What it says is in another colour (the colon itself may be
            // read as "'" or "，": see normalize).
            let colon = (end..chars.len()).find(|&j| matches!(chars[j], ':' | '：' | '\'' | '’' | '，' | ','));
            let said_color = colon.and_then(|at| colors[at + 1..].iter().flatten().next().copied());
            if !said_color.is_some_and(|c| close(c, color)) {
                return Some((name.to_string(), i, end, said.trim().to_string()));
            }
        }
        i = end;
    }
    None
}

/// A channel whose closing bracket was misread as a letter or lost: the
/// channel without it. Only one character, and only after a digit, a space
/// or Chinese, where the channel cannot end in that letter ("英语 61" for
/// "英语 6]", but "1. General" keeps its l).
fn without_misread_bracket(channel: &str) -> &str {
    let channel = channel.trim_end();
    if let Some(kept) = channel.strip_suffix(']') {
        return kept.trim_end();
    }
    let mut chars = channel.chars().rev();
    match (chars.next(), chars.next()) {
        (Some('l' | 'I' | '1' | '|' | 'J' | ')' | '!'), Some(before)) if before.is_ascii_digit() || before == ' ' || is_cjk(before) => {
            channel[..channel.len() - 1].trim_end()
        }
        _ => channel,
    }
}

/// A start's author found by colour: where the brackets gave none, or gave
/// words that are not the class-coloured name.
fn with_color_name(parsed: Option<Message>, line: &str, colors: &[Option<Rgb>]) -> Option<Message> {
    let Some((name, from, _, body)) = name_by_color(line, colors) else { return parsed };
    if let Some(author) = parsed.as_ref().and_then(|m| m.author.as_deref()) {
        if similarity(&fingerprint(author), &fingerprint(&name)) >= 0.6 {
            return parsed;
        }
    }
    let parsed = parsed.unwrap_or_default();
    let channel = parsed.channel.or_else(|| {
        let before = normalize(&line.chars().take(from).collect::<String>());
        let inside = without_misread_bracket(before.trim().trim_start_matches('[').trim_end_matches('['));
        is_channel(inside).then(|| inside.to_string())
    });
    Some(Message { author: Some(name), body, channel, ..parsed })
}

/// The game indents wrapped lines. With `lefts`, where each line begins, a
/// line that is not indented is never joined to the message above it.
fn group(lines: &[String], lefts: Option<&[f64]>, colors: Option<&[Vec<Option<Rgb>>]>) -> Vec<Message> {
    let colors_of = |i: usize| colors.and_then(|c| c.get(i)).map(Vec::as_slice).unwrap_or(&[]);
    let starts: Vec<Option<Message>> = lines.iter().enumerate().map(|(i, l)| with_color_name(parse_start(l), l, colors_of(i))).collect();
    if starts.iter().all(Option::is_none) {
        // Nothing looks like a chat line (no timestamps, no names): each
        // line is taken on its own.
        return lines
            .iter()
            .filter(|l| !l.trim().is_empty())
            .map(|l| Message { body: normalize(l).trim().to_string(), ..Message::default() })
            .collect();
    }
    // Where messages begin: low among the lines that are starts, as wrapped
    // lines may look like starts too and misread ones begin to the right.
    let margin = lefts.map(|lefts| {
        let mut at: Vec<f64> = lefts.iter().zip(&starts).filter(|(_, s)| s.is_some()).map(|(x, _)| *x).collect();
        at.sort_by(f64::total_cmp);
        at[at.len() / 4]
    });
    let mut out: Vec<Message> = Vec::new();
    for (i, (line, start)) in lines.iter().zip(starts).enumerate() {
        let indented = match (lefts, margin) {
            (Some(lefts), Some(margin)) => lefts[i] > margin + 0.008,
            _ => true,
        };
        // An indented line continues the message above it, even when it
        // looks like a start: "[Alchemy: Transmute: Arcanite] 18g" is a
        // link, not Alchemy talking. Unless it clearly is one (a line whose
        // first letters were not read begins a little to the right too).
        let wrapped = match (lefts, margin) {
            (Some(lefts), Some(margin)) => lefts[i] > margin + 0.014,
            _ => false,
        };
        // A wrapped line that begins with a link and a colon ("[Azure
        // Shoulders]: 5g", the link maybe in a class's colour) is not one.
        let start = start.filter(|m| !wrapped || m.time.is_some() || m.channel.is_some() || has_speaker(line));
        match start {
            Some(mut message) => {
                message.colors = start_colors(line, colors_of(i), &message);
                out.push(message);
            }
            // A system message ("你拾取了4银币").
            None if !indented => out.push(Message { body: normalize(line).trim().to_string(), ..Message::default() }),
            None => {
                if let Some(last) = out.last_mut() {
                    last.colors.links.extend(link_colors(line, colors_of(i), 0));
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

/// A name in Chinese: an NPC's, or the start of a loot or system line, also
/// one that begins with a player's name ("Thane获得了物品"). A player's
/// name has English letters, and at most one character read as Chinese: a
/// letter the game's font cannot show (drawn as a box, read as anything),
/// or "l]" misread as 刂.
fn is_npc(author: &str) -> bool {
    let chinese = author.chars().filter(|c| is_cjk(*c)).count();
    chinese >= 2 || chinese == 1 && !author.chars().any(|c| c.is_ascii_alphabetic())
}

/// Whether a message is worth translating: written by someone else, mostly
/// in a Latin alphabet.
pub fn wants_translation(message: &Message, own_names: &[String]) -> bool {
    if message.outgoing {
        return false;
    }
    if let Some(author) = &message.author {
        // Loot ("你获得了战利品：") and NPCs; players' names are not Chinese.
        if is_own(author, own_names) || message.channel.is_none() && is_npc(author) {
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
    let player = message.channel.is_some() || !is_npc(author);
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
    last_update: Option<Instant>,
}

impl Tracker {
    const KEEP: Duration = Duration::from_secs(10 * 60);
    const MOST: usize = 400;
    /// How often messages that stay on screen are noted as still there.
    const REFRESH: Duration = Duration::from_secs(5);

    /// The messages in a capture read while the chat was changing, oldest
    /// first; returns the new ones. A message counts once a second capture
    /// has it too: one read alone may have caught it half drawn.
    pub fn update(&mut self, frame: Vec<Message>) -> Vec<Message> {
        self.update_at(frame, Instant::now(), false)
    }

    /// The messages in a capture read after the chat stopped changing:
    /// whole, so they count at once.
    pub fn update_settled(&mut self, frame: Vec<Message>) -> Vec<Message> {
        self.update_at(frame, Instant::now(), true)
    }

    /// Whether a line seen once waits for the next capture to count.
    #[cfg(test)]
    pub fn is_waiting(&self) -> bool {
        !self.pending.is_empty()
    }

    /// The capture looks the same as the last one. Called several times a
    /// second, so it only does the work when there is something to confirm,
    /// or now and then to keep what is on screen from being forgotten.
    pub fn unchanged(&mut self) -> Vec<Message> {
        let due = self.last_update.is_none_or(|at| at.elapsed() >= Self::REFRESH);
        if self.pending.is_empty() && !due {
            return Vec::new();
        }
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

    fn update_at(&mut self, frame: Vec<Message>, now: Instant, settled: bool) -> Vec<Message> {
        self.last_update = Some(now);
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
            } else if settled {
                new.push(message.clone());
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
    fn names_partly_misread_are_players() {
        // A letter the font draws as a box, read as a Chinese character.
        let found = messages(&lines("[Ä口rwen Starfall]说：can u buff me"));
        assert_eq!(found[0].author.as_deref(), Some("Ä口rwen Starfall"));
        assert!(wants_translation(&found[0], &[]));
        // NPCs' names are all Chinese.
        let npc = messages(&lines("赫拉德·月行者说：欢迎来到达纳苏斯"));
        assert!(!wants_translation(&npc[0], &[]));
        let loot = messages(&lines("你获得了战利品：[Linen Cloth]"));
        assert!(!wants_translation(&loot[0], &[]));
        // A player's name run into Chinese words: a loot line.
        let loot = messages(&lines("Thane获得了物品：[Linen Cloth]。"));
        assert!(!wants_translation(&loot[0], &[]) && !shown_as_is(&loot[0], &[]), "{loot:?}");
    }

    /// Pieces at the given left edges, one row each, every character of a
    /// piece coloured by `paint`.
    fn painted(text: &[(f64, &str)], paint: impl Fn(&str, usize) -> Option<Rgb>) -> Vec<OcrLine> {
        text.iter()
            .enumerate()
            .map(|(i, (x, t))| OcrLine {
                text: t.to_string(),
                confidence: 1.0,
                x: *x,
                y: i as f64 * 0.05,
                width: 0.8,
                height: 0.04,
                colors: (0..t.chars().count()).map(|j| paint(t, j)).collect(),
            })
            .collect()
    }

    #[test]
    fn an_indented_link_continues_the_message() {
        let found = read_messages(&painted(
            &[(0.076, "[2. 交易 - 英语 6] [Tobin Ashgrove]: wts"), (0.096, "[Alchemy: Transmute: Arcanite] 18g"), (0.076, "[Bob]说：hi all")],
            |_, _| None,
        ));
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].author.as_deref(), Some("Tobin Ashgrove"));
        assert_eq!(found[0].body, "wts [Alchemy: Transmute: Arcanite] 18g");
        assert_eq!(found[1].author.as_deref(), Some("Bob"));
        // A start whose first letters were not read begins a little to the
        // right: still a start.
        let found = read_messages(&painted(
            &[(0.076, "[Bob Hale]: hi"), (0.086, "[Cid Moss]: need heal")],
            |_, _| None,
        ));
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[1].author.as_deref(), Some("Cid Moss"));
        // Wrapped: a link and a colon continue the message, a player
        // speaking does not.
        let found = read_messages(&painted(
            &[(0.076, "[2. 交易] [Bob Hale]: WTS [Robe] or"), (0.096, "[Azure Shoulders]: 5g each"), (0.096, "[Cid Moss]说：hi")],
            |_, _| None,
        ));
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].body, "WTS [Robe] or [Azure Shoulders]: 5g each");
        assert_eq!(found[1].author.as_deref(), Some("Cid Moss"));
    }

    #[test]
    fn chinese_prose_keeps_its_commas() {
        assert_eq!(normalize("然后他说，我们走"), "然后他说，我们走");
        assert_eq!(normalize("[Bob Hale]说，hi"), "[Bob Hale]说:hi");
        assert!(messages(&lines("老王说，走吧")).iter().all(|m| m.author.is_none()));
    }

    #[test]
    fn colours_of_channel_name_and_links() {
        const TRADE: Rgb = [255, 192, 192];
        const MAGE: Rgb = [105, 204, 240];
        const EPIC: Rgb = [163, 53, 238];
        const PROFESSION: Rgb = [255, 208, 0];
        // A line as the game draws it: each part in its own colour.
        let line = |parts: &[(&str, Option<Rgb>)], x: f64, y: f64| OcrLine {
            text: parts.iter().map(|(t, _)| *t).collect(),
            confidence: 1.0,
            x,
            y,
            width: 0.8,
            height: 0.04,
            colors: parts.iter().flat_map(|(t, c)| t.chars().map(move |ch| if ch == ' ' { None } else { *c })).collect(),
        };
        let pieces = [
            line(
                &[
                    ("[2. 交易 - 英语 6] ", Some(TRADE)),
                    ("[Pell Marsh]", Some(MAGE)),
                    (": LFW ", Some(TRADE)),
                    ("[Enchanting]", Some(PROFESSION)),
                    (" or ", Some(TRADE)),
                    ("[Robe of the Archmage]", Some(EPIC)),
                ],
                0.076,
                0.0,
            ),
            line(&[("[Arcanite Bar]", Some(EPIC)), (" thx", Some(TRADE))], 0.096, 0.05),
        ];
        let found = read_messages(&pieces);
        let colors = &found[0].colors;
        assert_eq!(colors.channel, Some(TRADE), "{colors:?}");
        assert_eq!(colors.author, Some(MAGE), "{colors:?}");
        assert_eq!(colors.links, vec![Some(PROFESSION), Some(EPIC), Some(EPIC)], "{colors:?}");
        // No colour for the channel and the name: their brackets are still
        // not links, and a link without one keeps its place.
        let pieces = [line(&[("[2. 交易] [Bob Hale]: WTS ", None), ("[Arcanite Bar]", None), (" or ", Some(TRADE)), ("[Robe]", Some(EPIC))], 0.076, 0.0)];
        let colors = &read_messages(&pieces)[0].colors;
        assert_eq!(colors.links, vec![None, Some(EPIC)], "{colors:?}");
        // Colours not known: none.
        let unknown: Vec<OcrLine> = pieces.iter().map(|p| OcrLine { colors: Vec::new(), ..p.clone() }).collect();
        assert_eq!(read_messages(&unknown)[0].colors, Colors::default());
    }

    #[test]
    fn names_found_by_class_colour() {
        const TRADE: Rgb = [255, 192, 192];
        const SAY: Rgb = [255, 255, 255];
        const MAGE: Rgb = [85, 194, 223];
        const HUNTER: Rgb = [187, 214, 137];
        const SHAMAN: Rgb = [10, 115, 215];
        let line = |parts: &[(&str, Rgb)], y: f64| OcrLine {
            text: parts.iter().map(|(t, _)| *t).collect(),
            confidence: 1.0,
            x: 0.076,
            y,
            width: 0.8,
            height: 0.04,
            colors: parts.iter().flat_map(|(t, c)| t.chars().map(move |ch| (ch != ' ').then_some(*c))).collect(),
        };
        let read = |parts: &[(&str, Rgb)]| read_messages(&[line(parts, 0.0)]);

        // Brackets not read at all.
        let found = read(&[("2. 交易 - 英语 6 ", TRADE), ("Pell Marsh", MAGE), (": LFW enchanter", TRADE)]);
        assert_eq!(found[0].author.as_deref(), Some("Pell Marsh"), "{found:?}");
        assert_eq!(found[0].channel.as_deref(), Some("2. 交易 - 英语 6"));
        assert_eq!(found[0].body, "LFW enchanter");
        assert!(wants_translation(&found[0], &[]));

        // A letter shown as a box, and no brackets.
        let found = read(&[("Ä口rwen Starfall", HUNTER), ("说' can u buff me", SAY)]);
        assert_eq!(found[0].author.as_deref(), Some("Ä口rwen Starfall"), "{found:?}");
        assert_eq!(found[0].body, "can u buff me");

        // A rare item is shaman blue, but no one is talking.
        let found = read(&[("你获得了战利品", SAY), ("[Blue Sword]", SHAMAN), (" nice", SAY)]);
        assert!(found.iter().all(|m| m.author.as_deref() != Some("Blue Sword")), "{found:?}");

        // A raid's channel and text are orange, nearly a druid's: not a name.
        const RAID: Rgb = [255, 127, 0];
        let found = read(&[("[团队] ", RAID), ("[Bob Hale]", SAY), (": pull in 5", RAID)]);
        assert_eq!(found[0].author.as_deref(), Some("Bob Hale"), "{found:?}");
        assert_eq!(found[0].channel.as_deref(), Some("团队"));

        // A priest (white) selling a rare item (shaman blue): the item is
        // after the colon, not a name.
        const RARE: Rgb = [0, 112, 221];
        let found = read(&[("[2. 交易] [Bob Hale]: WTS ", TRADE), ("[Azure Shoulders]", RARE), (", [Big Bear Steak]", TRADE)]);
        assert_eq!(found[0].author.as_deref(), Some("Bob Hale"), "{found:?}");

        // A player named in a loot line is not talking.
        let found = read(&[("Bob Hale", HUNTER), ("获得了物品：[Linen Cloth]", SAY)]);
        assert!(found.iter().all(|m| m.author.as_deref() != Some("Bob Hale")), "{found:?}");

        // The brackets said one thing, the colour another: the colour wins.
        let found = read(&[("[2. 交易 - 英语 6] [", TRADE), ("Pell Marsh", MAGE), ("]: [Lockbox", TRADE), (" Opener]: 5g", TRADE)]);
        assert_eq!(found[0].author.as_deref(), Some("Pell Marsh"), "{found:?}");
    }

    #[test]
    fn a_channel_with_its_bracket_misread() {
        let found = messages(&lines("[2. 交易 - 英语 61 [Pell Marsh]：LFW [Enchanting]"));
        assert_eq!(found[0].channel.as_deref(), Some("2. 交易 - 英语 6"));
        assert_eq!(found[0].author.as_deref(), Some("Pell Marsh"));
        assert_eq!(found[0].body, "LFW [Enchanting]");
        // A channel that ends in an l keeps it.
        assert_eq!(without_misread_bracket("1. General"), "1. General");
        assert_eq!(without_misread_bracket("2. 交易 - 英语 61"), "2. 交易 - 英语 6");
        assert_eq!(without_misread_bracket("公会l"), "公会");
        assert_eq!(without_misread_bracket("公会]"), "公会");
    }

    #[test]
    fn brackets_and_colons_misread() {
        let found = messages(&lines("【小队】 Bob： lf healer"));
        assert_eq!(found[0].channel.as_deref(), Some("小队"));
        assert_eq!(found[0].author.as_deref(), Some("Bob"));
        assert_eq!(found[0].body, "lf healer");
        // Read off a game streamed at 4K.
        for line in ["[Oren Gale]说' YO", "[Oren Gal刂说：YO", "[Oren Gale]说， YO"] {
            let found = messages(&lines(line));
            assert_eq!(found.len(), 1, "{line}");
            assert!(found[0].author.as_deref().is_some_and(|a| a.starts_with("Oren Gal")), "{line}: {found:?}");
            assert_eq!(found[0].body, "YO", "{line}");
        }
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
        let piece = |text: &str, x: f64, y: f64| OcrLine { text: text.into(), confidence: 0.9, x, y, width: 0.2, height: 0.05, ..OcrLine::default() };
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
            .map(|(i, (x, t))| OcrLine { text: t.to_string(), confidence: 1.0, x: *x, y: i as f64 * 0.05, width: 0.8, height: 0.04, ..OcrLine::default() })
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
            new += t.update_at(vec![a.clone()], now + Duration::from_secs(60 * minute), false).len();
        }
        assert_eq!(new, 1);
    }

    #[test]
    fn a_settled_capture_counts_at_once() {
        let mut t = Tracker::default();
        let (a, b) = (said("Bob", "need a tank for UBRS"), said("Ann", "wts black lotus"));
        assert_eq!(t.update_settled(vec![a.clone()]), vec![a.clone()]);
        // Read again, a little differently: not new.
        assert!(t.update_settled(vec![said("B0b", "need a tank for IJBRS")]).is_empty());
        assert_eq!(t.update_settled(vec![a.clone(), b.clone()]), vec![b.clone()]);
        // Scrolling back to an older message is not new.
        assert!(t.update_settled(vec![said("Cid", "an older message"), a.clone(), b.clone()]).is_empty());
        // A capture read while changing still needs a second look.
        let c = said("Dee", "lf1m ubrs");
        assert!(t.update(vec![a.clone(), b.clone(), c.clone()]).is_empty());
        assert_eq!(t.unchanged(), vec![c]);
    }

    #[test]
    fn unchanged_does_nothing_without_cause() {
        let mut t = Tracker::default();
        let a = said("Bob", "need a tank for UBRS");
        t.update_settled(vec![a.clone()]);
        let seen_at = t.seen[0].at;
        // Nothing waits to be confirmed, and it was just updated.
        assert!(t.unchanged().is_empty());
        assert_eq!(t.seen[0].at, seen_at);
        assert!(!t.last.is_empty(), "the last capture is kept for later");
        // Later, messages still on screen are noted as still there.
        t.last_update = Some(Instant::now() - Tracker::REFRESH);
        assert!(t.unchanged().is_empty());
        assert!(t.seen[0].at > seen_at);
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
