use std::time::Duration;

use crate::audio;
use crate::config::Settings;
use crate::engine::RecognitionOutput;
use crate::text;

#[derive(Clone)]
struct CloudCandidate {
    text: String,
    confidence: f64,
    lang: &'static str,
}

fn build_client(proxy_url: &str) -> Result<reqwest::blocking::Client, String> {
    let mut builder = reqwest::blocking::Client::builder().timeout(Duration::from_secs(20));
    if !proxy_url.trim().is_empty() {
        let proxy = reqwest::Proxy::all(proxy_url.trim())
            .map_err(|_| "آدرس پراکسی نامعتبر است".to_string())?;
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|e| format!("خطا در ساخت کلاینت شبکه: {e}"))
}

fn parse_google_response(body: &str, lang: &'static str) -> CloudCandidate {
    let mut chunks = Vec::new();
    let mut conf_sum = 0.0f64;
    let mut conf_cnt = 0usize;

    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        let Some(results) = v.get("result").and_then(|r| r.as_array()) else {
            continue;
        };
        for item in results {
            let Some(alt) = item
                .get("alternative")
                .and_then(|a| a.as_array())
                .and_then(|a| a.first())
            else {
                continue;
            };
            let Some(transcript) = alt.get("transcript").and_then(|t| t.as_str()) else {
                continue;
            };
            let t = transcript.trim();
            if !t.is_empty() {
                chunks.push(t.to_string());
                if let Some(c) = alt.get("confidence").and_then(|c| c.as_f64()) {
                    conf_sum += c;
                    conf_cnt += 1;
                }
            }
        }
    }

    let joined = chunks.join(" ");
    let avg_conf = if conf_cnt > 0 {
        conf_sum / conf_cnt as f64
    } else {
        0.0
    };
    CloudCandidate {
        text: if lang == "fa-IR" {
            text::normalize_persian(&joined)
        } else {
            text::clean_whitespace(&joined)
        },
        confidence: avg_conf,
        lang,
    }
}

fn recognize_one(
    client: &reqwest::blocking::Client,
    endpoint: &str,
    key: &str,
    pcm_bytes: &[u8],
    lang: &'static str,
) -> Result<CloudCandidate, String> {
    let sep = if endpoint.contains('?') { '&' } else { '?' };
    let url = format!(
        "{endpoint}{sep}output=json&lang={lang}&key={key}&maxAlternatives=1&client=chromium"
    );

    for attempt in 0..2 {
        let resp = client
            .post(&url)
            .header("Content-Type", "audio/l16; rate=16000; channels=1")
            .body(pcm_bytes.to_vec())
            .send();
        match resp {
            Ok(r) => {
                let status = r.status();
                if !status.is_success() {
                    let msg = match status.as_u16() {
                        400 => "درخواست نامعتبر به سرور ابری (400)".to_string(),
                        401 | 403 => "کلید API ابری نامعتبر یا مسدود است".to_string(),
                        429 => "محدودیت تعداد درخواست API ابری (429)".to_string(),
                        code => format!("خطای سرور ابری ({code})"),
                    };
                    return Err(msg);
                }
                let body = r.text().unwrap_or_default();
                return Ok(parse_google_response(&body, lang));
            }
            Err(e) => {
                if attempt == 0 {
                    std::thread::sleep(Duration::from_millis(350));
                    continue;
                }
                if e.is_timeout() {
                    return Err("زمان درخواست ابری تمام شد (Timeout)".to_string());
                }
                return Err("عدم دسترسی به اینترنت یا پراکسی".to_string());
            }
        }
    }
    Err("تبدیل ابری ناموفق بود".to_string())
}

pub fn recognize(samples_16k: &[f32], cfg: &Settings) -> Result<RecognitionOutput, String> {
    let key = cfg.effective_api_key().ok_or_else(|| {
        "برای موتور ابری، کلید API را در تنظیمات یا فایل settings.json وارد کنید".to_string()
    })?;
    let endpoint = cfg.effective_cloud_endpoint();
    let client = build_client(&cfg.proxy_url)?;
    let pcm_bytes = audio::f32_to_pcm16_le(samples_16k);

    let chosen = match cfg.lang_mode {
        1 => recognize_one(&client, endpoint, &key, &pcm_bytes, "fa-IR")?,
        2 => recognize_one(&client, endpoint, &key, &pcm_bytes, "en-US")?,
        _ => {
            // ارسال موازی فارسی و انگلیسی برای نصف کردن زمان انتظار
            let (fa_res, en_res) = std::thread::scope(|s| {
                let fa_h = s.spawn(|| recognize_one(&client, endpoint, &key, &pcm_bytes, "fa-IR"));
                let en_h = s.spawn(|| recognize_one(&client, endpoint, &key, &pcm_bytes, "en-US"));
                (
                    fa_h.join()
                        .unwrap_or_else(|_| Err("خطای داخلی در درخواست فارسی".to_string())),
                    en_h.join()
                        .unwrap_or_else(|_| Err("خطای داخلی در درخواست انگلیسی".to_string())),
                )
            });

            match (fa_res, en_res) {
                (Ok(fa), Ok(en)) => {
                    let fa_empty = fa.text.is_empty();
                    let en_empty = en.text.is_empty();
                    if fa_empty && !en_empty {
                        en
                    } else if en_empty && !fa_empty {
                        fa
                    } else if text::has_persian_script(&fa.text)
                        && (en.confidence <= fa.confidence + 0.08 || en.confidence == 0.0)
                    {
                        fa
                    } else if !en_empty {
                        en
                    } else {
                        fa
                    }
                }
                (Ok(fa), Err(_)) if !fa.text.is_empty() => fa,
                (Err(_), Ok(en)) if !en.text.is_empty() => en,
                (Err(e), _) => return Err(e),
                (_, Err(e)) => return Err(e),
            }
        }
    };

    Ok(RecognitionOutput {
        text: chosen.text,
        engine: "cloud",
        lang: if chosen.lang == "en-US" {
            "en".to_string()
        } else {
            "fa".to_string()
        },
    })
}
