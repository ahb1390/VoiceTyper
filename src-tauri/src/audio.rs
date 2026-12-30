use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use tauri::{AppHandle, Emitter};

pub const TARGET_SAMPLE_RATE: u32 = 16_000;

#[derive(Clone)]
pub struct CapturedAudio {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

pub struct AudioSession {
    stop: Arc<AtomicBool>,
    samples: Arc<Mutex<Vec<f32>>>,
    sample_rate: u32,
    worker: Option<JoinHandle<()>>,
    error: Arc<Mutex<Option<String>>>,
}

impl AudioSession {
    pub fn stop(mut self) -> Result<CapturedAudio, String> {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        let samples = self
            .samples
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if samples.is_empty() {
            if let Some(err) = self.error.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                return Err(err);
            }
        }
        Ok(CapturedAudio {
            samples,
            sample_rate: self.sample_rate,
        })
    }
}

pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    let Ok(devices) = host.input_devices() else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for dev in devices {
        if let Ok(name) = dev.name() {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

fn find_input_device(preferred: &str) -> Option<cpal::Device> {
    let host = cpal::default_host();
    if !preferred.trim().is_empty() {
        if let Ok(mut devices) = host.input_devices() {
            if let Some(dev) = devices.find(|d| d.name().ok().as_deref() == Some(preferred)) {
                return Some(dev);
            }
        }
    }
    host.default_input_device()
}

fn build_mono_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    buf_ref: Arc<Mutex<Vec<f32>>>,
    err_ref: Arc<Mutex<Option<String>>>,
    app: AppHandle,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let mut last_emit = Instant::now() - Duration::from_millis(100);
    let err_cb_ref = Arc::clone(&err_ref);
    device.build_input_stream(
        config,
        move |data: &[T], _| {
            let frames = data.len() / channels.max(1);
            if frames == 0 {
                return;
            }
            let mut peak = 0.0f32;
            if let Ok(mut buf) = buf_ref.lock() {
                buf.reserve(frames);
                for f in 0..frames {
                    let base = f * channels;
                    let mut sum = 0.0f32;
                    for c in 0..channels {
                        sum += f32::from_sample(data[base + c]);
                    }
                    let mono = (sum / channels as f32).clamp(-1.0, 1.0);
                    peak = peak.max(mono.abs());
                    buf.push(mono);
                }
            }
            if last_emit.elapsed() >= Duration::from_millis(40) {
                last_emit = Instant::now();
                let lvl = (peak * 2.8).min(1.0);
                let _ = app.emit("audio-level", lvl);
            }
        },
        move |err| {
            if let Ok(mut slot) = err_cb_ref.lock() {
                *slot = Some(format!("خطای استریم میکروفون: {err}"));
            }
        },
        None,
    )
}

pub fn start_capture(app: AppHandle, preferred_device: &str) -> Result<AudioSession, String> {
    let device = find_input_device(preferred_device)
        .ok_or_else(|| "هیچ میکروفونی پیدا نشد".to_string())?;
    let default_cfg = device
        .default_input_config()
        .map_err(|e| format!("خطا در خواندن تنظیمات میکروفون: {e}"))?;

    let sample_format = default_cfg.sample_format();
    let sample_rate = default_cfg.sample_rate().0;
    let channels = (default_cfg.channels() as usize).max(1);
    let stream_cfg: cpal::StreamConfig = default_cfg.into();

    let stop = Arc::new(AtomicBool::new(false));
    let samples = Arc::new(Mutex::new(Vec::<f32>::with_capacity(sample_rate as usize * 6)));
    let error = Arc::new(Mutex::new(None::<String>));

    let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);

    let stop_c = Arc::clone(&stop);
    let samples_c = Arc::clone(&samples);
    let error_c = Arc::clone(&error);

    let worker = std::thread::spawn(move || {
        let stream_res = match sample_format {
            SampleFormat::F32 => build_mono_stream::<f32>(
                &device,
                &stream_cfg,
                channels,
                Arc::clone(&samples_c),
                Arc::clone(&error_c),
                app.clone(),
            ),
            SampleFormat::I16 => build_mono_stream::<i16>(
                &device,
                &stream_cfg,
                channels,
                Arc::clone(&samples_c),
                Arc::clone(&error_c),
                app.clone(),
            ),
            SampleFormat::U16 => build_mono_stream::<u16>(
                &device,
                &stream_cfg,
                channels,
                Arc::clone(&samples_c),
                Arc::clone(&error_c),
                app.clone(),
            ),
            SampleFormat::I32 => build_mono_stream::<i32>(
                &device,
                &stream_cfg,
                channels,
                Arc::clone(&samples_c),
                Arc::clone(&error_c),
                app.clone(),
            ),
            SampleFormat::F64 => build_mono_stream::<f64>(
                &device,
                &stream_cfg,
                channels,
                Arc::clone(&samples_c),
                Arc::clone(&error_c),
                app.clone(),
            ),
            other => {
                let msg = format!("فرمت صوتی میکروفون پشتیبانی نمی‌شود ({other:?})");
                if let Ok(mut slot) = error_c.lock() {
                    *slot = Some(msg.clone());
                }
                let _ = ready_tx.send(Err(msg));
                return;
            }
        };

        let stream = match stream_res {
            Ok(s) => s,
            Err(e) => {
                let msg = format!("خطا در بازکردن میکروفون: {e}");
                if let Ok(mut slot) = error_c.lock() {
                    *slot = Some(msg.clone());
                }
                let _ = ready_tx.send(Err(msg));
                return;
            }
        };

        if let Err(e) = stream.play() {
            let msg = format!("خطا در شروع ضبط صدا: {e}");
            if let Ok(mut slot) = error_c.lock() {
                *slot = Some(msg.clone());
            }
            let _ = ready_tx.send(Err(msg));
            return;
        }

        let _ = ready_tx.send(Ok(()));
        while !stop_c.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(20));
        }
        drop(stream);
    });

    match ready_rx.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(())) => Ok(AudioSession {
            stop,
            samples,
            sample_rate,
            worker: Some(worker),
            error,
        }),
        Ok(Err(msg)) => {
            stop.store(true, Ordering::SeqCst);
            let _ = worker.join();
            Err(msg)
        }
        Err(_) => {
            stop.store(true, Ordering::SeqCst);
            Err("میکروفون در زمان مقرر پاسخ نداد".to_string())
        }
    }
}

