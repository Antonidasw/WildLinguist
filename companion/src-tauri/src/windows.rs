//! The app's windows. Only the reply window stays loaded (hidden), so the
//! hotkey opens it at once; the others are made when needed and closed
//! afterwards, to keep memory low. (Esc only hides 问伴侣, so that it is
//! quick to come back to; its close button closes it.)

use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, LogicalPosition, Manager, Monitor, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::capture::Rect;
use crate::config::{Overlay, Region, Settings};
use crate::Shared;

pub const REPLY: &str = "reply";
pub const SETTINGS: &str = "settings";
pub const OVERLAY: &str = "overlay";
pub const PICKER: &str = "picker";
pub const ASK: &str = "ask";
/// The button on a locked overlay that opens 问伴侣.
pub const ASK_BUTTON: &str = "ask-button";

pub fn make_reply(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(window) = app.get_webview_window(REPLY) {
        return Ok(window);
    }
    WebviewWindowBuilder::new(app, REPLY, WebviewUrl::App("reply.html".into()))
        .title("WildLinguist 回复助手")
        .inner_size(560.0, 470.0)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .content_protected(cfg!(windows))
        .center()
        .build()
}

pub fn show_reply(app: &AppHandle) {
    let Ok(window) = make_reply(app) else { return };
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.emit_to(REPLY, "reply-shown", ());
}

/// Hides the reply window and gives the keyboard back to the game.
pub fn hide_reply(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(REPLY) {
        let _ = window.hide();
    }
    give_focus_back(app);
}

