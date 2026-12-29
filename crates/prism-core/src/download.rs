use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::header::{
    ACCEPT_ENCODING, ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE, COOKIE, ETAG,
    RANGE, REFERER,
};
use reqwest::{Client, StatusCode};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use tokio::task::JoinSet;
use tracing::{debug, info, warn};

use crate::error::{PrismError, Result};
use crate::state::{DownloadState, SegmentState};
use crate::tools;

/// Callback used by CLI or GUI frontends to display overall progress.
pub type ProgressCallback = Arc<dyn Fn(u64, Option<u64>) + Send + Sync>;

/// Snapshot of a single active/completed download chunk for live UI rendering.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SegmentProgress {
    pub id: usize,
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
    pub total: u64,
    pub stolen: bool,
    /// Optional human-readable stream label (e.g. "video 137", "audio 140", "stream 1").
    pub label: Option<String>,
}

/// Callback reporting the live state of every download chunk.
pub type SegmentsCallback = Arc<dyn Fn(Vec<SegmentProgress>) + Send + Sync>;

#[derive(Clone)]
pub struct DownloadOptions {
    pub url: String,
    pub output_path: Option<PathBuf>,
    pub connections: usize,
    pub min_segment_size: u64,
    pub max_retries: usize,
    pub expected_sha256: Option<String>,
    pub referrer: Option<String>,
    /// Cookie header forwarded by the browser extension for session-protected downloads.
    pub cookies: Option<String>,
    /// HTTP method used for browser handoffs (GET by default, POST for form-based downloads).
    pub method: String,
    /// Request body when `method` is POST.
    pub body: Option<String>,
    /// Content-Type header for POST request bodies.
    pub content_type: Option<String>,
    pub allow_helper_install: bool,
    pub progress: Option<ProgressCallback>,
    pub segments_progress: Option<SegmentsCallback>,
}

fn is_post_method(method: &str) -> bool {
    method.eq_ignore_ascii_case("POST")
}

fn with_request_spec(
    mut builder: reqwest::RequestBuilder,
    method: &str,
    body: Option<&str>,
    content_type: Option<&str>,
) -> reqwest::RequestBuilder {
    if is_post_method(method) {
        if let Some(ct) = content_type.map(str::trim).filter(|s| !s.is_empty()) {
            if let Ok(val) = reqwest::header::HeaderValue::from_str(ct) {
                builder = builder.header(CONTENT_TYPE, val);
            }
        }
        builder = builder.body(body.unwrap_or("").to_string());
    }
    builder
}

impl std::fmt::Debug for DownloadOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DownloadOptions")
            .field("url", &self.url)
            .field("output_path", &self.output_path)
            .field("connections", &self.connections)
            .field("min_segment_size", &self.min_segment_size)
            .field("max_retries", &self.max_retries)
            .field("expected_sha256", &self.expected_sha256)
            .field("referrer", &self.referrer)
            .field("cookies", &self.cookies.as_ref().map(|_| "<redacted>"))
            .field("method", &self.method)
            .field("body", &self.body.as_ref().map(|_| "<redacted>"))
            .field("content_type", &self.content_type)
            .field("allow_helper_install", &self.allow_helper_install)
            .field("progress", &self.progress.as_ref().map(|_| "<callback>"))
            .field(
                "segments_progress",
                &self.segments_progress.as_ref().map(|_| "<callback>"),
            )
            .finish()
    }
}

impl DownloadOptions {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            output_path: None,
            connections: 8,
            min_segment_size: 512 * 1024, // 512 KiB minimum per segment / work-steal split
            max_retries: 4,
            expected_sha256: None,
            referrer: None,
            cookies: None,
            method: "GET".to_string(),
            body: None,
            content_type: None,
            allow_helper_install: true,
            progress: None,
            segments_progress: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DownloadResult {
    pub output_path: PathBuf,
    pub bytes_written: u64,
    pub used_segments: usize,
    pub stolen_segments: usize,
    pub sha256: Option<String>,
}

#[derive(Debug)]
struct RemoteMeta {
    final_url: String,
    total_size: Option<u64>,
    supports_ranges: bool,
    etag: Option<String>,
    suggested_filename: Option<String>,
    content_type: Option<String>,
    is_html: bool,
    html_error_reason: Option<String>,
}

/// Result of inspecting a URL before handing it to the download engine.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ProbeInfo {
    pub downloadable: bool,
    pub reason: Option<String>,
    pub final_url: String,
    pub suggested_filename: Option<String>,
    pub content_type: Option<String>,
    pub total_size: Option<u64>,
    pub supports_ranges: bool,
    pub is_html: bool,
}

const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn build_client(opts: &DownloadOptions) -> Result<Client> {
    let mut default_headers = reqwest::header::HeaderMap::new();
    // Always request raw bytes (no transparent gzip/br) so byte-range offsets and Content-Length stay exact.
    default_headers.insert(
        ACCEPT_ENCODING,
        reqwest::header::HeaderValue::from_static("identity"),
    );
    if let Some(ref_url) = opts.referrer.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(val) = reqwest::header::HeaderValue::from_str(ref_url) {
            default_headers.insert(REFERER, val);
        }
    }
    if let Some(cookie) = opts.cookies.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(val) = reqwest::header::HeaderValue::from_str(cookie) {
            default_headers.insert(COOKIE, val);
        }
    }

    Ok(Client::builder()
        .user_agent(BROWSER_USER_AGENT)
        .default_headers(default_headers)
        .connect_timeout(Duration::from_secs(20))
        .build()?)
}

/// Smart entrypoint that handles **any** URL or format:
/// - `magnet:` links and `.torrent` files (delegated to `aria2c` if installed)
/// - Streaming manifests (`.m3u8` / `.mpd`) and video pages (YouTube, Vimeo, etc.) via `yt-dlp` if installed
/// - All direct HTTP/HTTPS downloads (`.mp4`, `.mp3`, `.html`, `.pdf`, `.zip`, `.iso`, anything!) with dynamic work stealing
pub async fn download_file(opts: DownloadOptions) -> Result<DownloadResult> {
    if opts.connections == 0 {
        return Err(PrismError::InvalidConfig(
            "connections must be at least 1".into(),
        ));
    }

    let trimmed = opts.url.trim();
    if is_torrent_source(trimmed) {
        return download_with_aria2(opts).await;
    }
    if is_hls_manifest(trimmed) {
        return download_hls_native(opts).await;
    }
    if is_streaming_source(trimmed) {
        return download_with_ytdlp(opts).await;
    }

    let client = build_client(&opts)?;

    let meta = probe_remote(&client, trimmed, &opts).await?;
    let effective_url = meta.final_url.clone();
    let output_path = resolve_output_path(&effective_url, opts.output_path.as_deref(), &meta);

    // Guard against servers returning HTML error / anti-bot / login pages instead of the actual file.
    if let Some(reason) = html_block_reason(&meta, &output_path) {
        return Err(PrismError::Blocked(reason));
    }

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let mut effective_opts = opts.clone();
    effective_opts.url = effective_url.clone();

    let (bytes_written, used_segments, stolen_segments) = match meta.total_size {
        Some(total_size)
            if meta.supports_ranges
                && effective_opts.connections > 1
                && total_size >= effective_opts.min_segment_size * 2 =>
        {
            let max_segments = (total_size / effective_opts.min_segment_size).max(1) as usize;
            let connections = effective_opts.connections.min(max_segments);
            info!(
                url = %effective_url,
                total_size,
                connections,
                "Starting segmented download with dynamic work stealing"
            );
            let stolen = download_segmented(
                &client,
                &effective_opts,
                &output_path,
                total_size,
                connections,
                meta.etag,
            )
            .await?;
            (total_size, connections, stolen)
        }
        total_size => {
            info!(
                url = %effective_url,
                ?total_size,
                "Using single-stream download (any format supported)"
            );
            let written = download_single(&client, &effective_opts, &output_path, total_size).await?;
            (written, 1, 0)
        }
    };

    let sha256 = if let Some(expected) = opts.expected_sha256.as_deref() {
        let path_clone = output_path.clone();
        let actual = tokio::task::spawn_blocking(move || compute_sha256(&path_clone))
            .await
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e))??;
        let expected_norm = expected.trim().to_ascii_lowercase();
        if actual != expected_norm {
            return Err(PrismError::ChecksumMismatch {
                path: output_path,
                expected: expected_norm,
                actual,
            });
        }
        Some(actual)
    } else {
        None
    };

    Ok(DownloadResult {
        output_path,
        bytes_written,
        used_segments,
        stolen_segments,
        sha256,
    })
}