/// تبدیل صدای خام میکروفون به 16kHz مونو همراه با اعمال تقویت (Gain) و فیلتر Anti-Aliasing
pub fn prepare_16k(audio: &CapturedAudio, gain_pct: u16) -> Vec<f32> {
    if audio.samples.is_empty() {
        return Vec::new();
    }
    let resampled = if audio.sample_rate == TARGET_SAMPLE_RATE {
        audio.samples.clone()
    } else if tinyasr::lid::RATES.contains(&audio.sample_rate) {
        let out = tinyasr::lid::resample(&audio.samples, audio.sample_rate, TARGET_SAMPLE_RATE);
        if out.is_empty() {
            linear_resample(&audio.samples, audio.sample_rate, TARGET_SAMPLE_RATE)
        } else {
            out
        }
    } else {
        linear_resample(&audio.samples, audio.sample_rate, TARGET_SAMPLE_RATE)
    };

    let mult = (gain_pct.clamp(50, 300) as f32) / 100.0;
    if (mult - 1.0).abs() < 0.01 {
        resampled
    } else {
        resampled
            .into_iter()
            .map(|s| (s * mult).clamp(-1.0, 1.0))
            .collect()
    }
}

fn linear_resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if input.is_empty() || from == 0 || to == 0 {
        return Vec::new();
    }
    let ratio = from as f64 / to as f64;
    let out_len = ((input.len() as f64) / ratio) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = pos.floor() as usize;
        let frac = (pos - idx as f64) as f32;
        let a = input.get(idx).copied().unwrap_or(0.0);
        let b = input.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

pub fn f32_to_pcm16_le(samples: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes
}
