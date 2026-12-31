//! WildLinguist companion: guides and advice (问伴侣), the reply assistant
//! (Chinese → English, copied to the clipboard) and translation of chat read
//! off the screen. It never
//! touches the game: no memory reading, no key presses sent, nothing written
//! to the game's files.

mod advisor;
mod capture;
mod chatlines;
mod config;
mod dictionary;
mod glossary;
mod guide;
mod keywords;
mod known;
mod look;
mod phrases;
mod pipeline;
mod prompts;
mod providers;
mod secrets;
mod speed;
mod usage;
mod wiki;
mod windows;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent, Wry};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::advisor::Turn;
use crate::capture::Capturer;
use crate::config::{Region, Settings};
use crate::guide::{Character, Fact, Ref};
use crate::pipeline::emit_status;
use crate::providers::{ask_json, AiError, Ask, Endpoint, Preset, PRESETS};

/// Lines of incoming chat kept for context, and for how long.
const HISTORY_LINES: usize = 40;
const HISTORY_AGE: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
struct Hotkeys {
    reply: Option<Shortcut>,
    pause: Option<Shortcut>,
    ask: Option<Shortcut>,
    problems: Vec<String>,
}

struct TrayItems {
    ask: MenuItem<Wry>,
    reply: MenuItem<Wry>,
    translate: CheckMenuItem<Wry>,
    lock: CheckMenuItem<Wry>,
    modes: Vec<CheckMenuItem<Wry>>,
}

pub struct Shared {
    settings: RwLock<Settings>,
    config_dir: PathBuf,
    meter: Arc<usage::Meter>,
    /// Translations of lines that may come by again.
    pub known: known::Known,
    /// How long reading and the AI took lately.
    pub speed: speed::Speed,
    pub client: reqwest::Client,
    pub capturer: Capturer,
    translating: AtomicBool,
    pub wake: tokio::sync::Notify,
    history: Mutex<VecDeque<(Instant, String)>>,
    ai_failed: AtomicBool,
    /// Keys read from the keychain once, so it is not asked on every request.
    keys: Mutex<HashMap<String, Option<String>>>,
    hotkeys: Mutex<Hotkeys>,
    tray: Mutex<Option<TrayItems>>,
    /// The talk with the companion so far, for as long as the app runs.
    talk: Mutex<Vec<Turn>>,
    /// The last look at the game's screen, for the companion.
    pub looks: look::Looks,
    /// The region being framed again, if any.
    picking: Mutex<Option<String>>,
    /// Saves of the overlay's position wait for dragging to stop.
    bounds_saves: AtomicU64,
}

