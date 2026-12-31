//! Incoming translation: glance at the framed regions several times a
//! second, read them when they change, find new chat messages, and send
//! them to the AI in batches. Results go to the overlay window as events.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::Semaphore;

use crate::capture::{CaptureError, Look, Rect};
use crate::chatlines::{read_messages, shown_as_is, wants_translation, Message, Rgb, Tracker};
use crate::config::{Region, Settings, ASSIST, FULL, IDLE_SCAN_MS};
use crate::glossary::hints_for_english;
use crate::guide;
use crate::keywords;
use crate::known;
use crate::phrases;
use crate::prompts;
use crate::providers::{ask_json, Ask};
use crate::speed::Step;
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
    /// The keyword the player watches for that is in it.
    pub keyword: Option<String>,
    /// As the game's chat window shows them ("#rrggbb"), where seen.
    pub channel_color: Option<String>,
    pub author_color: Option<String>,
    /// Of each [link] in body, in order; null where not seen.
    pub link_colors: Vec<Option<String>>,
}

fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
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
    let pieces = shared.capturer.read(rect(region)).await.map_err(|e| e.to_string())?;
    let own = shared.settings().player_names;
    Ok(read_messages(&pieces)
        .into_iter()
        .map(|m| PreviewLine { translate: wants_translation(&m, &own), text: m.display() })
        .collect())
}

/// Lines waiting for the AI, with the chat before them.
struct Waiting {
    lines: Vec<ChatLine>,
    context: Vec<String>,
    shown: Instant,
}

/// Requests to the AI at the same time.
const AT_ONCE: usize = 2;
/// Lines in one request, unless one capture found more.
const MOST_LINES: usize = 20;

pub async fn run(app: AppHandle, shared: Arc<Shared>) {
    let mut trackers: HashMap<String, Tracker> = HashMap::new();
    let mut next_id: u64 = 1;
    let mut last_error: Option<String> = None;
    let requests = Arc::new(Semaphore::new(AT_ONCE));
    let waiting: Arc<Mutex<VecDeque<Waiting>>> = Arc::default();
    // When the regions last changed: after a while without, glance less often.
    let mut last_change = Instant::now();
    loop {
        // Off, or 词典辅助: nothing is read.
        if !shared.reading_chat() {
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
            let started = Instant::now();
            match shared.capturer.look(&region.id, rect(region)).await {
                Ok(look) => {
                    let tracker = trackers.entry(region.id.clone()).or_default();
                    let new = match look {
                        Look::Unchanged => tracker.unchanged(),
                        Look::Moving => {
                            last_change = Instant::now();
                            Vec::new()
                        }
                        Look::Read { lines, settled } => {
                            shared.speed.note(Step::Reading, started.elapsed());
                            if let Some(level) = lines.iter().filter_map(|l| guide::level_up(&l.text)).max() {
                                crate::leveled_up(&app, &shared, level);
                            }
                            last_change = Instant::now();
                            let mut frame = read_messages(&lines);
                            let own = &settings.player_names;
                            frame.retain(|m| wants_translation(m, own) || shown_as_is(m, own));
                            if settled {
                                tracker.update_settled(frame)
                            } else {
                                tracker.update(frame)
                            }
                        }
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
                        keyword: keywords::find(&settings.keywords, &message.body),
                        time: message.time,
                        channel_color: message.colors.channel.map(hex),
                        author_color: message.colors.author.map(hex),
                        link_colors: message.colors.links.iter().map(|c| c.map(hex)).collect(),
                        channel: message.channel,
                        author: message.author,
                        body: message.body,
                    }
                })
                .collect();
            let _ = app.emit("chat-lines", &lines);
            // Chinese needs no AI: it is its own translation. In AI 辅助 it is
            // not shown at all (unless it has a keyword), and neither is
            // English the AI finds nothing to say about.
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
            let (at_once, lines) = without_asking(&shared, &settings, lines);
            if !at_once.is_empty() {
                let _ = app.emit("chat-translated", &at_once);
            }
            save_soon(&shared);
            if !lines.is_empty() {
                lock(&waiting).push_back(Waiting { lines, context, shown: Instant::now() });
                let (permit, waiting, app, shared) = (requests.clone(), waiting.clone(), app.clone(), shared.clone());
                tokio::spawn(async move {
                    let Ok(_permit) = permit.acquire_owned().await else { return };
                    // What piled up while the AI was answering goes in one
                    // request, so that a busy chat does not queue requests
                    // that each wait for the one before.
                    while let Some(batch) = take(&waiting) {
                        translate(&app, &shared, &shared.settings(), &batch).await;
                    }
                });
            }
        }

        continue_after(&shared, last_change).await;
    }
}

fn lock(waiting: &Mutex<VecDeque<Waiting>>) -> std::sync::MutexGuard<'_, VecDeque<Waiting>> {
    waiting.lock().unwrap_or_else(|e| e.into_inner())
}

/// The lines whose translation is known, from the common phrases or because
/// they came by before; and the others.
fn without_asking(shared: &Shared, settings: &Settings, lines: Vec<ChatLine>) -> (Vec<Translated>, Vec<ChatLine>) {
    let by = known::made_by(settings);
    let count = lines.len();
    let mut at_once = Vec::new();
    let mut others = Vec::new();
    let mut from_phrases = 0;
    for line in lines {
        // The phrases are translations: AI 辅助 explains instead.
        let phrase = if settings.mode == FULL { phrases::translate(&line.body) } else { None };
        from_phrases += usize::from(phrase.is_some());
        match phrase.or_else(|| settings.keep_translations.then(|| shared.known.recall(&by, &line)).flatten()) {
            Some(zh) => at_once.push(Translated { id: line.id, zh }),
            None => others.push(line),
        }
    }
    if count > 0 {
        shared.known.count(count, from_phrases, at_once.len() - from_phrases);
    }
    (at_once, others)
}

