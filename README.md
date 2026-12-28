<p align="center">
  <img src="crates/prism-app/assets/prism.png" alt="Prism Downloader logo" width="116" />
</p>

<h1 align="center">Prism Downloader</h1>

<p align="center">
  <strong>The fast, open-source, zero-bloat download manager, multi-format extractor &amp; converter built in Rust.</strong><br />
  Dynamic work stealing · Any file format · Streams &amp; torrents · Instant browser takeover · One-click media conversion
</p>

<p align="center">
  <a href="https://github.com/open-sorcerer-lab/prism-downloader/actions">
    <img src="https://img.shields.io/badge/Build-Win%20%7C%20macOS%20%7C%20Linux-22d3ee?style=flat-square" alt="Cross-platform CI" />
  </a>
  <a href="https://github.com/open-sorcerer-lab/prism-downloader/blob/main/LICENSE">
    <img src="https://img.shields.io/badge/License-MIT-f97316?style=flat-square" alt="MIT License" />
  </a>
  <a href="PRIVACY.md">
    <img src="https://img.shields.io/badge/Privacy-Zero%20Tracking-818cf8?style=flat-square" alt="Zero Tracking" />
  </a>
</p>

---

## Install (No Rust Required!)

Regular users **do not** need to install Rust. Grab a ready-to-run build for your OS:

