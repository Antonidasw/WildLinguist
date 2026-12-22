//! GDI screen capture and the text recognition built into Windows 10/11.
//!
//! Only the asked-for rectangle is copied off the screen, and the text is
//! read on this computer. The app's own windows are left out by marking them as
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
use windows_rs::Media::Ocr::{OcrEngine, OcrResult};
use windows_rs::Security::Cryptography::CryptographicBuffer;
use windows_rs::Win32::Foundation::{LPARAM, RECT};
use windows_rs::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EnumDisplayMonitors, GdiFlush, GetDC,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, HMONITOR, SRCCOPY,
};
use windows_rs::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows_rs::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

use super::picture::{pack, Pixels};
use super::{ink, look_with, to_pixels, CaptureError, LookResult, Rect, Screen, Watch};
use crate::chatlines::{OcrLine, Rgb};
use crate::glossary::is_cjk;

fn failed(what: &str) -> impl Fn(windows_rs::core::Error) -> CaptureError + '_ {
    move |e| CaptureError::Failed(format!("{what}：{e}"))
}

pub struct Worker {
    readers: Readers,
    watches: HashMap<String, Watch>,
}

/// The text readers, loaded the first time text is read, and the height
/// of the text in each region they watch.
#[derive(Default)]
struct Readers {
    engines: Option<Engines>,
    /// Of a line of text, in captured pixels, by the region's key: the
    /// middle one of the last read of it that found any. Each region's own,
    /// as two chat windows may have text of different sizes; reads without
    /// a key (a preview) leave them be.
    text_heights: HashMap<String, f64>,
}

/// Text at least this tall (a line, in pixels) is read as captured.
/// Smaller text is read better doubled in size; doubling text this size
/// splits wide Chinese characters in two (能 read as 自) and makes the
/// English reader take "]" for "l".
const BIG_TEXT: f64 = 26.0;

struct Engines {
    chinese: Option<OcrEngine>,
    english: Option<OcrEngine>,
}

impl Worker {
    pub fn new() -> Worker {
        // SAFETY: called once, on the capture thread. Failing means it is
        // already initialized, which is fine too.
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        Worker { readers: Readers::default(), watches: HashMap::new() }
    }

    pub fn look(&mut self, key: Option<&str>, rect: Rect) -> LookResult {
        let image = capture(rect)?;
        let ink_now = key.map(|_| ink(&image.pixels, image.width, image.height, image.width * 4, 3));
        let readers = &mut self.readers;
        look_with(&mut self.watches, key, ink_now, || readers.recognize(&image, key))
    }

    pub fn picture(&mut self, rect: Rect) -> Result<String, CaptureError> {
        let image = capture(rect)?;
        pack(&Pixels {
            bytes: &image.pixels,
            width: image.width,
            height: image.height,
            bytes_per_row: image.width * 4,
            rgb: [2, 1, 0],
        })
    }
}

impl Readers {
    fn recognize(&mut self, image: &Image, key: Option<&str>) -> Result<Vec<OcrLine>, CaptureError> {
        let height = |lines: &[OcrLine]| {
            let mut heights: Vec<f64> = lines.iter().map(|l| l.height * image.height as f64).collect();
            heights.sort_by(f64::total_cmp);
            heights.get(heights.len() / 2).copied()
        };
        let known = key.and_then(|k| self.text_heights.get(k)).copied();
        let mut lines = self.recognize_at(image, known.is_none_or(|h| h < BIG_TEXT))?;
        let mut measured = height(&lines);
        // Not known yet (a region's first read, a preview), and big: read
        // again as captured, as it would be from now on.
        if known.is_none() && measured.is_some_and(|h| h >= BIG_TEXT) {
            lines = self.recognize_at(image, false)?;
            measured = height(&lines).or(measured);
        }
        if let (Some(key), Some(measured)) = (key, measured) {
            self.text_heights.insert(key.to_string(), measured);
        }
        Ok(lines)
    }