impl Shared {
    fn new(config_dir: PathBuf, settings: Settings) -> Shared {
        Shared {
            settings: RwLock::new(settings),
            meter: Arc::new(usage::Meter::load(config_dir.join("usage.json"))),
            known: known::Known::load(config_dir.join("translations.json")),
            config_dir,
            speed: speed::Speed::default(),
            client: providers::http_client(),
            capturer: Capturer::start(),
            translating: AtomicBool::new(false),
            wake: tokio::sync::Notify::new(),
            history: Mutex::new(VecDeque::new()),
            ai_failed: AtomicBool::new(false),
            keys: Mutex::new(HashMap::new()),
            hotkeys: Mutex::new(Hotkeys::default()),
            tray: Mutex::new(None),
            talk: Mutex::new(Vec::new()),
            looks: look::Looks::default(),
            picking: Mutex::new(None),
            bounds_saves: AtomicU64::new(0),
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn update<T>(&self, change: impl FnOnce(&mut Settings) -> T) -> Result<T, String> {
        let mut settings = self.settings.write().unwrap_or_else(|e| e.into_inner());
        let result = change(&mut settings);
        settings.normalize();
        config::save(&self.config_dir, &settings)?;
        Ok(result)
    }

    /// On: chat is read, or in 词典辅助 the lookup box is open.
    pub fn is_translating(&self) -> bool {
        self.translating.load(Ordering::SeqCst)
    }

    /// Whether chat is being read off the screen right now.
    pub fn reading_chat(&self) -> bool {
        self.is_translating() && self.settings().reads_chat()
    }

    fn api_key(&self, provider: &str) -> Option<String> {
        let mut keys = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        keys.entry(provider.to_string()).or_insert_with(|| secrets::get(provider)).clone()
    }

    fn forget_key(&self, provider: &str) {
        self.keys.lock().unwrap_or_else(|e| e.into_inner()).remove(provider);
    }

    pub fn endpoint(&self, settings: &Settings) -> Result<Endpoint, AiError> {
        let mut endpoint = Endpoint::from_settings(settings, self.api_key(&settings.provider))?;
        endpoint.meter = Some(self.meter.clone());
        Ok(endpoint)
    }

    /// For 问伴侣, with the model chosen for it.
    fn ask_endpoint(&self, settings: &Settings) -> Result<Endpoint, AiError> {
        let mut endpoint = self.endpoint(settings)?;
        let model = settings.provider_settings(&settings.provider).ask_model;
        if !model.is_empty() {
            endpoint.model = model;
        }
        Ok(endpoint)
    }

    /// The last `count` lines of incoming chat, oldest first.
    pub fn history(&self, count: usize) -> Vec<String> {
        let history = self.history.lock().unwrap_or_else(|e| e.into_inner());
        let fresh: Vec<&String> = history.iter().filter(|(at, _)| at.elapsed() < HISTORY_AGE).map(|(_, l)| l).collect();
        fresh[fresh.len().saturating_sub(count)..].iter().map(|l| (*l).clone()).collect()
    }

    pub fn remember(&self, lines: impl Iterator<Item = String>) {
        let mut history = self.history.lock().unwrap_or_else(|e| e.into_inner());
        for line in lines {
            history.push_back((Instant::now(), line));
        }
        while history.len() > HISTORY_LINES {
            history.pop_front();
        }
    }

    /// After an AI error, the first success clears the error message.
    pub fn note_result(&self, app: &AppHandle, error: Option<&str>) {
        match error {
            Some(text) => {
                self.ai_failed.store(true, Ordering::SeqCst);
                emit_status(app, text, "error");
            }
            None => {
                if self.ai_failed.swap(false, Ordering::SeqCst) {
                    emit_status(app, "", "");
                }
            }
        }
    }
}

type State<'a> = tauri::State<'a, Arc<Shared>>;

/// Everything the pages show. The API keys themselves are never in it.
#[derive(Clone, Serialize)]
struct StateView {
    settings: Settings,
    presets: &'static [Preset],
    /// Per provider: "…abcd" if a key is saved.
    keys: BTreeMap<&'static str, Option<String>>,
    key_from_env: bool,
    translating: bool,
    capture_supported: bool,
    permission: bool,
    hotkey_problems: Vec<String>,
    version: &'static str,
    mac: bool,
}

fn state_view(shared: &Shared) -> StateView {
    let keys = PRESETS
        .iter()
        .map(|p| {
            let hint = shared.api_key(p.id).map(|key| {
                let tail: String = key.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
                format!("…{tail}")
            });
            (p.id, hint)
        })
        .collect();
    StateView {
        settings: shared.settings(),
        presets: PRESETS,
        keys,
        key_from_env: secrets::from_environment(),
        translating: shared.is_translating(),
        capture_supported: capture::supported(),
        permission: capture::has_permission(),
        hotkey_problems: shared.hotkeys.lock().unwrap_or_else(|e| e.into_inner()).problems.clone(),
        version: env!("CARGO_PKG_VERSION"),
        mac: cfg!(target_os = "macos"),
    }
}

fn changed(app: &AppHandle, shared: &Shared) {
    let _ = app.emit("state-changed", state_view(shared));
}

fn parse_hotkey(text: &str) -> Result<Option<Shortcut>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<Shortcut>()
        .map(Some)
        .map_err(|_| format!("看不懂快捷键「{text}」，请写成 Alt+T、Ctrl+Shift+Y 这样。"))
}

fn register_hotkeys(app: &AppHandle, shared: &Shared) {
    let settings = shared.settings();
    let shortcuts = app.global_shortcut();
    let _ = shortcuts.unregister_all();
    let mut hotkeys = Hotkeys::default();
    let Hotkeys { reply, pause, ask, problems } = &mut hotkeys;
    for (text, slot) in [(&settings.reply_hotkey, reply), (&settings.pause_hotkey, pause), (&settings.ask_hotkey, ask)] {
        match parse_hotkey(text) {
            Ok(Some(shortcut)) => match shortcuts.register(shortcut) {
                Ok(()) => *slot = Some(shortcut),
                Err(_) => problems.push(format!("快捷键 {text} 用不了，可能被别的程序（或另一个开着的伴侣程序）占用了。请换一个。")),
            },
            Ok(None) => {}
            Err(problem) => problems.push(problem),
        }
    }
    *shared.hotkeys.lock().unwrap_or_else(|e| e.into_inner()) = hotkeys;
    update_tray(shared);
}

fn on_hotkey(app: &AppHandle, shortcut: &Shortcut) {
    let shared = app.state::<Arc<Shared>>().inner().clone();
    let (reply, pause, ask) = {
        let hotkeys = shared.hotkeys.lock().unwrap_or_else(|e| e.into_inner());
        let is = |key: &Option<Shortcut>| key.as_ref() == Some(shortcut);
        (is(&hotkeys.reply), is(&hotkeys.pause), is(&hotkeys.ask))
    };
    if reply {
        windows::toggle_reply(app);
    } else if ask {
        // Not on this thread, which is the event loop's: making the window
        // waits for it (on Windows, for good).
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            // Showing, but the player has gone back to the game: they want to
            // ask something new.
            match windows::ask_shown(&app) {
                (true, true) => windows::hide_ask(&app),
                _ => look::open(&app, &shared).await,
            }
        });
    } else if pause {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let on = if shared.settings().reads_chat() {
                !shared.is_translating()
            } else {
                // 词典辅助: opens the lookup box, or brings it forward; closes
                // it if the player is typing in it.
                let typing = app.get_webview_window(windows::OVERLAY).is_some_and(|w| w.is_focused().unwrap_or(false));
                !(shared.is_translating() && typing)
            };
            set_translating(&app, &shared, on);
        });
    }
}

