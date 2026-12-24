# Product Requirements Document (PRD): PhoneMirror

- **Version:** 1.1
- **Date:** 2026-12-22
- **Platform:** Windows 10 / 11 (x64)
- **UI Language:** English

---

## 1. Overview & Problem Statement

Mirroring an Android phone to a Windows PC over USB (for example, to watch full-screen video or live football matches on a larger monitor) currently requires manual CLI steps every session: running `adb`, launching `scrcpy` with the right flags, switching between uncropped full-screen and `16:9` cropped framing to eliminate black sidebars on `20:9` phones, toggling the phone's physical screen off, and fixing `scrcpy 5.1`'s fullscreen window quirk.

**PhoneMirror** solves this with a fast, self-contained Windows desktop utility in a pure **AMOLED Black + Green** aesthetic (with customizable accent color in Settings):
1. When opened without a phone connected, it stays as a **small compact window** waiting for USB.
2. When a phone connects over USB (or when you open PhoneMirror while already plugged in), it **automatically detects the phone and opens in Fullscreen** displaying the unobstructed phone screen, a slim collapsible right-hand shortcut sidebar, and an optional bottom **App Shortcuts Dock** with a **More Apps** launcher.
3. Adjust **Full Screen vs. Crop 16:9**, **Accent Theme Color**, **App Shortcuts Dock**, **Turn Phone Screen Off**, **Open in Fullscreen**, **Keep Phone Awake**, **Phone Audio**, and **Start with Windows** from a clean slide-over Settings drawer, with immediate live apply.

---

## 2. Goals & Non-Goals

### Goals
- **Zero-friction USB plug-and-play:** Instant automatic detection of USB Android devices via ADB's event protocol (`host:track-devices`) with near-zero CPU usage.
- **Small when unplugged, Fullscreen when connected:** Starts as a compact minimal window when no phone is attached; automatically expands to fullscreen with the phone mirror and slim right shortcut bar once authorized.
- **Pure AMOLED design & customizable accent:** True `#000000` AMOLED dark surface with Emerald Green (`#22c55e`) default accent, switchable from Settings (Green, Mint, Cyan, Blue, Amber, Rose).
- **Optional App Shortcuts Dock + More Apps:** A sleek bottom bar beneath the phone screen listing pinned installed phone apps (clickable to launch directly on the phone over ADB) plus a circular `(...)` More Apps searchable launcher; can be toggled off completely in Settings so the screen expands taller.
- **Native 60 fps mirror performance:** Runs `scrcpy.exe` (`--window-borderless`) positioned accurately via Win32 `SetWindowPos` inside the rounded AMOLED viewport (or full edge-to-edge monitor in pure fullscreen), preserving native Direct3D11 smoothness, accurate touch/mouse input, and audio sync without risky `SetParent` reparenting.
- **Instant setting changes:** Switching between `Full Screen` and `Crop 16:9` (or toggling screen-off/audio/fullscreen) saves immediately and refreshes the live mirror automatically (~1 s).
- **Self-contained & portable:** Lightweight **Tauri v2 (Rust + React/TypeScript/Tailwind)** Windows desktop app bundled with a clean local `src-tauri/resources/scrcpy/` folder (`adb 37.0.4` and `scrcpy 5.1`), shipped as both a ready-to-run **Portable `.exe`** and a **Windows Installer (NSIS)** via `pnpm` + `Cargo`.

### Non-Goals
- No forced auto-launching of any specific Android app on connect (mirrors whatever is currently open on the phone; apps are launched only when the user clicks them in the optional App Shortcuts Dock).
- No risky Win32 `SetParent` reparenting of `scrcpy`'s SDL3 window inside WebView2.
- No Wi-Fi / wireless ADB pairing wizard in v1 (USB cable focus).
- No multi-device simultaneous mirroring grid (handles the connected USB phone cleanly).
- No Arabic UI localization in v1 (English UI only).

---

## 3. Target Environment & Verified Hardware

