use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CutoutBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceTelemetry {
    pub model_name: String,
    pub manufacturer: String,
    pub screen_width_px: u32,
    pub screen_height_px: u32,
    pub density_dpi: u32,
    pub corner_radius_dp: f32,
    pub camera_cutout_type: String,
    pub camera_cutout_bounds: CutoutBounds,
}

impl Default for DeviceTelemetry {
    /// Default calibration for Google Pixel 9a
    fn default() -> Self {
        Self {
            model_name: "Pixel 9a".to_string(),
            manufacturer: "Google".to_string(),
            screen_width_px: 1080,
            screen_height_px: 2424,
            density_dpi: 420,
            corner_radius_dp: 28.0,
            camera_cutout_type: "punch_hole".to_string(),
            camera_cutout_bounds: CutoutBounds {
                x: 510,
                y: 32,
                width: 60,
                height: 60,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairedDevice {
    pub ip_address: String,
    #[serde(default)]
    pub fallback_ips: Vec<String>,
    pub adb_port: u16,
    pub telemetry: DeviceTelemetry,
    pub paired_at_unix: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preferences {
    pub github_owner: String,
    pub github_repo: String,
    pub auto_check_updates: bool,
    pub startup_behavior: String, // "auto_reconnect" | "tray_only"
    pub video_bitrate_mbps: u32,
    pub max_fps: u32,
    pub audio_forwarding: bool,
    pub turn_screen_off: bool,
    pub always_on_top: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            github_owner: "aryan4502".to_string(),
            github_repo: "pixel-mirror-float".to_string(),
            auto_check_updates: true,
            startup_behavior: "auto_reconnect".to_string(),
            video_bitrate_mbps: 16,
            max_fps: 60,
            audio_forwarding: true,
            turn_screen_off: true,
            always_on_top: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppConfig {
    pub paired_device: Option<PairedDevice>,
    pub preferences: Preferences,
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("pixel-mirror-float").join("config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&path, json).map_err(|e| e.to_string())
    }
}