/// Starts or stops incoming translation; in 词典辅助, opens or closes the
/// lookup box.
pub fn set_translating(app: &AppHandle, shared: &Shared, on: bool) {
    let mut on = on;
    let settings = shared.settings();
    let lookup = !settings.reads_chat();
    if on {
        if !lookup && !settings.regions.iter().any(|r| r.enabled) {
            emit_status(app, "还没有框选翻译区域：点菜单栏图标 →「框选翻译区域」。", "error");
            windows::open_settings(app);
            on = false;
        } else {
            match windows::open_overlay(app, &settings) {
                Ok(window) if lookup => {
                    dictionary::warm_up();
                    windows::focus_lookup(&window);
                }
                Ok(_) => {}
                Err(e) => emit_status(app, &format!("覆盖层打不开：{e}"), "error"),
            }
        }
    } else if lookup {
        // A closed lookup box has nothing to show.
        windows::close_overlay(app);
    }
    shared.translating.store(on, Ordering::SeqCst);
    windows::protect_settings(app, on && !lookup);
    shared.wake.notify_waiters();
    update_tray(shared);
    let _ = app.emit("translating-changed", on);
    changed(app, shared);
}

fn hotkey_label(text: &str) -> String {
    if cfg!(target_os = "macos") {
        text.replace("Alt+", "⌥").replace("Shift+", "⇧").replace("Ctrl+", "⌃").replace("Cmd+", "⌘").replace("Super+", "⌘")
    } else {
        text.to_string()
    }
}

fn update_tray(shared: &Shared) {
    let settings = shared.settings();
    if let Some(items) = shared.tray.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let named = |name: &str, hotkey: &str| match hotkey.trim() {
            "" => name.to_string(),
            hotkey => format!("{name}（{}）", hotkey_label(hotkey)),
        };
        let _ = items.ask.set_text(named("问伴侣：攻略和建议", &settings.ask_hotkey));
        let _ = items.reply.set_text(named("回复助手", &settings.reply_hotkey));
        let _ = items.translate.set_text(if settings.reads_chat() { "翻译聊天" } else { "查词" });
        let _ = items.translate.set_checked(shared.is_translating());
        // The lookup box has to take clicks and typing.
        let _ = items.lock.set_enabled(settings.reads_chat());
        let _ = items.lock.set_checked(settings.overlay_locked());
        for (item, (id, _)) in items.modes.iter().zip(config::MODES) {
            let _ = item.set_checked(settings.mode == id);
        }
    }
}

fn build_tray(app: &AppHandle, shared: &Shared) -> tauri::Result<()> {
    let ask = MenuItem::with_id(app, "ask", "问伴侣：攻略和建议", true, None::<&str>)?;
    let reply = MenuItem::with_id(app, "reply", "回复助手", true, None::<&str>)?;
    let translate = CheckMenuItem::with_id(app, "translate", "翻译聊天", true, false, None::<&str>)?;
    let modes = config::MODES
        .iter()
        .map(|(id, name)| CheckMenuItem::with_id(app, format!("mode-{id}"), format!("挡位：{name}"), true, false, None::<&str>))
        .collect::<tauri::Result<Vec<_>>>()?;
    let pick = MenuItem::with_id(app, "pick", "框选翻译区域…", true, None::<&str>)?;
    let lock = CheckMenuItem::with_id(app, "lock", "锁定覆盖层（鼠标点得穿）", true, false, None::<&str>)?;
    let close = MenuItem::with_id(app, "close_overlay", "关闭覆盖层", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "设置…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出 WildLinguist", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &ask,
            &reply,
            &PredefinedMenuItem::separator(app)?,
            &translate,
            &modes[0],
            &modes[1],
            &modes[2],
            &pick,
            &lock,
            &close,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &quit,
        ],
    )?;
    // macOS recolours the black icon to suit the menu bar; Windows does not.
    let tray = TrayIconBuilder::with_id("main");
    #[cfg(not(windows))]
    let tray = tray.icon_templated(tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?);
    #[cfg(windows)]
    let tray = tray.icon(tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?);
    tray
        .tooltip("WildLinguist")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| {
            let shared = app.state::<Arc<Shared>>().inner().clone();
            let app = app.clone();
            let id = event.id().as_ref().to_string();
            tauri::async_runtime::spawn(async move {
                match id.as_str() {
                    "ask" => look::open(&app, &shared).await,
                    "reply" => windows::show_reply(&app),
                    "translate" => {
                        let on = !shared.is_translating();
                        set_translating(&app, &shared, on);
                    }
                    "pick" => {
                        *shared.picking.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        if let Err(e) = windows::open_picker(&app, None) {
                            emit_status(&app, &e, "error");
                        }
                    }
                    "lock" => {
                        let _ = set_overlay_locked(&app, &shared, !shared.settings().overlay.locked);
                    }
                    "close_overlay" => {
                        set_translating(&app, &shared, false);
                        windows::close_overlay(&app);
                    }
                    "settings" => windows::open_settings(&app),
                    "quit" => app.exit(0),
                    other => {
                        if let Some(mode) = other.strip_prefix("mode-") {
                            let _ = change_mode(&app, &shared, mode);
                        }
                    }
                }
            });
        })
        .build(app)?;
    *shared.tray.lock().unwrap_or_else(|e| e.into_inner()) = Some(TrayItems { ask, reply, translate, lock, modes });
    update_tray(shared);
    Ok(())
}

