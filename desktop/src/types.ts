export interface CutoutBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface DeviceTelemetry {
  model_name: string;
  manufacturer: string;
  screen_width_px: number;
  screen_height_px: number;
  density_dpi: number;
  corner_radius_dp: number;
  camera_cutout_type: "punch_hole" | "teardrop" | "pill" | "none" | string;
  camera_cutout_bounds: CutoutBounds;
}

export interface PairedDevice {
  ip_address: string;
  fallback_ips?: string[];
  adb_port: number;
  telemetry: DeviceTelemetry;
  paired_at_unix: number;
}

export interface Preferences {
  github_owner: string;
  github_repo: string;
  auto_check_updates: boolean;
  startup_behavior: "auto_reconnect" | "tray_only" | string;
  video_bitrate_mbps: number;
  max_fps: number;
  audio_forwarding: boolean;
  turn_screen_off: boolean;
  always_on_top: boolean;
}

export interface AppConfig {
  paired_device: PairedDevice | null;
  preferences: Preferences;
}

export interface QrPairingInfo {
  pc_name: string;
  ip: string;
  port: number;
  adb_port: number;
  token: string;
}

export interface UpdateCheckResult {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  release_notes: string;
  download_url: string | null;
  asset_name: string | null;
  asset_size: number;
}

export interface UpdateProgress {
  downloaded_bytes: number;
  total_bytes: number;
  percent: number;
}
