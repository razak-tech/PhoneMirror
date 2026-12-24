use crate::state::{DeviceConnectionState, PhoneApp};
use std::collections::{HashMap, HashSet};
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const ADB_HOST_ADDR: &str = "127.0.0.1:5037";
const TRACK_DEVICES_REQ: &[u8] = b"0012host:track-devices";
const DEFAULT_WIDTH: u32 = 1080;
const DEFAULT_HEIGHT: u32 = 2400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawAdbDevice {
    pub serial: String,
    pub state: String,
}

pub struct TrackerHandle {
    stop: Arc<AtomicBool>,
}

impl TrackerHandle {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for TrackerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn hidden_command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Runs `adb.exe` with hidden window and bounded timeout so ADB never hangs the app.
pub fn run_adb_command(
    adb_path: &Path,
    args: &[&str],
    timeout: Duration,
) -> Result<String, String> {
    run_adb_bytes(adb_path, args, timeout).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn run_adb_bytes(adb_path: &Path, args: &[&str], timeout: Duration) -> Result<Vec<u8>, String> {
    let mut child = hidden_command(adb_path)
        .args(args)
        .spawn()
        .map_err(|e| format!("Failed to spawn adb.exe: {e}"))?;
    // Drain both pipes while the command runs. Screenshots exceed the Windows pipe buffer.
    fn drain(mut pipe: impl Read + Send + 'static) -> thread::JoinHandle<std::io::Result<Vec<u8>>> {
        thread::spawn(move || {
            let mut data = Vec::new();
            pipe.read_to_end(&mut data)?;
            Ok(data)
        })
    }
    let stdout = drain(child.stdout.take().unwrap());
    let stderr = drain(child.stderr.take().unwrap());
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let output = if status.success() { stdout } else { stderr }
                    .join()
                    .map_err(|_| "Failed reading ADB output")?
                    .map_err(|e| e.to_string())?;
                if status.success() {
                    return Ok(output);
                }
                return Err(format!(
                    "ADB failed ({status}) {}",
                    String::from_utf8_lossy(&output).trim()
                ));
            }
            Ok(None) if start.elapsed() < timeout => thread::sleep(Duration::from_millis(25)),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(result
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "ADB timed out".into()));
            }
        }
    }
}

/// One orientation byte followed by the unmodified PNG. No temporary file on either device.
pub fn crop_preview(adb: &Path, serial: &str) -> Result<Vec<u8>, String> {
    let orientation = run_adb_command(
        adb,
        &[
            "-s",
            serial,
            "shell",
            "dumpsys display | grep mCurrentOrientation=",
        ],
        Duration::from_secs(4),
    )?;
    let rotation = orientation
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("mCurrentOrientation=")?
                .parse::<u8>()
                .ok()
        })
        .filter(|r| *r <= 3)
        .ok_or("Cannot read screen rotation")?;
    let mut bytes = run_adb_bytes(
        adb,
        &["-s", serial, "exec-out", "screencap", "-p"],
        Duration::from_secs(10),
    )?;
    if !bytes.starts_with(b"\x89PNG") {
        return Err("Cannot capture this screen".into());
    }
    bytes.insert(0, rotation);
    Ok(bytes)
}

pub fn ensure_adb_server(adb_path: &Path) -> Result<(), String> {
    run_adb_command(adb_path, &["start-server"], Duration::from_secs(6)).map(|_| ())
}

pub fn parse_track_devices_payload(payload: &str) -> Vec<RawAdbDevice> {
    payload
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            let mut parts = trimmed.split_whitespace();
            let serial = parts.next()?.to_string();
            let state = parts.next()?.to_string();
            Some(RawAdbDevice { serial, state })
        })
        .collect()
}

fn is_usb_serial(serial: &str) -> bool {
    !serial.contains(':') && !serial.starts_with("emulator-")
}

