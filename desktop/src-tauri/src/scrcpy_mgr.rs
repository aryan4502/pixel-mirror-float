use crate::config::{AppConfig, Preferences};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tokio::time::{sleep, Duration};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

fn apply_no_window(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

pub struct ScrcpyManager {
    active_process: Arc<Mutex<Option<Child>>>,
    orientation_task_active: Arc<Mutex<bool>>,
}

impl ScrcpyManager {
    pub fn new() -> Self {
        Self {
            active_process: Arc::new(Mutex::new(None)),
            orientation_task_active: Arc::new(Mutex::new(false)),
        }
    }

    /// Resolve bundled sidecar first, falling back to system PATH / Winget installation.
    pub fn resolve_binary(name: &str) -> PathBuf {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));

        if let Some(dir) = exe_dir {
            let candidates = [
                dir.join(format!("{}.exe", name)),
                dir.join("binaries")
                    .join(format!("{}-x86_64-pc-windows-msvc.exe", name)),
                dir.join("binaries").join(format!("{}.exe", name)),
            ];
            for c in candidates {
                if c.exists() {
                    return c;
                }
            }
        }
        PathBuf::from(format!("{}.exe", name))
    }

    pub async fn adb_pair(&self, ip: &str, port: u16, code: &str) -> Result<String, String> {
        let adb = Self::resolve_binary("adb");
        let mut cmd = Command::new(adb);
        cmd.args(["pair", &format!("{}:{}", ip, port), code]);
        apply_no_window(&mut cmd);

        let output = cmd
            .output()
            .await
            .map_err(|e| format!("Failed to execute adb pair: {}", e))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        if output.status.success() && stdout.to_lowercase().contains("successfully paired") {
            Ok(stdout)
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            Err(format!("{} {}", stdout, stderr).trim().to_string())
        }
    }

    /// Discover dynamic Wireless Debugging port via `adb mdns services` for the given IP.
    pub async fn discover_mdns_port(&self, target_ip: &str) -> Option<u16> {
        let adb = Self::resolve_binary("adb");
        let mut cmd = Command::new(adb);
        cmd.args(["mdns", "services"]);
        apply_no_window(&mut cmd);

        let output = cmd.output().await.ok()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            if line.contains("_adb-tls-connect._tcp") && line.contains(target_ip) {
                if let Some(last_token) = line.split_whitespace().last() {
                    if let Some((_, port_str)) = last_token.rsplit_once(':') {
                        if let Ok(port) = port_str.parse::<u16>() {
                            return Some(port);
                        }
                    }
                }
            }
        }
        None
    }

    pub async fn adb_connect(&self, ip: &str, port: u16) -> Result<u16, String> {
        let adb = Self::resolve_binary("adb");
        let target = format!("{}:{}", ip, port);
        let mut cmd = Command::new(&adb);
        cmd.args(["connect", &target]);
        apply_no_window(&mut cmd);

        let output = cmd
            .output()
            .await
            .map_err(|e| format!("Failed to run adb connect: {}", e))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.contains("connected to") || stdout.contains("already connected") {
            return Ok(port);
        }

        // Fallback: try mDNS Wireless Debugging port discovery if port 5555 isn't open
        if let Some(mdns_port) = self.discover_mdns_port(ip).await {
            let mdns_target = format!("{}:{}", ip, mdns_port);
            let mut mdns_cmd = Command::new(&adb);
            mdns_cmd.args(["connect", &mdns_target]);
            apply_no_window(&mut mdns_cmd);
            if let Ok(out2) = mdns_cmd.output().await {
                let s2 = String::from_utf8_lossy(&out2.stdout);
                if s2.contains("connected to") || s2.contains("already connected") {
                    return Ok(mdns_port);
                }
            }
        }

        Err(format!("Could not connect to {}:{} over Wi-Fi ADB", ip, port))
    }

    pub async fn send_keyevent(&self, ip: &str, port: u16, keycode: u32) -> Result<(), String> {
        let adb = Self::resolve_binary("adb");
        let target = format!("{}:{}", ip, port);
        let mut cmd = Command::new(adb);
        cmd.args([
            "-s",
            &target,
            "shell",
            "input",
            "keyevent",
            &keycode.to_string(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        apply_no_window(&mut cmd);
        cmd.spawn().map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Check if an Android device is plugged in over USB (works 100% offline, zero Wi-Fi/internet).
    pub async fn find_usb_device(&self) -> Option<String> {
        let adb = Self::resolve_binary("adb");
        let mut cmd = Command::new(adb);
        cmd.args(["devices"]);
        apply_no_window(&mut cmd);

        let output = cmd.output().await.ok()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines().skip(1) {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 && parts[1] == "device" && !parts[0].contains(':') {
                return Some(parts[0].to_string());
            }
        }
        None
    }

    pub async fn enable_tcpip_over_usb(&self, serial: &str, port: u16) {
        let adb = Self::resolve_binary("adb");
        let mut cmd = Command::new(adb);
        cmd.args(["-s", serial, "tcpip", &port.to_string()]);
        apply_no_window(&mut cmd);
        let _ = cmd.output().await;
    }

    pub async fn start_mirroring_smart(
        &self,
        app: AppHandle,
        primary_ip: &str,
        fallback_ips: &[String],
        port: u16,
        prefs: &Preferences,
    ) -> Result<(String, u16), String> {
        // 1. Priority: USB cable if plugged in (works 100% offline with zero Wi-Fi/internet)
        if let Some(usb_serial) = self.find_usb_device().await {
            self.enable_tcpip_over_usb(&usb_serial, port).await;
            return self.launch_scrcpy(app, usb_serial.clone(), prefs).await.map(|_| (usb_serial, port));
        }

        // 2. Try primary IP + all fallback IPs (e.g. Tailscale 100.x.y.z, Hotspot, Wi-Fi)
        let mut candidates = vec![primary_ip.to_string()];
        for ip in fallback_ips {
            if !ip.is_empty() && !candidates.contains(ip) {
                candidates.push(ip.clone());
            }
        }

        for ip in &candidates {
            if let Ok(connected_port) = self.adb_connect(ip, port).await {
                let target = format!("{}:{}", ip, connected_port);
                if self.launch_scrcpy(app.clone(), target, prefs).await.is_ok() {
                    return Ok((ip.clone(), connected_port));
                }
            }
        }

        Err(format!("Could not connect to {} (USB, Local, or Tailscale)", primary_ip))
    }

    async fn launch_scrcpy(
        &self,
        app: AppHandle,
        target: String,
        prefs: &Preferences,
    ) -> Result<(), String> {
        self.stop_mirroring().await;

        let scrcpy = Self::resolve_binary("scrcpy");
        let bitrate_arg = format!("{}M", prefs.video_bitrate_mbps.max(2));
        let fps_arg = prefs.max_fps.max(15).to_string();

        let mut cmd = Command::new(scrcpy);
        cmd.args([
            "-s",
            &target,
            "--video-bit-rate",
            &bitrate_arg,
            "--max-fps",
            &fps_arg,
            "--window-title",
            "PixelMirrorStream",
            "--window-borderless",
            "--stay-awake",
        ]);

        if prefs.turn_screen_off {
            cmd.arg("--turn-screen-off");
        }
        if !prefs.audio_forwarding {
            cmd.arg("--no-audio");
        }
        if prefs.always_on_top {
            cmd.arg("--always-on-top");
        }

        apply_no_window(&mut cmd);

        let child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to start scrcpy: {}", e))?;

        {
            let mut guard = self.active_process.lock().await;
            *guard = Some(child);
        }

        let _ = app.emit("mirror-status", "connected");
        self.spawn_orientation_watcher(app, target).await;
        Ok(())
    }

    pub async fn start_mirroring(
        &self,
        app: AppHandle,
        ip: &str,
        port: u16,
        prefs: &Preferences,
    ) -> Result<u16, String> {
        let connected_port = self.adb_connect(ip, port).await?;
        let target = format!("{}:{}", ip, connected_port);
        self.launch_scrcpy(app, target, prefs).await?;
        Ok(connected_port)
    }

    pub async fn stop_mirroring(&self) {
        {
            let mut active = self.orientation_task_active.lock().await;
            *active = false;
        }
        let mut guard = self.active_process.lock().await;
        if let Some(mut child) = guard.take() {
            let _ = child.kill().await;
        }
    }

    async fn spawn_orientation_watcher(&self, app: AppHandle, target: String) {
        {
            let mut active = self.orientation_task_active.lock().await;
            *active = true;
        }
        let flag = self.orientation_task_active.clone();

        tokio::spawn(async move {
            let mut last_orientation: Option<u8> = None;
            loop {
                {
                    if !*flag.lock().await {
                        break;
                    }
                }
                let adb = Self::resolve_binary("adb");
                let mut cmd = Command::new(adb);
                cmd.args([
                    "-s",
                    &target,
                    "shell",
                    "dumpsys input | grep SurfaceOrientation",
                ]);
                apply_no_window(&mut cmd);

                if let Ok(out) = cmd.output().await {
                    let text = String::from_utf8_lossy(&out.stdout);
                    if let Some(idx) = text.find("SurfaceOrientation:") {
                        let rest = text[idx + "SurfaceOrientation:".len()..].trim();
                        if let Some(ch) = rest.chars().next() {
                            if let Ok(orient) = ch.to_string().parse::<u8>() {
                                if last_orientation != Some(orient) {
                                    last_orientation = Some(orient);
                                    let is_landscape = orient == 1 || orient == 3;
                                    let _ = app.emit("orientation-changed", is_landscape);
                                }
                            }
                        }
                    }
                }
                sleep(Duration::from_millis(750)).await;
            }
        });
    }

    pub async fn try_auto_reconnect(
        self: Arc<Self>,
        app: AppHandle,
        config_state: Arc<Mutex<AppConfig>>,
    ) {
        loop {
            let (paired, prefs) = {
                let cfg = config_state.lock().await;
                (cfg.paired_device.clone(), cfg.preferences.clone())
            };

            if prefs.startup_behavior == "auto_reconnect" {
                if let Some(dev) = paired {
                    let is_running = self.active_process.lock().await.is_some();
                    if !is_running {
                        if let Ok((_target, connected_port)) = self
                            .start_mirroring_smart(
                                app.clone(),
                                &dev.ip_address,
                                &dev.fallback_ips,
                                dev.adb_port,
                                &prefs,
                            )
                            .await
                        {
                            if connected_port != dev.adb_port {
                                let mut cfg = config_state.lock().await;
                                if let Some(d) = cfg.paired_device.as_mut() {
                                    d.adb_port = connected_port;
                                    let _ = cfg.save();
                                }
                            }
                        }
                    }
                }
            }
            sleep(Duration::from_secs(6)).await;
        }
    }
}
