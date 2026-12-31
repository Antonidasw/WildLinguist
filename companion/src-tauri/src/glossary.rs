//! The local name table: official Chinese and English names of items, spells,
//! NPCs and places (data/names.tsv, made from the addon's data by
//! tools/build_companion_data.py), and the slang glossary (glossary/slang.txt).
//!
//! Only the entries that occur in a message are given to the AI, so that
//! names come out exactly as the game writes them.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use aho_corasick::{AhoCorasick, AhoCorasickKind, MatchKind};
use serde::Serialize;

const NAMES: &str = include_str!("../data/names.tsv");
const SLANG: &str = include_str!("../../../glossary/slang.txt");

/// One entry given to the AI: this English is that Chinese.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Hint {
    pub en: String,
    pub zh: String,
    /// item, spell, npc, zone or slang.
    pub kind: &'static str,
    /// The slang's full English ("Upper Blackrock Spire"), or "".
    pub full: String,
}

impl Hint {
    /// One line for a prompt: "UBRS = 黑上 (Upper Blackrock Spire; slang)".
    pub fn prompt_line(&self, chinese_first: bool) -> String {
        let (a, b) = if chinese_first {
            (&self.zh, &self.en)
        } else {
            (&self.en, &self.zh)
        };
        if self.full.is_empty() {
            format!("{a} = {b} ({})", self.kind)
        } else {
            format!("{a} = {b} ({}; {})", self.full, self.kind)
        }
    }
}

struct Slang {
    forms: Vec<&'static str>,
    zh: &'static str,
    other_zh: Vec<&'static str>,
    full: &'static str,
}

/// What a lowercase English slang word stands for. `=AH` forms match only
/// in exactly this case; `#` stands for a number.
struct SlangIndex {
    entries: Vec<Slang>,
    any_case: HashMap<String, usize>,
    exact: HashMap<&'static str, usize>,
    /// Forms with a number in them: (before #, after #, entry), lowercase.
    numbered: Vec<(String, String, usize)>,
}

struct Glossary {
    slang: SlangIndex,
    /// English → Chinese, matched in incoming chat. Keys are lowercase phrases
    /// ("rend blackhand"), lowercase words ("onyxia"), or "=Word" for words
    /// that only count in this exact case.
    mention: HashMap<&'static str, (&'static str, &'static str)>,
    /// Lowercase phrase of several words → Chinese and kind; items and spells.
    phrase: HashMap<String, (&'static str, &'static str)>,
    /// Lowercase first word → the most words a name starting with it has.
    longest: HashMap<String, usize>,
    /// Exact names (lowercase) of items, spells, NPCs and zones, for text in
    /// [brackets].
    exact: HashMap<String, (&'static str, &'static str)>,
}

/// Chinese → English, for the reply assistant.
struct Reverse {
    automaton: AhoCorasick,
    /// Per pattern: the English names it stands for.
    targets: Vec<Vec<Target>>,
}

#[derive(Clone)]
struct Target {
    en: &'static str,
    kind: &'static str,
    full: &'static str,
}

fn glossary() -> &'static Glossary {
    static GLOSSARY: OnceLock<Glossary> = OnceLock::new();
    GLOSSARY.get_or_init(build_glossary)
}

fn reverse() -> &'static Reverse {
    static REVERSE: OnceLock<Reverse> = OnceLock::new();
    REVERSE.get_or_init(build_reverse)
}

/// Builds the tables in the background, so the first message is not slowed.
pub fn warm_up() {
    std::thread::spawn(|| {
        glossary();
        reverse();
    });
}

/// Slang for dungeons and raids, in English and Chinese, with the full
/// English name.
pub(crate) fn dungeon_slang() -> Vec<(Vec<&'static str>, &'static str)> {
    let mut found = Vec::new();
    for line in SLANG.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        let columns: Vec<&'static str> = line.split('|').map(str::trim).collect();
        let [english, chinese, others, full, "dungeon" | "raid"] = columns[..] else { continue };
        let forms = english.split(',').chain(chinese.split('/')).chain(others.split(','));
        let forms = forms.map(|f| f.trim().trim_start_matches('=')).filter(|f| f.chars().count() >= 2).collect();
        found.push((forms, full));
    }
    found
}

