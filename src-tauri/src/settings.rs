use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const VALID_ACCENT_THEMES: [&str; 6] = ["orange", "blue", "violet", "pink", "green", "teal"];
pub const SETTINGS_FILE_NAME: &str = "settings.json";

/// Edges in ten-thousandths of the display in its natural orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CropRect {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl CropRect {
    pub fn geometry(self, width: u32, height: u32) -> Option<String> {
        if self.right > 10000
            || self.bottom > 10000
            || self.left >= self.right
            || self.top >= self.bottom
        {
            return None;
        }
        let pixel = |v: u32, size: u32| ((v as u64 * size as u64 + 5000) / 10000) as u32 & !1;
        let x = pixel(self.left, width);
        let y = pixel(self.top, height);
        let w = pixel(self.right, width) - x;
        let h = pixel(self.bottom, height) - y;
        if w < 64 || h < 64 || (w == width && h == height) {
            return None;
        }
        Some(format!("{w}:{h}:{x}:{y}"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    #[serde(alias = "crop16By9")]
    pub crop_enabled: bool,
    pub show_crop_button: bool,
    pub quick_crop: bool,
    pub custom_crop: Option<CropRect>,
    pub accent_theme: String,
    pub app_shortcuts: bool,
    pub pinned_packages: Vec<String>,
    #[serde(rename = "startMaximized")]
    pub fullscreen: bool,
    pub turn_screen_off: bool,
    pub stay_awake: bool,
    pub enable_audio: bool,
    pub volume: u8,
    pub reverse_volume_wheel: bool,
    pub video_mbps: u8,
    pub auto_mirror_on_connect: bool,
    pub start_with_windows: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "graphite".into(),
            crop_enabled: false,
            show_crop_button: false,
            quick_crop: false,
            custom_crop: None,
            accent_theme: "orange".to_string(),
            app_shortcuts: false,
            pinned_packages: Vec::new(),
            fullscreen: false,
            turn_screen_off: false,
            stay_awake: true,
            enable_audio: true,
            volume: 100,
            reverse_volume_wheel: false,
            video_mbps: 24,
            auto_mirror_on_connect: false,
            start_with_windows: false,
        }
    }
}

impl Settings {
    pub fn canvas(&self) -> &'static str {
        match self.theme.as_str() {
            "midnight" => "#0b1324",
            "forest" => "#0c1916",
            "plum" => "#190f20",
            "mocha" => "#1c1411",
            _ => "#101012",
        }
    }

    pub fn normalized(mut self) -> Self {
        if self.canvas() == "#101012" {
            self.theme = "graphite".into();
        }
        self.accent_theme = match self.accent_theme.as_str() {
            "amber" => "orange".to_string(),
            "cyan" => "blue".to_string(),
            "rose" => "pink".to_string(),
            "emerald" => "teal".to_string(),
            valid if VALID_ACCENT_THEMES.contains(&valid) => valid.to_string(),
            _ => "orange".to_string(),
        };
        self.volume = self.volume.min(100);
        self.quick_crop &= self.show_crop_button;
        if !matches!(self.video_mbps, 8 | 24 | 40) {
            self.video_mbps = Self::default().video_mbps;
        }

        let mut seen = Vec::with_capacity(self.pinned_packages.len());
        self.pinned_packages.retain(|pkg| {
            let trimmed = pkg.trim();
            if trimmed.is_empty() || seen.iter().any(|p: &String| p == trimmed) {
                false
            } else {
                seen.push(trimmed.to_string());
                true
            }
        });
        self
    }

    /// Returns true only if a flag passed to scrcpy.exe changed and requires a live stream restart.
    /// Audio volume and mute are controlled instantaneously via Windows WASAPI without restarting scrcpy.
    pub fn requires_scrcpy_restart(&self, other: &Self) -> bool {
        self.theme != other.theme
            || self.video_mbps != other.video_mbps
            || self.quick_crop != other.quick_crop
            || self.crop_enabled != other.crop_enabled
            || (self.crop_enabled && self.custom_crop != other.custom_crop)
            || self.stay_awake != other.stay_awake
    }
}

pub fn resolve_settings_path(config_dir: Option<&Path>, exe_dir: Option<&Path>) -> PathBuf {
    if let Some(dir) = exe_dir {
        let portable = dir.join(SETTINGS_FILE_NAME);
        if portable.is_file() {
            return portable;
        }
    }

    if let Some(cfg) = config_dir {
        return cfg.join(SETTINGS_FILE_NAME);
    }

    if let Some(dir) = exe_dir {
        return dir.join(SETTINGS_FILE_NAME);
    }

    PathBuf::from(SETTINGS_FILE_NAME)
}

pub fn load_settings(path: &Path) -> Settings {
    match fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str::<Settings>(&raw)
            .map(Settings::normalized)
            .unwrap_or_default(),
        Err(_) => Settings::default(),
    }
}