| Component | Verified Details |
|---|---|
| Host OS | Windows x64 (Primary display `1920x1080` @ 125% DPI, Secondary `1280x720`) |
| Reference Phone | Xiaomi Redmi Note 11 Pro (`2201116TG` / `viva_global`), Android 13 / HyperOS 1.0, non-rooted |
| Physical Phone Resolution | `1080x2400` (`20:9` natural portrait) |
| Bundled Tools | `adb.exe` (`37.0.4-17106620`), `scrcpy.exe` (`5.1`, SDL `3.4.22`) |
| Device Compatibility | Works with any ADB-authorized Android phone over USB (no hardcoded serial) |

---

## 4. Core User Flows

### Flow 1: Open App Without Phone Connected
1. User launches `PhoneMirror.exe` with no USB phone attached.
2. App opens in a **small compact AMOLED window** (~`360x300` px) showing *"Connect Your Phone"* and a quick **Settings** button to pre-configure framing, theme color, or dock preferences.

### Flow 2: Plug in Phone While App Is Running (Small Window or Tray)
1. `PhoneMirror.exe` is running (small window or hidden in the System Tray).
2. User connects the phone via USB cable.
3. ADB tracker receives an immediate `host:track-devices` event over `127.0.0.1:5037`.
4. **If device state is `device` (authorized & online):**
   - App queries device display name (`ro.product.marketname`, fallback `ro.product.model`), physical resolution (`wm size`), and launcher-capable installed apps (`pm query-activities` / `pm list packages -3`).
   - Window expands automatically into the **AMOLED Fullscreen Shell** (if `Open in Fullscreen` is enabled) and launches `scrcpy.exe` aligned cleanly inside the main screen viewport with the user's saved Settings.
5. **If device state is `unauthorized`:**
   - Small window updates to *"Allow USB Debugging"* with device serial and guidance to check *"Always allow from this computer"*.
   - The moment the user taps **Allow**, the state transitions to `device` and the app automatically opens the fullscreen mirror.

### Flow 3: Open App While Phone Is Already Connected
1. Phone is already plugged in via USB.
2. User opens `PhoneMirror.exe`.
3. App detects the online device on startup and opens directly into the **AMOLED Fullscreen Mirror** with the saved Settings.

### Flow 4: Re-opening App When Already Running (Single Instance)
1. `PhoneMirror.exe` is already running in the background/tray.
2. User launches `PhoneMirror.exe` again.
3. Running instance activates cleanly. If a phone is connected and mirroring is currently stopped, it opens the mirror immediately; otherwise it brings the active window to the front.

### Flow 5: Changing Settings & Theme Live While Watching
1. Mirroring is active.
2. User clicks any quick action in the slim right shortcut sidebar (or clicks the gear icon to slide open the Settings drawer, or uses the System Tray menu, or presses `Ctrl+Shift+C`).
3. Changes save immediately to `settings.json`:
   - **Theme Accent Color** and **App Shortcuts Dock visibility** apply instantaneously without restarting `scrcpy` (toggling the dock or collapsing the right sidebar resizes `scrcpy` seamlessly via Win32 `SetWindowPos`).
   - **Full Screen vs. Crop 16:9**, **Turn Phone Screen Off**, **Keep Phone Awake**, and **Phone Audio** smoothly restart `scrcpy.exe` (~1 s refresh) so the change applies immediately.

### Flow 6: Launching Phone Apps from the Bottom Shortcuts Dock
1. When **App Shortcuts Dock** is enabled, pinned phone apps appear as clean horizontal shortcut items beneath the screen viewport, with a circular `(...)` **More Apps** button on the right.
2. Clicking any app launches it directly on the connected phone (`adb shell monkey -p <package> -c android.intent.category.LAUNCHER 1` or `am start`).
3. Clicking `(...)` opens the searchable **More Apps** popover showing installed phone apps with click-to-launch and pin/unpin controls.
4. Disabling **App Shortcuts Dock** in Settings (or via the right-sidebar dock icon) hides the bottom bar and expands the phone viewport to fill the extra space.

