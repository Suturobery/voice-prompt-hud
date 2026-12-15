mod audio;
mod config;
mod injector;
mod pipeline;

use audio::AudioRecorder;
use config::{AppSettings, Glossary};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Position, Size};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

struct AppState {
    recorder: AudioRecorder,
    is_recording: AtomicBool,
    shortcut_label: Mutex<String>,
}

#[derive(Clone, Serialize)]
struct HudPayload {
    status: String,
    raw: String,
    refined: String,
}

#[derive(Clone, Serialize)]
struct BootstrapData {
    settings: AppSettings,
    glossary: Glossary,
    shortcut_label: String,
    config_path: String,
}

fn emit_hud(app: &AppHandle, status: &str, raw: &str, refined: &str) {
    let _ = app.emit(
        "hud-state",
        HudPayload {
            status: status.into(),
            raw: raw.into(),
            refined: refined.into(),
        },
    );
}

fn position_bottom_right(win: &tauri::WebviewWindow, width: f64, height: f64) {
    let _ = win.set_size(Size::Logical(LogicalSize::new(width, height)));
    if let Ok(Some(monitor)) = win.current_monitor() {
        let scale = monitor.scale_factor();
        let mon_pos = monitor.position();
        let mon_size = monitor.size();
        let margin_right = (24.0 * scale) as i32;
        let margin_bottom = (72.0 * scale) as i32;
        let win_w = (width * scale) as i32;
        let win_h = (height * scale) as i32;
        let x = mon_pos.x + (mon_size.width as i32) - win_w - margin_right;
        let y = mon_pos.y + (mon_size.height as i32) - win_h - margin_bottom;
        let _ = win.set_position(Position::Physical(PhysicalPosition::new(x, y)));
    }
}

fn show_radial(app: &AppHandle, focus: bool) {
    if let Some(win) = app.get_webview_window("hud") {
        position_bottom_right(&win, 256.0, 200.0);
        let _ = win.show();
        if focus {
            let _ = win.set_focus();
        }
    }
    let _ = app.emit("hud-mode", "radial");
}

fn expand_to_hud(app: &AppHandle, focus: bool, with_settings: bool) {
    let height = if with_settings { 520.0 } else { 240.0 };
    if let Some(win) = app.get_webview_window("hud") {
        position_bottom_right(&win, 580.0, height);
        let _ = win.show();
        if focus {
            let _ = win.set_focus();
        }
    }
    let mode = if with_settings { "sheet-settings" } else { "sheet" };
    let _ = app.emit("hud-mode", mode);
}

fn collapse_to_bubble(app: &AppHandle) {
    let _ = app.emit("hud-mode", "bubble");
    if let Some(win) = app.get_webview_window("hud") {
        // Only resize if not already on the 256x200 orb stage to avoid WebView2 flicker
        let needs_resize = win
            .inner_size()
            .ok()
            .and_then(|s| win.scale_factor().ok().map(|sf| ((s.width as f64 / sf) - 256.0).abs() > 4.0))
            .unwrap_or(true);
        if needs_resize {
            position_bottom_right(&win, 256.0, 200.0);
        }
        let _ = win.show();
    }
}

fn handle_toggle_recording(app: &AppHandle) {
    let state = app.state::<AppState>();
    let was_recording = state.is_recording.fetch_xor(true, Ordering::SeqCst);

    if !was_recording {
        collapse_to_bubble(app);

        match state.recorder.start() {
            Ok(_) => emit_hud(
                app,
                "recording",
                "Listening... Speak naturally in Tagalog, English, or Taglish.",
                "",
            ),
            Err(e) => {
                state.is_recording.store(false, Ordering::SeqCst);
                emit_hud(app, "error", &e, "");
            }
        }
    } else {
        emit_hud(
            app,
            "processing",
            "Transcribing Filipino / Taglish voice...",
            "Refining prompt while preserving your exact intent...",
        );

        let app_handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let wav_result = {
                let state = app_handle.state::<AppState>();
                state.recorder.stop()
            };

            match wav_result {
                Ok(wav_bytes) => {
                    let settings = config::load_settings(&app_handle);
                    let glossary = config::load_glossary(&app_handle);

                    match pipeline::process_audio(wav_bytes, &settings, &glossary).await {
                        Ok(out) => {
                            emit_hud(&app_handle, "ready", &out.raw, &out.refined);
                            // Stay in compact orb mode (icon turns into Send/Paste) so user can 1-click paste
                            if let Some(win) = app_handle.get_webview_window("hud") {
                                let _ = win.show();
                            }
                        }
                        Err(e) => {
                            emit_hud(&app_handle, "error", &e, "");
                            expand_to_hud(&app_handle, true, false);
                        }
                    }
                }
                Err(e) => emit_hud(&app_handle, "error", &e, ""),
            }
        });
    }
}

