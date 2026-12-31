//! Translations worth keeping: what the AI made of lines in public channels,
//! where the same offers and searches come by all evening. Seen again, a line
//! is shown at once and costs nothing.
//!
//! Kept in translations.json in the app's config folder, on this computer
//! only. Whispers, party and guild chat and players' own channels are never in
//! it, nor who said what.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::config::{Settings, ASSIST};
use crate::keywords::is_everyones;
use crate::pipeline::ChatLine;
use crate::prompts;

/// About 2.5 MB. Beyond it, those not seen for longest go.
const MOST: usize = 10_000;
/// How many go at once, so that it is not done for every line.
const SPARE: usize = 500;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Entry {
    zh: String,
    /// When it was last seen, in seconds since 1970.
    at: u64,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Counts {
    /// When counting began, in seconds since 1970.
    pub since: u64,
    /// Lines in another language than Chinese.
    pub lines: u64,
    /// Of these, translated from glossary/phrases.txt…
    pub phrases: u64,
    /// …and from here.
    pub known: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    counts: Counts,
    /// By who translated (made_by), then by line (key).
    translations: BTreeMap<String, HashMap<String, Entry>>,
}

#[derive(Default)]
struct Inside {
    saved: Saved,
    /// Something is not on disk yet; and whether a save is on its way.
    changed: bool,
    saving: bool,
}

pub struct Known {
    path: PathBuf,
    inside: Mutex<Inside>,
}

/// For the settings page.
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct KnownView {
    #[serde(flatten)]
    counts: Counts,
    kept: usize,
}

/// Who a translation is by. Another model, another mode or new instructions
/// for the AI would make something else of the same line.
pub fn made_by(settings: &Settings) -> String {
    let system = if settings.mode == ASSIST { prompts::ASSIST_SYSTEM } else { prompts::TRANSLATE_SYSTEM };
    // FNV-1a: the same in every version of the app.
    let instructions = system.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    let model = settings.provider_settings(&settings.provider).model;
    format!("{} {} {model} {instructions:x}", settings.mode, settings.provider)
}

/// What a line is kept under; None if it is not to be kept: not from a public
/// channel, or so short that it depends on what was said before.
fn key(line: &ChatLine) -> Option<String> {
    // Without a name that was read, the name may be in the text.
    if !is_everyones(line.channel.as_deref()) || line.author.is_none() {
        return None;
    }
    // A link says what it is about; without one it takes a few words more.
    let mut links = 0;
    let mut words = 0;
    for (i, part) in line.body.split(['[', ']']).enumerate() {
        if i % 2 == 1 {
            links += 1;
        } else {
            words += part.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).count();
        }
    }
    (if links > 0 { words >= 1 } else { words >= 4 }).then(|| same_text(&line.body))
}

/// Lower case, and spaces only where they separate two words or numbers:
/// text recognition is not sure of the others. Everything else must be the
/// same, above all the numbers.
fn same_text(text: &str) -> String {
    let mut same = String::new();
    let mut space = false;
    for c in text.trim().chars() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space && c.is_alphanumeric() && same.chars().next_back().is_some_and(char::is_alphanumeric) {
            same.push(' ');
        }
        space = false;
        same.extend(c.to_lowercase());
    }
    same
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Saved {
    fn kept(&self) -> usize {
        self.translations.values().map(HashMap::len).sum()
    }

    fn drop_oldest(&mut self, most: usize, spare: usize) {
        if self.kept() <= most {
            return;
        }
        let mut times: Vec<u64> = self.translations.values().flat_map(|t| t.values().map(|e| e.at)).collect();
        times.sort_unstable();
        let too_many = times.len() - most.saturating_sub(spare);
        let last = times[too_many - 1];
        // Of those seen in the same second as the last to go, no more than
        // needed.
        let mut left = too_many - times.partition_point(|at| *at < last);
        for translations in self.translations.values_mut() {
            translations.retain(|_, entry| {
                let goes = entry.at < last || entry.at == last && left > 0;
                left -= usize::from(goes && entry.at == last);
                !goes
            });
        }
        self.translations.retain(|_, t| !t.is_empty());
    }
}