/// Lightweight pre-flight check used by the browser bridge before Prism takes over a
/// download from Chrome. It rejects URLs that only resolve to an HTML challenge/login
/// page (for example links that Chrome reached via a POST form or browser session),
/// so the extension can leave those downloads to Chrome instead of saving a tiny HTML file.
pub async fn inspect_download(
    url: &str,
    referrer: Option<&str>,
    cookies: Option<&str>,
    filename_hint: Option<&str>,
    strict: bool,
) -> Result<ProbeInfo> {
    inspect_download_with_request(
        url,
        referrer,
        cookies,
        filename_hint,
        strict,
        "GET",
        None,
        None,
    )
    .await
}

/// Same pre-flight check as [`inspect_download`], but can replay a POST form submission
/// captured from the browser (for download buttons that submit a form instead of linking
/// directly to a file).
#[allow(clippy::too_many_arguments)]
pub async fn inspect_download_with_request(
    url: &str,
    referrer: Option<&str>,
    cookies: Option<&str>,
    filename_hint: Option<&str>,
    strict: bool,
    method: &str,
    body: Option<&str>,
    content_type: Option<&str>,
) -> Result<ProbeInfo> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(PrismError::InvalidConfig("URL is empty".into()));
    }

    if !is_post_method(method)
        && (is_torrent_source(trimmed) || is_hls_manifest(trimmed) || is_streaming_source(trimmed))
    {
        return Ok(ProbeInfo {
            downloadable: true,
            reason: None,
            final_url: trimmed.to_string(),
            suggested_filename: None,
            content_type: None,
            total_size: None,
            supports_ranges: false,
            is_html: false,
        });
    }

    let mut opts = DownloadOptions::new(trimmed);
    opts.referrer = referrer.map(str::to_string);
    opts.cookies = cookies.map(str::to_string);
    opts.method = method.trim().to_ascii_uppercase();
    opts.body = body.map(str::to_string);
    opts.content_type = content_type.map(str::to_string);
    let client = build_client(&opts)?;
    let meta = probe_remote(&client, trimmed, &opts).await?;

    let raw_name = meta
        .suggested_filename
        .clone()
        .or_else(|| filename_from_url(&meta.final_url));
    let suggested_filename = raw_name
        .clone()
        .map(|name| ensure_content_type_extension(name, meta.content_type.as_deref()));
    let requested_name = filename_hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            Path::new(s)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| s.to_string())
        });
    let hint_name = requested_name
        .clone()
        .or_else(|| suggested_filename.clone());
    let hint_path = hint_name
        .as_deref()
        .map(Path::new)
        .unwrap_or_else(|| Path::new("download"));
    // Only trust an explicit `.html` name from the browser, Content-Disposition, or the URL —
    // not one synthesized from an HTML Content-Type (that would defeat the challenge-page guard).
    let explicit_html = requested_name
        .as_deref()
        .or(raw_name.as_deref())
        .map(|name| is_html_extension(Path::new(name)))
        .unwrap_or(false);

    let mut downloadable = true;
    let mut reason = None;
    if meta.is_html {
        if strict && !explicit_html {
            downloadable = false;
            reason = Some(html_block_reason(&meta, hint_path).unwrap_or_else(|| {
                "The server returned an HTML web page instead of the file (the site probably needs your browser's login, a form submission, or verification). Chrome will finish this download instead."
                    .to_string()
            }));
        } else if (meta.html_error_reason.is_some() || looks_like_binary_target(hint_path))
            && !explicit_html
        {
            if let Some(block) = html_block_reason(&meta, hint_path) {
                downloadable = false;
                reason = Some(block);
            }
        }
    }

    Ok(ProbeInfo {
        downloadable,
        reason,
        final_url: meta.final_url,
        suggested_filename,
        content_type: meta.content_type,
        total_size: meta.total_size,
        supports_ranges: meta.supports_ranges,
        is_html: meta.is_html,
    })
}

pub fn is_torrent_source(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("magnet:?")
        || lower.split('?').next().unwrap_or("").ends_with(".torrent")
}

pub fn is_hls_manifest(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.split('?').next().unwrap_or("").ends_with(".m3u8")
}

pub fn is_streaming_source(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let path_only = lower.split('?').next().unwrap_or("");
    path_only.ends_with(".m3u8")
        || path_only.ends_with(".mpd")
        || lower.contains("youtube.com/watch")
        || lower.contains("youtu.be/")
        || lower.contains("youtube.com/shorts/")
        || lower.contains("vimeo.com/")
        || lower.contains("twitch.tv/videos/")
        || lower.contains("tiktok.com/")
}

