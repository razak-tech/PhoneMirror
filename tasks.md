# Implementation Plan & Milestones: PhoneMirror

- **Source Specification:** `PRD.md` (v1.1)
- **Approved Visual Design:** Pure AMOLED Black (`#000000`) + customizable Green accent (`#22c55e`) v3 layout (compact waiting window, fullscreen AMOLED shell, unobstructed rounded viewport, collapsible right shortcut sidebar, optional bottom App Shortcuts Dock + circular `(...)` More Apps launcher, slide-over Settings drawer, System Tray menu)
- **Stack:** Tauri v2 · Rust (`1.99.1`, `x86_64-pc-windows-msvc`) · React + TypeScript + Tailwind CSS (Vite + `pnpm`)
- **Bundled Tools:** `adb.exe` (`37.0.4`) + `scrcpy.exe` (`5.1`, SDL `3.4.22`)
- **Target Hardware:** Windows 10/11 x64 (`1920x1080` @ 125% DPI) · Xiaomi Redmi Note 11 Pro (`1080x2400`, `20:9`) and any USB ADB Android device

---

## Design Reference Tokens (AMOLED v3)

All UI work in Milestone 6 MUST match these approved tokens and layout dimensions:

| Token / Element | Value |
|---|---|
| Base surfaces | `--pm-bg: #000000`, `--pm-surface: #080a09`, `--pm-hover: #131815` |
| Borders | `--pm-border: #1c231f`, `--pm-border-strong: #27322c` |
| Typography | `--pm-text: #f3f7f4`, `--pm-muted: #829289` (`Segoe UI Variable` / `Segoe UI`) |
| Accent themes (`accentTheme`) | `green` (`#22c55e`, default), `emerald` (`#10b981`), `cyan` (`#06b6d4`), `blue` (`#3b82f6`), `amber` (`#f59e0b`), `rose` (`#f43f5e`) |
| Disconnected / Auth window | Compact `360 x 300` px frameless AMOLED window |
| Connected top bar | `34px` height, brand icon + `PhoneMirror` + hairline divider + accent device name + concise mode text + Minimize + Hide-to-Tray `X` |
| Main screen viewport | Rounded `14px` unobstructed `#000000` container with `1px solid #27322c` inside `10px 12px` workspace padding |
| Bottom App Shortcuts Dock | `44px` height (`11px` radius, `#080a09`), flat borderless app items on left + circular `30 x 30` `(...)` More Apps button on right |
| Right Shortcut Sidebar | Full-height `44px` slim rail (`#080a09`), top `34px` `»` collapse chevron + floating `«` reopen tab + `32 x 32` outline icon shortcuts |
| Slide-over Settings Drawer | `272px` wide (`rgba(5, 7, 6, 0.98)`, `12px` radius), hairline-divided rows, zero nested inner cards |
| More Apps Popover | `300px` wide anchored above bottom-right dock, search input + 4-column flat borderless launcher grid |

---

## Milestone 1: Project Scaffolding, Icons & Bundled `scrcpy` / `adb` Resources

**Goal:** Create a clean, compiling Tauri v2 + Rust + React/TypeScript/Tailwind workspace with self-contained Android tools and custom AMOLED icons.

- [x] **1.1 Initialize Frontend Toolchain (`Vite` + `React` + `TypeScript` + `Tailwind CSS` via `pnpm`)**
  - Create `package.json`, `tsconfig.json`, `vite.config.ts`, `index.html`, `src/main.tsx`, `src/index.css`, and minimal `src/App.tsx`.
  - Install Tauri v2 JS bindings (`@tauri-apps/api`, `@tauri-apps/cli`), React, TypeScript, and Tailwind CSS via `pnpm`.
