use crate::adb::run_adb_command;
use crate::audio;
use crate::settings::Settings;
use crate::state::compute_crop_16_9;
use crate::tools::ToolPaths;
use crate::win32::{self, PhysicalRect};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const SCRCPY_WINDOW_TITLE: &str = "PhoneMirror Stream";

#[derive(Debug, Clone)]
pub struct ScrcpyLaunchConfig {
    pub serial: String,
    pub device_width: u32,
    pub device_height: u32,
    pub settings: Settings,
    pub viewport: Option<PhysicalRect>,
    pub owner_hwnd: isize,
    pub pure_fullscreen: bool,
}

#[derive(Debug, Clone)]
pub struct LaunchResult {
    pub pid: u32,
    pub active_crop: Option<String>,
}

#[allow(dead_code)]
struct ManagedChild {
    generation: u64,
    pid: u32,
    serial: String,
    child: Arc<Mutex<Option<Child>>>,
}

struct AudioSession {
    serial: String,
    child: Child,
}

impl Drop for AudioSession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn audio_args(serial: &str) -> [&str; 7] {
    [
        "-s",
        serial,
        "--no-video",
        "--no-control",
        "--no-window",
        "--no-cleanup",
        "--port=27200:27215",
    ]
}

pub struct ScrcpyManager {
    tools: ToolPaths,
    active: Mutex<Option<ManagedChild>>,
    generation: Arc<AtomicU64>,
    scrcpy_hwnd: Arc<AtomicIsize>,
    owner_hwnd: Arc<AtomicIsize>,
    lifecycle: Mutex<()>,
    audio_session: Mutex<Option<AudioSession>>,
    target_volume: Arc<AtomicU8>,
    target_muted: Arc<AtomicBool>,
    audio_synced: Arc<AtomicBool>,
    last_viewport: Arc<Mutex<Option<PhysicalRect>>>,
    hidden_for_tray: Arc<AtomicBool>,
}