pub fn toggle_reply(app: &AppHandle) {
    let shown = app
        .get_webview_window(REPLY)
        .map(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
        .unwrap_or(false);
    if shown {
        hide_reply(app);
    } else {
        show_reply(app);
    }
}

/// How large 问伴侣 opens, and how far from the overlay.
const ASK_SIZE: (f64, f64) = (480.0, 700.0);
const ASK_GAP: f64 = 8.0;

/// Where the overlay was when 问伴侣 was last put beside it. It is put there
/// again only once the overlay has moved, so that it stays where the player
/// drags it.
static BESIDE: Mutex<Option<Bounds>> = Mutex::new(None);

/// Opens 问伴侣, beside the overlay if that is open, or brings it forward.
pub fn show_ask(app: &AppHandle) {
    let overlay = app.get_webview_window(OVERLAY).filter(|w| w.is_visible().unwrap_or(false)).and_then(|window| {
        let screen = logical_bounds(&window.current_monitor().ok()??);
        let (bounds, scale) = frame_of(&window)?;
        Some((bounds, screen, scale))
    });
    let existing = app.get_webview_window(ASK);
    let fresh = existing.is_none();
    let built = match existing {
        Some(window) => Ok(window),
        None => {
            let screen = overlay.map(|(_, screen, _)| screen).or_else(|| Some(logical_bounds(&picker_monitor(app, None)?)));
            // Room for the title bar and the taskbar.
            let height = screen.map_or(ASK_SIZE.1, |s| ASK_SIZE.1.min(s.3 - 90.0)).max(420.0);
            WebviewWindowBuilder::new(app, ASK, WebviewUrl::App("ask.html".into()))
                .title("WildLinguist 问伴侣")
                .inner_size(ASK_SIZE.0, height)
                .min_inner_size(400.0, 420.0)
                .maximizable(false)
                .minimizable(false)
                .always_on_top(true)
                .skip_taskbar(true)
                // On Windows, out of our own captures of the screen.
                .content_protected(cfg!(windows))
                .center()
                .visible(false)
                .build()
        }
    };
    let Ok(window) = built else { return };
    if let Some((bounds, screen, scale)) = overlay {
        let mut beside_what = BESIDE.lock().unwrap_or_else(|e| e.into_inner());
        if fresh || *beside_what != Some(bounds) {
            if let Some(((_, _, width, height), _)) = frame_of(&window) {
                move_to(&window, beside(bounds, (width, height), screen), scale);
                *beside_what = Some(bounds);
            }
        }
    }
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.emit_to(ASK, "ask-shown", ());
}

/// Hides 问伴侣 and gives the keyboard back to the game.
pub fn hide_ask(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(ASK) {
        let _ = window.hide();
    }
    give_focus_back(app);
}

/// Whether 问伴侣 shows, and whether the keyboard is in it.
pub fn ask_shown(app: &AppHandle) -> (bool, bool) {
    app.get_webview_window(ASK)
        .map(|w| (w.is_visible().unwrap_or(false), w.is_focused().unwrap_or(false)))
        .unwrap_or_default()
}

/// Left, top, width and height.
type Bounds = (f64, f64, f64, f64);

/// Where a window is, in points of its screen's scale, and that scale.
fn frame_of(window: &WebviewWindow) -> Option<(Bounds, f64)> {
    let scale = window.scale_factor().ok()?;
    let (position, size) = (window.outer_position().ok()?, window.outer_size().ok()?);
    let points = |v: f64| v / scale;
    Some(((points(position.x as f64), points(position.y as f64), points(size.width as f64), points(size.height as f64)), scale))
}

/// Moves a window to a place in points of a screen of this scale. macOS
/// counts in points; Windows in pixels, and would convert points with the
/// scale of the screen the window is on now, not the one it goes to.
fn move_to(window: &WebviewWindow, (x, y): (f64, f64), scale: f64) {
    let _ = if cfg!(target_os = "macos") {
        window.set_position(LogicalPosition::new(x, y))
    } else {
        window.set_position(PhysicalPosition::new((x * scale).round() as i32, (y * scale).round() as i32))
    };
}

/// The top left of a window of this size beside the overlay: to its right,
/// else to its left, else at the edge of the screen with more room, over it.
/// Always whole on the screen, if it fits.
fn beside(overlay: Bounds, (width, height): (f64, f64), screen: Bounds) -> (f64, f64) {
    let (left_edge, right_edge) = (screen.0, screen.0 + screen.2);
    let right = overlay.0 + overlay.2 + ASK_GAP;
    let left = overlay.0 - ASK_GAP - width;
    let x = if right + width <= right_edge {
        right
    } else if left >= left_edge {
        left
    } else if right_edge - right >= overlay.0 - left_edge {
        right_edge - width
    } else {
        left_edge
    };
    let y = overlay.1.min(screen.1 + screen.3 - height);
    (x.max(left_edge), y.max(screen.1))
}

/// The whole screen the game is on: the one with a framed region, else the
/// one under the mouse.
pub fn game_screen(app: &AppHandle, regions: &[Region]) -> Option<Rect> {
    let region = regions.iter().find(|r| r.enabled).or(regions.first());
    let monitor = picker_monitor(app, region)?;
    let (x, y, width, height) = logical_bounds(&monitor);
    Some(Rect { x, y, width, height, scale: Some(monitor.scale_factor()) })
}

/// On macOS, hiding the app makes the window that was in front before (the
/// game) active again.
pub fn give_focus_back(app: &AppHandle) {
    let others_shown = [SETTINGS, PICKER, ASK]
        .iter()
        .any(|label| app.get_webview_window(label).is_some_and(|w| w.is_visible().unwrap_or(false)));
    if others_shown {
        return;
    }
    #[cfg(target_os = "macos")]
    let _ = app.hide();
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

pub fn open_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SETTINGS) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let built = WebviewWindowBuilder::new(app, SETTINGS, WebviewUrl::App("settings.html".into()))
        .title("WildLinguist 设置")
        .inner_size(760.0, 780.0)
        .min_inner_size(600.0, 480.0)
        .content_protected(cfg!(windows) && reading_chat(app))
        .center()
        .build();
    if let Ok(window) = built {
        let _ = window.set_focus();
    }
}

fn reading_chat(app: &AppHandle) -> bool {
    app.try_state::<Arc<Shared>>().is_some_and(|shared| shared.reading_chat())
}

/// On Windows, leaves the settings window out of screen captures, ours and
/// screenshots alike. It is left out while chat is read, so that where it
/// covers a framed region it is not read as chat; the rest of the time it
/// can be screenshotted. (On macOS, our captures leave out all of the app's
/// windows by themselves.)
pub fn protect_settings(app: &AppHandle, protected: bool) {
    if cfg!(windows) {
        if let Some(window) = app.get_webview_window(SETTINGS) {
            let _ = window.set_content_protected(protected);
        }
    }
}

/// The monitor's rectangle in global points.
fn logical_bounds(monitor: &Monitor) -> Bounds {
    let scale = monitor.scale_factor();
    let position = monitor.position();
    let size = monitor.size();
    (
        position.x as f64 / scale,
        position.y as f64 / scale,
        size.width as f64 / scale,
        size.height as f64 / scale,
    )
}

/// The monitor's rectangle in pixels, as Windows counts them.
fn pixel_bounds(monitor: &Monitor) -> Bounds {
    let (position, size) = (monitor.position(), monitor.size());
    (position.x as f64, position.y as f64, size.width as f64, size.height as f64)
}

