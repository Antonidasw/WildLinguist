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
        let rect = Rect { x: 0.0, y: 0.0, width: 10.0, height: 10.0 };
        assert_eq!(runtime.block_on(capturer.read("a", rect, false)), Err(CaptureError::Unsupported));
    }
}