/// Native pure-Rust parallel HLS (`.m3u8`) downloader — zero external tools required.
async fn download_hls_native(opts: DownloadOptions) -> Result<DownloadResult> {
    let client = Client::builder()
        .user_agent(concat!("PrismDownloader/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .build()?;

    let mut playlist_url = opts.url.trim().to_string();
    let mut text = client.get(&playlist_url).send().await?.text().await?;

    // If this is a master playlist, pick the last (usually highest-quality) variant playlist.
    if text.contains("#EXT-X-STREAM-INF") {
        let variant_rel = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .last()
            .ok_or_else(|| PrismError::Io(io::Error::new(io::ErrorKind::InvalidData, "Empty HLS master playlist")))?;
        playlist_url = resolve_relative_url(&playlist_url, variant_rel);
        text = client.get(&playlist_url).send().await?.text().await?;
    }

    let segments: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| resolve_relative_url(&playlist_url, l))
        .collect();

    if segments.is_empty() {
        return Err(PrismError::Io(io::Error::new(
            io::ErrorKind::InvalidData,
            "HLS playlist contained no media segments",
        )));
    }

    let output_path = opts
        .output_path
        .clone()
        .unwrap_or_else(|| PathBuf::from("stream.ts"));
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let total_segs = segments.len();
    let concurrency = opts.connections.clamp(1, 16);
    let lane_count = concurrency.min(total_segs).max(1);
    let semaphore = Arc::new(tokio::sync::Semaphore::new(lane_count));
    let lane_ids = Arc::new(Mutex::new(
        (0..lane_count).collect::<std::collections::VecDeque<usize>>(),
    ));
    let lane_state = Arc::new(Mutex::new(
        (0..lane_count)
            .map(|i| SegmentProgress {
                id: i,
                start: 0,
                end: 0,
                downloaded: 0,
                total: 0,
                stolen: false,
                label: Some(format!("stream {}", i + 1)),
            })
            .collect::<Vec<_>>(),
    ));
    if let Some(cb) = &opts.segments_progress {
        cb(lane_state.lock().await.clone());
    }
    let mut join_set = JoinSet::new();

    for (idx, seg_url) in segments.into_iter().enumerate() {
        let c = client.clone();
        let sem = semaphore.clone();
        let lane_ids = lane_ids.clone();
        let lane_state = lane_state.clone();
        let seg_cb = opts.segments_progress.clone();
        join_set.spawn(async move {
            let _permit = sem
                .acquire()
                .await
                .map_err(|e| PrismError::Io(io::Error::new(io::ErrorKind::Other, e)))?;
            let lane_id = lane_ids.lock().await.pop_front().unwrap_or(0);
            {
                let mut lanes = lane_state.lock().await;
                if let Some(lane) = lanes.get_mut(lane_id) {
                    lane.downloaded = 0;
                    lane.total = 0;
                }
                if let Some(cb) = &seg_cb {
                    cb(lanes.clone());
                }
            }
            let resp = c.get(&seg_url).send().await?;
            if !resp.status().is_success() {
                return Err(PrismError::UnexpectedStatus {
                    status: resp.status().as_u16(),
                    url: seg_url.clone(),
                });
            }
            let content_len = resp
                .headers()
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok());
            let mut stream = resp.bytes_stream();
            let mut data = Vec::new();
            while let Some(chunk_res) = stream.next().await {
                let chunk = chunk_res.map_err(PrismError::Http)?;
                data.extend_from_slice(&chunk);
                let mut lanes = lane_state.lock().await;
                if let Some(lane) = lanes.get_mut(lane_id) {
                    lane.downloaded = data.len() as u64;
                    lane.total = content_len.unwrap_or(0);
                }
                if let Some(cb) = &seg_cb {
                    cb(lanes.clone());
                }
            }
            {
                let mut lanes = lane_state.lock().await;
                if let Some(lane) = lanes.get_mut(lane_id) {
                    lane.downloaded = data.len() as u64;
                    lane.total = data.len() as u64;
                }
                if let Some(cb) = &seg_cb {
                    cb(lanes.clone());
                }
            }
            lane_ids.lock().await.push_back(lane_id);
            Ok::<(usize, Vec<u8>), PrismError>((idx, data))
        });
    }

    let mut ordered: Vec<Option<Vec<u8>>> = vec![None; total_segs];
    let mut done_bytes = 0u64;
    while let Some(res) = join_set.join_next().await {
        let (idx, data) = res
            .map_err(|e| PrismError::Io(io::Error::new(io::ErrorKind::Other, e)))??;
        done_bytes += data.len() as u64;
        ordered[idx] = Some(data);
        if let Some(cb) = &opts.progress {
            cb(done_bytes, None);
        }
    }

    let mut out = File::create(&output_path)?;
    for chunk in ordered.into_iter().flatten() {
        std::io::Write::write_all(&mut out, &chunk)?;
    }

    if let Some(cb) = &opts.progress {
        cb(done_bytes, Some(done_bytes));
    }

    Ok(DownloadResult {
        output_path,
        bytes_written: done_bytes,
        used_segments: lane_count,
        stolen_segments: 0,
        sha256: None,
    })
}

fn resolve_relative_url(base: &str, rel: &str) -> String {
    if rel.starts_with("http://") || rel.starts_with("https://") {
        return rel.to_string();
    }
    if let Ok(base_url) = reqwest::Url::parse(base) {
        if let Ok(joined) = base_url.join(rel) {
            return joined.to_string();
        }
    }
    rel.to_string()
}

async fn download_with_aria2(opts: DownloadOptions) -> Result<DownloadResult> {
    if !opts.allow_helper_install && tools::resolve_tool("aria2c", "--version").is_none() {
        return Err(PrismError::HelperRequired {
            tool: "aria2c".into(),
            reason: "Prism needs the lightweight aria2c helper to download torrent and magnet links.".into(),
        });
    }
    let aria2_bin = tools::ensure_aria2c(opts.progress.clone()).await?;

    let target_dir = opts
        .output_path
        .as_deref()
        .and_then(|p| p.parent())
        .filter(|p| !p.as_os_str().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&target_dir)?;

    let url = opts.url.clone();
    let dir_clone = target_dir.clone();
    let connections = opts.connections.clamp(1, 16);

    let status = tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new(aria2_bin);
        cmd.args([
            "--seed-time=0",
            "--summary-interval=0",
            &format!("--max-connection-per-server={connections}"),
            &format!("--split={connections}"),
            "--dir",
            &dir_clone.to_string_lossy(),
            &url,
        ]);
        tools::hide_console(&mut cmd);
        cmd.status()
    })
    .await
    .map_err(|e| io::Error::new(io::ErrorKind::Other, e))??;

    if !status.success() {
        return Err(PrismError::Io(io::Error::new(
            io::ErrorKind::Other,
            format!("aria2c exited with status {status}"),
        )));
    }

    Ok(DownloadResult {
        output_path: target_dir,
        bytes_written: 0,
        used_segments: connections,
        stolen_segments: 0,
        sha256: None,
    })
}

/// Returns a `--js-runtimes` argument value when yt-dlp supports it and a JavaScript
/// runtime (deno or node) is available. Recent yt-dlp builds use a JS runtime for full
/// YouTube format extraction; enabling an already-installed runtime avoids missing formats.
fn ytdlp_js_runtime_arg(ytdlp_bin: &std::path::Path) -> Option<String> {
    let supports = {
        let mut cmd = Command::new(ytdlp_bin);
        cmd.arg("--help");
        tools::hide_console(&mut cmd);
        cmd.output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains("--js-runtimes"))
            .unwrap_or(false)
    };
    if !supports {
        return None;
    }
    for name in ["deno", "node"] {
        if let Some(path) = tools::resolve_tool(name, "--version") {
            if path.is_absolute() {
                return Some(format!("{name}:{}", path.display()));
            }
            return Some(name.to_string());
        }
    }
    None
}