/// Picks the most relevant connected Android device (prioritizing authorized USB devices).
pub fn select_primary_device(devices: &[RawAdbDevice]) -> Option<RawAdbDevice> {
    // 1. Authorized USB phone
    if let Some(d) = devices
        .iter()
        .find(|d| d.state == "device" && is_usb_serial(&d.serial))
    {
        return Some(d.clone());
    }
    // 2. Any authorized device
    if let Some(d) = devices.iter().find(|d| d.state == "device") {
        return Some(d.clone());
    }
    // 3. Unauthorized USB phone (needs "Allow USB Debugging")
    if let Some(d) = devices
        .iter()
        .find(|d| d.state == "unauthorized" && is_usb_serial(&d.serial))
    {
        return Some(d.clone());
    }
    // 4. Any unauthorized device
    devices.iter().find(|d| d.state == "unauthorized").cloned()
}

pub fn parse_wm_size(output: &str) -> Option<(u32, u32)> {
    let mut fallback: Option<(u32, u32)> = None;
    for line in output.lines() {
        let trimmed = line.trim();
        let dims_part = if let Some(rest) = trimmed.strip_prefix("Physical size:") {
            Some((true, rest.trim()))
        } else if let Some(rest) = trimmed.strip_prefix("Override size:") {
            Some((false, rest.trim()))
        } else if trimmed.contains('x') {
            Some((false, trimmed))
        } else {
            None
        };

        if let Some((is_physical, raw)) = dims_part {
            if let Some((w_str, h_str)) = raw.split_once('x') {
                if let (Ok(w), Ok(h)) = (w_str.trim().parse::<u32>(), h_str.trim().parse::<u32>()) {
                    if w > 0 && h > 0 {
                        if is_physical {
                            return Some((w, h));
                        }
                        if fallback.is_none() {
                            fallback = Some((w, h));
                        }
                    }
                }
            }
        }
    }
    fallback
}

pub fn query_device_info(adb_path: &Path, serial: &str) -> (String, u32, u32) {
    let market = run_adb_command(
        adb_path,
        &["-s", serial, "shell", "getprop", "ro.product.marketname"],
        Duration::from_secs(3),
    )
    .ok()
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty());

    let name = match market {
        Some(m) => m,
        None => run_adb_command(
            adb_path,
            &["-s", serial, "shell", "getprop", "ro.product.model"],
            Duration::from_secs(3),
        )
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| serial.to_string()),
    };

    let (width, height) = run_adb_command(
        adb_path,
        &["-s", serial, "shell", "wm", "size"],
        Duration::from_secs(3),
    )
    .ok()
    .and_then(|out| parse_wm_size(&out))
    .unwrap_or((DEFAULT_WIDTH, DEFAULT_HEIGHT));

    (name, width, height)
}

/// Parses `cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER`
/// returning unique `(package_name, component_name)` pairs.
pub fn parse_query_activities(output: &str) -> Vec<(String, String)> {
    let mut seen = HashSet::new();
    let mut results = Vec::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("Activity #")
            || trimmed.starts_with("priority=")
            || trimmed.contains("activities found")
            || trimmed.contains(' ')
        {
            continue;
        }
        if let Some((pkg, activity)) = trimmed.split_once('/') {
            let pkg = pkg.trim();
            let activity = activity.trim();
            if !pkg.is_empty()
                && !activity.is_empty()
                && pkg.contains('.')
                && seen.insert(pkg.to_string())
            {
                results.push((pkg.to_string(), format!("{pkg}/{activity}")));
            }
        }
    }

    results
}

fn parse_third_party_packages(output: &str) -> HashSet<String> {
    output
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            let pkg = trimmed.strip_prefix("package:").unwrap_or(trimmed).trim();
            if pkg.is_empty() {
                None
            } else {
                Some(pkg.to_string())
            }
        })
        .collect()
}

