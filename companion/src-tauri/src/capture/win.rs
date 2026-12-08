//! GDI screen capture and the text recognition built into Windows 10/11.
//!
//! Only the framed rectangle is copied off the screen, and the text is read
//! on this computer. The app's own windows are left out by marking them as
//! excluded from capture (see windows.rs).
//!
//! Windows reads one language per pass: its Chinese reader is weak at
//! English, and its English reader turns Chinese into garbage. Both are run,
//! and `merge` keeps the Chinese of one and the English of the other.

use std::collections::HashMap;
use std::ffi::c_void;

use windows_rs::core::{BOOL, HSTRING};
use windows_rs::Globalization::Language;
use windows_rs::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows_rs::Media::Ocr::OcrEngine;
use windows_rs::Security::Cryptography::CryptographicBuffer;
use windows_rs::Win32::Foundation::{LPARAM, RECT};
use windows_rs::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EnumDisplayMonitors, GdiFlush, GetDC,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, HMONITOR, SRCCOPY,
};
use windows_rs::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows_rs::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

use super::{ink, same_ink, CaptureError, ReadResult, Rect};
use crate::chatlines::OcrLine;
use crate::glossary::is_cjk;

fn failed(what: &str) -> impl Fn(windows_rs::core::Error) -> CaptureError + '_ {
    move |e| CaptureError::Failed(format!("{what}：{e}"))
}

pub struct Worker {
    engines: Option<Engines>,
    last_ink: HashMap<String, Vec<u64>>,
}

struct Engines {
    chinese: Option<OcrEngine>,
    english: Option<OcrEngine>,
}

impl Worker {
    pub fn new() -> Worker {
        // SAFETY: called once, on the capture thread. Failing means it is
        // already initialized, which is fine too.
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        Worker { engines: None, last_ink: HashMap::new() }
    }

    pub fn read(&mut self, key: &str, rect: Rect, only_if_changed: bool) -> ReadResult {
        let image = capture(rect)?;
        let ink_now = ink(&image.pixels, image.width, image.height, image.width * 4, 3);
        let unchanged = self.last_ink.get(key).is_some_and(|last| same_ink(last, &ink_now));
        if only_if_changed && unchanged {
            return Ok(None);
        }
        let lines = self.recognize(&image)?;
        self.last_ink.insert(key.to_string(), ink_now);
        Ok(Some(lines))
    }

    fn recognize(&mut self, image: &Image) -> Result<Vec<OcrLine>, CaptureError> {
        if self.engines.is_none() {
            self.engines = Some(Engines::load()?);
        }
        let engines = self.engines.as_ref().expect("just loaded");
        let (pixels, width, height) = prepare(image);
        let buffer = CryptographicBuffer::CreateFromByteArray(&pixels).map_err(failed("识字失败"))?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Gray8, width as i32, height as i32)
            .map_err(failed("识字失败"))?;
        let read = |engine: &Option<OcrEngine>| match engine {
            Some(engine) => read_words(engine, &bitmap).map_err(failed("识字失败")),
            None => Ok(Vec::new()),
        };
        let chinese = read(&engines.chinese)?;
        let english = read(&engines.english)?;
        Ok(merge(chinese, english)
            .into_iter()
            .map(|row| OcrLine {
                text: row.text,
                confidence: 1.0,
                x: row.left / width as f64,
                y: row.top / height as f64,
                width: (row.right - row.left) / width as f64,
                height: (row.bottom - row.top) / height as f64,
            })
            .collect())
    }
}

impl Engines {
    fn load() -> Result<Engines, CaptureError> {
        let engine = |tag: &str| {
            let language = Language::CreateLanguage(&HSTRING::from(tag)).ok()?;
            OcrEngine::TryCreateFromLanguage(&language).ok()
        };
        let engines = Engines { chinese: engine("zh-Hans-CN"), english: engine("en-US") };
        if engines.chinese.is_none() && engines.english.is_none() {
            return Err(CaptureError::Failed(
                "Windows 没装文字识别：打开 设置 → 时间和语言 → 语言和区域，给中文或英语装上「光学字符识别」。".into(),
            ));
        }
        Ok(engines)
    }
}

