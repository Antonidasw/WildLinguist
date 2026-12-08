//! Looking words up without AI (词典辅助): the player types a word, in English
//! or Chinese, in the overlay. Game slang comes first, then names from the
//! game, then the general dictionary, because a general dictionary reads
//! game talk wrong ("ninja" is 日本武士 there, 黑装备 in a raid).
//!
//! The general dictionary is the most common 36,000 or so words of ECDICT
//! (MIT License, see data/dictionary.tsv), picked by
//! tools/build_dictionary.py. Nothing is sent anywhere.

use std::cmp::Ordering;
use std::sync::OnceLock;

use serde::Serialize;

use crate::glossary::{self, phrase_key, without_possessive, SlangView};

const WORDS: &str = include_str!("../data/dictionary.tsv");

/// What one result is.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Entry {
    pub en: String,
    /// The Chinese; a dictionary word's senses are on lines of their own.
    pub zh: String,
    /// slang, item, spell, npc, zone, name (a short form of a name), or word
    /// (the general dictionary).
    pub kind: &'static str,
    /// The slang in full, or what word this is a form of; else "".
    pub note: String,
    /// False for entries that only start with what was typed.
    pub exact: bool,
}

struct Word {
    word: &'static str,
    /// Senses, separated by a backslash and n.
    senses: &'static str,
}

/// The general dictionary, most common words first.
struct Words {
    list: Vec<Word>,
    /// Lowercase words, in the order of `list`.
    keys: Vec<Box<str>>,
    /// Places in `list`, in the order of their keys.
    sorted: Vec<u32>,
    /// (lowercase form, place of its word): "pulled" → pull.
    forms: Vec<(Box<str>, u32)>,
}

struct Name {
    kind: &'static str,
    en: &'static str,
    zh: &'static str,
}

/// Names of items, spells, NPCs and places.
struct Names {
    list: Vec<Name>,
    /// phrase_key of each English name, in the order of `list`.
    keys: Vec<Box<str>>,
    /// Places in `list`, in the order of their keys.
    sorted: Vec<u32>,
}

fn words() -> &'static Words {
    static WORDS_TABLE: OnceLock<Words> = OnceLock::new();
    WORDS_TABLE.get_or_init(build_words)
}

fn names() -> &'static Names {
    static NAMES_TABLE: OnceLock<Names> = OnceLock::new();
    NAMES_TABLE.get_or_init(build_names)
}

/// Builds the tables in the background, before the first word is typed.
pub fn warm_up() {
    std::thread::spawn(|| {
        words();
        names();
    });
}

fn build_words() -> Words {
    let mut list = Vec::new();
    let mut keys = Vec::new();
    let mut forms = Vec::new();
    for line in WORDS.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let mut columns = line.split('\t');
        let (Some(word), Some(senses)) = (columns.next(), columns.next()) else { continue };
        let at = list.len() as u32;
        for form in columns.next().unwrap_or("").split(',').filter(|f| !f.is_empty()) {
            forms.push((form.to_lowercase().into_boxed_str(), at));
        }
        list.push(Word { word, senses });
        keys.push(word.to_lowercase().into_boxed_str());
    }
    let sorted = sorted_places(&keys);
    // For a form of several words, the most common.
    forms.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    forms.dedup_by(|a, b| a.0 == b.0);
    Words { list, keys, sorted, forms }
}

fn build_names() -> Names {
    let mut list = Vec::new();
    let mut keys = Vec::new();
    for (kind, en, zh) in glossary::name_rows() {
        // Short forms ("=Mankrik", "rend") stand for names in chat.
        let (kind, en) = if kind == "mention" { ("name", en.trim_start_matches('=')) } else { (kind, en) };
        list.push(Name { kind, en, zh });
        keys.push(phrase_key(en).into_boxed_str());
    }
    let sorted = sorted_places(&keys);
    Names { list, keys, sorted }
}

