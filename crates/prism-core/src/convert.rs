use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use image::ImageFormat;

use crate::error::{PrismError, Result};

#[derive(Debug, Clone, Default)]
pub struct ToolAvailability {
    pub image_builtin: bool,
    pub ffmpeg: bool,
    pub ytdlp: bool,
    pub aria2c: bool,
}

pub fn available_tools() -> ToolAvailability {
    ToolAvailability {
        image_builtin: true,
        ffmpeg: cmd_exists("ffmpeg", "-version"),
        ytdlp: cmd_exists("yt-dlp", "--version"),
        aria2c: cmd_exists("aria2c", "--version"),
    }
}

fn cmd_exists(bin: &str, flag: &str) -> bool {
    Command::new(bin)
        .arg(flag)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Supported built-in pure-Rust image formats (no external tool required).
pub fn is_image_ext(ext: &str) -> bool {
    matches!(
        ext,
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico" | "tif" | "tiff"
    )
}

/// Supported target extensions shown in the desktop UI converter picker.
pub fn suggested_targets_for(path: &Path) -> &'static [&'static str] {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ext.as_str() {
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "flv" => {
            &["mp3", "wav", "flac", "m4a", "mp4", "mkv", "webm", "gif"]
        }
        "mp3" | "wav" | "flac" | "m4a" | "ogg" | "aac" | "opus" => {
            &["mp3", "wav", "flac", "m4a", "ogg", "opus"]
        }
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico" | "tif" | "tiff" => {
            &["png", "jpg", "webp", "bmp", "gif", "ico", "tiff"]
        }
        _ => &["mp3", "mp4", "wav", "png", "jpg", "webp"],
    }
}

/// Converts media or image files into `target_ext` (e.g. `"mp3"`, `"mp4"`, `"wav"`, `"webp"`, `"png"`).
/// - Images are converted **natively in pure Rust** (zero external dependencies).
/// - Audio/Video conversions (like `.mp4` → `.mp3`, `.mkv` → `.mp4`, `.wav` → `.flac`) use `ffmpeg` if installed.
pub fn convert_file(input: &Path, target_ext: &str, output: Option<&Path>) -> Result<PathBuf> {
    if !input.exists() {
        return Err(PrismError::Conversion(format!(
            "Input file does not exist: {}",
            input.display()
        )));
    }

    let in_ext = input
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let out_ext = target_ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if out_ext.is_empty() {
        return Err(PrismError::Conversion("Target format cannot be empty".into()));
    }

    let out_path = match output {
        Some(p) => p.to_path_buf(),
        None => input.with_extension(&out_ext),
    };

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    // Pure-Rust image conversion (fast, works completely offline on every OS).
    if is_image_ext(&in_ext) && is_image_ext(&out_ext) && in_ext != "gif" {
        let format = match out_ext.as_str() {
            "png" => ImageFormat::Png,
            "jpg" | "jpeg" => ImageFormat::Jpeg,
            "webp" => ImageFormat::WebP,
            "gif" => ImageFormat::Gif,
            "bmp" => ImageFormat::Bmp,
            "ico" => ImageFormat::Ico,
            "tif" | "tiff" => ImageFormat::Tiff,
            _ => {
                return Err(PrismError::Conversion(format!(
                    "Unsupported image target format '.{out_ext}'"
                )))
            }
        };

        let img = image::open(input)
            .map_err(|e| PrismError::Conversion(format!("Failed to decode image: {e}")))?;
        img.save_with_format(&out_path, format)
            .map_err(|e| PrismError::Conversion(format!("Failed to encode .{out_ext}: {e}")))?;
        return Ok(out_path);
    }

    // Audio / Video / universal media conversion via ffmpeg.
    if !cmd_exists("ffmpeg", "-version") {
        return Err(PrismError::Unsupported(
            "Video/audio conversion (e.g. .mp4 -> .mp3) requires `ffmpeg` installed on PATH (e.g. `winget install Gyan.FFmpeg`, `brew install ffmpeg`, or `sudo apt install ffmpeg`). Image conversions work built-in without ffmpeg!".into(),
        ));
    }

    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-i", &input.to_string_lossy()]);

    match out_ext.as_str() {
        "mp3" => {
            cmd.args(["-vn", "-codec:a", "libmp3lame", "-q:a", "2"]);
        }
        "wav" => {
            cmd.args(["-vn", "-codec:a", "pcm_s16le"]);
        }
        "flac" => {
            cmd.args(["-vn", "-codec:a", "flac"]);
        }
        "m4a" => {
            cmd.args(["-vn", "-codec:a", "aac", "-b:a", "192k"]);
        }
        "ogg" => {
            cmd.args(["-vn", "-codec:a", "libvorbis", "-q:a", "5"]);
        }
        "opus" => {
            cmd.args(["-vn", "-codec:a", "libopus", "-b:a", "128k"]);
        }
        _ => {}
    }

    cmd.arg(&out_path);
    let output_res = cmd.output()?;
    if !output_res.status.success() {
        let stderr = String::from_utf8_lossy(&output_res.stderr);
        let tail = stderr.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ");
        return Err(PrismError::Conversion(format!(
            "ffmpeg failed: {tail}"
        )));
    }

    Ok(out_path)
}
