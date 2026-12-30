use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

pub const DEFAULT_CLOUD_ENDPOINT: &str = "https://www.google.com/speech-api/v2/recognize";
const MAX_LOG_BYTES: u64 = 512 * 1024;
const PORTABLE_CONFIG_NAME: &str = "voicetyper.config.json";
const SETTINGS_FILE_NAME: &str = "settings.json";
const LOG_FILE_NAME: &str = "voicetyper.log";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineKind {
    #[default]
    Local,
    Cloud,
}

impl EngineKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            EngineKind::Local => "local",
            EngineKind::Cloud => "cloud",
        }
    }

    pub fn label_fa(&self) -> &'static str {
        match self {
            EngineKind::Local => "آفلاین محلی (TinyASR)",
            EngineKind::Cloud => "ابری (Google API)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HotkeyMode {
    Hold,
    Toggle,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// موتور تشخیص گفتار: "local" (پیش‌فرض، آفلاین تلگرام TinyASR) یا "cloud" (ابری Google API)
    pub engine: EngineKind,
    /// در صورت خطای موتور آفلاین، به‌صورت خودکار به موتور ابری سوییچ شود
    pub cloud_fallback: bool,
    /// کلید میانبر سراسری
    pub hotkey: String,
    /// حالت کلید میانبر: None = پیش‌فرض (ScrollLock به‌صورت Toggle، بقیه Hold)
    pub hotkey_mode: Option<HotkeyMode>,
    /// 0 = خودکار (فارسی + انگلیسی)، 1 = فقط فارسی، 2 = فقط انگلیسی
    pub lang_mode: u8,
    /// عرض Beam در موتور آفلاین (1 = سریع‌تر، 4 = دقیق‌تر)
    pub local_beam: usize,
    /// تعداد رشته‌های پردازش موتور آفلاین (0 = خودکار بین 1 تا 4)
    pub local_threads: usize,
    /// پیش‌بارگذاری مدل آفلاین هنگام اجرای برنامه
    pub preload_model: bool,
    /// استفاده از tinypar برای پاراگراف‌بندی خودکار متن‌های طولانی
    pub use_tinypar: bool,
    /// مسیر دلخواه پوشه مدل‌های آفلاین (اختیاری)
    pub models_dir: String,
    /// نام میکروفون ورودی (خالی = میکروفون پیش‌فرض سیستم)
    pub input_device: String,
    /// نمایش نوار شناور (Pill HUD)
    pub show_pill: bool,
    /// چسباندن خودکار متن (Ctrl+V)
    pub auto_paste: bool,
    /// بازگردانی محتوای قبلی کلیپ‌بورد بعد از paste
    pub preserve_clipboard: bool,
    /// تایپ مستقیم به‌جای Ctrl+V
    pub direct_type: bool,
    /// حالت حریم خصوصی (بدون ذخیره تاریخچه و لاگ)
    pub privacy_mode: bool,
    /// موقعیت نوار شناور: 0 = پایین وسط، 1 = بالا وسط
    pub pill_pos: u8,
    /// تم رنگی: 0 = آبی، 1 = زمردی، 2 = بنفش
    pub theme_id: u8,
    /// تقویت صدای میکروفون بر حسب درصد (50 تا 300)
    pub mic_gain_pct: u16,
    /// تأخیر قبل از ارسال Ctrl+V (میلی‌ثانیه)
    pub paste_delay_ms: u64,
    /// تأخیر قبل از بازگردانی کلیپ‌بورد قبلی (میلی‌ثانیه)
    pub clipboard_restore_delay_ms: u64,
    /// کلید API برای موتور ابری (نام مستعار api_key در فایل JSON نیز پذیرفته می‌شود)
    #[serde(alias = "api_key")]
    pub custom_api_key: String,
    /// آدرس دلخواه API ابری (اختیاری)
    pub cloud_endpoint: String,
    /// آدرس پراکسی HTTP یا SOCKS5 (مثلاً http://127.0.0.1:10809 یا socks5://127.0.0.1:10808)
    pub proxy_url: String,
    /// قوانین جایگزینی خودکار متن، هر خط به‌شکل «کلید=مقدار»
    pub snippets: String,
    /// آمار کل کلمات تبدیل‌شده (مدیریت‌شده توسط هسته)
    pub total_words: u64,
    /// آمار کل تبدیل‌ها (مدیریت‌شده توسط هسته)
    pub total_requests: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            engine: EngineKind::Local,
            cloud_fallback: false,
            hotkey: "F9".into(),
            hotkey_mode: None,
            lang_mode: 0,
            local_beam: 4,
            local_threads: 0,
            preload_model: true,
            use_tinypar: true,
            models_dir: String::new(),
            input_device: String::new(),
            show_pill: true,
            auto_paste: true,
            preserve_clipboard: true,
            direct_type: false,
            privacy_mode: false,
            pill_pos: 0,
            theme_id: 0,
            mic_gain_pct: 100,
            paste_delay_ms: 120,
            clipboard_restore_delay_ms: 600,
            custom_api_key: String::new(),
            cloud_endpoint: String::new(),
            proxy_url: String::new(),
            snippets: String::new(),
            total_words: 0,
            total_requests: 0,
        }
    }
}

