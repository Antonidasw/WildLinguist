//! Reading text in a part of the screen. On macOS: ScreenCaptureKit captures
//! only the framed rectangle (never the whole screen), leaving out this
//! app's own windows, and Vision recognizes the text on the Mac itself.
//! Nothing outside the frame is captured, and no image leaves the computer.
//!
//! The work runs on one thread of its own, which keeps the system objects
//! it reuses.

use std::sync::mpsc;

use crate::chatlines::OcrLine;

#[cfg(target_os = "macos")]
mod macos;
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

/// What reading a region found: None when it looks the same as last time.
pub type ReadResult = Result<Option<Vec<OcrLine>>, CaptureError>;

struct Job {
    /// Regions are compared with their own last capture.
    key: String,
    rect: Rect,
    only_if_changed: bool,
    reply: tokio::sync::oneshot::Sender<ReadResult>,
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
                while let Ok(job) = receiver.recv() {
                    #[cfg(any(target_os = "macos", target_os = "windows"))]
                    let result = worker.read(&job.key, job.rect, job.only_if_changed);
                    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
                    let result = {
                        let _ = (&job.key, job.rect, job.only_if_changed);
                        Err(CaptureError::Unsupported)
                    };
                    let _ = job.reply.send(result);
                }
            })
            .expect("capture thread");
        Capturer { jobs }
    }

    /// Captures a region and reads its text.
    pub async fn read(&self, key: &str, rect: Rect, only_if_changed: bool) -> ReadResult {
        let (reply, answer) = tokio::sync::oneshot::channel();
        self.jobs
            .send(Job { key: key.to_string(), rect, only_if_changed, reply })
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
        assert_eq!(runtime.block_on(capturer.read("a", rect, false)), Err(CaptureError::Unsupported));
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
