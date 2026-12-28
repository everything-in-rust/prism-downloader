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
        if self.end < self.start {
            return 0;
        }
        self.end - self.start + 1
    }

    pub fn remaining_bytes(&self) -> u64 {
        self.total_bytes().saturating_sub(self.downloaded)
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

    /// Dynamic work stealing: finds the incomplete segment with the largest remaining range.
    /// If that remaining range is at least `min_split_bytes * 2`, splits its undownloaded tail
    /// in half, shrinks the donor segment's `end`, and pushes a brand-new segment for the caller.
    pub fn try_steal_segment(&mut self, min_split_bytes: u64) -> Option<SegmentState> {
        let min_donor_remaining = min_split_bytes.saturating_mul(2);

        let (donor_idx, donor_remaining) = self
            .segments
            .iter()
            .enumerate()
            .filter_map(|(idx, seg)| {
                let rem = seg.remaining_bytes();
                if rem >= min_donor_remaining {
                    Some((idx, rem))
                } else {
                    None
                }
            })
            .max_by_key(|&(_, rem)| rem)?;

        let new_id = self.segments.len();
        let steal_len = donor_remaining / 2;
        if steal_len < min_split_bytes {
            return None;
        }

        let donor = &mut self.segments[donor_idx];
        let new_start = donor.end - steal_len + 1;
        let new_end = donor.end;

        // Guard against any overlap with already-downloaded bytes.
        if new_start <= donor.next_offset() {
            return None;
        }

        donor.end = new_start - 1;

        let stolen = SegmentState {
            id: new_id,
            start: new_start,
            end: new_end,
            downloaded: 0,
        };
        self.segments.push(stolen.clone());
        Some(stolen)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_stealing_splits_largest_remaining_segment_without_overlap() {
        let mut state = DownloadState::new(
            "https://example.com/file.bin".into(),
            PathBuf::from("file.bin"),
            10 * 1024 * 1024,
            2,
            None,
        );
        // Simulate worker 0 finishing early while worker 1 still has all 5 MiB left.
        state.segments[0].downloaded = state.segments[0].total_bytes();

        let stolen = state
            .try_steal_segment(512 * 1024)
            .expect("expected steal to succeed");

        assert_eq!(stolen.id, 2);
        assert_eq!(state.segments[1].end + 1, stolen.start);
        assert_eq!(stolen.end, 10 * 1024 * 1024 - 1);
        assert_eq!(
            state.segments.iter().map(|s| s.total_bytes()).sum::<u64>(),
            10 * 1024 * 1024
        );
    }
}