impl Known {
    pub fn load(path: PathBuf) -> Known {
        let saved = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Known { path, inside: Mutex::new(Inside { saved, ..Inside::default() }) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inside> {
        self.inside.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The Chinese for a line translated before.
    pub fn recall(&self, by: &str, line: &ChatLine) -> Option<String> {
        let key = key(line)?;
        let mut inside = self.lock();
        let entry = inside.saved.translations.get_mut(by)?.get_mut(&key)?;
        entry.at = now();
        let zh = entry.zh.clone();
        inside.changed = true;
        Some(zh)
    }

    /// Keeps what the AI made of a line, if it is one to keep. "" says that
    /// there is nothing to explain in AI 辅助, which is worth knowing; as a
    /// translation it is only a line the AI could not read.
    pub fn keep(&self, by: &str, line: &ChatLine, zh: &str) {
        let Some(key) = key(line).filter(|_| !zh.is_empty() || by.starts_with(ASSIST)) else { return };
        let mut inside = self.lock();
        inside.saved.translations.entry(by.to_string()).or_default().insert(key, Entry { zh: zh.to_string(), at: now() });
        inside.saved.drop_oldest(MOST, SPARE);
        inside.changed = true;
    }

    /// Counts lines, and how many of them needed no AI.
    pub fn count(&self, lines: usize, phrases: usize, known: usize) {
        let mut inside = self.lock();
        let counts = &mut inside.saved.counts;
        if counts.since == 0 {
            counts.since = now();
        }
        counts.lines += lines as u64;
        counts.phrases += phrases as u64;
        counts.known += known as u64;
        inside.changed = true;
    }

    pub fn view(&self) -> KnownView {
        let inside = self.lock();
        KnownView { counts: inside.saved.counts, kept: inside.saved.kept() }
    }

    /// Forgets everything, on disk too.
    pub fn clear(&self) -> Result<(), String> {
        let mut inside = self.lock();
        inside.saved = Saved::default();
        inside.changed = false;
        for path in [self.path.clone(), self.path.with_extension("json.tmp")] {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("删不掉 {}：{e}", path.display())),
                _ => {}
            }
        }
        Ok(())
    }

    /// Whether the caller is to save in a while: once for all that changes
    /// until then.
    pub fn save_wanted(&self) -> bool {
        let mut inside = self.lock();
        let wanted = inside.changed && !inside.saving;
        inside.saving |= wanted;
        wanted
    }

    /// Writes what has changed. Not worth failing a translation for.
    pub fn save(&self) {
        let mut inside = self.lock();
        inside.saving = false;
        if !inside.changed {
            return;
        }
        if let (Some(folder), Ok(text)) = (self.path.parent(), serde_json::to_string(&inside.saved)) {
            let temporary = self.path.with_extension("json.tmp");
            let _ = std::fs::create_dir_all(folder);
            if std::fs::write(&temporary, text).is_ok() && std::fs::rename(&temporary, &self.path).is_ok() {
                inside.changed = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::FULL;

    fn line(channel: Option<&str>, body: &str) -> ChatLine {
        ChatLine {
            id: 1,
            region: "r".into(),
            time: None,
            channel: channel.map(String::from),
            author: Some("Bob".into()),
            body: body.into(),
            keyword: None,
            channel_color: None,
            author_color: None,
            link_colors: Vec::new(),
        }
    }

    fn trade(body: &str) -> ChatLine {
        line(Some("2. 交易"), body)
    }

    fn known() -> Known {
        Known::load(std::env::temp_dir().join(format!("wl-known-{}.json", crate::config::new_id(0))))
    }

    #[test]
    fn the_same_line_again() {
        let known = known();
        known.keep("m", &trade("WTS [Black Lotus] 50g, no lowballers"), "卖黑莲花");
        let recall = |body: &str| known.recall("m", &trade(body));
        assert_eq!(recall("WTS [Black Lotus] 50g, no lowballers").as_deref(), Some("卖黑莲花"));
        // Another player's, and as text recognition may read it.
        assert_eq!(recall("wts  [Black Lotus]50g,no lowballers ").as_deref(), Some("卖黑莲花"));
        // Another price, item or word.
        assert_eq!(recall("WTS [Black Lotus] 5g, no lowballers"), None);
        assert_eq!(recall("WTS [Black Lotus] 5 0g, no lowballers"), None);
        assert_eq!(recall("WTS [Arcanite Bar] 50g, no lowballers"), None);
        assert_eq!(recall("WTB [Black Lotus] 50g, no lowballers"), None);
        // By another model, or in another mode.
        assert_eq!(known.recall("n", &trade("WTS [Black Lotus] 50g, no lowballers")), None);
    }

    #[test]
    fn numbers_stay_apart() {
        assert_ne!(same_text("LF 1 50g"), same_text("LF 150g"));
        assert_ne!(same_text("50 g"), same_text("5 0g"));
        assert_ne!(same_text("1.5g"), same_text("15g"));
        assert_ne!(same_text("l0g"), same_text("10g"));
        assert_eq!(same_text("  WTS   [A B] , 5g"), "wts[a b],5g");
    }

    #[test]
    fn only_public_lines_that_say_something() {
        let known = known();
        let text = "need a tank for the last boss";
        for channel in [None, Some("小队"), Some("公会"), Some("团队"), Some("Party"), Some("官员"), Some("5. 朋友群")] {
            known.keep("m", &line(channel, text), "x");
        }
        known.keep("m", &ChatLine { author: None, ..trade(text) }, "x");
        for short in ["ok", "inc", "WTS boost pst", "[Black Lotus]"] {
            known.keep("m", &trade(short), "x");
        }
        assert_eq!(known.view().kept, 0, "{:?}", known.lock().saved.translations);
        known.keep("m", &trade(text), "x");
        known.keep("m", &trade("WTS [黑莲花]"), "x");
        assert_eq!(known.view().kept, 2);
    }

    #[test]
    fn nothing_to_say_is_an_answer_in_assist() {
        let known = known();
        let text = trade("does anyone know the way there");
        known.keep("full m", &text, "");
        assert_eq!(known.recall("full m", &text), None);
        known.keep("assist m", &text, "");
        assert_eq!(known.recall("assist m", &text).as_deref(), Some(""));
    }

    #[test]
    fn who_translated() {
        let settings = Settings::default();
        let by = made_by(&settings);
        assert!(by.starts_with("full anthropic claude"), "{by}");
        let mut other = settings.clone();
        other.mode = ASSIST.into();
        assert_ne!(made_by(&other), by);
        let mut other = settings.clone();
        other.providers.insert("anthropic".into(), crate::config::ProviderSettings { model: "x".into(), ..Default::default() });
        assert_ne!(made_by(&other), by);
        assert_eq!(settings.mode, FULL);
    }

    #[test]
    fn the_oldest_go() {
        let mut saved = Saved::default();
        for i in 0..20_u64 {
            let by = if i % 2 == 0 { "a" } else { "b" };
            saved.translations.entry(by.into()).or_default().insert(format!("line {i}"), Entry { zh: String::new(), at: i / 4 });
        }
        saved.drop_oldest(20, 5);
        assert_eq!(saved.kept(), 20);
        saved.drop_oldest(19, 5);
        assert_eq!(saved.kept(), 14);
        // Four of second 0 and two of second 1.
        let of_second = |at: u64| saved.translations.values().flat_map(|t| t.values()).filter(|e| e.at == at).count();
        assert_eq!((of_second(0), of_second(1), of_second(2)), (0, 2, 4));
    }

    #[test]
    fn saving_and_clearing() {
        let known = known();
        let offer = trade("WTS [Black Lotus] 50g, no lowballers");
        assert!(!known.save_wanted());
        known.keep("m", &offer, "卖黑莲花");
        known.count(3, 1, 1);
        // One save for all that changes until it is done.
        assert!(known.save_wanted());
        assert!(!known.save_wanted());
        known.save();
        assert!(!known.save_wanted());

        let again = Known::load(known.path.clone());
        assert_eq!(again.recall("m", &offer).as_deref(), Some("卖黑莲花"));
        let KnownView { counts, kept } = again.view();
        assert_eq!((counts.lines, counts.phrases, counts.known, kept), (3, 1, 1, 1));
        assert!(!std::fs::read_to_string(&known.path).unwrap().contains("Bob"));

        again.clear().unwrap();
        assert!(!known.path.exists());
        assert_eq!(again.recall("m", &offer), None);
        assert_eq!(again.view(), KnownView { counts: Counts::default(), kept: 0 });
        // Clearing what is not there is no error.
        again.clear().unwrap();
        again.save();
        assert!(!known.path.exists());
    }
}