fn sorted_places(keys: &[Box<str>]) -> Vec<u32> {
    let mut sorted: Vec<u32> = (0..keys.len() as u32).collect();
    sorted.sort_by(|&a, &b| keys[a as usize].cmp(&keys[b as usize]).then(a.cmp(&b)));
    sorted
}

/// Places whose key is `key`, then (if `prefix`) whose key starts with it.
fn find<'a>(keys: &'a [Box<str>], sorted: &'a [u32], key: &'a str) -> impl Iterator<Item = (u32, bool)> + 'a {
    let start = sorted.partition_point(|&i| &*keys[i as usize] < key);
    sorted[start..]
        .iter()
        .take_while(move |&&i| keys[i as usize].starts_with(key))
        .map(move |&i| (i, &*keys[i as usize] == key))
}

/// Looks up what was typed in the overlay: English or Chinese.
pub fn lookup(query: &str) -> Vec<Entry> {
    let query = query.split_whitespace().collect::<Vec<_>>().join(" ");
    if query.is_empty() || query.chars().count() > 80 {
        return Vec::new();
    }
    if query.chars().any(glossary::is_cjk) {
        chinese(&query)
    } else {
        english(&query)
    }
}

fn slang_entry(slang: SlangView, exact: bool) -> Entry {
    // "Pull" in full says nothing more than pull.
    let mut note = if slang.full.eq_ignore_ascii_case(&slang.en) { String::new() } else { slang.full.to_string() };
    if !slang.other_zh.is_empty() {
        if !note.is_empty() {
            note.push_str(" · ");
        }
        note.push_str("也说：");
        note.push_str(&slang.other_zh.join("、"));
    }
    Entry { en: slang.en, zh: slang.zh, kind: "slang", note, exact }
}

fn name_entry(name: &Name, exact: bool) -> Entry {
    Entry { en: name.en.to_string(), zh: name.zh.to_string(), kind: name.kind, note: String::new(), exact }
}

fn word_entry(word: &Word, note: String, exact: bool) -> Entry {
    Entry { en: word.word.to_string(), zh: word.senses.replace("\\n", "\n"), kind: "word", note, exact }
}

/// Adds an entry unless the same English and Chinese is already there.
fn push(entries: &mut Vec<Entry>, entry: Entry) {
    let same = |e: &Entry| e.en.eq_ignore_ascii_case(&entry.en) && (e.zh == entry.zh || e.kind == "word" && entry.kind == "word");
    if !entries.iter().any(same) {
        entries.push(entry);
    }
}

/// Item, spell, NPC and place names whose English is `key`. A name that is
/// a place and an NPC both ("Onyxia") is shown once.
fn names_named(key: &str) -> Vec<&'static Name> {
    let names = names();
    let mut all: Vec<&Name> = find(&names.keys, &names.sorted, key)
        .take_while(|(_, exact)| *exact)
        .map(|(i, _)| &names.list[i as usize])
        .collect();
    all.sort_by_key(|n| kind_order(n.kind));
    let mut found: Vec<&Name> = Vec::new();
    for name in all {
        if !found.iter().any(|f| f.zh == name.zh) {
            found.push(name);
        }
    }
    found
}

fn kind_order(kind: &str) -> u8 {
    match kind {
        "zone" => 0,
        "npc" => 1,
        "item" => 2,
        "spell" => 3,
        _ => 4,
    }
}