impl ScrcpyManager {
    pub fn new(tools: ToolPaths) -> Self {
        Self {
            tools,
            active: Mutex::new(None),
            generation: Arc::new(AtomicU64::new(0)),
            scrcpy_hwnd: Arc::new(AtomicIsize::new(0)),
            owner_hwnd: Arc::new(AtomicIsize::new(0)),
            lifecycle: Mutex::new(()),
            audio_session: Mutex::new(None),
            target_volume: Arc::new(AtomicU8::new(100)),
            target_muted: Arc::new(AtomicBool::new(false)),
            audio_synced: Arc::new(AtomicBool::new(false)),
            last_viewport: Arc::new(Mutex::new(None)),
            hidden_for_tray: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn build_args(cfg: &ScrcpyLaunchConfig) -> (Vec<String>, Option<String>) {
        let mut args = vec![
            "-s".to_string(),
            cfg.serial.clone(),
            format!("--video-bit-rate={}M", cfg.settings.video_mbps),
            "--no-audio".to_string(),
            "--window-borderless".to_string(),
            format!("--background-color={}", cfg.settings.canvas()),
            format!("--window-title={SCRCPY_WINDOW_TITLE}"),
        ];

        let active_crop = if cfg.settings.quick_crop {
            compute_crop_16_9(cfg.device_width, cfg.device_height)
        } else if cfg.settings.crop_enabled {
            match cfg.settings.custom_crop {
                Some(rect) => rect.geometry(cfg.device_width, cfg.device_height),
                None => compute_crop_16_9(cfg.device_width, cfg.device_height),
            }
        } else {
            None
        };

        if let Some(ref crop) = active_crop {
            args.push(format!("--crop={crop}"));
        }

        if cfg.pure_fullscreen {
            args.push("--fullscreen".to_string());
        } else if let Some(rect) = cfg.viewport {
            if rect.width >= 60 && rect.height >= 60 {
                args.push(format!("--window-x={}", rect.x));
                args.push(format!("--window-y={}", rect.y));
                args.push(format!("--window-width={}", rect.width));
                args.push(format!("--window-height={}", rect.height));
            }
        }

        if cfg.settings.turn_screen_off {
            args.push("--turn-screen-off".to_string());
        }
        if cfg.settings.stay_awake {
            args.push("--stay-awake".to_string());
        }

        (args, active_crop)
    }

    pub fn is_running(&self) -> bool {
        self.active
            .lock()
            .expect("ScrcpyManager active mutex poisoned")
            .is_some()
    }

    pub fn current_hwnd(&self) -> isize {
        self.scrcpy_hwnd.load(Ordering::Relaxed)
    }

    pub fn set_owner_hwnd(&self, hwnd: isize) {
        self.owner_hwnd.store(hwnd, Ordering::Relaxed);
        let scrcpy = self.scrcpy_hwnd.load(Ordering::Relaxed);
        if scrcpy != 0 {
            win32::attach_owner_style(scrcpy, hwnd);
        }
    }

    /// Immediately updates the live Windows WASAPI volume & mute state of `scrcpy.exe`
    /// without restarting the video stream.
    pub fn set_audio_state(&self, volume: u8, muted: bool) {
        let clamped = volume.min(100);
        self.target_volume.store(clamped, Ordering::Relaxed);
        self.target_muted.store(muted, Ordering::Relaxed);
        let mut session = self.audio_session.lock().unwrap();
        if let Some(session) = session.as_mut() {
            let pid = session.child.id();
            let applied = audio::set_process_volume(pid, clamped, muted).unwrap_or(false);
            self.audio_synced.store(applied, Ordering::Relaxed);
        } else {
            self.audio_synced.store(false, Ordering::Relaxed);
        }
    }

    pub fn set_panel_power(&self, off: bool) -> Result<(), String> {
        let _guard = self.lifecycle.lock().unwrap();
        let (pid, serial) = self
            .active
            .lock()
            .unwrap()
            .as_ref()
            .map(|child| (child.pid, child.serial.clone()))
            .ok_or("Open the phone screen first")?;
        if !off {
            run_adb_command(
                &self.tools.adb,
                &[
                    "-s",
                    &serial,
                    "shell",
                    "input",
                    "keyevent",
                    "KEYCODE_WAKEUP",
                ],
                Duration::from_secs(2),
            )?;
        }
        let hwnd = self.current_hwnd();
        if hwnd == 0 || !win32::set_panel_power(hwnd, pid, off) {
            return Err("Focus the mirror and try again".into());
        }
        // Some Android versions omit the physical display state. Where available,
        // verify the panel itself, not the virtual display or the phone's wake lock.
        for _ in 0..3 {
            thread::sleep(Duration::from_millis(120));
            let Ok(output) = run_adb_command(
                &self.tools.adb,
                &[
                    "-s",
                    &serial,
                    "shell",
                    "dumpsys SurfaceFlinger | grep -A 4 'internal, primary' | grep powerMode=",
                ],
                Duration::from_secs(2),
            ) else {
                return Ok(());
            };
            match output.trim() {
                "powerMode=On" if off => continue,
                "powerMode=Off" if !off => continue,
                _ => return Ok(()),
            }
        }
        Err("Phone display did not change. Try again.".into())
    }

    pub fn sync_viewport(&self, rect: PhysicalRect, owner_hwnd: isize) {
        if owner_hwnd != 0 {
            self.owner_hwnd.store(owner_hwnd, Ordering::Relaxed);
        }
        let previous = self.last_viewport.lock().unwrap().replace(rect);
        let region_changed = previous.and_then(|r| r.overlay_bounds) != rect.overlay_bounds
            || (rect.overlay_bounds.is_some() && previous != Some(rect));

        if self.hidden_for_tray.load(Ordering::Relaxed) {
            return;
        }
        let scrcpy = self.scrcpy_hwnd.load(Ordering::Relaxed);
        let owner = self.owner_hwnd.load(Ordering::Relaxed);
        if scrcpy != 0 {
            win32::align_scrcpy_window(scrcpy, rect, owner);
            if region_changed {
                win32::set_video_region(scrcpy, rect);
            }
        }
    }

    pub fn set_visible(&self, visible: bool) {
        self.hidden_for_tray.store(!visible, Ordering::Relaxed);
        let scrcpy = self.scrcpy_hwnd.load(Ordering::Relaxed);
        if scrcpy != 0 {
            win32::set_window_visible(scrcpy, visible);
            if visible {
                let owner = self.owner_hwnd.load(Ordering::Relaxed);
                let rect = *self
                    .last_viewport
                    .lock()
                    .expect("last_viewport mutex poisoned");
                if let Some(rect) = rect {
                    win32::align_scrcpy_window(scrcpy, rect, owner);
                    win32::set_video_region(scrcpy, rect);
                }
            }
        }
    }

    fn spawn_scrcpy(&self, args: &[impl AsRef<std::ffi::OsStr>]) -> Result<Child, String> {
        let mut cmd = Command::new(&self.tools.scrcpy);
        cmd.current_dir(&self.tools.dir)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn()
            .map_err(|e| format!("Failed to launch scrcpy.exe: {e}"))
    }

    // Only the video encoder needs to restart when the bit rate or crop changes.
    fn ensure_audio(&self, serial: &str) -> Result<u32, String> {
        let mut audio = self.audio_session.lock().unwrap();
        if let Some(session) = audio.as_mut() {
            if session.serial == serial && matches!(session.child.try_wait(), Ok(None)) {
                return Ok(session.child.id());
            }
        }
        *audio = None;
        self.audio_synced.store(false, Ordering::Relaxed);
        let mut child = self.spawn_scrcpy(&audio_args(serial))?;
        let pid = child.id();
        // Both clients deploy the same server jar. Let the audio client finish
        // starting before video deploys it again, including on slow USB links.
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(2) && matches!(child.try_wait(), Ok(None)) {
            if audio::set_process_volume(
                pid,
                self.target_volume.load(Ordering::Relaxed),
                self.target_muted.load(Ordering::Relaxed),
            )
            .unwrap_or(false)
            {
                self.audio_synced.store(true, Ordering::Relaxed);
                break;
            }
            thread::sleep(Duration::from_millis(60));
        }
        *audio = Some(AudioSession {
            serial: serial.to_owned(),
            child,
        });
        Ok(pid)
    }

    pub fn stop(&self) -> bool {
        let _guard = self.lifecycle.lock().unwrap();
        self.audio_session.lock().unwrap().take();
        self.stop_video()
    }

    fn stop_video(&self) -> bool {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.scrcpy_hwnd.store(0, Ordering::Relaxed);
        let taken = self
            .active
            .lock()
            .expect("ScrcpyManager active mutex poisoned")
            .take();
        if let Some(managed) = taken {
            if let Ok(mut guard) = managed.child.lock() {
                if let Some(mut child) = guard.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
            return true;
        }
        false
    }

    pub fn start<F>(
        &self,
        cfg: ScrcpyLaunchConfig,
        wake_phone_first: bool,
        on_unexpected_exit: F,
    ) -> Result<LaunchResult, String>
    where
        F: FnOnce(String) + Send + 'static,
    {
        let _guard = self.lifecycle.lock().unwrap();
        self.stop_video();

        if wake_phone_first && !cfg.settings.turn_screen_off {
            let _ = run_adb_command(
                &self.tools.adb,
                &[
                    "-s",
                    &cfg.serial,
                    "shell",
                    "input",
                    "keyevent",
                    "KEYCODE_WAKEUP",
                ],
                Duration::from_secs(2),
            );
        }

        if cfg.owner_hwnd != 0 {
            self.owner_hwnd.store(cfg.owner_hwnd, Ordering::Relaxed);
        }
        if let Some(rect) = cfg.viewport {
            *self
                .last_viewport
                .lock()
                .expect("last_viewport mutex poisoned") = Some(rect);
        }
        self.hidden_for_tray.store(false, Ordering::Relaxed);
        self.target_volume
            .store(cfg.settings.volume.min(100), Ordering::Relaxed);
        self.target_muted
            .store(!cfg.settings.enable_audio, Ordering::Relaxed);
        let audio_pid = self.ensure_audio(&cfg.serial)?;
        let (args, active_crop) = Self::build_args(&cfg);
        let child = self.spawn_scrcpy(&args).inspect_err(|_| {
            self.audio_session.lock().unwrap().take();
        })?;
        let pid = child.id();
        let gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let child_arc = Arc::new(Mutex::new(Some(child)));

        {
            let mut active = self
                .active
                .lock()
                .expect("ScrcpyManager active mutex poisoned");
            *active = Some(ManagedChild {
                generation: gen,
                pid,
                serial: cfg.serial.clone(),
                child: Arc::clone(&child_arc),
            });
        }

        // Background aligner thread
        let gen_align = Arc::clone(&self.generation);
        let hwnd_slot = Arc::clone(&self.scrcpy_hwnd);
        let owner_slot = Arc::clone(&self.owner_hwnd);
        let vp_slot = Arc::clone(&self.last_viewport);
        let hidden_slot = Arc::clone(&self.hidden_for_tray);
        let pure_fs = cfg.pure_fullscreen;

        let _ = thread::Builder::new()
            .name("scrcpy-align".to_string())
            .spawn(move || {
                if let Some(hwnd) = win32::wait_for_window_by_pid(pid, Duration::from_secs(6)) {
                    if gen_align.load(Ordering::SeqCst) != gen {
                        return;
                    }
                    hwnd_slot.store(hwnd, Ordering::Relaxed);

                    let owner = owner_slot.load(Ordering::Relaxed);
                    win32::attach_owner_style(hwnd, owner);
                    if let Some(rect) = *vp_slot.lock().expect("last_viewport mutex poisoned") {
                        win32::set_video_region(hwnd, rect);
                    }
                    if hidden_slot.load(Ordering::Relaxed) {
                        win32::set_window_visible(hwnd, false);
                    } else if pure_fs {
                        win32::ensure_true_fullscreen(hwnd);
                        return;
                    }

                    // SDL can resize itself on rotation without any change to the WebView.
                    while gen_align.load(Ordering::SeqCst) == gen && win32::is_valid_window(hwnd) {
                        let owner = owner_slot.load(Ordering::Relaxed);
                        let rect = *vp_slot.lock().expect("last_viewport mutex poisoned");
                        if let Some(rect) = rect {
                            if !hidden_slot.load(Ordering::Relaxed)
                                && win32::needs_alignment(hwnd, owner, rect)
                            {
                                win32::align_scrcpy_window(hwnd, rect, owner);
                            }
                        }
                        thread::sleep(Duration::from_millis(150));
                    }
                }
            });

        // Background exit & WASAPI initial audio-sync monitor thread
        let gen_wait = Arc::clone(&self.generation);
        let hwnd_clear = Arc::clone(&self.scrcpy_hwnd);
        let vol_slot = Arc::clone(&self.target_volume);
        let mute_slot = Arc::clone(&self.target_muted);
        let synced_slot = Arc::clone(&self.audio_synced);
        let serial_for_cb = cfg.serial;

        let _ = thread::Builder::new()
            .name("scrcpy-wait".to_string())
            .spawn(move || {
                let mut last_audio_probe = Instant::now() - Duration::from_secs(1);
                loop {
                    if gen_wait.load(Ordering::SeqCst) != gen {
                        return;
                    }

                    // Ensure saved volume/mute is applied as soon as scrcpy creates its WASAPI audio session
                    if !synced_slot.load(Ordering::Relaxed)
                        && last_audio_probe.elapsed() >= Duration::from_millis(450)
                    {
                        last_audio_probe = Instant::now();
                        let v = vol_slot.load(Ordering::Relaxed);
                        let m = mute_slot.load(Ordering::Relaxed);
                        if audio::set_process_volume(audio_pid, v, m).unwrap_or(false) {
                            synced_slot.store(true, Ordering::Relaxed);
                        }
                    }

                    let exited = {
                        let mut guard = match child_arc.lock() {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                        match guard.as_mut() {
                            Some(ch) => matches!(ch.try_wait(), Ok(Some(_)) | Err(_)),
                            None => true,
                        }
                    };
                    if exited {
                        break;
                    }
                    thread::sleep(Duration::from_millis(120));
                }

                if gen_wait.load(Ordering::SeqCst) == gen {
                    hwnd_clear.store(0, Ordering::Relaxed);
                    on_unexpected_exit(serial_for_cb);
                }
            });

        Ok(LaunchResult { pid, active_crop })
    }

    pub fn clear_active_if_exited(&self, serial: &str) -> bool {
        let _guard = self.lifecycle.lock().unwrap();
        let mut guard = self
            .active
            .lock()
            .expect("ScrcpyManager active mutex poisoned");
        if let Some(ref managed) = *guard {
            if managed.serial == serial {
                let is_dead = managed
                    .child
                    .lock()
                    .ok()
                    .and_then(|mut c| c.as_mut().map(|ch| matches!(ch.try_wait(), Ok(Some(_)))))
                    .unwrap_or(true);
                if is_dead {
                    *guard = None;
                    self.scrcpy_hwnd.store(0, Ordering::Relaxed);
                    self.audio_session.lock().unwrap().take();
                    return true;
                }
            }
        }
        false
    }

    pub fn tools_dir(&self) -> &Path {
        &self.tools.dir
    }
}

impl Drop for ScrcpyManager {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_changes_keep_the_same_audio_process() {
        let manager = ScrcpyManager::new(crate::tools::resolve_tools(None).unwrap());
        // A sleeping test subprocess stands in for scrcpy without touching a phone.
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "scrcpy::tests::audio_process_fixture"])
            .env("PHONE_MIRROR_AUDIO_FIXTURE", "1")
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        *manager.audio_session.lock().unwrap() = Some(AudioSession {
            serial: "test".into(),
            child,
        });
        for rate in [8, 24, 40, 8] {
            manager.stop_video();
            assert_eq!(manager.ensure_audio("test").unwrap(), pid);
            let config = ScrcpyLaunchConfig {
                serial: "test".into(),
                device_width: 1080,
                device_height: 2400,
                settings: Settings {
                    video_mbps: rate,
                    ..Settings::default()
                },
                viewport: None,
                owner_hwnd: 0,
                pure_fullscreen: false,
            };
            let (args, _) = ScrcpyManager::build_args(&config);
            assert!(args.contains(&format!("--video-bit-rate={rate}M")));
            assert!(args.iter().any(|arg| arg == "--no-audio"));
        }
        manager.stop();
        assert!(manager.audio_session.lock().unwrap().is_none());
    }

    #[test]
    fn audio_process_fixture() {
        if std::env::var_os("PHONE_MIRROR_AUDIO_FIXTURE").is_some() {
            thread::sleep(Duration::from_secs(10));
        }
    }

    #[test]
    fn builds_uncropped_and_cropped_scrcpy_args_accurately() {
        let mut settings = Settings::default();

        let cfg_full = ScrcpyLaunchConfig {
            serial: "TESTUSB001".to_string(),
            device_width: 1080,
            device_height: 2400,
            settings: settings.clone(),
            viewport: Some(PhysicalRect {
                overlay_bounds: None,
                x: 20,
                y: 50,
                width: 1800,
                height: 920,
            }),
            owner_hwnd: 0,
            pure_fullscreen: false,
        };

        let (args_full, crop_full) = ScrcpyManager::build_args(&cfg_full);
        assert_eq!(crop_full, None);
        assert!(args_full.iter().any(|a| a == "--no-audio"));
        let audio = audio_args(&cfg_full.serial);
        assert!(audio.contains(&"--no-video"));
        assert!(audio.contains(&"--no-window"));
        assert!(audio.contains(&"--no-control"));
        assert!(args_full.contains(&"--video-bit-rate=24M".to_string()));
        assert!(args_full.contains(&"--window-borderless".to_string()));
        assert!(args_full.contains(&"--background-color=#101012".to_string()));
        assert!(args_full.contains(&"--stay-awake".to_string()));
        assert!(args_full.contains(&"--window-width=1800".to_string()));
        assert!(!args_full.iter().any(|a| a.starts_with("--crop=")));
        assert!(!args_full.contains(&"--turn-screen-off".to_string()));

        settings.video_mbps = 40;
        settings.crop_enabled = true;
        settings.turn_screen_off = true;
        settings.stay_awake = false;

        let cfg_crop = ScrcpyLaunchConfig {
            settings,
            pure_fullscreen: true,
            ..cfg_full
        };
        let (args_crop, crop_val) = ScrcpyManager::build_args(&cfg_crop);
        assert!(args_crop.contains(&"--video-bit-rate=40M".to_string()));
        assert_eq!(crop_val, Some("1080:1920:0:240".to_string()));
        assert!(args_crop.contains(&"--crop=1080:1920:0:240".to_string()));
        assert!(args_crop.contains(&"--turn-screen-off".to_string()));
        assert!(args_crop.contains(&"--fullscreen".to_string()));
        assert!(!args_crop.contains(&"--stay-awake".to_string()));
    }
}