- [x] **1.2 Initialize Rust / Tauri v2 Backend (`src-tauri/`)**
  - Create `src-tauri/Cargo.toml` with dependencies: `tauri` (with `tray-icon` feature), `tauri-plugin-single-instance`, `tauri-plugin-global-shortcut`, `tauri-plugin-autostart`, `serde`, `serde_json`, `windows-sys` (Win32 window/input/monitor features).
  - Create `src-tauri/build.rs`, `src-tauri/src/main.rs` (`#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`), and starter `src-tauri/src/lib.rs`.
  - Configure `src-tauri/tauri.conf.json`: frameless/custom titlebar window (`decorations: false`, default compact size `360x300`, centered, dark `#000000` background), `bundle.resources` pointing to `resources/scrcpy/*`, and `nsis` Windows installer target.
  - Configure `src-tauri/capabilities/default.json` with exact required permissions (core window minimize/hide/resize/fullscreen/start-dragging, events, autostart, global-shortcut).
- [x] **1.3 Generate Custom AMOLED Green App & System Tray Icons**
  - Generate crisp icons (`32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.ico`, tray icon) in `src-tauri/icons/` matching the approved overlapping-screens AMOLED Black + Green (`#22c55e`) brand mark.
- [x] **1.4 Bundle Clean `adb 37.0.4` & `scrcpy 5.1` Binaries**
  - Copy only required runtime files (`adb.exe`, `AdbWinApi.dll`, `AdbWinUsbApi.dll`, `scrcpy.exe`, `scrcpy-server`, `SDL3.dll`, `avcodec-63.dll`, `avformat-63.dll`, `avutil-61.dll`, `swresample-7.dll`, `libusb-1.0.dll`, `LICENSE.txt`) from `scrcpy-win64-v5.1` into `src-tauri/resources/scrcpy/` (excluding temporary `.log`/`.err` test files).
  - Add a tools path resolver in Rust checking: Tauri resource dir → executable-adjacent `resources/scrcpy/` → dev path `src-tauri/resources/scrcpy/`.
- [x] **1.5 Milestone 1 Verification**
  - Run `pnpm build` and `cargo check --manifest-path src-tauri/Cargo.toml` with zero errors.
  - Confirm `src-tauri/resources/scrcpy/` contains `adb.exe` (`37.0.4`) and `scrcpy.exe` (`5.1`) and zero stale `.log`/`.err` files.

---

## Milestone 2: Persistent Settings, Shared App State & Single-Instance / Autostart

**Goal:** Build the thread-safe state model, `settings.json` persistence, dynamic `16:9` crop math, single-instance wake flow, and Windows startup integration.

- [x] **2.1 Implement `Settings` Model & Persistence (`src-tauri/src/settings.rs`)**
  - Define serde `Settings` struct matching PRD §5.2 defaults:
    - `crop16By9: false`, `accentTheme: "green"`, `showAppDock: true`, `pinnedPackages: []`, `fullscreen: true`, `turnScreenOff: false`, `stayAwake: true`, `enableAudio: true`, `autoOpenOnConnect: true`, `startWithWindows: false`.
  - Load/save JSON to `%APPDATA%\PhoneMirror\settings.json` (`app_config_dir`), with portable override if a `settings.json` file sits next to `PhoneMirror.exe`.
  - Sync `startWithWindows` with `tauri-plugin-autostart` passing `--tray` so Windows login starts silently in the System Tray.
- [x] **2.2 Implement Shared Thread-Safe State (`src-tauri/src/state.rs`)**
  - Define `DeviceConnectionState` (`Disconnected`, `Unauthorized { serial }`, `Connected { serial, name, width, height }`), `PhoneApp` (`packageName`, `label`, `accentColor`, `initials`), `ViewportRect` (`x`, `y`, `width`, `height`, `scaleFactor`), and `AppSnapshot`.
  - Track `manuallyStoppedSerial: Option<String>` so manually stopping mirroring while the cable stays plugged in never causes an auto-relaunch loop (resets cleanly on cable unplug or new connection).
  - Implement dynamic `16:9` crop calculator (`compute_crop_16_9(width, height)`): returns `Some("1080:1920:0:240")` for `1080x2400`, generalizes for any phone where `H/W > 16/9` (rounding height to multiple of 8), and returns `None` when `H/W <= 16/9`.
- [x] **2.3 Wire Single-Instance & `--tray` Startup Args**
  - Register `tauri-plugin-single-instance`: re-launching `PhoneMirror.exe` wakes and focuses the running instance; if a phone is already connected and mirroring is idle, immediately opens the mirror.
  - Parse `--tray` CLI flag on startup so Windows autostart keeps the window hidden until a USB phone connects or the user opens it from the tray.