async fn download_with_ytdlp(opts: DownloadOptions) -> Result<DownloadResult> {
    if !opts.allow_helper_install && tools::resolve_tool("yt-dlp", "--version").is_none() {
        return Err(PrismError::HelperRequired {
            tool: "yt-dlp".into(),
            reason: "Prism needs the open-source yt-dlp helper (~18 MB, one-time download) to grab streaming videos like YouTube.".into(),
        });
    }
    let ytdlp_bin = tools::ensure_ytdlp(opts.progress.clone()).await?;

    // yt-dlp downloads best video + audio separately and merges them with ffmpeg. Fetch the
    // one-time standalone ffmpeg helper automatically so merging works instead of leaving
    // separate .fNNN files behind or failing with "ffmpeg is not installed".
    let ffmpeg_location = match tools::ensure_ffmpeg_with_progress(opts.progress.clone()).await {
        Ok(ffmpeg_bin) => {
            // Only pass --ffmpeg-location for a concrete path; when ffmpeg is just a bare
            // command name found on PATH, let yt-dlp discover it from PATH itself.
            if ffmpeg_bin.is_absolute() {
                let dir = ffmpeg_bin
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .map(PathBuf::from);
                Some(dir.unwrap_or(ffmpeg_bin))
            } else {
                None
            }
        }
        Err(err) => {
            warn!(error = %err, "ffmpeg helper unavailable; yt-dlp will use a single combined format");
            None
        }
    };
    let js_runtime = ytdlp_js_runtime_arg(&ytdlp_bin);

    let output_dir = opts
        .output_path
        .as_deref()
        .and_then(|p| p.parent())
        .filter(|p| !p.as_os_str().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&output_dir)?;

    let template = output_dir.join("%(title)s.%(ext)s");
    let url = opts.url.clone();
    let template_str = template.to_string_lossy().to_string();
    let connections = opts.connections.clamp(1, 16);
    let progress_cb = opts.progress.clone();
    let seg_progress = opts.segments_progress.clone();

    let (status, last_path, stderr_tail, stream_count) = tokio::task::spawn_blocking(move || {
        use std::io::{BufRead, BufReader};
        use std::process::Stdio;

        let mut args: Vec<String> = Vec::new();
        args.push("-N".into());
        args.push(connections.to_string());
        args.push("--newline".into());
        // `--print` implies quiet, which hides progress unless we explicitly ask for it.
        args.push("--progress".into());
        args.push("--progress-template".into());
        args.push(
            concat!(
                "PRISM:%(progress.downloaded_bytes)s/%(progress.total_bytes)s/",
                "%(progress.total_bytes_estimate)s/%(info.format_id)s/",
                "%(info.vcodec)s/%(info.acodec)s/%(info.height)s"
            )
            .into(),
        );
        if let Some(dir) = &ffmpeg_location {
            args.push("--ffmpeg-location".into());
            args.push(dir.to_string_lossy().to_string());
            args.push("--merge-output-format".into());
            args.push("mp4".into());
            // Prefer H.264 video + AAC audio when merging to MP4 so the result plays
            // with sound in Windows Media Player, Movies & TV, browsers and phones.
            // yt-dlp's "best" default is VP9/AV1 + Opus, which many MP4 players
            // cannot decode (especially Opus audio inside an .mp4 container).
            args.push("-f".into());
            args.push(
                concat!(
                    "bv*[ext=mp4][vcodec^=avc1]+ba[ext=m4a]/",
                    "b[ext=mp4][vcodec^=avc1]/",
                    "bv*[ext=mp4]+ba[ext=m4a]/",
                    "b[ext=mp4]/bv*+ba/b"
                )
                .into(),
            );
        } else {
            // No ffmpeg available: ask for a single pre-merged stream instead of separate
            // video+audio files that yt-dlp cannot combine.
            args.push("-f".into());
            args.push("b[ext=mp4]/b".into());
        }
        if let Some(runtime) = &js_runtime {
            args.push("--js-runtimes".into());
            args.push(runtime.clone());
        }
        args.push("-o".into());
        args.push(template_str);
        args.push("--print".into());
        args.push("after_move:filepath".into());
        args.push(url);

        let mut cmd = Command::new(ytdlp_bin);
        cmd.args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        tools::hide_console(&mut cmd);

        let mut child = cmd.spawn()?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let err_handle = std::thread::spawn(move || {
            let mut lines = Vec::new();
            if let Some(err) = stderr {
                for line in BufReader::new(err).lines().flatten() {
                    lines.push(line);
                    if lines.len() > 8 {
                        lines.remove(0);
                    }
                }
            }
            lines.join(" | ")
        });

        struct TrackedStream {
            key: String,
            label: String,
            downloaded: u64,
            total: Option<u64>,
        }

        let mut streams: Vec<TrackedStream> = Vec::new();
        let mut last_path: Option<PathBuf> = None;
        if let Some(out) = stdout {
            for line in BufReader::new(out).lines().flatten() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("PRISM:") {
                    let fields: Vec<&str> = rest.split('/').collect();
                    let parse_num = |idx: usize| -> Option<u64> {
                        fields
                            .get(idx)
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("NA"))
                            .and_then(|s| s.parse::<u64>().ok())
                    };
                    let done = parse_num(0).unwrap_or(0);
                    let total = parse_num(1).or_else(|| parse_num(2));
                    let format_id = fields.get(3).map(|s| s.trim()).unwrap_or("NA");
                    let vcodec = fields.get(4).map(|s| s.trim()).unwrap_or("NA");
                    let acodec = fields.get(5).map(|s| s.trim()).unwrap_or("NA");
                    let height = fields.get(6).map(|s| s.trim()).unwrap_or("NA");
                    let has_video = !matches!(vcodec, "" | "NA" | "none" | "None");
                    let has_audio = !matches!(acodec, "" | "NA" | "none" | "None");
                    let mut label = if has_video && !has_audio {
                        format!("video {format_id}")
                    } else if has_audio && !has_video {
                        format!("audio {format_id}")
                    } else {
                        format!("stream {format_id}")
                    };
                    if has_video && !matches!(height, "" | "NA") {
                        label.push_str(&format!(" ({height}p)"));
                    }

                    let key = if format_id.is_empty() || format_id == "NA" {
                        label.clone()
                    } else {
                        format_id.to_string()
                    };
                    if let Some(existing) = streams.iter_mut().find(|s| s.key == key) {
                        existing.downloaded = done;
                        existing.total = total.or(existing.total);
                    } else {
                        streams.push(TrackedStream {
                            key,
                            label,
                            downloaded: done,
                            total,
                        });
                    }

                    // Emit one live lane per downloaded format (e.g. video + audio) so the UI
                    // shows multi-stream progress instead of a single anonymous bar.
                    let mut segs = Vec::with_capacity(streams.len());
                    let mut offset = 0u64;
                    for (i, st) in streams.iter().enumerate() {
                        let span = st.total.unwrap_or(st.downloaded).max(1);
                        segs.push(SegmentProgress {
                            id: i,
                            start: offset,
                            end: offset.saturating_add(span).saturating_sub(1),
                            downloaded: st.downloaded,
                            total: st.total.unwrap_or(0),
                            stolen: false,
                            label: Some(st.label.clone()),
                        });
                        offset = offset.saturating_add(span);
                    }
                    // yt-dlp fetches formats one after another (video then audio); the main bar
                    // follows the current phase while the per-stream lanes keep the full picture.
                    if let Some(cb) = &progress_cb {
                        cb(done, total.filter(|t| *t > 0));
                    }
                    if let Some(cb) = &seg_progress {
                        cb(segs);
                    }
                } else if !trimmed.is_empty() {
                    let p = PathBuf::from(trimmed);
                    if p.exists() {
                        last_path = Some(p);
                    }
                }
            }
        }

        let status = child.wait()?;
        let stderr_tail = err_handle.join().unwrap_or_default();
        Ok::<_, io::Error>((status, last_path, stderr_tail, streams.len().max(1)))
    })
    .await
    .map_err(|e| io::Error::new(io::ErrorKind::Other, e))??;

    if !status.success() {
        return Err(PrismError::Io(io::Error::new(
            io::ErrorKind::Other,
            format!("yt-dlp failed: {}", stderr_tail.trim()),
        )));
    }

    let final_path = last_path.unwrap_or(output_dir);
    let bytes_written = fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);

    if let Some(cb) = &opts.progress {
        cb(bytes_written, Some(bytes_written));
    }

    Ok(DownloadResult {
        output_path: final_path,
        bytes_written,
        used_segments: stream_count,
        stolen_segments: 0,
        sha256: None,
    })
}