fn english(query: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    if let Some(slang) = glossary::slang_lookup(query) {
        push(&mut entries, slang_entry(slang, true));
    }

    let key = phrase_key(query);
    let mut named = names_named(&key);
    if named.is_empty() {
        if let Some(base) = without_possessive(query) {
            named = names_named(&phrase_key(base));
        }
    }
    for name in named.into_iter().take(6) {
        push(&mut entries, name_entry(name, true));
    }

    let words = words();
    let lower = query.to_lowercase();
    for (i, exact) in find(&words.keys, &words.sorted, &lower) {
        if !exact {
            break;
        }
        push(&mut entries, word_entry(&words.list[i as usize], String::new(), true));
    }
    let lemma = words.forms.binary_search_by(|(form, _)| (**form).cmp(lower.as_str())).ok().map(|at| words.forms[at].1);
    if let Some(i) = lemma {
        let word = &words.list[i as usize];
        push(&mut entries, word_entry(word, format!("{query} 是 {} 的变形", word.word), true));
    }

    // Words and names that start with what was typed, if it is not too short
    // to mean anything: fewer once something is found.
    if lower.chars().count() >= 2 {
        let most = if entries.is_empty() { 5 } else { 3 };
        let mut starting: Vec<u32> = find(&words.keys, &words.sorted, &lower).filter(|(_, exact)| !exact).map(|(i, _)| i).collect();
        starting.sort_unstable();
        for i in starting.into_iter().take(most) {
            push(&mut entries, word_entry(&words.list[i as usize], String::new(), false));
        }
        let names = names();
        // Not short forms: the names they stand for are there.
        let mut starting: Vec<u32> = find(&names.keys, &names.sorted, &key)
            .filter(|&(i, exact)| !exact && names.list[i as usize].kind != "name")
            .map(|(i, _)| i)
            .take(400)
            .collect();
        starting.sort_by(|&a, &b| shorter_first(&names.keys[a as usize], &names.keys[b as usize]).then(a.cmp(&b)));
        let mut shown = 0;
        for i in starting {
            let name = &names.list[i as usize];
            if !entries.iter().any(|e| e.zh == name.zh) {
                entries.push(name_entry(name, false));
                shown += 1;
            }
            if shown == most {
                break;
            }
        }
    }
    entries
}

fn shorter_first(a: &str, b: &str) -> Ordering {
    a.len().cmp(&b.len()).then(a.cmp(b))
}

fn chinese(query: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    for slang in glossary::slang_by_chinese(query, 5) {
        let exact = slang.zh.split('/').any(|z| z.trim() == query) || slang.other_zh.contains(&query);
        push(&mut entries, slang_entry(slang, exact));
    }

    // Names: this name exactly, then names with it in them, shortest first.
    let names = names();
    let mut exact_names: Vec<&Name> = Vec::new();
    let mut partly: Vec<&Name> = Vec::new();
    let long_enough = query.chars().count() >= 2;
    for name in &names.list {
        if name.zh == query {
            if !exact_names.iter().any(|n| n.en.eq_ignore_ascii_case(name.en)) {
                exact_names.push(name);
            }
        } else if long_enough && name.kind != "name" && name.zh.contains(query) {
            partly.push(name);
        }
    }
    exact_names.sort_by_key(|n| kind_order(n.kind));
    for name in exact_names.into_iter().take(6) {
        push(&mut entries, name_entry(name, true));
    }

    // The general dictionary, most common words first: the words with this
    // as one of their senses, then a few with it in a sense.
    let words = words();
    let mut close = Vec::new();
    let mut found = 0;
    for word in &words.list {
        if found >= 8 {
            break;
        }
        if !word.senses.contains(query) {
            continue;
        }
        if senses(word.senses).any(|sense| sense == query || sense.strip_suffix(['的', '地']) == Some(query)) {
            push(&mut entries, word_entry(word, String::new(), true));
            found += 1;
        } else if long_enough && close.len() < 4 && !word.word.contains(' ') {
            close.push(word);
        }
    }

    partly.sort_by(|a, b| shorter_first(a.zh, b.zh));
    let mut shown = 0;
    for name in partly {
        if shown == 5 {
            break;
        }
        if !entries.iter().any(|e| e.en.eq_ignore_ascii_case(name.en)) {
            entries.push(name_entry(name, false));
            shown += 1;
        }
    }
    for word in close {
        push(&mut entries, word_entry(word, String::new(), false));
    }
    entries
}

