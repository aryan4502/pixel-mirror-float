use crate::config::{AppConfig, Preferences};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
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

#[derive(Debug, Clone, Copy)]
pub struct StreamRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Default for StreamRect {
    fn default() -> Self {
        Self {
            x: 24,
            y: 24,
            width: 272,
            height: 600,
        }
    }
}

pub struct ScrcpyManager {
    active_process: Arc<Mutex<Option<Child>>>,
    orientation_task_active: Arc<Mutex<bool>>,
    stream_hwnd: Arc<Mutex<Option<isize>>>,
    stream_rect: Arc<Mutex<StreamRect>>,
}

impl ScrcpyManager {
    pub fn new() -> Self {
        Self {
            active_process: Arc::new(Mutex::new(None)),
            orientation_task_active: Arc::new(Mutex::new(false)),
            stream_hwnd: Arc::new(Mutex::new(None)),
            stream_rect: Arc::new(Mutex::new(StreamRect::default())),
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

    pub fn resolve_scrcpy_server(scrcpy_exe: &PathBuf) -> Option<PathBuf> {
        if let Some(parent) = scrcpy_exe.parent() {
            let candidate = parent.join("scrcpy-server");
            if candidate.exists() {
                return Some(candidate);
            }
        }
        None
    }

    pub async fn sync_stream_rect(&self, x: i32, y: i32, width: i32, height: i32) {
        let rect = StreamRect {
            x,
            y,
            width: width.max(100),
            height: height.max(100),
        };
        {
            let mut guard = self.stream_rect.lock().await;
            *guard = rect;
        }
        if let Some(hwnd) = *self.stream_hwnd.lock().await {
            Self::position_child_hwnd(hwnd, rect);
        }
    }

    pub async fn set_stream_visible(&self, visible: bool) {
        if let Some(hwnd) = *self.stream_hwnd.lock().await {
            #[cfg(target_os = "windows")]
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOW};
                ShowWindow(
                    hwnd as *mut core::ffi::c_void,
                    if visible { SW_SHOW } else { SW_HIDE },
                );
            }
        }
    }

    fn position_child_hwnd(hwnd: isize, rect: StreamRect) {
        #[cfg(target_os = "windows")]
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_SHOWWINDOW,
            };
            SetWindowPos(
                hwnd as *mut core::ffi::c_void,
                HWND_TOP,
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    #[cfg(target_os = "windows")]
    fn find_and_embed_scrcpy_window(app: &AppHandle, rect: StreamRect) -> Option<isize> {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            FindWindowW, GetWindowLongPtrW, SetParent, SetWindowLongPtrW, GWL_STYLE, WS_CAPTION,
            WS_CHILD, WS_POPUP, WS_THICKFRAME, WS_VISIBLE,
        };

        let title_wide: Vec<u16> = OsStr::new("PixelMirrorStream")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let scrcpy_hwnd = unsafe { FindWindowW(std::ptr::null(), title_wide.as_ptr()) };
        if scrcpy_hwnd.is_null() {
            return None;
        }

        let main_win = app.get_webview_window("main")?;
        let parent_hwnd = main_win.hwnd().ok()?.0;

        unsafe {
            let style = GetWindowLongPtrW(scrcpy_hwnd, GWL_STYLE) as u32;
            let new_style = (style & !(WS_POPUP | WS_CAPTION | WS_THICKFRAME)) | WS_CHILD | WS_VISIBLE;
            SetWindowLongPtrW(scrcpy_hwnd, GWL_STYLE, new_style as isize);
            SetParent(scrcpy_hwnd, parent_hwnd);
        }

        let hwnd_val = scrcpy_hwnd as isize;
        Self::position_child_hwnd(hwnd_val, rect);
        Some(hwnd_val)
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

    pub async fn send_keyevent(&self, ip: &str, port: u16, keycode: u32) -> Result<(), String> {
        let adb = Self::resolve_binary("adb");
        let target = if let Some(usb) = self.find_usb_device().await {
            usb
        } else {
            format!("{}:{}", ip, port)
        };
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

    pub async fn start_mirroring_smart(
        &self,
        app: AppHandle,
        primary_ip: &str,
        fallback_ips: &[String],
        port: u16,
        prefs: &Preferences,
    ) -> Result<(String, u16), String> {
        if let Some(usb_serial) = self.find_usb_device().await {
            self.enable_tcpip_over_usb(&usb_serial, port).await;
            return self
                .launch_scrcpy(app, usb_serial.clone(), prefs)
                .await
                .map(|_| (usb_serial, port));
        }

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

        Err(format!(
            "Could not connect to {} (USB, Local, or Tailscale)",
            primary_ip
        ))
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

        let mut cmd = Command::new(&scrcpy);
        if let Some(server_path) = Self::resolve_scrcpy_server(&scrcpy) {
            cmd.env("SCRCPY_SERVER_PATH", server_path);
        }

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

        apply_no_window(&mut cmd);

        let mut child = cmd
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to start scrcpy: {}", e))?;

        // Wait up to 4s for scrcpy window to appear and embed it inside the Pixel 9a frame
        let rect = *self.stream_rect.lock().await;
        let mut embedded_hwnd: Option<isize> = None;
        for _ in 0..40 {
            if let Ok(Some(status)) = child.try_wait() {
                return Err(format!("scrcpy exited early ({})", status));
            }
            #[cfg(target_os = "windows")]
            {
                if let Some(hwnd) = Self::find_and_embed_scrcpy_window(&app, rect) {
                    embedded_hwnd = Some(hwnd);
                    break;
                }
            }
            sleep(Duration::from_millis(100)).await;
        }

        {
            let mut h_guard = self.stream_hwnd.lock().await;
            *h_guard = embedded_hwnd;
        }
        {
            let mut guard = self.active_process.lock().await;
            *guard = Some(child);
        }

        let _ = app.emit("mirror-status", "connected");
        self.spawn_orientation_watcher(app.clone(), target).await;
        self.spawn_exit_watcher(app).await;
        Ok(())
    }

    async fn spawn_exit_watcher(&self, app: AppHandle) {
        let proc_ref = self.active_process.clone();
        let hwnd_ref = self.stream_hwnd.clone();
        let orient_ref = self.orientation_task_active.clone();

        tokio::spawn(async move {
            loop {
                sleep(Duration::from_millis(600)).await;
                let mut guard = proc_ref.lock().await;
                let exited = match guard.as_mut() {
                    Some(child) => matches!(child.try_wait(), Ok(Some(_))),
                    None => break,
                };
                if exited {
                    guard.take();
                    *hwnd_ref.lock().await = None;
                    *orient_ref.lock().await = false;
                    let _ = app.emit("mirror-disconnected", ());
                    break;
                }
            }
        });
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
        {
            *self.stream_hwnd.lock().await = None;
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