// Capturing. ---------------------------------------------------------------

/// Top-down BGRA pixels, no padding.
struct Image {
    pixels: Vec<u8>,
    width: usize,
    height: usize,
}

/// A memory bitmap that can be drawn on.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *const u8,
    width: usize,
    height: usize,
}

impl Canvas {
    fn new(width: i32, height: i32) -> Result<Canvas, CaptureError> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Negative: the first row is the top one.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: valid arguments; what is made here is freed in drop.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return Err(CaptureError::Failed("系统没有给画布".into()));
            }
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) if !bits.is_null() => bitmap,
                _ => {
                    let _ = DeleteDC(dc);
                    return Err(CaptureError::Failed("系统没有给画布".into()));
                }
            };
            let previous = SelectObject(dc, bitmap.into());
            Ok(Canvas { dc, bitmap, previous, bits: bits as *const u8, width: width as usize, height: height as usize })
        }
    }

    fn image(&self) -> Image {
        // SAFETY: the bitmap is width × height × 4 bytes and alive.
        let pixels = unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, self.width * self.height * 4).to_vec()
        };
        Image { pixels, width: self.width, height: self.height }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: made in new, freed once.
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

struct Screen {
    bounds: RECT,
    scale: f64,
}

fn screens() -> Vec<Screen> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, bounds: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: the system passes a valid rectangle; list is our Vec.
        unsafe {
            let (mut dpi, mut dpi_y) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            let list = &mut *(list.0 as *mut Vec<Screen>);
            list.push(Screen { bounds: *bounds, scale: dpi as f64 / 96.0 });
        }
        true.into()
    }
    let mut list: Vec<Screen> = Vec::new();
    // SAFETY: the callback only runs during the call, while list is alive.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut list as *mut Vec<Screen> as isize));
    }
    list
}

/// A region, saved in points (pixels divided by its screen's scale), as
/// pixels: left, top, right, bottom, cut to the screen it is on.
fn to_pixels(rect: Rect, screens: &[Screen]) -> Option<(i32, i32, i32, i32)> {
    screens.iter().find_map(|screen| {
        let px = |v: f64| (v * screen.scale).round() as i32;
        let (middle_x, middle_y) = (px(rect.x + rect.width / 2.0), px(rect.y + rect.height / 2.0));
        let b = screen.bounds;
        if middle_x < b.left || middle_x >= b.right || middle_y < b.top || middle_y >= b.bottom {
            return None;
        }
        Some((
            px(rect.x).max(b.left),
            px(rect.y).max(b.top),
            px(rect.x + rect.width).min(b.right),
            px(rect.y + rect.height).min(b.bottom),
        ))
    })
}

fn capture(rect: Rect) -> Result<Image, CaptureError> {
    let (left, top, right, bottom) = to_pixels(rect, &screens())
        .ok_or_else(|| CaptureError::Failed("框选的区域不在任何一块屏幕上，请重新框选。".into()))?;
    let (width, height) = (right - left, bottom - top);
    if width < 4 || height < 4 {
        return Err(CaptureError::Failed("框选的区域太小，请重新框选。".into()));
    }
    let canvas = Canvas::new(width, height)?;
    // SAFETY: both device contexts are valid during the copy.
    unsafe {
        let screen = GetDC(None);
        let copied = BitBlt(canvas.dc, 0, 0, width, height, Some(screen), left, top, SRCCOPY);
        ReleaseDC(None, screen);
        copied.map_err(failed("截屏失败"))?;
    }
    Ok(canvas.image())
}

// Reading. -----------------------------------------------------------------

