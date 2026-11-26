use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO_OWNER: &str = "valentinejeffery";
const REPO_NAME: &str = "Clippy";
const RAW_CARGO_TOML_URL: &str =
    "https://raw.githubusercontent.com/valentinejeffery/Clippy/main/Cargo.toml";
const MAIN_INSTALLER_URL: &str =
    "https://github.com/valentinejeffery/Clippy/raw/main/installer/PersonalClippy-Setup.exe";

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub latest_version: String,
    pub download_url: String,
    pub is_newer: bool,
}

#[derive(Debug, Clone)]
pub enum UpdateEvent {
    CheckFinished(Result<UpdateInfo, String>),
    DownloadFinished(Result<PathBuf, String>),
}

/// Spawns a background thread to check GitHub for a newer release or updated Cargo.toml on `main`.
pub fn check_for_updates_async(
    egui_ctx: eframe::egui::Context,
    tx: mpsc::Sender<UpdateEvent>,
) {
    thread::spawn(move || {
        let result = check_for_updates_blocking();
        let _ = tx.send(UpdateEvent::CheckFinished(result));
        egui_ctx.request_repaint();
    });
}

/// Spawns a background thread to download the NSIS installer to the OS temp directory.
pub fn download_installer_async(
    egui_ctx: eframe::egui::Context,
    url: String,
    tx: mpsc::Sender<UpdateEvent>,
) {
    thread::spawn(move || {
        let result = download_installer_blocking(&url);
        let _ = tx.send(UpdateEvent::DownloadFinished(result));
        egui_ctx.request_repaint();
    });
}

/// Launches the downloaded NSIS installer executable.
pub fn launch_installer(path: &Path) -> Result<(), String> {
    Command::new(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to launch installer: {e}"))
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(60))
        .user_agent(&format!("PersonalClippy/{CURRENT_VERSION}"))
        .build()
}

fn check_for_updates_blocking() -> Result<UpdateInfo, String> {
    let agent = http_agent();

    // 1. Try GitHub Releases API first (in case a tagged Release with an .exe asset exists)
    let releases_url =
        format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/releases/latest");
    if let Ok(resp) = agent
        .get(&releases_url)
        .set("Accept", "application/vnd.github+json")
        .call()
    {
        if let Ok(body) = resp.into_string() {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) {
                if let Some(tag) = json.get("tag_name").and_then(|v| v.as_str()) {
                    let latest = tag.trim_start_matches(['v', 'V']).to_string();
                    let asset_url = json
                        .get("assets")
                        .and_then(|a| a.as_array())
                        .and_then(|assets| {
                            assets.iter().find_map(|asset| {
                                let name = asset.get("name")?.as_str()?;
                                if name.to_lowercase().ends_with(".exe") {
                                    asset
                                        .get("browser_download_url")?
                                        .as_str()
                                        .map(|s| s.to_string())
                                } else {
                                    None
                                }
                            })
                        })
                        .unwrap_or_else(|| MAIN_INSTALLER_URL.to_string());

                    return Ok(UpdateInfo {
                        is_newer: is_newer_version(&latest, CURRENT_VERSION),
                        latest_version: latest,
                        download_url: asset_url,
                    });
                }
            }
        }
    }

    // 2. Fallback: read version directly from Cargo.toml on the `main` branch
    let resp = agent
        .get(RAW_CARGO_TOML_URL)
        .call()
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    let toml_text = resp
        .into_string()
        .map_err(|e| format!("Failed reading GitHub response: {e}"))?;
    let latest = parse_cargo_toml_version(&toml_text)
        .ok_or_else(|| "Could not parse version from GitHub Cargo.toml".to_string())?;

    Ok(UpdateInfo {
        is_newer: is_newer_version(&latest, CURRENT_VERSION),
        latest_version: latest,
        download_url: MAIN_INSTALLER_URL.to_string(),
    })
}

fn download_installer_blocking(url: &str) -> Result<PathBuf, String> {
    let agent = http_agent();
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;

    let mut reader = resp.into_reader();
    let dest = std::env::temp_dir().join("PersonalClippy-Setup.exe");
    let mut file =
        File::create(&dest).map_err(|e| format!("Could not create temp installer file: {e}"))?;

    let mut buf = [0u8; 16 * 1024];
    let mut total: usize = 0;
    let mut header = [0u8; 2];

    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Error while downloading: {e}"))?;
        if n == 0 {
            break;
        }
        if total == 0 && n >= 2 {
            header = [buf[0], buf[1]];
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("Error writing installer file: {e}"))?;
        total += n;
    }

    if total < 100_000 || &header != b"MZ" {
        let _ = std::fs::remove_file(&dest);
        return Err(
            "Downloaded file is not a valid Windows installer (check your internet connection)."
                .into(),
        );
    }

    Ok(dest)
}

pub fn parse_cargo_toml_version(toml: &str) -> Option<String> {
    let mut in_package = false;
    for line in toml.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_package = trimmed == "[package]";
            continue;
        }
        if in_package {
            if let Some(rest) = trimmed.strip_prefix("version") {
                let rest = rest.trim_start();
                if let Some(val) = rest.strip_prefix('=') {
                    let cleaned = val.trim().trim_matches('"').trim_matches('\'');
                    if !cleaned.is_empty() {
                        return Some(cleaned.to_string());
                    }
                }
            }
        }
    }
    None
}

pub fn is_newer_version(remote: &str, local: &str) -> bool {
    let parse = |s: &str| -> (u64, u64, u64) {
        let cleaned = s.trim().trim_start_matches(['v', 'V']);
        let core = cleaned.split('-').next().unwrap_or(cleaned);
        let mut parts = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
        (
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
        )
    };
    parse(remote) > parse(local)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_version_from_cargo_toml() {
        let sample = r#"
[package]
name = "personal-clippy"
version = "0.2.1"
edition = "2021"

[dependencies]
serde = "1"
"#;
        assert_eq!(parse_cargo_toml_version(sample), Some("0.2.1".into()));
    }

    #[test]
    fn compares_semver_versions() {
        assert!(is_newer_version("0.2.0", "0.1.0"));
        assert!(is_newer_version("v1.0.0", "0.9.9"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.1.9", "0.2.0"));
    }
}
