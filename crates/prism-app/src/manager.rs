use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use prism_core::{
    convert_file, download_file, extract_archive, is_supported_archive, DownloadOptions,
    PrismError, SegmentProgress,
};
use serde::Serialize;
use tokio::runtime::Handle;

use crate::config::AppConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Extracting,
    Converting,
    Completed,
    Failed,
}

#[derive(Debug, Clone)]
pub struct HelperPrompt {
    pub download_id: u64,
    pub tool: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadEntry {
    pub id: u64,
    pub url: String,
    pub filename: String,
    pub output_path: PathBuf,
    pub referrer: Option<String>,
    #[serde(skip)]
    pub cookies: Option<String>,
    #[serde(skip)]
    pub http_method: String,
    #[serde(skip)]
    pub body: Option<String>,
    #[serde(skip)]
    pub content_type: Option<String>,
    pub connections: usize,
    pub auto_extract: bool,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bps: f64,
    pub eta_seconds: Option<u64>,
    pub status: DownloadStatus,
    pub used_segments: usize,
    pub stolen_segments: usize,
    pub segments: Vec<SegmentProgress>,
    pub note: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct DownloadManager {
    inner: Arc<Mutex<ManagerState>>,
    rt: Handle,
}

struct ManagerState {
    next_id: u64,
    config: AppConfig,
    entries: Vec<DownloadEntry>,
    pending_helper_prompt: Option<HelperPrompt>,
}

pub struct NewDownloadRequest {
    pub url: String,
    pub filename: Option<String>,
    pub referrer: Option<String>,
    pub cookies: Option<String>,
    /// "GET" by default; "POST" when replaying a browser form download.
    pub http_method: Option<String>,
    pub body: Option<String>,
    pub content_type: Option<String>,
    pub connections: Option<usize>,
    pub auto_extract: Option<bool>,
}

impl DownloadManager {
    pub fn new(rt: Handle, config: AppConfig) -> Self {
        Self {
            inner: Arc::new(Mutex::new(ManagerState {
                next_id: 1,
                config,
                entries: Vec::new(),
                pending_helper_prompt: None,
            })),
            rt,
        }
    }

    pub fn pending_helper_prompt(&self) -> Option<HelperPrompt> {
        self.inner.lock().unwrap().pending_helper_prompt.clone()
    }

    pub fn confirm_helper_install(&self, download_id: u64) {
        let task = {
            let mut state = self.inner.lock().unwrap();
            let tool_name = state
                .pending_helper_prompt
                .take()
                .map(|p| p.tool)
                .unwrap_or_else(|| "helper".into());
            if let Some(entry) = state.entries.iter_mut().find(|e| e.id == download_id) {
                entry.status = DownloadStatus::Queued;
                entry.error = None;
                entry.note = Some(format!(
                    "Installing {tool_name} silently in background (one-time)..."
                ));
                Some((
                    entry.url.clone(),
                    entry.output_path.clone(),
                    entry.referrer.clone(),
                    entry.cookies.clone(),
                    entry.http_method.clone(),
                    entry.body.clone(),
                    entry.content_type.clone(),
                    entry.connections,
                    entry.auto_extract,
                ))
            } else {
                None
            }
        };

        if let Some((
            url,
            output_path,
            referrer,
            cookies,
            http_method,
            body,
            content_type,
            connections,
            auto_extract,
        )) = task
        {
            self.spawn_worker(
                download_id,
                url,
                output_path,
                referrer,
                cookies,
                http_method,
                body,
                content_type,
                connections,
                auto_extract,
                true,
            );
        }
    }

    pub fn cancel_helper_install(&self, download_id: u64) {
        let mut state = self.inner.lock().unwrap();
        state.pending_helper_prompt = None;
        state.entries.retain(|e| e.id != download_id);
    }

    pub fn config(&self) -> AppConfig {
        self.inner.lock().unwrap().config.clone()
    }

    pub fn update_config(&self, config: AppConfig) {
        config.save();
        config.apply_autostart();
        config.apply_desktop_shortcut();
        self.inner.lock().unwrap().config = config;
    }

    pub fn snapshot(&self) -> Vec<DownloadEntry> {
        let mut entries = self.inner.lock().unwrap().entries.clone();
        entries.reverse();
        entries
    }

    pub fn has_active(&self) -> bool {
        self.active_count() > 0
    }

    pub fn active_count(&self) -> usize {
        self.inner
            .lock()
            .unwrap()
            .entries
            .iter()
            .filter(|e| {
                matches!(
                    e.status,
                    DownloadStatus::Queued
                        | DownloadStatus::Downloading
                        | DownloadStatus::Extracting
                        | DownloadStatus::Converting
                )
            })
            .count()
    }

    pub fn enqueue(&self, req: NewDownloadRequest) -> DownloadEntry {
        let url = req.url.trim().to_string();
        let http_method = req
            .http_method
            .as_deref()
            .unwrap_or("GET")
            .trim()
            .to_ascii_uppercase();
        let body = if http_method == "POST" { req.body } else { None };
        let content_type = if http_method == "POST" {
            req.content_type
        } else {
            None
        };

        let (
            entry,
            output_path,
            referrer,
            cookies,
            stored_method,
            stored_body,
            stored_content_type,
            connections,
            auto_extract,
        ) = {
            let mut state = self.inner.lock().unwrap();
            let id = state.next_id;
            state.next_id += 1;

            let connections = req
                .connections
                .unwrap_or(state.config.connections)
                .clamp(1, 16);
            let auto_extract = req.auto_extract.unwrap_or(state.config.auto_extract_zip);

            let filename = req
                .filename
                .as_deref()
                .and_then(|s| Path::new(s).file_name())
                .map(|s| s.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| guess_filename_from_url(&url));

            let output_path = state.config.download_dir.join(&filename);
            let entry = DownloadEntry {
                id,
                url: url.clone(),
                filename,
                output_path: output_path.clone(),
                referrer: req.referrer.clone(),
                cookies: req.cookies.clone(),
                http_method: http_method.clone(),
                body: body.clone(),
                content_type: content_type.clone(),
                connections,
                auto_extract,
                downloaded_bytes: 0,
                total_bytes: None,
                speed_bps: 0.0,
                eta_seconds: None,
                status: DownloadStatus::Queued,
                used_segments: connections,
                stolen_segments: 0,
                segments: Vec::new(),
                note: None,
                error: None,
            };
            state.entries.push(entry.clone());
            (
                entry,
                output_path,
                req.referrer,
                req.cookies,
                http_method,
                body,
                content_type,
                connections,
                auto_extract,
            )
        };

        self.spawn_worker(
            entry.id,
            url,
            output_path,
            referrer,
            cookies,
            stored_method,
            stored_body,
            stored_content_type,
            connections,
            auto_extract,
            false,
        );
        entry
    }

    pub fn retry(&self, id: u64) {
        let task = {
            let mut state = self.inner.lock().unwrap();
            if let Some(entry) = state.entries.iter_mut().find(|e| e.id == id) {
                entry.status = DownloadStatus::Queued;
                entry.error = None;
                entry.note = None;
                entry.speed_bps = 0.0;
                entry.eta_seconds = None;
                Some((
                    entry.url.clone(),
                    entry.output_path.clone(),
                    entry.referrer.clone(),
                    entry.cookies.clone(),
                    entry.http_method.clone(),
                    entry.body.clone(),
                    entry.content_type.clone(),
                    entry.connections,
                    entry.auto_extract,
                ))
            } else {
                None
            }
        };

        if let Some((
            url,
            output_path,
            referrer,
            cookies,
            http_method,
            body,
            content_type,
            connections,
            auto_extract,
        )) = task
        {
            self.spawn_worker(
                id,
                url,
                output_path,
                referrer,
                cookies,
                http_method,
                body,
                content_type,
                connections,
                auto_extract,
                false,
            );
        }
    }

    pub fn extract_now(&self, id: u64) {
        let path_opt = {
            let mut state = self.inner.lock().unwrap();
            if let Some(entry) = state.entries.iter_mut().find(|e| e.id == id) {
                if matches!(entry.status, DownloadStatus::Completed | DownloadStatus::Failed) {
                    entry.status = DownloadStatus::Extracting;
                    entry.error = None;
                    entry.note = Some("Extracting archive...".to_string());
                    Some(entry.output_path.clone())
                } else {
                    None
                }
            } else {
                None
            }
        };

        if let Some(path) = path_opt {
            let inner = self.inner.clone();
            self.rt.spawn_blocking(move || {
                let dest = extract_dest_for(&path);
                let result = extract_archive(&path, &dest);
                let mut state = inner.lock().unwrap();
                if let Some(entry) = state.entries.iter_mut().find(|e| e.id == id) {
                    match result {
                        Ok(report) => {
                            entry.status = DownloadStatus::Completed;
                            entry.error = None;
                            entry.note = Some(format!(
                                "Extracted {} file(s) to {}",
                                report.files_extracted,
                                dest.file_name().unwrap_or_default().to_string_lossy()
                            ));
                        }
                        Err(PrismError::HelperRequired { tool, reason }) => {
                    let mut state = inner.lock().unwrap();
                    if let Some(entry) = state.entries.iter_mut().find(|e| e.id == id) {
                        entry.status = DownloadStatus::Queued;
                        entry.speed_bps = 0.0;
                        entry.eta_seconds = None;
                        entry.note = Some(format!("Waiting for approval to install {tool}..."));
                    }
                    state.pending_helper_prompt = Some(HelperPrompt {
                        download_id: id,
                        tool,
                        reason,
                    });
                }
                Err(err) => {
                            entry.status = DownloadStatus::Failed;
                            entry.note = None;
                            entry.error = Some(format!("Extraction failed: {err}"));
                        }
                    }
                }
            });
        }
    }

    pub fn convert_now(&self, id: u64, target_ext: String) {
        let path_opt = {
            let mut state = self.inner.lock().unwrap();
            if let Some(entry) = state.entries.iter_mut().find(|e| e.id == id) {
                if matches!(entry.status, DownloadStatus::Completed | DownloadStatus::Failed) {
                    entry.status = DownloadStatus::Converting;
                    entry.error = None;
                    entry.note = Some(format!("Converting to .{target_ext}..."));
                    Some(entry.output_path.clone())
                } else {
                    None
                }
            } else {
                None
            }
        };

        if let Some(path) = path_opt {
            let inner = self.inner.clone();
            self.rt.spawn_blocking(move || {
                let result = convert_file(&path, &target_ext, None);
                let mut state = inner.lock().unwrap();
                if let Some(entry) = state.entries.iter_mut().find(|e| e.id == id) {
                    match result {
                        Ok(out_path) => {
                            entry.status = DownloadStatus::Completed;
                            entry.error = None;
                            entry.note = Some(format!(
                                "Converted to {}",
                                out_path.file_name().unwrap_or_default().to_string_lossy()
                            ));
                        }
                        Err(PrismError::HelperRequired { tool, reason }) => {
                    let mut state = inner.lock().unwrap();
                    if let Some(entry) = state.entries.iter_mut().find(|e| e.id == id) {
                        entry.status = DownloadStatus::Queued;
                        entry.speed_bps = 0.0;
                        entry.eta_seconds = None;
                        entry.note = Some(format!("Waiting for approval to install {tool}..."));
                    }
                    state.pending_helper_prompt = Some(HelperPrompt {
                        download_id: id,
                        tool,
                        reason,
                    });
                }
                Err(err) => {
                            entry.status = DownloadStatus::Failed;
                            entry.note = None;
                            entry.error = Some(err.to_string());
                        }
                    }
                }
            });
        }
    }

    pub fn clear_completed(&self) {
        self.inner
            .lock()
            .unwrap()
            .entries
            .retain(|e| e.status != DownloadStatus::Completed);
    }

    pub fn remove(&self, id: u64) {
        self.inner.lock().unwrap().entries.retain(|e| e.id != id);
    }

    pub fn open_folder(&self, path: &Path) {
        let folder = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        #[cfg(windows)]
        {
            let _ = Command::new("explorer").arg(folder).spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = Command::new("open").arg(folder).spawn();
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let _ = Command::new("xdg-open").arg(folder).spawn();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_worker(
        &self,
        id: u64,
        url: String,
        output_path: PathBuf,
        referrer: Option<String>,
        cookies: Option<String>,
        http_method: String,
        body: Option<String>,
        content_type: Option<String>,
        connections: usize,
        auto_extract: bool,
        allow_helper_install: bool,
    ) {
        let inner = self.inner.clone();
        self.rt.spawn(async move {
            {
                let mut state = inner.lock().unwrap();
                if let Some(entry) = state.entries.iter_mut().find(|e| e.id == id) {
                    entry.status = DownloadStatus::Downloading;
                }
            }

            let speed_tracker = Arc::new(Mutex::new((Instant::now(), 0u64, 0.0f64)));
            let inner_cb = inner.clone();
            let progress = Arc::new(move |done: u64, total: Option<u64>| {
                let speed_bps = {
                    let mut tr = speed_tracker.lock().unwrap();
                    let dt = tr.0.elapsed().as_secs_f64();
                    if dt >= 0.25 {
                        let inst = done.saturating_sub(tr.1) as f64 / dt;
                        tr.2 = if tr.2 == 0.0 {
                            inst
                        } else {
                            tr.2 * 0.65 + inst * 0.35
                        };
                        tr.0 = Instant::now();
                        tr.1 = done;
                    }
                    tr.2
                };

                let eta_seconds = match total {
                    Some(t) if t > done && speed_bps > 1.0 => {
                        Some(((t - done) as f64 / speed_bps).ceil() as u64)
                    }
                    Some(t) if t <= done => Some(0),
                    _ => None,
                };

                let mut state = inner_cb.lock().unwrap();
                if let Some(entry) = state.entries.iter_mut().find(|e| e.id == id) {
                    entry.downloaded_bytes = done;
                    entry.total_bytes = total;
                    entry.speed_bps = speed_bps;
                    entry.eta_seconds = eta_seconds;
                }
            });

            let inner_seg = inner.clone();
            let seg_progress = Arc::new(move |segments: Vec<SegmentProgress>| {
                let mut state = inner_seg.lock().unwrap();
                if let Some(entry) = state.entries.iter_mut().find(|e| e.id == id) {
                    entry.used_segments = segments.len();
                    entry.stolen_segments = segments.iter().filter(|s| s.stolen).count();
                    entry.segments = segments;
                }
            });

            let mut opts = DownloadOptions::new(url);
            opts.output_path = Some(output_path.clone());
            opts.referrer = referrer;
            opts.cookies = cookies;
            opts.method = http_method;
            opts.body = body;
            opts.content_type = content_type;
            opts.connections = connections;
            opts.allow_helper_install = allow_helper_install;
            opts.progress = Some(progress);
            opts.segments_progress = Some(seg_progress);

            match download_file(opts).await {
                Ok(res) => {
                    let is_archive = is_supported_archive(&res.output_path);

                    {
                        let mut state = inner.lock().unwrap();
                        if let Some(entry) = state.entries.iter_mut().find(|e| e.id == id) {
                            entry.output_path = res.output_path.clone();
                            if let Some(name) = res.output_path.file_name() {
                                entry.filename = name.to_string_lossy().to_string();
                            }
                            entry.downloaded_bytes = res.bytes_written;
                            entry.total_bytes = Some(res.bytes_written);
                            entry.used_segments = res.used_segments;
                            entry.stolen_segments = res.stolen_segments;
                            entry.speed_bps = 0.0;
                            entry.eta_seconds = Some(0);
                            entry.status = if auto_extract && is_archive {
                                DownloadStatus::Extracting
                            } else {
                                DownloadStatus::Completed
                            };
                        }
                    }

                    if auto_extract && is_archive {
                        let archive_path = res.output_path;
                        let dest = extract_dest_for(&archive_path);
                        let extract_res = tokio::task::spawn_blocking(move || {
                            extract_archive(&archive_path, &dest)
                        })
                        .await;

                        let mut state = inner.lock().unwrap();
                        if let Some(entry) = state.entries.iter_mut().find(|e| e.id == id) {
                            match extract_res {
                                Ok(Ok(report)) => {
                                    entry.status = DownloadStatus::Completed;
                                    entry.note =
                                        Some(format!("Extracted {} file(s)", report.files_extracted));
                                }
                                Ok(Err(e)) => {
                                    entry.status = DownloadStatus::Failed;
                                    entry.error = Some(format!("Extraction failed: {e}"));
                                }
                                Err(e) => {
                                    entry.status = DownloadStatus::Failed;
                                    entry.error = Some(format!("Extraction task panicked: {e}"));
                                }
                            }
                        }
                    }
                }
                Err(PrismError::HelperRequired { tool, reason }) => {
                    let mut state = inner.lock().unwrap();
                    if let Some(entry) = state.entries.iter_mut().find(|e| e.id == id) {
                        entry.status = DownloadStatus::Queued;
                        entry.speed_bps = 0.0;
                        entry.eta_seconds = None;
                        entry.note = Some(format!("Waiting for approval to install {tool}..."));
                    }
                    state.pending_helper_prompt = Some(HelperPrompt {
                        download_id: id,
                        tool,
                        reason,
                    });
                }
                Err(err) => {
                    let mut state = inner.lock().unwrap();
                    if let Some(entry) = state.entries.iter_mut().find(|e| e.id == id) {
                        entry.status = DownloadStatus::Failed;
                        entry.speed_bps = 0.0;
                        entry.eta_seconds = None;
                        entry.error = Some(err.to_string());
                    }
                }
            }
        });
    }
}

fn guess_filename_from_url(url: &str) -> String {
    if url.to_ascii_lowercase().starts_with("magnet:?") {
        return "torrent-download".to_string();
    }
    let clean = url.split('?').next().unwrap_or(url);
    let name = clean.rsplit('/').next().unwrap_or("download.bin");
    if name.is_empty() {
        "index.html".to_string()
    } else {
        name.to_string()
    }
}

fn extract_dest_for(archive_path: &Path) -> PathBuf {
    let name = archive_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    for suffix in [".tar.gz", ".tar.zst", ".tar.bz2", ".tar.xz"] {
        if name.to_ascii_lowercase().ends_with(suffix) && name.len() > suffix.len() {
            return archive_path.with_file_name(&name[..name.len() - suffix.len()]);
        }
    }
    let stem = archive_path
        .file_stem()
        .unwrap_or_default()
        .to_os_string();
    archive_path.with_file_name(stem)
}
