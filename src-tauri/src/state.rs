use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::audio::{AudioSession, CapturedAudio};
use crate::config::Settings;
use crate::engine::local::LocalEngine;

pub fn lock_mutex<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryItem {
    pub text: String,
    pub engine: String,
    pub lang: String,
    pub timestamp: u64,
}

pub struct SharedState {
    pub settings: Mutex<Settings>,
    pub recording: Mutex<bool>,
    pub busy: Mutex<bool>,
    pub audio_session: Mutex<Option<AudioSession>>,
    pub last_audio: Mutex<Option<CapturedAudio>>,
    pub history: Mutex<Vec<HistoryItem>>,
    pub local_engine: Arc<LocalEngine>,
    pub tray_engine_item: Mutex<Option<tauri::menu::MenuItem<tauri::Wry>>>,
}

impl SharedState {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings: Mutex::new(settings),
            recording: Mutex::new(false),
            busy: Mutex::new(false),
            audio_session: Mutex::new(None),
            last_audio: Mutex::new(None),
            history: Mutex::new(Vec::new()),
            local_engine: Arc::new(LocalEngine::new()),
            tray_engine_item: Mutex::new(None),
        }
    }
}
