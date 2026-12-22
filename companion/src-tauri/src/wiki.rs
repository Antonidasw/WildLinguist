//! Looking a name up on Warcraft Wiki (warcraft.wiki.gg), for what the
//! guide's data does not have: Forever's new quests and dungeons, and
//! tactics. Only while a question is being answered, only if the player
//! turned it on, and only the name looked up is sent.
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
/// Pages per name kept, and searched to find Forever's own among them.
const PAGES: usize = 2;
const SEARCHED: usize = 8;
/// How the text of a page about Forever itself starts.
pub const FOREVER: &str = "(WoW: Forever only)";

/// The pages that match a name best. Empty when there are none or the wiki
/// cannot be reached: the answer then does without.
pub async fn look_up(client: &reqwest::Client, site: &str, name: &str) -> Vec<Fact> {
    let url = format!(
        "{site}/api.php?action=query&generator=search&gsrsearch={}&gsrlimit={SEARCHED}&gsrnamespace=0&prop=revisions&rvprop=content&rvslots=main&redirects=1&format=json&formatversion=2",
        encode(name, "")
    );
    let Ok(response) = client.get(url).timeout(Duration::from_secs(8)).send().await else { return Vec::new() };
    if !response.status().is_success() {
        return Vec::new();
    }
    let Ok(text) = response.text().await else { return Vec::new() };
    serde_json::from_str::<Value>(&text).map(|v| pages(&v, name)).unwrap_or_default()
}

