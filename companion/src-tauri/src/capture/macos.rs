//! ScreenCaptureKit and Vision, macOS 14 and later.

use std::collections::HashMap;
use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::{autoreleasepool, Retained};
use objc2::AllocAnyThread;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGDataProvider, CGDisplayCopyDisplayMode, CGDisplayMode, CGImage, CGImageAlphaInfo,
    CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess,
};
use objc2_foundation::{NSArray, NSDictionary, NSError, NSString};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCScreenshotManager, SCShareableContent, SCStreamConfiguration, SCWindow,
};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};

use super::{ink, same_ink, CaptureError, ReadResult, Rect};
use crate::chatlines::OcrLine;

/// How long the list of displays and apps is reused.
const CONTENT_FRESH: Duration = Duration::from_secs(10);
/// How long to wait for the system to deliver a capture.
const WAIT: Duration = Duration::from_secs(5);
/// SCStreamErrorUserDeclined: no Screen Recording permission.
const USER_DECLINED: isize = -3801;

pub fn has_permission() -> bool {
    CGPreflightScreenCaptureAccess()
}

pub fn request_permission() -> bool {
    CGRequestScreenCaptureAccess()
}

/// Objects handed from the system's callback thread to ours.
struct Handed<T>(T);
// SAFETY: the object is retained and only used by the receiving thread
// after the callback has returned.
unsafe impl<T> Send for Handed<T> {}

fn error_of(error: *mut NSError) -> CaptureError {
    // SAFETY: the system passes a valid NSError or null.
    match unsafe { error.as_ref() } {
        Some(error) if error.code() == USER_DECLINED => CaptureError::Permission,
        Some(error) => CaptureError::Failed(error.localizedDescription().to_string()),
        None => CaptureError::Failed("系统没有给出原因".into()),
    }
}

pub struct Worker {
    content: Option<(Instant, Retained<SCShareableContent>)>,
    last_ink: HashMap<String, Vec<u64>>,
}

impl Worker {
    pub fn new() -> Worker {
        Worker { content: None, last_ink: HashMap::new() }
    }

    pub fn read(&mut self, key: &str, rect: Rect, only_if_changed: bool) -> ReadResult {
        if !has_permission() {
            return Err(CaptureError::Permission);
        }
        autoreleasepool(|_| {
            let result = self.read_once(key, rect, only_if_changed);
            if result.is_err() {
                // Displays may have changed; look again next time.
                self.content = None;
            }
            result
        })
    }

    fn shareable_content(&mut self) -> Result<Retained<SCShareableContent>, CaptureError> {
        if let Some((at, content)) = &self.content {
            if at.elapsed() < CONTENT_FRESH {
                return Ok(content.clone());
            }
        }
        let (sender, receiver) = mpsc::sync_channel::<Result<Handed<Retained<SCShareableContent>>, CaptureError>>(1);
        let block = RcBlock::new(move |content: *mut SCShareableContent, error: *mut NSError| {
            // SAFETY: the system passes a valid object or null.
            let result = match unsafe { Retained::retain(content) } {
                Some(content) => Ok(Handed(content)),
                None => Err(error_of(error)),
            };
            let _ = sender.try_send(result);
        });
        // SAFETY: the block lives until the system has called it.
        unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&block) };
        let content = receiver
            .recv_timeout(WAIT)
            .map_err(|_| CaptureError::Failed("系统没有回应".into()))??
            .0;
        self.content = Some((Instant::now(), content.clone()));
        Ok(content)
    }

    fn read_once(&mut self, key: &str, rect: Rect, only_if_changed: bool) -> ReadResult {
        let content = self.shareable_content()?;
        // SAFETY: plain getters on objects the system gave us.
        let displays = unsafe { content.displays() }.to_vec();
        let middle = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        let display = displays
            .iter()
            .find(|d| {
                let f = unsafe { d.frame() };
                middle.0 >= f.origin.x
                    && middle.0 < f.origin.x + f.size.width
                    && middle.1 >= f.origin.y
                    && middle.1 < f.origin.y + f.size.height
            })
            .ok_or_else(|| CaptureError::Failed("框选的区域不在任何一块屏幕上，请重新框选。".into()))?;
        let frame = unsafe { display.frame() };

        // The frame, inside this display, in points from its top left.
        let left = (rect.x - frame.origin.x).max(0.0);
        let top = (rect.y - frame.origin.y).max(0.0);
        let width = rect.width.min(frame.size.width - left);
        let height = rect.height.min(frame.size.height - top);
        if width < 4.0 || height < 4.0 {
            return Err(CaptureError::Failed("框选的区域太小，请重新框选。".into()));
        }
        let scale = display_scale(display);

        // Leave this app's windows (the translation overlay) out.
        let pid = std::process::id() as i32;
        let own: Vec<_> = unsafe { content.applications() }
            .to_vec()
            .into_iter()
            .filter(|app| unsafe { app.processID() } == pid)
            .collect();
        let excluded = NSArray::from_retained_slice(&own);
        let no_windows = NSArray::<SCWindow>::new();
        // SAFETY: all arguments are valid objects.
        let filter = unsafe {
            SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
                SCContentFilter::alloc(),
                display,
                &excluded,
                &no_windows,
            )
        };
        let config = unsafe { SCStreamConfiguration::new() };
        unsafe {
            config.setSourceRect(CGRect::new(CGPoint::new(left, top), CGSize::new(width, height)));
            config.setWidth((width * scale).round() as usize);
            config.setHeight((height * scale).round() as usize);
            config.setShowsCursor(false);
            config.setPixelFormat(u32::from_be_bytes(*b"BGRA"));
        }

        let image = capture(&filter, &config)?;
        let ink_now = image_ink(&image);
        if let Some(ink_now) = ink_now {
            let unchanged = self.last_ink.get(key).is_some_and(|last| same_ink(last, &ink_now));
            self.last_ink.insert(key.to_string(), ink_now);
            if only_if_changed && unchanged {
                return Ok(None);
            }
        }
        recognize(&image).map(Some)
    }
}

