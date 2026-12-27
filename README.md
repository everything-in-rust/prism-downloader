# Prism Downloader

A fast, lightweight, open-source download manager and archive extractor written in **Rust**.

## Features (v0.1 Foundation)
- **Multi-connection segmented downloads** using HTTP `Range` requests (`tokio` + `reqwest`)
- **Zero-merge positioned writes**: preallocates the destination file and writes chunks directly to their final offsets (no slow post-download part merging)
- **Crash-safe resume**: tracks per-chunk progress in a `.prism.json` sidecar file
- **Graceful fallback**: automatically uses single-stream download if a server doesn't support byte ranges or `Content-Length`
- **Fast archive extraction**: multi-threaded ZIP extraction with zip-slip path safety checks
- **Optional SHA-256 verification** after download

## Roadmap
- [x] `prism-core`: async segmented downloader + resumable state + ZIP extractor
- [x] `prism-cli`: command-line interface with live progress bars
- [x] `prism-app`: native Rust desktop GUI (`egui`/`eframe`) + local HTTP bridge (`127.0.0.1:41920`)
- [x] `extension/`: Manifest V3 browser extension (Chrome/Edge/Brave) with auto-intercept & popup UI
- [ ] Dynamic work-stealing (split slowest remaining chunk when a worker finishes early)
- [ ] `.7z` and `.tar.zst` streaming extraction

## Prerequisites
Install Rust via [rustup.rs](https://rustup.rs/), then:

```bash
cargo build --release
```

## Usage

### Desktop App (with browser extension bridge)
```bash
cargo run --release -p prism-app
```
This launches the native desktop GUI and starts the local bridge on `http://127.0.0.1:41920`.

### Browser Extension (Chrome / Edge / Brave)
1. Open `chrome://extensions` (or `edge://extensions`).
2. Enable **Developer mode**.
3. Click **Load unpacked** and select the `extension/` folder.
4. Keep `prism-app` running—browser downloads will automatically hand off to Prism (and gracefully fall back to the browser when `prism-app` is closed).

### CLI
```bash
# Multi-connection download (default: 8 connections)
cargo run --release -p prism-cli -- download https://example.com/large-file.zip -j 8

# Download and automatically extract ZIP after completion
cargo run --release -p prism-cli -- download https://example.com/archive.zip --extract

# Extract an existing ZIP archive fast
cargo run --release -p prism-cli -- extract ./archive.zip -o ./out
```

## Privacy
Prism Downloader collects **zero telemetry, analytics, or personal data** and communicates only with download hosts you choose and your local bridge (`127.0.0.1:41920`). See the full [Privacy Policy](PRIVACY.md).

## License
MIT