fn known_app_meta(package: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match package {
        "ver3.ycntivi.off" => Some(("Yacine TV", "Y", "#16a34a")),
        "com.ytv.pronew" => Some(("YTV Player", "YP", "#15803d")),
        "app.BestVideoPlayerr.com" => Some(("Best Player", "BP", "#059669")),
        "com.google.android.youtube" => Some(("YouTube", "YT", "#dc2626")),
        "com.android.chrome" => Some(("Chrome", "C", "#2563eb")),
        "com.brave.browser" => Some(("Brave", "B", "#ea580c")),
        "com.whatsapp" => Some(("WhatsApp", "W", "#15803d")),
        "org.telegram.messenger" | "org.telegram.messenger.web" => {
            Some(("Telegram", "T", "#0284c7"))
        }
        "com.spotify.music" => Some(("Spotify", "S", "#16a34a")),
        "com.miui.gallery" => Some(("Gallery", "G", "#7c3aed")),
        "com.google.android.apps.photos" => Some(("Photos", "P", "#2563eb")),
        "com.android.settings" => Some(("Settings", "ST", "#475569")),
        "com.mi.android.globalFileexplorer" | "com.google.android.documentsui" => {
            Some(("Files", "F", "#ca8a04"))
        }
        "com.android.camera" => Some(("Camera", "CM", "#334155")),
        "com.android.vending" => Some(("Play Store", "PS", "#0284c7")),
        "com.google.android.gm" => Some(("Gmail", "GM", "#dc2626")),
        "com.google.android.apps.maps" => Some(("Maps", "M", "#16a34a")),
        "com.google.android.apps.messaging" => Some(("Messages", "MS", "#2563eb")),
        "com.google.android.dialer" => Some(("Phone", "PH", "#16a34a")),
        "com.google.android.calendar" => Some(("Calendar", "CL", "#2563eb")),
        "com.instagram.android" => Some(("Instagram", "IG", "#db2777")),
        "com.twitter.android" => Some(("X", "X", "#334155")),
        "com.snapchat.android" => Some(("Snapchat", "SC", "#ca8a04")),
        "com.openai.chatgpt" => Some(("ChatGPT", "AI", "#0d9488")),
        "com.anthropic.claude" => Some(("Claude", "CL", "#d97706")),
        "com.github.android" => Some(("GitHub", "GH", "#334155")),
        "com.linkedin.android" => Some(("LinkedIn", "IN", "#0284c7")),
        "com.pinterest" => Some(("Pinterest", "PI", "#dc2626")),
        "com.shazam.android" => Some(("Shazam", "SH", "#2563eb")),
        "com.revolut.revolut" => Some(("Revolut", "R", "#334155")),
        "com.mobilefootie.wc2010" => Some(("FotMob", "FM", "#16a34a")),
        "com.microsoft.office.outlook" => Some(("Outlook", "OL", "#0284c7")),
        "com.snaptube.premium" => Some(("SnapTube", "SN", "#dc2626")),
        "com.ticktick.task" => Some(("TickTick", "TT", "#2563eb")),
        "org.localsend.localsend_app" => Some(("LocalSend", "LS", "#0d9488")),
        "com.miui.notes" => Some(("Notes", "N", "#ca8a04")),
        "com.miui.calculator" => Some(("Calculator", "CA", "#475569")),
        "com.miui.weather2" => Some(("Weather", "WE", "#0284c7")),
        "com.google.android.apps.bard" => Some(("Gemini", "GE", "#2563eb")),
        _ => None,
    }
}

