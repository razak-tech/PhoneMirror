#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub overlay_bounds: Option<[i32; 4]>,
}

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MirrorShortcut {
    VolumeUp,
    VolumeDown,
    ToggleMute,
    Back,
}

#[cfg(windows)]
mod imp {
    use super::{MirrorShortcut, PhysicalRect};
    use std::mem::{size_of, zeroed};
    use std::sync::{mpsc::SyncSender, OnceLock};
    use std::thread;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_LMENU,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsWindow,
        IsWindowVisible, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        GWLP_HWNDPARENT, GWL_EXSTYLE, GWL_STYLE, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WS_CAPTION, WS_EX_APPWINDOW,
        WS_EX_TOOLWINDOW,
    };

    struct MirrorKeyboard {
        foreground: Box<dyn Fn(HWND) -> bool + Send + Sync>,
        actions: SyncSender<MirrorShortcut>,
    }

    static MIRROR_KEYBOARD: OnceLock<MirrorKeyboard> = OnceLock::new();

    pub fn install_mirror_keyboard(
        window: impl Fn(isize) -> bool + Send + Sync + 'static,
        actions: SyncSender<MirrorShortcut>,
    ) -> Result<(), String> {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowsHookExW, WH_KEYBOARD_LL};

        MIRROR_KEYBOARD
            .set(MirrorKeyboard {
                foreground: Box::new(move |hwnd| window(hwnd as isize)),
                actions,
            })
            .map_err(|_| "Mirror shortcuts already installed".to_string())?;
        // Install on Tauri's event-loop thread. Windows removes the hook when it exits.
        let hook = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(mirror_keyboard_proc),
                GetModuleHandleW(std::ptr::null()),
                0,
            )
        };
        if hook.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    }

    unsafe extern "system" fn mirror_keyboard_proc(
        code: i32,
        message: usize,
        event: LPARAM,
    ) -> isize {
        use std::cell::Cell;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_BACK, VK_CONTROL, VK_DOWN, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
            VK_UP,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CallNextHookEx, GetForegroundWindow, HC_ACTION, KBDLLHOOKSTRUCT, WM_KEYDOWN, WM_KEYUP,
        };

        thread_local! {
            static CAPTURED: Cell<[bool; 4]> = const { Cell::new([false; 4]) };
        }
        let next = || CallNextHookEx(std::ptr::null_mut(), code, message, event);
        if code != HC_ACTION as i32 || !matches!(message as u32, WM_KEYDOWN | WM_KEYUP) {
            return next();
        }
        let key = (*(event as *const KBDLLHOOKSTRUCT)).vkCode as u16;
        let (index, action) = match key {
            VK_UP => (0, MirrorShortcut::VolumeUp),
            VK_DOWN => (1, MirrorShortcut::VolumeDown),
            0x4D => (2, MirrorShortcut::ToggleMute),
            VK_BACK => (3, MirrorShortcut::Back),
            _ => return next(),
        };
        let was_captured = CAPTURED.get()[index];
        if message as u32 == WM_KEYUP {
            CAPTURED.with(|keys| {
                let mut held = keys.get();
                held[index] = false;
                keys.set(held);
            });
            return if was_captured { 1 } else { next() };
        }
        let Some(keyboard) = MIRROR_KEYBOARD.get() else {
            return next();
        };
        if !(keyboard.foreground)(GetForegroundWindow()) {
            return next();
        }
        let down = |key| GetAsyncKeyState(key as i32) < 0;
        let ctrl = down(VK_CONTROL);
        let shift = down(VK_SHIFT);
        let matches = !shift && if index == 3 { !ctrl } else { ctrl };
        if !matches || down(VK_MENU) || down(VK_LWIN) || down(VK_RWIN) {
            return if was_captured { 1 } else { next() };
        }
        if was_captured && index >= 2 {
            return 1;
        }
        let _ = keyboard.actions.try_send(action);
        CAPTURED.with(|keys| {
            let mut held = keys.get();
            held[index] = true;
            keys.set(held);
        });
        1
    }

    struct FindWindowCtx {
        target_pid: u32,
        found: HWND,
    }

    unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam as *mut FindWindowCtx);
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == ctx.target_pid && IsWindowVisible(hwnd) != 0 {
            let mut rect: RECT = zeroed();
            if GetWindowRect(hwnd, &mut rect) != 0 {
                let w = rect.right - rect.left;
                let h = rect.bottom - rect.top;
                if w > 40 && h > 40 {
                    ctx.found = hwnd;
                    return 0; // stop enumeration
                }
            }
        }
        1
    }

    pub fn find_window_by_pid(pid: u32) -> Option<isize> {
        let mut ctx = FindWindowCtx {
            target_pid: pid,
            found: std::ptr::null_mut(),
        };
        unsafe {
            EnumWindows(
                Some(enum_windows_proc),
                &mut ctx as *mut FindWindowCtx as LPARAM,
            );
        }
        if ctx.found.is_null() {
            None
        } else {
            Some(ctx.found as isize)
        }
    }

    pub fn wait_for_window_by_pid(pid: u32, timeout: Duration) -> Option<isize> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if let Some(hwnd) = find_window_by_pid(pid) {
                return Some(hwnd);
            }
            thread::sleep(Duration::from_millis(40));
        }
        None
    }

    pub fn is_valid_window(hwnd: isize) -> bool {
        if hwnd == 0 {
            return false;
        }
        unsafe { IsWindow(hwnd as HWND) != 0 }
    }

    /// Makes `scrcpy_hwnd` an owned top-level window of `owner_hwnd` (without SetParent)
    /// and removes its duplicate taskbar button so it always tracks cleanly above PhoneMirror's shell.
    pub fn attach_owner_style(scrcpy_hwnd: isize, owner_hwnd: isize) {
        if !is_valid_window(scrcpy_hwnd) {
            return;
        }
        unsafe {
            let h = scrcpy_hwnd as HWND;
            if owner_hwnd != 0 && is_valid_window(owner_hwnd) {
                SetWindowLongPtrW(h, GWLP_HWNDPARENT, owner_hwnd);
            }
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            let updated_ex = (ex | (WS_EX_TOOLWINDOW as isize)) & !(WS_EX_APPWINDOW as isize);
            if updated_ex != ex {
                SetWindowLongPtrW(h, GWL_EXSTYLE, updated_ex);
                SetWindowPos(
                    h,
                    std::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }

    pub fn needs_alignment(hwnd: isize, owner: isize, rect: PhysicalRect) -> bool {
        unsafe {
            let mut actual: RECT = zeroed();
            IsWindowVisible(owner as HWND) != 0
                && windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(owner as HWND) == 0
                && IsWindowVisible(hwnd as HWND) != 0
                && GetWindowRect(hwnd as HWND, &mut actual) != 0
                && (actual.left != rect.x
                    || actual.top != rect.y
                    || actual.right - actual.left != rect.width
                    || actual.bottom - actual.top != rect.height)
        }
    }

    // The native video HWND sits above WebView2. Cut out just the popup so it
    // receives pointer events without rescaling or shifting the phone image.
    pub fn set_video_region(hwnd: isize, rect: PhysicalRect) {
        use windows_sys::Win32::Graphics::Gdi::{
            CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_DIFF,
        };
        unsafe {
            let Some([l, t, r, b]) = rect.overlay_bounds else {
                SetWindowRgn(hwnd as HWND, std::ptr::null_mut(), 1);
                return;
            };
            let video = CreateRectRgn(0, 0, rect.width, rect.height);
            let popup = if b - t > (r - l) / 3 {
                CreateRectRgn(l, t, r, b)
            } else {
                let diameter = (b - t) / 2;
                CreateRoundRectRgn(l, t, r + 1, b + 1, diameter, diameter)
            };
            if !video.is_null()
                && !popup.is_null()
                && CombineRgn(video, video, popup, RGN_DIFF) != 0
            {
                // Windows owns the video region after a successful SetWindowRgn.
                if SetWindowRgn(hwnd as HWND, video, 1) == 0 {
                    DeleteObject(video);
                }
            } else if !video.is_null() {
                DeleteObject(video);
            }
            if !popup.is_null() {
                DeleteObject(popup);
            }
        }
    }

    /// Positions the borderless scrcpy window accurately inside the physical viewport coordinates.
    pub fn align_scrcpy_window(scrcpy_hwnd: isize, rect: PhysicalRect, owner_hwnd: isize) {
        if !is_valid_window(scrcpy_hwnd) || rect.width < 60 || rect.height < 60 {
            return;
        }
        attach_owner_style(scrcpy_hwnd, owner_hwnd);
        unsafe {
            let h = scrcpy_hwnd as HWND;
            SetWindowPos(
                h,
                HWND_TOP,
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    pub fn set_window_visible(hwnd: isize, visible: bool) {
        if !is_valid_window(hwnd) {
            return;
        }
        unsafe {
            ShowWindow(
                hwnd as HWND,
                if visible { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
        }
    }

    pub fn is_window_fullscreen(hwnd: isize) -> bool {
        if !is_valid_window(hwnd) {
            return false;
        }
        unsafe {
            let h = hwnd as HWND;
            let mut wr: RECT = zeroed();
            if GetWindowRect(h, &mut wr) == 0 {
                return false;
            }
            let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
            if mon.is_null() {
                return false;
            }
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(mon, &mut mi) == 0 {
                return false;
            }
            let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
            let has_caption = (style & WS_CAPTION) == WS_CAPTION;
            let covers_monitor = wr.left <= mi.rcMonitor.left + 2
                && wr.top <= mi.rcMonitor.top + 2
                && wr.right >= mi.rcMonitor.right - 2
                && wr.bottom >= mi.rcMonitor.bottom - 2;
            covers_monitor && !has_caption
        }
    }

    fn send_alt_shortcut(hwnd: isize, key: u16, shift: bool) -> bool {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_LSHIFT;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        let make_key = |vk: u16, flags: u32| -> INPUT {
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: 0,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        };
        let mut inputs = vec![make_key(VK_LMENU, 0)];
        if shift {
            inputs.push(make_key(VK_LSHIFT, 0));
        }
        inputs.extend([make_key(key, 0), make_key(key, KEYEVENTF_KEYUP)]);
        if shift {
            inputs.push(make_key(VK_LSHIFT, KEYEVENTF_KEYUP));
        }
        inputs.push(make_key(VK_LMENU, KEYEVENTF_KEYUP));
        unsafe {
            GetForegroundWindow() == hwnd as HWND
                && SendInput(
                    inputs.len() as u32,
                    inputs.as_ptr(),
                    size_of::<INPUT>() as i32,
                ) == inputs.len() as u32
        }
    }

    /// scrcpy uses Alt+O to blank the physical panel and Alt+Shift+O to restore it.
    pub fn set_panel_power(hwnd: isize, pid: u32, off: bool) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        let mut actual_pid = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd as HWND, &mut actual_pid);
            if actual_pid != pid || IsWindowVisible(hwnd as HWND) == 0 {
                return false;
            }
            let previous = GetForegroundWindow();
            SetForegroundWindow(hwnd as HWND);
            thread::sleep(Duration::from_millis(60));
            let sent = send_alt_shortcut(hwnd, 0x4f, !off);
            thread::sleep(Duration::from_millis(60));
            let mut previous_pid = 0;
            GetWindowThreadProcessId(previous, &mut previous_pid);
            if previous_pid == std::process::id() && GetForegroundWindow() == hwnd as HWND {
                SetForegroundWindow(previous);
            }
            sent
        }
    }

    /// Safeguard for scrcpy 5.1 (SDL 3.4.22) where `--fullscreen` can stay windowed on startup:
    /// verifies monitor bounds and sends `Alt+F` via `SendInput` if still windowed.
    pub fn ensure_true_fullscreen(hwnd: isize) -> bool {
        if !is_valid_window(hwnd) {
            return false;
        }
        if is_window_fullscreen(hwnd) {
            return true;
        }
        for _ in 0..2 {
            unsafe {
                SetForegroundWindow(hwnd as HWND);
            }
            thread::sleep(Duration::from_millis(80));
            send_alt_shortcut(hwnd, 0x46, false);
            thread::sleep(Duration::from_millis(280));
            if is_window_fullscreen(hwnd) {
                return true;
            }
        }
        is_window_fullscreen(hwnd)
    }
}

#[cfg(not(windows))]
mod imp {
    use super::PhysicalRect;
    use std::time::Duration;

    pub fn find_window_by_pid(_pid: u32) -> Option<isize> {
        None
    }
    pub fn wait_for_window_by_pid(_pid: u32, _timeout: Duration) -> Option<isize> {
        None
    }
    pub fn is_valid_window(_hwnd: isize) -> bool {
        false
    }
    pub fn attach_owner_style(_scrcpy_hwnd: isize, _owner_hwnd: isize) {}
    pub fn needs_alignment(_: isize, _: isize, _: PhysicalRect) -> bool {
        false
    }
    pub fn set_video_region(_: isize, _: PhysicalRect) {}
    pub fn align_scrcpy_window(_scrcpy_hwnd: isize, _rect: PhysicalRect, _owner_hwnd: isize) {}
    pub fn set_window_visible(_hwnd: isize, _visible: bool) {}
    pub fn is_window_fullscreen(_hwnd: isize) -> bool {
        false
    }
    pub fn set_panel_power(_: isize, _: u32, _: bool) -> bool {
        false
    }
    pub fn ensure_true_fullscreen(_hwnd: isize) -> bool {
        false
    }
}

pub use imp::*;