/// Dungeons, raids and zones in the slang glossary: English form and Chinese.
/// Not those that may be one of two places ("DM").
pub(crate) fn place_slang() -> impl Iterator<Item = (&'static str, &'static str)> {
    SLANG.lines().map(str::trim).filter(|l| !l.starts_with('#')).flat_map(|line| {
        let columns: Vec<&'static str> = line.split('|').map(str::trim).collect();
        let forms: Vec<(&'static str, &'static str)> = match columns[..] {
            [english, zh, _, _, "dungeon" | "raid" | "zone"] if !zh.contains('/') => english.split(',').map(|f| (f.trim(), zh)).collect(),
            _ => Vec::new(),
        };
        forms
    })
}

/// The official Chinese of what is in a [link], in any case.
pub(crate) fn official(name: &str) -> Option<&'static str> {
    glossary().exact.get(&name.trim().to_lowercase()).map(|(zh, _)| *zh)
}

/// The official Chinese of an item whose name is several words, given as
/// phrase_key makes them.
pub(crate) fn item_named(key: &str) -> Option<&'static str> {
    glossary().phrase.get(key).filter(|(_, kind)| *kind == "item").map(|(zh, _)| *zh)
}

/// (kind, English, Chinese) for each name in data/names.tsv.
pub(crate) fn name_rows() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    NAMES.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).filter_map(|line| {
        let mut parts = line.splitn(3, '\t');
        Some((parts.next()?, parts.next()?, parts.next()?))
    })
}

fn parse_slang() -> SlangIndex {
    let mut index = SlangIndex {
        entries: Vec::new(),
        any_case: HashMap::new(),
        exact: HashMap::new(),
        numbered: Vec::new(),
    };
    for line in SLANG.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let columns: Vec<&str> = line.split('|').map(str::trim).collect();
        if columns.len() != 5 {
            continue;
        }
        let split = |s: &'static str| -> Vec<&'static str> {
            s.split(',').map(str::trim).filter(|p| !p.is_empty()).collect()
        };
        let entry = Slang {
            forms: split(columns[0]),
            zh: columns[1],
            other_zh: split(columns[2]),
            full: columns[3],
        };
        let at = index.entries.len();
        for form in &entry.forms {
            if let Some(word) = form.strip_prefix('=') {
                index.exact.insert(word, at);
            } else if let Some((before, after)) = form.split_once('#') {
                index.numbered.push((before.to_lowercase(), after.to_lowercase(), at));
            } else {
                index.any_case.entry(form.to_lowercase()).or_insert(at);
            }
        }
        index.entries.push(entry);
    }
    index
}

fn build_glossary() -> Glossary {
    let mut mention = HashMap::new();
    let mut phrase = HashMap::new();
    let mut exact = HashMap::new();
    let mut longest: HashMap<String, usize> = HashMap::new();
    for (kind, en, zh) in name_rows() {
        if kind == "mention" {
            mention.entry(en).or_insert((zh, "name"));
            if !en.starts_with('=') {
                let words = en.split(' ').count();
                if words > 1 {
                    let first = en.split(' ').next().unwrap_or("").to_string();
                    let most = longest.entry(first).or_insert(0);
                    *most = (*most).max(words);
                }
            }
            continue;
        }
        exact.entry(en.to_lowercase()).or_insert((zh, kind));
        // Item and spell names of several words are rarely ordinary English,
        // so they count anywhere in a message. One-word names do not
        // ("Shadowfang", "Fireball" are matched in brackets only).
        if kind == "item" || kind == "spell" {
            let key = phrase_key(en);
            let words = key.split(' ').count();
            if words > 1 {
                let first = key.split(' ').next().unwrap_or("").to_string();
                phrase.entry(key).or_insert((zh, kind));
                let most = longest.entry(first).or_insert(0);
                *most = (*most).max(words);
            }
        }
    }
    Glossary {
        slang: parse_slang(),
        mention,
        phrase,
        longest,
        exact,
    }
}

/// "Thunderfury, Blessed Blade of the Windseeker" → "thunderfury blessed blade
/// of the windseeker": the words a chat message would have.
pub(crate) fn phrase_key(name: &str) -> String {
    words(name).into_iter().map(|t| t.lower).collect::<Vec<_>>().join(" ")
}