    fn recognize_at(&mut self, image: &Image, double: bool) -> Result<Vec<OcrLine>, CaptureError> {
        if self.engines.is_none() {
            self.engines = Some(Engines::load()?);
        }
        let engines = self.engines.as_ref().expect("just loaded");
        let (pixels, width, height) = prepare(image, double);
        let buffer = CryptographicBuffer::CreateFromByteArray(&pixels).map_err(failed("识字失败"))?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Gray8, width as i32, height as i32)
            .map_err(failed("识字失败"))?;
        // Both readers start before either is waited for: they run at the
        // same time.
        let start = |engine: &Option<OcrEngine>| engine.as_ref().map(|e| e.RecognizeAsync(&bitmap)).transpose();
        let chinese = start(&engines.chinese).map_err(failed("识字失败"))?;
        let english = start(&engines.english).map_err(failed("识字失败"))?;
        let words = |result: windows_rs::core::Result<OcrResult>, english: bool| {
            result.and_then(|result| read_words(&result, english)).map_err(failed("识字失败"))
        };
        let mut chinese = chinese.map(|reading| words(reading.join(), false)).transpose()?.unwrap_or_default();
        let mut english = english.map(|reading| words(reading.join(), true)).transpose()?.unwrap_or_default();
        let scale = width as f64 / image.width as f64;
        for word in chinese.iter_mut().chain(english.iter_mut()).flatten() {
            word.color = color_of(image, word.left / scale, word.top / scale, word.right / scale, word.bottom / scale);
        }
        Ok(merge(chinese, english)
            .into_iter()
            .map(|row| OcrLine {
                text: row.text,
                confidence: 1.0,
                x: row.left / width as f64,
                y: row.top / height as f64,
                width: (row.right - row.left) / width as f64,
                height: (row.bottom - row.top) / height as f64,
                colors: row.colors,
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

fn screens() -> Vec<Screen> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, bounds: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: the system passes a valid rectangle; list is our Vec.
        unsafe {
            let (mut dpi, mut dpi_y) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            let list = &mut *(list.0 as *mut Vec<Screen>);
            let b = *bounds;
            list.push(Screen { left: b.left, top: b.top, right: b.right, bottom: b.bottom, scale: dpi as f64 / 96.0 });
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

/// The colour of the text in a box of a capture: of its brightest pixels,
/// which are the letters rather than their dark outline or the background.
fn color_of(image: &Image, left: f64, top: f64, right: f64, bottom: f64) -> Option<Rgb> {
    let clamp = |v: f64, most: usize| (v.max(0.0) as usize).min(most);
    let (x0, x1) = (clamp(left, image.width), clamp(right.ceil(), image.width));
    let (y0, y1) = (clamp(top, image.height), clamp(bottom.ceil(), image.height));
    let pixel = |x: usize, y: usize| {
        let i = (y * image.width + x) * 4;
        [image.pixels[i + 2], image.pixels[i + 1], image.pixels[i]]
    };
    let mut brightest = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            brightest = brightest.max(pixel(x, y).into_iter().max().unwrap_or(0));
        }
    }
    if brightest < 110 {
        return None;
    }
    let floor = brightest as u32 * 3 / 4;
    let (mut sum, mut n) = ([0u32; 3], 0u32);
    for y in y0..y1 {
        for x in x0..x1 {
            let p = pixel(x, y);
            if p.into_iter().max().unwrap_or(0) as u32 >= floor {
                for c in 0..3 {
                    sum[c] += p[c] as u32;
                }
                n += 1;
            }
        }
    }
    (n > 0).then(|| sum.map(|v| (v / n) as u8))
}

/// Dark text on white, in gray: chat colours all become the same. Small
/// text is doubled in size (see BIG_TEXT), if the reader takes images that
/// big.
fn prepare(image: &Image, double: bool) -> (Vec<u8>, usize, usize) {
    let (w, h) = (image.width, image.height);
    let gray: Vec<u8> = image.pixels.chunks_exact(4).map(|p| 255 - p[0].max(p[1]).max(p[2])).collect();
    let most = OcrEngine::MaxImageDimension().unwrap_or(2600) as usize;
    if !double || w * 2 > most.min(5000) || h * 2 > most.min(5000) {
        return (gray, w, h);
    }
    let mut big = Vec::with_capacity(w * h * 4);
    for y in 0..h * 2 {
        let (y0, y1) = (y / 2, y.div_ceil(2).min(h - 1));
        for x in 0..w * 2 {
            let (x0, x1) = (x / 2, x.div_ceil(2).min(w - 1));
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
    color: Option<Rgb>,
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
fn read_words(result: &OcrResult, english: bool) -> windows_rs::core::Result<Vec<Vec<Word>>> {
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
                color: None,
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
    /// One for each character of text.
    colors: Vec<Option<Rgb>>,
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

/// The beginning and end of an English word that lie outside the Chinese
/// characters it runs into, its letters taken to be evenly spread. Only
/// pieces of plain ASCII with a letter or digit in them: what the English
/// reader makes of Chinese is not.
fn outside(word: &Word, chinese: &[Word]) -> Vec<Word> {
    let chars: Vec<char> = word.text.chars().collect();
    if chars.is_empty() {
        return Vec::new();
    }
    let step = (word.right - word.left) / chars.len() as f64;
    let inside = |i: usize| {
        let middle = word.left + step * (i as f64 + 0.5);
        chinese.iter().any(|c| middle >= c.left && middle <= c.right)
    };
    let piece = |from: usize, to: usize| -> Option<Word> {
        let text: String = chars[from..to].iter().collect();
        let plain = text.chars().all(|c| c.is_ascii_graphic()) && text.chars().any(|c| c.is_ascii_alphanumeric());
        plain.then(|| Word {
            text,
            left: word.left + step * from as f64,
            right: word.left + step * to as f64,
            ..word.clone()
        })
    };
    // No letter falls on a character (they sit between them): the whole
    // word, if it is plain English.
    let Some(first) = (0..chars.len()).find(|&i| inside(i)) else {
        return piece(0, chars.len()).into_iter().collect();
    };
    let last = (0..chars.len()).rev().find(|&i| inside(i)).unwrap_or(first);
    // Letters are not evenly wide, so where the Chinese begins is a guess.
    // A name's closing bracket is not: what follows it, run into the
    // Chinese, is that Chinese misread ("Thane]tBtBiU" for "Thane]悄悄地").
    let first = match chars[..first].iter().rposition(|&c| c == ']') {
        Some(end) if !chars[end + 1..first].contains(&' ') => end + 1,
        _ => first,
    };
    [piece(0, first), piece(last + 1, chars.len())].into_iter().flatten().collect()
}

fn merge_row(row: Both) -> Row {
    let (mut words, latin): (Vec<Word>, Vec<Word>) = row.chinese.into_iter().partition(Word::is_chinese);
    // The Chinese full stop, which the English reader takes for a zero.
    let stops: Vec<Word> = latin.iter().filter(|w| w.text == "。").cloned().collect();
    // English words, except what the English reader made out of Chinese.
    let chinese_count = words.len();
    let chinese = words.clone();
    for word in row.english {
        let covered: f64 = chinese.iter().map(|c| c.overlap(&word)).sum();
        let swallowed = chinese.iter().any(|c| c.overlap(&word) >= 0.5 * (c.right - c.left));
        let is_stop = matches!(word.text.as_str(), "0" | "O" | "o")
            && stops.iter().any(|s| s.overlap(&word) >= 0.5 * (word.right - word.left));
        if is_stop {
            continue;
        }
        if !swallowed && covered <= 0.3 * (word.right - word.left) {
            words.push(word);
        } else {
            // Run into Chinese, like "Gale]ih:" for "Gale]说：": the
            // English ends of it are still the better reading.
            words.extend(outside(&word, &chinese));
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
    let mut colors = Vec::new();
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
                colors.push(None);
            }
        }
        text.push_str(&word.text);
        colors.extend(word.text.chars().map(|_| word.color));
    }
    // Channel 1 is easily read as a letter.
    let text = text.replace("[l.", "[1.").replace("[I.", "[1.");
    Row {
        text,
        colors,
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
        Word { text: text.into(), left, right, top: 0.0, bottom: 20.0, english, color: None }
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
    fn english_running_into_chinese_keeps_its_english_end() {
        // "[Oren Gale]说：yo": the Chinese reader takes "l]" for 刂, the
        // English one takes 说 for "ih".
        let chinese = vec![vec![
            word("[OrenGal", 0.0, 100.0, false),
            word("刂", 100.0, 115.0, false),
            word("说", 118.0, 150.0, false),
            word("：", 152.0, 158.0, false),
            word("yo", 170.0, 190.0, false),
        ]];
        let english = vec![vec![word("[Oren", 0.0, 50.0, true), word("Gale]ih:", 55.0, 158.0, true), word("YO", 170.0, 190.0, true)]];
        let rows = merge(chinese, english);
        assert_eq!(rows[0].text, "[Oren Gale]说： YO");
        let message = &crate::chatlines::messages(&[rows[0].text.clone()])[0];
        assert_eq!(message.author.as_deref(), Some("Oren Gale"));
        assert_eq!(message.body, "YO");

        // What the English reader makes of Chinese is left out.
        let chinese = vec![vec![word("b", 0.0, 10.0, false), word("能", 40.0, 70.0, false), word("不", 72.0, 100.0, false)]];
        let english = vec![vec![word("kfzzfiÉöfi", 0.0, 100.0, true)]];
        assert_eq!(merge(chinese, english)[0].text, "kfzz能不");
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
    fn captures_the_screen() {
        let image = capture(Rect { x: 0.0, y: 0.0, width: 60.0, height: 40.0, scale: Some(1.0) }).unwrap();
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
        let found = Worker::new().readers.recognize(&image, Some("file")).unwrap();
        for line in &found {
            println!("x {:.3} y {:.3} h {:.3}  {}", line.x, line.y, line.height, line.text);
        }
        for m in crate::chatlines::read_messages(&found) {
            println!("ai={} as_is={} {m:?}", crate::chatlines::wants_translation(&m, &[]), crate::chatlines::shown_as_is(&m, &[]));
        }
    }

    /// Watches a region the way translating does, and says what each look
    /// cost: WL_RECT=x,y,width,height,scale WL_SECONDS=20 cargo test --lib
    /// watches_a_region -- --ignored --nocapture
    #[test]
    #[ignore]
    fn watches_a_region() {
        use super::super::Look;
        let v: Vec<f64> = std::env::var("WL_RECT").unwrap().split(',').map(|s| s.trim().parse().unwrap()).collect();
        let rect = Rect { x: v[0], y: v[1], width: v[2], height: v[3], scale: v.get(4).copied() };
        let seconds: u64 = std::env::var("WL_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
        // Count real pixels, as the app (whose manifest says so) does.
        // SAFETY: a plain setting of this process.
        unsafe {
            let _ = windows_rs::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
                windows_rs::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            );
        }
        let mut worker = Worker::new();
        let mut tracker = crate::chatlines::Tracker::default();
        let new_ones = |found: Vec<crate::chatlines::Message>, at: f64| {
            for m in found {
                println!("{at:>6.2}s NEW {}", m.display());
            }
        };
        let keep = |lines: &[OcrLine]| {
            let mut frame = crate::chatlines::read_messages(lines);
            frame.retain(|m| crate::chatlines::wants_translation(m, &[]) || crate::chatlines::shown_as_is(m, &[]));
            frame
        };
        let started = std::time::Instant::now();
        let (mut glances, mut glance_time) = (0u32, std::time::Duration::ZERO);
        while started.elapsed().as_secs() < seconds {
            let at = std::time::Instant::now();
            let look = worker.look(Some("chat"), rect).unwrap();
            let took = at.elapsed();
            match look {
                Look::Unchanged | Look::Moving => {
                    glances += 1;
                    glance_time += took;
                    if look == Look::Unchanged {
                        new_ones(tracker.unchanged(), started.elapsed().as_secs_f64());
                    }
                }
                Look::Read { lines, settled } => {
                    let at = started.elapsed().as_secs_f64();
                    println!("{at:>6.2}s read, settled {settled}, {took:?}, {} lines", lines.len());
                    if std::env::var("WL_VERBOSE").is_ok() {
                        for line in &lines {
                            println!("          {}", line.text);
                        }
                    }
                    let frame = keep(&lines);
                    new_ones(if settled { tracker.update_settled(frame) } else { tracker.update(frame) }, at);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        println!("{glances} glances, {:?} each", glance_time / glances.max(1));
    }

    /// Chat lines drawn the way the game does, read back by Windows.
    #[test]
    fn reads_drawn_chat() {
        for size in [14, 18, 22, 28, 34] {
            let canvas = Canvas::new(1700, 340).unwrap();
            let lines = [
                (0x00ff_aaaa, "03:45 [小队] [Bob Hale]：need a tank for UBRS asap"),
                (0x00c0_c0ff, "03:45 [2. 交易 - 暴风城] [Annabel Reed]：WTS Black Lotus 50g each"),
                (0x00ff_ffff, "03:46 [Cidney Moss]说：anyone know where the trainer is?"),
                (0x0040_ff40, "03:46 [公会] [Derek Vane]：gz on level 60 dude"),
                (0x00ff_80ff, "03:47 [Evan Thane]悄悄地说：can you heal LF1M(缺1人) UBRS(黑上)"),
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
            let mut readers = Readers::default();
            let image = canvas.image();
            // How each way does, to see where BIG_TEXT belongs.
            for double in [true, false] {
                let found = readers.recognize_at(&image, double).unwrap();
                let visual = visual_lines(&found);
                let found = messages(&visual);
                let authors: Vec<&str> = found.iter().filter_map(|m| m.author.as_deref()).collect();
                let all = visual.join("\n").to_lowercase();
                let words = ["need a tank", "black lotus", "where the trainer is", "on level 60 dude", "can you heal", "有人组队吗"];
                let good = words.iter().filter(|w| all.contains(*w)).count();
                println!("size {size} doubled {double}: {good}/6 texts, authors {authors:?}");
            }
            // Read as translating does: the second read knows the text's height.
            readers.recognize(&image, Some("chat")).unwrap();
            let height = readers.text_heights["chat"];
            println!("size {size}: text {height:.1} px, doubled next: {}", height < BIG_TEXT);
            let started = std::time::Instant::now();
            let found = readers.recognize(&image, Some("chat")).unwrap();
            let found_lines = found.clone();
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
            assert_eq!(authors[..5], ["Bob Hale", "Annabel Reed", "Cidney Moss", "Derek Vane", "Evan Thane"], "size {size}");
            assert!(found.iter().all(|m| m.time.is_some()), "size {size}");
            let all = visual.join("\n").to_lowercase();
            for expected in ["need a tank", "black lotus", "where the trainer is", "on level 60 dude", "can you heal"] {
                assert!(all.contains(expected), "size {size}: no {expected:?}");
            }
            // The colours the lines were drawn in (0x00bbggrr), as the names'.
            let read = crate::chatlines::read_messages(&found_lines);
            for (message, (color, _)) in read.iter().zip(&lines).take(5) {
                let drawn = [(color & 0xff) as u8, (color >> 8 & 0xff) as u8, (color >> 16 & 0xff) as u8];
                let got = message.colors.author.unwrap_or_else(|| panic!("size {size}: no colour for {message:?}"));
                let off = drawn.iter().zip(got).map(|(a, b)| a.abs_diff(b)).max().unwrap_or(0);
                assert!(off <= 40, "size {size}: {message:?} drawn {drawn:?}, read {got:?}");
            }
        }
    }
}