fn set_overlay_locked(app: &AppHandle, shared: &Shared, locked: bool) -> Result<(), String> {
    shared.update(|s| s.overlay.locked = locked)?;
    if let Some(window) = app.get_webview_window(windows::OVERLAY) {
        windows::apply_overlay(&window, &shared.settings());
    }
    update_tray(shared);
    changed(app, shared);
    Ok(())
}

fn change_mode(app: &AppHandle, shared: &Shared, mode: &str) -> Result<(), String> {
    shared.update(|s| s.mode = mode.to_string())?;
    mode_changed(app, shared);
    update_tray(shared);
    changed(app, shared);
    Ok(())
}

/// After the mode may have changed: the overlay takes clicks as a lookup box,
/// and chat is read, or not.
fn mode_changed(app: &AppHandle, shared: &Shared) {
    let settings = shared.settings();
    if let Some(window) = app.get_webview_window(windows::OVERLAY) {
        windows::apply_overlay(&window, &settings);
    }
    if shared.is_translating() && !settings.reads_chat() {
        dictionary::warm_up();
    }
    windows::protect_settings(app, shared.reading_chat());
    shared.wake.notify_waiters();
}

/// The overlay was moved or resized: remember where, once dragging stops.
fn overlay_moved(app: &AppHandle, window: &tauri::Window) {
    let shared = app.state::<Arc<Shared>>().inner().clone();
    let (Ok(scale), Ok(position), Ok(size)) = (window.scale_factor(), window.outer_position(), window.inner_size()) else {
        return;
    };
    {
        let mut settings = shared.settings.write().unwrap_or_else(|e| e.into_inner());
        settings.overlay.x = Some(position.x as f64 / scale);
        settings.overlay.y = Some(position.y as f64 / scale);
        settings.overlay.width = size.width as f64 / scale;
        settings.overlay.height = size.height as f64 / scale;
    }
    let generation = shared.bounds_saves.fetch_add(1, Ordering::SeqCst) + 1;
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(800)).await;
        if shared.bounds_saves.load(Ordering::SeqCst) == generation {
            let _ = shared.update(|_| ());
        }
    });
}

// Commands called by the pages. -------------------------------------------

#[tauri::command]
fn get_state(shared: State<'_>) -> StateView {
    state_view(&shared)
}

#[tauri::command]
async fn save_settings(app: AppHandle, shared: State<'_>, settings: Settings) -> Result<StateView, String> {
    let reply = parse_hotkey(&settings.reply_hotkey)?;
    let pause = parse_hotkey(&settings.pause_hotkey)?;
    let ask = parse_hotkey(&settings.ask_hotkey)?;
    let same = |a: &Option<Shortcut>, b: &Option<Shortcut>| a.is_some() && a == b;
    if same(&reply, &pause) || same(&reply, &ask) || same(&pause, &ask) {
        return Err("快捷键不能重复，每个功能用一个不同的。".into());
    }
    let hotkeys_changed = {
        let current = shared.settings();
        current.reply_hotkey != settings.reply_hotkey
            || current.pause_hotkey != settings.pause_hotkey
            || current.ask_hotkey != settings.ask_hotkey
    };
    shared.update(|current| {
        // Where the overlay is comes from the overlay itself, not the page.
        let overlay = current.overlay.clone();
        *current = settings;
        current.overlay.x = overlay.x;
        current.overlay.y = overlay.y;
        current.overlay.width = overlay.width;
        current.overlay.height = overlay.height;
    })?;
    if hotkeys_changed {
        register_hotkeys(&app, &shared);
    }
    mode_changed(&app, &shared);
    update_tray(&shared);
    changed(&app, &shared);
    Ok(state_view(&shared))
}

#[tauri::command]
fn set_api_key(app: AppHandle, shared: State<'_>, provider: String, key: String) -> Result<StateView, String> {
    providers::preset(&provider).ok_or("没有这个服务商")?;
    secrets::set(&provider, &key)?;
    shared.forget_key(&provider);
    changed(&app, &shared);
    Ok(state_view(&shared))
}

#[tauri::command]
fn delete_api_key(app: AppHandle, shared: State<'_>, provider: String) -> Result<StateView, String> {
    providers::preset(&provider).ok_or("没有这个服务商")?;
    secrets::delete(&provider)?;
    shared.forget_key(&provider);
    changed(&app, &shared);
    Ok(state_view(&shared))
}