/// How long new translations may be in memory only.
const SAVE_AFTER: Duration = Duration::from_secs(5 * 60);

fn save_soon(shared: &Arc<Shared>) {
    if shared.known.save_wanted() {
        let shared = shared.clone();
        tokio::spawn(async move {
            tokio::time::sleep(SAVE_AFTER).await;
            let _ = tokio::task::spawn_blocking(move || shared.known.save()).await;
        });
    }
}

/// The lines waiting, oldest first, as one batch of at most MOST_LINES (or
/// what one capture found).
fn take(waiting: &Mutex<VecDeque<Waiting>>) -> Option<Waiting> {
    let mut waiting = lock(waiting);
    let mut batch = waiting.pop_front()?;
    while let Some(next) = waiting.front() {
        if batch.lines.len() + next.lines.len() > MOST_LINES {
            break;
        }
        let next = waiting.pop_front().expect("just looked");
        batch.lines.extend(next.lines);
    }
    Some(batch)
}

/// Waits until the next glance: less often once the regions have not
/// changed for a while.
async fn continue_after(shared: &Shared, last_change: Instant) {
    let wait = Duration::from_millis(scan_wait(shared.settings().scan_ms, last_change.elapsed()));
    tokio::select! {
        _ = tokio::time::sleep(wait) => {}
        _ = shared.wake.notified() => {}
    }
}

/// After this long without a change, glances slow down to IDLE_SCAN_MS.
const IDLE_AFTER: Duration = Duration::from_secs(10);

fn scan_wait(scan_ms: u64, since_change: Duration) -> u64 {
    if since_change >= IDLE_AFTER {
        scan_ms.max(IDLE_SCAN_MS)
    } else {
        scan_ms
    }
}

fn display(line: &ChatLine) -> String {
    Message {
        time: None,
        channel: line.channel.clone(),
        author: line.author.clone(),
        body: line.body.clone(),
        outgoing: false,
        ..Message::default()
    }
    .display()
}

async fn translate(app: &AppHandle, shared: &Shared, settings: &Settings, batch: &Waiting) {
    let Waiting { lines, context, shown } = batch;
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
    let assist = settings.mode == ASSIST;
    let user = prompts::translate_user(&numbered, &hints, context, assist);
    let schema = prompts::translate_schema();
    let system = if assist { prompts::ASSIST_SYSTEM } else { prompts::TRANSLATE_SYSTEM };
    let ask = Ask { system, user: &user, schema: &schema, max_tokens: 4000, picture: None };
    let asked = Instant::now();
    let answer = ask_json(&shared.client, &endpoint, &ask).await;
    shared.speed.note(Step::Answer, asked.elapsed());
    match answer {
        Ok(value) => {
            shared.speed.note(Step::Translated, shown.elapsed());
            let answers = prompts::parse_translations(&value);
            let mut done: Vec<Translated> = Vec::new();
            for (id, zh) in answers {
                if ids.contains(&id) && !done.iter().any(|d| d.id == id) {
                    done.push(Translated { id, zh });
                }
            }
            let missing: Vec<u64> = ids.iter().copied().filter(|id| !done.iter().any(|d| d.id == *id)).collect();
            let _ = app.emit("chat-translated", &done);
            if settings.keep_translations {
                let by = known::made_by(settings);
                for Translated { id, zh } in &done {
                    if let Some(line) = lines.iter().find(|l| l.id == *id) {
                        shared.known.keep(&by, line, zh);
                    }
                }
            }
            if !missing.is_empty() {
                let _ = app.emit("chat-failed", Failed { ids: missing, error: "AI 没有翻这一句".into() });
            }
            shared.note_result(app, None);
        }
        Err(e) => fail(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glances_slow_down_when_nothing_changes() {
        assert_eq!(scan_wait(250, Duration::from_secs(2)), 250);
        assert_eq!(scan_wait(250, IDLE_AFTER), IDLE_SCAN_MS);
        // Never faster than chosen.
        assert_eq!(scan_wait(1000, IDLE_AFTER), 1000);
    }

    fn batch(first: u64, count: u64) -> Waiting {
        let line = |id| ChatLine { id, region: "r".into(), time: None, channel: None, author: None, body: "hi".into(), keyword: None, channel_color: None, author_color: None, link_colors: Vec::new() };
        Waiting { lines: (first..first + count).map(line).collect(), context: vec![format!("before {first}")], shown: Instant::now() }
    }

    #[test]
    fn waiting_lines_go_together() {
        let waiting = Mutex::new(VecDeque::from([batch(1, 2), batch(3, 3), batch(6, 16), batch(22, 30)]));
        let ids = |b: &Waiting| b.lines.iter().map(|l| l.id).collect::<Vec<_>>();
        // As many as fit in one request, with the chat before the first.
        let first = take(&waiting).unwrap();
        assert_eq!(ids(&first), (1..=5).collect::<Vec<_>>());
        assert_eq!(first.context, ["before 1"]);
        assert_eq!(ids(&take(&waiting).unwrap()).len(), 16);
        // What one capture found stays together.
        assert_eq!(ids(&take(&waiting).unwrap()).len(), 30);
        assert!(take(&waiting).is_none());
    }
}