- [x] **2.4 Milestone 2 Verification**
  - Write and run `cargo test` unit tests for `Settings` default values, JSON round-trip persistence, and `compute_crop_16_9` (`1080x2400 -> 1080:1920:0:240`, `1440x3200`, `1080x1920 -> None`).

---

## Milestone 3: Real-Time ADB USB Tracker & Phone App Discovery / Launcher

**Goal:** Detect USB cable connect/disconnect/authorization instantly with near-zero CPU usage and fetch/launch installed apps on the connected phone.

- [x] **3.1 Implement Binary TCP ADB Tracker (`src-tauri/src/adb.rs`)**
  - Connect directly to `127.0.0.1:5037` and send `0012host:track-devices`.
  - Read exact `OKAY` response followed by binary 4-hex-digit length-prefixed UTF-8 frames (eliminating Windows `adb.exe` stdout `\r\n` framing bugs).
  - If port `5037` is not listening or drops, silently spawn `adb.exe start-server` (`CREATE_NO_WINDOW`) and reconnect with bounded backoff.
  - Emit structured transitions whenever the attached USB device changes between `Disconnected`, `Unauthorized`, and `Connected`.
- [x] **3.2 Query Device Name & Physical Resolution**
  - On `Connected` transition, query `adb -s <serial> shell getprop ro.product.marketname` (fallback `ro.product.model`, then serial) and `adb -s <serial> shell wm size` (parsing `Physical size: WxH`, fallback `1080x2400`).
  - Ensure all `adb.exe` invocations use `CREATE_NO_WINDOW` (`0x08000000`) and short timeouts so no console window flashes and UI never stalls.
- [x] **3.3 Installed Phone Apps Listing & Launching (for Bottom App Shortcuts Dock & More Apps)**
  - Query launcher-capable installed packages over ADB (`cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER` / `pm list packages -3`) and map clean display names + deterministic icon monogram/color badges (with smart friendly names for common apps like YouTube, Chrome, WhatsApp, Telegram, Spotify, Settings, Gallery, Files, Yacine TV, etc.).
  - On first connect when `pinnedPackages` is empty, auto-seed up to 5–6 top user apps for the bottom dock and save to `settings.json`.
  - Implement `launch_phone_app(serial, package_name)` using `adb -s <serial> shell monkey -p <pkg> -c android.intent.category.LAUNCHER 1` (with `am start` fallback) silently in background.
- [x] **3.4 Milestone 3 Verification**
  - Verify against connected Xiaomi Redmi Note 11 Pro: resolves `"Redmi Note 11 Pro"`, `"1080x2400"`, lists launcher apps cleanly, and detects live transitions without polling CPU spikes.

---

## Milestone 4: Native `scrcpy 5.1` Manager & Win32 Borderless Viewport Alignment

**Goal:** Run `scrcpy 5.1` natively at 60 fps (`--window-borderless`) positioned cleanly inside the AMOLED viewport (or pure fullscreen) with instant live setting restarts and zero focus/z-order bugs.

- [x] **4.1 Implement Win32 Window & Fullscreen Helpers (`src-tauri/src/win32.rs`)**
  - Implement PID-matched top-level window discovery (`EnumWindows` + `GetWindowThreadProcessId` + `IsWindowVisible`).
  - Implement `align_scrcpy_window(hwnd, viewport_rect, owner_hwnd)` using `SetWindowPos` (converting DIP coordinates using window scale factor / physical pixels so `125%` DPI scaling aligns pixel-perfectly inside the rounded AMOLED viewport).
  - Implement `ensure_true_fullscreen(hwnd)` comparing `GetWindowRect` against `MonitorFromWindow` + `GetMonitorInfoW` and checking `WS_CAPTION`; if `scrcpy 5.1` (SDL 3.4.22) launches windowed despite `--fullscreen`, bring to foreground and send `Alt+F` via `SendInput`, re-verifying once.
  - Implement `set_drawer_open(scrcpy_hwnd, tauri_hwnd, drawer_open)` to ensure the slide-over Settings drawer and More Apps popover stay cleanly visible and interactive above the `scrcpy` window when open, and restore `scrcpy` above the viewport immediately when closed.
