pub mod adb;
pub mod audio;
pub mod scrcpy;
pub mod settings;
pub mod state;
pub mod tools;
pub mod win32;

use crate::adb::{
    launch_phone_app as adb_launch_phone_app, list_installed_apps, select_default_pinned_packages,
    spawn_adb_tracker, TrackerHandle,
};
use crate::scrcpy::{ScrcpyLaunchConfig, ScrcpyManager};
use crate::settings::{load_settings, resolve_settings_path, save_settings, Settings};
use crate::state::{AppSnapshot, AppState, DeviceConnectionState, PhoneApp, ViewportRect};
use crate::tools::{resolve_tools, ToolPaths};
use crate::win32::{MirrorShortcut, PhysicalRect};
use std::sync::Arc;
use std::thread;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, LogicalSize, Manager, Size, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut, ShortcutState};

pub struct ManagedTracker(pub TrackerHandle);
pub struct ManagedTools(pub ToolPaths);
pub struct ManagedScrcpy(pub Arc<ScrcpyManager>);

pub struct TrayMenuHandles {
    pub status_item: MenuItem<tauri::Wry>,
    pub toggle_screen_item: MenuItem<tauri::Wry>,
    pub screen_off_item: CheckMenuItem<tauri::Wry>,
    pub audio_item: CheckMenuItem<tauri::Wry>,
}

const TRAY_ID: &str = "phonemirror-tray";
const COMPACT_WIDTH: f64 = 360.0;
const COMPACT_HEIGHT: f64 = 300.0;
const WINDOWED_MIRROR_WIDTH: f64 = 1120.0;
const WINDOWED_MIRROR_HEIGHT: f64 = 680.0;

fn fullscreen_shortcut() -> Shortcut {
    Shortcut::new(None, Code::F11)
}

fn escape_shortcut() -> Shortcut {
    Shortcut::new(None, Code::Escape)
}

fn set_escape_hotkey_registered(app: &tauri::AppHandle, enabled: bool) {
    let esc = escape_shortcut();
    if enabled {
        let _ = app.global_shortcut().register(esc);
    } else {
        let _ = app.global_shortcut().unregister(esc);
    }
}

pub fn has_tray_arg<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().any(|arg| arg.as_ref() == "--tray")
}

pub fn sync_autostart(app: &tauri::AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    let current = manager.is_enabled().unwrap_or(false);
    if enabled && !current {
        manager
            .enable()
            .map_err(|e| format!("Failed to enable Windows startup: {e}"))?;
    } else if !enabled && current {
        manager
            .disable()
            .map_err(|e| format!("Failed to disable Windows startup: {e}"))?;
    }
    Ok(())
}

fn main_window_hwnd(app: &tauri::AppHandle) -> isize {
    #[cfg(windows)]
    {
        if let Some(window) = app.get_webview_window("main") {
            if let Ok(hwnd) = window.hwnd() {
                return hwnd.0 as isize;
            }
        }
    }
    0
}

fn compute_physical_viewport(
    app: &tauri::AppHandle,
    rect: ViewportRect,
    edge_to_edge: bool,
) -> Option<PhysicalRect> {
    let window = app.get_webview_window("main")?;
    let inner_pos = window.inner_position().ok()?;
    // Guard against Windows minimized off-screen coordinates (-32000, -32000)
    if inner_pos.x < -10000 || inner_pos.y < -10000 {
        return None;
    }
    let scale = window.scale_factor().unwrap_or(rect.scale_factor.max(1.0));
    let inset = if edge_to_edge { 0 } else { 1 };
    let x = inner_pos.x + (rect.x * scale).round() as i32 + inset;
    let y = inner_pos.y + (rect.y * scale).round() as i32 + inset;
    let width = ((rect.width * scale).round() as i32 - inset * 2).max(60);
    let height = ((rect.height * scale).round() as i32 - inset * 2).max(60);
    let overlay_bounds = rect
        .overlay_bounds
        .map(|edges| edges.map(|value| (value * scale).round() as i32 - inset));
    Some(PhysicalRect {
        overlay_bounds,
        x,
        y,
        width,
        height,
    })
}

fn apply_compact_window(app: &tauri::AppHandle, show: bool) {
    set_escape_hotkey_registered(app, false);
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.hide();
    }
    if let Some(window) = app.get_webview_window("prompt") {
        if window.is_fullscreen().unwrap_or(false) {
            let _ = window.set_fullscreen(false);
        }
        if window.is_maximized().unwrap_or(false) {
            let _ = window.unmaximize();
        }
        if show && window.is_minimized().unwrap_or(false) {
            let _ = window.unminimize();
        }
        let _ = window.set_size(Size::Logical(LogicalSize::new(
            COMPACT_WIDTH,
            COMPACT_HEIGHT,
        )));
        let _ = window.center();
        if show {
            let _ = window.show();
            let _ = window.unminimize();
            // Briefly pulse topmost so Windows raises the compact prompt above other apps
            // even when PhoneMirror was hidden in the System Tray.
            let _ = window.set_always_on_top(true);
            let _ = window.set_focus();
            let _ = window.set_always_on_top(false);
        }
    }
}

