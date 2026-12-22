//! Looking a name up on Warcraft Wiki (warcraft.wiki.gg), for what the
//! guide's data does not have: Forever's new quests and dungeons, and
//! tactics. Only while a question is being answered, only if the player left
//! it on in the settings, and only the name looked up is sent.
//!
//! The wiki's text is under CC BY-SA: what an answer used is named and
//! linked next to it.

use std::time::Duration;

use serde_json::Value;

use crate::guide::Fact;

pub const SITE: &str = "https://warcraft.wiki.gg";
pub const KIND: &str = "wiki";
const SOURCE: &str = "Warcraft Wiki（英文，CC BY-SA）";
/// Characters of one page's text kept.
const MOST_TEXT: usize = 1200;
/// Pages per name.
const PAGES: usize = 2;

/// The pages that match a name best. Empty when there are none or the wiki
/// cannot be reached: the answer then does without.
pub async fn look_up(client: &reqwest::Client, site: &str, name: &str) -> Vec<Fact> {
    let url = format!(
        "{site}/api.php?action=query&generator=search&gsrsearch={}&gsrlimit={PAGES}&gsrnamespace=0&prop=revisions&rvprop=content&rvslots=main&redirects=1&format=json&formatversion=2",
        encode(name, "")
    );
    let Ok(response) = client.get(url).timeout(Duration::from_secs(8)).send().await else { return Vec::new() };
    if !response.status().is_success() {
        return Vec::new();
    }
    let Ok(text) = response.text().await else { return Vec::new() };
    serde_json::from_str::<Value>(&text).map(|v| pages(&v)).unwrap_or_default()
}

fn pages(value: &Value) -> Vec<Fact> {
    let mut found: Vec<&Value> = value.pointer("/query/pages").and_then(Value::as_array).into_iter().flatten().collect();
    found.sort_by_key(|p| p.get("index").and_then(Value::as_i64).unwrap_or(i64::MAX));
    found
        .into_iter()
        .filter_map(|page| {
            let title = page.get("title")?.as_str()?;
            let source = page.pointer("/revisions/0/slots/main/content")?.as_str()?;
            let text = plain(source);
            (!text.is_empty()).then(|| Fact {
                key: String::new(),
                kind: KIND,
                zh: String::new(),
                en: title.to_string(),
                text: match text.char_indices().nth(MOST_TEXT) {
                    Some((at, _)) => format!("{}…", &text[..at]),
                    None => text,
                },
                source: SOURCE.to_string(),
                url: page_url(title),
            })
        })
        .collect()
}

fn page_url(title: &str) -> String {
    format!("{SITE}/wiki/{}", encode(&title.replace(' ', "_"), "/:"))
}

/// Percent-encoded, but for letters, digits, "_-." and `also`.
fn encode(text: &str, also: &str) -> String {
    let mut result = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"_-.".contains(&byte) || also.as_bytes().contains(&byte) {
            result.push(byte as char);
        } else {
            result.push_str(&format!("%{byte:02X}"));
        }
    }
    result
}

/// Whether a link is one of the wiki's pages, spelled as `page_url` does.
pub fn is_page(url: &str) -> bool {
    url.strip_prefix(SITE).and_then(|u| u.strip_prefix("/wiki/")).is_some_and(|title| {
        !title.is_empty() && title.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.%/:".contains(&b))
    })
}

/// Wikitext as text: links by their words, no markup, comments, footnotes
/// or files. Infoboxes stay, since they hold levels and places.
fn plain(source: &str) -> String {
    let mut text = remove(source, "<!--", "-->");
    text = remove(&text, "<ref", "</ref>");
    let mut result = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find("[[") {
        result.push_str(&rest[..start]);
        let Some(end) = rest[start..].find("]]").map(|e| start + e) else {
            rest = &rest[start + 2..];
            break;
        };
        let link = &rest[start + 2..end];
        let lower = link.to_lowercase();
        if !(lower.starts_with("file:") || lower.starts_with("image:") || lower.starts_with("category:")) {
            result.push_str(link.rsplit('|').next().unwrap_or(link));
        }
        rest = &rest[end + 2..];
    }
    result.push_str(rest);
    let result = result.replace("'''", "").replace("''", "").replace("{{", "").replace("}}", "");
    let lines: Vec<&str> = result.lines().map(str::trim).filter(|l| !l.is_empty() && *l != "|").collect();
    lines.join("\n")
}

fn remove(text: &str, open: &str, close: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(open) {
        result.push_str(&rest[..start]);
        let after = &rest[start..];
        // "<ref name=x />" closes itself.
        let own_end = after.find('>').filter(|e| open == "<ref" && after[..*e].ends_with('/')).map(|e| e + 1);
        let Some(end) = own_end.or_else(|| after.find(close).map(|e| e + close.len())) else { return result };
        rest = &after[end..];
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wikitext_becomes_text() {
        let source = "<!-- note -->{{Infobox zone\n| name = Riverglades\n| level = 36-44\n}}\n'''Riverglades''' is a [[zone]] in [[Kalimdor|the west]].<ref>x</ref><ref name=\"a\" /> New.\n[[File:a.jpg|thumb|x]]\n[[Category:Zones]]\n";
        assert_eq!(plain(source), "Infobox zone\n| name = Riverglades\n| level = 36-44\nRiverglades is a zone in the west. New.");
        assert_eq!(plain("open [[link"), "open link");
        assert_eq!(plain("a <!-- never closed"), "a");
    }

    #[test]
    fn best_match_first_with_a_link_that_may_be_opened() {
        let page = |index: i64, title: &str| json!({"index":index,"title":title,"revisions":[{"slots":{"main":{"content":"x"}}}]});
        let found = pages(&json!({"query":{"pages":[page(2, "B"), page(1, "Krol'dok Stronghold"), {"title":"no text","index":0}]}}));
        assert_eq!(found.iter().map(|f| f.en.as_str()).collect::<Vec<_>>(), ["Krol'dok Stronghold", "B"]);
        assert_eq!(found[0].url, "https://warcraft.wiki.gg/wiki/Krol%27dok_Stronghold");
        assert!(is_page(&found[0].url));
        assert!(pages(&json!({"batchcomplete": true})).is_empty());
    }

    #[test]
    fn only_wiki_pages_are_opened() {
        for bad in ["https://warcraft.wiki.gg/", "https://warcraft.wiki.gg/wiki/", "https://warcraft.wiki.gg.evil.example/wiki/A", "https://warcraft.wiki.gg/wiki/A&calc", "https://warcraft.wiki.gg/wiki/A\"b", "http://warcraft.wiki.gg/wiki/A"] {
            assert!(!is_page(bad), "{bad}");
        }
    }
}
