use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::engine::RecognitionOutput;
use crate::state::lock_mutex;
use crate::text;

pub const MODEL_FA: &str = "fa.tzf";
pub const MODEL_EN: &str = "en-ru-uk.tzf";
pub const MODEL_VAD: &str = "silero_vad.onnx";
pub const MODEL_LID: &str = "tinylid.bin";
pub const MODEL_PAR: &str = "tinypar.tpar";

#[derive(Clone, Debug, Serialize)]
pub struct ModelFileInfo {
    pub file: String,
    pub label: String,
    pub exists: bool,
    pub size_bytes: u64,
    pub required: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModelsStatus {
    pub dir: String,
    pub ready_fa: bool,
    pub ready_en: bool,
    pub ready_auto: bool,
    pub files: Vec<ModelFileInfo>,
}

struct LocalCache {
    dir: Option<PathBuf>,
    threads: usize,
    use_tinypar: bool,
    fa: Option<Arc<tinyasr::Models>>,
    en: Option<Arc<tinyasr::Models>>,
    lid: Option<Arc<tinyasr::lid::Model>>,
}

pub struct LocalEngine {
    cache: Mutex<LocalCache>,
}

impl LocalEngine {
    pub fn new() -> Self {
        Self {
            cache: Mutex::new(LocalCache {
                dir: None,
                threads: 0,
                use_tinypar: true,
                fa: None,
                en: None,
                lid: None,
            }),
        }
    }

    pub fn invalidate_if_changed(&self, dir: &Path, threads: usize, use_tinypar: bool) {
        let mut cache = lock_mutex(&self.cache);
        if cache.dir.as_deref() != Some(dir)
            || cache.threads != threads
            || cache.use_tinypar != use_tinypar
        {
            cache.dir = Some(dir.to_path_buf());
            cache.threads = threads;
            cache.use_tinypar = use_tinypar;
            cache.fa = None;
            cache.en = None;
            cache.lid = None;
        }
    }

    fn ensure_lid(&self, dir: &Path, threads: usize) -> Result<Arc<tinyasr::lid::Model>, String> {
        {
            let cache = lock_mutex(&self.cache);
            if cache.dir.as_deref() == Some(dir) {
                if let Some(lid) = &cache.lid {
                    return Ok(Arc::clone(lid));
                }
            }
        }
        let lid_path = dir.join(MODEL_LID);
        if !lid_path.is_file() {
            return Err(format!(
                "فایل تشخیص خودکار زبان ({MODEL_LID}) در {} پیدا نشد",
                dir.display()
            ));
        }
        let mut lid = tinyasr::lid::Model::from_file(&lid_path)
            .map_err(|e| format!("خطا در بارگذاری مدل تشخیص زبان: {e}"))?;
        let vad_path = dir.join(MODEL_VAD);
        if let Ok(vad_bytes) = std::fs::read(&vad_path) {
            let _ = lid.set_vad(&vad_bytes);
        }
        lid.set_threads(threads);
        let arc = Arc::new(lid);
        let mut cache = lock_mutex(&self.cache);
        cache.lid = Some(Arc::clone(&arc));
        Ok(arc)
    }

    fn is_lang_loaded(&self, dir: &Path, is_en: bool, threads: usize, use_tinypar: bool) -> bool {
        let cache = lock_mutex(&self.cache);
        if cache.dir.as_deref() != Some(dir)
            || cache.threads != threads
            || cache.use_tinypar != use_tinypar
        {
            return false;
        }
        if is_en {
            cache.en.is_some()
        } else {
            cache.fa.is_some()
        }
    }

    fn ensure_asr_model(
        &self,
        dir: &Path,
        is_en: bool,
        threads: usize,
        use_tinypar: bool,
    ) -> Result<Arc<tinyasr::Models>, String> {
        self.invalidate_if_changed(dir, threads, use_tinypar);
        {
            let cache = lock_mutex(&self.cache);
            let existing = if is_en { &cache.en } else { &cache.fa };
            if let Some(m) = existing {
                return Ok(Arc::clone(m));
            }
        }

        let model_file = if is_en { MODEL_EN } else { MODEL_FA };
        let asr_path = dir.join(model_file);
        let vad_path = dir.join(MODEL_VAD);
        if !asr_path.is_file() {
            return Err(format!(
                "فایل مدل آفلاین ({model_file}) در {} پیدا نشد",
                dir.display()
            ));
        }
        if !vad_path.is_file() {
            return Err(format!(
                "فایل تشخیص صدا ({MODEL_VAD}) در {} پیدا نشد",
                dir.display()
            ));
        }

        let mut models = tinyasr::Models::load_file(&asr_path, &vad_path)
            .map_err(|e| format!("خطا در بارگذاری مدل {model_file}: {e}"))?;
        if use_tinypar {
            let par_path = dir.join(MODEL_PAR);
            if par_path.is_file() {
                let _ = models.set_para_file(Some(&par_path));
            }
        }
        models.set_threads(threads);

        let arc = Arc::new(models);
        let mut cache = lock_mutex(&self.cache);
        if is_en {
            cache.en = Some(Arc::clone(&arc));
        } else {
            cache.fa = Some(Arc::clone(&arc));
        }
        Ok(arc)
    }

