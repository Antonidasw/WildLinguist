//! Incoming translation: read the framed regions every so often, find new
//! chat messages, and send them to the AI in batches. Results go to the
//! overlay window as events.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::Semaphore;

use crate::capture::{CaptureError, Rect};
use crate::chatlines::{read_messages, shown_as_is, wants_translation, Message, Tracker};
use crate::config::{Region, Settings, ASSIST, DICTIONARY, FULL};
use crate::glossary::{hints_for_english, Hint};
use crate::keywords;
use crate::prompts;
use crate::providers::{ask_json, Ask};
use crate::{set_translating, Shared};

/// A new message, shown in the overlay right away; its translation follows.
#[derive(Clone, Debug, Serialize)]
pub struct ChatLine {
    pub id: u64,
    pub region: String,
    pub time: Option<String>,
    pub channel: Option<String>,
    pub author: Option<String>,
    pub body: String,
    /// Names and slang from the local glossary, shown before the AI answers.
    pub hints: Vec<Hint>,
    /// The keyword the player watches for that is in it.
    pub keyword: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Translated {
    pub id: u64,
    pub zh: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Failed {
    pub ids: Vec<u64>,
    pub error: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Status {
    pub text: String,
    /// "info" or "error"; "" clears.
    pub level: &'static str,
}

pub fn emit_status(app: &AppHandle, text: &str, level: &'static str) {
    let _ = app.emit("status", Status { text: text.to_string(), level });
}

pub fn rect(region: &Region) -> Rect {
    Rect { x: region.x, y: region.y, width: region.width, height: region.height, scale: region.scale }
}

/// Lines in a capture, for the settings page's preview of a region.
#[derive(Clone, Debug, Serialize)]
pub struct PreviewLine {
    pub text: String,
    pub translate: bool,
}

pub async fn preview(shared: &Shared, region: &Region) -> Result<Vec<PreviewLine>, String> {
    let pieces = shared
        .capturer
        .read(&format!("preview-{}", region.id), rect(region), false)
        .await
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let own = shared.settings().player_names;
    Ok(read_messages(&pieces)
        .into_iter()
        .map(|m| PreviewLine { translate: wants_translation(&m, &own), text: m.display() })
        .collect())
}

pub async fn run(app: AppHandle, shared: Arc<Shared>) {
    let mut trackers: HashMap<String, Tracker> = HashMap::new();
    let mut next_id: u64 = 1;
    let mut last_error: Option<String> = None;
    let requests = Arc::new(Semaphore::new(2));
    loop {
        if !shared.is_translating() {
            shared.wake.notified().await;
            continue;
        }
        let settings = shared.settings();
        let regions: Vec<Region> = settings.regions.iter().filter(|r| r.enabled).cloned().collect();
        if regions.is_empty() {
            set_translating(&app, &shared, false);
            emit_status(&app, "还没有框选翻译区域：点菜单栏图标 →「框选翻译区域」。", "error");
            continue;
        }

        let mut fresh: Vec<(String, Message)> = Vec::new();
        let mut error = None;
        for region in &regions {
            match shared.capturer.read(&region.id, rect(region), true).await {
                Ok(pieces) => {
                    let tracker = trackers.entry(region.id.clone()).or_default();
                    let new = match pieces {
                        Some(pieces) => {
                            let mut frame = read_messages(&pieces);
                            let own = &settings.player_names;
                            frame.retain(|m| wants_translation(m, own) || shown_as_is(m, own));
                            tracker.update(frame)
                        }
                        None => tracker.unchanged(),
                    };
                    fresh.extend(new.into_iter().map(|m| (region.name.clone(), m)));
                }
                Err(CaptureError::Permission) => {
                    set_translating(&app, &shared, false);
                    emit_status(&app, &CaptureError::Permission.to_string(), "error");
                    crate::windows::open_settings(&app);
                    error = None;
                    last_error = None;
                    break;
                }
                Err(e) => error = Some(e.to_string()),
            }
        }
        // Say a capture problem once, and that it is over once.
        if error != last_error {
            match &error {
                Some(text) => emit_status(&app, text, "error"),
                None => emit_status(&app, "", ""),
            }
            last_error = error;
        }

        if settings.keywords_only && !settings.keywords.is_empty() {
            fresh.retain(|(_, m)| !keywords::is_public(m.channel.as_deref()) || keywords::find(&settings.keywords, &m.body).is_some());
        }
        if !fresh.is_empty() {
            let lines: Vec<ChatLine> = fresh
                .into_iter()
                .map(|(region, message)| {
                    let id = next_id;
                    next_id += 1;
                    ChatLine {
                        id,
                        region,
                        hints: hints_for_english(&message.body, 6),
                        keyword: keywords::find(&settings.keywords, &message.body),
                        time: message.time,
                        channel: message.channel,
                        author: message.author,
                        body: message.body,
                    }
                })
                .collect();
            let _ = app.emit("chat-lines", &lines);
            // Chinese needs no AI: it is its own translation. When only slang
            // is explained, it is not shown, and neither is plain English.
            let is_chinese = |l: &ChatLine| {
                let message = Message { channel: l.channel.clone(), author: l.author.clone(), body: l.body.clone(), ..Message::default() };
                !wants_translation(&message, &[])
            };
            let without_ai: Vec<Translated> = lines
                .iter()
                .filter_map(|l| {
                    let zh = match (is_chinese(l), settings.mode.as_str()) {
                        (true, FULL) => l.body.clone(),
                        (true, _) if l.keyword.is_some() => l.body.clone(),
                        (true, _) => String::new(),
                        (false, DICTIONARY) => explain(&l.hints),
                        (false, _) => return None,
                    };
                    Some(Translated { id: l.id, zh })
                })
                .collect();
            if !without_ai.is_empty() {
                let _ = app.emit("chat-translated", &without_ai);
            }
            let context = shared.history(settings.context_lines);
            shared.remember(lines.iter().map(display));
            let lines: Vec<ChatLine> = lines.into_iter().filter(|l| !without_ai.iter().any(|a| a.id == l.id)).collect();
            if lines.is_empty() {
                continue_after(&shared).await;
                continue;
            }
            let permit = requests.clone();
            let app = app.clone();
            let shared = shared.clone();
            tokio::spawn(async move {
                let Ok(_permit) = permit.acquire_owned().await else { return };
                translate(&app, &shared, &settings, &lines, &context).await;
            });
        }

        continue_after(&shared).await;
    }
}

/// Waits until the next reading.
async fn continue_after(shared: &Shared) {
    let wait = Duration::from_millis(shared.settings().interval_ms);
    tokio::select! {
        _ = tokio::time::sleep(wait) => {}
        _ = shared.wake.notified() => {}
    }
}

/// What the local glossary knows: "LF1M = 缺1人  pst = 私聊我".
fn explain(hints: &[Hint]) -> String {
    hints.iter().map(|h| format!("{} = {}", h.en, h.zh)).collect::<Vec<_>>().join("  ")
}

fn display(line: &ChatLine) -> String {
    Message {
        time: None,
        channel: line.channel.clone(),
        author: line.author.clone(),
        body: line.body.clone(),
        outgoing: false,
    }
    .display()
}

async fn translate(app: &AppHandle, shared: &Shared, settings: &Settings, lines: &[ChatLine], context: &[String]) {
    let ids: Vec<u64> = lines.iter().map(|l| l.id).collect();
    let fail = |error: String| {
        shared.note_result(app, Some(&error));
        let _ = app.emit("chat-failed", Failed { ids: ids.clone(), error });
    };
    let endpoint = match shared.endpoint(settings) {
        Ok(endpoint) => endpoint,
        Err(e) => return fail(e.to_string()),
    };
    let numbered: Vec<(u64, String)> = lines.iter().map(|l| (l.id, display(l))).collect();
    let all_text: String = lines.iter().map(|l| l.body.as_str()).collect::<Vec<_>>().join("\n");
    let hints = hints_for_english(&all_text, 40);
    let user = prompts::translate_user(&numbered, &hints, context);
    let schema = prompts::translate_schema();
    let system = if settings.mode == ASSIST { prompts::ASSIST_SYSTEM } else { prompts::TRANSLATE_SYSTEM };
    let ask = Ask { system, user: &user, schema: &schema, max_tokens: 4000 };
    match ask_json(&shared.client, &endpoint, &ask).await {
        Ok(value) => {
            let answers = prompts::parse_translations(&value);
            let mut done: Vec<Translated> = Vec::new();
            for (id, zh) in answers {
                if ids.contains(&id) && !done.iter().any(|d| d.id == id) {
                    done.push(Translated { id, zh });
                }
            }
            let missing: Vec<u64> = ids.iter().copied().filter(|id| !done.iter().any(|d| d.id == *id)).collect();
            let _ = app.emit("chat-translated", &done);
            if !missing.is_empty() {
                let _ = app.emit("chat-failed", Failed { ids: missing, error: "AI 没有翻这一句".into() });
            }
            shared.note_result(app, None);
        }
        Err(e) => fail(e.to_string()),
    }
}
