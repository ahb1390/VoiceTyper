<div align="center" dir="rtl">

# تایپ صوتی (Voice Typer)

### صحبت کن؛ همان لحظه تایپ می‌شود.

**ابزار سبک و چندپلتفرمه تبدیل گفتار به متن (فارسی و انگلیسی) با رابط کاربری کاملاً فارسی، راست‌به‌چپ، شیشه‌ای و هسته دوگانه (آفلاین محلی + ابری).**

[![پلتفرم](https://img.shields.io/badge/Platform-Windows%20%7C%20Linux%20(deb%20%7C%20rpm%20%7C%20AppImage%20%7C%20Arch)-0078D4?style=for-the-badge)](#نصب)
[![موتور](https://img.shields.io/badge/Core-Rust%20%2B%20Tauri%20v2%20%2B%20TinyASR-orange?style=for-the-badge)](#معماری-دو-موتوره)
[![مجوز](https://img.shields.io/badge/License-Apache%202.0-10b981?style=for-the-badge)](LICENSE)

</div>

---

## ویژگی‌های کلیدی (نسخه ۲.۰)

- **رابط کاربری ۱۰۰٪ فارسی (RTL)** با فونت آفلاین **Vazirmatn** (بدون نیاز به اینترنت یا فونت سیستمی).
- **هسته دوگانه قابل انتخاب از UI و فایل تنظیمات**:
  1. **موتور آفلاین محلی — تلگرام TinyASR (پیش‌فرض):**
     مدل‌های **فارسی (`fa.tzf`)**، **انگلیسی (`en-ru-uk.tzf`)**، **تشخیص گفتار/سکوت (`silero_vad.onnx`)**، **تشخیص خودکار زبان (`tinylid.bin`)** و **پاراگراف‌بندی خودکار (`tinypar.tpar`)** مستقیماً داخل فایل نصبی برنامه قرار می‌گیرند. پس از نصب، **هیچ دانلود یا اینترنتی لازم نیست**.
  2. **موتور ابری — Google Speech API v2:**
     پشتیبانی از کلید API دلخواه، Endpoint سفارشی، پراکسی `HTTP / SOCKS5`، ارسال موازی فارسی و انگلیسی در حالت خودکار، جمع‌آوری کامل تمام بخش‌های جمله و گزینه سوییچ خودکار در صورت خطای موتور آفلاین.
- **خروجی کامل برای ویندوز و لینوکس (ساخت خودکار در GitHub Actions)**:
  - **ویندوز:** فایل نصب `.exe` (NSIS)
  - **دبیان‌بیس‌ها (Ubuntu / Debian / Mint / Pop!_OS):** بسته `.deb`
  - **ردهت‌بیس‌ها (Fedora / RHEL / Alma / Rocky):** بسته `.rpm`
  - **همه توزیع‌های لینوکس:** فایل قابل اجرای `.AppImage`
  - **آرچ و آرچ‌بیس‌ها (Arch / Manjaro / EndeavourOS):** بسته `.pkg.tar.zst` + فایل `packaging/arch/PKGBUILD`
- **نوار شناور شیشه‌ای (Glassy Floating Pill HUD):** بدون گرفتن فوکوس پنجره فعال، با موج صوتی زنده، انیمیشن spring، نمایش وضعیت بارگذاری مدل و موتور فعال (`آفلاین` / `ابری`)، دکمه **تلاش مجدد** روی خطا و حفظ تم رنگی انتخاب‌شده در تمام وضعیت‌ها.
- **مدیریت کامل صدا و کلید میانبر:**
  - پشتیبانی از تمام فرمت‌های صوتی میکروفون (`F32`, `I16`, `U16`, `I32`, `F64`)
  - انتخاب میکروفون ورودی و اسلایدر تقویت صدا (`Mic Gain`: 50% تا 300%)
  - نمونه‌برداری دقیق ضد-Aliasing به 16kHz (موتور `tinyasr::lid::resample`)
  - حالت نگه‌داشتن (`Hold`) و تعویضی (`Toggle`) برای کلید میانبر + `Esc` برای لغو
- **چسباندن هوشمند و Snippets:**
  - ارسال کلید مجازی مستقل از چیدمان زبان در ویندوز (`Key::V`) و پشتیبانی `wtype` در لینوکس Wayland
  - بازگردانی ایمن کلیپ‌بورد قبلی با تأخیر قابل تنظیم (بدون پاک کردن کپی جدید کاربر)
  - قوانین جایگزینی خودکار متن (`مخفف=متن کامل`)
  - تاریخچه دیکته‌ها، آمار واقعی (محافظت‌شده در برابر بازنویسی تنظیمات) و حالت حریم خصوصی

---

## معماری دو موتوره

```mermaid
flowchart LR
    A[کلید میانبر / دکمه ضبط] --> B[ضبط میکروفون cpal]
    B --> C[Resample ضد-Aliasing به 16kHz]
    C --> D{موتور فعال در settings.json}
    D -->|local - پیش‌فرض| E[TinyASR تلگرام<br/>fa.tzf / en-ru-uk.tzf / TinyLID / Silero VAD / TinyPar]
    D -->|cloud| F[Google Speech API v2<br/>ارسال موازی + پراکسی HTTP/SOCKS5]
    E --> G[نرمال‌سازی فارسی + Snippets]
    F --> G
    G --> H[Paste هوشمند / تایپ مستقیم]
```

---

## پیکربندی فایلی (`settings.json`)

برنامه در اولین اجرا فایل `settings.json` را به‌صورت خودکار در مسیر زیر می‌سازد:
- **لینوکس:** `~/.config/voicetyper/settings.json`
- **ویندوز:** `%APPDATA%\voicetyper\VoiceTyper\config\settings.json`
- **حالت پرتابل:** اگر فایل `voicetyper.config.json` کنار فایل اجرایی باشد، از همان خوانده می‌شود.

مثال:
```json
{
  "engine": "local",
  "cloud_fallback": false,
  "lang_mode": 0,
  "local_beam": 4,
  "local_threads": 0,
  "preload_model": true,
  "use_tinypar": true,
  "hotkey": "F9",
  "custom_api_key": "",
  "proxy_url": "socks5://127.0.0.1:10808"
}
```
> متغیرهای محیطی پشتیبانی‌شده:
> - `VOICETYPER_ENGINE=local` یا `cloud`
> - `VOICETYPER_API_KEY=...` (برای حالت ابری بدون ذخیره کلید در فایل)
> - `VOICETYPER_MODELS_DIR=/path/to/models`

---

## نصب

آخرین خروجی‌ها را از بخش **GitHub Actions Artifacts** یا **Releases** دانلود کنید:

- **ویندوز:** فایل `Voice Typer_2.0.0_x64-setup.exe` را اجرا کنید.
- **دبیان / اوبونتو / مینت:**
  ```bash
  sudo dpkg -i voice-typer_2.0.0_amd64.deb
  sudo apt-get install -f
  ```
- **فدورا / ردهت:**
  ```bash
  sudo dnf install ./voice-typer-2.0.0-1.x86_64.rpm
  ```
- **AppImage (همه توزیع‌های لینوکس):**
  ```bash
  chmod +x voice-typer_2.0.0_amd64.AppImage
  ./voice-typer_2.0.0_amd64.AppImage
  ```
- **آرچ / مانجارو / EndeavourOS:**
  ```bash
  sudo pacman -U voice-typer-2.0.0-1-x86_64.pkg.tar.zst
  ```
  یا ساخت مستقیم از سورس با `packaging/arch/PKGBUILD`:
  ```bash
  cd packaging/arch && makepkg -si
  ```

---

## ساخت از سورس (توسعه‌دهندگان)

```bash
# ۱) دانلود و راستی‌آزمایی SHA-256 مدل‌های آفلاین TinyASR
python3 scripts/download-models.py

# ۲) ساخت با Tauri CLI
cargo tauri build --bundles nsis             # ویندوز
cargo tauri build --bundles deb,rpm,appimage # لینوکس
```

> **تذکر درباره کلید API:** در نسخه قبلی مخزن یک کلید API به‌صورت هاردکد داخل سورس بود که در نسخه ۲.۰ به‌دلیل مسائل امنیتی حذف شد. برای استفاده از حالت ابری، کلید API خود را در تب **موتور و تشخیص** یا متغیر `VOICETYPER_API_KEY` وارد کنید.

---

## مجوز

این پروژه تحت مجوز [Apache-2.0](LICENSE) منتشر شده است.
موتور گفتار آفلاین بر پایه [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) (مدل‌های [TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR)) با مجوز `Apache-2.0` و فونت **Vazirmatn** است.
