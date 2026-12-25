<p align="center">
  <img src="src-tauri/icons/128x128.png" width="104" height="104" alt="PhoneMirror logo">
</p>
<h1 align="center">PhoneMirror</h1>

<p align="center">
  <strong>See and control your Android phone on your Windows PC.</strong><br>
  Connect over USB, open the live screen, and use your mouse and keyboard.
</p>

<p align="center">
  <a href="https://github.com/razak-tech/PhoneMirror/releases/latest"><strong>Download PhoneMirror for Windows</strong></a>
</p>

<p align="center">
  <a href="#preview">Preview</a> ·
  <a href="#install-on-windows">Getting started</a> ·
  <a href="#features">Features</a> ·
  <a href="#keyboard-shortcuts">Shortcuts</a> ·
  <a href="#build-from-source">Build from source</a>
</p>

<p align="center">Version 0.1.0 · Windows 10 and 11 x64 · Android over USB</p>

## Preview

<p align="center">
  <img src="docs/phonemirror.gif" width="900" alt="PhoneMirror detects a phone, opens the Android screen, and lets you control it from Windows">
</p>

## Install on Windows

1. Download **PhoneMirror_0.1.0_x64-setup.exe** from [GitHub Releases](https://github.com/razak-tech/PhoneMirror/releases/tag/v0.1.0) and run it on Windows x64.
2. Enable [USB debugging in Android Developer options](https://developer.android.com/studio/debug/dev-options). Connect the unlocked phone with a USB data cable and approve the debugging prompt.
3. Open PhoneMirror. When the connection dialog appears, choose **Open Screen** to start mirroring or **Not Now** to dismiss it.
4. Use the sidebar for Android navigation, volume, full screen, and the phone display toggle.

## Features

- **USB detection.** A compact prompt lets you decide when to open a separate mirror window. Auto-open and launch at Windows sign-in are optional.
- **Android control.** Interact with the phone using your PC mouse and keyboard. The sidebar includes Back, Home, and Recent apps, plus optional pinned app shortcuts.
- **Video and framing.** Choose Standard, High, or Ultra quality at 8, 24, or 40 Mbps. Preview and save a manual crop, or enable the one-click 16:9 crop.
- **Audio playback.** Click the speaker button to reveal the volume slider, or scroll over it to adjust the level. [Audio forwarding requires Android 11 or later](https://github.com/Genymobile/scrcpy/blob/master/doc/audio.md#readme). On Android 11, unlock the phone before starting the stream.
- **Appearance.** Pick Graphite, Midnight, Forest, Plum, or Mocha. The theme applies to both windows, with a separate accent color setting.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| <kbd>Ctrl</kbd> + <kbd>↑</kbd> | Raise PhoneMirror volume by 5 percentage points |
| <kbd>Ctrl</kbd> + <kbd>↓</kbd> | Lower PhoneMirror volume by 5 percentage points |
| <kbd>Ctrl</kbd> + <kbd>M</kbd> | Mute or unmute |
| <kbd>Backspace</kbd> | Go back on the phone |
| <kbd>F11</kbd> | Toggle full screen |
| <kbd>Esc</kbd> | Exit full screen |

## Build from source

On Windows x64, install Node.js 22.12 or later, pnpm 10, and the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows), including stable Rust with the MSVC toolchain, Visual Studio C++ Build Tools, and Microsoft Edge WebView2. Run these commands from the repository root in PowerShell.

```powershell
pnpm install --frozen-lockfile
pnpm tauri build --bundles nsis --ci
```

The installer is written to `src-tauri/target/release/bundle/nsis/` and includes the required ADB and scrcpy files.

Run `pnpm tauri dev` for local development. For a portable build, run `pnpm tauri build --no-bundle`, then keep `src-tauri/target/release/phone-mirror.exe` and the bundled `src-tauri/resources/scrcpy/` folder together in this layout.

```text
PhoneMirror/
├── phone-mirror.exe
└── resources/
    └── scrcpy/
```

## Verification

```powershell
pnpm build
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --locked --all-targets --manifest-path src-tauri/Cargo.toml -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

To verify a phone connection, open the built app with an authorized USB phone attached. Check that the connection prompt opens a separate mirror window, that Android controls and audio work, and that stopping the stream returns to the prompt.

## Credits

PhoneMirror uses [scrcpy](https://github.com/Genymobile/scrcpy) and [Android Debug Bridge](https://developer.android.com/tools/adb) for mirroring and device control. The bundled scrcpy license is included in [`src-tauri/resources/scrcpy/LICENSE.txt`](src-tauri/resources/scrcpy/LICENSE.txt).

## Support PhoneMirror

<p align="center">
  <a href="https://www.buymeacoffee.com/razak.dj" aria-label="Buy me a coffee">
    <img src="docs/buy-me-a-coffee.png" width="220" alt="Buy me a coffee">
  </a>
</p>
