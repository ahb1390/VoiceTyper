#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod config;
mod engine;
mod hotkey;
mod paste;
mod state;
mod text;

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, PhysicalPosition, State,
};

use config::{EngineKind, Settings};
use engine::local::ModelsStatus;
use state::{lock_mutex, HistoryItem, SharedState};

const MIN_SAMPLES_RATIO_DIV: usize = 3; // حداقل ~0.33 ثانیه صدا برای پردازش

#[derive(Serialize)]
struct RuntimeInfo {
    version: String,
    os: String,
    is_wayland: bool,
    config_path: String,
    models_dir: String,
    effective_engine: String,
    engine_from_env: bool,
    has_env_api_key: bool,
}

fn position_pill(app: &AppHandle, pos: u8) {
    if let Some(win) = app.get_webview_window("pill") {
        let _ = win.set_shadow(false);
        let mon = win
            .current_monitor()
            .ok()
            .flatten()
            .or_else(|| win.primary_monitor().ok().flatten());
        if let Some(mon) = mon {
            let size = mon.size();
            let scale = mon.scale_factor();
            let origin = mon.position();
            let w_size = win.outer_size().unwrap_or(tauri::PhysicalSize::new(
                (400.0 * scale) as u32,
                (76.0 * scale) as u32,
            ));
            let x = origin.x + (size.width as i32 - w_size.width as i32) / 2;
            let y = if pos == 1 {
                origin.y + (14.0 * scale) as i32
            } else {
                origin.y + size.height as i32 - w_size.height as i32 - (56.0 * scale) as i32
            };
            let _ = win.set_position(PhysicalPosition::new(x, y));
        }
    }
}

fn emit_pill(app: &AppHandle, state: &str, theme: u8, msg: Option<&str>, engine: Option<&str>) {
    let mut payload = serde_json::json!({
        "state": state,
        "theme": theme,
    });
    if let Some(m) = msg {
        payload["msg"] = serde_json::Value::String(m.to_string());
    }
    if let Some(e) = engine {
        payload["engine"] = serde_json::Value::String(e.to_string());
    }
    let _ = app.emit("pill-state", payload);
}

fn refresh_tray_engine_label(st: &Arc<SharedState>) {
    let (eng, _) = lock_mutex(&st.settings).effective_engine();
    let label = format!("موتور فعال: {}", eng.label_fa());
    if let Some(item) = lock_mutex(&st.tray_engine_item).as_ref() {
        let _ = item.set_text(label);
    }
}

fn start_recording(app: &AppHandle, st: &Arc<SharedState>) {
    {
        if *lock_mutex(&st.busy) || *lock_mutex(&st.recording) {
            return;
        }
    }

    let cfg = lock_mutex(&st.settings).clone();
    if cfg.show_pill {
        position_pill(app, cfg.pill_pos);
        if let Some(w) = app.get_webview_window("pill") {
            let _ = w.show();
        }
    }

    match audio::start_capture(app.clone(), &cfg.input_device) {
        Ok(session) => {
            *lock_mutex(&st.audio_session) = Some(session);
            *lock_mutex(&st.recording) = true;
            if cfg.show_pill {
                let (eng, _) = cfg.effective_engine();
                emit_pill(app, "recording", cfg.theme_id, Some("در حال ضبط..."), Some(eng.as_str()));
            }
        }
        Err(err) => {
            config::log_line(cfg.privacy_mode, &format!("خطای ضبط: {err}"));
            if cfg.show_pill {
                emit_pill(app, "error", cfg.theme_id, Some(&err), None);
            }
        }
    }
}

