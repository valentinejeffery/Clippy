# Personal Clippy (Pure Rust Desktop Assistant)

A lightweight, pure-Rust reboot of classic Microsoft Clippy — floating transparently above your Windows desktop with zero Electron/WebView overhead.

## Features

- **Animated Vector Clippy**: Custom procedural paperclip rendered in pure Rust (`egui`/`eframe`) with metallic sheen, cursor-tracking eyes, natural blinking, expressive eyebrows, and 8 animation moods (Idle, Alert with lightbulb, Thinking, Writing with notepad, Focusing with glasses & progress ring, Celebrating with confetti, Sleeping with floating Zs, Curious).
- **Frameless Floating Window**: Transparent, always-on-top, draggable anywhere on screen, collapses cleanly down to just Clippy when you close the speech bubble, and includes a right-click menu.
- **Classic '97 Parchment Speech Bubble**: Interactive blue-bulleted quick actions and a local natural-command bar (`timer 25m`, `remind 10m stretch`, `note ...`, `calc 1920/16*9`, `uuid`, `time`, `joke`, `party`, `sleep`, `help`).
- **Productivity Tools (Auto-Saved Locally)**:
  - **Notes & Todos** with check-off confetti celebrations + persistent multi-line **Scratchpad** with one-click clipboard paste/copy.
  - **Focus Timers & Reminders** with Pomodoro presets, custom durations, Windows chime (`MessageBeep`), and focus-mode progress ring.
- **Native Windows Context Awareness**:
  - **Active Window Watcher** (Win32 `GetForegroundWindow` + process name) reacts politely with cooldowns when you're writing, coding (including Rust!), in a terminal, or drifting onto YouTube/Reddit during an active focus timer.
  - **Smart Clipboard Inspector** detects JSON (one-click pretty-print & minify), hex colors (live swatch + RGB conversion), math expressions (auto-evaluates!), URLs, stack traces/errors, and long text stats, plus an in-memory session clipboard history.
  - **Idle Detection** (`GetLastInputInfo`) lets Clippy gently fall asleep when you step away.

## Running on Windows

### Option 1: Windows Installer (NSIS — Recommended)
Download and run [`installer/PersonalClippy-Setup.exe`](installer/PersonalClippy-Setup.exe) (published by `valentinejeffery`) to install Personal Clippy with Start Menu & optional Desktop / auto-start shortcuts and a clean uninstaller.

To rebuild the NSIS installer from source (requires `x86_64-pc-windows-gnu` + `makensis`):

```bash
cargo build --release --target x86_64-pc-windows-gnu
makensis installer/personal-clippy.nsi
# Output: installer/PersonalClippy-Setup.exe
```

### Option 2: Build natively with Cargo
Make sure you have [Rust](https://rustup.rs/) installed on Windows, then:

```powershell
cargo run --release
```

Or build the standalone `.exe`:

```powershell
cargo build --release
# Output: target\release\personal-clippy.exe
```

### Option 3: Cross-compiled Windows binary
If built from Linux with `x86_64-pc-windows-gnu`:

```bash
cargo build --release --target x86_64-pc-windows-gnu
# Output: target/x86_64-pc-windows-gnu/release/personal-clippy.exe
```

### Optional: Launch Automatically on Windows Login

```powershell
.\scripts\toggle-startup.ps1          # Enable auto-start
.\scripts\toggle-startup.ps1 -Remove  # Disable auto-start
```

## Where Data Is Saved

Notes, scratchpad text, reminders, and preferences are saved automatically as JSON to:
- **Windows**: `%APPDATA%\personal\personal-clippy\config\state.json`
- **Linux**: `~/.config/personal-clippy/state.json`