    pub fn preload(&self, dir: &Path, lang_mode: u8, threads: usize, use_tinypar: bool) {
        if !dir.join(MODEL_VAD).is_file() {
            return;
        }
        self.invalidate_if_changed(dir, threads, use_tinypar);
        if lang_mode == 2 {
            let _ = self.ensure_asr_model(dir, true, threads, use_tinypar);
        } else {
            let _ = self.ensure_asr_model(dir, false, threads, use_tinypar);
            if lang_mode == 0 && dir.join(MODEL_LID).is_file() {
                let _ = self.ensure_lid(dir, threads);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn transcribe(
        &self,
        app: &AppHandle,
        samples_16k: &[f32],
        lang_mode: u8,
        beam: usize,
        threads: usize,
        use_tinypar: bool,
        models_dir: &Path,
        theme_id: u8,
    ) -> Result<RecognitionOutput, String> {
        self.invalidate_if_changed(models_dir, threads, use_tinypar);

        let lang = match lang_mode {
            1 => "fa",
            2 => "en",
            _ => {
                // حالت خودکار: تشخیص زبان با TinyLID + Silero VAD
                let need_lid_notice = {
                    let cache = lock_mutex(&self.cache);
                    cache.lid.is_none()
                };
                if need_lid_notice {
                    let _ = app.emit(
                        "pill-state",
                        serde_json::json!({
                            "state": "loading",
                            "engine": "local",
                            "theme": theme_id,
                            "msg": "در حال بارگذاری مدل‌ها..."
                        }),
                    );
                }
                match self.ensure_lid(models_dir, threads) {
                    Ok(lid) => match lid.detect(samples_16k, &["fa", "en"]) {
                        Some((detected, _prob)) if detected.starts_with("en") => "en",
                        Some(_) => "fa",
                        None => "fa",
                    },
                    Err(_) => "fa",
                }
            }
        };

        let is_en = lang == "en";
        if !self.is_lang_loaded(models_dir, is_en, threads, use_tinypar) {
            let _ = app.emit(
                "pill-state",
                serde_json::json!({
                    "state": "loading",
                    "engine": "local",
                    "theme": theme_id,
                    "msg": if is_en { "در حال بارگذاری مدل انگلیسی..." } else { "در حال بارگذاری مدل فارسی..." }
                }),
            );
        }

        let models = self.ensure_asr_model(models_dir, is_en, threads, use_tinypar)?;

        let _ = app.emit(
            "pill-state",
            serde_json::json!({
                "state": "processing",
                "engine": "local",
                "lang": lang,
                "theme": theme_id,
                "msg": if is_en { "در حال تبدیل (آفلاین · EN)..." } else { "در حال تبدیل (آفلاین · FA)..." }
            }),
        );

        let mut tx = tinyasr::Transcription::new(&models, lang, beam.clamp(1, 8))
            .map_err(|e| format!("خطا در شروع تبدیل آفلاین: {e}"))?;
        tx.push(samples_16k);
        tx.finish();

        let mut all_words = Vec::new();
        for piece in tx {
            all_words.extend(piece);
        }
        let raw = text::format_words(&all_words);
        let cleaned = if is_en {
            raw
        } else {
            text::normalize_persian(&raw)
        };

        Ok(RecognitionOutput {
            text: cleaned,
            engine: "local",
            lang: lang.to_string(),
        })
    }
}

pub fn check_models_status(dir: &Path) -> ModelsStatus {
    let entries = [
        (MODEL_FA, "مدل گفتار فارسی (fa.tzf)", true),
        (MODEL_EN, "مدل گفتار انگلیسی (en-ru-uk.tzf)", true),
        (MODEL_VAD, "مدل تشخیص گفتار/سکوت (silero_vad.onnx)", true),
        (MODEL_LID, "مدل تشخیص خودکار زبان (tinylid.bin)", true),
        (MODEL_PAR, "مدل پاراگراف‌بندی خودکار (tinypar.tpar)", false),
    ];

    let mut files = Vec::new();
    let mut has_fa = false;
    let mut has_en = false;
    let mut has_vad = false;
    let mut has_lid = false;

    for (file, label, required) in entries {
        let p = dir.join(file);
        let meta = std::fs::metadata(&p).ok();
        let exists = meta.as_ref().is_some_and(|m| m.is_file() && m.len() > 0);
        let size_bytes = meta.map(|m| m.len()).unwrap_or(0);
        match file {
            MODEL_FA => has_fa = exists,
            MODEL_EN => has_en = exists,
            MODEL_VAD => has_vad = exists,
            MODEL_LID => has_lid = exists,
            _ => {}
        }
        files.push(ModelFileInfo {
            file: file.to_string(),
            label: label.to_string(),
            exists,
            size_bytes,
            required,
        });
    }

    ModelsStatus {
        dir: dir.display().to_string(),
        ready_fa: has_fa && has_vad,
        ready_en: has_en && has_vad,
        ready_auto: has_fa && has_en && has_vad && has_lid,
        files,
    }
}
