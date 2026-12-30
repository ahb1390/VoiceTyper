pub mod cloud;
pub mod local;

use std::path::Path;
use std::sync::Arc;

use tauri::{AppHandle, Emitter};

use crate::config::{EngineKind, Settings};
use crate::engine::local::LocalEngine;

pub struct RecognitionOutput {
    pub text: String,
    pub engine: &'static str,
    pub lang: String,
}

pub fn recognize(
    app: &AppHandle,
    local: &Arc<LocalEngine>,
    samples_16k: &[f32],
    cfg: &Settings,
    models_dir: &Path,
) -> Result<RecognitionOutput, String> {
    let (engine, _) = cfg.effective_engine();
    match engine {
        EngineKind::Local => {
            let local_res = local.transcribe(
                app,
                samples_16k,
                cfg.lang_mode,
                cfg.local_beam,
                cfg.effective_threads(),
                cfg.use_tinypar,
                models_dir,
                cfg.theme_id,
            );
            match local_res {
                Ok(out) => Ok(out),
                Err(local_err) => {
                    if cfg.cloud_fallback && cfg.effective_api_key().is_some() {
                        let _ = app.emit(
                            "pill-state",
                            serde_json::json!({
                                "state": "processing",
                                "engine": "cloud",
                                "theme": cfg.theme_id,
                                "msg": "در حال تبدیل با موتور ابری..."
                            }),
                        );
                        cloud::recognize(samples_16k, cfg).map_err(|cloud_err| {
                            format!("{local_err} | خطای جایگزین ابری: {cloud_err}")
                        })
                    } else {
                        Err(local_err)
                    }
                }
            }
        }
        EngineKind::Cloud => {
            let _ = app.emit(
                "pill-state",
                serde_json::json!({
                    "state": "processing",
                    "engine": "cloud",
                    "theme": cfg.theme_id,
                    "msg": "در حال تبدیل (ابری)..."
                }),
            );
            cloud::recognize(samples_16k, cfg)
        }
    }
}