### Flow 7: Manual Stop, Cable Unplug & Close-to-Tray
- **Cable unplugged:** `scrcpy.exe` closes cleanly and the window returns to the **small compact waiting window** (or stays hidden if minimized to tray).
- **User stops mirroring manually while plugged in:** Mirroring stops without auto-relaunching in a loop; returns to the small window with a one-click **Open Phone Screen** action.
- **Clicking `X`:** Hides the app to the Windows **System Tray** so USB auto-detection stays active. Right-clicking the tray icon provides quick toggles and **Exit** to terminate cleanly.

---

## 5. Feature & Settings Specification

### 5.1 Screen Framing Mode
| Mode | Behavior | `scrcpy` Flag |
|---|---|---|
| **Full Screen** *(default)* | Displays the entire phone screen without cropping (`1080x2400`). | *(no `--crop`)* |
| **Crop 16:9** | Crops equal bars from top & bottom in portrait natural orientation (left & right in landscape) to match a `16:9` PC monitor without black sidebars or stretching. | `--crop=1080:1920:0:240` *(computed dynamically from `wm size` when `H/W > 16/9`, fallback `1080:1920:0:240`)* |

**Dynamic 16:9 Crop Calculation (Portrait `W x H`, `H > W`):**
- If `H / W > 16 / 9`:
  - `targetH = round_to_multiple_of_8(W * 16 / 9)` (for `W = 1080`, `targetH = 1920`)
  - `offsetY = (H - targetH) / 2` (for `H = 2400`, `offsetY = 240`)
  - Result: `--crop={W}:{targetH}:0:{offsetY}` (`--crop=1080:1920:0:240`)
- If `H / W <= 16 / 9`: omit `--crop`.

### 5.2 Settings & Preferences (`settings.json`)
| Setting | Key in `settings.json` | Default | Behavior |
|---|---|---|---|
| **Screen Mode** | `crop16By9` | `false` (`Full Screen`) | `false` = uncropped; `true` = `--crop=...` |
| **Accent Color** | `accentTheme` | `"green"` | Pure AMOLED `#000000` with selectable accent (`green`, `emerald`, `cyan`, `blue`, `amber`, `rose`) |
| **App Shortcuts Dock** | `showAppDock` | `true` | Shows/hides the bottom App Shortcuts bar and circular `(...)` More Apps button |
| **Pinned Dock Apps** | `pinnedPackages` | `[]` *(auto-populates top user apps on first connect)* | Ordered list of Android package names pinned to the bottom shortcuts bar |
| **Open in Fullscreen** | `fullscreen` | `true` | Expands shell to borderless fullscreen on connect (plus `scrcpy 5.1` bounds sync / `Alt+F` safeguard) |
| **Turn Phone Screen Off** | `turnScreenOff` | `false` | Passes `--turn-screen-off` (`-S`) to keep physical phone screen dark while PC displays it |
| **Keep Phone Awake** | `stayAwake` | `true` | Passes `--stay-awake` (`-w`) to prevent phone sleep while plugged in |
| **Phone Audio on PC** | `enableAudio` | `true` | `true` = default audio forwarding; `false` = `--no-audio` |
| **Auto-Open on Connect** | `autoOpenOnConnect` | `true` | Automatically opens fullscreen mirror when USB cable connects or app starts with phone attached |
| **Start with Windows** | `startWithWindows` | `false` | Adds/removes user autostart via `tauri-plugin-autostart` launching with `--tray` |

### 5.3 Shortcuts & System Tray Controls
- **Global Hotkey:**
  - `Ctrl + Shift + C`: Instantly toggles **Full Screen / Crop 16:9** while mirroring.
- **Built-in `scrcpy` Shortcuts:**
  - `Alt + F`: Toggle fullscreen / windowed
  - `Alt + O`: Turn phone screen off (`Alt + Shift + O` to turn back on)