/// Positions the connected mirror shell cleanly:
/// - `start_maximized == true`: standard Windows Maximized window (taskbar + top bar `- □ ×` visible)
/// - `start_maximized == false`: resizable centered 1120x680 window
fn apply_mirror_window_initial(app: &tauri::AppHandle, start_maximized: bool) -> bool {
    set_escape_hotkey_registered(app, false);
    if let Some(window) = app.get_webview_window("main") {
        if window.is_fullscreen().unwrap_or(false) {
            let _ = window.set_fullscreen(false);
        }
        if !window.is_visible().unwrap_or(false) {
            let _ = window.show();
        }
        let _ = window.unminimize();

        if start_maximized {
            if !window.is_maximized().unwrap_or(false) {
                let _ = window.set_size(Size::Logical(LogicalSize::new(
                    WINDOWED_MIRROR_WIDTH,
                    WINDOWED_MIRROR_HEIGHT,
                )));
                let _ = window.center();
                let _ = window.maximize();
            }
        } else {
            if window.is_maximized().unwrap_or(false) {
                let _ = window.unmaximize();
            }
            let _ = window.set_size(Size::Logical(LogicalSize::new(
                WINDOWED_MIRROR_WIDTH,
                WINDOWED_MIRROR_HEIGHT,
            )));
            let _ = window.center();
        }
        let _ = window.set_focus();
        return window.is_maximized().unwrap_or(start_maximized);
    }
    start_maximized
}

pub fn reveal_main_window(app: &tauri::AppHandle) {
    let is_mirroring = app
        .try_state::<AppState>()
        .map(|s| {
            let guard = s.inner.lock().expect("AppState mutex poisoned");
            guard.mirroring || guard.starting_mirror
        })
        .unwrap_or(false);

    if let Some(window) = app.get_webview_window(if is_mirroring { "main" } else { "prompt" }) {
        let _ = window.show();
        let _ = window.unminimize();
        if !is_mirroring {
            let _ = window.set_always_on_top(true);
            let _ = window.set_focus();
            let _ = window.set_always_on_top(false);
        } else {
            let _ = window.set_focus();
        }
    }
}

fn sync_tray_menu(app: &tauri::AppHandle, snapshot: &AppSnapshot) {
    if let Some(handles) = app.try_state::<TrayMenuHandles>() {
        let status_text = match &snapshot.device {
            DeviceConnectionState::Connected { name, .. } => {
                if snapshot.mirroring {
                    format!("{name} (Mirroring)")
                } else {
                    format!("{name} (Connected)")
                }
            }
            DeviceConnectionState::Unauthorized { .. } => "Allow USB Debugging".to_string(),
            DeviceConnectionState::Disconnected => "Waiting for phone...".to_string(),
        };
        let _ = handles.status_item.set_text(&status_text);

        let toggle_label = if snapshot.mirroring {
            "Stop Phone Screen"
        } else {
            "Open Phone Screen"
        };
        let _ = handles.toggle_screen_item.set_text(toggle_label);
        let _ = handles
            .toggle_screen_item
            .set_enabled(snapshot.device.is_connected());

        let _ = handles
            .screen_off_item
            .set_checked(snapshot.settings.turn_screen_off);
        let _ = handles
            .audio_item
            .set_checked(snapshot.settings.enable_audio);
    }
}

fn emit_state(app: &tauri::AppHandle, snapshot: &AppSnapshot) {
    sync_tray_menu(app, snapshot);
    let _ = app.emit("state-changed", snapshot);
}

fn emit_toast(app: &tauri::AppHandle, message: impl Into<String>) {
    let _ = app.emit("toast", message.into());
}

fn set_true_fullscreen_internal(app: &tauri::AppHandle, enabled: bool) -> AppSnapshot {
    let state = app.state::<AppState>();
    let (is_mirroring, was_fs, prev_max) = {
        let guard = state.inner.lock().expect("AppState mutex poisoned");
        (
            guard.mirroring || guard.starting_mirror,
            guard.true_fullscreen,
            guard.was_maximized_before_fs,
        )
    };

    if !is_mirroring || was_fs == enabled {
        return state.snapshot();
    }

    if let Some(window) = app.get_webview_window("main") {
        if enabled {
            let currently_maximized = window.is_maximized().unwrap_or(false);
            {
                let mut guard = state.inner.lock().expect("AppState mutex poisoned");
                guard.was_maximized_before_fs = currently_maximized;
                guard.true_fullscreen = true;
            }
            let _ = window.set_fullscreen(true);
            let _ = window.set_focus();
            set_escape_hotkey_registered(app, true);
        } else {
            set_escape_hotkey_registered(app, false);
            let _ = window.set_fullscreen(false);
            if prev_max {
                let _ = window.maximize();
            } else {
                let _ = window.unmaximize();
            }
            let now_max = window.is_maximized().unwrap_or(prev_max);
            let mut guard = state.inner.lock().expect("AppState mutex poisoned");
            guard.true_fullscreen = false;
            guard.is_maximized = now_max;
        }
    }

    let snapshot = state.snapshot();
    emit_state(app, &snapshot);
    snapshot
}

