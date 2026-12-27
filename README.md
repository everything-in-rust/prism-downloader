<p align="center">
  <img src="crates/prism-app/assets/prism.png" alt="Prism Downloader logo" width="112" />
</p>

<h1 align="center">Prism Downloader</h1>

<p align="center">
  Fast, lightweight, open-source IDM alternative written in <strong>Rust</strong>.<br />
  Multi-connection segmented downloads, parallel ZIP extraction, system tray autopilot, and a Manifest V3 browser extension.
</p>

---

## Install (No Rust Required!)

Regular users **do not** need to install Rust. Download directly from the latest release (verify integrity with [`SHA256SUMS.txt`](https://github.com/everything-in-rust/prism-downloader/releases/latest/download/SHA256SUMS.txt)):

| Platform | Direct Download (Build Artifact) | How to install |
| --- | --- | --- |
| **Windows (x64)** | [**prism-downloader-windows-x64**](https://github.com/everything-in-rust/prism-downloader/actions/runs/52100381732/artifacts/17973000912) | Unzip and run `prism-downloader-setup-windows-x64.exe` (or run `prism-app.exe` directly). |
| **macOS (Apple Silicon)** | [**prism-downloader-macos-arm64**](https://github.com/everything-in-rust/prism-downloader/actions/runs/52100381732/artifacts/17972990371) | Unzip, open `prism-downloader-macos-arm64.dmg`, and drag **Prism Downloader** into **Applications**. |
| **Linux (x64)** | [**prism-downloader-linux-x64**](https://github.com/everything-in-rust/prism-downloader/actions/runs/52100381732/artifacts/17972083909) | Unzip and run `./install.sh` — installs binaries, icon, app menu entry, and Desktop shortcut. |

*Note: GitHub Actions artifact links require signing in to GitHub and expire after 90 days. Once `v0.1.0` is published on [**Releases**](https://github.com/everything-in-rust/prism-downloader/releases), public one-click downloads will be available there.*

> **First run note:** Because builds are currently unsigned, Windows SmartScreen or macOS Gatekeeper may show a warning on first launch. Click **More info → Run anyway** (Windows) or **Right-click → Open** (macOS). Checksums are published in `SHA256SUMS.txt` on every release.

### Browser Extension (Chrome / Edge / Brave)
1. Open `chrome://extensions` (or `edge://extensions`).
2. Enable **Developer mode**.
3. Click **Load unpacked** and select the `extension/` folder included with Prism Downloader.
4. A one-time setup tab opens automatically—pick your minimum download size, chunk count, and file types, then click **Enable Autopilot**.

---

## Features
- **One-time setup → Autopilot:** Configure once, then close the window—Prism stays quietly in the **system tray** (Windows, macOS, Linux) and catches matching browser downloads automatically.
- **Multi-connection segmented downloads:** Splits files via HTTP `Range` requests (`tokio` + `reqwest`) with graceful single-stream fallback.
- **Zero-merge positioned writes:** Preallocates the destination file and writes chunks directly to their final offsets—no slow post-download part merging.
- **Crash-safe resume:** Tracks per-chunk progress in a `.prism.json` sidecar file.
- **Parallel ZIP extraction:** Multi-threaded extraction via `rayon` with zip-slip path safety checks.
- **Optional SHA-256 verification:** Built into `prism-core` and `prism-cli`.

---

## Roadmap
- [x] `prism-core`: async segmented downloader + resumable state + parallel ZIP extractor
- [x] `prism-cli`: command-line interface with live progress bars
- [x] `prism-app`: native Rust desktop GUI (`egui`/`eframe`), system tray, cross-OS autostart & Desktop shortcuts, local bridge (`127.0.0.1:41920`)
- [x] `extension/`: Manifest V3 browser extension with one-time rule setup & live popup
- [x] Cross-OS installers via GitHub Actions (Windows `.exe`, macOS `.dmg`, Linux `install.sh`)
- [ ] Dynamic work-stealing (split slowest remaining chunk when a worker finishes early)
- [ ] `.7z` and `.tar.zst` streaming extraction

---

## CLI Usage
```bash
# Multi-connection download (default: 8 connections)
prism download https://example.com/large-file.zip -j 8

# Download and automatically extract ZIP after completion
prism download https://example.com/archive.zip --extract

# Extract an existing ZIP archive fast
prism extract ./archive.zip -o ./out
```

---

## Build from Source (Developers Only)
Only needed if you want to compile Prism yourself. Install Rust via [rustup.rs](https://rustup.rs/), then:

```bash
cargo build --release --workspace
cargo run --release -p prism-app
```

---

## Privacy
Prism Downloader collects **zero telemetry, analytics, or personal data** and communicates only with download hosts you choose and your local bridge (`127.0.0.1:41920`). See the full [Privacy Policy](PRIVACY.md).

## License
MIT