async fn probe_remote(client: &Client, url: &str, opts: &DownloadOptions) -> Result<RemoteMeta> {
    if is_post_method(&opts.method) {
        return probe_remote_post(client, url, opts).await;
    }

    // First try HEAD. Only skip the 1-byte Range GET probe if HEAD explicitly confirms
    // both exact byte size AND `Accept-Ranges: bytes` AND it is not an HTML page.
    if let Ok(r) = client.head(url).send().await {
        if r.status().is_success() {
            let headers = r.headers();
            let accepts_bytes = headers
                .get(ACCEPT_RANGES)
                .and_then(|v| v.to_str().ok())
                .map(|v| v.eq_ignore_ascii_case("bytes"))
                .unwrap_or(false);
            let content_len = headers
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok());
            let content_type = headers
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string);
            let is_html = is_html_content_type(content_type.as_deref());

            if accepts_bytes && content_len.is_some() && content_type.is_some() && !is_html {
                return Ok(RemoteMeta {
                    final_url: r.url().to_string(),
                    total_size: content_len,
                    supports_ranges: true,
                    etag: headers
                        .get(ETAG)
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_string),
                    suggested_filename: headers
                        .get(CONTENT_DISPOSITION)
                        .and_then(|v| v.to_str().ok())
                        .and_then(parse_content_disposition_filename),
                    content_type,
                    is_html: false,
                    html_error_reason: None,
                });
            }
        }
    }

    // Always verify real range support with a 1-byte ranged GET (fixes CDNs that omit Accept-Ranges on HEAD).
    let mut r = client
        .get(url)
        .header(RANGE, "bytes=0-0")
        .header(ACCEPT_ENCODING, "identity")
        .send()
        .await?;
    if !(r.status().is_success() || r.status() == StatusCode::PARTIAL_CONTENT) {
        return Err(PrismError::UnexpectedStatus {
            status: r.status().as_u16(),
            url: url.to_string(),
        });
    }

    let status = r.status();
    let final_url = r.url().to_string();
    let headers = r.headers().clone();
    let header_str = |name: reqwest::header::HeaderName| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let content_range_total = header_str(reqwest::header::CONTENT_RANGE)
        .and_then(|cr| cr.split('/').nth(1).and_then(|s| s.parse::<u64>().ok()));

    let supports_ranges = status == StatusCode::PARTIAL_CONTENT
        || content_range_total.is_some()
        || headers
            .get(ACCEPT_RANGES)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.eq_ignore_ascii_case("bytes"))
            .unwrap_or(false);

    let total_size = content_range_total.or_else(|| {
        if status == StatusCode::PARTIAL_CONTENT {
            None
        } else {
            header_str(CONTENT_LENGTH).and_then(|s| s.parse::<u64>().ok())
        }
    });

    let etag = header_str(ETAG);
    let suggested_filename =
        header_str(CONTENT_DISPOSITION).and_then(|v| parse_content_disposition_filename(&v));
    let content_type = header_str(CONTENT_TYPE);

    let mut is_html = is_html_content_type(content_type.as_deref());
    let mut html_error_reason = None;

    // Peek at the start of the body for HTML/challenge pages. The 1-byte Range probe normally
    // returns a single byte, but servers that ignore Range (e.g. POST-only download endpoints)
    // send their full HTML landing/challenge page — inspect it before deciding to download.
    let should_sniff = is_html
        || content_type.is_none()
        || (status == StatusCode::OK
            && total_size.map(|n| n <= 2 * 1024 * 1024).unwrap_or(true));
    if should_sniff {
        if let Ok(Some(snippet)) =
            tokio::time::timeout(Duration::from_secs(5), read_response_snippet(&mut r, 16 * 1024))
                .await
        {
            let lower = snippet.to_ascii_lowercase();
            let trimmed = lower.trim_start_matches('\u{feff}').trim_start();
            if trimmed.starts_with("<!doctype html")
                || trimmed.starts_with("<html")
                || trimmed.starts_with("<head")
            {
                is_html = true;
            }
            if is_html {
                html_error_reason = detect_html_interstitial(trimmed);
            }
        }
    }

    Ok(RemoteMeta {
        final_url,
        total_size,
        supports_ranges,
        etag,
        suggested_filename,
        content_type,
        is_html,
        html_error_reason,
    })
}

async fn probe_remote_post(client: &Client, url: &str, opts: &DownloadOptions) -> Result<RemoteMeta> {
    let builder = client
        .post(url)
        .header(ACCEPT_ENCODING, "identity");
    let mut r = with_request_spec(
        builder,
        &opts.method,
        opts.body.as_deref(),
        opts.content_type.as_deref(),
    )
    .send()
    .await?;

    if !r.status().is_success() {
        return Err(PrismError::UnexpectedStatus {
            status: r.status().as_u16(),
            url: url.to_string(),
        });
    }

    let final_url = r.url().to_string();
    let headers = r.headers().clone();
    let header_str = |name: reqwest::header::HeaderName| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let content_type = header_str(CONTENT_TYPE);
    let total_size = header_str(CONTENT_LENGTH).and_then(|s| s.parse::<u64>().ok());
    let suggested_filename =
        header_str(CONTENT_DISPOSITION).and_then(|v| parse_content_disposition_filename(&v));
    let etag = header_str(ETAG);

    let mut is_html = is_html_content_type(content_type.as_deref());
    let mut html_error_reason = None;
    let should_sniff = is_html
        || content_type.is_none()
        || total_size.map(|n| n <= 2 * 1024 * 1024).unwrap_or(true);
    if should_sniff {
        if let Ok(Some(snippet)) =
            tokio::time::timeout(Duration::from_secs(5), read_response_snippet(&mut r, 16 * 1024))
                .await
        {
            let lower = snippet.to_ascii_lowercase();
            let trimmed = lower.trim_start_matches('\u{feff}').trim_start();
            if trimmed.starts_with("<!doctype html")
                || trimmed.starts_with("<html")
                || trimmed.starts_with("<head")
            {
                is_html = true;
            }
            if is_html {
                html_error_reason = detect_html_interstitial(trimmed);
            }
        }
    }

    Ok(RemoteMeta {
        final_url,
        total_size,
        // POST downloads are streamed once; ranged replay of a form submission is not reliable.
        supports_ranges: false,
        etag,
        suggested_filename,
        content_type,
        is_html,
        html_error_reason,
    })
}

