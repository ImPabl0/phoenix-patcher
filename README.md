<p align="center">
  <img src="logo.svg" width="140" alt="Phoenix Patcher logo">
</p>

<h1 align="center">Phoenix Patcher</h1>

<p align="center">
  <strong>Discord Phoenix Access Unlocker</strong><br>
  Bypass the experiment gate on Discord's Phoenix (native) client &mdash; no more waiting for rollout.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/platform-Windows%20x86__64-blue" alt="Windows x86_64">
  <img src="https://img.shields.io/badge/rust-2021-orange" alt="Rust 2021 edition">
  <img src="https://img.shields.io/github/v/release/ImPabl0/phoenix-patcher?label=release&color=blueviolet" alt="Release">
  <img src="https://img.shields.io/github/license/ImPabl0/phoenix-patcher" alt="License">
</p>

---

## What is this?

Discord is rebuilding its desktop app on a new native stack codenamed **Phoenix**. Access is gated behind server-side experiment flags (`phoenix-app-access`), so even if your install ships with the Phoenix binary, you may not be able to use it yet.

**Phoenix Patcher** patches `Discord.exe` in-place to make the experiment gate functions always return `true`, unlocking the Phoenix experience immediately.

## How it works

1. **Locates** your Discord Phoenix installation (`%LOCALAPPDATA%\Discord\phoenix-*`)
2. **Creates a backup** (`Discord.exe.bak`) before touching anything
3. **Parses** the PE64 headers and `.pdata` exception directory
4. **Scans** read-only sections for `phoenix-app-access` experiment gate strings
5. **Traces** RIP-relative references (LEA/MOV) in `.text` back to the containing functions
6. **Patches** each gate function's prologue to `mov al, 1; ret` (`B0 01 C3`)
7. **Verifies** every patch was applied correctly before writing

The patch is minimal (3 bytes per function) and fully reversible via the built-in restore button.

## Screenshot

<p align="center">
  <picture>
    <img src="https://github.com/user-attachments/assets/placeholder" width="420" alt="Phoenix Patcher UI">
  </picture>
</p>

> The app has a custom Discord-themed GUI built with [egui](https://github.com/emilk/egui) &mdash; no terminal needed.

## Installation

### Download

Grab the latest `phoenix-patcher.exe` from the [**Releases**](https://github.com/ImPabl0/phoenix-patcher/releases) page.

### Build from source

```bash
git clone https://github.com/ImPabl0/phoenix-patcher.git
cd phoenix-patcher
cargo build --release
```

The binary will be at `target/release/phoenix-patcher.exe`.

**Requirements:** Rust 1.70+ (2021 edition)

## Usage

1. **Close Discord** completely (system tray too)
2. Run `phoenix-patcher.exe`
3. The app auto-detects your Phoenix installation
4. Click **Patch Discord**
5. Restart Discord

### Restoring the original binary

Click **Restore Backup** in the patcher &mdash; it copies `Discord.exe.bak` back over the patched file. You can also restore manually:

```powershell
copy "$env:LOCALAPPDATA\Discord\phoenix-<version>\Discord.exe.bak" `
     "$env:LOCALAPPDATA\Discord\phoenix-<version>\Discord.exe"
```

## Project structure

```
src/
  main.rs      Entry point, window setup, icon rendering
  app.rs       egui app: UI, state machine, patcher thread
  discord.rs   Discord Phoenix installation detection
  patcher.rs   Core patching engine (string scan, xref tracing, patch/verify)
  pe.rs        Minimal PE64 parser (sections, .pdata, RVA resolution)
logo.svg       Application logo
```

## FAQ

**Will this break after a Discord update?**
Discord updates replace the `phoenix-*` folder with a new version, so you'll need to re-patch after each update.

**Is this detectable?**
The patch modifies the local `Discord.exe` binary. Use at your own discretion.

**What if Phoenix isn't found?**
Make sure Discord is installed and you have a `phoenix-*` folder inside `%LOCALAPPDATA%\Discord\`. The patcher picks the latest version automatically.

## Disclaimer

This tool is provided for educational and research purposes. Use it at your own risk. The author is not affiliated with Discord and assumes no responsibility for any consequences of using this software.

## License

This project is open source. See the repository for license details.