#[tauri::command]
fn get_bootstrap(app: AppHandle) -> BootstrapData {
    let state = app.state::<AppState>();
    let shortcut_label = state
        .shortcut_label
        .lock()
        .map(|s| s.clone())
        .unwrap_or_else(|_| "Alt + Space".into());

    let config_path = config::config_dir(&app)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    BootstrapData {
        settings: config::load_settings(&app),
        glossary: config::load_glossary(&app),
        shortcut_label,
        config_path,
    }
}

#[cfg(target_os = "windows")]
fn apply_windows_autostart(enabled: bool) {
    use std::process::Command;
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    if enabled {
        if let Ok(exe) = std::env::current_exe() {
            let exe_str = format!("\"{}\"", exe.to_string_lossy());
            let _ = Command::new("reg")
                .args(["add", key, "/v", "VoicePromptHUD", "/t", "REG_SZ", "/d", &exe_str, "/f"])
                .output();
        }
    } else {
        let _ = Command::new("reg")
            .args(["delete", key, "/v", "VoicePromptHUD", "/f"])
            .output();
    }
}

#[cfg(not(target_os = "windows"))]
fn apply_windows_autostart(_enabled: bool) {}

#[tauri::command]
fn save_app_settings(app: AppHandle, settings: AppSettings) -> Result<(), String> {
    apply_windows_autostart(settings.auto_start);
    config::save_settings(&app, &settings)
}

#[tauri::command]
async fn test_api_keys(provider: String, keys: String) -> Result<String, String> {
    pipeline::test_provider_keys(&provider, &keys).await
}

#[tauri::command]
fn save_app_glossary(app: AppHandle, glossary: Glossary) -> Result<(), String> {
    config::save_glossary(&app, &glossary)
}

#[tauri::command]
fn toggle_recording(app: AppHandle) {
    handle_toggle_recording(&app);
}

#[tauri::command]
fn set_hud_expanded(app: AppHandle, expanded: bool) {
    if let Some(win) = app.get_webview_window("hud") {
        let height = if expanded { 520.0 } else { 240.0 };
        position_bottom_right(&win, 580.0, height);
    }
}

#[tauri::command]
fn hide_hud(app: AppHandle) {
    collapse_to_bubble(&app);
}

#[tauri::command]
fn open_radial(app: AppHandle) {
    show_radial(&app, true);
}

#[tauri::command]
fn expand_hud(app: AppHandle) {
    expand_to_hud(&app, true, false);
}

#[tauri::command]
fn open_settings(app: AppHandle) {
    expand_to_hud(&app, true, true);
}