async fn read_response_snippet(resp: &mut reqwest::Response, max_bytes: usize) -> Option<String> {
    let mut buf = Vec::new();
    while buf.len() < max_bytes {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                let take = (max_bytes - buf.len()).min(chunk.len());
                buf.extend_from_slice(&chunk[..take]);
                if take < chunk.len() {
                    break;
                }
            }
            _ => break,
        }
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn detect_html_interstitial(lower_html: &str) -> Option<String> {
    const MARKERS: &[(&str, &str)] = &[
        ("cf-turnstile", "a Cloudflare Turnstile verification page"),
        ("challenges.cloudflare.com", "a Cloudflare verification page"),
        ("turnstile-required", "a bot-verification page"),
        ("cf-challenge", "a Cloudflare challenge page"),
        ("cf_chl_", "a Cloudflare challenge page"),
        ("just a moment...", "a Cloudflare challenge page"),
        ("checking your browser", "a browser verification page"),
        ("attention required! | cloudflare", "a Cloudflare block page"),
        ("verify you are human", "a bot-verification page"),
        ("are you a robot", "a bot-verification page"),
        ("hcaptcha", "a CAPTCHA verification page"),
        ("recaptcha", "a CAPTCHA verification page"),
        ("enable javascript and cookies", "a browser verification page"),
        ("request blocked", "a blocked-request page"),
        ("access denied", "an access-denied page"),
    ];
    MARKERS
        .iter()
        .find(|(needle, _)| lower_html.contains(needle))
        .map(|(_, label)| (*label).to_string())
}

fn is_html_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|ext| matches!(ext.to_ascii_lowercase().as_str(), "html" | "htm" | "xhtml"))
        .unwrap_or(false)
}

fn html_block_reason(meta: &RemoteMeta, output_path: &Path) -> Option<String> {
    if !meta.is_html || is_html_extension(output_path) {
        return None;
    }
    let kind = meta
        .html_error_reason
        .clone()
        .unwrap_or_else(|| "an HTML web page".to_string());
    Some(format!(
        "The server returned {kind} instead of the file (it probably needs your browser's login, a form submission, or verification). Finish this download in your browser or use a direct file link."
    ))
}

fn filename_from_url(url: &str) -> Option<String> {
    let without_query = url.split('?').next().unwrap_or(url);
    let candidate = without_query.rsplit('/').next().unwrap_or("");
    if candidate.is_empty() {
        None
    } else {
        Some(candidate.to_string())
    }
}

fn content_type_extension(ct: Option<&str>) -> Option<&'static str> {
    let ct = ct.unwrap_or("").to_ascii_lowercase();
    if ct.contains("text/html") || ct.contains("application/xhtml+xml") {
        Some("html")
    } else if ct.contains("application/json") {
        Some("json")
    } else if ct.contains("application/pdf") {
        Some("pdf")
    } else if ct.contains("video/mp4") {
        Some("mp4")
    } else if ct.contains("audio/mpeg") {
        Some("mp3")
    } else if ct.contains("application/zip") {
        Some("zip")
    } else if ct.contains("image/png") {
        Some("png")
    } else if ct.contains("image/jpeg") {
        Some("jpg")
    } else if ct.contains("image/webp") {
        Some("webp")
    } else {
        None
    }
}

fn ensure_content_type_extension(name: String, ct: Option<&str>) -> String {
    if Path::new(&name).extension().is_some() {
        return name;
    }
    match content_type_extension(ct) {
        Some(ext) => format!("{name}.{ext}"),
        None => name,
    }
}

fn looks_like_binary_target(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "zip" | "7z" | "rar" | "tar" | "gz" | "tgz" | "xz" | "bz2" | "zst"
            | "exe" | "msi" | "dmg" | "pkg" | "deb" | "rpm" | "appimage" | "apk"
            | "mp4" | "mkv" | "mov" | "avi" | "webm" | "mp3" | "flac" | "wav" | "m4a"
            | "iso" | "img" | "bin" | "vhd" | "vhdx" | "pdf"
    )
}

fn is_html_content_type(ct: Option<&str>) -> bool {
    ct.map(|v| {
        let lower = v.to_ascii_lowercase();
        lower.contains("text/html") || lower.contains("application/xhtml+xml")
    })
    .unwrap_or(false)
}

fn parse_content_disposition_filename(header: &str) -> Option<String> {
    for part in header.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix("filename=") {
            let cleaned = val.trim_matches('"').trim();
            if !cleaned.is_empty() {
                return Some(cleaned.to_string());
            }
        }
    }
    None
}

fn resolve_output_path(url: &str, requested: Option<&Path>, meta: &RemoteMeta) -> PathBuf {
    if let Some(path) = requested {
        return path.to_path_buf();
    }

    if let Some(name) = meta.suggested_filename.as_deref() {
        if let Some(base) = Path::new(name).file_name() {
            return PathBuf::from(base);
        }
    }

    let without_query = url.split('?').next().unwrap_or(url);
    let candidate = without_query.rsplit('/').next().unwrap_or("");
    if !candidate.is_empty() && candidate.contains('.') {
        return PathBuf::from(candidate);
    }

    // Guess extension from Content-Type when downloading pages/streams with no extension.
    let ct = meta.content_type.as_deref().unwrap_or("").to_ascii_lowercase();
    let ext = if ct.contains("text/html") {
        "html"
    } else if ct.contains("application/json") {
        "json"
    } else if ct.contains("application/pdf") {
        "pdf"
    } else if ct.contains("video/mp4") {
        "mp4"
    } else if ct.contains("audio/mpeg") {
        "mp3"
    } else if ct.contains("application/zip") {
        "zip"
    } else if ct.contains("image/png") {
        "png"
    } else if ct.contains("image/jpeg") {
        "jpg"
    } else if ct.contains("image/webp") {
        "webp"
    } else {
        "bin"
    };

    if candidate.is_empty() {
        PathBuf::from(format!("download.{ext}"))
    } else {
        PathBuf::from(format!("{candidate}.{ext}"))
    }
}

fn emit_segments(
    state: &DownloadState,
    initial_count: usize,
    cb: &Option<SegmentsCallback>,
) {
    if let Some(callback) = cb {
        let snapshot = state
            .segments
            .iter()
            .map(|s| SegmentProgress {
                id: s.id,
                start: s.start,
                end: s.end,
                downloaded: s.downloaded,
                total: s.total_bytes(),
                stolen: s.id >= initial_count,
                label: None,
            })
            .collect();
        callback(snapshot);
    }
}

