//! Reading text in a part of the screen. On macOS: ScreenCaptureKit captures
//! only the framed rectangle, leaving out this app's own windows, and Vision
//! recognizes the text on the Mac itself. For chat, nothing outside the
//! frame is captured, and no image leaves the computer.
//!
//! 问伴侣 is the exception: when the player opens it or clicks 看屏幕, the
//! whole screen the game is on is captured, once, as a picture for the AI
//! (or, if they chose so, only to read its text here). The picture is sent
//! only after they have agreed to it, and is never written to disk.
//!
//! The work runs on one thread of its own, which keeps the system objects
//! it reuses.
//!
//! Chat is watched in two steps. A glance copies the region and notes which
//! pixels look like text, every second pixel of every second row: cheap
//! enough to do several times a second. Only when that changes and then
//! holds still (the new line is drawn, the chat has stopped scrolling) is
//! the text read, from the capture already taken.

use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::chatlines::OcrLine;

#[cfg(target_os = "macos")]
mod macos;
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
mod picture;
#[cfg(target_os = "windows")]
mod win;

/// A rectangle in global screen points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// The scale of the screen it was framed on; only Windows needs it (see
    /// `to_pixels`).
    pub scale: Option<f64>,
}

/// A screen in pixels, as Windows counts them, and its scale (1.5 at 150 %).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub struct Screen {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub scale: f64,
}

/// A region as pixels (left, top, right, bottom), cut to the screen it is
/// on. Windows counts in pixels, and a region is kept in points: its points
/// times the scale of the screen it was framed on are its pixels. Regions
/// framed before that scale was kept are tried with each screen's own, which
/// is right unless the screens' scales differ.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn to_pixels(rect: Rect, screens: &[Screen]) -> Option<(i32, i32, i32, i32)> {
    screens.iter().find_map(|screen| {
        let scale = rect.scale.unwrap_or(screen.scale);
        let px = |v: f64| (v * scale).round() as i32;
        let (middle_x, middle_y) = (px(rect.x + rect.width / 2.0), px(rect.y + rect.height / 2.0));
        if middle_x < screen.left || middle_x >= screen.right || middle_y < screen.top || middle_y >= screen.bottom {
            return None;
        }
        Some((
            px(rect.x).max(screen.left),
            px(rect.y).max(screen.top),
            px(rect.x + rect.width).min(screen.right),
            px(rect.y + rect.height).min(screen.bottom),
        ))
    })
}

#[derive(Clone, Debug, PartialEq)]
pub enum CaptureError {
    /// macOS has not given the app the Screen Recording permission.
    Permission,
    Unsupported,
    Failed(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureError::Permission => write!(
                f,
                "没有「屏幕录制」权限：打开 系统设置 → 隐私与安全性 → 屏幕与系统录音，打开 WildLinguist，然后重启伴侣程序。"
            ),
            CaptureError::Unsupported => write!(f, "屏幕识字目前只支持 macOS 14 以上。"),
            CaptureError::Failed(why) => write!(f, "截取区域失败：{why}"),
        }
    }
}

/// What a look at a watched region found.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    /// The same text as when it was last read.
    Unchanged,
    /// Changing: a line being drawn, the chat scrolling.
    Moving,
    /// Read. `settled`: it had stopped changing, so what was read is whole;
    /// otherwise it was read because it would not hold still.
    Read { lines: Vec<OcrLine>, settled: bool },
}

pub type LookResult = Result<Look, CaptureError>;

/// What a glance makes of a region's text pixels.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
enum Glance {
    Unchanged,
    Moving,
    /// Changed since it was read, and the same as the glance before.
    Settled,
    /// Changing for longer than `Watch::MOST_WAIT`: read it anyway.
    Overdue,
}

/// One region's text pixels: as last read, and at the last glance.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
#[derive(Default)]
struct Watch {
    read: Option<Vec<u64>>,
    last: Option<Vec<u64>>,
    moving_since: Option<Instant>,
    /// When the region was last read without its pixels to compare.
    read_blind: Option<Instant>,
}

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
impl Watch {
    /// Text that keeps changing (a busy scene behind a see-through chat,
    /// video noise in a game streamed from the cloud) is read this often.
    const MOST_WAIT: Duration = Duration::from_millis(1000);

