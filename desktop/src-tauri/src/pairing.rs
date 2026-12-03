use crate::config::{AppConfig, DeviceTelemetry, PairedDevice};
use crate::scrcpy_mgr::ScrcpyManager;
use local_ip_address::local_ip;
use rand::{distributions::Alphanumeric, Rng};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::Mutex;

pub const PAIRING_PORT: u16 = 57420;

#[derive(Debug, Clone, Serialize)]
pub struct QrPairingInfo {
    pub pc_name: String,
    pub ip: String,
    pub port: u16,
    pub adb_port: u16,
    pub token: String,
}

#[derive(Debug, Deserialize)]
struct AndroidHandshakePayload {
    token: String,
    device_ip: String,
    #[serde(default)]
    fallback_ips: Vec<String>,
    adb_port: Option<u16>,
    adb_pair_port: Option<u16>,
    adb_pair_code: Option<String>,
    telemetry: DeviceTelemetry,
}

pub fn generate_pairing_info() -> QrPairingInfo {
    let ip = local_ip()
        .map(|addr| addr.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string());
    let token: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(16)
        .map(char::from)
        .collect();
    let pc_name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows-PC".to_string());

    QrPairingInfo {
        pc_name,
        ip,
        port: PAIRING_PORT,
        adb_port: 5555,
        token,
    }
}

pub async fn ensure_pairing_server(
    app: AppHandle,
    active_token: Arc<Mutex<String>>,
    server_running: Arc<Mutex<bool>>,
    new_token: String,
    config_state: Arc<Mutex<AppConfig>>,
    scrcpy_mgr: Arc<ScrcpyManager>,
) -> Result<(), String> {
    {
        let mut t = active_token.lock().await;
        *t = new_token;
    }

    let mut running = server_running.lock().await;
    if *running {
        return Ok(());
    }

    let listener = TcpListener::bind(format!("0.0.0.0:{}", PAIRING_PORT))
        .await
        .map_err(|e| format!("Failed to bind pairing port {}: {}", PAIRING_PORT, e))?;
    *running = true;
    drop(running);

    tokio::spawn(async move {
        while let Ok((mut stream, addr)) = listener.accept().await {
            let token_ref = active_token.clone();
            let app_ref = app.clone();
            let cfg_ref = config_state.clone();
            let mgr_ref = scrcpy_mgr.clone();

            tokio::spawn(async move {
                let (reader, mut writer) = stream.split();
                let mut buf_reader = BufReader::new(reader);
                let mut line = String::new();

                if buf_reader.read_line(&mut line).await.is_ok() && !line.trim().is_empty() {
                    let expected = token_ref.lock().await.clone();
                    match serde_json::from_str::<AndroidHandshakePayload>(line.trim()) {
                        Ok(payload) if payload.token == expected => {
                            let device_ip = if payload.device_ip.is_empty() {
                                addr.ip().to_string()
                            } else {
                                payload.device_ip
                            };
                            let adb_port = payload.adb_port.unwrap_or(5555);

                            if let (Some(pair_port), Some(pair_code)) =
                                (payload.adb_pair_port, payload.adb_pair_code)
                            {
                                let _ = mgr_ref.adb_pair(&device_ip, pair_port, &pair_code).await;
                            }

                            let now = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_secs();

                            let paired = PairedDevice {
                                ip_address: device_ip.clone(),
                                fallback_ips: payload
                                    .fallback_ips
                                    .into_iter()
                                    .filter(|ip| !ip.is_empty() && ip != &device_ip)
                                    .collect(),
                                adb_port,
                                telemetry: payload.telemetry.clone(),
                                paired_at_unix: now,
                            };

                            {
                                let mut cfg = cfg_ref.lock().await;
                                cfg.paired_device = Some(paired.clone());
                                let _ = cfg.save();
                            }

                            let _ = writer
                                .write_all(b"{\"status\":\"paired\",\"ok\":true}\n")
                                .await;
                            let _ = app_ref.emit("device-paired", &paired);
                        }
                        _ => {
                            let _ = writer
                                .write_all(b"{\"status\":\"error\",\"message\":\"Invalid token or payload\"}\n")
                                .await;
                        }
                    }
                }
            });
        }
    });

    Ok(())
}