- **Right Shortcut Sidebar (Full Height, Collapsible via Top `»`):**
  - Collapse / Expand sidebar (`»`)
  - Fullscreen toggle
  - Full Screen / Crop 16:9 toggle
  - Turn Phone Screen Off toggle
  - Phone Audio toggle
  - Toggle App Shortcuts Dock
  - Settings drawer (gear icon)
  - Stop / Disconnect (returns to small window)
- **System Tray Context Menu:**
  - Device status row (`Redmi Note 11 Pro (Connected)` / `Waiting for phone...`)
  - `Open Phone Screen` / `Stop Phone Screen`
  - `Full Screen (No Crop)` / `Crop 16:9`
  - `Turn Phone Screen Off`
  - `App Shortcuts Dock`
  - `Phone Audio`
  - `Open Settings`
  - `Exit`

---

## 6. UI / UX Design & Visual Craft Rules

### 6.1 Layout & Palette
- **Base Surface:** Pure AMOLED Black (`#000000`) with subtle hairline structural dividers (`#1c231f`, `#27322c`) and minimal dark secondary surface (`#080a09`).
- **Default Accent:** Emerald Green (`#22c55e`), changeable live from Settings to Mint (`#10b981`), Cyan (`#06b6d4`), Blue (`#3b82f6`), Amber (`#f59e0b`), or Rose (`#f43f5e`).
- **Connected Window Structure:**
  1. **Slim Top Bar (34 px):** App icon, `PhoneMirror`, hairline separator, connected phone name in accent color, concise mode text, minimize, hide-to-tray.
  2. **Main Screen Viewport:** Large rounded unobstructed container filling the main canvas for the live phone screen.
  3. **Optional Bottom App Shortcuts Dock (44 px):** Single clean horizontal bar with flat borderless app shortcut items on the left and a circular `(...)` More Apps launcher button on the right.
  4. **Full-Height Slim Right Sidebar (44 px):** Top `»` collapse control plus clean monochrome outline icon shortcuts; clicking the gear icon slides open the translucent AMOLED Settings drawer without cluttering the default view.
- **Disconnected Window Structure:** Compact small window (~`360x300` px) centered on desktop with clean phone glyph, *"Connect Your Phone"*, and quick Settings access.

### 6.2 Strict Visual Craft Constraints
The React + Tailwind implementation MUST avoid generic AI UI clichés:
- No directional arrows on buttons or CTA labels.
- No interpuncts (`·`) separating metadata words; use spacing, hairline dividers, or `/`.
- No uppercase eyebrow labels above headings, no announcement pills above titles, and no numbered prefixes (`01`, `02`, `03`).
- No card soup (avoid nesting bordered cards inside bordered containers; dock items and app launcher tiles stay flat and borderless inside their parent container).
- No pulsing green status dots, no blurry radial background glows, no dithering textures, no cream `#F4F1EA` palettes, no `Instrument Serif`, no italic accent words, no sparkle emojis, no colored `border-left` callouts, no 3-column icon card rows, no fabricated stats, and no repetitive scroll fade animations.

---

## 7. Technical Architecture

### 7.1 Stack & Build Toolchain
- **Desktop Framework:** **Tauri v2** (native Rust backend + Microsoft Edge WebView2 frontend).
- **Backend Language:** **Rust** (`rustc 1.99.1`, `x86_64-pc-windows-msvc`, `Cargo`).
- **Frontend Stack:** **React + TypeScript + Tailwind CSS** built with **Vite** and managed with **pnpm**.
- **Tauri v2 Features & Plugins:**
  - `tray-icon` (built-in Tauri v2 System Tray icon + live-synced right-click context menu).
  - `tauri-plugin-single-instance` (prevents duplicate instances; wakes existing window and triggers mirror if connected).
  - `tauri-plugin-global-shortcut` (registers global `Ctrl+Shift+C` toggle for `Full Screen / Crop 16:9`).
  - `tauri-plugin-autostart` (manages user-level Windows startup with `--tray` argument).
  - `windows-sys` (Win32 APIs for `EnumWindows`, `SetWindowPos`, `GetWindowRect`, `MonitorFromWindow`, `GetMonitorInfoW`, `SetForegroundWindow`, `SendInput` for precise borderless `scrcpy` alignment inside the AMOLED viewport and fullscreen verification).
  - `serde` / `serde_json` (type-safe IPC & persistent `settings.json`).