async fn ask_reply(shared: &Shared, text: &str) -> Result<prompts::Reply, String> {
    let settings = shared.settings();
    let endpoint = shared.endpoint(&settings).map_err(|e| e.to_string())?;
    let hints = glossary::hints_for_chinese(text, 30);
    let recent = shared.history(6);
    let user = prompts::reply_user(text, &hints, &recent);
    let schema = prompts::reply_schema();
    let ask = Ask { system: prompts::REPLY_SYSTEM, user: &user, schema: &schema, max_tokens: 2000, picture: None };
    let asked = Instant::now();
    let answer = ask_json(&shared.client, &endpoint, &ask).await;
    shared.speed.note(speed::Step::Reply, asked.elapsed());
    let value = answer.map_err(|e| e.to_string())?;
    prompts::parse_reply(&value, hints).map_err(|e| format!("AI 的回答看不懂：{e}"))
}

#[tauri::command]
async fn reply(shared: State<'_>, text: String) -> Result<prompts::Reply, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("先输入要说的话。".into());
    }
    if text.chars().count() > 600 {
        return Err("太长了，一次最多 600 个字。".into());
    }
    ask_reply(&shared, text).await
}

#[tauri::command]
async fn test_provider(shared: State<'_>) -> Result<String, String> {
    let reply = ask_reply(&shared, "你好，组队吗？").await?;
    Ok(format!("连接成功。「你好，组队吗？」→ {}", reply.normal.text))
}

/// Copies the chosen English and hands the keyboard back to the game.
#[tauri::command]
fn use_reply(app: AppHandle, text: String) -> Result<(), String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("没有要复制的内容。".into());
    }
    app.clipboard().write_text(text.to_string()).map_err(|e| format!("复制失败：{e}"))?;
    windows::hide_reply(&app);
    Ok(())
}

#[tauri::command]
fn hide_reply(app: AppHandle) {
    windows::hide_reply(&app);
}

// 问伴侣. -------------------------------------------------------------------