- [x] **4.2 Implement `ScrcpyManager` (`src-tauri/src/scrcpy.rs`)**
  - Build CLI args from `Settings` + detected device resolution:
    - `-s <serial>`, `--window-borderless`, `--window-title=PhoneMirror Stream`
    - `--crop=<W>:<H>:0:<Y>` when `crop16By9 == true`
    - `--turn-screen-off` (`-S`) when `turnScreenOff == true`
    - `--stay-awake` (`-w`) when `stayAwake == true`
    - `--no-audio` when `enableAudio == false`
    - `--fullscreen` when pure borderless fullscreen mode is active (rail + dock collapsed)
  - Gracefully terminate previously managed `scrcpy.exe` (and clean up any conflicting external `scrcpy.exe` holding the same device when starting) before spawning fresh.
  - Monitor `scrcpy.exe` exit in a dedicated waiter thread:
    - If exited while USB is still connected (and not triggered by our own settings restart), mark `manuallyStoppedSerial` so it stops cleanly and returns to the small window without relaunching.
    - If USB disconnected, clear state and return to waiting.
  - Differentiate restart-requiring settings (`crop16By9`, `turnScreenOff`, `stayAwake`, `enableAudio`) from instant UI-only settings (`accentTheme`, `showAppDock`, `pinnedPackages`, `autoOpenOnConnect`, `startWithWindows`) so changing accent color or toggling the dock never interrupts video playback.
- [x] **4.3 Milestone 4 Verification**
  - Verify `scrcpy.exe` spawns with zero console window flash, aligns inside the target rect at 125% DPI, toggles `--crop=1080:1920:0:240` vs. uncropped in ~1 s, turns phone screen off with `-S`, and leaves zero orphan `scrcpy.exe` processes on stop/exit.

---

## Milestone 5: Tauri IPC Commands, Live-Synced System Tray & Global Hotkey

**Goal:** Connect backend modules to the Tauri runtime, System Tray menu, global `Ctrl+Shift+C` shortcut, and window lifecycle events.

- [x] **5.1 Implement All Tauri Commands & State Events (`src-tauri/src/lib.rs`)**
  - Expose commands per PRD §7.3: `get_state`, `update_settings`, `sync_viewport`, `start_mirror`, `stop_mirror`, `toggle_crop_mode`, `launch_phone_app`, `refresh_phone_apps`, `set_drawer_open`, `hide_to_tray`, `quit_app`.
  - Push `state-changed` (`AppSnapshot`) event on every device, mirror, app-list, or settings update.
  - Implement automatic window mode transitions:
    - Disconnected / Manually Stopped / Unauthorized → unfullscreen & resize cleanly to centered `360 x 300` compact window.
    - Connected + Mirroring Active → expand to fullscreen (when `fullscreen == true`, or maximized/large AMOLED shell when `fullscreen == false`) and sync viewport bounds to `scrcpy`.
- [x] **5.2 Build Live-Synced System Tray Menu (`tray-icon`)**
  - Create tray icon with tooltip `PhoneMirror` and context menu matching PRD §5.3 & v3 mockup:
    - Disabled status row (`Redmi Note 11 Pro (Connected)` / `Waiting for phone...`)
    - `Open Phone Screen` / `Stop Phone Screen`
    - `Full Screen (No Crop)` & `Crop 16:9` (synced checkmarks)
    - `Turn Phone Screen Off`, `App Shortcuts Dock`, `Phone Audio` (synced checkmarks)
    - `Open Settings` (also left/double-click on tray icon)
    - `Exit` (stops managed `scrcpy`, cleans up hotkeys, exits cleanly)
  - Intercept window close request (`CloseRequested`) to hide to tray instead of quitting (with one-time tray notification on first hide).
- [x] **5.3 Register Global Hotkey (`Ctrl+Shift+C`)**
  - Register `Ctrl+Shift+C` via `tauri-plugin-global-shortcut` to call `toggle_crop_mode` even when `scrcpy` has OS input focus, emitting a toast notification + live-applying the framing change.