fn toggle_true_fullscreen_internal(app: &tauri::AppHandle) -> AppSnapshot {
    let next = {
        let state = app.state::<AppState>();
        let guard = state.inner.lock().expect("AppState mutex poisoned");
        !guard.true_fullscreen
    };
    set_true_fullscreen_internal(app, next)
}

fn toggle_maximize_internal(app: &tauri::AppHandle) -> AppSnapshot {
    let state = app.state::<AppState>();
    let in_true_fs = {
        let guard = state.inner.lock().expect("AppState mutex poisoned");
        guard.true_fullscreen
    };

    if in_true_fs {
        return set_true_fullscreen_internal(app, false);
    }

    if let Some(window) = app.get_webview_window("main") {
        let was_max = window.is_maximized().unwrap_or(false);
        if was_max {
            let _ = window.unmaximize();
        } else {
            let _ = window.maximize();
        }
        let now_max = window.is_maximized().unwrap_or(!was_max);
        let mut guard = state.inner.lock().expect("AppState mutex poisoned");
        guard.is_maximized = now_max;
    }

    let snapshot = state.snapshot();
    emit_state(app, &snapshot);
    snapshot
}

fn start_mirror_internal(
    app: &tauri::AppHandle,
    wake_phone_first: bool,
    keep_window_layout: bool,
) -> Result<AppSnapshot, String> {
    let state = app.state::<AppState>();
    let scrcpy = app.state::<ManagedScrcpy>().0.clone();

    let (serial, width, height, settings, cached_viewport, edge_to_edge) = {
        let mut guard = state.inner.lock().expect("AppState mutex poisoned");
        let (serial, width, height) = match &guard.device {
            DeviceConnectionState::Connected {
                serial,
                width,
                height,
                ..
            } => (serial.clone(), *width, *height),
            DeviceConnectionState::Unauthorized { .. } => {
                return Err("Please tap Allow USB debugging on your phone first.".to_string());
            }
            DeviceConnectionState::Disconnected => {
                return Err("No phone connected via USB.".to_string());
            }
        };

        guard.clear_manual_stop();
        guard.starting_mirror = true;
        guard.last_error = None;
        if !keep_window_layout {
            guard.true_fullscreen = false;
        }
        (
            serial,
            width,
            height,
            guard.settings.clone(),
            guard.viewport,
            guard.true_fullscreen,
        )
    };

    if !keep_window_layout {
        if let Some(prompt) = app.get_webview_window("prompt") {
            let _ = prompt.hide();
        }
        emit_state(app, &state.snapshot());
        let now_max = apply_mirror_window_initial(app, settings.fullscreen);
        let mut guard = state.inner.lock().expect("AppState mutex poisoned");
        guard.is_maximized = now_max;
    }

    let owner_hwnd = main_window_hwnd(app);
    let physical_vp =
        cached_viewport.and_then(|vp| compute_physical_viewport(app, vp, edge_to_edge));

    let cfg = ScrcpyLaunchConfig {
        serial: serial.clone(),
        device_width: width,
        device_height: height,
        settings: settings.clone(),
        viewport: physical_vp,
        owner_hwnd,
        pure_fullscreen: false,
    };

    let app_on_exit = app.clone();
    let launch_res = scrcpy.start(cfg, wake_phone_first, move |exited_serial| {
        let mgr = app_on_exit.state::<ManagedScrcpy>().0.clone();
        if !mgr.clear_active_if_exited(&exited_serial) {
            return;
        }

        let st = app_on_exit.state::<AppState>();
        let (snapshot, should_show_compact) = {
            let mut guard = st.inner.lock().expect("AppState mutex poisoned");
            let still_same_device = guard.device.serial() == Some(exited_serial.as_str());
            if still_same_device {
                guard.mark_manual_stop(Some(exited_serial));
            } else {
                guard.mirroring = false;
                guard.starting_mirror = false;
                guard.active_crop = None;
                guard.true_fullscreen = false;
                guard.is_maximized = false;
            }
            let visible = app_on_exit
                .get_webview_window("main")
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false);
            (guard.snapshot(), visible)
        };

        apply_compact_window(&app_on_exit, should_show_compact);
        emit_state(&app_on_exit, &snapshot);
    });

    match launch_res {
        Ok(res) => {
            let snapshot = {
                let mut guard = state.inner.lock().expect("AppState mutex poisoned");
                guard.mirroring = true;
                guard.starting_mirror = false;
                guard.active_crop = res.active_crop;
                guard.last_error = None;
                guard.snapshot()
            };
            emit_state(app, &snapshot);
            Ok(snapshot)
        }
        Err(err) => {
            let snapshot = {
                let mut guard = state.inner.lock().expect("AppState mutex poisoned");
                guard.mirroring = false;
                guard.starting_mirror = false;
                guard.active_crop = None;
                guard.true_fullscreen = false;
                guard.is_maximized = false;
                guard.last_error = Some(err.clone());
                guard.snapshot()
            };
            apply_compact_window(app, true);
            emit_state(app, &snapshot);
            Err(err)
        }
    }
}