fn stop_recording(app: &AppHandle, st: &Arc<SharedState>, cancel: bool) {
    let session = {
        let mut rec = lock_mutex(&st.recording);
        if !*rec {
            return;
        }
        *rec = false;
        lock_mutex(&st.audio_session).take()
    };

    let cfg = lock_mutex(&st.settings).clone();
    let Some(session) = session else {
        emit_pill(app, "hidden", cfg.theme_id, None, None);
        return;
    };

    let captured = match session.stop() {
        Ok(c) => c,
        Err(err) => {
            config::log_line(cfg.privacy_mode, &format!("خطای توقف ضبط: {err}"));
            if cfg.show_pill {
                emit_pill(app, "error", cfg.theme_id, Some(&err), None);
            }
            return;
        }
    };

    if cancel {
        emit_pill(app, "hidden", cfg.theme_id, None, None);
        return;
    }

    let min_samples = (captured.sample_rate as usize) / MIN_SAMPLES_RATIO_DIV;
    if captured.samples.len() < min_samples {
        emit_pill(app, "hidden", cfg.theme_id, None, None);
        return;
    }

    *lock_mutex(&st.last_audio) = Some(captured.clone());
    *lock_mutex(&st.busy) = true;

    let (eng, _) = cfg.effective_engine();
    if cfg.show_pill {
        emit_pill(
            app,
            "processing",
            cfg.theme_id,
            Some(if eng == EngineKind::Local {
                "در حال تبدیل (آفلاین)..."
            } else {
                "در حال تبدیل (ابری)..."
            }),
            Some(eng.as_str()),
        );
    }

    let app_c = app.clone();
    let st_c = Arc::clone(st);
    std::thread::spawn(move || process_captured_audio(&app_c, &st_c, captured));
}

fn process_captured_audio(app: &AppHandle, st: &Arc<SharedState>, captured: audio::CapturedAudio) {
    let cfg = lock_mutex(&st.settings).clone();
    let models_dir = config::resolve_models_dir(app, &cfg);
    let samples_16k = audio::prepare_16k(&captured, cfg.mic_gain_pct);

    if samples_16k.len() < 4_800 {
        *lock_mutex(&st.busy) = false;
        emit_pill(app, "hidden", cfg.theme_id, None, None);
        return;
    }

    match engine::recognize(app, &st.local_engine, &samples_16k, &cfg, &models_dir) {
        Ok(out) => {
            let final_text = text::apply_snippets(&out.text, &cfg.snippets)
                .trim()
                .to_string();
            if final_text.is_empty() {
                if cfg.show_pill {
                    emit_pill(app, "error", cfg.theme_id, Some("گفتاری تشخیص داده نشد"), Some(out.engine));
                }
            } else {
                // به‌روزرسانی آمار در هسته
                let words_count = final_text.split_whitespace().count() as u64;
                {
                    let mut s = lock_mutex(&st.settings);
                    s.total_requests += 1;
                    s.total_words += words_count;
                    let _ = config::save_settings_disk(&s);
                }

                if !cfg.privacy_mode {
                    let ts = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let mut h = lock_mutex(&st.history);
                    h.insert(
                        0,
                        HistoryItem {
                            text: final_text.clone(),
                            engine: out.engine.to_string(),
                            lang: out.lang.clone(),
                            timestamp: ts,
                        },
                    );
                    h.truncate(50);
                    let _ = app.emit("history-updated", h.clone());
                }

                match paste::paste_text(&final_text, &cfg) {
                    Ok(true) => {
                        emit_pill(app, "hidden", cfg.theme_id, None, Some(out.engine));
                    }
                    Ok(false) => {
                        if cfg.show_pill {
                            emit_pill(app, "done", cfg.theme_id, Some("در کلیپ‌بورد کپی شد"), Some(out.engine));
                        }
                    }
                    Err(paste_err) => {
                        config::log_line(cfg.privacy_mode, &format!("خطای چسباندن: {paste_err}"));
                        if cfg.show_pill {
                            emit_pill(app, "error", cfg.theme_id, Some(&paste_err), Some(out.engine));
                        }
                    }
                }
            }
        }
        Err(msg) => {
            config::log_line(cfg.privacy_mode, &format!("خطای تشخیص: {msg}"));
            if cfg.show_pill {
                emit_pill(app, "error", cfg.theme_id, Some(&msg), None);
            }
        }
    }

    *lock_mutex(&st.busy) = false;
}

fn show_settings_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