async fn download_segmented(
    client: &Client,
    opts: &DownloadOptions,
    output_path: &Path,
    total_size: u64,
    connections: usize,
    etag: Option<String>,
) -> Result<usize> {
    let part_path = DownloadState::part_path(output_path);
    let sidecar_path = DownloadState::sidecar_path(output_path);

    let loaded_state = if part_path.exists() {
        DownloadState::load(&sidecar_path).ok().flatten()
    } else {
        None
    };

    let state = match loaded_state {
        Some(s)
            if s.url == opts.url
                && s.total_size == total_size
                && (s.etag.is_none() || etag.is_none() || s.etag == etag) =>
        {
            info!(
                downloaded = s.total_downloaded(),
                total_size,
                "Resuming existing segmented download"
            );
            s
        }
        _ => {
            // Preallocate the destination .part file once to avoid fragmentation and merging.
            let file = File::create(&part_path)?;
            file.set_len(total_size)?;
            let fresh = DownloadState::new(
                opts.url.clone(),
                output_path.to_path_buf(),
                total_size,
                connections,
                etag,
            );
            fresh.save_atomic(&sidecar_path)?;
            fresh
        }
    };

    let downloaded_counter = Arc::new(AtomicU64::new(state.total_downloaded()));
    let stolen_counter = Arc::new(AtomicU64::new(0));
    let shared_state = Arc::new(Mutex::new(state.clone()));

    if let Some(cb) = &opts.progress {
        cb(downloaded_counter.load(Ordering::Relaxed), Some(total_size));
    }

    let mut set = JoinSet::new();
    let min_steal_bytes = opts.min_segment_size.max(256 * 1024);
    let initial_count = state.segments.len();

    emit_segments(&state, initial_count, &opts.segments_progress);

    // Spawn one worker per incomplete initial segment; when a worker finishes early,
    // it dynamically steals half of the largest remaining segment from a slower peer.
    let initial_segments: Vec<SegmentState> = state
        .segments
        .into_iter()
        .filter(|s| !s.is_complete())
        .collect();

    for seg in initial_segments {
        let client = client.clone();
        let url = opts.url.clone();
        let part_path = part_path.clone();
        let sidecar_path = sidecar_path.clone();
        let shared_state = shared_state.clone();
        let counter = downloaded_counter.clone();
        let stolen_cnt = stolen_counter.clone();
        let progress = opts.progress.clone();
        let seg_progress = opts.segments_progress.clone();
        let max_retries = opts.max_retries;

        set.spawn(async move {
            let mut current = seg;
            loop {
                download_segment(
                    &client,
                    &url,
                    &part_path,
                    &sidecar_path,
                    &shared_state,
                    &counter,
                    &progress,
                    &seg_progress,
                    initial_count,
                    total_size,
                    current.id,
                    current.start,
                    current.downloaded,
                    max_retries,
                )
                .await?;

                // Try to steal the tail of the slowest remaining segment!
                let next_seg = {
                    let mut guard = shared_state.lock().await;
                    let stolen = guard.try_steal_segment(min_steal_bytes);
                    if stolen.is_some() {
                        let _ = guard.save_atomic(&sidecar_path);
                        emit_segments(&guard, initial_count, &seg_progress);
                    }
                    stolen
                };

                match next_seg {
                    Some(stolen) => {
                        stolen_cnt.fetch_add(1, Ordering::Relaxed);
                        debug!(
                            new_seg_id = stolen.id,
                            start = stolen.start,
                            end = stolen.end,
                            "Dynamically stole segment tail"
                        );
                        current = stolen;
                    }
                    None => break,
                }
            }
            Ok::<(), PrismError>(())
        });
    }

    while let Some(res) = set.join_next().await {
        match res {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                set.abort_all();
                return Err(e);
            }
            Err(join_err) => {
                set.abort_all();
                return Err(PrismError::Io(io::Error::new(
                    io::ErrorKind::Other,
                    join_err,
                )));
            }
        }
    }

    // Rename completed .part file atomically into its final destination and remove sidecar.
    if output_path.exists() {
        fs::remove_file(output_path)?;
    }
    fs::rename(&part_path, output_path)?;
    let _ = fs::remove_file(&sidecar_path);

    Ok(stolen_counter.load(Ordering::Relaxed) as usize)
}

#[allow(clippy::too_many_arguments)]
async fn download_segment(
    client: &Client,
    url: &str,
    part_path: &Path,
    sidecar_path: &Path,
    shared_state: &Arc<Mutex<DownloadState>>,
    counter: &Arc<AtomicU64>,
    progress: &Option<ProgressCallback>,
    seg_progress: &Option<SegmentsCallback>,
    initial_count: usize,
    total_size: u64,
    seg_id: usize,
    seg_start: u64,
    mut seg_downloaded: u64,
    max_retries: usize,
) -> Result<()> {
    let mut attempt = 0usize;

    loop {
        let mut seg_end = {
            let guard = shared_state.lock().await;
            match guard.segments.get(seg_id) {
                Some(s) => s.end,
                None => return Ok(()),
            }
        };
        let mut seg_total = seg_end.saturating_sub(seg_start) + 1;
        if seg_downloaded >= seg_total {
            return Ok(());
        }

        let range_start = seg_start + seg_downloaded;
        let range_header = format!("bytes={range_start}-{seg_end}");
        debug!(seg_id, %range_header, attempt, "Fetching segment");

        let resp = match client.get(url).header(RANGE, &range_header).send().await {
            Ok(r) => r,
            Err(e) if attempt < max_retries => {
                attempt += 1;
                warn!(seg_id, attempt, error = %e, "Segment request failed, retrying");
                tokio::time::sleep(Duration::from_millis(250 * (1u64 << attempt.min(5)))).await;
                continue;
            }
            Err(e) => return Err(PrismError::Http(e)),
        };

        if resp.status() != StatusCode::PARTIAL_CONTENT {
            if attempt < max_retries && resp.status().is_server_error() {
                attempt += 1;
                tokio::time::sleep(Duration::from_millis(250 * (1u64 << attempt.min(5)))).await;
                continue;
            }
            return Err(PrismError::UnexpectedStatus {
                status: resp.status().as_u16(),
                url: url.to_string(),
            });
        }

        // Each worker holds its own File handle so positioned writes stay race-free on Windows & Unix.
        let file = OpenOptions::new().write(true).open(part_path)?;
        let mut stream = resp.bytes_stream();
        let mut write_offset = range_start;
        let mut since_sync = 0u64;

        let mut failed: Option<PrismError> = None;
        while let Some(chunk_res) = stream.next().await {
            let chunk = match chunk_res {
                Ok(c) => c,
                Err(e) => {
                    failed = Some(PrismError::Http(e));
                    break;
                }
            };

            if write_offset > seg_end {
                break;
            }

            let remaining = (seg_end - write_offset + 1) as usize;
            let slice = if chunk.len() > remaining {
                &chunk[..remaining]
            } else {
                &chunk[..]
            };

            write_all_at(&file, slice, write_offset)?;
            let n = slice.len() as u64;
            write_offset += n;
            seg_downloaded += n;
            since_sync += n;

            let total_done = counter.fetch_add(n, Ordering::Relaxed) + n;
            if let Some(cb) = progress {
                cb(total_done, Some(total_size));
            }

            // Periodically sync progress AND observe if another worker stole our tail!
            if since_sync >= 128 * 1024 {
                since_sync = 0;
                let mut guard = shared_state.lock().await;
                if let Some(s) = guard.segments.get_mut(seg_id) {
                    s.downloaded = seg_downloaded;
                    seg_end = s.end;
                    seg_total = s.total_bytes();
                }
                let _ = guard.save_atomic(sidecar_path);
                emit_segments(&guard, initial_count, seg_progress);
            }

            if seg_downloaded >= seg_total {
                break;
            }
        }

        // Persist final segment progress before exiting or retrying.
        {
            let mut guard = shared_state.lock().await;
            if let Some(s) = guard.segments.get_mut(seg_id) {
                // Clamp in case a thief shrunk `s.end` while the final chunk was in flight.
                s.downloaded = seg_downloaded.min(s.total_bytes());
                seg_end = s.end;
                seg_total = s.total_bytes();
            }
            let _ = guard.save_atomic(sidecar_path);
            emit_segments(&guard, initial_count, seg_progress);
        }

        if let Some(err) = failed {
            if attempt < max_retries {
                attempt += 1;
                warn!(seg_id, attempt, error = %err, "Segment stream interrupted, retrying");
                tokio::time::sleep(Duration::from_millis(250 * (1u64 << attempt.min(5)))).await;
                continue;
            }
            return Err(err);
        }

        if seg_downloaded >= seg_total {
            return Ok(());
        }
    }
}

