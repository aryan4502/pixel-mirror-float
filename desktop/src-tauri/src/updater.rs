use futures_util::StreamExt;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Write;
use std::process::Command;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    body: Option<String>,
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_notes: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f64,
}

pub async fn check_github_release(
    owner: &str,
    repo: &str,
    current_version: &str,
) -> Result<UpdateCheckResult, String> {
    let url = format!(
        "https://api.github.com/repos/{}/{}/releases/latest",
        owner, repo
    );
    let client = reqwest::Client::builder()
        .user_agent("PixelMirrorFloat-Updater/0.1")
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("GitHub API request failed: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub API returned status {}", resp.status()));
    }

    let release: GithubRelease = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse release JSON: {}", e))?;

    let clean_latest = release.tag_name.trim_start_matches('v');
    let clean_current = current_version.trim_start_matches('v');

    let update_available = match (Version::parse(clean_latest), Version::parse(clean_current)) {
        (Ok(lat), Ok(cur)) => lat > cur,
        _ => clean_latest != clean_current,
    };

    let win_asset = release.assets.into_iter().find(|a| {
        let lower = a.name.to_lowercase();
        lower.ends_with(".msi") || lower.ends_with(".exe") || lower.ends_with(".zip")
    });

    Ok(UpdateCheckResult {
        current_version: clean_current.to_string(),
        latest_version: clean_latest.to_string(),
        update_available,
        release_notes: release.body.unwrap_or_default(),
        download_url: win_asset.as_ref().map(|a| a.browser_download_url.clone()),
        asset_name: win_asset.as_ref().map(|a| a.name.clone()),
        asset_size: win_asset.map(|a| a.size).unwrap_or(0),
    })
}

pub async fn download_and_install_update(
    app: AppHandle,
    download_url: String,
    asset_name: String,
) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .user_agent("PixelMirrorFloat-Updater/0.1")
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(&download_url)
        .send()
        .await
        .map_err(|e| format!("Download failed: {}", e))?;

    let total_bytes = resp.content_length().unwrap_or(0);
    let temp_path = std::env::temp_dir().join(&asset_name);
    let mut file = File::create(&temp_path).map_err(|e| e.to_string())?;

    let mut downloaded: u64 = 0;
    let mut stream = resp.bytes_stream();

    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| e.to_string())?;
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        downloaded += chunk.len() as u64;
        let percent = if total_bytes > 0 {
            (downloaded as f64 / total_bytes as f64) * 100.0
        } else {
            0.0
        };
        let _ = app.emit(
            "update-progress",
            UpdateProgress {
                downloaded_bytes: downloaded,
                total_bytes,
                percent,
            },
        );
    }

    let path_str = temp_path.to_string_lossy().to_string();

    if asset_name.to_lowercase().ends_with(".msi") {
        Command::new("msiexec")
            .args(["/i", &path_str, "/passive"])
            .spawn()
            .map_err(|e| format!("Failed to launch MSI installer: {}", e))?;
    } else if asset_name.to_lowercase().ends_with(".exe") {
        Command::new(&temp_path)
            .args(["/S"])
            .spawn()
            .map_err(|e| format!("Failed to launch EXE installer: {}", e))?;
    }

    Ok(path_str)
}
