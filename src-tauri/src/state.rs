use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DeviceConnectionState {
    Disconnected,
    Unauthorized {
        serial: String,
    },
    Connected {
        serial: String,
        name: String,
        width: u32,
        height: u32,
    },
}

impl DeviceConnectionState {
    pub fn serial(&self) -> Option<&str> {
        match self {
            Self::Disconnected => None,
            Self::Unauthorized { serial } | Self::Connected { serial, .. } => Some(serial),
        }
    }

    pub fn is_connected(&self) -> bool {
        matches!(self, Self::Connected { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneApp {
    pub package_name: String,
    pub label: String,
    pub accent_color: String,
    pub initials: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewportRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub scale_factor: f64,
    /// Popup bounds relative to the video viewport (left, top, right, bottom).
    pub overlay_bounds: Option<[f64; 4]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub device: DeviceConnectionState,
    pub mirroring: bool,
    pub starting_mirror: bool,
    pub active_crop: Option<String>,
    pub installed_apps: Vec<PhoneApp>,
    pub settings: Settings,
    pub last_error: Option<String>,
    pub is_maximized: bool,
    pub true_fullscreen: bool,
}

#[derive(Debug)]
pub struct AppStateInner {
    pub settings: Settings,
    pub settings_path: PathBuf,
    pub device: DeviceConnectionState,
    pub mirroring: bool,
    pub starting_mirror: bool,
    pub active_crop: Option<String>,
    pub installed_apps: Vec<PhoneApp>,
    pub viewport: Option<ViewportRect>,
    pub manually_stopped_serial: Option<String>,
    pub tray_notified: bool,
    pub last_error: Option<String>,
    pub is_maximized: bool,
    pub true_fullscreen: bool,
    pub was_maximized_before_fs: bool,
}

impl AppStateInner {
    pub fn new(settings: Settings, settings_path: PathBuf) -> Self {
        Self {
            settings,
            settings_path,
            device: DeviceConnectionState::Disconnected,
            mirroring: false,
            starting_mirror: false,
            active_crop: None,
            installed_apps: Vec::new(),
            viewport: None,
            manually_stopped_serial: None,
            tray_notified: false,
            last_error: None,
            is_maximized: false,
            true_fullscreen: false,
            was_maximized_before_fs: false,
        }
    }

    pub fn snapshot(&self) -> AppSnapshot {
        AppSnapshot {
            device: self.device.clone(),
            mirroring: self.mirroring,
            starting_mirror: self.starting_mirror,
            active_crop: self.active_crop.clone(),
            installed_apps: self.installed_apps.clone(),
            settings: self.settings.clone(),
            last_error: self.last_error.clone(),
            is_maximized: self.is_maximized,
            true_fullscreen: self.true_fullscreen,
        }
    }

    /// Returns true if auto-mirroring should begin immediately for the given connected serial.
    pub fn should_auto_start(&self, serial: &str) -> bool {
        self.settings.auto_mirror_on_connect
            && !self.mirroring
            && !self.starting_mirror
            && self.manually_stopped_serial.as_deref() != Some(serial)
    }

    /// Returns true if the compact detection prompt window should pop up so the user can choose
    /// whether to open the phone screen.
    pub fn should_prompt_on_connect(&self, serial: &str) -> bool {
        !self.settings.auto_mirror_on_connect
            && !self.mirroring
            && !self.starting_mirror
            && self.manually_stopped_serial.as_deref() != Some(serial)
    }

    pub fn mark_manual_stop(&mut self, serial: Option<String>) {
        self.mirroring = false;
        self.starting_mirror = false;
        self.active_crop = None;
        self.true_fullscreen = false;
        self.is_maximized = false;
        self.manually_stopped_serial = serial;
    }

    pub fn clear_manual_stop(&mut self) {
        self.manually_stopped_serial = None;
    }

    /// Updates device state, resetting manual-stop guard whenever the phone unplugs
    /// or a different device serial connects. Returns true if state changed.
    pub fn set_device(&mut self, new_device: DeviceConnectionState) -> bool {
        if self.device == new_device {
            return false;
        }

        match &new_device {
            DeviceConnectionState::Disconnected => {
                self.manually_stopped_serial = None;
                self.mirroring = false;
                self.starting_mirror = false;
                self.active_crop = None;
                self.true_fullscreen = false;
                self.is_maximized = false;
                self.installed_apps.clear();
            }
            DeviceConnectionState::Unauthorized { .. } => {
                self.mirroring = false;
                self.starting_mirror = false;
                self.active_crop = None;
                self.true_fullscreen = false;
                self.is_maximized = false;
                self.installed_apps.clear();
            }
            DeviceConnectionState::Connected { serial, .. } => {
                if self.device.serial() != Some(serial.as_str()) {
                    self.mark_manual_stop(None);
                    self.installed_apps.clear();
                }
                if self.manually_stopped_serial.as_deref() != Some(serial.as_str()) {
                    self.manually_stopped_serial = None;
                }
            }
        }

        self.device = new_device;
        true
    }
}

pub struct AppState {
    pub inner: Mutex<AppStateInner>,
}

impl AppState {
    pub fn new(settings: Settings, settings_path: PathBuf) -> Self {
        Self {
            inner: Mutex::new(AppStateInner::new(settings, settings_path)),
        }
    }

    pub fn snapshot(&self) -> AppSnapshot {
        self.inner
            .lock()
            .expect("AppState mutex poisoned")
            .snapshot()
    }
}

/// Computes the centered 16:9 scrcpy `--crop` geometry string (`W:H:X:Y`) from the
/// device's natural physical resolution (`adb shell wm size`).
///
/// For a portrait phone with `H > W` (e.g. `1080x2400` 20:9):
/// - If `H / W > 16 / 9`, crops equal vertical bars so landscape playback matches 16:9:
///   `1080x2400` -> `Some("1080:1920:0:240")`.
/// - If `H / W <= 16 / 9`, returns `None` (no crop needed).
pub fn compute_crop_16_9(width: u32, height: u32) -> Option<String> {
    if width == 0 || height == 0 {
        return None;
    }

    const RATIO_16_9: f64 = 16.0 / 9.0;
    const EPSILON: f64 = 0.001;

    if height > width {
        let aspect = (height as f64) / (width as f64);
        if aspect <= RATIO_16_9 + EPSILON {
            return None;
        }
        let raw_target_h = (width as f64) * RATIO_16_9;
        let target_h = (((raw_target_h / 8.0).round() as u32) * 8).clamp(8, height);
        if target_h >= height {
            return None;
        }
        let offset_y = (height - target_h) / 2;
        Some(format!("{width}:{target_h}:0:{offset_y}"))
    } else {
        let aspect = (width as f64) / (height as f64);
        if aspect <= RATIO_16_9 + EPSILON {
            return None;
        }
        let raw_target_w = (height as f64) * RATIO_16_9;
        let target_w = (((raw_target_w / 8.0).round() as u32) * 8).clamp(8, width);
        if target_w >= width {
            return None;
        }
        let offset_x = (width - target_w) / 2;
        Some(format!("{target_w}:{height}:{offset_x}:0"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_16_9_matches_redmi_note_11_pro_and_other_resolutions() {
        assert_eq!(
            compute_crop_16_9(1080, 2400),
            Some("1080:1920:0:240".to_string())
        );
        assert_eq!(
            compute_crop_16_9(1440, 3200),
            Some("1440:2560:0:320".to_string())
        );
        assert_eq!(
            compute_crop_16_9(720, 1600),
            Some("720:1280:0:160".to_string())
        );
        assert_eq!(
            compute_crop_16_9(1080, 2340),
            Some("1080:1920:0:210".to_string())
        );
        assert_eq!(compute_crop_16_9(1080, 1920), None);
        assert_eq!(compute_crop_16_9(1080, 1800), None);
        assert_eq!(compute_crop_16_9(0, 2400), None);
        assert_eq!(
            compute_crop_16_9(2400, 1080),
            Some("1920:1080:240:0".to_string())
        );
    }

    #[test]
    fn manual_stop_prevents_relaunch_until_unplug_or_explicit_clear() {
        let settings = Settings {
            auto_mirror_on_connect: true,
            ..Settings::default()
        };
        let mut inner = AppStateInner::new(settings, PathBuf::from("settings.json"));
        let phone = DeviceConnectionState::Connected {
            serial: "TESTUSB001".to_string(),
            name: "Redmi Note 11 Pro".to_string(),
            width: 1080,
            height: 2400,
        };

        assert!(inner.set_device(phone.clone()));
        assert!(inner.should_auto_start("TESTUSB001"));

        // User stops mirroring manually while plugged in
        inner.mark_manual_stop(Some("TESTUSB001".to_string()));
        assert!(!inner.should_auto_start("TESTUSB001"));

        // Re-reporting same connected device does not override manual stop
        assert!(!inner.set_device(phone.clone()));
        assert!(!inner.should_auto_start("TESTUSB001"));

        // Unplugging resets the manual-stop guard
        assert!(inner.set_device(DeviceConnectionState::Disconnected));
        assert!(inner.set_device(phone));
        assert!(inner.should_auto_start("TESTUSB001"));
    }

    #[test]
    fn default_prompts_on_connect_instead_of_auto_starting() {
        let mut inner = AppStateInner::new(Settings::default(), PathBuf::from("settings.json"));
        let phone = DeviceConnectionState::Connected {
            serial: "phone".into(),
            name: "Phone".into(),
            width: 1080,
            height: 2400,
        };
        assert!(inner.set_device(phone.clone()));
        assert!(!inner.should_auto_start("phone"));
        assert!(inner.should_prompt_on_connect("phone"));
        assert!(!inner.set_device(phone.clone()));
        inner.mark_manual_stop(Some("phone".into()));
        assert!(!inner.should_prompt_on_connect("phone"));
        assert!(inner.set_device(DeviceConnectionState::Disconnected));
        assert!(inner.set_device(phone));
        assert!(inner.should_prompt_on_connect("phone"));
    }
}