fn stop_mirror_internal(
    app: &tauri::AppHandle,
    mark_manual: bool,
    show_compact: bool,
) -> AppSnapshot {
    let scrcpy = app.state::<ManagedScrcpy>().0.clone();
    scrcpy.stop();

    let state = app.state::<AppState>();
    let snapshot = {
        let mut guard = state.inner.lock().expect("AppState mutex poisoned");
        if mark_manual {
            let serial = guard.device.serial().map(|s| s.to_string());
            guard.mark_manual_stop(serial);
        } else {
            guard.mirroring = false;
            guard.starting_mirror = false;
            guard.active_crop = None;
            guard.true_fullscreen = false;
            guard.is_maximized = false;
        }
        guard.snapshot()
    };

    apply_compact_window(app, show_compact);
    emit_state(app, &snapshot);
    snapshot
}

fn apply_settings_update(app: &tauri::AppHandle, patch: Settings) -> Result<AppSnapshot, String> {
    let normalized = patch.normalized();
    let state = app.state::<AppState>();

    let (settings_path, old_settings, is_mirroring) = {
        let guard = state.inner.lock().expect("AppState mutex poisoned");
        (
            guard.settings_path.clone(),
            guard.settings.clone(),
            guard.mirroring,
        )
    };

    if old_settings.start_with_windows != normalized.start_with_windows {
        sync_autostart(app, normalized.start_with_windows)?;
    }

    let mut needs_restart = is_mirroring && old_settings.requires_scrcpy_restart(&normalized);
    if is_mirroring && !needs_restart && old_settings.turn_screen_off != normalized.turn_screen_off
    {
        // Fall back to the launch flag if Windows denied focus or the panel
        // didn't respond to the live shortcut.
        needs_restart = app
            .state::<ManagedScrcpy>()
            .0
            .set_panel_power(normalized.turn_screen_off)
            .is_err();
    }
    save_settings(&settings_path, &normalized)?;
    let wake_phone = old_settings.turn_screen_off && !normalized.turn_screen_off;
    let audio_changed = old_settings.enable_audio != normalized.enable_audio
        || old_settings.volume != normalized.volume;

    let snapshot = {
        let mut guard = state.inner.lock().expect("AppState mutex poisoned");
        guard.settings = normalized.clone();
        guard.last_error = None;
        guard.snapshot()
    };

    if audio_changed && is_mirroring {
        let mgr = app.state::<ManagedScrcpy>().0.clone();
        mgr.set_audio_state(normalized.volume, !normalized.enable_audio);
    }

    let updated = state.snapshot();
    emit_state(app, &updated);

    if needs_restart {
        return start_mirror_internal(app, wake_phone, true);
    }

    Ok(snapshot)
}

fn hide_to_tray_internal(app: &tauri::AppHandle) {
    set_escape_hotkey_registered(app, false);
    let state = app.state::<AppState>();
    let was_mirroring = {
        let guard = state.inner.lock().expect("AppState mutex poisoned");
        guard.mirroring
    };

    if was_mirroring {
        let _ = stop_mirror_internal(app, true, false);
    }

    for window in app.webview_windows().values() {
        let _ = window.hide();
    }

    let mut guard = state.inner.lock().expect("AppState mutex poisoned");
    if !guard.tray_notified {
        guard.tray_notified = true;
    }
}

fn quit_app_internal(app: &tauri::AppHandle) {
    set_escape_hotkey_registered(app, false);
    if let Some(scrcpy) = app.try_state::<ManagedScrcpy>() {
        scrcpy.0.stop();
    }
    if let Some(tracker) = app.try_state::<ManagedTracker>() {
        tracker.0.stop();
    }
    app.exit(0);
}

#[tauri::command]
fn get_tools_status(tools: tauri::State<'_, ManagedTools>) -> String {
    tools.0.dir.display().to_string()
}

#[tauri::command]
fn get_state(state: tauri::State<'_, AppState>) -> AppSnapshot {
    state.snapshot()
}

#[tauri::command]
async fn update_settings(app: tauri::AppHandle, patch: Settings) -> Result<AppSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || apply_settings_update(&app, patch))
        .await
        .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
async fn sync_viewport(app: tauri::AppHandle, rect: ViewportRect) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let edge_to_edge = {
            let state = app.state::<AppState>();
            let mut guard = state.inner.lock().expect("AppState mutex poisoned");
            guard.viewport = Some(rect);
            guard.true_fullscreen
        };
        if let Some(phys) = compute_physical_viewport(&app, rect, edge_to_edge) {
            let owner = main_window_hwnd(&app);
            let scrcpy = app.state::<ManagedScrcpy>().0.clone();
            scrcpy.sync_viewport(phys, owner);
        }
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))
}

#[tauri::command]
async fn start_mirror(app: tauri::AppHandle) -> Result<AppSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || start_mirror_internal(&app, false, false))
        .await
        .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