fn build_reverse() -> Reverse {
    let mut by_chinese: HashMap<&'static str, Vec<Target>> = HashMap::new();
    let mut add = |zh: &'static str, target: Target| {
        // One character is too often part of an ordinary word.
        if zh.chars().count() < 2 {
            return;
        }
        let list = by_chinese.entry(zh).or_default();
        if list.len() < 3 && !list.iter().any(|t| t.en == target.en) {
            list.push(target);
        }
    };
    let slang = &glossary().slang;
    for entry in &slang.entries {
        let en = entry.forms.first().map(|f| f.trim_start_matches('=')).unwrap_or("");
        if en.contains('#') || en.is_empty() {
            continue;
        }
        let target = Target {
            en,
            kind: "slang",
            full: entry.full,
        };
        for zh in entry.zh.split('/').chain(entry.other_zh.iter().copied()) {
            let zh = zh.trim();
            if !zh.is_empty() {
                add(zh, target.clone());
            }
        }
    }
    for (kind, en, zh) in name_rows() {
        if kind == "mention" {
            continue;
        }
        add(zh, Target { en, kind, full: "" });
    }
    let mut patterns = Vec::with_capacity(by_chinese.len());
    let mut targets = Vec::with_capacity(by_chinese.len());
    let mut keys: Vec<_> = by_chinese.into_iter().collect();
    keys.sort_by(|a, b| a.0.cmp(b.0));
    for (zh, list) in keys {
        patterns.push(zh);
        targets.push(list);
    }
    let automaton = AhoCorasick::builder()
        .match_kind(MatchKind::LeftmostLongest)
        .kind(Some(AhoCorasickKind::ContiguousNFA))
        .build(&patterns)
        .expect("Chinese name table");
    Reverse { automaton, targets }
}

/// Official English for the Chinese names and slang in a message the player
/// is about to send. At most `limit` hints.
pub fn hints_for_chinese(text: &str, limit: usize) -> Vec<Hint> {
    let reverse = reverse();
    let mut hints = Vec::new();
    let mut seen = HashSet::new();
    for found in reverse.automaton.find_iter(text) {
        let zh = &text[found.start()..found.end()];
        for target in &reverse.targets[found.pattern().as_usize()] {
            if seen.insert((zh, target.en)) {
                hints.push(Hint {
                    en: target.en.to_string(),
                    zh: zh.to_string(),
                    kind: target.kind,
                    full: target.full.to_string(),
                });
            }
        }
        if hints.len() >= limit {
            hints.truncate(limit);
            break;
        }
    }
    hints
}

struct Token<'a> {
    word: &'a str,
    lower: String,
    start: usize,
    end: usize,
}

/// Words of letters, digits and apostrophes, with their byte positions.
fn words(text: &str) -> Vec<Token<'_>> {
    let is_word = |c: char| c.is_alphanumeric() && !is_cjk(c) || c == '\'' || c == '’';
    let mut spans = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        if is_word(c) {
            start.get_or_insert(i);
        } else if let Some(s) = start.take() {
            spans.push((s, i));
        }
    }
    if let Some(s) = start {
        spans.push((s, text.len()));
    }
    spans
        .into_iter()
        .filter_map(|(s, e)| {
            let raw = &text[s..e];
            let trimmed = raw.trim_matches(|c| c == '\'' || c == '’');
            if trimmed.is_empty() {
                return None;
            }
            let offset = raw.find(trimmed).unwrap_or(0);
            Some(Token {
                word: trimmed,
                lower: trimmed.to_lowercase(),
                start: s + offset,
                end: s + offset + trimmed.len(),
            })
        })
        .collect()
}

pub fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FFFF
        | 0x3000..=0x303F | 0xFF00..=0xFFEF)
}

pub(crate) fn without_possessive(word: &str) -> Option<&str> {
    let lower = word.to_lowercase();
    for suffix in ["'s", "’s"] {
        if lower.ends_with(suffix) && word.len() > suffix.len() {
            return Some(&word[..word.len() - suffix.len()]);
        }
    }
    None
}