#[tauri::command]
fn clamp_orb_window(app: AppHandle, is_left_side: bool) -> bool {
    let Some(win) = app.get_webview_window("hud") else {
        return is_left_side;
    };
    let (Ok(pos), Ok(size), Ok(Some(mon)), Ok(scale)) = (
        win.outer_position(),
        win.outer_size(),
        win.current_monitor(),
        win.scale_factor(),
    ) else {
        return is_left_side;
    };

    let mon_pos = mon.position();
    let mon_size = mon.size();
    let win_w = size.width as i32;
    let win_h = size.height as i32;
    let mon_w = mon_size.width as i32;
    let mon_h = mon_size.height as i32;

    let orb_offset = (57.0 * scale).round() as i32;
    let orb_center_x = if is_left_side {
        pos.x + orb_offset
    } else {
        pos.x + win_w - orb_offset
    };
    let mon_center_x = mon_pos.x + mon_w / 2;
    let next_left = orb_center_x < mon_center_x;

    let mut next_x = pos.x;
    let next_y = pos.y;

    if next_left != is_left_side {
        let shift = win_w - orb_offset * 2;
        next_x = if next_left {
            pos.x + shift
        } else {
            pos.x - shift
        };
    }

    let pad = (8.0 * scale).round() as i32;
    let min_x = mon_pos.x + pad;
    let max_x = (mon_pos.x + mon_w - win_w - pad).max(min_x);
    let min_y = mon_pos.y + pad;
    let max_y = (mon_pos.y + mon_h - win_h - pad).max(min_y);

    let clamped_x = next_x.clamp(min_x, max_x);
    let clamped_y = next_y.clamp(min_y, max_y);

    if clamped_x != pos.x || clamped_y != pos.y {
        let _ = win.set_position(Position::Physical(PhysicalPosition::new(
            clamped_x, clamped_y,
        )));
    }
    let _ = win.set_always_on_top(true);
    let _ = win.show();

    next_left
}

#[tauri::command]
fn copy_prompt(text: String) -> Result<(), String> {
    injector::copy_to_clipboard(&text)
}

#[tauri::command]
fn inject_prompt(app: AppHandle, text: String) -> Result<(), String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    injector::copy_to_clipboard(trimmed)?;
    let settings = config::load_settings(&app);

    if let Some(win) = app.get_webview_window("hud") {
        let _ = win.hide();
    }

    let paste_res = if settings.auto_paste {
        injector::trigger_paste()
    } else {
        Ok(())
    };

    collapse_to_bubble(&app);
    paste_res
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let primary_shortcut = Shortcut::new(Some(Modifiers::ALT), Code::Space);
    let fallback_shortcut =
        Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space);

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            recorder: AudioRecorder::new(),
            is_recording: AtomicBool::new(false),
            shortcut_label: Mutex::new("Alt + Space".into()),
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap,
            save_app_settings,
            test_api_keys,
            save_app_glossary,
            toggle_recording,
            set_hud_expanded,
            hide_hud,
            open_radial,
            expand_hud,
            open_settings,
            clamp_orb_window,
            copy_prompt,
            inject_prompt
        ])
        .setup(move |app| {
            // 1. Register the global-shortcut plugin FIRST before calling app.global_shortcut()
            app.handle().plugin(
                tauri_plugin_global_shortcut::Builder::new()
                    .with_handler(move |app, shortcut, event| {
                        if event.state() == ShortcutState::Pressed
                            && (*shortcut == primary_shortcut || *shortcut == fallback_shortcut)
                        {
                            handle_toggle_recording(app);
                        }
                    })
                    .build(),
            )?;

            // 2. Register Alt+Space, falling back automatically to Ctrl+Shift+Space if busy
            let chosen_label = if app.global_shortcut().register(primary_shortcut).is_ok() {
                "Alt + Space"
            } else if app.global_shortcut().register(fallback_shortcut).is_ok() {
                "Ctrl + Shift + Space"
            } else {
                "Click Mic Button"
            };

            if let Ok(mut guard) = app.state::<AppState>().shortcut_label.lock() {
                *guard = chosen_label.to_string();
            }

            // 3. Lightweight System Tray for reopening HUD or quitting
            let show_item = MenuItem::with_id(app, "show", "Show Prompt HUD", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        expand_to_hud(app, true, false);
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        expand_to_hud(tray.app_handle(), true, false);
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }

            let _ = tray_builder.build(app);

            // Start on the fixed 256x200 orb stage in the bottom-right corner (zero resize flicker)
            if let Some(win) = app.get_webview_window("hud") {
                position_bottom_right(&win, 256.0, 200.0);
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