async fn stop_mirror(app: tauri::AppHandle) -> Result<AppSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || stop_mirror_internal(&app, true, true))
        .await
        .map_err(|e| format!("Task join error: {e}"))
}

#[tauri::command]
async fn toggle_maximize(app: tauri::AppHandle) -> Result<AppSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || toggle_maximize_internal(&app))
        .await
        .map_err(|e| format!("Task join error: {e}"))
}

#[tauri::command]
async fn toggle_true_fullscreen(app: tauri::AppHandle) -> Result<AppSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || toggle_true_fullscreen_internal(&app))
        .await
        .map_err(|e| format!("Task join error: {e}"))
}

#[tauri::command]
async fn set_true_fullscreen(app: tauri::AppHandle, enabled: bool) -> Result<AppSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || set_true_fullscreen_internal(&app, enabled))
        .await
        .map_err(|e| format!("Task join error: {e}"))
}

#[tauri::command]
async fn set_volume(
    app: tauri::AppHandle,
    volume: Option<u8>,
    persist: Option<bool>,
) -> Result<AppSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut guard = state.inner.lock().expect("AppState mutex poisoned");
        if let Some(volume) = volume {
            let clamped = volume.min(100);
            guard.settings.volume = clamped;
            guard.settings.enable_audio = clamped > 0;
            app.state::<ManagedScrcpy>()
                .0
                .set_audio_state(clamped, clamped == 0);
        }
        if persist.unwrap_or(true) {
            save_settings(&guard.settings_path, &guard.settings)?;
        }
        Ok(guard.snapshot())
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

fn load_phone_apps(app: &tauri::AppHandle, serial: String) -> Result<Vec<PhoneApp>, String> {
    let adb_path = app.state::<ManagedTools>().0.adb.clone();
    let apps = list_installed_apps(&adb_path, &serial);

    let snapshot = {
        let state = app.state::<AppState>();
        let mut guard = state.inner.lock().expect("AppState mutex poisoned");
        if !guard.device.is_connected() || guard.device.serial() != Some(serial.as_str()) {
            return Err("Phone disconnected during app refresh".to_string());
        }
        guard.installed_apps = apps.clone();
        if guard.settings.pinned_packages.is_empty() && !apps.is_empty() {
            guard.settings.pinned_packages = select_default_pinned_packages(&apps);
            let _ = save_settings(&guard.settings_path, &guard.settings);
        }
        guard.snapshot()
    };

    emit_state(app, &snapshot);
    Ok(apps)
}

#[tauri::command]
async fn refresh_phone_apps(app: tauri::AppHandle) -> Result<Vec<PhoneApp>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let serial = {
            let state = app.state::<AppState>();
            let guard = state.inner.lock().expect("AppState mutex poisoned");
            match &guard.device {
                DeviceConnectionState::Connected { serial, .. } => serial.clone(),
                _ => return Err("No authorized phone connected".to_string()),
            }
        };

        load_phone_apps(&app, serial)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

fn mirrored_serial(app: &tauri::AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    let guard = state.inner.lock().expect("AppState mutex poisoned");
    match &guard.device {
        DeviceConnectionState::Connected { serial, .. } if guard.mirroring => Ok(serial.clone()),
        _ => Err("Open the phone screen first".into()),
    }
}

#[tauri::command]
async fn toggle_phone_panel(app: tauri::AppHandle) -> Result<AppSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        static PANEL: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _lock = PANEL.lock().unwrap();
        let serial = mirrored_serial(&app)?;
        let power = adb::run_adb_command(
            &app.state::<ManagedTools>().0.adb,
            &[
                "-s",
                &serial,
                "shell",
                "dumpsys SurfaceFlinger | grep -A 4 'internal, primary' | grep powerMode=",
            ],
            std::time::Duration::from_secs(2),
        )
        .unwrap_or_default();
        let mut settings = app.state::<AppState>().snapshot().settings;
        let off = match power.trim() {
            "powerMode=On" => true,
            "powerMode=Off" | "powerMode=Doze" | "powerMode=DozeSuspend" => false,
            _ => !settings.turn_screen_off,
        };
        if mirrored_serial(&app)? != serial {
            return Err("Phone changed".into());
        }
        if off == settings.turn_screen_off {
            app.state::<ManagedScrcpy>().0.set_panel_power(off)?;
            return Ok(app.state::<AppState>().snapshot());
        }
        settings.turn_screen_off = off;
        apply_settings_update(&app, settings)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn navigate_phone(app: tauri::AppHandle, action: String) -> Result<(), String> {
    let key = match action.as_str() {
        "Back" => "KEYCODE_BACK",
        "Home" => "KEYCODE_HOME",
        "Recent apps" => "KEYCODE_APP_SWITCH",
        _ => return Err("Unknown navigation action".into()),
    };
    tauri::async_runtime::spawn_blocking(move || send_phone_key(&app, key))
        .await
        .map_err(|e| e.to_string())?
}