impl Settings {
    pub fn sanitize(&mut self) {
        if self.lang_mode > 2 {
            self.lang_mode = 0;
        }
        if self.pill_pos > 1 {
            self.pill_pos = 0;
        }
        if self.theme_id > 2 {
            self.theme_id = 0;
        }
        self.local_beam = self.local_beam.clamp(1, 8);
        self.local_threads = self.local_threads.min(16);
        self.mic_gain_pct = self.mic_gain_pct.clamp(50, 300);
        self.paste_delay_ms = self.paste_delay_ms.clamp(20, 2000);
        self.clipboard_restore_delay_ms = self.clipboard_restore_delay_ms.clamp(150, 5000);
        self.models_dir = self.models_dir.trim().to_string();
        self.input_device = self.input_device.trim().to_string();
        self.custom_api_key = self.custom_api_key.trim().to_string();
        self.cloud_endpoint = self.cloud_endpoint.trim().to_string();
        self.proxy_url = self.proxy_url.trim().to_string();
    }

    pub fn effective_engine(&self) -> (EngineKind, bool) {
        if let Ok(val) = std::env::var("VOICETYPER_ENGINE") {
            match val.trim().to_ascii_lowercase().as_str() {
                "cloud" | "api" | "google" => return (EngineKind::Cloud, true),
                "local" | "offline" | "tinyasr" => return (EngineKind::Local, true),
                _ => {}
            }
        }
        (self.engine, false)
    }

    pub fn effective_hotkey_mode(&self) -> HotkeyMode {
        if let Some(m) = self.hotkey_mode {
            return m;
        }
        if self.hotkey.eq_ignore_ascii_case("ScrollLock") {
            HotkeyMode::Toggle
        } else {
            HotkeyMode::Hold
        }
    }

    pub fn effective_threads(&self) -> usize {
        if self.local_threads > 0 {
            return self.local_threads.clamp(1, 16);
        }
        std::thread::available_parallelism()
            .map(|n| n.get().clamp(1, 4))
            .unwrap_or(2)
    }