fn contains(bounds: Bounds, x: f64, y: f64) -> bool {
    x >= bounds.0 && x < bounds.0 + bounds.2 && y >= bounds.1 && y < bounds.1 + bounds.3
}

/// The monitor a region is on, else the one under the mouse, else the main one.
fn picker_monitor(app: &AppHandle, region: Option<&Region>) -> Option<Monitor> {
    if let Some(region) = region {
        let (x, y) = (region.x + region.width / 2.0, region.y + region.height / 2.0);
        if let Ok(monitors) = app.available_monitors() {
            // On Windows, in pixels: points alone can be on two screens of
            // different scales (see Region::scale).
            let found = monitors.into_iter().find(|m| match region.scale {
                Some(scale) if cfg!(windows) => contains(pixel_bounds(m), x * scale, y * scale),
                _ => contains(logical_bounds(m), x, y),
            });
            if found.is_some() {
                return found;
            }
        }
    }
    if let Ok(cursor) = app.cursor_position() {
        if let Ok(Some(monitor)) = app.monitor_from_point(cursor.x, cursor.y) {
            return Some(monitor);
        }
    }
    app.primary_monitor().ok().flatten()
}

/// A see-through window over one whole screen, to drag a frame on.
pub fn open_picker(app: &AppHandle, region: Option<&Region>) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(PICKER) {
        let _ = window.close();
    }
    let monitor = picker_monitor(app, region).ok_or("找不到屏幕")?;
    let (x, y, width, height) = logical_bounds(&monitor);
    let window = WebviewWindowBuilder::new(app, PICKER, WebviewUrl::App("region.html".into()))
        .title("框选翻译区域")
        .position(x, y)
        .inner_size(width, height)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible_on_all_workspaces(true)
        .focused(true)
        .build()
        .map_err(|e| e.to_string())?;
    let _ = window.set_focus();
    Ok(())
}

/// The picker window's top left in global points, and its scale.
pub fn picker_origin(app: &AppHandle) -> Option<(f64, f64, f64)> {
    let window = app.get_webview_window(PICKER)?;
    let scale = window.scale_factor().ok()?;
    let position = window.inner_position().ok()?;
    Some((position.x as f64 / scale, position.y as f64 / scale, scale))
}

/// How many of the picker window's points one of a region's points is. Not
/// one only on Windows, for a region framed on a screen of another scale.
pub fn scale_to_picker(region: &Region, picker_scale: f64) -> f64 {
    match region.scale {
        Some(scale) if cfg!(windows) => scale / picker_scale,
        _ => 1.0,
    }
}

pub fn close_picker(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(PICKER) {
        let _ = window.close();
    }
}

/// Where the overlay goes the first time: left side of the main screen,
/// a quarter of the way down, so it does not cover the chat window.
fn default_overlay_position(app: &AppHandle, settings: &Overlay) -> (f64, f64) {
    match app.primary_monitor().ok().flatten() {
        Some(monitor) => {
            let (x, y, _, height) = logical_bounds(&monitor);
            (x + 24.0, y + (height * 0.22).max(60.0).min(height - settings.height - 40.0).max(30.0))
        }
        None => (40.0, 120.0),
    }
}