fn send_phone_key(app: &tauri::AppHandle, key: &str) -> Result<(), String> {
    let serial = mirrored_serial(app)?;
    adb::run_adb_command(
        &app.state::<ManagedTools>().0.adb,
        &["-s", &serial, "shell", "input", "keyevent", key],
        std::time::Duration::from_secs(3),
    )
    .map(|_| ())
}

fn handle_mirror_shortcut(app: &tauri::AppHandle, action: MirrorShortcut) -> Result<(), String> {
    if matches!(action, MirrorShortcut::Back) {
        return send_phone_key(app, "KEYCODE_BACK");
    }

    let snapshot = {
        let state = app.state::<AppState>();
        let mut guard = state.inner.lock().expect("AppState mutex poisoned");
        if !guard.mirroring {
            return Ok(());
        }
        let mut settings = guard.settings.clone();
        let level = if settings.enable_audio {
            settings.volume
        } else {
            0
        };
        match action {
            MirrorShortcut::VolumeUp => {
                settings.volume = (level + 5).min(100);
                settings.enable_audio = true;
            }
            MirrorShortcut::VolumeDown if level > 0 => {
                settings.volume = level.saturating_sub(5);
                settings.enable_audio = settings.volume > 0;
            }
            MirrorShortcut::ToggleMute => {
                settings.enable_audio = !settings.enable_audio;
                if settings.enable_audio && settings.volume == 0 {
                    settings.volume = 50;
                }
            }
            _ => return Ok(()),
        }
        save_settings(&guard.settings_path, &settings)?;
        app.state::<ManagedScrcpy>()
            .0
            .set_audio_state(settings.volume, !settings.enable_audio);
        guard.settings = settings;
        guard.snapshot()
    };
    emit_state(app, &snapshot);
    let message = if snapshot.settings.enable_audio {
        format!("Volume {}%", snapshot.settings.volume)
    } else {
        "Muted".to_string()
    };
    emit_toast(app, message);
    Ok(())
}

#[tauri::command]
async fn mirror_shortcut(app: tauri::AppHandle, action: MirrorShortcut) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || handle_mirror_shortcut(&app, action))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn set_crop_editor(scrcpy: tauri::State<'_, ManagedScrcpy>, open: bool) {
    scrcpy.0.set_visible(!open);
}