    fn glance(&mut self, ink: &[u64], now: Instant) -> Glance {
        let as_read = self.read.as_deref().is_some_and(|r| same_ink(r, ink));
        let as_last = self.last.as_deref().is_some_and(|l| same_ink(l, ink));
        self.last = Some(ink.to_vec());
        if as_read {
            self.moving_since = None;
            return Glance::Unchanged;
        }
        if as_last {
            return Glance::Settled;
        }
        let since = *self.moving_since.get_or_insert(now);
        if now.duration_since(since) >= Self::MOST_WAIT {
            return Glance::Overdue;
        }
        Glance::Moving
    }

    /// The text was read; later glances compare with it.
    fn was_read(&mut self, ink: Vec<u64>) {
        self.read = Some(ink);
        self.moving_since = None;
    }
}

/// Looks at a region, keyed for its watch; reads its text when the watch
/// says so. Without a key (or `ink`, when the pixels cannot be had) it is
/// read right away.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn look_with(
    watches: &mut HashMap<String, Watch>,
    key: Option<&str>,
    ink: Option<Vec<u64>>,
    recognize: impl FnOnce() -> Result<Vec<OcrLine>, CaptureError>,
) -> LookResult {
    let Some(key) = key else {
        return Ok(Look::Read { lines: recognize()?, settled: true });
    };
    let Some(ink) = ink else {
        // No pixels to compare (a capture in a format not looked into): no
        // telling when the text changed, so it is read now and then, and
        // what is read counts once seen twice.
        let now = Instant::now();
        let watch = watches.entry(key.to_string()).or_default();
        if watch.read_blind.is_some_and(|at| now.duration_since(at) < Watch::MOST_WAIT) {
            return Ok(Look::Moving);
        }
        let lines = recognize()?;
        if let Some(watch) = watches.get_mut(key) {
            watch.read_blind = Some(now);
        }
        return Ok(Look::Read { lines, settled: false });
    };
    let watch = watches.entry(key.to_string()).or_default();
    let glance = watch.glance(&ink, Instant::now());
    match glance {
        Glance::Unchanged => Ok(Look::Unchanged),
        Glance::Moving => Ok(Look::Moving),
        Glance::Settled | Glance::Overdue => {
            let lines = recognize()?;
            if let Some(watch) = watches.get_mut(key) {
                watch.was_read(ink);
            }
            Ok(Look::Read { lines, settled: glance == Glance::Settled })
        }
    }
}

type Reply<T> = tokio::sync::oneshot::Sender<Result<T, CaptureError>>;

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
enum Job {
    /// Read a region's text. Watched regions are compared with their own
    /// earlier captures; without a key the region is read right away.
    Look { key: Option<String>, rect: Rect, reply: Reply<Look> },
    /// Take a picture of a region: a JPEG in base64.
    Picture { rect: Rect, reply: Reply<String> },
}

/// Hands work to the capture thread.
pub struct Capturer {
    jobs: mpsc::Sender<Job>,
}

impl Capturer {
    pub fn start() -> Capturer {
        let (jobs, receiver) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("capture".into())
            .spawn(move || {
                #[cfg(target_os = "macos")]
                let mut worker = macos::Worker::new();
                #[cfg(target_os = "windows")]
                let mut worker = win::Worker::new();
                #[cfg(any(target_os = "macos", target_os = "windows"))]
                while let Ok(job) = receiver.recv() {
                    match job {
                        Job::Look { key, rect, reply } => drop(reply.send(worker.look(key.as_deref(), rect))),
                        Job::Picture { rect, reply } => drop(reply.send(worker.picture(rect))),
                    }
                }
                #[cfg(not(any(target_os = "macos", target_os = "windows")))]
                while let Ok(job) = receiver.recv() {
                    match job {
                        Job::Look { reply, .. } => drop(reply.send(Err(CaptureError::Unsupported))),
                        Job::Picture { reply, .. } => drop(reply.send(Err(CaptureError::Unsupported))),
                    }
                }
            })
            .expect("capture thread");
        Capturer { jobs }
    }

    /// Glances at a watched region, and reads its text when it has changed
    /// and holds still.
    pub async fn look(&self, key: &str, rect: Rect) -> LookResult {
        self.send(|reply| Job::Look { key: Some(key.to_string()), rect, reply }).await
    }

    /// Captures a region and reads its text, whatever it looked like before.
    pub async fn read(&self, rect: Rect) -> Result<Vec<OcrLine>, CaptureError> {
        match self.send(|reply| Job::Look { key: None, rect, reply }).await? {
            Look::Read { lines, .. } => Ok(lines),
            _ => Ok(Vec::new()),
        }
    }

    /// Takes a picture of a region: a JPEG in base64, scaled down if large.
    pub async fn picture(&self, rect: Rect) -> Result<String, CaptureError> {
        self.send(|reply| Job::Picture { rect, reply }).await
    }

