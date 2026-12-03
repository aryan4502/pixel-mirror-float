mod config;
mod pairing;
mod scrcpy_mgr;
mod updater;

use config::{AppConfig, Preferences};
use pairing::{ensure_pairing_server, generate_pairing_info, QrPairingInfo};
use scrcpy_mgr::ScrcpyManager;
use std::sync::Arc;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, State,
};
use tokio::sync::Mutex;
use updater::{check_github_release, download_and_install_update, UpdateCheckResult};

pub struct AppState {
    pub config: Arc<Mutex<AppConfig>>,
    pub scrcpy: Arc<ScrcpyManager>,
    pub pairing_token: Arc<Mutex<String>>,
    pub pairing_server_running: Arc<Mutex<bool>>,
}

#[tauri::command]
async fn get_app_state(state: State<'_, AppState>) -> Result<AppConfig, String> {
    Ok(state.config.lock().await.clone())
}

#[tauri::command]
async fn start_qr_pairing(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<QrPairingInfo, String> {
    let info = generate_pairing_info();
    ensure_pairing_server(
        app,
        state.pairing_token.clone(),
        state.pairing_server_running.clone(),
        info.token.clone(),
        state.config.clone(),
        state.scrcpy.clone(),
    )
    .await?;
    Ok(info)
}

#[tauri::command]
async fn connect_paired_device(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let (paired, prefs) = {
        let cfg = state.config.lock().await;
        (cfg.paired_device.clone(), cfg.preferences.clone())
    };
    if let Some(dev) = paired {
        let (_target, port) = state
            .scrcpy
            .start_mirroring_smart(
                app,
                &dev.ip_address,
                &dev.fallback_ips,
                dev.adb_port,
                &prefs,
            )
            .await?;
        if port != dev.adb_port {
            let mut cfg = state.config.lock().await;
            if let Some(d) = cfg.paired_device.as_mut() {
                d.adb_port = port;
                let _ = cfg.save();
            }
        }
        Ok(())
    } else {
        Err("No paired device found".to_string())
    }
}

#[tauri::command]
async fn pair_wireless_adb(
    app: AppHandle,
    state: State<'_, AppState>,
    pair_port: u16,
    pair_code: String,
    connect_port: Option<u16>,
) -> Result<(), String> {
    let (paired, prefs) = {
        let cfg = state.config.lock().await;
        (cfg.paired_device.clone(), cfg.preferences.clone())
    };
    let dev = paired.ok_or_else(|| "No paired device".to_string())?;
    state
        .scrcpy
        .adb_pair(&dev.ip_address, pair_port, pair_code.trim())
        .await?;

    let target_port = connect_port.unwrap_or(dev.adb_port);
    let active_port = state
        .scrcpy
        .start_mirroring(app, &dev.ip_address, target_port, &prefs)
        .await?;

    let mut cfg = state.config.lock().await;
    if let Some(d) = cfg.paired_device.as_mut() {
        d.adb_port = active_port;
        let _ = cfg.save();
    }
    Ok(())
}

#[tauri::command]
async fn sync_stream_rect(
    state: State<'_, AppState>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<(), String> {
    state.scrcpy.sync_stream_rect(x, y, width, height).await;
    Ok(())
}

#[tauri::command]
async fn set_stream_visible(state: State<'_, AppState>, visible: bool) -> Result<(), String> {
    state.scrcpy.set_stream_visible(visible).await;
    Ok(())
}

#[tauri::command]
async fn send_android_key(state: State<'_, AppState>, keycode: u32) -> Result<(), String> {
    let paired = state.config.lock().await.paired_device.clone();
    if let Some(dev) = paired {
        state
            .scrcpy
            .send_keyevent(&dev.ip_address, dev.adb_port, keycode)
            .await
    } else {
        Err("No paired device".to_string())
    }
}

#[tauri::command]
async fn save_preferences(
    state: State<'_, AppState>,
    prefs: Preferences,
) -> Result<(), String> {
    let mut cfg = state.config.lock().await;
    cfg.preferences = prefs;
    cfg.save()
}

#[tauri::command]
async fn forget_paired_device(state: State<'_, AppState>) -> Result<(), String> {
    state.scrcpy.stop_mirroring().await;
    let mut cfg = state.config.lock().await;
    cfg.paired_device = None;
    cfg.save()
}

#[tauri::command]
async fn check_for_updates(state: State<'_, AppState>) -> Result<UpdateCheckResult, String> {
    let prefs = state.config.lock().await.preferences.clone();
    check_github_release(
        &prefs.github_owner,
        &prefs.github_repo,
        env!("CARGO_PKG_VERSION"),
    )
    .await
}

#[tauri::command]
async fn install_update(
    app: AppHandle,
    download_url: String,
    asset_name: String,
) -> Result<String, String> {
    download_and_install_update(app, download_url, asset_name).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let config = Arc::new(Mutex::new(AppConfig::load()));
    let scrcpy = Arc::new(ScrcpyManager::new());

    let state = AppState {
        config: config.clone(),
        scrcpy: scrcpy.clone(),
        pairing_token: Arc::new(Mutex::new(String::new())),
        pairing_server_running: Arc::new(Mutex::new(false)),
    };

    tauri::Builder::default()
        .manage(state)
        .setup(move |app| {
            let show_item = MenuItem::with_id(app, "show", "Show Floating Frame", true, None::<&str>)?;
            let settings_item = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &settings_item, &quit_item])?;

            let _tray = TrayIconBuilder::new()
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    "settings" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = app.emit("open-settings", ());
                        }
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            let handle = app.handle().clone();
            let cfg_clone = config.clone();
            let mgr_clone = scrcpy.clone();
            tauri::async_runtime::spawn(async move {
                mgr_clone.try_auto_reconnect(handle, cfg_clone).await;
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_state,
            start_qr_pairing,
            connect_paired_device,
            pair_wireless_adb,
            sync_stream_rect,
            set_stream_visible,
            send_android_key,
            save_preferences,
            forget_paired_device,
            check_for_updates,
            install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
