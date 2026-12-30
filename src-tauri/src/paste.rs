use std::time::Duration;

use crate::config::Settings;

/// برمی‌گرداند: Ok(true) اگر متن تایپ/paste شد، Ok(false) اگر فقط در کلیپ‌بورد کپی شد
pub fn paste_text(text: &str, cfg: &Settings) -> Result<bool, String> {
    use enigo::{Direction, Enigo, Key, Keyboard, Settings as EnigoSettings};

    if cfg.direct_type {
        let mut enigo = Enigo::new(&EnigoSettings::default())
            .map_err(|e| format!("خطا در دسترسی به شبیه‌ساز کیبورد: {e}"))?;
        enigo
            .text(text)
            .map_err(|e| format!("خطا در تایپ مستقیم متن: {e}"))?;
        return Ok(true);
    }

    let mut cb = arboard::Clipboard::new()
        .map_err(|e| format!("خطا در دسترسی به کلیپ‌بورد: {e}"))?;
    let prev = if cfg.preserve_clipboard {
        cb.get_text().ok()
    } else {
        None
    };

    cb.set_text(text.to_string())
        .map_err(|e| format!("خطا در کپی متن به کلیپ‌بورد: {e}"))?;

    if !cfg.auto_paste {
        return Ok(false);
    }

    std::thread::sleep(Duration::from_millis(cfg.paste_delay_ms));

    let pasted_via_wayland = try_wayland_paste();
    if !pasted_via_wayland {
        let mut enigo = Enigo::new(&EnigoSettings::default())
            .map_err(|_| "متن در کلیپ‌بورد کپی شد (ارسال Ctrl+V ناموفق بود)".to_string())?;
        let _ = enigo.key(Key::Control, Direction::Press);
        #[cfg(target_os = "windows")]
        let _ = enigo.key(Key::V, Direction::Click);
        #[cfg(not(target_os = "windows"))]
        let _ = enigo.key(Key::Unicode('v'), Direction::Click);
        let _ = enigo.key(Key::Control, Direction::Release);
    }

    if let Some(old) = prev {
        let expected = text.to_string();
        let delay = cfg.clipboard_restore_delay_ms;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(delay));
            if let Ok(mut cb2) = arboard::Clipboard::new() {
                if cb2.get_text().ok().as_deref() == Some(expected.as_str()) {
                    let _ = cb2.set_text(old);
                }
            }
        });
    }

    Ok(true)
}

#[cfg(target_os = "linux")]
fn try_wayland_paste() -> bool {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return false;
    }
    std::process::Command::new("wtype")
        .args(["-M", "ctrl", "v", "-m", "ctrl"])
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(not(target_os = "linux"))]
fn try_wayland_paste() -> bool {
    false
}