fn humanize_package_label(package: &str) -> String {
    const GENERIC: [&str; 13] = [
        "com", "org", "net", "io", "app", "android", "google", "apps", "mobile", "client",
        "release", "lite", "global",
    ];
    let parts: Vec<&str> = package.split('.').filter(|s| !s.is_empty()).collect();
    let candidate = parts
        .iter()
        .rev()
        .find(|seg| {
            let lower = seg.to_ascii_lowercase();
            !GENERIC.contains(&lower.as_str()) && lower.len() > 1
        })
        .or_else(|| parts.last())
        .copied()
        .unwrap_or(package);

    let cleaned = candidate.replace(['_', '-'], " ");
    cleaned
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn compute_initials(label: &str) -> String {
    let words: Vec<&str> = label.split_whitespace().collect();
    if words.len() >= 2 {
        let a = words[0].chars().next().unwrap_or('A');
        let b = words[1].chars().next().unwrap_or(' ');
        format!("{}{}", a.to_uppercase(), b.to_uppercase())
    } else {
        let chars: Vec<char> = label
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(2)
            .collect();
        if chars.is_empty() {
            "AP".to_string()
        } else {
            chars.into_iter().collect::<String>().to_uppercase()
        }
    }
}

fn deterministic_badge_color(package: &str) -> &'static str {
    const PALETTE: [&str; 10] = [
        "#16a34a", "#059669", "#0284c7", "#2563eb", "#7c3aed", "#db2777", "#dc2626", "#ea580c",
        "#ca8a04", "#475569",
    ];
    let hash = package.bytes().fold(5381u32, |acc, b| {
        acc.wrapping_mul(33).wrapping_add(b as u32)
    });
    PALETTE[(hash as usize) % PALETTE.len()]
}

pub fn build_phone_app(package: &str, component: Option<String>) -> PhoneApp {
    if let Some((label, initials, color)) = known_app_meta(package) {
        PhoneApp {
            package_name: package.to_string(),
            label: label.to_string(),
            accent_color: color.to_string(),
            initials: initials.to_string(),
            component,
        }
    } else {
        let label = humanize_package_label(package);
        let initials = compute_initials(&label);
        let color = deterministic_badge_color(package).to_string();
        PhoneApp {
            package_name: package.to_string(),
            label,
            accent_color: color,
            initials,
            component,
        }
    }
}

