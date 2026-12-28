use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Cursor};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use flate2::read::GzDecoder;
use rayon::prelude::*;
use tar::Archive;
use zip::ZipArchive;

use crate::error::{PrismError, Result};

#[derive(Debug, Clone)]
pub struct ExtractReport {
    pub files_extracted: u64,
    pub bytes_extracted: u64,
}

/// Returns `true` when `path` has a supported archive/compressed extension.
pub fn is_supported_archive(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    [
        ".zip",
        ".7z",
        ".tar",
        ".tar.gz",
        ".tgz",
        ".tar.zst",
        ".tzst",
        ".tar.xz",
        ".txz",
        ".tar.bz2",
        ".tbz2",
        ".gz",
        ".zst",
        ".xz",
        ".bz2",
        ".rar",
    ]
    .iter()
    .any(|ext| name.ends_with(ext))
}

/// Automatically selects the fastest built-in pure-Rust extractor based on archive format:
/// - `.zip`: parallel multi-threaded `rayon` extractor (built-in)
/// - `.7z`: pure-Rust `sevenz-rust` extractor (built-in, zero external tools!)
/// - `.tar`, `.tar.gz`/`.tgz`, `.tar.zst`/`.tzst`, `.tar.xz`/`.txz`, `.tar.bz2`/`.tbz2`, `.gz`, `.zst`, `.xz`, `.bz2`: pure-Rust (built-in!)
/// - `.rar`: falls back to system `7z` (RAR is proprietary)
pub fn extract_archive(archive_path: &Path, dest_dir: &Path) -> Result<ExtractReport> {
    let name = archive_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if name.ends_with(".zip") {
        extract_zip_parallel(archive_path, dest_dir)
    } else if name.ends_with(".7z") {
        extract_7z_native(archive_path, dest_dir)
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        extract_tar_gz(archive_path, dest_dir)
    } else if name.ends_with(".tar.zst") || name.ends_with(".tzst") {
        extract_tar_zst(archive_path, dest_dir)
    } else if name.ends_with(".tar.xz") || name.ends_with(".txz") {
        extract_tar_xz(archive_path, dest_dir)
    } else if name.ends_with(".tar.bz2") || name.ends_with(".tbz2") {
        extract_tar_bz2(archive_path, dest_dir)
    } else if name.ends_with(".tar") {
        extract_tar_plain(archive_path, dest_dir)
    } else if name.ends_with(".gz") {
        extract_single_gz(archive_path, dest_dir)
    } else if name.ends_with(".zst") {
        extract_single_zst(archive_path, dest_dir)
    } else if name.ends_with(".xz") {
        extract_single_xz(archive_path, dest_dir)
    } else if name.ends_with(".bz2") {
        extract_single_bz2(archive_path, dest_dir)
    } else if name.ends_with(".rar") {
        extract_with_system_tool(archive_path, dest_dir)
    } else {
        Err(PrismError::Unsupported(format!(
            "Unsupported archive format for '{}'",
            archive_path.display()
        )))
    }
}

/// Pure-Rust `.7z` extraction via `sevenz-rust` (zero external tools required).
fn extract_7z_native(archive_path: &Path, dest_dir: &Path) -> Result<ExtractReport> {
    fs::create_dir_all(dest_dir)?;
    let mut files = 0u64;
    let mut bytes = 0u64;

    sevenz_rust::decompress_file_with_extract_fn(archive_path, dest_dir, |entry, reader, dest| {
        if entry.is_directory() {
            fs::create_dir_all(dest)?;
            return Ok(true);
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut writer = BufWriter::with_capacity(256 * 1024, File::create(dest)?);
        let copied = io::copy(reader, &mut writer)?;
        files += 1;
        bytes += copied;
        Ok(true)
    })
    .map_err(|e| PrismError::Io(io::Error::new(io::ErrorKind::Other, e.to_string())))?;

    Ok(ExtractReport {
        files_extracted: files,
        bytes_extracted: bytes,
    })
}

/// Extract a `.zip` archive in parallel using `rayon`.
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
                        return Err(PrismError::Io(io::Error::new(
                            io::ErrorKind::Other,
                            e.to_string(),
                        )))
                    }
                };

                let mut entry = archive.by_index(index)?;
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

fn unpack_tar_reader<R: io::Read>(mut archive: Archive<R>, dest_dir: &Path) -> Result<ExtractReport> {
    fs::create_dir_all(dest_dir)?;
    let mut files = 0u64;
    let mut bytes = 0u64;

    for entry_res in archive.entries()? {
        let mut entry = entry_res?;
        let size = entry.size();
        if entry.unpack_in(dest_dir)? {
            files += 1;
            bytes += size;
        }
    }

    Ok(ExtractReport {
        files_extracted: files,
        bytes_extracted: bytes,
    })
}

fn extract_tar_plain(archive_path: &Path, dest_dir: &Path) -> Result<ExtractReport> {
    let file = BufReader::with_capacity(512 * 1024, File::open(archive_path)?);
    unpack_tar_reader(Archive::new(file), dest_dir)
}