- **Bundled Tools (`bundle.resources`):**
  - Clean self-contained copy of `adb.exe` (`37.0.4`), `scrcpy.exe` (`5.1`), `scrcpy-server`, and required DLLs in `src-tauri/resources/scrcpy/` (excluding temporary `.log`/`.err` artifacts), with runtime resolution checking app resource dir, executable-adjacent `resources/scrcpy/`, and fallback path.
- **Distribution Outputs:**
  1. **Portable build:** Ready-to-run `PhoneMirror.exe` alongside `resources/scrcpy/` (no installation required).
  2. **Windows Installer:** Standard NSIS installer (`PhoneMirror_0.1.0_x64-setup.exe`) generated by `tauri build`.
- **Settings Persistence:** Saved automatically to `%APPDATA%\PhoneMirror\settings.json` (Tauri `app_config_dir`), with portable override if a `settings.json` sits beside `PhoneMirror.exe`.

### 7.2 Project Structure
```text
PhoneMirror/
├── PRD.md
├── package.json
├── pnpm-lock.yaml
├── vite.config.ts
├── tsconfig.json
├── index.html
├── src\                             # React + TypeScript + Tailwind frontend
│   ├── main.tsx
│   ├── App.tsx                      # AMOLED Small Window + Fullscreen Shell, Dock, Rail & Drawers
│   ├── types.ts                     # Shared TS interfaces for status, installed apps & settings
│   └── index.css                    # Tailwind CSS + AMOLED theme variables
└── src-tauri\                       # Native Rust + Tauri v2 backend
    ├── Cargo.toml
    ├── tauri.conf.json              # Frameless/custom window config, bundle.resources, NSIS target
    ├── capabilities\default.json    # Tauri v2 ACL permissions
    ├── icons\                       # Custom AMOLED Green app & System Tray icons (.ico / .png)
    ├── resources\
    │   └── scrcpy\                  # Self-contained adb 37.0.4 + scrcpy 5.1 binaries
    └── src\
        ├── main.rs                  # Windows subsystem entry point (no console window)
        ├── lib.rs                   # Tauri setup, plugins, commands, tray sync, hotkeys
        ├── state.rs                 # Shared thread-safe AppState (status, apps, viewport, settings)
        ├── settings.rs              # Load/save settings.json + autostart sync
        ├── adb.rs                   # TCP 127.0.0.1:5037 host:track-devices + app listing/launching
        ├── scrcpy.rs                # Borderless process lifecycle, dynamic 16:9 crop, live restart
        └── win32.rs                 # Borderless viewport positioning, z-order sync & Alt+F fallback
```

### 7.3 Backend IPC Contract (Tauri Commands & Events)
- **Commands (`invoke`):**
  - `get_state() -> AppSnapshot` — returns device state, mirroring state, installed apps list, and saved settings.
  - `update_settings(patch: Settings) -> AppSnapshot` — saves settings, syncs autostart & tray menu checkmarks, updates viewport/dock layout, and restarts `scrcpy` only when a stream flag (`crop16By9`, `turnScreenOff`, `stayAwake`, `enableAudio`, `fullscreen`) changed.
  - `sync_viewport(rect: ViewportRect)` — aligns the borderless `scrcpy` window cleanly to the exact screen coordinates of the rounded AMOLED viewport whenever the window resizes, the right sidebar collapses, or the bottom dock toggles (and temporarily lowers/pauses z-order interference when Settings or More Apps drawers open).
  - `start_mirror() -> AppSnapshot` — expands window and starts `scrcpy` for the connected authorized device.
  - `stop_mirror() -> AppSnapshot` — stops managed `scrcpy` cleanly and returns to the small compact window.
  - `toggle_crop_mode() -> AppSnapshot` — switches `Full Screen / Crop 16:9` (UI, Sidebar, Tray, `Ctrl+Shift+C`).
  - `launch_phone_app(package_name: String)` — launches an installed Android app on the connected phone over ADB.
  - `refresh_phone_apps() -> Vec<PhoneApp>` — queries launcher-capable installed apps on the connected phone.
  - `set_drawer_open(open: bool)` — ensures the AMOLED Settings / More Apps overlay stays cleanly visible above `scrcpy` when open.
  - `hide_to_tray()` / `quit_app()` — hides to System Tray or exits cleanly with full cleanup.