pub fn open_overlay(app: &AppHandle, all: &Settings) -> Result<WebviewWindow, String> {
    if let Some(window) = app.get_webview_window(OVERLAY) {
        let _ = window.show();
        return Ok(window);
    }
    let settings = &all.overlay;
    let (x, y) = match (settings.x, settings.y) {
        (Some(x), Some(y)) => (x, y),
        _ => default_overlay_position(app, settings),
    };
    let window = WebviewWindowBuilder::new(app, OVERLAY, WebviewUrl::App("overlay.html".into()))
        .title("WildLinguist 翻译")
        .position(x, y)
        .inner_size(settings.width, settings.height)
        .min_inner_size(200.0, 80.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible_on_all_workspaces(true)
        .focused(false)
        .accept_first_mouse(true)
        // On Windows this keeps the overlay out of our own captures.
        .content_protected(cfg!(windows))
        .build()
        .map_err(|e| e.to_string())?;
    apply_overlay(&window, all);
    float_over_full_screen(&window);
    Ok(window)
}

/// Makes a window when it locks the overlay, so not to be called on the
/// event loop's thread.
pub fn apply_overlay(window: &WebviewWindow, settings: &Settings) {
    let locked = settings.overlay_locked();
    let _ = window.set_ignore_cursor_events(locked);
    let _ = window.set_resizable(!locked);
    if locked {
        open_ask_button(window);
    } else {
        close_ask_button(window.app_handle());
    }
}

const BUTTON_SIZE: f64 = 34.0;

/// Clicks go through a locked overlay, and through a button on it too. So
/// its button to 问伴侣 is a small window of its own in the overlay's corner.
fn open_ask_button(overlay: &WebviewWindow) {
    let app = overlay.app_handle();
    if app.get_webview_window(ASK_BUTTON).is_none() {
        let built = WebviewWindowBuilder::new(app, ASK_BUTTON, WebviewUrl::App("ask-button.html".into()))
            .title("WildLinguist 问伴侣按钮")
            .inner_size(BUTTON_SIZE, BUTTON_SIZE)
            // Windows makes no window narrower than 136 pixels unless told.
            .min_inner_size(BUTTON_SIZE, BUTTON_SIZE)
            // GTK ignores the size of a window that is not (Linux: only for
            // trying the app out).
            .resizable(cfg!(target_os = "linux"))
            .maximizable(false)
            .minimizable(false)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible_on_all_workspaces(true)
            .focused(false)
            // On Windows a click on it leaves the keyboard with the game.
            .focusable(!cfg!(windows))
            .accept_first_mouse(true)
            .content_protected(cfg!(windows))
            .visible(false)
            // Always above the overlay, and gone with it.
            .parent(overlay)
            .and_then(|builder| builder.build());
        let Ok(button) = built else { return };
        float_over_full_screen(&button);
    }
    place_ask_button(app);
    if let Some(button) = app.get_webview_window(ASK_BUTTON) {
        let _ = button.show();
    }
}

fn close_ask_button(app: &AppHandle) {
    if let Some(button) = app.get_webview_window(ASK_BUTTON) {
        let _ = button.close();
    }
}

/// Keeps the button in the overlay's top right corner.
pub fn place_ask_button(app: &AppHandle) {
    let (Some(overlay), Some(button)) = (app.get_webview_window(OVERLAY), app.get_webview_window(ASK_BUTTON)) else {
        return;
    };
    if let Some(((x, y, width, _), scale)) = frame_of(&overlay) {
        move_to(&button, (x + width - BUTTON_SIZE - 3.0, y + 3.0), scale);
    }
}

/// Brings the overlay forward and puts the cursor in its lookup box.
pub fn focus_lookup(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.emit_to(OVERLAY, "lookup-focus", ());
}

pub fn close_overlay(app: &AppHandle) {
    close_ask_button(app);
    if let Some(window) = app.get_webview_window(OVERLAY) {
        let _ = window.close();
    }
}

/// Lets the overlay show over a game in macOS full screen, and stay when
/// the app is hidden to give the keyboard back (see give_focus_back).
#[cfg(target_os = "macos")]
fn float_over_full_screen(window: &WebviewWindow) {
    use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior};
    let Ok(pointer) = window.ns_window() else { return };
    let pointer = pointer as usize;
    let _ = window.run_on_main_thread(move || {
        // SAFETY: Tauri gives the window's NSWindow, used on the main thread.
        let ns_window = unsafe { &*(pointer as *const NSWindow) };
        ns_window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary,
        );
        ns_window.setCanHide(false);
    });
}

#[cfg(not(target_os = "macos"))]
fn float_over_full_screen(_window: &WebviewWindow) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stands_beside_the_overlay() {
        let screen = (0.0, 0.0, 1920.0, 1080.0);
        let size = (480.0, 700.0);
        // Room on the right; the overlay's top is its top.
        assert_eq!(beside((24.0, 230.0, 460.0, 280.0), size, screen), (492.0, 230.0));
        // Low on the screen: moved up to fit.
        assert_eq!(beside((24.0, 700.0, 460.0, 280.0), size, screen), (492.0, 380.0));
        // At the right edge: on its left.
        assert_eq!(beside((1400.0, 100.0, 460.0, 280.0), size, screen), (912.0, 100.0));
        // No room on either side: over it, where there is more.
        let small = (0.0, 0.0, 1280.0, 720.0);
        assert_eq!(beside((300.0, 100.0, 600.0, 280.0), size, small), (800.0, 20.0));
        assert_eq!(beside((400.0, 100.0, 600.0, 280.0), size, small), (0.0, 20.0));
        // A second screen to the left, and a screen too small for it.
        assert_eq!(beside((-1900.0, 50.0, 460.0, 280.0), size, (-1920.0, 0.0, 1920.0, 1080.0)), (-1432.0, 50.0));
        assert_eq!(beside((0.0, 0.0, 400.0, 280.0), size, (0.0, 0.0, 460.0, 600.0)), (0.0, 0.0));
    }
}