fn extract_tar_gz(archive_path: &Path, dest_dir: &Path) -> Result<ExtractReport> {
    let file = BufReader::with_capacity(512 * 1024, File::open(archive_path)?);
    let decoder = GzDecoder::new(file);
    unpack_tar_reader(Archive::new(decoder), dest_dir)
}

fn extract_tar_zst(archive_path: &Path, dest_dir: &Path) -> Result<ExtractReport> {
    let file = BufReader::with_capacity(512 * 1024, File::open(archive_path)?);
    let decoder = zstd::stream::read::Decoder::new(file)?;
    unpack_tar_reader(Archive::new(decoder), dest_dir)
}

fn extract_tar_xz(archive_path: &Path, dest_dir: &Path) -> Result<ExtractReport> {
    let mut reader = BufReader::with_capacity(512 * 1024, File::open(archive_path)?);
    let mut decompressed = Vec::new();
    lzma_rs::xz_decompress(&mut reader, &mut decompressed)
        .map_err(|e| PrismError::Io(io::Error::new(io::ErrorKind::InvalidData, e.to_string())))?;
    unpack_tar_reader(Archive::new(Cursor::new(decompressed)), dest_dir)
}

fn extract_tar_bz2(archive_path: &Path, dest_dir: &Path) -> Result<ExtractReport> {
    let file = BufReader::with_capacity(512 * 1024, File::open(archive_path)?);
    let decoder = bzip2_rs::DecoderReader::new(file);
    unpack_tar_reader(Archive::new(decoder), dest_dir)
}

fn extract_single_gz(archive_path: &Path, dest_dir: &Path) -> Result<ExtractReport> {
    fs::create_dir_all(dest_dir)?;
    let out_name = archive_path.file_stem().unwrap_or_default().to_os_string();
    let out_path = dest_dir.join(out_name);
    let mut decoder = GzDecoder::new(BufReader::with_capacity(512 * 1024, File::open(archive_path)?));
    let mut writer = BufWriter::with_capacity(512 * 1024, File::create(&out_path)?);
    let copied = io::copy(&mut decoder, &mut writer)?;
    Ok(ExtractReport {
        files_extracted: 1,
        bytes_extracted: copied,
    })
}

fn extract_single_zst(archive_path: &Path, dest_dir: &Path) -> Result<ExtractReport> {
    fs::create_dir_all(dest_dir)?;
    let out_name = archive_path.file_stem().unwrap_or_default().to_os_string();
    let out_path = dest_dir.join(out_name);
    let mut decoder = zstd::stream::read::Decoder::new(BufReader::with_capacity(512 * 1024, File::open(archive_path)?))?;
    let mut writer = BufWriter::with_capacity(512 * 1024, File::create(&out_path)?);
    let copied = io::copy(&mut decoder, &mut writer)?;
    Ok(ExtractReport {
        files_extracted: 1,
        bytes_extracted: copied,
    })
}

fn extract_single_xz(archive_path: &Path, dest_dir: &Path) -> Result<ExtractReport> {
    fs::create_dir_all(dest_dir)?;
    let out_name = archive_path.file_stem().unwrap_or_default().to_os_string();
    let out_path = dest_dir.join(out_name);
    let mut reader = BufReader::with_capacity(512 * 1024, File::open(archive_path)?);
    let mut writer = BufWriter::with_capacity(512 * 1024, File::create(&out_path)?);
    lzma_rs::xz_decompress(&mut reader, &mut writer)
        .map_err(|e| PrismError::Io(io::Error::new(io::ErrorKind::InvalidData, e.to_string())))?;
    let bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    Ok(ExtractReport {
        files_extracted: 1,
        bytes_extracted: bytes,
    })
}

fn extract_single_bz2(archive_path: &Path, dest_dir: &Path) -> Result<ExtractReport> {
    fs::create_dir_all(dest_dir)?;
    let out_name = archive_path.file_stem().unwrap_or_default().to_os_string();
    let out_path = dest_dir.join(out_name);
    let mut decoder = bzip2_rs::DecoderReader::new(BufReader::with_capacity(512 * 1024, File::open(archive_path)?));
    let mut writer = BufWriter::with_capacity(512 * 1024, File::create(&out_path)?);
    let copied = io::copy(&mut decoder, &mut writer)?;
    Ok(ExtractReport {
        files_extracted: 1,
        bytes_extracted: copied,
    })
}

fn extract_with_system_tool(archive_path: &Path, dest_dir: &Path) -> Result<ExtractReport> {
    fs::create_dir_all(dest_dir)?;
    for tool in ["7z", "7za"] {
        let mut cmd = Command::new(tool);
        cmd.args([
            "x",
            "-y",
            &format!("-o{}", dest_dir.to_string_lossy()),
            &archive_path.to_string_lossy(),
        ]);
        crate::tools::hide_console(&mut cmd);
        let status = cmd.status();
        if let Ok(s) = status {
            if s.success() {
                return Ok(ExtractReport {
                    files_extracted: 1,
                    bytes_extracted: 0,
                });
            }
        }
    }

    Err(PrismError::Unsupported(
        "Extracting proprietary .rar archives requires 7-Zip (`7z`) on PATH.".into(),
    ))
}