- **Events (`emit` to Frontend):**
  - `state-changed` (`AppSnapshot`) — pushed whenever device connects/disconnects/authorizes, apps load, mirroring starts/stops, or settings change from Tray/Hotkey.

### 7.4 Reliability Details
- **ADB Protocol Integrity:** Connects directly to ADB daemon TCP `127.0.0.1:5037` using `0012host:track-devices` (exact binary 4-hex-digit length framing, avoiding Windows `adb.exe` stdout `\r\n` byte-count mismatch). If port `5037` is not listening, spawns `adb.exe start-server` silently (`CREATE_NO_WINDOW`) and reconnects automatically with backoff.
- **Borderless `scrcpy` Viewport Alignment + Fullscreen Safeguard:** Launches `scrcpy.exe --window-borderless` sized to the AMOLED viewport (or pure fullscreen bounds when rail & dock are collapsed) and positions it via Win32 `SetWindowPos`, verifying monitor bounds on high-DPI displays (`125%` scaling aware).
- **Clean Process Handling:** Stops any previously managed `scrcpy.exe` (and cleans up conflicting stale `scrcpy.exe` processes when taking control) before launching a fresh session; all background child spawns use `CREATE_NO_WINDOW` (`0x08000000`) so no console window ever flashes.
- **Single Instance & `--tray` Startup:** Uses `tauri-plugin-single-instance` so launching `PhoneMirror.exe` while already running activates the app cleanly; launching with `--tray` (Windows autostart) starts hidden in the tray until a USB phone connects.

---

## 8. Acceptance Criteria

1. Launching `PhoneMirror.exe` without a phone attached opens a small compact AMOLED Black + Green window.
2. Connecting the USB cable while PhoneMirror is running (small window or System Tray) automatically detects the phone, expands to fullscreen, and displays the live phone screen within ~2 seconds.
3. Launching `PhoneMirror.exe` while the phone is already connected opens directly into the fullscreen mirror.
4. Unplugging the USB cable closes `scrcpy` cleanly and returns the app to the small waiting window.
5. Closing/stopping mirroring manually while still plugged in does **not** trigger an auto-relaunch loop.
6. Switching between **Full Screen** and **Crop 16:9** (Settings drawer, right sidebar, Tray menu, or `Ctrl+Shift+C`) updates `settings.json` and immediately applies `--crop=1080:1920:0:240` vs. uncropped.
7. Changing the **AMOLED Accent Color** in Settings updates the entire interface immediately and persists across restarts.
8. Toggling **App Shortcuts Dock** shows/hides the bottom shortcuts bar cleanly; clicking a pinned app or choosing an app from circular `(...)` **More Apps** launches that app on the connected phone over ADB.
9. Clicking top-right `»` collapses/expands the slim right shortcut sidebar cleanly.
10. Toggling **Turn Phone Screen Off** turns the physical phone screen off (`--turn-screen-off`) while the PC continues displaying it smoothly; toggling **Phone Audio** and **Keep Phone Awake** work reliably.
11. Clicking `X` hides to the System Tray; tray **Exit** terminates cleanly with zero leftover processes; **Start with Windows** toggles the `--tray` user startup entry accurately.
