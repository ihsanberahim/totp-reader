# TOTP Reader (Google Authenticator Replacement for PC)

A lightweight, standalone, offline Two-Factor Authentication (TOTP) application built in pure Rust. Replaces the Google Authenticator mobile app on Windows and macOS without using Node.js or Electron.

## ✨ Features

- **Self-Contained & Fast**: Built with Rust, compiled to a single standalone executable (~5.8 MB). No Node.js, no runtime dependencies.
- **QR Code Scanner**: Scan QR images directly or select image files to import standard `otpauth://` 2FA accounts.
- **Graphical User Interface (GUI)**:
  - Clean modern dark-theme card view.
  - Large, readable TOTP digits with spacing (e.g. `123 456`).
  - Animated countdown timer bar (30-second window) with real-time color cues (green → yellow → red).
  - One-click copy with instant visual feedback ("✓ Copied!"). Clicking the code digits directly also copies to clipboard.
  - Native file picker to scan any QR image file (`.png`, `.jpg`, `.jpeg`, `.bmp`, `.webp`).
  - Manual secret addition form with validation.
- **Command Line Interface (CLI)**:
  - Print current code to stdout for terminal use or scripts.
  - Copy directly to the system clipboard from the command line.
  - Live interactive terminal watch mode with countdown progress bar.
- **Multi-Account Storage**:
  - Saved locally in `accounts.json` (portable in current folder, or `%APPDATA%\totp-reader\accounts.json` on Windows and `~/Library/Application Support/totp-reader/accounts.json` on macOS).
  - Completely offline with zero telemetry or network calls.

---

## 📥 Downloads & Installation

No build tools or command line knowledge required! Download the pre-compiled binary for your system directly from the [GitHub Releases](https://github.com/ihsanberahim/totp-reader/releases):

- **Windows**: Download `totp-reader-windows-x86_64.zip`, extract, and launch `totp-reader.exe`.
- **macOS**: No prebuilt download yet. Build `TOTP Reader.app` from source in one command, see [Running on macOS](#-running-on-macos).
- **Linux**: Download `totp-reader-linux-x86_64.tar.gz`.

### ⚡ 1-Click CLI & AI Agent Integration
To use `totp-reader` from your terminal or allow AI coding agents (Antigravity, Claude Code, Cursor) to read 2FA codes automatically:
1. Open the app GUI.
2. Click the **"⚡ Install CLI"** button in the header bar.
3. The app automatically copies the binary to your user directory, registers it into your user `PATH`, and installs the AI Agent Skill (`SKILL.md`) into your global agent directories (`~/.gemini/antigravity/skills` & `~/.claude/skills`).
   - On macOS/Linux the binary goes to `~/.local/bin`, and if that folder is not on your `PATH` yet, a line is added to your shell profile (`~/.zshrc` for zsh, the macOS default). Open a new terminal afterwards.

---

## 🍎 Running on macOS

Requirements: the Rust toolchain (`brew install rust`, or [rustup](https://rustup.rs)).

```bash
scripts/build-macos-app.sh
open "target/macos/TOTP Reader.app"
```

The script builds a release binary, wraps it in `target/macos/TOTP Reader.app` (ad-hoc signed), and also writes `target/macos/totp-reader-macos-<arch>.tar.gz` for sharing. Drag the app into `/Applications` to keep it.

- **CLI on macOS**: click **⚡ Install CLI** in the app (or run `totp-reader --install`), then open a new terminal and use `totp-reader --code` etc. The app and the CLI share the same accounts in `~/Library/Application Support/totp-reader/`.
- **Without the app bundle**: `cargo run --release` opens the GUI, and `cargo run --release -- --list` runs the CLI.
- **Copied to another Mac?** The app is not notarized, so Gatekeeper blocks it on first launch. Open it once, then go to **System Settings → Privacy & Security** and click **Open Anyway**.

---

## 🚀 How to Run

### 1. Graphical Interface (GUI)
Simply run or double-click:
```powershell
.\totp-reader.exe
```

### 2. Command Line Usage
```powershell
# Copy current code directly to clipboard:
.\totp-reader.exe --copy

# Print current code to console:
.\totp-reader.exe --code
# Or filter by account name:
.\totp-reader.exe --code Example

# Live interactive terminal watch mode:
.\totp-reader.exe --watch

# List all saved accounts and current codes:
.\totp-reader.exe --list

# Scan a new QR image:
.\totp-reader.exe --scan "path\to\qr.png"

# Add account manually:
.\totp-reader.exe --add <Issuer> <AccountName> <Base32Secret>

# Show help:
.\totp-reader.exe --help
```

---

## 🔒 Example Account Configuration

- **Issuer**: `Example`
- **Account**: `user@example.com`
- **Secret**: `JBSWY3DPEHPK3PXP` (Base32 encoded)
- **Algorithm**: `SHA-1`
- **Digits**: `6`
- **Period**: `30` seconds

---

## 🛠 Building from Source

Requirements: Rust toolchain (already installed).

```powershell
cargo test            # Runs all RFC 6238 unit tests and QR reader tests
cargo build --release # Produces target\release\totp-reader.exe (target/release/totp-reader on macOS/Linux)
scripts/build-macos-app.sh  # macOS only: builds target/macos/TOTP Reader.app
```
