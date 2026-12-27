use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub setup_complete: bool,
    pub autopilot_enabled: bool,
    pub download_dir: PathBuf,
    pub connections: usize,
    pub auto_extract_zip: bool,
    pub auto_start_on_login: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            setup_complete: false,
            autopilot_enabled: true,
            download_dir: default_download_dir(),
            connections: 8,
            auto_extract_zip: true,
            auto_start_on_login: false,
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
        #[cfg(not(windows))]
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg)
                .join("prism-downloader")
                .join("config.json");
        }
        #[cfg(not(windows))]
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

    pub fn apply_autostart(&self) {
        #[cfg(windows)]
        {
            use std::process::Command;
            let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
            let value_name = "PrismDownloader";
            if self.auto_start_on_login {
                if let Ok(exe) = std::env::current_exe() {
                    let quoted = format!("\"{}\"", exe.display());
                    let _ = Command::new("reg")
                        .args(["add", key, "/v", value_name, "/t", "REG_SZ", "/d", &quoted, "/f"])
                        .output();
                }
            } else {
                let _ = Command::new("reg")
                    .args(["delete", key, "/v", value_name, "/f"])
                    .output();
            }
        }
    }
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
