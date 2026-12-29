<p align="center">
  <img src="site/favicon.svg" width="76" height="76" alt="Glide logo" />
</p>

<h1 align="center">Glide</h1>

<p align="center">
  <strong>Millimeter-accurate spatial trackpad utility built in Rust and Tauri v2.</strong>
</p>

<p align="center">
  <a href="https://shreyansh-deb.github.io/glide/"><strong>Live Interactive Demo</strong></a>
  &nbsp;&middot;&nbsp;
  <a href="https://github.com/shreyansh-deb/glide/actions/workflows/ci.yml">CI Status</a>
  &nbsp;&middot;&nbsp;
  <a href="#build-from-source">Build From Source</a>
  &nbsp;&middot;&nbsp;
  <a href="LICENSE">MIT License</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-stable-4347C7?style=flat-square&logo=rust&logoColor=white" alt="Rust stable" />
  <img src="https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/Platform-macOS%20%7C%20Windows%2011-1E1E28?style=flat-square" alt="macOS and Windows 11" />
  <img src="https://img.shields.io/badge/License-MIT-246D48?style=flat-square" alt="MIT License" />
  <a href="https://github.com/shreyansh-deb/glide/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/shreyansh-deb/glide/ci.yml?style=flat-square&label=CI" alt="CI build status" /></a>
</p>

---

Glide turns raw millimeter multitouch data from Apple Force Touch and Windows 11 Precision Touchpad hardware into dedicated edge slide bars, an instant anchor-to-glide cursor, and a bottom app switcher without breaking native multi-finger gestures.

