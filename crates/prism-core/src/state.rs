use std::fs;
use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};

use crate::error::Result;

/// One contiguous byte range `[start, end]` (inclusive) assigned to a worker.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentState {
    pub id: usize,
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
}

impl SegmentState {
    pub fn total_bytes(&self) -> u64 {
        self.end.saturating_sub(self.start) + 1
    }

    pub fn is_complete(&self) -> bool {
        self.downloaded >= self.total_bytes()
    }

    pub fn next_offset(&self) -> u64 {
        self.start + self.downloaded
    }
}

/// Persisted download state stored beside the `.part` file for crash-safe resume.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadState {
    pub url: String,
    pub output_path: PathBuf,
    pub total_size: u64,
    pub etag: Option<String>,
    pub segments: Vec<SegmentState>,
}

impl DownloadState {
    pub fn new(
        url: String,
        output_path: PathBuf,
        total_size: u64,
        connections: usize,
        etag: Option<String>,
    ) -> Self {
        let count = connections.max(1) as u64;
        let count = count.min(total_size.max(1));
        let base = total_size / count;
        let remainder = total_size % count;

        let mut segments = Vec::with_capacity(count as usize);
        let mut cursor = 0u64;

        for i in 0..count {
            let len = base + if i < remainder { 1 } else { 0 };
            let start = cursor;
            let end = cursor + len - 1;
            segments.push(SegmentState {
                id: i as usize,
                start,
                end,
                downloaded: 0,
            });
            cursor = end + 1;
        }

        Self {
            url,
            output_path,
            total_size,
            etag,
            segments,
        }
    }

    pub fn total_downloaded(&self) -> u64 {
        self.segments.iter().map(|s| s.downloaded).sum()
    }

    pub fn sidecar_path(output_path: &Path) -> PathBuf {
        let mut name = output_path.file_name().unwrap_or_default().to_os_string();
        name.push(".prism.json");
        output_path.with_file_name(name)
    }

    pub fn part_path(output_path: &Path) -> PathBuf {
        let mut name = output_path.file_name().unwrap_or_default().to_os_string();
        name.push(".part");
        output_path.with_file_name(name)
    }

    pub fn load(path: &Path) -> Result<Option<Self>> {
        if !path.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(path)?;
        let state = serde_json::from_str(&raw)?;
        Ok(Some(state))
    }

    pub fn save_atomic(&self, path: &Path) -> Result<()> {
        let tmp = path.with_extension("json.tmp");
        let data = serde_json::to_vec_pretty(self)?;
        fs::write(&tmp, data)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }
}