/// Dark text on white, in gray: chat colours all become the same. Small
/// captures are doubled in size, which the reader likes better.
fn prepare(image: &Image) -> (Vec<u8>, usize, usize) {
    let (w, h) = (image.width, image.height);
    let gray: Vec<u8> = image.pixels.chunks_exact(4).map(|p| 255 - p[0].max(p[1]).max(p[2])).collect();
    let most = OcrEngine::MaxImageDimension().unwrap_or(2600) as usize;
    if w * 2 > most.min(5000) || h * 2 > most.min(5000) {
        return (gray, w, h);
    }
    let mut big = Vec::with_capacity(w * h * 4);
    for y in 0..h * 2 {
        let (y0, y1) = (y / 2, ((y + 1) / 2).min(h - 1));
        for x in 0..w * 2 {
            let (x0, x1) = (x / 2, ((x + 1) / 2).min(w - 1));
            let sum = gray[y0 * w + x0] as u32 + gray[y0 * w + x1] as u32 + gray[y1 * w + x0] as u32 + gray[y1 * w + x1] as u32;
            big.push((sum / 4) as u8);
        }
    }
    (big, w * 2, h * 2)
}

#[derive(Clone, Debug, PartialEq)]
struct Word {
    text: String,
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    english: bool,
}

impl Word {
    fn is_chinese(&self) -> bool {
        // Not punctuation, nor the strokes that l, I and | are misread as.
        self.text.chars().any(|c| is_cjk(c) && c.is_alphabetic() && !"\u{4e28}\u{4e85}\u{4e3f}\u{5202}".contains(c))
    }

    fn overlap(&self, other: &Word) -> f64 {
        (self.right.min(other.right) - self.left.max(other.left)).max(0.0)
    }
}