    async fn send<T>(&self, job: impl FnOnce(Reply<T>) -> Job) -> Result<T, CaptureError> {
        let (reply, answer) = tokio::sync::oneshot::channel();
        self.jobs
            .send(job(reply))
            .map_err(|_| CaptureError::Failed("截屏线程停了".into()))?;
        answer.await.map_err(|_| CaptureError::Failed("截屏线程停了".into()))?
    }
}

pub fn supported() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
}

/// Whether the app may capture the screen. Asking does not show anything.
pub fn has_permission() -> bool {
    #[cfg(target_os = "macos")]
    {
        macos::has_permission()
    }
    // Windows does not ask for a permission.
    #[cfg(not(target_os = "macos"))]
    {
        cfg!(target_os = "windows")
    }
}

/// Asks macOS for the Screen Recording permission. The first time this
/// shows the system's prompt; later, only System Settings can change it.
pub fn request_permission() -> bool {
    #[cfg(target_os = "macos")]
    {
        macos::request_permission()
    }
    // Windows does not ask for a permission.
    #[cfg(not(target_os = "macos"))]
    {
        cfg!(target_os = "windows")
    }
}

/// Pixels that look like chat text: bright or strongly coloured. The game
/// world moving behind a dark chat background does not change them, so a
/// capture whose text pixels are the same as last time needs no reading.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
pub fn ink(pixels: &[u8], width: usize, height: usize, bytes_per_row: usize, alpha_at: usize) -> Vec<u64> {
    const STEP: usize = 2;
    let columns = width.div_ceil(STEP);
    let rows = height.div_ceil(STEP);
    let mut bits = vec![0u64; (columns * rows).div_ceil(64)];
    let mut n = 0;
    for y in (0..height).step_by(STEP) {
        let row = &pixels[y * bytes_per_row..];
        for x in (0..width).step_by(STEP) {
            let p = &row[x * 4..x * 4 + 4];
            let mut brightest = 0;
            for (i, value) in p.iter().enumerate() {
                if i != alpha_at {
                    brightest = brightest.max(*value);
                }
            }
            if brightest >= 150 {
                bits[n / 64] |= 1 << (n % 64);
            }
            n += 1;
        }
    }
    bits
}