- [x] **5.4 Milestone 5 Verification**
  - Confirm tray menu checkmarks stay in sync with Settings drawer toggles, `X` hides to tray, `Exit` terminates cleanly, and `Ctrl+Shift+C` switches `Full Screen / Crop 16:9` globally.

---

## Milestone 6: AMOLED Black + Green React/TypeScript UI (Approved v3 Design)

**Goal:** Build the pixel-accurate AMOLED React + TypeScript + Tailwind frontend matching the approved v3 design preview and strict visual craft rules in PRD §6.

- [x] **6.1 Theme Engine & Shared Types (`src/index.css`, `src/types.ts`)**
  - Define TypeScript interfaces mirroring `AppSnapshot`, `Settings`, `DeviceConnectionState`, `PhoneApp`, `ViewportRect`, and the 6 AMOLED accent palettes (`green`, `emerald`, `cyan`, `blue`, `amber`, `rose`).
  - Apply CSS custom properties (`--pm-bg`, `--pm-surface`, `--pm-hover`, `--pm-border`, `--pm-border-strong`, `--pm-text`, `--pm-muted`, `--pm-accent`, `--pm-accent-soft`, `--pm-accent-border`, `--pm-accent-fg`) dynamically on `:root` whenever `accentTheme` changes.
- [x] **6.2 Small Compact Window Views (`src/components/CompactWindow.tsx`)**
  - **Waiting (`Disconnected`) View:** `36px` top bar (brand SVG + `PhoneMirror` + hide-to-tray `X`), centered accent phone glyph (`32px`), `Connect Your Phone`, helper copy, primary `Open Phone Screen` button (enabled when connected-stopped) / waiting state + outline `Settings` button (opens pre-connect Settings view inside the compact window), `footer` showing `AMOLED Green / Full Screen` and `Watching USB`.
  - **Allow USB Debugging (`Unauthorized`) View:** Amber warning glyph (`#fbbf24`), `Allow USB Debugging`, detected serial + *"Tap Allow on your phone and check 'Always allow from this computer'"*, footer `Waiting for permission` / `ADB 37.0.4`.
- [x] **6.3 Connected Fullscreen AMOLED Shell (`src/components/ConnectedShell.tsx`)**
  - **Slim `34px` Top Bar:** Overlapping-screens SVG icon, `PhoneMirror`, `1px` vertical divider, connected phone name in `--pm-accent` (no pill/dot), monospace mode label (`Full Screen` / `Crop 16:9 / Phone Off / Muted`), Minimize button, Hide-to-Tray `X` button, and `data-tauri-drag-region` when windowed.
  - **Rounded Unobstructed Screen Viewport (`14px` radius):** Clean `#000000` frame with `ResizeObserver` + window move/resize listener sending exact viewport bounds to Rust `sync_viewport` (with subtle `Starting phone screen...` placeholder only during the ~1s launch/restart transition).
  - **Optional Bottom App Shortcuts Dock (`44px`):** Flat borderless horizontal shortcut items (monogram badge + app name) + circular `30 x 30` `(...)` **More Apps** button on the right; collapses completely when `showAppDock == false`, triggering immediate `sync_viewport` expansion.
  - **Full-Height Slim Right Shortcut Sidebar (`44px`):** Top `34px` `»` collapse chevron (revealing floating `«` reopen tab at `top: 5px; right: 6px`), monochrome outline icon buttons in exact v3 order:
    1. Fullscreen toggle
    2. Full Screen / Crop 16:9 toggle
    3. Turn Phone Screen Off toggle (crescent moon)
    4. Phone Audio toggle
    5. Toggle App Shortcuts Dock
    - Hairline divider
    6. Settings & Theme gear
    - Flex spacer
    7. Bottom Power/Stop button (danger hover)