| Platform | Direct Download (Build Artifact) | How to install |
| --- | --- | --- |
| **Windows (x64)** | [**prism-downloader-windows-x64**](https://github.com/open-sorcerer-lab/prism-downloader/actions/runs/52236455280/artifacts/18024764412) | Unzip and run `prism-downloader-setup-windows-x64.exe` (or run `prism-app.exe` directly). |
| **macOS (Apple Silicon)** | [**prism-downloader-macos-arm64**](https://github.com/open-sorcerer-lab/prism-downloader/actions/runs/52232168417/artifacts/18024916734) | Unzip, open `prism-downloader-macos-arm64.dmg`, and drag **Prism Downloader** into **Applications**. |
| **Linux (x64)** | [**prism-downloader-linux-x64**](https://github.com/open-sorcerer-lab/prism-downloader/actions/runs/52236455280/artifacts/18026770696) | Unzip and run `./install.sh` — installs binaries, icon, app menu entry, and Desktop shortcut. |

> *Actions artifact links require signing in to GitHub and expire after 90 days. Once `v0.2.0` is tagged on [**Releases**](https://github.com/open-sorcerer-lab/prism-downloader/releases), permanent public downloads + `SHA256SUMS.txt` appear there.*  
> *First run note: Because builds are currently unsigned, Windows SmartScreen or macOS Gatekeeper may warn on first launch (**More info → Run anyway** on Windows, **Right-click → Open** on macOS).*

### Browser Extension (Chrome / Edge / Brave)
Prism's built-in **2-step Setup Wizard** walks anyone through this in 30 seconds:
1. Click **Open extension folder & copy path** inside Prism's setup wizard (or **Settings**).
2. Open `chrome://extensions` or `edge://extensions` and flip **Developer mode** ON.
3. Click **Load unpacked**, select the `extension/` folder, and you're done!
4. Whenever you click Download in your browser, **Chrome pauses, cancels & removes the duplicate**, **Prism pops straight to the front**, and takes over with live **speed, ETA, and parallel work-stealing chunks**!

---

## Why Prism Downloader?

- **Dynamic Work Stealing (NEW!):** When a fast connection finishes its chunk early, Prism **dynamically splits the slowest remaining chunk in half** and jumps in to help—keeping every single stream maxed out to the very last byte!
- **Downloads Literally Anything:**
  - **Direct HTTP/HTTPS** of any file type (`.mp4`, `.mp3`, `.html`, `.pdf`, `.zip`, `.iso`, anything—even without `Content-Length` or `Range` headers!).
  - **Streaming Media** (`.m3u8`, `.mpd`, YouTube, Vimeo, Twitch, TikTok, etc.) via optional local `yt-dlp`.
  - **Torrents & Magnet Links** (`magnet:?`, `.torrent`) via optional local `aria2c`.
- **Zero-Merge Positioned Writes:** Preallocates one `.part` file and writes chunks directly to their final byte offsets—zero slow post-download part merging!
- **Multi-Format Fast Extraction (NEW!):**
  - **Built-in pure Rust:** parallel multi-threaded **`.zip`** (`rayon`, zip-slip safe), plus **`.tar`**, **`.tar.gz`/`.tgz`**, **`.tar.zst`/`.tzst`**, **`.gz`**, and **`.zst`**.
  - **System fallback:** **`.7z`**, **`.rar`**, **`.tar.xz`**, and **`.tar.bz2`** when `7z` or `tar` is installed.
- **Built-in File & Media Converter (NEW!):**
  - **Images (100% built-in pure Rust, works offline!):** convert between `.png`, `.jpg`, `.webp`, `.gif`, `.bmp`, `.ico`, and `.tiff`.
  - **Audio & Video (via optional `ffmpeg`):** `.mp4 → .mp3`, `.mkv → .mp4`, `.wav → .flac`, `.m4a → .mp3`, `.mp4 → .gif`, and more—right from a single **Convert** menu on completed downloads!
- **Instant Browser Takeover + Live ETA:** Stops Chrome's duplicate download, brings Prism straight to the front, and shows live **MB/s, ETA, stream count, and stolen chunk count**—both in the desktop app and in the extension popup.
- **True Cross-OS Autopilot:** One-time setup, native **system tray** background mode, Desktop shortcut & login autostart across **Windows, macOS, and Linux**.
- **Crash-Safe Resume & SHA-256 Verification:** Atomic `.prism.json` state files + optional integrity verification.

---

## Optional Power-User Helpers
Prism works great **out of the box** for direct downloads, dynamic work stealing, ZIP/TAR/GZ/ZST extraction, and image conversion. To unlock video conversion, streaming sites, or torrents, optionally install:

| Tool | Unlocks | Quick Install |
| --- | --- | --- |
| **`ffmpeg`** | Video/audio conversion (`.mp4 → .mp3`, `.mkv → .mp4`, etc.) | `winget install Gyan.FFmpeg` · `brew install ffmpeg` · `sudo apt install ffmpeg` |
| **`yt-dlp`** | Streaming video downloads (`.m3u8`, YouTube, etc.) | `winget install yt-dlp.yt-dlp` · `brew install yt-dlp` · `pip install yt-dlp` |
| **`aria2c`** | Torrent & `magnet:` downloads | `winget install aria2.aria2` · `brew install aria2` · `sudo apt install aria2` |

*Prism's **Settings** page automatically detects which helpers are ready on your machine.*

---

## CLI Usage
```bash
# Download any URL with dynamic work stealing (default: 8 connections)
prism download https://example.com/large-file.zip -j 8

# Download and automatically extract any supported archive
prism download https://example.com/archive.tar.zst --extract

# Download a video and convert straight to MP3
prism download https://example.com/video.mp4 --convert-to mp3

# Extract an archive (.zip, .tar.gz, .tar.zst, .7z, .rar, ...)
prism extract ./archive.tar.gz -o ./out

# Convert images (built-in) or audio/video (via ffmpeg)
prism convert ./photo.png --to webp
prism convert ./movie.mp4 --to mp3
```

---

## Roadmap
- [x] `prism-core`: async segmented downloader with **dynamic work stealing** + crash-safe resume
- [x] Multi-format extraction (`.zip` parallel, `.tar`, `.tar.gz`, `.tar.zst`, `.gz`, `.zst`, plus `.7z`/`.rar`/`.tar.xz`/`.tar.bz2`)
- [x] Any-format downloads (direct HTTP/HTTPS of any type, streaming via `yt-dlp`, torrents via `aria2c`)
- [x] Built-in pure-Rust image conversion + audio/video conversion via `ffmpeg`
- [x] `prism-app`: native GPU-accelerated GUI (`egui`), system tray autopilot, single-instance guard, live ETA & speed, auto-popup on browser handoff, 2-step Setup Wizard
- [x] `extension/`: Manifest V3 browser extension with instant Chrome takeover, live speed/ETA popup, and context menu for links/video/audio/images
- [x] Cross-OS installers via GitHub Actions (Windows `.exe`, macOS `.dmg`, Linux `install.sh`)
- [ ] In-app pause/resume button per active download row
- [ ] Bandwidth speed limiter & scheduled download queues
- [ ] Free OSS code signing (SignPath Foundation)

---

## Build from Source (Developers Only)
Install Rust via [rustup.rs](https://rustup.rs/), then:

```bash
cargo test --workspace
cargo build --release --workspace
cargo run --release -p prism-app
```

---

## Privacy
Prism Downloader collects **zero telemetry, analytics, or personal data** and communicates only with download hosts you choose and your local bridge (`127.0.0.1:41920`). See the full [Privacy Policy](PRIVACY.md).

## License
MIT — built by [**Open Sorcerer Lab**](https://github.com/open-sorcerer-lab)