impl Glossary {
    fn slang_for(&self, word: &str) -> Option<&Slang> {
        if let Some(&i) = self.slang.exact.get(word) {
            return Some(&self.slang.entries[i]);
        }
        let lower = word.to_lowercase();
        if let Some(&i) = self.slang.any_case.get(&lower) {
            return Some(&self.slang.entries[i]);
        }
        for (before, after, i) in &self.slang.numbered {
            if let Some(rest) = lower.strip_prefix(before.as_str()) {
                if let Some(number) = rest.strip_suffix(after.as_str()) {
                    if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) {
                        return Some(&self.slang.entries[*i]);
                    }
                }
            }
        }
        None
    }

    fn word(&self, word: &str) -> Option<(&'static str, &'static str)> {
        let key = format!("={word}");
        let found = self
            .mention
            .get(key.as_str())
            .or_else(|| self.mention.get(word.to_lowercase().as_str()))
            .copied();
        found.or_else(|| without_possessive(word).and_then(|base| self.word(base)))
    }

    /// A name of several words starting at token i: how many tokens, and the
    /// Chinese and kind.
    fn phrase_at(&self, text: &str, tokens: &[Token<'_>], i: usize) -> Option<(usize, &'static str, &'static str)> {
        let most = *self.longest.get(&tokens[i].lower)?;
        let most = most.min(tokens.len() - i);
        for count in (2..=most).rev() {
            let gaps_ok = (i..i + count - 1).all(|k| {
                text[tokens[k].end..tokens[k + 1].start]
                    .chars()
                    .all(|c| c.is_whitespace() || c == '-' || c == '.' || c == ',' || c == ':')
            });
            if !gaps_ok {
                continue;
            }
            let mut words: Vec<String> = tokens[i..i + count].iter().map(|t| t.lower.clone()).collect();
            let key = words.join(" ");
            if let Some(&(zh, kind)) = self.mention.get(key.as_str()) {
                return Some((count, zh, kind));
            }
            if let Some(&(zh, kind)) = self.phrase.get(&key) {
                return Some((count, zh, kind));
            }
            if let Some(base) = without_possessive(tokens[i + count - 1].word) {
                words[count - 1] = base.to_lowercase();
                let key = words.join(" ");
                if let Some(&(zh, kind)) = self.mention.get(key.as_str()) {
                    return Some((count, zh, kind));
                }
            }
        }
        None
    }
}

/// A slang entry as the lookup (词典辅助) shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlangView {
    pub en: String,
    pub zh: String,
    /// The English in full ("Upper Blackrock Spire"), or "".
    pub full: &'static str,
    pub other_zh: Vec<&'static str>,
}

impl Slang {
    /// `typed` fills in the number of a form such as LF#M.
    fn view(&self, typed: &str) -> SlangView {
        let digits: String = typed.chars().filter(char::is_ascii_digit).collect();
        let first = self.forms.first().map(|f| f.trim_start_matches('=')).unwrap_or(typed);
        SlangView {
            en: first.replace('#', &digits),
            zh: self.zh.replace('#', &digits),
            full: self.full,
            other_zh: self.other_zh.clone(),
        }
    }
}

/// The slang a word or phrase typed in the lookup is. Case does not matter
/// here: "ah" finds AH, the auction house.
pub fn slang_lookup(text: &str) -> Option<SlangView> {
    let glossary = glossary();
    let slang = &glossary.slang;
    glossary
        .slang_for(text)
        .or_else(|| slang.exact.iter().find(|(form, _)| form.eq_ignore_ascii_case(text)).map(|(_, &i)| &slang.entries[i]))
        .map(|entry| entry.view(text))
}

/// Slang whose Chinese is this, then slang whose Chinese has it in it.
pub fn slang_by_chinese(text: &str, limit: usize) -> Vec<SlangView> {
    let slang = &glossary().slang;
    let chinese = |entry: &Slang| -> Vec<&'static str> {
        entry.zh.split('/').map(str::trim).chain(entry.other_zh.iter().copied()).filter(|z| !z.is_empty()).collect()
    };
    let numbered = |entry: &Slang| entry.zh.contains('#') || entry.forms.iter().all(|f| f.contains('#'));
    let mut found: Vec<&Slang> = slang.entries.iter().filter(|e| !numbered(e) && chinese(e).contains(&text)).collect();
    if text.chars().count() >= 2 {
        for entry in &slang.entries {
            if !numbered(entry) && !found.iter().any(|f| std::ptr::eq(*f, entry)) && chinese(entry).iter().any(|z| z.contains(text)) {
                found.push(entry);
            }
        }
    }
    found.into_iter().take(limit).map(|entry| entry.view("")).collect()
}