/// Pixels per point of a display: 2 on Retina screens.
fn display_scale(display: &SCDisplay) -> f64 {
    let id = unsafe { display.displayID() };
    let Some(mode) = CGDisplayCopyDisplayMode(id) else {
        return 2.0;
    };
    let points = CGDisplayMode::width(Some(&mode)) as f64;
    let pixels = CGDisplayMode::pixel_width(Some(&mode)) as f64;
    if points > 0.0 && pixels > 0.0 {
        (pixels / points).clamp(1.0, 3.0)
    } else {
        2.0
    }
}

fn capture(filter: &SCContentFilter, config: &SCStreamConfiguration) -> Result<CFRetained<CGImage>, CaptureError> {
    let (sender, receiver) = mpsc::sync_channel::<Result<CFRetained<CGImage>, CaptureError>>(1);
    let block = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
        let result = match NonNull::new(image) {
            // SAFETY: the system passes a valid image; retaining keeps it
            // after the callback returns.
            Some(image) => Ok(unsafe { CFRetained::retain(image) }),
            None => Err(error_of(error)),
        };
        let _ = sender.try_send(result);
    });
    // SAFETY: valid filter and configuration; the block lives until called.
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(filter, config, Some(&block));
    }
    receiver
        .recv_timeout(WAIT)
        .map_err(|_| CaptureError::Failed("系统没有回应".into()))?
}

/// The text-like pixels of a capture, or None if its pixel layout is not
/// the 32-bit one asked for.
fn image_ink(image: &CGImage) -> Option<Vec<u64>> {
    let width = CGImage::width(Some(image));
    let height = CGImage::height(Some(image));
    let bytes_per_row = CGImage::bytes_per_row(Some(image));
    if CGImage::bits_per_pixel(Some(image)) != 32 || width == 0 || height == 0 {
        return None;
    }
    let provider = CGImage::data_provider(Some(image))?;
    let data = CGDataProvider::data(Some(&provider))?;
    let length = data.length() as usize;
    if length < bytes_per_row * (height - 1) + width * 4 {
        return None;
    }
    // SAFETY: the data is alive for this function and `length` bytes long.
    let bytes = unsafe { std::slice::from_raw_parts(data.byte_ptr(), length) };
    let alpha = CGImage::alpha_info(Some(image));
    // kCGBitmapByteOrderMask and kCGBitmapByteOrder32Little.
    let little = CGImage::bitmap_info(Some(image)).bits() & 0x7000 == 2 << 12;
    let alpha_first = alpha == CGImageAlphaInfo::PremultipliedFirst
        || alpha == CGImageAlphaInfo::First
        || alpha == CGImageAlphaInfo::NoneSkipFirst;
    // In memory, little-endian reverses the order of the four bytes.
    let alpha_at = if alpha_first == little { 3 } else { 0 };
    Some(ink(bytes, width, height, bytes_per_row, alpha_at))
}

/// Text in the image, read by Vision on this Mac.
fn recognize(image: &CGImage) -> Result<Vec<OcrLine>, CaptureError> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    // Slang like "lf1m" is not a spelling mistake.
    request.setUsesLanguageCorrection(false);
    // The Chinese client writes channels and "说：" in Chinese; Chinese
    // recognition reads English too, English recognition does not read
    // Chinese.
    let languages = NSArray::from_retained_slice(&[NSString::from_str("zh-Hans"), NSString::from_str("en-US")]);
    request.setRecognitionLanguages(&languages);

    let options = NSDictionary::new();
    // SAFETY: a valid image and an empty options dictionary.
    let handler = unsafe { VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), image, &options) };
    let as_request: &VNRequest = &request;
    handler
        .performRequests_error(&NSArray::from_slice(&[as_request]))
        .map_err(|e| CaptureError::Failed(format!("识字失败：{}", e.localizedDescription())))?;

    let mut lines = Vec::new();
    for observation in request.results().map(|r| r.to_vec()).unwrap_or_default() {
        let Some(best) = observation.topCandidates(1).firstObject() else {
            continue;
        };
        let confidence = best.confidence();
        // SAFETY: a plain getter.
        let bounds = unsafe { observation.boundingBox() };
        lines.push(OcrLine {
            text: best.string().to_string(),
            confidence,
            x: bounds.origin.x,
            // Vision measures from the bottom left.
            y: 1.0 - bounds.origin.y - bounds.size.height,
            width: bounds.size.width,
            height: bounds.size.height,
        });
    }
    Ok(lines)
}
