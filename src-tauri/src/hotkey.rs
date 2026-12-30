use std::sync::Arc;

use tauri::AppHandle;

use crate::config::HotkeyMode;
use crate::state::{lock_mutex, SharedState};

pub fn is_wayland() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some()
}

pub fn parse_hotkey(name: &str) -> Option<rdev::Key> {
    match name.trim() {
        "F6" => Some(rdev::Key::F6),
        "F7" => Some(rdev::Key::F7),
        "F8" => Some(rdev::Key::F8),
        "F9" => Some(rdev::Key::F9),
        "F10" => Some(rdev::Key::F10),
        "ScrollLock" => Some(rdev::Key::ScrollLock),
        "Pause" => Some(rdev::Key::Pause),
        "Insert" => Some(rdev::Key::Insert),
        "ControlRight" => Some(rdev::Key::ControlRight),
        "AltRight" | "AltGr" => Some(rdev::Key::AltGr),
        _ => None,
    }
}

fn key_matches(event_key: rdev::Key, target_name: &str) -> bool {
    if target_name == "AltRight" {
        return matches!(event_key, rdev::Key::AltGr | rdev::Key::Alt);
    }
    parse_hotkey(target_name) == Some(event_key)
}

pub fn spawn_listener(
    handle: AppHandle,
    st: Arc<SharedState>,
    on_start: impl Fn(&AppHandle, &Arc<SharedState>) + Send + 'static,
    on_stop: impl Fn(&AppHandle, &Arc<SharedState>, bool) + Send + 'static,
) {
    std::thread::spawn(move || {
        let mut held_key: Option<rdev::Key> = None;
        let _ = rdev::listen(move |event| {
            let (target_name, mode) = {
                let s = lock_mutex(&st.settings);
                (s.hotkey.clone(), s.effective_hotkey_mode())
            };

            match event.event_type {
                rdev::EventType::KeyPress(k) => {
                    if k == rdev::Key::Escape && *lock_mutex(&st.recording) {
                        held_key = None;
                        on_stop(&handle, &st, true);
                        return;
                    }
                    if key_matches(k, &target_name) && held_key.is_none() {
                        held_key = Some(k);
                        match mode {
                            HotkeyMode::Toggle => {
                                if *lock_mutex(&st.recording) {
                                    on_stop(&handle, &st, false);
                                } else {
                                    on_start(&handle, &st);
                                }
                            }
                            HotkeyMode::Hold => {
                                on_start(&handle, &st);
                            }
                        }
                    }
                }
                rdev::EventType::KeyRelease(k) => {
                    if held_key == Some(k) {
                        held_key = None;
                        if mode == HotkeyMode::Hold && *lock_mutex(&st.recording) {
                            on_stop(&handle, &st, false);
                        }
                    }
                }
                _ => {}
            }
        });
    });
}