/// Lists launcher-capable installed apps on the connected phone over ADB.
pub fn list_installed_apps(adb_path: &Path, serial: &str) -> Vec<PhoneApp> {
    let activities_out = run_adb_command(
        adb_path,
        &[
            "-s",
            serial,
            "shell",
            "cmd",
            "package",
            "query-activities",
            "--brief",
            "-a",
            "android.intent.action.MAIN",
            "-c",
            "android.intent.category.LAUNCHER",
        ],
        Duration::from_secs(5),
    )
    .unwrap_or_default();

    let third_party = run_adb_command(
        adb_path,
        &["-s", serial, "shell", "pm", "list", "packages", "-3"],
        Duration::from_secs(4),
    )
    .map(|out| parse_third_party_packages(&out))
    .unwrap_or_default();

    let mut pairs = parse_query_activities(&activities_out);
    if pairs.is_empty() && !third_party.is_empty() {
        pairs = third_party
            .iter()
            .map(|pkg| (pkg.clone(), String::new()))
            .collect();
    }

    let mut apps: Vec<PhoneApp> = pairs
        .into_iter()
        .map(|(pkg, comp)| {
            let component = if comp.is_empty() { None } else { Some(comp) };
            build_phone_app(&pkg, component)
        })
        .collect();

    // Sort: curated popular apps first, then user-installed 3rd-party apps, then alphabetically
    apps.sort_by(|a, b| {
        let rank = |p: &PhoneApp| -> u8 {
            if known_app_meta(&p.package_name).is_some() {
                0
            } else if third_party.contains(&p.package_name) {
                1
            } else {
                2
            }
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });

    apps
}

/// Picks up to 5 sensible default pinned apps from the connected phone's real installed apps
/// on first launch when `settings.pinned_packages` is still empty.
pub fn select_default_pinned_packages(installed: &[PhoneApp]) -> Vec<String> {
    const PREFERRED: [&str; 12] = [
        "ver3.ycntivi.off",
        "com.google.android.youtube",
        "com.android.chrome",
        "com.brave.browser",
        "com.whatsapp",
        "com.miui.gallery",
        "com.google.android.apps.photos",
        "org.telegram.messenger",
        "com.spotify.music",
        "com.mi.android.globalFileexplorer",
        "com.android.settings",
        "com.openai.chatgpt",
    ];

    let installed_map: HashMap<&str, &PhoneApp> = installed
        .iter()
        .map(|a| (a.package_name.as_str(), a))
        .collect();

    let mut picked: Vec<String> = Vec::new();
    for pkg in PREFERRED {
        if installed_map.contains_key(pkg) {
            picked.push(pkg.to_string());
            if picked.len() >= 5 {
                return picked;
            }
        }
    }

    for app in installed {
        if !picked.contains(&app.package_name) {
            picked.push(app.package_name.clone());
            if picked.len() >= 5 {
                break;
            }
        }
    }

    picked
}

/// Launches an installed Android app directly on the connected phone via ADB.
pub fn launch_phone_app(
    adb_path: &Path,
    serial: &str,
    package_name: &str,
    component: Option<&str>,
) -> Result<(), String> {
    if let Some(comp) = component {
        if !comp.is_empty() {
            let res = run_adb_command(
                adb_path,
                &[
                    "-s",
                    serial,
                    "shell",
                    "am",
                    "start",
                    "-n",
                    comp,
                    "--activity-brought-to-front",
                ],
                Duration::from_secs(4),
            );
            if res.is_ok() {
                return Ok(());
            }
        }
    }

    run_adb_command(
        adb_path,
        &[
            "-s",
            serial,
            "shell",
            "monkey",
            "-p",
            package_name,
            "-c",
            "android.intent.category.LAUNCHER",
            "1",
        ],
        Duration::from_secs(5),
    )
    .map(|_| ())
}

fn read_exact_or_stop(
    stream: &mut TcpStream,
    buf: &mut [u8],
    stop: &AtomicBool,
) -> std::io::Result<bool> {
    let mut offset = 0;
    while offset < buf.len() {
        if stop.load(Ordering::Relaxed) {
            return Ok(false);
        }
        match stream.read(&mut buf[offset..]) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    ErrorKind::UnexpectedEof,
                    "ADB daemon closed track-devices stream",
                ));
            }
            Ok(n) => offset += n,
            Err(e) if e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::TimedOut => {
                continue;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

/// Starts a background thread tracking USB devices over ADB TCP (`127.0.0.1:5037`)
/// using the exact binary `0012host:track-devices` protocol.
pub fn spawn_adb_tracker<F>(adb_path: PathBuf, mut on_update: F) -> TrackerHandle
where
    F: FnMut(DeviceConnectionState) + Send + 'static,
{
    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop);

    let _ = thread::Builder::new()
        .name("adb-tracker".to_string())
        .spawn(move || {
            let addr: SocketAddr = ADB_HOST_ADDR.parse().expect("valid ADB loopback socket");
            let mut backoff_ms: u64 = 500;
            let mut last_raw: Option<RawAdbDevice> = None;
            let mut ever_emitted = false;

            while !stop_clone.load(Ordering::Relaxed) {
                let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_secs(2)) {
                    Ok(s) => s,
                    Err(_) => {
                        let _ = ensure_adb_server(&adb_path);
                        sleep_interruptible(Duration::from_millis(backoff_ms), &stop_clone);
                        backoff_ms = (backoff_ms * 2).min(3000);
                        continue;
                    }
                };

                let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                if stream.write_all(TRACK_DEVICES_REQ).is_err() {
                    sleep_interruptible(Duration::from_millis(backoff_ms), &stop_clone);
                    backoff_ms = (backoff_ms * 2).min(3000);
                    continue;
                }

                let _ = stream.set_read_timeout(Some(Duration::from_millis(750)));
                let mut status_buf = [0u8; 4];
                match read_exact_or_stop(&mut stream, &mut status_buf, &stop_clone) {
                    Ok(true) if &status_buf == b"OKAY" => {
                        backoff_ms = 500;
                    }
                    Ok(false) => break,
                    _ => {
                        sleep_interruptible(Duration::from_millis(backoff_ms), &stop_clone);
                        backoff_ms = (backoff_ms * 2).min(3000);
                        continue;
                    }
                }

                // Stream 4-hex-digit binary frames continuously until disconnect or shutdown
                loop {
                    if stop_clone.load(Ordering::Relaxed) {
                        break;
                    }

                    let mut len_buf = [0u8; 4];
                    match read_exact_or_stop(&mut stream, &mut len_buf, &stop_clone) {
                        Ok(true) => {}
                        Ok(false) => break,
                        Err(_) => {
                            // ADB server restarted or died; report disconnected and reconnect
                            if last_raw.is_some() {
                                last_raw = None;
                                ever_emitted = true;
                                on_update(DeviceConnectionState::Disconnected);
                            }
                            break;
                        }
                    }

                    let len_str = String::from_utf8_lossy(&len_buf);
                    let payload_len = match usize::from_str_radix(len_str.trim(), 16) {
                        Ok(n) => n,
                        Err(_) => break,
                    };

                    let payload = if payload_len == 0 {
                        String::new()
                    } else {
                        let mut data = vec![0u8; payload_len];
                        match read_exact_or_stop(&mut stream, &mut data, &stop_clone) {
                            Ok(true) => String::from_utf8_lossy(&data).to_string(),
                            Ok(false) => break,
                            Err(_) => break,
                        }
                    };

                    let devices = parse_track_devices_payload(&payload);
                    let primary = select_primary_device(&devices);

                    if ever_emitted && primary == last_raw {
                        continue;
                    }
                    ever_emitted = true;
                    last_raw = primary.clone();

                    let update = match primary {
                        Some(dev) if dev.state == "device" => {
                            let (name, width, height) = query_device_info(&adb_path, &dev.serial);
                            DeviceConnectionState::Connected {
                                serial: dev.serial,
                                name,
                                width,
                                height,
                            }
                        }
                        Some(dev) if dev.state == "unauthorized" => {
                            DeviceConnectionState::Unauthorized { serial: dev.serial }
                        }
                        _ => DeviceConnectionState::Disconnected,
                    };

                    on_update(update);
                }

                if !stop_clone.load(Ordering::Relaxed) {
                    sleep_interruptible(Duration::from_millis(backoff_ms), &stop_clone);
                    backoff_ms = (backoff_ms * 2).min(3000);
                }
            }
        });

    TrackerHandle { stop }
}