#[tauri::command]
async fn capture_crop_preview(app: tauri::AppHandle) -> Result<tauri::ipc::Response, String> {
    let serial = mirrored_serial(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = adb::crop_preview(&app.state::<ManagedTools>().0.adb, &serial)?;
        if mirrored_serial(&app)? != serial {
            return Err("Phone changed during preview".into());
        }
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn launch_phone_app(app: tauri::AppHandle, package_name: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (serial, component) = {
            let state = app.state::<AppState>();
            let guard = state.inner.lock().expect("AppState mutex poisoned");
            let serial = match &guard.device {
                DeviceConnectionState::Connected { serial, .. } => serial.clone(),
                _ => return Err("No authorized phone connected".to_string()),
            };
            let comp = guard
                .installed_apps
                .iter()
                .find(|a| a.package_name == package_name)
                .and_then(|a| a.component.clone());
            (serial, comp)
        };

        let adb_path = app.state::<ManagedTools>().0.adb.clone();
        adb_launch_phone_app(&adb_path, &serial, &package_name, component.as_deref())
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
async fn hide_to_tray(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || hide_to_tray_internal(&app))
        .await
        .map_err(|e| format!("Task join error: {e}"))
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    let handle = app.clone();
    thread::spawn(move || quit_app_internal(&handle));
}

fn setup_tray(app: &tauri::App, initial: &AppSnapshot) -> tauri::Result<()> {
    let status_item = MenuItem::with_id(
        app,
        "tray_status",
        "Waiting for phone...",
        false,
        None::<&str>,
    )?;
    let toggle_screen_item = MenuItem::with_id(
        app,
        "tray_toggle_screen",
        "Open Phone Screen",
        false,
        None::<&str>,
    )?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let screen_off_item = CheckMenuItem::with_id(
        app,
        "tray_screen_off",
        "Turn Phone Screen Off",
        true,
        initial.settings.turn_screen_off,
        None::<&str>,
    )?;
    let audio_item = CheckMenuItem::with_id(
        app,
        "tray_audio",
        "Phone Audio",
        true,
        initial.settings.enable_audio,
        None::<&str>,
    )?;
    let sep3 = PredefinedMenuItem::separator(app)?;
    let open_settings_item =
        MenuItem::with_id(app, "tray_settings", "Open Settings", true, None::<&str>)?;
    let exit_item = MenuItem::with_id(app, "tray_exit", "Exit", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &status_item,
            &toggle_screen_item,
            &sep1,
            &screen_off_item,
            &audio_item,
            &sep3,
            &open_settings_item,
            &exit_item,
        ],
    )?;

    app.manage(TrayMenuHandles {
        status_item,
        toggle_screen_item,
        screen_off_item,
        audio_item,
    });

    let icon = Image::from_bytes(include_bytes!("../icons/tray-icon.png"))
        .or_else(|_| Image::from_bytes(include_bytes!("../icons/32x32.png")))?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("PhoneMirror")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let id = event.id().as_ref().to_string();
            let handle = app.clone();
            thread::spawn(move || match id.as_str() {
                "tray_toggle_screen" => {
                    let mirroring = handle
                        .state::<AppState>()
                        .inner
                        .lock()
                        .expect("AppState mutex poisoned")
                        .mirroring;
                    if mirroring {
                        let _ = stop_mirror_internal(&handle, true, true);
                    } else {
                        let _ = start_mirror_internal(&handle, false, false);
                    }
                }
                "tray_screen_off" => {
                    let mut s = handle
                        .state::<AppState>()
                        .inner
                        .lock()
                        .expect("AppState mutex poisoned")
                        .settings
                        .clone();
                    s.turn_screen_off = !s.turn_screen_off;
                    let on = s.turn_screen_off;
                    if let Err(message) = apply_settings_update(&handle, s) {
                        emit_state(&handle, &handle.state::<AppState>().snapshot());
                        emit_toast(&handle, message);
                        return;
                    }
                    emit_toast(
                        &handle,
                        if on {
                            "Turn Phone Screen Off: On"
                        } else {
                            "Turn Phone Screen Off: Off"
                        },
                    );
                }
                "tray_audio" => {
                    let mut s = handle
                        .state::<AppState>()
                        .inner
                        .lock()
                        .expect("AppState mutex poisoned")
                        .settings
                        .clone();
                    s.enable_audio = !s.enable_audio;
                    let on = s.enable_audio;
                    let _ = apply_settings_update(&handle, s);
                    emit_toast(
                        &handle,
                        if on {
                            "Phone Audio: On"
                        } else {
                            "Phone Audio: Muted"
                        },
                    );
                }
                "tray_settings" => {
                    let in_fs = handle
                        .state::<AppState>()
                        .inner
                        .lock()
                        .expect("AppState mutex poisoned")
                        .true_fullscreen;
                    if in_fs {
                        let _ = set_true_fullscreen_internal(&handle, false);
                    }
                    reveal_main_window(&handle);
                    let _ = handle.emit("open-settings", ());
                }
                "tray_exit" => {
                    quit_app_internal(&handle);
                }
                _ => {}
            });
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let handle = tray.app_handle().clone();
                thread::spawn(move || reveal_main_window(&handle));
            }
        })
        .build(app)?;

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let start_in_tray = has_tray_arg(std::env::args());

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if has_tray_arg(args) {
                return;
            }
            let handle = app.clone();
            thread::spawn(move || {
                let (should_open_mirror, is_mirroring) = {
                    let state = handle.state::<AppState>();
                    let guard = state.inner.lock().expect("AppState mutex poisoned");
                    let auto_mirror = guard
                        .device
                        .serial()
                        .map(|s| guard.device.is_connected() && guard.should_auto_start(s))
                        .unwrap_or(false);
                    (auto_mirror, guard.mirroring || guard.starting_mirror)
                };
                if should_open_mirror {
                    let _ = start_mirror_internal(&handle, false, false);
                } else if is_mirroring {
                    reveal_main_window(&handle);
                } else {
                    apply_compact_window(&handle, true);
                }
            });
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--tray"]),
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let handle = app.clone();
                    if shortcut == &fullscreen_shortcut() {
                        thread::spawn(move || {
                            let _ = toggle_true_fullscreen_internal(&handle);
                        });
                    } else if shortcut == &escape_shortcut() {
                        thread::spawn(move || {
                            let _ = set_true_fullscreen_internal(&handle, false);
                        });
                    }
                })
                .build(),
        )
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let handle = window.app_handle().clone();
                thread::spawn(move || hide_to_tray_internal(&handle));
            }
            WindowEvent::Moved(_) | WindowEvent::Resized(_) if window.label() == "main" => {
                let handle = window.app_handle().clone();
                thread::spawn(move || {
                    if let (Some(st), Some(mgr)) = (
                        handle.try_state::<AppState>(),
                        handle.try_state::<ManagedScrcpy>(),
                    ) {
                        let now_max = handle
                            .get_webview_window("main")
                            .and_then(|w| w.is_maximized().ok());
                        let (mirroring, vp, edge_to_edge, max_changed_snap) = {
                            let mut guard = st.inner.lock().expect("AppState mutex poisoned");
                            let mut snap = None;
                            if let Some(m) = now_max {
                                if !guard.true_fullscreen && guard.is_maximized != m {
                                    guard.is_maximized = m;
                                    snap = Some(guard.snapshot());
                                }
                            }
                            (guard.mirroring, guard.viewport, guard.true_fullscreen, snap)
                        };
                        if let Some(s) = max_changed_snap {
                            emit_state(&handle, &s);
                        }
                        if mirroring {
                            if let Some(rect) = vp {
                                if let Some(phys) =
                                    compute_physical_viewport(&handle, rect, edge_to_edge)
                                {
                                    mgr.0.sync_viewport(phys, main_window_hwnd(&handle));
                                }
                            }
                        }
                    }
                });
            }
            WindowEvent::Destroyed => {
                let app = window.app_handle();
                set_escape_hotkey_registered(app, false);
                if let Some(mgr) = app.try_state::<ManagedScrcpy>() {
                    mgr.0.stop();
                }
            }
            _ => {}
        })
        .setup(move |app| {
            let res_dir = app.path().resource_dir().ok();
            let tool_paths = resolve_tools(res_dir.as_deref())
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::NotFound, e))?;

            let config_dir = app.path().app_config_dir().ok();
            let exe_dir = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()));
            let settings_path = resolve_settings_path(config_dir.as_deref(), exe_dir.as_deref());
            let mut loaded_settings = load_settings(&settings_path);

            if let Ok(actual_autostart) = app.autolaunch().is_enabled() {
                if loaded_settings.start_with_windows != actual_autostart {
                    let _ = sync_autostart(app.handle(), loaded_settings.start_with_windows);
                }
            }
            loaded_settings = loaded_settings.normalized();

            let app_state = AppState::new(loaded_settings, settings_path);
            let initial_snapshot = app_state.snapshot();
            let scrcpy_manager = Arc::new(ScrcpyManager::new(tool_paths.clone()));

            app.manage(app_state);
            app.manage(ManagedTools(tool_paths.clone()));
            app.manage(ManagedScrcpy(scrcpy_manager.clone()));

            #[cfg(windows)]
            {
                let (actions, pending) = std::sync::mpsc::sync_channel(16);
                let handle = app.handle().clone();
                let mirror = scrcpy_manager;
                match win32::install_mirror_keyboard(
                    move |foreground| foreground != 0 && foreground == mirror.current_hwnd(),
                    actions,
                ) {
                    Ok(()) => {
                        thread::spawn(move || {
                            while let Ok(action) = pending.recv() {
                                if let Err(message) = handle_mirror_shortcut(&handle, action) {
                                    emit_toast(&handle, message);
                                }
                            }
                        });
                    }
                    Err(error) => eprintln!("Could not install mirror shortcuts: {error}"),
                }
            }

            setup_tray(app, &initial_snapshot)?;

            let _ = app.global_shortcut().register(fullscreen_shortcut());

            let app_handle = app.handle().clone();
            let tracker = spawn_adb_tracker(tool_paths.adb.clone(), move |connection| {
                let state = app_handle.state::<AppState>();
                let (snapshot, stop_mirror, auto_start, prompt) = {
                    let mut guard = state.inner.lock().expect("AppState mutex poisoned");
                    let was_mirroring = guard.mirroring || guard.starting_mirror;
                    if !guard.set_device(connection) {
                        return;
                    }
                    let stop = was_mirroring && !guard.mirroring && !guard.starting_mirror;
                    let (auto, prompt) = match &guard.device {
                        DeviceConnectionState::Connected { serial, .. } => (
                            guard.should_auto_start(serial),
                            guard.should_prompt_on_connect(serial),
                        ),
                        _ => (false, false),
                    };
                    (guard.snapshot(), stop, auto, prompt)
                };

                if stop_mirror {
                    app_handle.state::<ManagedScrcpy>().0.stop();
                }
                emit_state(&app_handle, &snapshot);
                if prompt || matches!(snapshot.device, DeviceConnectionState::Unauthorized { .. }) {
                    let _ = app_handle.emit("phone-detected", ());
                    apply_compact_window(&app_handle, true);
                } else if stop_mirror && !snapshot.device.is_connected() {
                    let was_visible = app_handle
                        .get_webview_window("main")
                        .and_then(|w| w.is_visible().ok())
                        .unwrap_or(false);
                    apply_compact_window(&app_handle, was_visible);
                }

                if auto_start {
                    let _ = start_mirror_internal(&app_handle, false, false);
                }
            });
            app.manage(ManagedTracker(tracker));

            if !start_in_tray {
                let handle = app.handle().clone();
                thread::spawn(move || {
                    let should_show_compact = {
                        let st = handle.state::<AppState>();
                        let guard = st.inner.lock().expect("AppState mutex poisoned");
                        !guard.mirroring && !guard.starting_mirror
                    };
                    if should_show_compact {
                        apply_compact_window(&handle, true);
                    }
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_tools_status,
            get_state,
            update_settings,
            sync_viewport,
            start_mirror,
            stop_mirror,
            toggle_maximize,
            toggle_true_fullscreen,
            set_true_fullscreen,
            set_volume,
            refresh_phone_apps,
            toggle_phone_panel,
            navigate_phone,
            mirror_shortcut,
            set_crop_editor,
            capture_crop_preview,
            launch_phone_app,
            hide_to_tray,
            quit_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running PhoneMirror");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_tray_startup_flag() {
        assert!(has_tray_arg(["PhoneMirror.exe", "--tray"]));
        assert!(!has_tray_arg(["PhoneMirror.exe"]));
        assert!(!has_tray_arg(["PhoneMirror.exe", "--other"]));
    }
}
