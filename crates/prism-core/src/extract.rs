use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use rayon::prelude::*;
use zip::ZipArchive;

use crate::error::Result;

#[derive(Debug, Clone)]
pub struct ExtractReport {
    pub files_extracted: u64,
    pub bytes_extracted: u64,
}

/// Extract a `.zip` archive in parallel using `rayon`.
/// Each worker thread opens its own `ZipArchive` handle once (via `try_for_each_init`),
/// keeping extraction lock-free and avoiding re-parsing the central directory per file.
pub fn extract_zip_parallel(archive_path: &Path, dest_dir: &Path) -> Result<ExtractReport> {
    fs::create_dir_all(dest_dir)?;

    let probe_file = File::open(archive_path)?;
    let probe_archive = ZipArchive::new(probe_file)?;
    let entry_count = probe_archive.len();
    drop(probe_archive);

    let files_extracted = AtomicU64::new(0);
    let bytes_extracted = AtomicU64::new(0);

    (0..entry_count)
        .into_par_iter()
        .try_for_each_init(
            || -> Result<ZipArchive<File>> {
                let f = File::open(archive_path)?;
                Ok(ZipArchive::new(f)?)
            },
            |archive_res, index| -> Result<()> {
                let archive = match archive_res {
                    Ok(a) => a,
                    Err(e) => {
                        return Err(crate::error::PrismError::Io(io::Error::new(
                            io::ErrorKind::Other,
                            e.to_string(),
                        )))
                    }
                };

                let mut entry = archive.by_index(index)?;
                // `enclosed_name` protects against zip-slip path traversal attacks.
                let Some(rel_path) = entry.enclosed_name() else {
                    return Ok(());
                };
                let out_path = dest_dir.join(rel_path);

                if entry.is_dir() {
                    fs::create_dir_all(&out_path)?;
                } else {
                    if let Some(parent) = out_path.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    let out_file = File::create(&out_path)?;
                    let mut writer = BufWriter::with_capacity(256 * 1024, out_file);
                    let copied = io::copy(&mut entry, &mut writer)?;
                    files_extracted.fetch_add(1, Ordering::Relaxed);
                    bytes_extracted.fetch_add(copied, Ordering::Relaxed);
                }

                Ok(())
            },
        )?;

    Ok(ExtractReport {
        files_extracted: files_extracted.load(Ordering::Relaxed),
        bytes_extracted: bytes_extracted.load(Ordering::Relaxed),
    })
}