/// Whether two captures' text pixels are the same, give or take a little
/// flicker at the edges of letters.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
pub fn same_ink(a: &[u64], b: &[u64]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let differing: u32 = a.iter().zip(b).map(|(x, y)| (x ^ y).count_ones()).sum();
    let total = (a.len() * 64) as u32;
    differing * 500 <= total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ink_ignores_dark_pixels_and_alpha() {
        // One BGRA pixel each.
        let bit = |pixel: [u8; 4], alpha_at: usize| ink(&pixel, 1, 1, 4, alpha_at)[0];
        assert_eq!(bit([255, 255, 255, 255], 3), 1);
        assert_eq!(bit([10, 10, 200, 255], 3), 1);
        assert_eq!(bit([10, 10, 10, 255], 3), 0);
        assert_eq!(bit([255, 10, 10, 10], 0), 0);
        // Every second pixel and row is looked at.
        let row = [255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255];
        assert_eq!(ink(&row, 3, 1, 12, 3)[0], 0b11);
    }

    #[test]
    fn small_flicker_is_the_same() {
        let a = vec![0u64; 100];
        let mut b = a.clone();
        b[3] = 0b11;
        assert!(same_ink(&a, &b));
        b[4] = u64::MAX;
        assert!(!same_ink(&a, &b));
        assert!(!same_ink(&a, &a[..50]));
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    #[test]
    fn other_systems_say_unsupported() {
        let capturer = Capturer::start();
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let rect = Rect { x: 0.0, y: 0.0, width: 10.0, height: 10.0, scale: None };
        assert_eq!(runtime.block_on(capturer.look("a", rect)), Err(CaptureError::Unsupported));
        assert_eq!(runtime.block_on(capturer.picture(rect)), Err(CaptureError::Unsupported));
    }

    fn line(text: &str) -> OcrLine {
        OcrLine { text: text.into(), confidence: 1.0, x: 0.0, y: 0.0, width: 1.0, height: 0.1, ..OcrLine::default() }
    }

    #[test]
    fn a_watch_waits_for_the_text_to_hold_still() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let (a, b, c) = (vec![0u64; 10], vec![u64::MAX; 10], vec![0xffff_0000u64; 10]);
        let mut watch = Watch::default();
        // Nothing seen before: read once it holds still.
        assert_eq!(watch.glance(&a, at(0)), Glance::Moving);
        assert_eq!(watch.glance(&a, at(250)), Glance::Settled);
        watch.was_read(a.clone());
        assert_eq!(watch.glance(&a, at(500)), Glance::Unchanged);
        // A new line: changing, then still.
        assert_eq!(watch.glance(&b, at(750)), Glance::Moving);
        assert_eq!(watch.glance(&b, at(1000)), Glance::Settled);
        // Not read (reading failed): it is still settled next time.
        assert_eq!(watch.glance(&b, at(1250)), Glance::Settled);
        watch.was_read(b.clone());
        // Changing all the time: read after MOST_WAIT.
        let mut glances = Vec::new();
        for i in 0..6 {
            glances.push(watch.glance(if i % 2 == 0 { &c } else { &a }, at(1500 + i * 250)));
        }
        assert_eq!(glances[..4], [Glance::Moving; 4]);
        assert_eq!(glances[4], Glance::Overdue);
        // Back to what was read.
        assert_eq!(watch.glance(&b, at(3000)), Glance::Unchanged);
    }

    #[test]
    fn look_reads_only_when_the_watch_says_so() {
        let mut watches = HashMap::new();
        let mut reads = 0;
        let mut look = |ink: Vec<u64>| {
            look_with(&mut watches, Some("chat"), Some(ink), || {
                reads += 1;
                Ok(vec![line("hello")])
            })
            .unwrap()
        };
        let (a, b) = (vec![0u64; 10], vec![u64::MAX; 10]);
        assert_eq!(look(a.clone()), Look::Moving);
        assert_eq!(look(a.clone()), Look::Read { lines: vec![line("hello")], settled: true });
        assert_eq!(look(a.clone()), Look::Unchanged);
        assert_eq!(look(b.clone()), Look::Moving);
        assert_eq!(look(b), Look::Read { lines: vec![line("hello")], settled: true });
        assert_eq!(reads, 2);

        // A failed read is tried again at the next glance.
        let mut watches = HashMap::new();
        let failing = || Err(CaptureError::Failed("no".into()));
        assert_eq!(look_with(&mut watches, Some("chat"), Some(a.clone()), failing), Ok(Look::Moving));
        assert!(look_with(&mut watches, Some("chat"), Some(a.clone()), failing).is_err());
        let ok = || Ok(Vec::new());
        assert_eq!(look_with(&mut watches, Some("chat"), Some(a), ok), Ok(Look::Read { lines: vec![], settled: true }));

        // Unwatched, or no pixels to compare: read right away.
        let mut watches = HashMap::new();
        assert_eq!(look_with(&mut watches, None, None, ok), Ok(Look::Read { lines: vec![], settled: true }));
        assert_eq!(look_with(&mut watches, Some("x"), None, ok), Ok(Look::Read { lines: vec![], settled: false }));
        // ...but without pixels, not at every glance: what changed is not known.
        assert_eq!(look_with(&mut watches, Some("x"), None, ok), Ok(Look::Moving));
    }

    #[test]
    fn regions_become_pixels() {
        let screen = |left, right, scale| Screen { left, top: 0, right, bottom: 1440, scale };
        let rect = |x, scale| Rect { x, y: 20.0, width: 100.0, height: 50.0, scale };
        assert_eq!(to_pixels(rect(10.0, None), &[screen(0, 2560, 2.0)]), Some((20, 40, 220, 140)));
        assert_eq!(to_pixels(rect(10.0, Some(2.0)), &[screen(0, 2560, 2.0)]), Some((20, 40, 220, 140)));
        // Cut at the edge of the screen.
        assert_eq!(to_pixels(rect(-10.0, None), &[screen(0, 2560, 2.0)]), Some((0, 40, 180, 140)));
        assert_eq!(to_pixels(rect(5000.0, None), &[screen(0, 2560, 2.0)]), None);

        // A main screen at 100 % and one at 150 % to its right, from pixel
        // 2560. A region at pixel 2860 on the second is at point 1906.67.
        let screens = [screen(0, 2560, 1.0), screen(2560, 5120, 1.5)];
        let on_second = rect(2860.0 / 1.5, Some(1.5));
        assert_eq!(to_pixels(on_second, &screens), Some((2860, 30, 3010, 105)));
        // Without its scale it is taken to be on the first: why it is kept.
        assert_eq!(to_pixels(Rect { scale: None, ..on_second }, &screens), Some((1907, 20, 2007, 70)));
        let on_first = rect(300.0, Some(1.0));
        assert_eq!(to_pixels(on_first, &screens), Some((300, 20, 400, 70)));
    }
}
