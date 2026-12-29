<p align="center">
  <img src="crates/prism-app/assets/prism.png" alt="Prism Downloader logo" width="116" />
</p>

<h1 align="center">Prism Downloader</h1>

<p align="center">
  <strong>The fast, open-source, zero-bloat download manager, multi-format extractor &amp; converter built in Rust.</strong><br />
  Dynamic work stealing · Any file format · Streams &amp; torrents · Instant browser takeover · One-click media conversion
</p>

<p align="center">
  <a href="README.md"><strong>English</strong></a> ·
  <a href="docs/i18n/README.zh-CN.md">简体中文</a> ·
  <a href="docs/i18n/README.es.md">Español</a> ·
  <a href="docs/i18n/README.ko.md">한국어</a> ·
  <a href="docs/i18n/README.ja.md">日本語</a> ·
  <a href="docs/i18n/README.pt-BR.md">Português</a> ·
  <a href="docs/i18n/README.fr.md">Français</a>
</p>

<p align="center">
  <a href="https://github.com/open-sorcerer-lab/prism-downloader/actions">
    <img src="https://img.shields.io/badge/Build-Win%20%7C%20macOS%20%7C%20Linux-22d3ee?style=flat-square" alt="Cross-platform CI" />
  </a>
  <a href="https://github.com/open-sorcerer-lab/prism-downloader/releases/latest">
    <img src="https://img.shields.io/badge/Release-Latest-34d399?style=flat-square" alt="Latest Release" />
  </a>
  <a href="https://github.com/open-sorcerer-lab/prism-downloader/blob/main/LICENSE">
    <img src="https://img.shields.io/badge/License-MIT-f97316?style=flat-square" alt="MIT License" />
  </a>
  <a href="PRIVACY.md">
    <img src="https://img.shields.io/badge/Privacy-Zero%20Tracking-818cf8?style=flat-square" alt="Zero Tracking" />
  </a>
</p>

---

## See It In Action (Working)

Real test downloading **`archlinux-x86_64.iso` (1.24 GB)** straight from `geo.mirror.pkgbuild.com`:

- **1.24 GB downloaded in ~8 minutes — 13× faster than single-stream `curl`**
- **~27.8 MB RAM** during active multi-stream downloading
- **Live dynamic work stealing** (purple bars `#9*`–`#12*` split slow tails automatically as fast chunks hit `100%`)

### 95% — 12 Parallel Streams (4 Dynamically Stolen)
![Prism Downloader downloading Arch Linux ISO at 95% with 12 streams and 4 dynamically stolen chunks](docs/screenshots/prism-work-stealing.png)