/// The senses of a dictionary word, one by one, without the part of speech
/// ("vt.") or what is in brackets: "vt. 拉, 拖（车）" → "拉", "拖".
fn senses(text: &'static str) -> impl Iterator<Item = String> {
    text.split("\\n").flat_map(|line| {
        let line = line.trim();
        let line = match line.split_once(". ") {
            Some((pos, rest)) if !pos.is_empty() && pos.len() <= 5 && pos.chars().all(|c| c.is_ascii_lowercase()) => rest,
            _ => line,
        };
        line.split([',', '，', ';', '；', '、', '/'])
            .map(|sense| without_brackets(sense).trim().to_string())
            .filter(|sense| !sense.is_empty())
            .collect::<Vec<_>>()
    })
}

fn without_brackets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '(' | '（' | '[' | '【' => depth += 1,
            ')' | '）' | ']' | '】' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(query: &str) -> Entry {
        lookup(query).into_iter().next().unwrap_or_else(|| panic!("nothing for {query}"))
    }

    #[test]
    fn slang_before_the_dictionary() {
        let found = lookup("ninja");
        assert_eq!(found[0].kind, "slang", "{found:?}");
        assert!(found[0].zh.contains("黑装备"), "{found:?}");
        let word = found.iter().position(|e| e.kind == "word").expect("the dictionary too");
        assert!(found[word].zh.contains("武士"), "{found:?}");
        assert_eq!(first("pug").zh, "野队");
        assert_eq!(first("Kite").kind, "slang");
    }

    #[test]
    fn case_does_not_matter_in_a_lookup() {
        assert!(first("ah").zh.contains("拍卖"), "{:?}", lookup("ah"));
        assert!(first("ubrs").zh.contains("黑上"));
        assert_eq!(first("lf2m").en, "LF2M");
    }

    #[test]
    fn names_from_the_game() {
        let found = lookup("thunderfury");
        assert!(found.iter().any(|e| e.zh == "雷霆之怒" && e.exact), "{found:?}");
        assert!(found.iter().any(|e| e.zh.starts_with("雷霆之怒，") && !e.exact), "{found:?}");
        let found = lookup("Thunderfury, Blessed Blade of the Windseeker");
        assert!(found[0].zh.starts_with("雷霆之怒，"), "{found:?}");
        assert!(lookup("orgrimmar").iter().any(|e| e.kind == "zone" && e.zh == "奥格瑞玛"));
    }

    #[test]
    fn plain_words_and_their_forms() {
        let found = lookup("pulled");
        assert!(found.iter().any(|e| e.en == "pull" && e.note.contains("变形")), "{found:?}");
        let found = lookup("summon");
        assert!(found.iter().any(|e| e.kind == "word" && e.zh.contains("召唤")), "{found:?}");
        assert!(lookup("the").iter().any(|e| e.kind == "word"));
    }

    #[test]
    fn words_that_start_with_it() {
        let found = lookup("summo");
        assert!(found.iter().any(|e| e.en == "summon" && !e.exact), "{found:?}");
        assert!(lookup("a").iter().all(|e| e.exact), "one letter is too short to guess from");
    }

    #[test]
    fn chinese_to_english() {
        let found = lookup("黑装备");
        assert_eq!(found[0].en, "ninja", "{found:?}");
        let found = lookup("奥格瑞玛");
        assert!(found.iter().any(|e| e.en == "Orgrimmar" && e.exact), "{found:?}");
        let found = lookup("召唤");
        assert!(found.iter().any(|e| e.en == "summon" && e.exact), "{found:?}");
        let found = lookup("雷霆之怒");
        assert!(found.iter().any(|e| e.en.starts_with("Thunderfury, ")), "{found:?}");
    }

    #[test]
    fn senses_without_labels() {
        let all: Vec<String> = senses("vt. 拉, 拖（车）\\nn. [体]暂停; 拉力").collect();
        assert_eq!(all, ["拉", "拖", "暂停", "拉力"]);
    }

    #[test]
    fn nothing_for_nothing() {
        assert!(lookup("   ").is_empty());
        assert!(lookup("zzzzqqqq").is_empty());
    }
}