    pub fn effective_api_key(&self) -> Option<String> {
        if !self.custom_api_key.trim().is_empty() {
            return Some(self.custom_api_key.trim().to_string());
        }
        std::env::var("VOICETYPER_API_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    pub fn effective_cloud_endpoint(&self) -> &str {
        if self.cloud_endpoint.trim().is_empty() {
            DEFAULT_CLOUD_ENDPOINT
        } else {
            self.cloud_endpoint.trim()
        }
    }
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

pub fn config_dir() -> PathBuf {
    if let Some(dir) = exe_dir() {
        if dir.join(PORTABLE_CONFIG_NAME).is_file() {
            return dir;
        }
    }
    if let Some(proj) = directories::ProjectDirs::from("com", "voicetyper", "VoiceTyper") {
        let dir = proj.config_dir().to_path_buf();
        let _ = fs::create_dir_all(&dir);
        return dir;
    }
    PathBuf::from(".")
}

pub fn settings_path() -> PathBuf {
    let dir = config_dir();
    let portable = dir.join(PORTABLE_CONFIG_NAME);
    if portable.is_file() {
        return portable;
    }
    dir.join(SETTINGS_FILE_NAME)
}

pub fn load_settings() -> Settings {
    let path = settings_path();
    if let Ok(data) = fs::read_to_string(&path) {
        if let Ok(mut s) = serde_json::from_str::<Settings>(&data) {
            s.sanitize();
            return s;
        }
    }
    // در صورت عدم وجود settings.json، فایل پیش‌فرض را بساز تا کاربر بتواند موتور را در فایل هم ببیند و تغییر دهد
    let def = Settings::default();
    let _ = save_settings_disk(&def);
    def
}

pub fn save_settings_disk(s: &Settings) -> Result<(), String> {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("خطا در ساخت پوشه تنظیمات: {e}"))?;
    }
    let json = serde_json::to_string_pretty(s)
        .map_err(|e| format!("خطا در تبدیل تنظیمات به JSON: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("خطا در ذخیره فایل تنظیمات: {e}"))?;
    if fs::rename(&tmp, &path).is_err() {
        let _ = fs::remove_file(&path);
        fs::rename(&tmp, &path).map_err(|e| format!("خطا در جایگزینی فایل تنظیمات: {e}"))?;
    }
    Ok(())
}

pub fn log_line(privacy_mode: bool, msg: &str) {
    if privacy_mode {
        return;
    }
    let dir = config_dir();
    let path = dir.join(LOG_FILE_NAME);
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() >= MAX_LOG_BYTES {
            let backup = dir.join("voicetyper.log.1");
            let _ = fs::rename(&path, backup);
        }
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{ts}] {msg}");
    }
}

pub fn candidate_models_dirs(app: &AppHandle, cfg: &Settings) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(env_dir) = std::env::var("VOICETYPER_MODELS_DIR") {
        let p = PathBuf::from(env_dir.trim());
        if !env_dir.trim().is_empty() {
            dirs.push(p);
        }
    }
    if !cfg.models_dir.trim().is_empty() {
        dirs.push(PathBuf::from(cfg.models_dir.trim()));
    }
    if let Ok(res_dir) = app.path().resource_dir() {
        dirs.push(res_dir.join("models"));
    }
    if let Some(exe) = exe_dir() {
        dirs.push(exe.join("models"));
    }
    #[cfg(target_os = "linux")]
    {
        dirs.push(PathBuf::from("/usr/share/voice-typer/models"));
        dirs.push(PathBuf::from("/usr/lib/voice-typer/models"));
    }
    dirs.push(config_dir().join("models"));
    dirs.push(PathBuf::from("src-tauri/resources/models"));
    dirs.push(PathBuf::from("resources/models"));
    dirs
}

pub fn resolve_models_dir(app: &AppHandle, cfg: &Settings) -> PathBuf {
    let candidates = candidate_models_dirs(app, cfg);
    for dir in &candidates {
        if dir.join("silero_vad.onnx").is_file()
            && (dir.join("fa.tzf").is_file() || dir.join("en-ru-uk.tzf").is_file())
        {
            return dir.clone();
        }
    }
    for dir in &candidates {
        if dir.is_dir() {
            return dir.clone();
        }
    }
    candidates
        .into_iter()
        .next()
        .unwrap_or_else(|| config_dir().join("models"))
}

pub fn open_folder(path: &Path) -> Result<(), String> {
    let _ = fs::create_dir_all(path);
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(path)
            .spawn()
            .map_err(|e| format!("باز کردن پوشه ناموفق بود: {e}"))?;
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("باز کردن پوشه ناموفق بود: {e}"))?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("باز کردن پوشه ناموفق بود: {e}"))?;
        return Ok(());
    }
}
