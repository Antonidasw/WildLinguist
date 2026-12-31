//! Keyword alerts: words the player watches for in chat, such as "UBRS" or
//! "黑莲花". Official names and slang match in both languages.

use crate::glossary::{hints_for_chinese, hints_for_english, is_cjk};

/// The first keyword that occurs in a message.
pub fn find(keywords: &[String], body: &str) -> Option<String> {
    keywords.iter().find(|k| forms(k).iter().any(|form| occurs(form, body))).cloned()
}

/// A keyword and what it is called in the other language.
fn forms(keyword: &str) -> Vec<String> {
    let mut forms = vec![keyword.to_string()];
    for hint in hints_for_english(keyword, 3) {
        if hint.en.eq_ignore_ascii_case(keyword) {
            // One character is too often part of an ordinary word.
            forms.extend(hint.zh.split('/').map(str::trim).filter(|z| z.chars().count() >= 2).map(String::from));
        }
    }
    for hint in hints_for_chinese(keyword, 6) {
        if hint.zh == keyword {
            forms.push(hint.en);
        }
    }
    forms
}

/// Chinese anywhere; English as whole words.
fn occurs(form: &str, body: &str) -> bool {
    if form.chars().any(is_cjk) {
        let solid: String = body.chars().filter(|c| !c.is_whitespace()).collect();
        return solid.contains(form);
    }
    let (form, body) = (fold(form), fold(body));
    if form.is_empty() {
        return false;
    }
    let in_word = |c: char| c.is_alphanumeric() && !is_cjk(c);
    body.match_indices(&form).any(|(at, found)| {
        !body[..at].chars().next_back().is_some_and(in_word) && !body[at + found.len()..].chars().next().is_some_and(in_word)
    })
}

/// Lower case, with what text recognition mixes up made the same.
fn fold(text: &str) -> String {
    text.trim().to_lowercase().replace("ij", "u").replace(['l', '1', '|'], "i").replace('0', "o")
}

/// Whether a channel is one of the public, numbered ones, like "2. 交易".
pub fn is_public(channel: Option<&str>) -> bool {
    let start = channel.unwrap_or("").trim_start();
    let digits = start.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && start[digits..].trim_start().starts_with(['.', '．', '·']) || is_everyones(channel)
}

/// Whether a channel is one that everybody is in. Channels that players make
/// have a number too, and may be for a few friends.
pub fn is_everyones(channel: Option<&str>) -> bool {
    const NAMES: [&str; 8] = ["综合", "交易", "寻求组队", "防务", "世界", "General", "Trade", "LookingForGroup"];
    channel.is_some_and(|channel| NAMES.iter().any(|n| channel.contains(n)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords() {
        let hit = |keyword: &str, body: &str| find(&[keyword.to_string()], body).is_some();
        assert!(hit("ubrs", "LFM UBRS need heals"));
        assert!(hit("UBRS", "LFM IJBRS(黑上) need heals"));
        assert!(hit("UBRS", "黑上来个奶"));
        assert!(!hit("UBRS", "SUBRSX"));
        assert!(!hit("MC", "mcdonalds"));
        assert!(hit("黑莲花", "WTS Black Lotus 50g"));
        assert!(hit("黑莲花", "WTS [黑莲花] 50g"));
        assert!(!hit("黑莲花", "WTS Arcanite Bar"));
        assert!(find(&[], "anything").is_none());
    }

    #[test]
    fn public_channels() {
        assert!(is_public(Some("2. 交易 - 暴风城")));
        assert!(is_public(Some("l· 综合")));
        assert!(!is_public(Some("小队")));
        assert!(!is_public(Some("公会")));
        assert!(!is_public(None));
        assert!(is_public(Some("5. 朋友群")));
        assert!(!is_everyones(Some("5. 朋友群")));
        assert!(is_everyones(Some("2. 交易 - 暴风城")));
        assert!(!is_everyones(None));
    }
}
