use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::Client;
use tracing::info;

use crate::error::{PrismError, Result};
use crate::extract::extract_archive;

/// Helper to prevent Windows from flashing a visible CMD console window when a GUI app runs a CLI binary.
#[cfg(windows)]
pub fn hide_console(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW)
}

#[cfg(not(windows))]
pub fn hide_console(cmd: &mut Command) -> &mut Command {
    cmd
}

/// Directory where Prism stores auto-fetched standalone helper binaries (zero manual user install).
pub fn managed_bin_dir() -> PathBuf {
    #[cfg(windows)]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("PrismDownloader").join("bin");
    }
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("PrismDownloader")
            .join("bin");
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("prism-downloader").join("bin");
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("prism-downloader")
            .join("bin");
    }
    PathBuf::from("prism-bin")
}

fn exe_name(base: &str) -> String {
    #[cfg(windows)]
    {
        format!("{base}.exe")
    }
    #[cfg(not(windows))]
    {
        base.to_string()
    }
}

/// Resolves a helper binary from Prism's managed `bin/` directory or system `PATH`.
pub fn resolve_tool(base: &str, version_flag: &str) -> Option<PathBuf> {
    let managed = managed_bin_dir().join(exe_name(base));
    if managed.exists() {
        return Some(managed);
    }

    // Check next to the running executable (portable/bundled layouts).
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let bundled = parent.join(exe_name(base));
            if bundled.exists() {
                return Some(bundled);
            }
            let bundled_bin = parent.join("bin").join(exe_name(base));
            if bundled_bin.exists() {
                return Some(bundled_bin);
            }
        }
    }

    let mut cmd = Command::new(base);
    cmd.arg(version_flag);
    hide_console(&mut cmd);
    let ok = cmd.output().map(|o| o.status.success()).unwrap_or(false);
    if ok {
        Some(PathBuf::from(base))
    } else {
        None
    }
}

/// Ensures `yt-dlp` is available, automatically downloading the official standalone binary on first use.
pub async fn ensure_ytdlp(progress: Option<crate::download::ProgressCallback>) -> Result<PathBuf> {
    if let Some(path) = resolve_tool("yt-dlp", "--version") {
        return Ok(path);
    }

    let bin_dir = managed_bin_dir();
    fs::create_dir_all(&bin_dir)?;
    let target = bin_dir.join(exe_name("yt-dlp"));

    #[cfg(windows)]
    let url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
    #[cfg(target_os = "macos")]
    let url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos";
    #[cfg(all(unix, not(target_os = "macos")))]
    let url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp";

    info!("Auto-fetching yt-dlp helper into {}", target.display());
    download_to_file(url, &target, progress).await?;
    make_executable(&target);
    Ok(target)
}

/// Ensures `ffmpeg` is available, automatically downloading a standalone build on first use.
pub fn ensure_ffmpeg_blocking() -> Result<PathBuf> {
    if let Some(path) = resolve_tool("ffmpeg", "-version") {
        return Ok(path);
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| PrismError::Conversion(format!("Failed to initialize runtime for ffmpeg fetch: {e}")))?;
    rt.block_on(ensure_ffmpeg())
}

pub async fn ensure_ffmpeg() -> Result<PathBuf> {
    ensure_ffmpeg_with_progress(None).await
}