/// The lines one reader found, as words.
fn read_words(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> windows_rs::core::Result<Vec<Vec<Word>>> {
    let english = engine.RecognizerLanguage()?.LanguageTag()?.to_string().starts_with("en");
    let result = engine.RecognizeAsync(bitmap)?.join()?;
    let mut lines = Vec::new();
    for line in result.Lines()? {
        let mut words = Vec::new();
        for word in line.Words()? {
            let b = word.BoundingRect()?;
            words.push(Word {
                text: word.Text()?.to_string(),
                left: b.X as f64,
                top: b.Y as f64,
                right: (b.X + b.Width) as f64,
                bottom: (b.Y + b.Height) as f64,
                english,
            });
        }
        if !words.is_empty() {
            lines.push(words);
        }
    }
    Ok(lines)
}

#[derive(Debug)]
struct Row {
    text: String,
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

/// Words on one visual line, from both readers.
struct Both {
    top: f64,
    bottom: f64,
    chinese: Vec<Word>,
    english: Vec<Word>,
}

fn merge(chinese: Vec<Vec<Word>>, english: Vec<Vec<Word>>) -> Vec<Row> {
    let mut rows: Vec<Both> = Vec::new();
    for line in chinese.into_iter().chain(english) {
        let top = line.iter().map(|w| w.top).fold(f64::MAX, f64::min);
        let bottom = line.iter().map(|w| w.bottom).fold(f64::MIN, f64::max);
        let middle = (top + bottom) / 2.0;
        let near = rows.iter_mut().find(|r| ((r.top + r.bottom) / 2.0 - middle).abs() < 0.5 * (r.bottom - r.top).min(bottom - top));
        let row = match near {
            Some(row) => row,
            None => {
                rows.push(Both { top, bottom, chinese: Vec::new(), english: Vec::new() });
                rows.last_mut().expect("just pushed")
            }
        };
        for word in line {
            if word.english {
                row.english.push(word);
            } else {
                row.chinese.push(word);
            }
        }
    }
    rows.sort_by(|a, b| a.top.total_cmp(&b.top));
    rows.into_iter().map(merge_row).collect()
}

fn merge_row(row: Both) -> Row {
    let (mut words, latin): (Vec<Word>, Vec<Word>) = row.chinese.into_iter().partition(Word::is_chinese);
    // The Chinese full stop, which the English reader takes for a zero.
    let stops: Vec<Word> = latin.iter().filter(|w| w.text == "。").cloned().collect();
    // English words, except those the English reader made out of Chinese.
    let chinese_count = words.len();
    for word in row.english {
        let covered: f64 = words[..chinese_count].iter().map(|c| c.overlap(&word)).sum();
        let swallowed = words[..chinese_count].iter().any(|c| c.overlap(&word) >= 0.5 * (c.right - c.left));
        let is_stop = matches!(word.text.as_str(), "0" | "O" | "o")
            && stops.iter().any(|s| s.overlap(&word) >= 0.5 * (word.right - word.left));
        if !swallowed && !is_stop && covered <= 0.3 * (word.right - word.left) {
            words.push(word);
        }
    }
    // What only the Chinese reader saw, like the "LF1M(" of "LF1M(缺1人)".
    let found = words.len();
    for word in latin {
        let covered: f64 = words[chinese_count..found].iter().map(|e| e.overlap(&word)).sum();
        if covered <= 0.3 * (word.right - word.left) {
            words.push(word);
        }
    }
    words.sort_by(|a, b| a.left.total_cmp(&b.left));

    let height = row.bottom - row.top;
    let mut text = String::new();
    for (i, word) in words.iter().enumerate() {
        if i > 0 {
            let before = &words[i - 1];
            let space = if before.is_chinese() && word.is_chinese() {
                false
            } else if before.english && word.english {
                true
            } else {
                word.left - before.right > 0.25 * height
            };
            if space {
                text.push(' ');
            }
        }
        text.push_str(&word.text);
    }
    // Channel 1 is easily read as a letter.
    let text = text.replace("[l.", "[1.").replace("[I.", "[1.");
    Row {
        text,
        left: words.iter().map(|w| w.left).fold(f64::MAX, f64::min),
        top: row.top,
        right: words.iter().map(|w| w.right).fold(f64::MIN, f64::max),
        bottom: row.bottom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chatlines::{messages, visual_lines};
    use windows_rs::Win32::Foundation::COLORREF;
    use windows_rs::Win32::Graphics::Gdi::{
        CreateFontW, SetBkMode, SetTextColor, TextOutW, ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS, TRANSPARENT,
    };

    fn word(text: &str, left: f64, right: f64, english: bool) -> Word {
        Word { text: text.into(), left, right, top: 0.0, bottom: 20.0, english }
    }

    #[test]
    fn chinese_from_one_reader_english_from_the_other() {
        let chinese = vec![vec![word("[", 0.0, 5.0, false), word("小", 6.0, 24.0, false), word("队", 25.0, 43.0, false), word("he11o", 60.0, 110.0, false)]];
        let english = vec![vec![word("[JVBA", 0.0, 44.0, true), word("hello", 60.0, 110.0, true), word("there", 118.0, 160.0, true)]];
        let rows = merge(chinese, english);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].text, "[小队 hello there");
    }

    #[test]
    fn full_stops_are_not_zeros() {
        let chinese = vec![vec![word("了", 0.0, 18.0, false), word("。", 20.0, 29.0, false), word("10", 40.0, 60.0, false)]];
        let english = vec![vec![word("T", 0.0, 18.0, true), word("0", 20.0, 29.0, true), word("10", 40.0, 60.0, true)]];
        assert_eq!(merge(chinese, english)[0].text, "了。 10");
        // A zero that both see stays one.
        let both = |english| vec![vec![word("x", 0.0, 10.0, english), word("0", 20.0, 29.0, english)]];
        assert_eq!(merge(both(false), both(true))[0].text, "x 0");
    }

    #[test]
    fn regions_become_pixels() {
        let screen = |left, right, scale| Screen { bounds: RECT { left, top: 0, right, bottom: 1440 }, scale };
        let rect = Rect { x: 10.0, y: 20.0, width: 100.0, height: 50.0 };
        assert_eq!(to_pixels(rect, &[screen(0, 2560, 2.0)]), Some((20, 40, 220, 140)));
        // Cut at the edge of the screen.
        let rect = Rect { x: -10.0, y: 20.0, width: 100.0, height: 50.0 };
        assert_eq!(to_pixels(rect, &[screen(0, 2560, 2.0)]), Some((0, 40, 180, 140)));
        let rect = Rect { x: 5000.0, y: 20.0, width: 100.0, height: 50.0 };
        assert_eq!(to_pixels(rect, &[screen(0, 2560, 2.0)]), None);
    }

    #[test]
    fn captures_the_screen() {
        let image = capture(Rect { x: 0.0, y: 0.0, width: 60.0, height: 40.0 }).unwrap();
        assert_eq!(image.pixels.len(), image.width * image.height * 4);
    }

    /// Reads a screenshot: WL_IMAGE=chat.png cargo test --lib reads_a_file -- --ignored --nocapture
    #[test]
    #[ignore]
    fn reads_a_file() {
        let file = tauri::image::Image::from_path(std::env::var("WL_IMAGE").unwrap()).unwrap();
        let mut pixels = file.rgba().to_vec();
        pixels.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
        let image = Image { pixels, width: file.width() as usize, height: file.height() as usize };
        let found = Worker::new().recognize(&image).unwrap();
        for line in &found {
            println!("x {:.3} y {:.3} h {:.3}  {}", line.x, line.y, line.height, line.text);
        }
        for m in crate::chatlines::read_messages(&found) {
            println!("ai={} as_is={} {m:?}", crate::chatlines::wants_translation(&m, &[]), crate::chatlines::shown_as_is(&m, &[]));
        }
    }
    /// Chat lines drawn the way the game does, read back by Windows.
    #[test]
    fn reads_drawn_chat() {
        for size in [18, 22, 28] {
            let canvas = Canvas::new(900, 260).unwrap();
            let lines = [
                (0x00ff_aaaa, "03:45 [小队] [Bob]：need a tank for UBRS asap"),
                (0x00c0_c0ff, "03:45 [2. 交易 - 暴风城] [Annabel]：WTS Black Lotus 50g each"),
                (0x00ff_ffff, "03:46 [Cidney]说：anyone know where the trainer is?"),
                (0x0040_ff40, "03:46 [公会] [Derek]：gz on level 60 dude"),
                (0x00ff_80ff, "03:47 [Evan]悄悄地说：can you heal LF1M(缺1人) UBRS(黑上)"),
                (0x00c0_c0ff, "03:48 [1. 综合] [小明]：有人组队吗"),
            ];
            // SAFETY: drawing on our own bitmap.
            unsafe {
                for p in std::slice::from_raw_parts_mut(canvas.bits as *mut u8, canvas.width * canvas.height * 4) {
                    *p = 38;
                }
                let font = CreateFontW(
                    -size, 0, 0, 0, 500, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
                    ANTIALIASED_QUALITY, 0, &HSTRING::from("Microsoft YaHei"),
                );
                let old = SelectObject(canvas.dc, font.into());
                SetBkMode(canvas.dc, TRANSPARENT);
                for (i, (color, text)) in lines.iter().enumerate() {
                    SetTextColor(canvas.dc, COLORREF(*color));
                    let text: Vec<u16> = text.encode_utf16().collect();
                    let _ = TextOutW(canvas.dc, 8, 8 + i as i32 * (size * 4 / 3 + 2), &text);
                }
                SelectObject(canvas.dc, old);
                let _ = DeleteObject(font.into());
            }
            let mut worker = Worker::new();
            let started = std::time::Instant::now();
            let found = worker.recognize(&canvas.image()).unwrap();
            let took = started.elapsed();
            let visual = visual_lines(&found);
            println!("size {size}, {took:?}:");
            for line in &visual {
                println!("  {line}");
            }
            for message in messages(&visual) {
                println!("    {message:?}");
            }
            let found = messages(&visual);
            let authors: Vec<&str> = found.iter().filter_map(|m| m.author.as_deref()).collect();
            assert_eq!(authors[..5], ["Bob", "Annabel", "Cidney", "Derek", "Evan"], "size {size}");
            assert!(found.iter().all(|m| m.time.is_some()), "size {size}");
            let all = visual.join("\n").to_lowercase();
            for expected in ["need a tank", "black lotus", "where the trainer is", "on level 60 dude", "can you heal"] {
                assert!(all.contains(expected), "size {size}: no {expected:?}");
            }
        }
    }
}
