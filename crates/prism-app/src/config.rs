use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub setup_complete: bool,
    pub extension_connected: bool,
    pub autopilot_enabled: bool,
    pub download_dir: PathBuf,
    pub connections: usize,
    pub auto_extract_zip: bool,
    pub auto_start_on_login: bool,
    pub minimize_to_tray: bool,
    pub desktop_shortcut: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            setup_complete: false,
            extension_connected: false,
            autopilot_enabled: true,
            download_dir: default_download_dir(),
            connections: 8,
            auto_extract_zip: true,
            auto_start_on_login: false,
            minimize_to_tray: true,
            desktop_shortcut: true,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        #[cfg(windows)]
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata)
                .join("PrismDownloader")
                .join("config.json");
        }
        #[cfg(target_os = "macos")]
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("PrismDownloader")
                .join("config.json");
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg)
                .join("prism-downloader")
                .join("config.json");
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("prism-downloader")
                .join("config.json");
        }
        PathBuf::from("prism-config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<Self>(&raw) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_vec_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
    }

    /// Cross-OS login autostart using native OS files (no `reg.exe` / shell calls).
    pub fn apply_autostart(&self) {
        #[cfg(windows)]
        {
            let Some(appdata) = std::env::var_os("APPDATA") else {
                return;
            };
            let startup_dir = PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Startup");
            let shortcut_path = startup_dir.join("Prism Downloader.url");
            // Remove any legacy .lnk entry from older installers so Windows never launches 2 instances.
            let legacy_lnk = startup_dir.join("Prism Downloader.lnk");
            let _ = fs::remove_file(&legacy_lnk);
            if self.auto_start_on_login {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = fs::create_dir_all(&startup_dir);
                    write_windows_url_shortcut(&shortcut_path, &exe);
                }
            } else {
                let _ = fs::remove_file(&shortcut_path);
            }
        }

        #[cfg(target_os = "macos")]
        {
            let Some(home) = std::env::var_os("HOME") else {
                return;
            };
            let agents_dir = PathBuf::from(home).join("Library").join("LaunchAgents");
            let plist_path = agents_dir.join("io.everythinginrust.prism-downloader.plist");
            if self.auto_start_on_login {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = fs::create_dir_all(&agents_dir);
                    let plist = format!(
                        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>io.everythinginrust.prism-downloader</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#,
                        exe.to_string_lossy()
                    );
                    let _ = fs::write(&plist_path, plist);
                }
            } else {
                let _ = fs::remove_file(&plist_path);
            }
        }

        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let Some(home) = std::env::var_os("HOME") else {
                return;
            };
            let autostart_dir = PathBuf::from(home).join(".config").join("autostart");
            let desktop_path = autostart_dir.join("prism-downloader.desktop");
            if self.auto_start_on_login {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = fs::create_dir_all(&autostart_dir);
                    write_linux_desktop_entry(&desktop_path, &exe);
                }
            } else {
                let _ = fs::remove_file(&desktop_path);
            }
        }
    }

    /// Cross-OS Desktop shortcut creator/remover.
    pub fn apply_desktop_shortcut(&self) {
        #[cfg(windows)]
        {
            let Some(profile) = std::env::var_os("USERPROFILE") else {
                return;
            };
            let desktop = PathBuf::from(profile).join("Desktop");
            let url_path = desktop.join("Prism Downloader.url");
            let lnk_path = desktop.join("Prism Downloader.lnk");
            if self.desktop_shortcut {
                // If the installer already created a native .lnk shortcut, remove any legacy .url duplicate.
                if lnk_path.exists() {
                    let _ = fs::remove_file(&url_path);
                } else if let Ok(exe) = std::env::current_exe() {
                    write_windows_url_shortcut(&url_path, &exe);
                }
            } else {
                let _ = fs::remove_file(&url_path);
                let _ = fs::remove_file(&lnk_path);
            }
        }

        #[cfg(target_os = "macos")]
        {
            let Some(home) = std::env::var_os("HOME") else {
                return;
            };
            let desktop = PathBuf::from(home).join("Desktop");
            let link_path = desktop.join("Prism Downloader.app");
            let cmd_path = desktop.join("Prism Downloader.command");
            if self.desktop_shortcut {
                if let Ok(exe) = std::env::current_exe() {
                    // If running inside a .app bundle, symlink the .app; otherwise create an executable launcher.
                    if let Some(app_bundle) = exe
                        .ancestors()
                        .find(|p| p.extension().and_then(|s| s.to_str()) == Some("app"))
                    {
                        let _ = fs::remove_file(&cmd_path);
                        let _ = fs::remove_file(&link_path);
                        let _ = std::os::unix::fs::symlink(app_bundle, &link_path);
                    } else {
                        use std::os::unix::fs::PermissionsExt;
                        let script = format!("#!/bin/sh\n\"{}\" &\n", exe.to_string_lossy());
                        if fs::write(&cmd_path, script).is_ok() {
                            let _ = fs::set_permissions(&cmd_path, fs::Permissions::from_mode(0o755));
                        }
                    }
                }
            } else {
                let _ = fs::remove_file(&link_path);
                let _ = fs::remove_file(&cmd_path);
            }
        }

        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let Some(home) = std::env::var_os("HOME") else {
                return;
            };
            let desktop_path = PathBuf::from(home)
                .join("Desktop")
                .join("prism-downloader.desktop");
            if self.desktop_shortcut {
                if let Ok(exe) = std::env::current_exe() {
                    write_linux_desktop_entry(&desktop_path, &exe);
                }
            } else {
                let _ = fs::remove_file(&desktop_path);
            }
        }
    }
}

#[cfg(windows)]
fn write_windows_url_shortcut(shortcut_path: &Path, exe: &Path) {
    let exe_path = exe.to_string_lossy();
    // Properly percent-encode spaces and `#`/`%` so paths like `Prism Downloader\prism-app.exe` launch cleanly.
    let encoded = exe_path
        .replace('%', "%25")
        .replace('\\', "/")
        .replace(' ', "%20")
        .replace('#', "%23");
    let file_url = format!("file:///{encoded}");
    let contents = format!(
        "[InternetShortcut]\r\nURL={file_url}\r\nIconIndex=0\r\nIconFile={exe_path}\r\n"
    );
    let _ = fs::write(shortcut_path, contents);
}

#[cfg(all(unix, not(target_os = "macos")))]
fn write_linux_desktop_entry(entry_path: &Path, exe: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let contents = format!(
        "[Desktop Entry]\nType=Application\nName=Prism Downloader\nComment=Fast multi-connection download manager and parallel ZIP extractor\nExec=\"{}\"\nIcon=prism-downloader\nTerminal=false\nCategories=Network;Utility;\n",
        exe.to_string_lossy()
    );
    if fs::write(entry_path, contents).is_ok() {
        let _ = fs::set_permissions(entry_path, fs::Permissions::from_mode(0o755));
    }
}

pub fn find_extension_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("extension"));
            // macOS bundle: Prism Downloader.app/Contents/MacOS/../Resources/extension
            candidates.push(dir.join("../Resources/extension"));
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(
            PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("prism-downloader")
                .join("extension"),
        );
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("extension"));
    }

    candidates.into_iter().find(|p| p.join("manifest.json").exists())
}

pub fn default_download_dir() -> PathBuf {
    #[cfg(windows)]
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let p = PathBuf::from(home).join("Downloads");
        if p.exists() {
            return p;
        }
    }
    #[cfg(not(windows))]
    if let Some(home) = std::env::var_os("HOME") {
        let p = PathBuf::from(home).join("Downloads");
        if p.exists() {
            return p;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}