#[tauri::command]
fn get_settings(st: State<Arc<SharedState>>) -> Settings {
    lock_mutex(&st.settings).clone()
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    st: State<Arc<SharedState>>,
    mut new_settings: Settings,
) -> Result<Settings, String> {
    new_settings.sanitize();
    let saved = {
        let mut s = lock_mutex(&st.settings);
        // شمارنده‌های آمار تحت کنترل هسته هستند تا مقدار قدیمی UI آن‌ها را بازنویسی نکند
        new_settings.total_words = s.total_words;
        new_settings.total_requests = s.total_requests;
        *s = new_settings.clone();
        config::save_settings_disk(&s)?;
        s.clone()
    };
    let models_dir = config::resolve_models_dir(&app, &saved);
    st.local_engine
        .invalidate_if_changed(&models_dir, saved.effective_threads(), saved.use_tinypar);
    position_pill(&app, saved.pill_pos);
    refresh_tray_engine_label(st.inner());
    let _ = app.emit("settings-updated", &saved);
    Ok(saved)
}

#[tauri::command]
fn switch_engine(
    app: AppHandle,
    st: State<Arc<SharedState>>,
    engine: EngineKind,
) -> Result<Settings, String> {
    let saved = {
        let mut s = lock_mutex(&st.settings);
        s.engine = engine;
        config::save_settings_disk(&s)?;
        s.clone()
    };
    refresh_tray_engine_label(st.inner());
    let _ = app.emit("settings-updated", &saved);
    Ok(saved)
}

#[tauri::command]
fn get_runtime_info(app: AppHandle, st: State<Arc<SharedState>>) -> RuntimeInfo {
    let cfg = lock_mutex(&st.settings).clone();
    let (eng, from_env) = cfg.effective_engine();
    RuntimeInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        is_wayland: hotkey::is_wayland(),
        config_path: config::settings_path().display().to_string(),
        models_dir: config::resolve_models_dir(&app, &cfg).display().to_string(),
        effective_engine: eng.as_str().to_string(),
        engine_from_env: from_env,
        has_env_api_key: std::env::var("VOICETYPER_API_KEY")
            .ok()
            .is_some_and(|v| !v.trim().is_empty()),
    }
}

#[tauri::command]
fn get_models_status(app: AppHandle, st: State<Arc<SharedState>>) -> ModelsStatus {
    let cfg = lock_mutex(&st.settings).clone();
    let dir = config::resolve_models_dir(&app, &cfg);
    engine::local::check_models_status(&dir)
}

#[tauri::command]
fn list_input_devices() -> Vec<String> {
    audio::list_input_devices()
}

#[tauri::command]
fn get_history(st: State<Arc<SharedState>>) -> Vec<HistoryItem> {
    lock_mutex(&st.history).clone()
}

#[tauri::command]
fn clear_history(app: AppHandle, st: State<Arc<SharedState>>) {
    lock_mutex(&st.history).clear();
    let _ = app.emit("history-updated", Vec::<HistoryItem>::new());
}

#[tauri::command]
fn retry_last(app: AppHandle, st: State<Arc<SharedState>>) {
    let last = lock_mutex(&st.last_audio).clone();
    let Some(captured) = last else {
        return;
    };
    if *lock_mutex(&st.busy) {
        return;
    }
    *lock_mutex(&st.busy) = true;
    let cfg = lock_mutex(&st.settings).clone();
    let (eng, _) = cfg.effective_engine();
    if cfg.show_pill {
        position_pill(&app, cfg.pill_pos);
        if let Some(w) = app.get_webview_window("pill") {
            let _ = w.show();
        }
        emit_pill(
            &app,
            "processing",
            cfg.theme_id,
            Some("در حال تلاش مجدد..."),
            Some(eng.as_str()),
        );
    }
    let app_c = app.clone();
    let st_c = Arc::clone(st.inner());
    std::thread::spawn(move || process_captured_audio(&app_c, &st_c, captured));
}

#[tauri::command]
fn toggle_recording(app: AppHandle, st: State<Arc<SharedState>>) {
    if *lock_mutex(&st.recording) {
        stop_recording(&app, st.inner(), false);
    } else {
        start_recording(&app, st.inner());
    }
}

#[tauri::command]
fn open_config_dir() -> Result<(), String> {
    config::open_folder(&config::config_dir())
}

