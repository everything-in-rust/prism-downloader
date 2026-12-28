# Privacy Policy — Prism Downloader

**Effective date:** December 27, 2026  
**Publisher:** Open Sorcerer Lab (`https://github.com/open-sorcerer-lab`)  
**Applies to:** `prism-app` (desktop application), `prism-cli` (command-line tool), and the Prism Downloader browser extension (Manifest V3).

---

## Summary

Prism Downloader is built to run **entirely on your own device**. We do not operate tracking servers, do not collect analytics or telemetry, do not display ads, and do not sell, rent, or share any user data.

---

## 1. Data We Collect

**We do not collect any personal data.** Specifically, Prism Downloader does **not** send any of the following to Open Sorcerer Lab or any third-party analytics/ad service:

- Browsing history or visited URLs
- Downloaded URLs, filenames, or file contents
- IP addresses, device identifiers, or crash reports
- Usage statistics, feature metrics, or telemetry

---

## 2. Data Stored Locally on Your Device

To provide its core features, Prism Downloader stores small configuration and resume files locally:

### Desktop App (`prism-app`)
- **Configuration file:** Stored locally in your user profile directory (for example, `%APPDATA%\PrismDownloader\config.json` on Windows, or `~/.config/prism-downloader/config.json` on Linux). It contains only your preferences:
  - `setup_complete` and `autopilot_enabled`
  - `download_dir` (your chosen save folder)
  - `connections` (number of parallel download streams)
  - `auto_extract_zip`
  - `auto_start_on_login`
- **Optional autostart shortcut (Windows):** If you enable *"Start Prism silently when Windows opens"*, the app creates a shortcut at `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\Prism Downloader.url`. Disabling the option removes it.
- **In-progress download history:** Kept in memory while `prism-app` is running and cleared when you close the app.

### Download Engine (`prism-core` / `prism-cli`)
- **Temporary `.part` and `.prism.json` sidecar files:** While a segmented download is active, Prism writes a `.part` file and a `.prism.json` state file (containing the source URL, output path, total byte size, optional `ETag`, and per-segment byte counts) in your download folder so downloads can safely resume after interruption. Both files are removed/renamed automatically when the download finishes.

### Browser Extension (Manifest V3)
- **Extension rules (`chrome.storage.sync`):** Stores your one-time setup preferences (whether setup is complete, autopilot toggle, minimum download size, chunk count, allowed file-type groups, and auto-extract setting). If you are signed in to your browser account, your browser vendor (e.g., Google Chrome, Microsoft Edge) may sync those preference values across your devices according to their own privacy policy. Prism itself never receives them.

---

## 3. Network Communication

Prism Downloader makes only two types of network requests:

1. **Direct downloads from hosts you choose:** When you download a file (manually or via browser handoff), `prism-core` connects directly from your device to that file's server over HTTP/HTTPS. That destination server receives standard HTTP request data (your IP address, requested URL/byte range, and the `PrismDownloader/0.1.0` user agent), governed by that server's own privacy policy.
2. **Localhost browser-to-desktop bridge (`http://127.0.0.1:41920`):** The browser extension communicates strictly with `prism-app` on your own machine's loopback address (`127.0.0.1`) to:
   - Check whether the desktop app is running and autopilot is enabled (`/api/health`, `/api/config`)
   - Display active download progress in the extension popup (`/api/downloads`)
   - Hand off matching download URLs, suggested filenames, and referrer URLs (`POST /api/downloads`)

This bridge listens only on `127.0.0.1` and is not accessible from the public internet.

---

## 4. Browser Extension Permissions

Each Manifest V3 permission is used solely for its stated feature:

| Permission | Purpose |
| --- | --- |
| `downloads` | Detect browser downloads that match your configured size/file-type rules and hand them off to `prism-app` (or leave them in the browser if Prism is offline or paused). |
| `contextMenus` | Provide the right-click **"Download with Prism"** menu item on links, videos, audio, images, and pages. |
| `storage` | Save your one-time autopilot rules locally via `chrome.storage.sync`. |
| `notifications` | Show a local confirmation notification when you manually send a link via the context menu. |
| `http://127.0.0.1:41920/*` | Communicate exclusively with the local `prism-app` desktop bridge on your computer. |

---

## 5. How We Use and Share Data

- **Use:** Local configuration, rule matching, and resume state are used exclusively to execute your downloads and extract archives on your device.
- **Sharing:** We never share, sell, or transfer user data to third parties. The project contains no third-party SDKs, ad networks, or tracking libraries.

---

## 6. Data Retention and Deletion

You have full control over all data stored by Prism Downloader. To delete everything:

1. **Desktop settings:** Open **Settings → Open config folder** in `prism-app` and delete the `PrismDownloader` folder (or `%APPDATA%\PrismDownloader\config.json` on Windows / `~/.config/prism-downloader/config.json` on Linux).
2. **Autostart shortcut (Windows):** Uncheck *"Start Prism silently when Windows opens"* in Settings, or delete `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\Prism Downloader.url`.
3. **Partial download state:** Delete any leftover `*.part` or `*.prism.json` files in your download folder.
4. **Browser extension data:** Remove the Prism Downloader extension from your browser (`chrome://extensions` / `edge://extensions`), which clears its stored settings.

---

## 7. Security

- Downloads use **TLS** (`rustls`) for HTTPS connections.
- Parallel ZIP extraction enforces path-traversal ("zip-slip") protection via `enclosed_name`.
- Optional **SHA-256** verification is supported in `prism-core` / `prism-cli`, and official GitHub Releases publish `SHA256SUMS.txt` checksums.
- All source code is open and auditable under the MIT License at `https://github.com/open-sorcerer-lab/prism-downloader`.

---

## 8. Children's Privacy

Prism Downloader does not collect personal information from anyone, including children under 13.

---

## 9. Changes to This Policy

If a future version changes how data is handled (for example, adding optional features), we will update this document and the **Effective date** at the top of the file. Changes are tracked publicly in the repository's Git commit history.

---

## 10. Contact

For privacy questions, security reports, or feedback, please open an issue at:  
**https://github.com/open-sorcerer-lab/prism-downloader/issues**