fn sleep_interruptible(duration: Duration, stop: &AtomicBool) {
    let start = Instant::now();
    while start.elapsed() < duration {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_track_devices_payload_and_prioritizes_authorized_usb() {
        let payload = "192.168.1.4:5555\tdevice\nTESTUSB001\tdevice\nemulator-5554\tdevice\n";
        let devices = parse_track_devices_payload(payload);
        assert_eq!(devices.len(), 3);
        let chosen = select_primary_device(&devices).unwrap();
        assert_eq!(chosen.serial, "TESTUSB001");
        assert_eq!(chosen.state, "device");

        let unauth_only = parse_track_devices_payload("TESTUSB001\tunauthorized\n");
        let chosen_u = select_primary_device(&unauth_only).unwrap();
        assert_eq!(chosen_u.state, "unauthorized");

        assert!(select_primary_device(&parse_track_devices_payload("")).is_none());
    }

    #[test]
    fn parses_wm_size_output() {
        assert_eq!(
            parse_wm_size("Physical size: 1080x2400\r\n"),
            Some((1080, 2400))
        );
        assert_eq!(
            parse_wm_size("Physical size: 1440x3200\nOverride size: 1080x2400\n"),
            Some((1440, 3200))
        );
        assert_eq!(parse_wm_size("invalid"), None);
    }

    #[test]
    fn parses_query_activities_brief_output() {
        let sample = "\
129 activities found:
  Activity #0:
    priority=0 preferredOrder=0 match=0x108000 specificIndex=-1 isDefault=true
    com.android.chrome/com.google.android.apps.chrome.Main
  Activity #1:
    priority=0 preferredOrder=0 match=0x108000 specificIndex=-1 isDefault=true
    com.google.android.youtube/.app.honeycomb.Shell$HomeActivity
  Activity #2:
    priority=0 preferredOrder=0 match=0x108000 specificIndex=-1 isDefault=true
    com.android.chrome/com.google.android.apps.chrome.Secondary
";
        let parsed = parse_query_activities(sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed[0],
            (
                "com.android.chrome".to_string(),
                "com.android.chrome/com.google.android.apps.chrome.Main".to_string()
            )
        );
        assert_eq!(
            parsed[1],
            (
                "com.google.android.youtube".to_string(),
                "com.google.android.youtube/.app.honeycomb.Shell$HomeActivity".to_string()
            )
        );
    }

    #[test]
    fn humanizes_and_maps_phone_apps_cleanly() {
        let yacine = build_phone_app("ver3.ycntivi.off", None);
        assert_eq!(yacine.label, "Yacine TV");
        assert_eq!(yacine.initials, "Y");

        let custom = build_phone_app("com.shazam.android", None);
        assert_eq!(custom.label, "Shazam");

        let unknown = build_phone_app("de.flixbus.app", None);
        assert_eq!(unknown.label, "Flixbus");
        assert_eq!(unknown.initials, "FL");
    }

    #[test]
    #[ignore = "Captures a frame from a connected phone for manual integration testing"]
    fn live_crop_preview() {
        let tools = crate::tools::resolve_tools(None).unwrap();
        let serial = std::env::var("PHONE_TEST_SERIAL").unwrap();
        let frame = crop_preview(&tools.adb, &serial).unwrap();
        let width = u32::from_be_bytes(frame[17..21].try_into().unwrap());
        let height = u32::from_be_bytes(frame[21..25].try_into().unwrap());
        let (_, w, h) = query_device_info(&tools.adb, &serial);
        assert_eq!(
            (width, height),
            if frame[0] & 1 == 0 { (w, h) } else { (h, w) }
        );
    }

    #[test]
    fn live_adb_tcp_and_redmi_queries_work_when_connected() {
        let tools = crate::tools::resolve_tools(None).expect("bundled tools must exist");
        let _ = ensure_adb_server(&tools.adb);

        let addr: SocketAddr = ADB_HOST_ADDR.parse().unwrap();
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
            .expect("adb daemon should listen on 127.0.0.1:5037");
        stream.write_all(TRACK_DEVICES_REQ).unwrap();
        let mut status = [0u8; 4];
        stream.read_exact(&mut status).unwrap();
        assert_eq!(&status, b"OKAY");

        let mut len_buf = [0u8; 4];
        stream.read_exact(&mut len_buf).unwrap();
        let len = usize::from_str_radix(std::str::from_utf8(&len_buf).unwrap(), 16).unwrap();
        let mut payload = vec![0u8; len];
        if len > 0 {
            stream.read_exact(&mut payload).unwrap();
        }
        let devices = parse_track_devices_payload(&String::from_utf8_lossy(&payload));
        if let Some(dev) = select_primary_device(&devices) {
            if dev.state == "device" {
                let (name, w, h) = query_device_info(&tools.adb, &dev.serial);
                assert!(!name.is_empty(), "device name should not be empty");
                assert!(w > 0 && h > 0, "device resolution should be positive");
                let apps = list_installed_apps(&tools.adb, &dev.serial);
                assert!(!apps.is_empty(), "should discover launcher apps on phone");
                let defaults = select_default_pinned_packages(&apps);
                assert!(!defaults.is_empty(), "should select default dock apps");
                println!(
                    "Live ADB verified: {} ({}) {}x{}, {} launcher apps, default dock: {:?}",
                    name,
                    dev.serial,
                    w,
                    h,
                    apps.len(),
                    defaults
                );
            }
        }
    }
}