async fn download_single(
    client: &Client,
    opts: &DownloadOptions,
    output_path: &Path,
    total_size: Option<u64>,
) -> Result<u64> {
    let part_path = DownloadState::part_path(output_path);
    let resp = if is_post_method(&opts.method) {
        with_request_spec(
            client.post(&opts.url).header(ACCEPT_ENCODING, "identity"),
            &opts.method,
            opts.body.as_deref(),
            opts.content_type.as_deref(),
        )
        .send()
        .await?
    } else {
        client.get(&opts.url).send().await?
    };
    if !resp.status().is_success() {
        return Err(PrismError::UnexpectedStatus {
            status: resp.status().as_u16(),
            url: opts.url.clone(),
        });
    }

    let resp_content_type = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let mut stream = resp.bytes_stream();
    let mut file = File::create(&part_path)?;
    let mut written = 0u64;

    // Buffer the first few KiB before writing so a last-second HTML challenge page can be rejected
    // instead of being saved as the "downloaded" file.
    let mut initial_chunks: Vec<Vec<u8>> = Vec::new();
    let mut initial_len = 0usize;
    let mut stream_done = false;
    if !is_html_extension(output_path) {
        while initial_len < 8 * 1024 {
            match stream.next().await {
                Some(Ok(chunk)) => {
                    initial_len += chunk.len();
                    initial_chunks.push(chunk.to_vec());
                }
                Some(Err(e)) => return Err(PrismError::Http(e)),
                None => {
                    stream_done = true;
                    break;
                }
            }
        }
        let mut prefix_bytes = Vec::with_capacity(initial_len.min(16 * 1024));
        for chunk in &initial_chunks {
            let take = (16 * 1024 - prefix_bytes.len()).min(chunk.len());
            prefix_bytes.extend_from_slice(&chunk[..take]);
            if prefix_bytes.len() >= 16 * 1024 {
                break;
            }
        }
        let lower = String::from_utf8_lossy(&prefix_bytes).to_ascii_lowercase();
        let trimmed = lower.trim_start_matches('\u{feff}').trim_start().to_string();
        let markup = trimmed.starts_with("<!doctype html")
            || trimmed.starts_with("<html")
            || trimmed.starts_with("<head");
        let ct_html = is_html_content_type(resp_content_type.as_deref());
        if let Some(kind) = detect_html_interstitial(&trimmed) {
            return Err(PrismError::Blocked(format!(
                "The server returned {kind} instead of the file (it probably needs your browser's login, a form submission, or verification). Finish this download in your browser or use a direct file link."
            )));
        }
        if !is_html_extension(output_path) && (markup || ct_html) {
            return Err(PrismError::Blocked(
                "The server returned an HTML web page instead of the file (it probably needs your browser's login, a form submission, or verification). Finish this download in your browser or use a direct file link."
                    .to_string(),
            ));
        }
    }

    for chunk in initial_chunks {
        std::io::Write::write_all(&mut file, &chunk)?;
        written += chunk.len() as u64;
        if let Some(cb) = &opts.progress {
            cb(written, total_size);
        }
        if let Some(seg_cb) = &opts.segments_progress {
            seg_cb(vec![SegmentProgress {
                id: 0,
                start: 0,
                end: total_size.unwrap_or(written).saturating_sub(1),
                downloaded: written,
                total: total_size.unwrap_or(0),
                stolen: false,
                label: None,
            }]);
        }
    }

    if !stream_done {
        while let Some(chunk_res) = stream.next().await {
            let chunk = chunk_res?;
            std::io::Write::write_all(&mut file, &chunk)?;
            written += chunk.len() as u64;
            if let Some(cb) = &opts.progress {
                cb(written, total_size);
            }
            if let Some(seg_cb) = &opts.segments_progress {
                seg_cb(vec![SegmentProgress {
                    id: 0,
                    start: 0,
                    end: total_size.unwrap_or(written).saturating_sub(1),
                    downloaded: written,
                    total: total_size.unwrap_or(0),
                    stolen: false,
                    label: None,
                }]);
            }
        }
    }

    // Never silently accept a truncated download when Content-Length was known!
    if let Some(expected) = total_size {
        if written < expected {
            return Err(PrismError::Io(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                format!(
                    "Download ended early: received {written} bytes of {expected} expected bytes"
                ),
            )));
        }
    }

    if output_path.exists() {
        fs::remove_file(output_path)?;
    }
    fs::rename(&part_path, output_path)?;
    Ok(written)
}

#[cfg(windows)]
fn write_all_at(file: &File, mut buf: &[u8], mut offset: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        let n = file.seek_write(buf, offset)?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "failed to write segment bytes",
            ));
        }
        buf = &buf[n..];
        offset += n as u64;
    }
    Ok(())
}

#[cfg(unix)]
fn write_all_at(file: &File, mut buf: &[u8], mut offset: u64) -> io::Result<()> {
    use std::os::unix::fs::FileExt;
    while !buf.is_empty() {
        let n = file.write_at(buf, offset)?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "failed to write segment bytes",
            ));
        }
        buf = &buf[n..];
        offset += n as u64;
    }
    Ok(())
}

pub fn compute_sha256(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024]; // 1 MiB read buffer

    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }

    Ok(hex::encode(hasher.finalize()))
}