### 83% — Work Stealing Kicking In (`#9*` & `#10*`)
![Prism Downloader at 83% showing dynamically stolen chunks #9* and #10*](docs/screenshots/prism-multistream.png)

### 73% — 8 Balanced Parallel Streams
![Prism Downloader downloading with 8 balanced parallel streams at 2.32 MB/s](docs/screenshots/prism-8-streams.png)

---

## Install (No Rust Required!)

Regular users **do not** need to install Rust. Grab the latest installer for **Windows (x64)**, **macOS (Apple Silicon)**, or **Linux (x64)** — along with `SHA256SUMS.txt` — directly from the Releases page:

<p align="center">
  <a href="https://github.com/open-sorcerer-lab/prism-downloader/releases/latest">
    <img src="https://img.shields.io/badge/Download%20Latest%20Release-Windows%20%7C%20macOS%20%7C%20Linux-22d3ee?style=for-the-badge&logo=github&logoColor=062430" alt="Download Latest Release" />
  </a>
</p>

> *First run note: Because builds are currently unsigned, Windows SmartScreen or macOS Gatekeeper may warn on first launch (**More info → Run anyway** on Windows, **Right-click → Open** on macOS).*

### Browser Extension (Chrome / Edge / Brave)
Prism's built-in **2-step Setup Wizard** walks anyone through this in 30 seconds:
1. Click **Open extension folder & copy path** inside Prism's setup wizard (or **Settings**).
2. Open `chrome://extensions` or `edge://extensions` and flip **Developer mode** ON.
3. Click **Load unpacked**, select the `extension/` folder, and you're done!
4. Whenever you click Download in your browser, **Chrome pauses, cancels & removes the duplicate**, **Prism pops straight to the front**, and takes over with live **speed, ETA, and parallel work-stealing chunks**!

---

## Why Prism Downloader?

- **Dynamic Work Stealing:** When a fast connection finishes its chunk early, Prism **dynamically splits the slowest remaining chunk in half** and jumps in to help—keeping every single stream maxed out to the very last byte.
- **Zero Manual Prerequisites:** No terminal commands or separate installs required!
  - **Built-in pure Rust:** direct downloads with dynamic work stealing, parallel **`.m3u8` (HLS)** streams, **`.zip` / `.7z` / `.tar` / `.tar.gz` / `.tar.zst` / `.tar.xz` / `.tar.bz2` / `.gz` / `.zst` / `.xz` / `.bz2`** extraction, and **image conversion** (`.png`, `.jpg`, `.webp`, `.gif`, `.bmp`, `.ico`, `.tiff`).
  - **Auto-fetched on first use (with user consent dialog, no CMD window):** `ffmpeg` (video/audio conversion & `yt-dlp` muxing), `yt-dlp` (YouTube/Vimeo/TikTok, preferring H.264/AAC MP4 for smooth playback), and `aria2c` (torrents/magnet on Windows).
- **Downloads Literally Anything:** Direct HTTP/HTTPS of any file type (including `POST` form downloads and browser session-cookie handoffs), HLS `.m3u8` streams, video pages, and torrents/magnet links.
- **Zero-Merge Positioned Writes:** Preallocates one `.part` file and writes chunks directly to their final byte offsets—no slow post-download part merging.
- **Instant Browser Takeover + Live Chunk Map:** Stops Chrome's duplicate download, brings Prism straight to the front, and shows live **MB/s, ETA, unified chunk map, and per-chunk progress bars**—both in the desktop app and in the extension popup.
- **True Cross-OS Autopilot & Low Resource Use:** One-time setup, native **system tray** background mode, close confirmation while downloads are active, Desktop shortcut, login autostart, and optimized UI repainting across **Windows, macOS, and Linux**.
- **Crash-Safe Resume & SHA-256 Verification:** Atomic `.prism.json` state files + optional integrity verification.

---

## CLI Usage
```bash
# Download any URL with dynamic work stealing (default: 8 connections)
prism download https://example.com/large-file.zip -j 8

# Download and automatically extract any supported archive
prism download https://example.com/archive.tar.zst --extract

# Download a video and convert straight to MP3
prism download https://example.com/video.mp4 --convert-to mp3

# Extract an archive (.zip, .7z, .tar.gz, .tar.zst, .tar.xz, .tar.bz2, ...)
prism extract ./archive.tar.gz -o ./out

# Convert images (built-in) or audio/video (via auto-fetched ffmpeg)
prism convert ./photo.png --to webp
prism convert ./movie.mp4 --to mp3
```

---

## Roadmap
- [x] `prism-core`: async segmented downloader with **dynamic work stealing** + crash-safe resume
- [x] Browser session-cookie forwarding, `POST` form download replay, and HTML challenge guard
- [x] Pure-Rust multi-format extraction (`.zip`, `.7z`, `.tar`, `.tar.gz`, `.tar.zst`, `.tar.xz`, `.tar.bz2`, `.gz`, `.zst`, `.xz`, `.bz2`)
- [x] Any-format downloads (direct HTTP/HTTPS, native parallel `.m3u8` HLS, `yt-dlp` with H.264/AAC MP4 preference, `aria2c` torrents)
- [x] Built-in pure-Rust image conversion + audio/video conversion via auto-fetched `ffmpeg`
- [x] `prism-app`: native GPU-accelerated GUI (`egui`), live chunk map & per-chunk bars, system tray autopilot, close confirmation when active, low-CPU repainting, single-instance guard, 2-step Setup Wizard
- [x] `extension/`: Manifest V3 browser extension with instant Chrome takeover and live speed/ETA/chunk popup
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