pub fn save_settings(path: &Path, settings: &Settings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "Failed to create settings directory {}: {e}",
                    parent.display()
                )
            })?;
        }
    }
    let clean = settings.clone().normalized();
    let json = serde_json::to_string_pretty(&clean)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;
    fs::write(path, json)
        .map_err(|e| format!("Failed to write settings to {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("phonemirror_{prefix}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_match_spec() {
        let s = Settings::default();
        assert!(!s.crop_enabled);
        assert_eq!(s.accent_theme, "orange");
        assert!(!s.app_shortcuts);
        assert!(s.pinned_packages.is_empty());
        assert!(!s.fullscreen);
        assert!(!s.turn_screen_off);
        assert!(s.stay_awake);
        assert!(s.enable_audio);
        assert_eq!(s.volume, 100);
        assert!(!s.auto_mirror_on_connect);
        assert!(!s.start_with_windows);
    }

    #[test]
    fn legacy_auto_open_on_connect_upgrades_to_prompt_first_default() {
        let legacy = r#"{"autoOpenOnConnect":true,"volume":49}"#;
        let parsed = serde_json::from_str::<Settings>(legacy)
            .unwrap()
            .normalized();
        assert!(!parsed.auto_mirror_on_connect);
        assert_eq!(parsed.volume, 49);
        assert_eq!(parsed.video_mbps, 24);
    }

    #[test]
    fn video_quality_changes_restart_the_stream() {
        let default = Settings::default();
        for rate in [8, 24, 40, 0] {
            let settings = Settings {
                video_mbps: rate,
                ..default.clone()
            }
            .normalized();
            assert_eq!(settings.video_mbps, if rate == 0 { 24 } else { rate });
            assert_eq!(
                default.requires_scrcpy_restart(&settings),
                matches!(rate, 8 | 40)
            );
        }
    }

    #[test]
    fn json_uses_camel_case_keys_and_round_trips() {
        let s = Settings {
            crop_enabled: true,
            app_shortcuts: true,
            accent_theme: "blue".into(),
            turn_screen_off: true,
            volume: 65,
            pinned_packages: vec![
                "com.google.android.youtube".into(),
                "com.android.chrome".into(),
            ],
            ..Settings::default()
        };

        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains("\"cropEnabled\":true"), "json was: {json}");
        assert!(
            json.contains("\"accentTheme\":\"blue\""),
            "json was: {json}"
        );
        assert!(json.contains("\"volume\":65"), "json was: {json}");
        assert!(json.contains("\"appShortcuts\":true"), "json was: {json}");

        let parsed: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, s);
    }

    #[test]
    fn invalid_accent_volume_and_duplicate_pins_are_normalized() {
        let raw = r#"{"accentTheme":"neon-purple","volume":220,"pinnedPackages":["a","b","a",""]}"#;
        let parsed = serde_json::from_str::<Settings>(raw).unwrap().normalized();
        assert_eq!(parsed.accent_theme, "orange");
        assert_eq!(parsed.volume, 100);
        assert_eq!(parsed.pinned_packages, vec!["a", "b"]);

        let legacy = serde_json::from_str::<Settings>(r#"{"accentTheme":"rose"}"#)
            .unwrap()
            .normalized();
        assert_eq!(legacy.accent_theme, "pink");
    }

    #[test]
    fn portable_override_takes_precedence_over_config_dir() {
        let cfg = unique_temp_dir("cfg");
        let exe = unique_temp_dir("exe");

        assert_eq!(
            resolve_settings_path(Some(&cfg), Some(&exe)),
            cfg.join(SETTINGS_FILE_NAME)
        );

        let portable_path = exe.join(SETTINGS_FILE_NAME);
        fs::write(&portable_path, "{}").unwrap();
        assert_eq!(resolve_settings_path(Some(&cfg), Some(&exe)), portable_path);

        let _ = fs::remove_dir_all(&cfg);
        let _ = fs::remove_dir_all(&exe);
    }

    #[test]
    fn crop_is_bounded_and_legacy_shortcuts_are_opt_in() {
        let old: Settings =
            serde_json::from_str(r#"{"showAppDock":true,"crop16By9":true}"#).unwrap();
        assert!(!old.app_shortcuts);
        assert!(old.crop_enabled);
        let rect = CropRect {
            left: 0,
            top: 1000,
            right: 10000,
            bottom: 9000,
        };
        assert_eq!(
            rect.geometry(1080, 2400).as_deref(),
            Some("1080:1920:0:240")
        );
        assert_eq!(
            CropRect {
                right: 10001,
                ..rect
            }
            .geometry(1080, 2400),
            None
        );
        assert_eq!(
            CropRect {
                bottom: 1001,
                ..rect
            }
            .geometry(1080, 2400),
            None
        );
        let mut edited = old.clone();
        edited.custom_crop = Some(rect);
        assert!(old.requires_scrcpy_restart(&edited));
    }

    #[test]
    fn disk_save_and_load_round_trip() {
        let dir = unique_temp_dir("io");
        let path = dir.join("nested").join(SETTINGS_FILE_NAME);

        let s = Settings {
            crop_enabled: true,
            accent_theme: "violet".into(),
            volume: 42,
            enable_audio: false,
            ..Settings::default()
        };

        save_settings(&path, &s).unwrap();
        let loaded = load_settings(&path);
        assert_eq!(loaded, s);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restart_detection_distinguishes_stream_and_instant_controls() {
        let base = Settings::default();

        let mut instant = base.clone();
        instant.accent_theme = "pink".to_string();
        instant.app_shortcuts = true;
        instant.volume = 45;
        instant.enable_audio = false;
        instant.start_with_windows = true;
        assert!(!base.requires_scrcpy_restart(&instant));

        let mut crop_changed = base.clone();
        crop_changed.crop_enabled = true;
        assert!(base.requires_scrcpy_restart(&crop_changed));

        let old: Settings = serde_json::from_str(r#"{"fullscreen":true}"#).unwrap();
        assert!(!old.fullscreen);
        let mut quick = base.clone();
        quick.show_crop_button = true;
        quick.quick_crop = true;
        assert!(base.requires_scrcpy_restart(&quick));
        let mut screen_off = base.clone();
        screen_off.turn_screen_off = true;
        assert!(!base.requires_scrcpy_restart(&screen_off));
    }
}