#[tauri::command]
fn open_models_dir(app: AppHandle, st: State<Arc<SharedState>>) -> Result<(), String> {
    let cfg = lock_mutex(&st.settings).clone();
    let dir = config::resolve_models_dir(&app, &cfg);
    config::open_folder(&dir)
}

#[tauri::command]
fn hide_pill_window(app: AppHandle) {
    if let Some(w) = app.get_webview_window("pill") {
        let _ = w.hide();
    }
}

#[tauri::command]
fn show_settings(app: AppHandle) {
    show_settings_window(&app);
}

#[tauri::command]
fn close_settings(app: AppHandle) {
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.hide();
    }
}

fn main() {
    let initial = config::load_settings();
    let shared = Arc::new(SharedState::new(initial));

    let st_setup = Arc::clone(&shared);
    tauri::Builder::default()
        .manage(shared)
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            switch_engine,
            get_runtime_info,
            get_models_status,
            list_input_devices,
            get_history,
            clear_history,
            retry_last,
            toggle_recording,
            open_config_dir,
            open_models_dir,
            hide_pill_window,
            show_settings,
            close_settings
        ])
        .setup(move |app| {
            let handle = app.handle().clone();

            // شنونده کلید میانبر سراسری
            hotkey::spawn_listener(
                handle.clone(),
                Arc::clone(&st_setup),
                start_recording,
                stop_recording,
            );

            // پیش‌بارگذاری مدل آفلاین در پس‌زمینه تا اولین دیکته سریع باشد
            {
                let cfg = lock_mutex(&st_setup.settings).clone();
                let (eng, _) = cfg.effective_engine();
                if eng == EngineKind::Local && cfg.preload_model {
                    let local_c = Arc::clone(&st_setup.local_engine);
                    let dir = config::resolve_models_dir(&handle, &cfg);
                    let lang_mode = cfg.lang_mode;
                    let threads = cfg.effective_threads();
                    let use_par = cfg.use_tinypar;
                    std::thread::spawn(move || {
                        local_c.preload(&dir, lang_mode, threads, use_par);
                    });
                }
            }

            // منوی فارسی System Tray
            let (eng, _) = lock_mutex(&st_setup.settings).effective_engine();
            let toggle_rec_i = MenuItem::with_id(app, "toggle_rec", "شروع / توقف ضبط", true, None::<&str>)?;
            let engine_i = MenuItem::with_id(
                app,
                "toggle_engine",
                format!("موتور فعال: {}", eng.label_fa()),
                true,
                None::<&str>,
            )?;
            *lock_mutex(&st_setup.tray_engine_item) = Some(engine_i.clone());
            let sep1 = PredefinedMenuItem::separator(app)?;
            let settings_i = MenuItem::with_id(app, "settings", "تنظیمات...", true, None::<&str>)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let quit_i = MenuItem::with_id(app, "quit", "خروج", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&toggle_rec_i, &engine_i, &sep1, &settings_i, &sep2, &quit_i])?;

            let app_h = app.handle().clone();
            let st_tray = Arc::clone(&st_setup);
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("تایپ صوتی — Voice Typer")
                .menu(&menu)
                .on_menu_event(move |_app, event| match event.id.as_ref() {
                    "toggle_rec" => {
                        if *lock_mutex(&st_tray.recording) {
                            stop_recording(&app_h, &st_tray, false);
                        } else {
                            start_recording(&app_h, &st_tray);
                        }
                    }
                    "toggle_engine" => {
                        let saved = {
                            let mut s = lock_mutex(&st_tray.settings);
                            s.engine = match s.engine {
                                EngineKind::Local => EngineKind::Cloud,
                                EngineKind::Cloud => EngineKind::Local,
                            };
                            let _ = config::save_settings_disk(&s);
                            s.clone()
                        };
                        refresh_tray_engine_label(&st_tray);
                        let _ = app_h.emit("settings-updated", &saved);
                    }
                    "settings" => show_settings_window(&app_h),
                    "quit" => app_h.exit(0),
                    _ => {}
                })
                .build(app)?;

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("خطا در اجرای Voice Typer");
}