fn pages(value: &Value, name: &str) -> Vec<Fact> {
    let mut found: Vec<&Value> = value.pointer("/query/pages").and_then(Value::as_array).into_iter().flatten().collect();
    let source = |page: &Value| page.pointer("/revisions/0/slots/main/content").and_then(Value::as_str).unwrap_or("").to_string();
    // Pages of that very name, like "Ruins of Lordaeron (instance)", before
    // others, and Forever's own before the other versions'.
    let named = |page: &Value| {
        let title = page.get("title").and_then(Value::as_str).unwrap_or("");
        title.split(" (").next().unwrap_or(title).eq_ignore_ascii_case(name.trim())
    };
    let forever = |source: &str| source.to_lowercase().contains("{{forever only");
    found.sort_by_key(|p| (!named(p), !forever(&source(p)), p.get("index").and_then(Value::as_i64).unwrap_or(i64::MAX)));
    found
        .into_iter()
        .filter_map(|page| {
            let title = page.get("title")?.as_str()?;
            let source = source(page);
            let mut text = plain(&source);
            // Trading cards share the names of what they show.
            if text.is_empty() || source.contains("{{Tcg") || source.contains("{{TCG") {
                return None;
            }
            if forever(&source) {
                text = format!("{FOREVER}\n{text}");
            }
            Some(Fact {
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
        .take(PAGES)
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
/// or files, and none of the lore. Infoboxes stay, since they hold levels
/// and places.
fn plain(source: &str) -> String {
    let text = remove(source, "<!--", "-->");
    let text = remove(&text, "<ref", "</ref>");
    let text = templates(&links(&text)).replace("'''", "").replace("''", "").replace("&nbsp;", " ").replace("__NOTOC__", "");
    let mut lines: Vec<String> = Vec::new();
    // The depth of the heading whose section is being left out.
    let mut skipped: Option<usize> = None;
    for line in text.lines().map(str::trim) {
        let depth = line.len() - line.trim_start_matches('=').len();
        if depth >= 2 && line.len() > 2 * depth && line.ends_with("==") {
            if skipped.is_none_or(|s| depth <= s) {
                let title = line.trim_matches('=').trim().to_lowercase();
                skipped = LORE.contains(&title.as_str()).then_some(depth);
            }
            if skipped.is_none() {
                lines.push(format!("{}:", line.trim_matches('=').trim()));
            }
            continue;
        }
        // The markup of tables, too.
        if skipped.is_some() || line.is_empty() || ["{|", "|-", "|}", "||", "----"].iter().any(|mark| line.starts_with(mark)) {
            continue;
        }
        if let Some((name, value)) = line.strip_prefix('|').and_then(|l| l.split_once('=')) {
            let (name, value) = (name.trim(), value.trim());
            if !value.is_empty() && !DULL.contains(&name) {
                lines.push(format!("{name}: {}", value.replace("<br/>", ", ").replace("<br>", ", ")));
            }
        } else if line != "|" && line != "{{" && line != "}}" {
            lines.push(line.replace("{{", "").replace("}}", "").replace("<br/>", " ").replace("<br>", " "));
        }
    }
    // A heading with nothing left under it says nothing.
    let kept = lines.iter().enumerate().filter(|(i, l)| !l.ends_with(':') || lines.get(i + 1).is_some_and(|next| !next.ends_with(':')));
    kept.map(|(_, l)| l.as_str()).collect::<Vec<_>>().join("\n")
}

/// Sections that do not help to play.
const LORE: &[&str] = &[
    "history", "background", "biography", "lore", "development", "patch changes", "external links", "references", "gallery", "media",
    "videos", "trivia", "see also", "in the rpg", "in other media", "in hearthstone", "speculation", "completion", "progress", "quotes",
];

/// Infobox lines that do not either.
const DULL: &[&str] = &[
    "image", "ss", "caption", "icon", "id", "itemid", "sellprice", "gender", "languages", "faiths", "relatives", "mentors", "companions",
    "races", "fraces", "frulers", "fleader", "fleaders", "faffiliation", "foccupation", "theater", "ftheater", "aka", "status",
];

/// Links by their words; files, whose captions hold links of their own, and
/// categories not at all.
fn links(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(end) = rest.find("]]") {
        result.push_str(&rest[..end]);
        rest = &rest[end + 2..];
        let Some(start) = result.rfind("[[") else { continue };
        let link = result.split_off(start);
        let link = &link[2..];
        let lower = link.trim_start_matches(':').to_lowercase();
        if !["file:", "image:", "category:"].iter().any(|kind| lower.starts_with(kind)) {
            result.push_str(link.rsplit('|').next().unwrap_or(link));
        }
    }
    result.push_str(rest);
    result.replace("[[", "")
}

/// Templates within a line by what they are given: {{co|70.4|11.4|Undercity}}
/// becomes "Undercity 70.4, 11.4". Those over several lines are infoboxes,
/// left to `plain`.
fn templates(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(end) = rest.find("}}") {
        result.push_str(&rest[..end]);
        rest = &rest[end + 2..];
        let start = result.rfind("{{").filter(|s| !result[*s..].contains('\n'));
        let Some(start) = start else {
            result.push('\n');
            continue;
        };
        let inner = result.split_off(start);
        let mut parts = inner[2..].split('|').map(str::trim);
        let name = parts.next().unwrap_or("").to_lowercase();
        let given: Vec<&str> = parts.filter(|p| !p.is_empty() && !p.split_once('=').is_some_and(|(k, _)| k.chars().all(|c| c.is_ascii_alphanumeric()))).collect();
        match (name.as_str(), given.as_slice()) {
            ("co" | "coords", [x, y, place, ..]) => result.push_str(&format!("{place} {x}, {y}")),
            // Notes for readers of the wiki, and pictures of a race.
            ("about" | "for" | "distinguish" | "ss" | "raceicon", _) => {}
            // Which version of the game: said by `pages`.
            (name, _) if name.ends_with(" only") => {}
            (_, given) => result.push_str(&given.join(" ")),
        }
    }
    result.push_str(rest);
    result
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
        assert_eq!(plain(source), "Infobox zone\nname: Riverglades\nlevel: 36-44\nRiverglades is a zone in the west. New.");
        assert_eq!(plain("open [[link"), "open link");
        assert_eq!(plain("a <!-- never closed"), "a");
        assert_eq!(plain("}} a {{open"), "a open");
        assert_eq!(plain("[[File:a.jpg|thumb|The door in [[Ruins|the ruins]]]]\nGo in. ]]"), "Go in.");
        assert_eq!(plain("{| class=\"x\"\n! Level\n|-\n| 40-45\n|}"), "! Level\n| 40-45");
    }

    #[test]
    fn places_stay_and_lore_goes() {
        let source = "{{Forever only|instance}}\n{{Infobox instance\n|name=Ruins\n|ss=a.jpg\n|loc=Above {{co|70.4|11.4|Undercity (Forever)}}\n|race=\n}}\n==Getting there==\nNorth of {{c|Tirisfal Glades}}.\n==History==\nOld kings.\n===More===\nOlder ones.\n==Bosses==\n===Patch changes===\nx\n==Loot==\n{{Loot|rare|Crown|icon=y}}";
        assert_eq!(plain(source), "Infobox instance\nname: Ruins\nloc: Above Undercity (Forever) 70.4, 11.4\nGetting there:\nNorth of Tirisfal Glades.\nLoot:\nrare Crown");
    }

    #[test]
    fn forevers_own_pages_come_first() {
        let page = |index: i64, title: &str, text: &str| json!({"index":index,"title":title,"revisions":[{"slots":{"main":{"content":text}}}]});
        let found = json!({"query":{"pages":[
            page(1, "Ruins of Lordaeron", "A capital."),
            page(2, "Ruins (Timewalkers)", "{{Tcgcard\n|name=Ruins}}"),
            page(3, "Ruins of Lordaeron (instance)", "{{Forever only|instance}}\nA dungeon."),
            page(4, "Crown", "{{Forever only|item}}\nA crown."),
        ]}});
        let texts = |name: &str| pages(&found, name).into_iter().map(|f| f.text).collect::<Vec<_>>();
        assert_eq!(texts("Ruins of lordaeron"), ["(WoW: Forever only)\nA dungeon.", "A capital."]);
        // By another name: Forever's own.
        assert_eq!(texts("the ruins"), ["(WoW: Forever only)\nA dungeon.", "(WoW: Forever only)\nA crown."]);
    }

    #[test]
    fn best_match_first_with_a_link_that_may_be_opened() {
        let page = |index: i64, title: &str| json!({"index":index,"title":title,"revisions":[{"slots":{"main":{"content":"x"}}}]});
        let found = pages(&json!({"query":{"pages":[page(2, "B"), page(1, "Krol'dok Stronghold"), {"title":"no text","index":0}]}}), "krol'dok");
        assert_eq!(found.iter().map(|f| f.en.as_str()).collect::<Vec<_>>(), ["Krol'dok Stronghold", "B"]);
        assert_eq!(found[0].url, "https://warcraft.wiki.gg/wiki/Krol%27dok_Stronghold");
        assert!(is_page(&found[0].url));
        assert!(pages(&json!({"batchcomplete": true}), "x").is_empty());
    }

    /// What the real wiki gives: `cargo test real_wiki -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "goes to warcraft.wiki.gg"]
    async fn real_wiki() {
        // The wiki turns away clients that send no name.
        let client = reqwest::Client::builder().user_agent("game-companion/1.0").build().unwrap();
        for name in ["Edwin VanCleef", "Ruins of Lordaeron", "Riverglades", "The Defias Brotherhood", "Cruel Barb", "Krol'dok Stronghold", "Foul Matriarch", "Mad Marrius"] {
            println!("######## {name}");
            for fact in look_up(&client, SITE, name).await {
                println!("== {} {}\n{}\n", fact.en, fact.url, fact.text);
            }
        }
    }

    #[test]
    fn only_wiki_pages_are_opened() {
        for bad in ["https://warcraft.wiki.gg/", "https://warcraft.wiki.gg/wiki/", "https://warcraft.wiki.gg.evil.example/wiki/A", "https://warcraft.wiki.gg/wiki/A&calc", "https://warcraft.wiki.gg/wiki/A\"b", "http://warcraft.wiki.gg/wiki/A"] {
            assert!(!is_page(bad), "{bad}");
        }
    }
}
