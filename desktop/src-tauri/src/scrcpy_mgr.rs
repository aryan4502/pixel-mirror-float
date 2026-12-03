use crate::config::{AppConfig, Preferences};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tokio::time::{sleep, Duration};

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
                dir.join("binaries").join(format!("{}-x86_64-pc-windows-msvc.exe", name)),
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
        let output = Command::new(adb)
            .args(["pair", &format!("{}:{}", ip, port), code])
            .output()
            .await
            .map_err(|e| format!("Failed to execute adb pair: {}", e))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        if output.status.success() {
            Ok(stdout)
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    }

    pub async fn adb_connect(&self, ip: &str, port: u16) -> Result<bool, String> {
        let adb = Self::resolve_binary("adb");
        let target = format!("{}:{}", ip, port);
        let output = Command::new(adb)
            .args(["connect", &target])
            .output()
            .await
            .map_err(|e| format!("Failed to run adb connect: {}", e))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout.contains("connected to") || stdout.contains("already connected"))
    }

    pub async fn send_keyevent(&self, ip: &str, port: u16, keycode: u32) -> Result<(), String> {
        let adb = Self::resolve_binary("adb");
        let target = format!("{}:{}", ip, port);
        Command::new(adb)
            .args(["-s", &target, "shell", "input", "keyevent", &keycode.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn start_mirroring(
        &self,
        app: AppHandle,
        ip: &str,
        port: u16,
        prefs: &Preferences,
    ) -> Result<(), String> {
        self.stop_mirroring().await;

        let connected = self.adb_connect(ip, port).await?;
        if !connected {
            return Err(format!("Could not connect to {}:{} over Wi-Fi ADB", ip, port));
        }

        let scrcpy = Self::resolve_binary("scrcpy");
        let target = format!("{}:{}", ip, port);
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
                if let Ok(out) = Command::new(adb)
                    .args([
                        "-s",
                        &target,
                        "shell",
                        "dumpsys input | grep SurfaceOrientation",
                    ])
                    .output()
                    .await
                {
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
                sleep(Duration::from_millis(650)).await;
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
                        if let Ok(true) = self.adb_connect(&dev.ip_address, dev.adb_port).await {
                            let _ = self
                                .start_mirroring(app.clone(), &dev.ip_address, dev.adb_port, &prefs)
                                .await;
                        }
                    }
                }
            }
            sleep(Duration::from_secs(6)).await;
        }
    }
}
