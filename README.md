<div align="center">
  <img src="assets/icon.png" alt="DuskCord icon" width="96" />
  <h1>DuskCord</h1>
  <p><strong>A free, lightweight native Rust desktop shell for Discord with a dusk ambient glass theme and global Push to Talk / Push to Mute.</strong></p>
  <p>Built with <strong>Win32 + Direct2D/DirectWrite/WIC + WebView2 COM</strong> — tiny ~1.0 MB binary, full official Discord web compatibility (no Nitro required).</p>
</div>

---

## Features

- **Dusk Ambient Glass Themes** (live-switchable via the `✦` titlebar button, no reload required):
  - **Dusk Ember** (default): Warm obsidian base with olive-umber & burnt-terracotta ambient glow, frosted glass surfaces, rounded pills, thin scrollbars, and coral-amber accents.
  - **Dusk Midnight**: Deep frosted navy/indigo glass.
  - **Dusk Rose**: Warm espresso & muted rose-burgundy glass.
  - **Dusk Classic**: Minimal dark glass with classic blurple.
- **Single Unified Titlebar**: Hides Discord Visual Refresh's redundant top bar so only DuskCord's native frameless Direct2D titlebar shows (with Windows 11 DWM rounded corners, Aero Snap, Per-Monitor DPI, unread badge, channel pill, and live RAM indicator).
- **Global Native Voice Gate (`PTT` / `PTM`) — No Beep**:
  - Works system-wide while playing fullscreen games via Win32 `GetAsyncKeyState` (no low-level keyboard hook).
  - Supports keyboard keys **and Mouse 4 / Mouse 5 / Middle Click**.
  - **Push to Talk (`PTT`)** and **Push to Mute (`PTM`)** modes with configurable release delay (`0 / 150 / 300 / 500 ms`).
  - Uses a silent WebRTC `MediaStreamTrack` gate — zero annoying Discord mute/unmute bleep sound! *(Keep Discord's own Input Mode on **Voice Activity**.)*
- **Memory & Performance Tools** (`Shift+Esc` or click the RAM pill):
  - Live per-process working set breakdown (`DuskCord Main UI`, `Chromium Host`, `Discord Renderer`, `GPU Process`, `Audio / Network`).
  - **Manual `Trim RAM` button** + optional **Auto-trim RAM when minimized** (`K32EmptyWorkingSet`).
- **Full Online Discord Compatibility**:
  - Login with QR / Email / 2FA, DMs, servers, voice, video, screen share, and OAuth popups in native popup windows.
  - Switch between **Stable**, **PTB**, and **Canary** channels.
  - Isolated profile stored in `%APPDATA%\DuskCord\Chromium` (never touches `%LOCALAPPDATA%\Discord`).
- **Clean Close & System Tray**: `close_to_tray` defaults to `false` so clicking `×` exits cleanly (toggleable in Settings).

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+R` / `F5` | Reload Discord |
| `Ctrl+Shift+R` / `Ctrl+F5` | Hard reload (bypass cache) |
| `Alt+H` | Go to Home (`@me`) |
| `Shift+Esc` | Open Performance & RAM Monitor (`Trim RAM`) |
| `Ctrl+Shift+,` | Open DuskCord Settings (preserves Discord's `Ctrl+,`) |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |
| `F11` | Toggle fullscreen |
| `F12` / `Ctrl+Shift+I` | Open DevTools |

## Build from Source (Windows)

Requires the Rust MSVC toolchain and Microsoft Edge WebView2 Runtime (pre-installed on Windows 11 / 10).

```powershell
git clone https://github.com/biwhere/DuskCord.git
cd DuskCord
cargo build --release
```

Compiled binary: `target\release\duskcord.exe`.

## Notes

- DuskCord wraps the official Discord web client (`https://discord.com/app`) in Windows' built-in Chromium WebView2 runtime. It never extracts, reads, or uses private user tokens from the official Discord desktop installation.
- Binary size is **~1.0 MB** on disk (compared to ~480 MB Electron / ~714 MB Phoenix bundles); runtime RAM during voice calls depends on WebView2/Chromium's active Discord session and can be trimmed via the Performance panel or minimized auto-trim.
- Not affiliated with or endorsed by Discord Inc.

## License

[MIT](LICENSE)