- [x] **6.4 Slide-Over Settings Drawer, More Apps Popover & Action Toast**
  - **`SettingsDrawer.tsx` (`272px` wide):** Screen Framing 2-button segmented control (`Full Screen` | `Crop 16:9`), 6 circular Accent Color swatches, hairline-divided toggle list (`App Shortcuts Dock`, `Open in Fullscreen`, `Turn Phone Screen Off`, `Keep Phone Awake`, `Phone Audio on PC`, `Auto-Open on Connect`, `Start with Windows`), concise shortcut hint (`Ctrl+Shift+C / Alt+F / Alt+O`), and subtle `Quit PhoneMirror` button. Calls `set_drawer_open(true/false)` on open/close.
  - **`MoreAppsPopover.tsx` (`300px` wide):** Header + close button, live search filter (`Search phone apps...`), 4-column flat borderless app launcher grid with click-to-launch over ADB and right-click / subtle pin toggle to customize dock shortcuts. Calls `set_drawer_open(true/false)`.
  - **`ToastBar.tsx`:** Temporary 1.8 s confirmation banner (`top: 44px`) for framing switches, theme changes, toggles, and app launches.
- [x] **6.5 Visual Craft Audit (PRD §6.2)**
  - Audit all TSX/CSS files to verify zero directional arrows on CTA labels, zero interpuncts (`·`), zero uppercase eyebrow labels or numbered prefixes, zero nested bordered cards inside dock/popover/drawer, zero pulsing status dots, and zero radial background glows.
  - Run `pnpm build` and `tsc --noEmit` with zero warnings/errors.

---

## Milestone 7: End-to-End Hardware Verification & Portable + NSIS Packaging

**Goal:** Verify every acceptance criterion live on the real Xiaomi Redmi Note 11 Pro and ship both the Portable `.exe` bundle and the Windows NSIS Installer.

- [x] **7.1 Live Acceptance Criteria Walkthrough (PRD §8)**
  - [x] AC 1: Launch without phone attached → small compact `360 x 300` AMOLED Black + Green window.
  - [x] AC 2: Plug in USB cable while running (window or tray) → auto-detects within ~2 s, expands to fullscreen, displays live phone screen cleanly aligned inside viewport.
  - [x] AC 3: Launch while phone is already connected → opens straight into fullscreen mirror.
  - [x] AC 4: Unplug USB cable → closes `scrcpy` cleanly and returns to small waiting window.
  - [x] AC 5: Stop mirroring manually while plugged in → returns to small window, no auto-relaunch loop.
  - [x] AC 6: Switch `Full Screen` ↔ `Crop 16:9` via Settings drawer, right sidebar, Tray menu, and `Ctrl+Shift+C` → persists in `settings.json` and applies `--crop=1080:1920:0:240` vs. uncropped live.
  - [x] AC 7: Change AMOLED Accent Color (Green / Mint / Cyan / Blue / Amber / Rose) → updates instantaneously without restarting `scrcpy` and persists across app restarts.
  - [x] AC 8: Toggle `App Shortcuts Dock` on/off → viewport resizes cleanly; click pinned app & search/launch from circular `(...)` `More Apps` → launches app on phone over ADB.
  - [x] AC 9: Click top-right `»` collapse / `«` expand → sidebar collapses smoothly and viewport expands to reclaim width.
  - [x] AC 10: Toggle `Turn Phone Screen Off` (`-S`), `Phone Audio` (`--no-audio`), and `Keep Phone Awake` (`-w`) → verified physically on device.
  - [x] AC 11: Click `X` → hides to System Tray; Tray `Exit` → exits cleanly with zero leftover `scrcpy.exe` processes; `Start with Windows` → accurately toggles `--tray` user startup entry.
- [x] **7.2 Production Build & Packaging**
  - Run `pnpm tauri build` to produce:
    1. **Windows NSIS Installer:** `src-tauri/target/release/bundle/nsis/PhoneMirror_0.1.0_x64-setup.exe`.
    2. **Portable Bundle (`dist-portable/`):** Assemble `PhoneMirror.exe` + `resources/scrcpy/` into `dist-portable/` for zero-install direct launching.
  - Smoke-test the built Portable `PhoneMirror.exe` directly outside `dev` mode (verifying resource resolution, zero console window flash, crisp 125% DPI rendering, and clean shutdown).
