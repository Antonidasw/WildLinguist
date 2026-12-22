//! The app's windows. Only the reply window stays loaded (hidden), so the
//! hotkey opens it at once; the others are made when needed and closed
//! afterwards, to keep memory low. (Esc only hides 问伴侣, so that it is
//! quick to come back to; its close button closes it.)

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, Monitor, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::capture::Rect;
use crate::config::{Overlay, Region, Settings};
use crate::Shared;

pub const REPLY: &str = "reply";
pub const SETTINGS: &str = "settings";
pub const OVERLAY: &str = "overlay";
pub const PICKER: &str = "picker";
pub const ASK: &str = "ask";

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

/// Opens 问伴侣, or brings it forward.
pub fn show_ask(app: &AppHandle) {
    let existing = app.get_webview_window(ASK);
    let built = match existing {
        Some(window) => Ok(window),
        None => WebviewWindowBuilder::new(app, ASK, WebviewUrl::App("ask.html".into()))
            .title("WildLinguist 问伴侣")
            .inner_size(620.0, 720.0)
            .min_inner_size(420.0, 420.0)
            .maximizable(false)
            .minimizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            // On Windows, out of our own capture of the screen (看屏幕).
            .content_protected(cfg!(windows))
            .center()
            .build(),
    };
    let Ok(window) = built else { return };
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

pub fn toggle_ask(app: &AppHandle) {
    let shown = app
        .get_webview_window(ASK)
        .is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false));
    if shown {
        hide_ask(app);
    } else {
        show_ask(app);
    }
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
fn logical_bounds(monitor: &Monitor) -> (f64, f64, f64, f64) {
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
fn pixel_bounds(monitor: &Monitor) -> (f64, f64, f64, f64) {
    let (position, size) = (monitor.position(), monitor.size());
    (position.x as f64, position.y as f64, size.width as f64, size.height as f64)
}

fn contains(bounds: (f64, f64, f64, f64), x: f64, y: f64) -> bool {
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

pub fn apply_overlay(window: &WebviewWindow, settings: &Settings) {
    let locked = settings.overlay_locked();
    let _ = window.set_ignore_cursor_events(locked);
    let _ = window.set_resizable(!locked);
}

/// Brings the overlay forward and puts the cursor in its lookup box.
pub fn focus_lookup(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.emit_to(OVERLAY, "lookup-focus", ());
}

pub fn close_overlay(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(OVERLAY) {
        let _ = window.close();
    }
}

/// Lets the overlay show over a game in macOS full screen.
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
    });
}

#[cfg(not(target_os = "macos"))]
fn float_over_full_screen(_window: &WebviewWindow) {}
