//! Settings, kept as settings.json in the app's config folder. API keys are
//! not in it: they are in the system keychain (see secrets.rs).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::guide::Character;
use crate::providers;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProviderSettings {
    pub base_url: String,
    pub model: String,
    /// The model for 问伴侣; "": the same one. Translation wants a fast
    /// model, advice a clever one.
    pub ask_model: String,
}

/// A part of the screen to translate, in global screen points (the
/// coordinates macOS uses for windows, top-left of the main display at 0,0).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Region {
    pub id: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub enabled: bool,
    /// The scale of the screen it was framed on (1.5 at 150 %). Windows
    /// counts in pixels, and a point is a different number of pixels on
    /// screens of different scales: x, y, width and height times this are
    /// where the region is. None for regions framed before it was kept.
    pub scale: Option<f64>,
}

impl Default for Region {
    fn default() -> Self {
        Region {
            id: String::new(),
            name: "聊天框".into(),
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            enabled: true,
            scale: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Overlay {
    /// Window position and size in global screen points; None until moved.
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: f64,
    pub height: f64,
    pub font_size: u32,
    /// Seconds before a line fades out; 0 keeps lines.
    pub fade_seconds: u32,
    /// Locked: clicks go through to the game, and it cannot be moved.
    pub locked: bool,
    pub show_original: bool,
}

impl Default for Overlay {
    fn default() -> Self {
        Overlay {
            x: None,
            y: None,
            width: 460.0,
            height: 280.0,
            font_size: 15,
            fade_seconds: 45,
            locked: false,
            show_original: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// The id of a provider preset (providers::PRESETS).
    pub provider: String,
    /// How much help with incoming chat: one of MODES.
    pub mode: String,
    /// Base URL and model per provider id, as changed by the user.
    pub providers: BTreeMap<String, ProviderSettings>,
    pub reply_hotkey: String,
    pub pause_hotkey: String,
    pub ask_hotkey: String,
    /// Who the advice is for.
    pub character: Character,
    /// Whether 问伴侣 may look names up on Warcraft Wiki.
    pub wiki: bool,
    /// Whether opening 问伴侣 takes a look at the game's screen (look.rs).
    pub look_on_open: bool,
    /// Whether the AI gets a picture of the screen for that; else only the
    /// text read off it on this computer.
    pub look_picture: bool,
    /// The player has agreed to either going to the AI. Asked for the first
    /// time they open 问伴侣; until then nothing of the screen is sent.
    pub look_agreed: bool,
    /// The player's character names, so their own lines are not translated.
    pub player_names: Vec<String>,
    /// Words to watch for in chat; messages with one stand out.
    pub keywords: Vec<String>,
    /// With keywords: skip public channels' messages that have none.
    pub keywords_only: bool,
    pub regions: Vec<Region>,
    /// How often the regions are glanced at, in milliseconds; they are read
    /// only when that finds a change. (Earlier versions kept `interval_ms`,
    /// how often they were read: a different thing, so it is not carried
    /// over.)
    pub scan_ms: u64,
    /// Earlier lines sent with each batch, so the AI knows the conversation.
    pub context_lines: usize,
    /// Whether translations of lines in public channels are kept, for when
    /// the same line comes by again (known.rs).
    pub keep_translations: bool,
    pub overlay: Overlay,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            provider: "anthropic".into(),
            mode: FULL.into(),
            providers: BTreeMap::new(),
            reply_hotkey: "Alt+T".into(),
            pause_hotkey: "Alt+Shift+T".into(),
            ask_hotkey: "Alt+G".into(),
            character: Character::default(),
            wiki: false,
            look_on_open: true,
            look_picture: true,
            look_agreed: false,
            player_names: Vec::new(),
            keywords: Vec::new(),
            keywords_only: true,
            regions: Vec::new(),
            scan_ms: 250,
            context_lines: 8,
            keep_translations: true,
            overlay: Overlay::default(),
        }
    }
}

/// Every line is translated by the AI.
pub const FULL: &str = "full";
/// For players who read some English: the AI says what a message is after
/// and how it is meant, and leaves out what needs no help.
pub const ASSIST: &str = "assist";
/// No chat is read and no AI is used: the overlay is a box to look words up
/// in (dictionary.rs).
pub const DICTIONARY: &str = "dictionary";
pub const MODES: [(&str, &str); 3] = [(FULL, "全翻译"), (ASSIST, "AI 辅助（讲意图和语气）"), (DICTIONARY, "词典辅助（查词，不用 AI）")];

pub const MIN_SCAN_MS: u64 = 100;
pub const MAX_SCAN_MS: u64 = 1000;
/// How often regions that have not changed for a while are glanced at.
pub const IDLE_SCAN_MS: u64 = 500;

impl Settings {
    /// Base URL and model for a provider: the user's, or the preset's.
    pub fn provider_settings(&self, id: &str) -> ProviderSettings {
        let preset = providers::preset(id);
        let saved = self.providers.get(id);
        let pick = |saved: Option<&String>, default: &str| match saved {
            Some(value) if !value.trim().is_empty() => value.trim().to_string(),
            _ => default.to_string(),
        };
        ProviderSettings {
            base_url: pick(saved.map(|s| &s.base_url), preset.map(|p| p.base_url).unwrap_or("")),
            model: pick(saved.map(|s| &s.model), preset.map(|p| p.model).unwrap_or("")),
            ask_model: saved.map(|s| s.ask_model.trim().to_string()).unwrap_or_default(),
        }
    }

    /// Whether chat is read off the screen: not while words are looked up.
    pub fn reads_chat(&self) -> bool {
        self.mode != DICTIONARY
    }

    /// Whether clicks go through the overlay. Never while it is a box to
    /// look words up in.
    pub fn overlay_locked(&self) -> bool {
        self.overlay.locked && self.reads_chat()
    }

    /// Puts values back in range after loading or editing.
    pub fn normalize(&mut self) {
        if providers::preset(&self.provider).is_none() {
            self.provider = Settings::default().provider;
        }
        if !MODES.iter().any(|(id, _)| *id == self.mode) {
            self.mode = FULL.into();
        }
        self.scan_ms = self.scan_ms.clamp(MIN_SCAN_MS, MAX_SCAN_MS);
        self.context_lines = self.context_lines.min(30);
        self.character.normalize();
        self.overlay.font_size = self.overlay.font_size.clamp(10, 36);
        self.overlay.width = self.overlay.width.clamp(200.0, 4000.0);
        self.overlay.height = self.overlay.height.clamp(80.0, 4000.0);
        self.player_names = self
            .player_names
            .iter()
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .collect();
        self.keywords = self.keywords.iter().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect();
        let mut seen = std::collections::HashSet::new();
        self.regions.retain(|r| r.width >= 20.0 && r.height >= 10.0);
        for (i, region) in self.regions.iter_mut().enumerate() {
            if region.id.is_empty() || !seen.insert(region.id.clone()) {
                region.id = new_id(i);
                seen.insert(region.id.clone());
            }
            if region.name.trim().is_empty() {
                region.name = format!("区域 {}", i + 1);
            }
            region.scale = region.scale.filter(|s| (0.5..=8.0).contains(s));
        }
    }
}

pub fn new_id(salt: usize) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("r{:x}{:x}", nanos, salt)
}

pub fn path(config_dir: &Path) -> PathBuf {
    config_dir.join("settings.json")
}

/// Loads the settings; defaults if there are none or they cannot be read.
pub fn load(config_dir: &Path) -> Settings {
    let mut settings = std::fs::read_to_string(path(config_dir))
        .ok()
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
        .unwrap_or_default();
    settings.normalize();
    settings
}

/// Saves the settings; written to a temporary file first so a crash cannot
/// leave half a file.
pub fn save(config_dir: &Path, settings: &Settings) -> Result<(), String> {
    std::fs::create_dir_all(config_dir).map_err(|e| format!("建不了设置文件夹：{e}"))?;
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    let target = path(config_dir);
    let temporary = target.with_extension("json.tmp");
    std::fs::write(&temporary, text).map_err(|e| format!("设置保存失败：{e}"))?;
    std::fs::rename(&temporary, &target).map_err(|e| format!("设置保存失败：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_file_keeps_defaults() {
        let settings: Settings = serde_json::from_str(r#"{"provider":"deepseek","overlay":{"font_size":20}}"#).unwrap();
        assert_eq!(settings.provider, "deepseek");
        assert_eq!(settings.overlay.font_size, 20);
        assert_eq!(settings.overlay.fade_seconds, 45);
        assert_eq!(settings.reply_hotkey, "Alt+T");
    }

    #[test]
    fn the_old_reading_interval_is_not_the_glance_interval() {
        let settings: Settings = serde_json::from_str(r#"{"interval_ms":1500}"#).unwrap();
        assert_eq!(settings.scan_ms, Settings::default().scan_ms);
    }

    #[test]
    fn normalize_fixes_values() {
        let mut settings = Settings {
            provider: "nobody".into(),
            mode: "none".into(),
            scan_ms: 1,
            player_names: vec![" Bob ".into(), "".into()],
            regions: vec![
                Region { width: 300.0, height: 200.0, scale: Some(1.5), ..Region::default() },
                Region { width: 300.0, height: 200.0, name: " ".into(), scale: Some(f64::NAN), ..Region::default() },
                Region { width: 2.0, height: 2.0, ..Region::default() },
            ],
            ..Settings::default()
        };
        settings.normalize();
        assert_eq!(settings.provider, "anthropic");
        assert_eq!(settings.mode, FULL);
        assert_eq!(settings.scan_ms, MIN_SCAN_MS);
        assert_eq!(settings.player_names, vec!["Bob".to_string()]);
        assert_eq!(settings.regions.len(), 2);
        assert_ne!(settings.regions[0].id, settings.regions[1].id);
        assert_eq!(settings.regions[1].name, "区域 2");
        assert_eq!((settings.regions[0].scale, settings.regions[1].scale), (Some(1.5), None));
    }

    #[test]
    fn provider_settings_fall_back_to_preset() {
        let mut settings = Settings::default();
        assert_eq!(settings.provider_settings("anthropic").model, "claude-haiku-5-5");
        settings.providers.insert(
            "anthropic".into(),
            ProviderSettings { model: "claude-sonnet-5-5".into(), ..ProviderSettings::default() },
        );
        let chosen = settings.provider_settings("anthropic");
        assert_eq!(chosen.model, "claude-sonnet-5-5");
        assert_eq!(chosen.base_url, "https://api.anthropic.com");
    }

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("wl-test-{}", new_id(0)));
        let settings = Settings { player_names: vec!["Bob".into()], ..Settings::default() };
        save(&dir, &settings).unwrap();
        assert_eq!(load(&dir), settings);
        std::fs::remove_dir_all(&dir).ok();
    }
}
