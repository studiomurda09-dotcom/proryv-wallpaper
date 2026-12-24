mod engine;
mod monitors;
mod settings;
mod shell;
mod updater;

use settings::{Settings, MSG_KEYS_OFF, MSG_NEXT, MSG_RELOAD, MSG_TOGGLE_PAUSE};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
        System::Threading::CreateMutexW,
        UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE},
    },
};

#[tauri::command]
fn get_settings() -> Settings {
    Settings::load()
}

#[tauri::command]
fn default_settings() -> Settings {
    Settings::default()
}

/// Сохраняет настройки и сразу применяет их в движке (или запускает его).
#[tauri::command]
fn save_settings(settings: Settings) -> Result<(), String> {
    settings.save().map_err(|e| e.to_string())?;
    shell::set_autostart(settings.autostart);
    if !shell::post(MSG_RELOAD) {
        shell::start_engine();
    }
    Ok(())
}

#[tauri::command]
fn monitors() -> Vec<monitors::Monitor> {
    monitors::list()
}

#[tauri::command]
async fn pick_files(window: tauri::WebviewWindow, en: bool) -> Result<Vec<String>, String> {
    let owner = window.hwnd().map(|h| h.0 as isize).unwrap_or(0);
    blocking(move || shell::pick_files(owner, en)).await
}

#[tauri::command]
async fn thumbnail(path: String) -> Result<Option<String>, String> {
    blocking(move || shell::thumbnail(path)).await
}

#[tauri::command]
fn engine_info() -> shell::EngineInfo {
    shell::engine_info()
}

#[tauri::command]
fn engine_cmd(cmd: String) {
    match cmd.as_str() {
        "pause" => drop(shell::post(MSG_TOGGLE_PAUSE)),
        "next" => drop(shell::post(MSG_NEXT)),
        "keys_off" => drop(shell::post(MSG_KEYS_OFF)),
        "quit" => shell::quit_engine(),
        "start" => shell::start_engine(),
        _ => {}
    }
}

#[tauri::command]
async fn update_check() -> Result<Option<updater::Update>, String> {
    blocking(updater::check).await?
}

/// Скачивает, сверяет хеш и запускает установщик; он сам закроет и перезапустит программу.
#[tauri::command]
async fn update_install() -> Result<(), String> {
    blocking(updater::install).await?
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

fn apply_backdrop(window: &tauri::WebviewWindow, backdrop: &str) {
    use tauri::window::{Effect, EffectsBuilder};
    let effect = match backdrop {
        "mica" => Effect::Mica,
        "acrylic" => Effect::Acrylic,
        _ => {
            let _ = window.set_effects(None);
            return;
        }
    };
    let _ = window.set_effects(EffectsBuilder::new().effect(effect).build());
}

#[tauri::command]
fn set_backdrop(window: tauri::WebviewWindow, backdrop: String) {
    apply_backdrop(&window, &backdrop);
}

#[tauri::command]
fn open_link(kind: String) -> Result<(), String> {
    let url = match kind.as_str() {
        "discord" => "https://discord.gg/SzRm7GNyU9",
        _ => return Err("неизвестная ссылка".into()),
    };
    std::process::Command::new("explorer").arg(url).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// Окно настроек открыто — показываем его, а не открываем второе.
fn focus_existing() -> bool {
    unsafe {
        let _ = CreateMutexW(None, false, w!("ProryvWallpaperSettings"));
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        if let Ok(h) = FindWindowW(PCWSTR::null(), w!("Proryv Wallpaper")) {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
        }
        true
    }
}

pub fn run() {
    // --engine: обои без окна настроек. Так программа стартует вместе с Windows.
    if std::env::args().any(|a| a == "--engine") {
        return engine::run();
    }
    if focus_existing() {
        return;
    }
    std::thread::spawn(updater::cleanup);
    // Обои работают отдельно от окна настроек: окно закрыли — WebView выгрузился, обои остались.
    shell::start_engine();
    tauri::Builder::default()
        .setup(|app| {
            use tauri::Manager;
            if let Some(w) = app.get_webview_window("main") {
                apply_backdrop(&w, &Settings::load().backdrop);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            default_settings,
            save_settings,
            monitors,
            pick_files,
            thumbnail,
            engine_info,
            engine_cmd,
            update_check,
            update_install,
            set_backdrop,
            open_link
        ])
        .run(tauri::generate_context!())
        .expect("error while running Proryv Wallpaper");
}
