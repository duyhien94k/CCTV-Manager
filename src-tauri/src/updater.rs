//! In-app update check against GitHub Releases.
//!
//! Trust rules: release metadata comes only from the GitHub API for this
//! repository, installer downloads only from this repository's release
//! download URLs, and when the release publishes SHA256SUMS.txt the
//! downloaded file must match its recorded hash before it is launched.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

const RELEASES_API: &str =
    "https://api.github.com/repos/duyhien94k/CCTV-Manager/releases/latest";
const DOWNLOAD_PREFIX: &str =
    "https://github.com/duyhien94k/CCTV-Manager/releases/download/";

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_name: String,
    pub release_notes: String,
    pub release_url: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub sha256: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize, Clone)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

fn parse_version(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches('v')
        .split(['.', '-', '+'])
        .map(|p| p.parse::<u64>().unwrap_or(0))
        .collect()
}

fn is_newer(latest: &str, current: &str) -> bool {
    let (a, b) = (parse_version(latest), parse_version(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

/// Preferred installer asset name fragment for this platform.
fn asset_hint() -> &'static [&'static str] {
    #[cfg(target_os = "windows")]
    {
        &["Setup", "windows-x64.exe"]
    }
    #[cfg(target_os = "macos")]
    {
        &["macos-arm64"]
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        &["linux-x64"]
    }
}

fn pick_asset(assets: &[GhAsset]) -> Option<GhAsset> {
    for hint in asset_hint() {
        if let Some(a) = assets
            .iter()
            .find(|a| a.name.contains(hint) && !a.name.contains("driver-worker"))
        {
            return Some(a.clone());
        }
    }
    None
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(concat!("CCTV-Manager/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())
}

async fn fetch_sha256(
    client: &reqwest::Client,
    assets: &[GhAsset],
    asset_name: &str,
) -> Option<String> {
    let sums = assets.iter().find(|a| a.name == "SHA256SUMS.txt")?;
    if !sums.browser_download_url.starts_with(DOWNLOAD_PREFIX) {
        return None;
    }
    let text = client
        .get(&sums.browser_download_url)
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(name)) = (parts.next(), parts.next()) else {
            continue;
        };
        if name.trim_start_matches('*') == asset_name && hash.len() == 64 {
            return Some(hash.to_lowercase());
        }
    }
    None
}

#[tauri::command]
pub async fn check_for_update() -> Result<UpdateInfo, String> {
    let client = client()?;
    let release: GhRelease = client
        .get(RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Không kiểm tra được cập nhật: {e}"))?
        .error_for_status()
        .map_err(|e| format!("GitHub trả lỗi khi kiểm tra cập nhật: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Không đọc được thông tin bản mới: {e}"))?;

    let current = env!("CARGO_PKG_VERSION").to_string();
    let latest = release.tag_name.trim_start_matches('v').to_string();
    let asset = pick_asset(&release.assets);
    let sha256 = match &asset {
        Some(a) => fetch_sha256(&client, &release.assets, &a.name).await,
        None => None,
    };

    Ok(UpdateInfo {
        update_available: is_newer(&latest, &current),
        current_version: current,
        latest_version: latest,
        release_name: release.name.unwrap_or_else(|| release.tag_name.clone()),
        release_notes: release.body.unwrap_or_default(),
        release_url: release.html_url,
        asset_name: asset.as_ref().map(|a| a.name.clone()),
        asset_url: asset.as_ref().map(|a| a.browser_download_url.clone()),
        asset_size: asset.as_ref().map(|a| a.size),
        sha256,
    })
}

/// Download the installer, verify its SHA-256 when the release published
/// one, then launch it. Returns the downloaded file path.
#[tauri::command]
pub async fn download_and_install_update(
    asset_url: String,
    asset_name: String,
    sha256: Option<String>,
) -> Result<String, String> {
    if !asset_url.starts_with(DOWNLOAD_PREFIX) || asset_url.contains("..") {
        return Err("Địa chỉ tải bản cập nhật không thuộc kho phát hành chính thức".into());
    }
    let expected_hash = sha256
        .as_deref()
        .map(str::trim)
        .filter(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()))
        .map(|h| h.to_ascii_lowercase())
        .ok_or_else(|| {
            "Bản phát hành thiếu mã SHA-256 hợp lệ (SHA256SUMS.txt), đã huỷ tự động cài đặt để bảo mật."
                .to_string()
        })?;
    let safe_name: String = asset_name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if safe_name.is_empty() || safe_name.contains("..") {
        return Err("Tên file bản cập nhật không hợp lệ".into());
    }

    let client = client()?;
    let bytes = client
        .get(&asset_url)
        .timeout(std::time::Duration::from_secs(600))
        .send()
        .await
        .map_err(|e| format!("Tải bản cập nhật thất bại: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Tải bản cập nhật thất bại: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("Tải bản cập nhật thất bại: {e}"))?;

    let actual = hex::encode(Sha256::digest(&bytes));
    if actual != expected_hash {
        return Err(
            "File cập nhật không khớp mã SHA-256 của bản phát hành, đã huỷ cài đặt".into(),
        );
    }

    let dir: PathBuf = std::env::temp_dir().join("cctv-manager-update");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(&safe_name);
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;

    launch_installer(&path)?;
    Ok(path.to_string_lossy().to_string())
}

fn launch_installer(path: &PathBuf) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new(path)
            .spawn()
            .map_err(|e| format!("Không mở được bộ cài: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Không mở được bộ cài: {e}"))?;
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Không mở được bộ cài: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(is_newer("v2.2.0", "2.1.6"));
        assert!(is_newer("2.2.0", "2.1.9"));
        assert!(!is_newer("v2.1.6", "2.1.6"));
        assert!(!is_newer("2.1.4", "2.1.6"));
    }

    #[test]
    fn asset_pick_skips_driver_worker() {
        let assets = vec![
            GhAsset {
                name: "cctv-driver-worker-windows-x64.exe".into(),
                browser_download_url: "x".into(),
                size: 1,
            },
            GhAsset {
                name: "CCTV-Manager-Setup-2.1.6.exe".into(),
                browser_download_url: "y".into(),
                size: 2,
            },
        ];
        #[cfg(target_os = "windows")]
        assert_eq!(pick_asset(&assets).unwrap().name, "CCTV-Manager-Setup-2.1.6.exe");
    }
}