Try all three mechanics directly in the browser on the **[Live Interactive Demo](https://shreyansh-deb.github.io/glide/)**.

<p align="center">
  <img src="docs/assets/glide-zone-map.svg" width="880" alt="Glide physical zone map showing 157.8 by 97.6 mm trackpad layout" />
</p>

## Core Capabilities

| Feature | How It Works | Key Guardrails |
| --- | --- | --- |
| **Edge Slide Bars** | Left rail (`11 mm`) controls Display Brightness, right rail (`11 mm`) controls System Volume, and top rail (`10 mm`) scrubs media timelines via hardware arrow key events. | Single-finger confidence gate, `2.6 mm` travel threshold, `1.35x` directional ratio, lock-free cursor freeze, solid floating HUD pill, Taptic haptics, and procedural WebAudio ticks (`Droplet`, `Wood`, `Glass`). |
| **Anchor -> Relative Glide Cursor** | Touching an outer corner quadrant teleports the pointer to the matching region of the active display (`Continuous` inset or `4 Corners` snap) and hands off to native OS relative gliding on the next frame with zero post-warp freeze. | `55%` neutral relative center, `450 ms` lift cooldown (rapid re-touches stay relative), `35 ms` confirm delay, `150 ms` staggered 2-finger undo, and mouse-button-down drag suppression. |
| **Bottom Taskbar / App Glider** | Sliding horizontally along the centered bottom strip (`12 mm` height) opens a solid floating switcher with cached `64x64` OS app icons. Release to activate the highlighted app. | `16 mm` bottom-left and bottom-right palm corner guards, `3.5 mm` horizontal gate (`1.5x` ratio), item selection hysteresis, upward pull (`>= 22 mm`) to cancel, and instant 2nd-finger abort. |
| **125 Hz Telemetry Studio** | Live canvas visualizer renders exact physical millimeter coordinates, contact ellipse sizes, palm-rejection flags, rail locks, and anchor warp ripples via `requestAnimationFrame` with zero React re-renders per HID packet. | Bounded drop-oldest channel (`capacity 4`) keeps OS input threads completely non-blocking. 5 solid opaque themes (`OLED`, `Dark`, `Dusk`, `Light`, `System`) with G2 continuous squircles (`smoothing = 0.6`). |
| **Background Daemon & Exclusions** | Menu bar / system tray icon with close-to-tray, single-instance guard, atomic `settings.json` persistence, launch at login, and per-app / fullscreen exclusion rules (`Rails`, `Anchor`, `Glider`). | Global emergency panic shortcut (`Cmd+Shift+Opt+G` / `Ctrl+Shift+Alt+G`) immediately pauses Glide and releases any cursor freeze with a solid HUD confirmation pill. |

## Multiplatform Architecture

Glide uses a 70/30 Cargo workspace split: all spatial geometry, hysteresis, watchdogs, and gesture state machines live in pure OS-agnostic Rust inside `crates/engine`, while thin native adapters translate OS multitouch streams and execute system actions.

<p align="center">
  <img src="docs/assets/glide-architecture.svg" width="880" alt="Glide 70/30 multiplatform Cargo workspace architecture" />
</p>

| Layer | macOS (`crates/platform-mac`) | Windows 11 (`crates/platform-win`) |
| --- | --- | --- |
| **Raw Multitouch** | `MultitouchSupport.framework` loaded at runtime via `dlopen`/`dlsym` (`157.8 x 97.6 mm`, up to 11 contacts, bottom-left Y flipped to top-left) | Raw Input `RIDEV_INPUTSINK` on `HWND_MESSAGE` for Precision Touchpad HID (`0x0D / 0x05`), multi-packet frame assembly, SI/inch descriptor math to mm |
| **Cursor Freeze** | Session `CGEventTap` masking mouse-moved and drag events behind an `AtomicBool` | `WH_MOUSE_LL` low-level mouse hook gated by an `AtomicBool` |
| **Cursor Warp** | `CGWarpMouseCursorPosition` immediately paired with `CGAssociateMouseAndMouseCursorPosition(1)` to cancel macOS's `250 ms` suppression delay | `GetCursorPos` + `MonitorFromPoint` + `SetCursorPos` with `GetAsyncKeyState` drag guard |
| **System Volume** | CoreAudio `VirtualMainVolume` with channel 1/2 scalar fallback | CoreAudio `IAudioEndpointVolume` COM interface |
| **Brightness & Timeline** | `DisplayServices.framework` (`dlopen`) + `CGEventPost` arrow keys (`123` / `124`) | `SendInput` `VK_LEFT` / `VK_RIGHT` + DDC/brightness parity hook |
| **App Glider** | `NSWorkspace.runningApplications` + background-warmed `64x64` PNG base64 icon cache + `activateWithOptions:3` | `EnumWindows` filtering `IsWindowVisible`, `WS_EX_TOOLWINDOW`, and `DWMWA_CLOAKED` + `SetForegroundWindow` |
| **Haptics** | `NSHapticFeedbackManager` (`Generic`, `Alignment`, and `LevelChange` patterns) | Optional audio tick parity (`Droplet`, `Wood`, `Glass`) |

## Build From Source

### Prerequisites

- **Rust** (stable toolchain via [rustup.rs](https://rustup.rs))
- **Node.js** `22+` and `npm`
- **macOS:** Xcode Command Line Tools (`xcode-select --install`)
- **Windows 11:** Visual Studio C++ Build Tools & WebView2 Runtime

### macOS

```bash
git clone https://github.com/shreyansh-deb/glide.git
cd glide
npm install
cargo test --workspace
npm run tauri dev
```

> **Accessibility Permission:** On first run, macOS asks for Accessibility access (`System Settings -> Privacy & Security -> Accessibility`). Glide needs this strictly to freeze pointer drift during edge-rail/glider drags, warp the cursor on anchor touchdowns, and post media seek arrow events. Telemetry, volume, and brightness work immediately even before granting access.

### Windows 11

```powershell
git clone https://github.com/shreyansh-deb/glide.git
cd glide
npm install
cargo test --workspace
npm run tauri dev
```

> **Note:** `crates/platform-win` targets Windows 11 Precision Touchpad hardware and its `#[cfg(target_os = "windows")]` path is verified by the Windows CI runner in GitHub Actions.

### Useful Verification Commands

```bash
cargo test -p glide-engine                                # 32 OS-agnostic unit tests
cargo test -p glide-platform-mac probe_live_running_apps -- --ignored --nocapture
cargo check --workspace
npm run build
```

## Roadmap

- **Phase 1 — Telemetry Core (Complete):** Cargo workspace, millimeter zone classifier, Windows HID Raw Input parser, G2 solid studio visualizer.
- **Phase 1.5 — Live macOS Multitouch (Complete):** Runtime `dlopen` `MultitouchSupport.framework` backend (`157.8 x 97.6 mm`, `125 Hz`).
- **Phase 2 — Edge Slide Bars (Complete):** Direction-gated Brightness, Volume, and Timeline rails, `CGEventTap` cursor freeze, floating HUD pill, Taptic haptics, and procedural WebAudio ticks.
- **Phase 3 — Anchor -> Glide Cursor (Complete):** Solid opaque 5-theme UI polish, `ContinuousInset` and `4 Corners` cursor teleport with `0 ms` post-warp handoff, `450 ms` lift cooldown, and `150 ms` 2-finger undo.
- **Phase 4 — Bottom App Glider (Complete):** `ZoneId::BottomGlider` with `16 mm` palm corner guards, hysteresis, upward cancel-hover, cached `64x64` OS icons, and floating solid dock pill.
- **Phase 5 — Daily-Driver Daemon & Packaging (Complete):** Menu bar / system tray daemon with close-to-tray and single-instance lock, atomic `settings.json` persistence with backup/restore, per-app and fullscreen exclusion rules, global panic pause shortcut (`Cmd+Shift+Opt+G` / `Ctrl+Shift+Alt+G`), launch at login, and tagged multiplatform release workflow (`.dmg` + `.msi`/`.exe`).

## License

Licensed under the [MIT License](LICENSE) &copy; 2026 [shreyansh-deb](https://github.com/shreyansh-deb).