/// What the companion's window opens with. No AI and no network.
#[derive(Serialize)]
struct AskView {
    character: Character,
    races: Vec<[&'static str; 2]>,
    classes: Vec<[&'static str; 2]>,
    advice: guide::Advice,
    talk: Vec<Turn>,
    /// Why the AI cannot be asked, if so.
    problem: Option<String>,
    look: look::LookView,
    /// Who the screen is sent to, for the player to agree to.
    provider: &'static str,
    can_read_screen: bool,
    /// Whether names the data lacks may be looked up on the wiki.
    wiki: bool,
    game_build: &'static str,
}

fn ask_view(shared: &Shared) -> AskView {
    let settings = shared.settings();
    AskView {
        races: guide::RACES.iter().map(|r| [r.0, r.1]).collect(),
        classes: guide::CLASSES.iter().map(|c| [c.0, c.1]).collect(),
        advice: guide::advice(&settings.character),
        talk: shared.talk.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        problem: shared.ask_endpoint(&settings).err().map(|e| e.to_string()),
        look: look::view(shared),
        provider: providers::preset(&settings.provider).map_or("", |p| p.name),
        can_read_screen: capture::supported(),
        wiki: settings.wiki,
        game_build: guide::game_build(),
        character: settings.character,
    }
}

#[tauri::command]
async fn get_ask(shared: State<'_>) -> Result<AskView, String> {
    Ok(ask_view(&shared))
}

#[tauri::command]
async fn save_character(app: AppHandle, shared: State<'_>, character: Character) -> Result<AskView, String> {
    shared.update(|s| s.character = character)?;
    changed(&app, &shared);
    Ok(ask_view(&shared))
}

/// The player asked, under an answer the data did not cover, to have the
/// wiki looked at: from now on it may be.
#[tauri::command]
async fn use_wiki(app: AppHandle, shared: State<'_>) -> Result<AskView, String> {
    shared.update(|s| s.wiki = true)?;
    changed(&app, &shared);
    Ok(ask_view(&shared))
}

/// One entry of the guide, by its key, to read without asking the AI.
#[tauri::command]
async fn guide_fact(key: String) -> Option<Fact> {
    Ref::from_key(&key).and_then(guide::fact)
}

/// What the guide has on the names in a question, while the AI thinks (or
/// instead of it, without a key).
#[tauri::command]
async fn guide_search(shared: State<'_>, text: String) -> Result<Vec<Fact>, String> {
    let who = shared.settings().character;
    let found = advisor::facts_for(&text, None, &who);
    if !found.is_empty() {
        return Ok(found);
    }
    // Nothing named whole: a part of a name, or one misspelt.
    let close = if text.trim().chars().count() <= 12 { guide::search("", &text, &who, 5) } else { Vec::new() };
    Ok(close.into_iter().filter_map(guide::fact).collect())
}

/// Takes another look at the game's screen, because the player clicked 看屏幕.
#[tauri::command]
async fn look_now(app: AppHandle, shared: State<'_>) -> Result<(), String> {
    look::take(&app, &shared).await;
    Ok(())
}

/// The player's answer to whether their screen may be sent to the AI.
#[tauri::command]
async fn answer_consent(app: AppHandle, shared: State<'_>, how: String) -> Result<(), String> {
    look::answer_consent(&app, &shared, &how).await
}

/// Puts what was seen of the screen away, or stops a look under way.
#[tauri::command]
async fn drop_look(app: AppHandle, shared: State<'_>) -> Result<(), String> {
    shared.looks.clear();
    look::tell(&app, &shared);
    Ok(())
}

/// The picture that was sent (or, before the player has agreed, would be),
/// for them to check.
#[tauri::command]
async fn look_picture(shared: State<'_>) -> Result<Option<String>, String> {
    Ok(shared.looks.now().picture.map(|jpeg| format!("data:image/jpeg;base64,{jpeg}")))
}

/// The screen shows another character than the player told of, and they said
/// to go by it.
#[tauri::command]
async fn take_offer(app: AppHandle, shared: State<'_>) -> Result<AskView, String> {
    let look = shared.looks.now();
    if let Some(character) = look.offer {
        shared.update(|s| s.character = character)?;
        shared.looks.change(look.id, |l| l.offer = None);
        changed(&app, &shared);
    }
    Ok(ask_view(&shared))
}

/// `screen`: take along what was seen on it. `said`: the line about it, if
/// the player put it right.
#[tauri::command]
async fn ask(
    app: AppHandle,
    shared: State<'_>,
    question: String,
    screen: bool,
    said: Option<String>,
) -> Result<Turn, String> {
    let text = question.trim();
    if text.is_empty() {
        return Err("先输入要问的话。".into());
    }
    if text.chars().count() > advisor::MOST_QUESTION {
        return Err(format!("太长了，一次最多 {} 个字。", advisor::MOST_QUESTION));
    }
    let progress = |progress: advisor::Progress| {
        let _ = app.emit_to(windows::ASK, "ask-progress", progress);
    };
    let look = if screen {
        if shared.looks.now().phase == look::Phase::Looking {
            progress(advisor::Progress { text: "先看完你的屏幕……".into() });
        }
        shared.looks.settled(look::MOST_WAIT).await
    } else {
        look::Look::default()
    };
    // Read after the look: that may have filled in the character.
    let settings = shared.settings();
    let endpoint = shared.ask_endpoint(&settings).map_err(|e| e.to_string())?;
    let earlier = shared.talk.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // Only while chat is being translated, as the privacy statement says.
    let chat = if shared.reading_chat() { shared.history(8) } else { Vec::new() };
    let said: Option<String> = said.map(|s| s.trim().chars().take(200).collect()).filter(|s: &String| !s.is_empty());
    let on_screen = look.seen.as_deref().filter(|seen| seen.game).map(|seen| advisor::Screen {
        seen: Some(seen),
        said: said.as_deref(),
        text: &look.text,
        picture: look.picture.as_deref(),
    });
    let asked = advisor::Question {
        text,
        screen: on_screen.as_ref(),
        who: &settings.character,
        chat: &chat,
        earlier: &earlier,
        wiki: settings.wiki.then_some(wiki::SITE),
    };
    let started = Instant::now();
    let answer = advisor::ask(&shared.client, &endpoint, &asked, progress).await;
    shared.speed.note(speed::Step::Ask, started.elapsed());
    let turn = Turn { question: text.to_string(), screen: on_screen.is_some(), answer: answer.map_err(|e| e.to_string())? };
    let mut talk = shared.talk.lock().unwrap_or_else(|e| e.into_inner());
    talk.push(turn.clone());
    if talk.len() > 30 {
        talk.remove(0);
    }
    Ok(turn)
}

/// Starts the talk over.
#[tauri::command]
fn clear_talk(shared: State<'_>) {
    shared.talk.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[tauri::command]
async fn open_ask(app: AppHandle, shared: State<'_>) -> Result<(), String> {
    look::open(&app, &shared).await;
    Ok(())
}

/// The overlay's button: opens 问伴侣, or puts it away.
#[tauri::command]
async fn toggle_ask(app: AppHandle, shared: State<'_>) -> Result<(), String> {
    if windows::ask_shown(&app).0 {
        windows::hide_ask(&app);
    } else {
        look::open(&app, &shared).await;
    }
    Ok(())
}

#[tauri::command]
fn hide_ask(app: AppHandle) {
    windows::hide_ask(&app);
}

/// The game said in the chat window that the character has a new level:
/// keep it, and say in the overlay where to go now. Older messages still in
/// the window are not news.
pub fn leveled_up(app: &AppHandle, shared: &Shared, level: u32) {
    let before = shared.settings().character.level;
    if level <= before || shared.update(|s| s.character.level = level).is_err() {
        return;
    }
    changed(app, shared);
    #[derive(Clone, Serialize)]
    struct LevelUp {
        level: u32,
        text: String,
    }
    let text = guide::advice(&shared.settings().character).line();
    let _ = app.emit("level-up", LevelUp { level, text });
}

#[tauri::command]
async fn open_settings(app: AppHandle) {
    windows::open_settings(&app);
}

#[tauri::command]
async fn pick_region(app: AppHandle, shared: State<'_>, id: Option<String>) -> Result<(), String> {
    let settings = shared.settings();
    let region = id.as_ref().and_then(|id| settings.regions.iter().find(|r| &r.id == id));
    *shared.picking.lock().unwrap_or_else(|e| e.into_inner()) = region.map(|r| r.id.clone());
    windows::open_picker(&app, region)
}

#[derive(Serialize)]
struct PickerRegion {
    id: String,
    name: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Serialize)]
struct PickerInfo {
    /// The regions on this screen, in the picker window's coordinates.
    regions: Vec<PickerRegion>,
    editing: Option<String>,
    name: String,
}

#[tauri::command]
fn picker_info(app: AppHandle, shared: State<'_>) -> PickerInfo {
    let settings = shared.settings();
    let (left, top, scale) = windows::picker_origin(&app).unwrap_or((0.0, 0.0, 1.0));
    let editing = shared.picking.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let name = match editing.as_ref().and_then(|id| settings.regions.iter().find(|r| &r.id == id)) {
        Some(region) => region.name.clone(),
        None if settings.regions.is_empty() => "聊天框".to_string(),
        None => format!("区域 {}", settings.regions.len() + 1),
    };
    PickerInfo {
        regions: settings
            .regions
            .iter()
            .map(|r| {
                let k = windows::scale_to_picker(r, scale);
                PickerRegion {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    x: r.x * k - left,
                    y: r.y * k - top,
                    width: r.width * k,
                    height: r.height * k,
                }
            })
            .collect(),
        editing,
        name,
    }
}

#[tauri::command]
async fn picker_done(
    app: AppHandle,
    shared: State<'_>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    name: String,
) -> Result<String, String> {
    if width < 40.0 || height < 20.0 {
        return Err("框太小了，至少要框住一行字。".into());
    }
    let (left, top, scale) = windows::picker_origin(&app).ok_or("框选窗口已经关了")?;
    let editing = shared.picking.lock().unwrap_or_else(|e| e.into_inner()).take();
    let name = name.trim().to_string();
    let id = shared.update(|settings| {
        let existing = editing.as_ref().and_then(|id| settings.regions.iter_mut().find(|r| &r.id == id));
        let region = match existing {
            Some(region) => region,
            None => {
                settings.regions.push(Region { id: config::new_id(settings.regions.len()), ..Region::default() });
                settings.regions.last_mut().expect("just pushed")
            }
        };
        region.x = (left + x).round();
        region.y = (top + y).round();
        region.width = width.round();
        region.height = height.round();
        region.scale = Some(scale);
        region.enabled = true;
        if !name.is_empty() {
            region.name = name;
        }
        region.id.clone()
    })?;
    windows::close_picker(&app);
    windows::open_settings(&app);
    changed(&app, &shared);
    let _ = app.emit("region-saved", &id);
    Ok(id)
}

#[tauri::command]
fn picker_cancel(app: AppHandle, shared: State<'_>) {
    *shared.picking.lock().unwrap_or_else(|e| e.into_inner()) = None;
    windows::close_picker(&app);
}

#[tauri::command]
async fn preview_region(app: AppHandle, shared: State<'_>, id: String) -> Result<Vec<pipeline::PreviewLine>, String> {
    let region = shared.settings().regions.into_iter().find(|r| r.id == id).ok_or("没有这个区域")?;
    with_settings_hidden(&app, &shared, pipeline::preview(&shared, &region)).await
}

/// On Windows the settings window is in captures unless chat is being read
/// (see protect_settings): keeps it out of this one, in case it covers what
/// is to be read.
async fn with_settings_hidden<T>(app: &AppHandle, shared: &Shared, capture: impl std::future::Future<Output = T>) -> T {
    let hide = cfg!(windows) && !shared.reading_chat() && app.get_webview_window(windows::SETTINGS).is_some();
    if hide {
        windows::protect_settings(app, true);
        // Time for the screen to be drawn without it.
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    let result = capture.await;
    if hide {
        windows::protect_settings(app, shared.reading_chat());
    }
    result
}

/// Copies text the settings page shows, such as what a region was read as.
#[tauri::command]
fn copy_text(app: AppHandle, text: String) -> Result<(), String> {
    app.clipboard().write_text(text).map_err(|e| format!("复制失败：{e}"))
}

#[tauri::command]
async fn set_translation(app: AppHandle, shared: State<'_>, on: bool) -> Result<StateView, String> {
    set_translating(&app, &shared, on);
    Ok(state_view(&shared))
}

#[tauri::command]
async fn close_overlay(app: AppHandle, shared: State<'_>) -> Result<(), String> {
    set_translating(&app, &shared, false);
    windows::close_overlay(&app);
    Ok(())
}

#[tauri::command]
async fn set_overlay_lock(app: AppHandle, shared: State<'_>, locked: bool) -> Result<(), String> {
    set_overlay_locked(&app, &shared, locked)
}

/// Looks up a word typed in the overlay (词典辅助). No AI.
#[tauri::command]
async fn lookup(query: String) -> Vec<dictionary::Entry> {
    dictionary::lookup(&query)
}

#[tauri::command]
fn get_usage(shared: State<'_>) -> usage::Usage {
    shared.meter.get()
}

#[tauri::command]
fn get_speed(shared: State<'_>) -> speed::SpeedView {
    shared.speed.view()
}

#[tauri::command]
fn get_known(shared: State<'_>) -> known::KnownView {
    shared.known.view()
}

#[tauri::command]
fn clear_known(shared: State<'_>) -> Result<known::KnownView, String> {
    shared.known.clear()?;
    Ok(shared.known.view())
}

#[tauri::command]
async fn set_mode(app: AppHandle, shared: State<'_>, mode: String) -> Result<(), String> {
    change_mode(&app, &shared, &mode)
}

#[tauri::command]
fn request_permission(app: AppHandle, shared: State<'_>) -> bool {
    let granted = capture::request_permission();
    changed(&app, &shared);
    granted
}

const PRIVACY_SETTINGS: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

/// Opens a provider's key page, a wiki page an answer used, or the Screen
/// Recording settings; nothing else.
#[tauri::command]
fn open_link(url: String) -> Result<(), String> {
    let allowed = url == PRIVACY_SETTINGS || wiki::is_page(&url) || PRESETS.iter().any(|p| !p.key_url.is_empty() && p.key_url == url);
    if !allowed {
        return Err("不能打开这个链接".into());
    }
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(&url).spawn();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("cmd").args(["/C", "start", "", &url]).spawn();
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    let result = std::process::Command::new("xdg-open").arg(&url).spawn();
    result.map(|_| ()).map_err(|e| format!("打不开链接：{e}"))
}

pub fn run() {
    let builder = tauri::Builder::default();
    // Opening the app again shows the settings of the one already running.
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { windows::open_settings(&app) });
    }));
    builder
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        on_hotkey(app, shortcut);
                    }
                })
                .build(),
        )
        .setup(|app| {
            // A menu bar app: no Dock icon, and its windows can float over
            // a full-screen game.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let config_dir = app.path().app_config_dir()?;
            let settings = config::load(&config_dir);
            let first_run = !config::path(&config_dir).exists();
            let shared = Arc::new(Shared::new(config_dir, settings));
            app.manage(shared.clone());
            glossary::warm_up();
            phrases::warm_up();

            let handle = app.handle().clone();
            build_tray(&handle, &shared)?;
            windows::make_reply(&handle)?;
            register_hotkeys(&handle, &shared);
            tauri::async_runtime::spawn(pipeline::run(handle.clone(), shared.clone()));

            let settings = shared.settings();
            // On Windows the tray icon is often hidden away, so always show
            // that the app has opened.
            let needs_setup = first_run
                || cfg!(windows)
                || shared.endpoint(&settings).is_err()
                || !shared.hotkeys.lock().unwrap_or_else(|e| e.into_inner()).problems.is_empty();
            if needs_setup {
                windows::open_settings(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| match (window.label(), event) {
            (windows::REPLY, WindowEvent::CloseRequested { api, .. }) => {
                // Kept loaded so the hotkey opens it at once.
                api.prevent_close();
                windows::hide_reply(window.app_handle());
            }
            (windows::OVERLAY, WindowEvent::Moved(_) | WindowEvent::Resized(_)) => {
                overlay_moved(window.app_handle(), window);
                windows::place_ask_button(window.app_handle());
            }
            // The picture of the screen is kept no longer than it is of use.
            (windows::ASK, WindowEvent::Destroyed) => {
                window.app_handle().state::<Arc<Shared>>().looks.clear();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            save_settings,
            set_api_key,
            delete_api_key,
            reply,
            test_provider,
            use_reply,
            hide_reply,
            get_ask,
            save_character,
            use_wiki,
            guide_fact,
            guide_search,
            look_now,
            answer_consent,
            drop_look,
            look_picture,
            take_offer,
            ask,
            clear_talk,
            open_ask,
            toggle_ask,
            hide_ask,
            open_settings,
            pick_region,
            picker_info,
            picker_done,
            picker_cancel,
            preview_region,
            copy_text,
            set_translation,
            close_overlay,
            set_overlay_lock,
            set_mode,
            lookup,
            get_usage,
            get_speed,
            get_known,
            clear_known,
            request_permission,
            open_link,
        ])
        .build(tauri::generate_context!())
        .expect("WildLinguist could not start")
        .run(|app, event| match event {
            // Closing the last window keeps the app in the menu bar; only
            // 退出 in its menu quits.
            RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            RunEvent::Exit => app.state::<Arc<Shared>>().known.save(),
            _ => {}
        });
}