/// Chinese for the names and slang in an English chat message. At most
/// `limit` hints.
pub fn hints_for_english(text: &str, limit: usize) -> Vec<Hint> {
    let glossary = glossary();
    let mut hints: Vec<Hint> = Vec::new();
    let push = |hints: &mut Vec<Hint>, hint: Hint| {
        if !hints.iter().any(|h| h.en.eq_ignore_ascii_case(&hint.en)) {
            hints.push(hint);
        }
    };

    // Text in [brackets] is an item or spell link (or a player name).
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some(close) = after.find(']') else { break };
        let inside = after[..close].trim();
        if let Some(&(zh, kind)) = glossary.exact.get(&inside.to_lowercase()) {
            push(&mut hints, Hint { en: inside.to_string(), zh: zh.to_string(), kind, full: String::new() });
        }
        rest = &after[close + 1..];
    }

    let tokens = words(text);
    let mut i = 0;
    while i < tokens.len() && hints.len() < limit {
        // A name of several words beats slang ("Rend Blackhand" over "rend"),
        // and slang beats a name of one word.
        if let Some((count, zh, kind)) = glossary.phrase_at(text, &tokens, i) {
            let en = &text[tokens[i].start..tokens[i + count - 1].end];
            push(&mut hints, Hint { en: en.to_string(), zh: zh.to_string(), kind, full: String::new() });
            i += count;
            continue;
        }
        let word = tokens[i].word;
        if let Some(slang) = glossary.slang_for(word) {
            let mut zh = slang.zh.to_string();
            if zh.contains('#') {
                let digits: String = word.chars().filter(|c| c.is_ascii_digit()).collect();
                zh = zh.replace('#', &digits);
            }
            push(&mut hints, Hint { en: word.to_string(), zh, kind: "slang", full: slang.full.to_string() });
        } else if let Some((zh, kind)) = glossary.word(word) {
            push(&mut hints, Hint { en: word.to_string(), zh: zh.to_string(), kind, full: String::new() });
        }
        i += 1;
    }
    hints.truncate(limit);
    hints
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(hints: &[Hint], en: &str, zh: &str) -> bool {
        hints.iter().any(|h| h.en == en && h.zh.contains(zh))
    }

    #[test]
    fn english_slang_and_names() {
        let hints = hints_for_english("LF1M UBRS need tank, then Rend Blackhand", 20);
        assert!(has(&hints, "UBRS", "黑上"), "{hints:?}");
        assert!(has(&hints, "LF1M", "1"), "{hints:?}");
        assert!(hints.iter().any(|h| h.en == "Rend Blackhand"), "{hints:?}");
    }

    #[test]
    fn english_item_link() {
        let hints = hints_for_english("anyone need [Thunderfury, Blessed Blade of the Windseeker]?", 20);
        assert!(has(&hints, "Thunderfury, Blessed Blade of the Windseeker", "雷霆之怒"), "{hints:?}");
    }

    #[test]
    fn english_exact_case_words() {
        // "ah" is just a sound; "AH" is the auction house.
        assert!(!hints_for_english("ah ok", 20).iter().any(|h| h.en == "ah"));
        assert!(hints_for_english("check the AH", 20).iter().any(|h| h.en == "AH"));
    }

    #[test]
    fn chinese_names_and_slang() {
        let hints = hints_for_chinese("黑上缺坦，谁要雷霆之怒", 20);
        assert!(hints.iter().any(|h| h.en == "UBRS"), "{hints:?}");
        assert!(hints.iter().any(|h| h.en.starts_with("Thunderfury")), "{hints:?}");
    }

    #[test]
    fn chinese_limit() {
        assert!(hints_for_chinese("黑上黑下熔火之心奥妮克希亚", 2).len() <= 2);
    }

    #[test]
    fn words_keep_positions() {
        let text = "Mankrik's wife";
        let tokens = words(text);
        assert_eq!(tokens[0].word, "Mankrik's");
        assert_eq!(&text[tokens[1].start..tokens[1].end], "wife");
    }
}