/// Same as [`ensure_ffmpeg`], optionally reporting download progress while the one-time
/// standalone ffmpeg build is fetched on first use.
pub async fn ensure_ffmpeg_with_progress(
    progress: Option<crate::download::ProgressCallback>,
) -> Result<PathBuf> {
    if let Some(path) = resolve_tool("ffmpeg", "-version") {
        return Ok(path);
    }

    let bin_dir = managed_bin_dir();
    fs::create_dir_all(&bin_dir)?;
    let target = bin_dir.join(exe_name("ffmpeg"));

    #[cfg(windows)]
    let (url, archive_name) = (
        "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
        "ffmpeg-temp.zip",
    );
    #[cfg(target_os = "macos")]
    let (url, archive_name) = (
        "https://evermeet.cx/ffmpeg/getrelease/zip",
        "ffmpeg-temp.zip",
    );
    #[cfg(all(unix, not(target_os = "macos")))]
    let (url, archive_name) = (
        "https://github.com/BtbN/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-linux64-gpl.tar.xz",
        "ffmpeg-temp.tar.xz",
    );

    let archive_path = bin_dir.join(archive_name);
    let extract_dir = bin_dir.join("_ffmpeg_extract");

    info!("Auto-fetching ffmpeg helper into {}", bin_dir.display());
    download_to_file(url, &archive_path, progress).await?;
    let _ = fs::remove_dir_all(&extract_dir);
    extract_archive(&archive_path, &extract_dir)?;

    let found = find_file_recursive(&extract_dir, &exe_name("ffmpeg"))
        .ok_or_else(|| PrismError::Conversion("Downloaded ffmpeg archive did not contain ffmpeg binary".into()))?;
    if target.exists() {
        let _ = fs::remove_file(&target);
    }
    fs::rename(&found, &target).or_else(|_| {
        fs::copy(&found, &target)?;
        Ok::<(), io::Error>(())
    })?;
    make_executable(&target);

    // Also keep ffprobe next to ffmpeg when present; yt-dlp uses it for media inspection.
    if let Some(found_probe) = find_file_recursive(&extract_dir, &exe_name("ffprobe")) {
        let probe_target = bin_dir.join(exe_name("ffprobe"));
        if probe_target.exists() {
            let _ = fs::remove_file(&probe_target);
        }
        let _ = fs::rename(&found_probe, &probe_target).or_else(|_| {
            fs::copy(&found_probe, &probe_target)?;
            Ok::<(), io::Error>(())
        });
        make_executable(&probe_target);
    }

    let _ = fs::remove_file(&archive_path);
    let _ = fs::remove_dir_all(&extract_dir);
    Ok(target)
}

/// Ensures `aria2c` is available on Windows automatically (or checks `PATH` / managed `bin/` on all OSes).
pub async fn ensure_aria2c(progress: Option<crate::download::ProgressCallback>) -> Result<PathBuf> {
    if let Some(path) = resolve_tool("aria2c", "--version") {
        return Ok(path);
    }

    #[cfg(windows)]
    {
        let bin_dir = managed_bin_dir();
        fs::create_dir_all(&bin_dir)?;
        let target = bin_dir.join("aria2c.exe");
        let url = "https://github.com/aria2/aria2/releases/download/release-1.37.0/aria2-1.37.0-win-64bit-build1.zip";
        let archive_path = bin_dir.join("aria2-temp.zip");
        let extract_dir = bin_dir.join("_aria2_extract");

        info!("Auto-fetching aria2c helper into {}", bin_dir.display());
        download_to_file(url, &archive_path, progress).await?;
        let _ = fs::remove_dir_all(&extract_dir);
        extract_archive(&archive_path, &extract_dir)?;

        let found = find_file_recursive(&extract_dir, "aria2c.exe").ok_or_else(|| {
            PrismError::Unsupported("Downloaded aria2 archive did not contain aria2c.exe".into())
        })?;
        if target.exists() {
            let _ = fs::remove_file(&target);
        }
        fs::rename(&found, &target).or_else(|_| {
            fs::copy(&found, &target)?;
            Ok::<(), io::Error>(())
        })?;

        let _ = fs::remove_file(&archive_path);
        let _ = fs::remove_dir_all(&extract_dir);
        return Ok(target);
    }

    #[cfg(not(windows))]
    {
        Err(PrismError::Unsupported(
            "Torrent/magnet downloads on macOS/Linux need `aria2c` (install via `brew install aria2` or `sudo apt install aria2`).".into(),
        ))
    }
}

async fn download_to_file(
    url: &str,
    dest: &Path,
    progress: Option<crate::download::ProgressCallback>,
) -> Result<()> {
    let client = Client::builder()
        .user_agent(concat!("PrismDownloader/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .build()?;

    let resp = client.get(url).send().await?;
    if !resp.status().is_success() {
        return Err(PrismError::UnexpectedStatus {
            status: resp.status().as_u16(),
            url: url.to_string(),
        });
    }

    let total = resp.content_length();
    let mut done = 0u64;
    let tmp = dest.with_extension("tmp");
    let mut file = File::create(&tmp)?;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk?;
        file.write_all(&bytes)?;
        done += bytes.len() as u64;
        if let Some(cb) = &progress {
            cb(done, total);
        }
    }
    file.flush()?;
    drop(file);

    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    fs::rename(&tmp, dest)?;
    Ok(())
}

fn find_file_recursive(dir: &Path, filename: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_file_recursive(&path, filename) {
                return Some(found);
            }
        } else if path
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.eq_ignore_ascii_case(filename))
            .unwrap_or(false)
        {
            return Some(path);
        }
    }
    None
}

fn make_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(path, perms);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}
