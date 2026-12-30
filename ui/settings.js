const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

let curSettings = {};
let selectedEngine = "local";
let selectedTheme = 0;

function $(id) {
  return document.getElementById(id);
}

function toast(msg, isErr = false) {
  const el = $("toast");
  el.textContent = msg;
  el.classList.toggle("err", isErr);
  if (msg) {
    setTimeout(() => {
      if (el.textContent === msg) el.textContent = "";
    }, 3200);
  }
}

function fmtSize(bytes) {
  if (!bytes) return "—";
  const mb = bytes / (1024 * 1024);
  if (mb >= 1) return mb.toFixed(1) + " MB";
  return Math.round(bytes / 1024) + " KB";
}

function applyTheme(theme) {
  selectedTheme = Number(theme) || 0;
  document.body.className = selectedTheme > 0 ? "theme-" + selectedTheme : "";
  document.querySelectorAll(".swatch").forEach(btn => {
    btn.classList.toggle("active", Number(btn.dataset.theme) === selectedTheme);
  });
}

function applyEngine(engine) {
  selectedEngine = engine === "cloud" ? "cloud" : "local";
  $("eng-local").classList.toggle("active", selectedEngine === "local");
  $("eng-cloud").classList.toggle("active", selectedEngine === "cloud");
}

function setupTabs() {
  document.querySelectorAll(".tab").forEach(tab => {
    tab.addEventListener("click", () => {
      const target = tab.dataset.tab;
      document.querySelectorAll(".tab").forEach(t => t.classList.toggle("active", t === tab));
      document.querySelectorAll(".panel").forEach(p => p.classList.toggle("active", p.dataset.panel === target));
      if (target === "history") {
        loadHistory();
        loadRuntimeInfo();
      } else if (target === "engine") {
        loadModelsStatus();
      }
    });
  });
}

function fillSettings(s) {
  curSettings = s || {};
  applyEngine(s.engine);
  applyTheme(s.theme_id);

  [
    "hotkey",
    "lang_mode",
    "local_beam",
    "local_threads",
    "pill_pos",
    "custom_api_key",
    "proxy_url",
    "cloud_endpoint",
    "mic_gain_pct",
    "paste_delay_ms",
    "clipboard_restore_delay_ms",
    "snippets"
  ].forEach(k => {
    const el = $(k);
    if (el && s[k] !== undefined && s[k] !== null) el.value = s[k];
  });

  $("hotkey_mode").value = s.hotkey_mode ? s.hotkey_mode : "auto";
  $("mic-gain-val").textContent = (s.mic_gain_pct ?? 100) + "%";

  [
    "use_tinypar",
    "preload_model",
    "cloud_fallback",
    "show_pill",
    "auto_paste",
    "preserve_clipboard",
    "direct_type",
    "privacy_mode"
  ].forEach(k => {
    const el = $(k);
    if (el) el.checked = !!s[k];
  });

  $("stat-words").textContent = Number(s.total_words || 0).toLocaleString("fa-IR");
  $("stat-requests").textContent = Number(s.total_requests || 0).toLocaleString("fa-IR");

  const micSel = $("input_device");
  if (micSel && s.input_device) {
    const exists = Array.from(micSel.options).some(o => o.value === s.input_device);
    if (!exists) {
      const opt = document.createElement("option");
      opt.value = s.input_device;
      opt.textContent = s.input_device + " (فعلی)";
      micSel.appendChild(opt);
    }
    micSel.value = s.input_device;
  }
}

async function loadMics() {
  const micSel = $("input_device");
  const keep = curSettings.input_device || micSel.value || "";
  micSel.innerHTML = "";
  const defOpt = document.createElement("option");
  defOpt.value = "";
  defOpt.textContent = "میکروفون پیش‌فرض سیستم";
  micSel.appendChild(defOpt);
  try {
    const list = await invoke("list_input_devices");
    list.forEach(name => {
      const opt = document.createElement("option");
      opt.value = name;
      opt.textContent = name;
      micSel.appendChild(opt);
    });
    if (keep) {
      const exists = Array.from(micSel.options).some(o => o.value === keep);
      if (!exists) {
        const opt = document.createElement("option");
        opt.value = keep;
        opt.textContent = keep + " (ذخیره‌شده)";
        micSel.appendChild(opt);
      }
      micSel.value = keep;
    }
  } catch (e) {
    toast("خطا در دریافت لیست میکروفون‌ها", true);
  }
}

async function loadModelsStatus() {
  const list = $("models-list");
  try {
    const st = await invoke("get_models_status");
    $("models-dir-path").textContent = st.dir;
    list.innerHTML = "";
    st.files.forEach(f => {
      const row = document.createElement("div");
      row.className = "model-row";
      const left = document.createElement("span");
      left.className = "m-name";
      left.textContent = f.label;
      const right = document.createElement("span");
      const size = document.createElement("span");
      size.className = "m-size";
      size.dir = "ltr";
      size.textContent = f.exists ? fmtSize(f.size_bytes) : "";
      const badge = document.createElement("span");
      if (f.exists) {
        badge.className = "badge ok";
        badge.textContent = "آماده";
      } else if (f.required) {
        badge.className = "badge err";
        badge.textContent = "موجود نیست";
      } else {
        badge.className = "badge muted";
        badge.textContent = "اختیاری";
      }
      right.appendChild(size);
      right.appendChild(badge);
      row.appendChild(left);
      row.appendChild(right);
      list.appendChild(row);
    });
  } catch (e) {
    list.innerHTML = `<div class="empty-msg">خطا در بررسی وضعیت مدل‌ها</div>`;
  }
}

async function loadRuntimeInfo() {
  try {
    const info = await invoke("get_runtime_info");
    $("version-badge").textContent = "نسخه " + info.version;
    $("config-path").textContent = info.config_path;
    $("models-dir-path").textContent = info.models_dir;
    $("env-engine-note").classList.toggle("hidden", !info.engine_from_env);
    $("wayland-note").classList.toggle("hidden", !info.is_wayland);
    $("env-key-badge").textContent = info.has_env_api_key ? "VOICETYPER_API_KEY فعال" : "";
  } catch (_) {}
}

async function loadHistory() {
  const container = $("history-list");
  try {
    const items = await invoke("get_history");
    container.innerHTML = "";
    if (!items.length) {
      container.innerHTML = `<div class="empty-msg">هنوز موردی در تاریخچه ثبت نشده است.</div>`;
      return;
    }
    items.forEach(item => {
      const box = document.createElement("div");
      box.className = "history-item";
      const txt = document.createElement("div");
      txt.className = "hi-text";
      txt.textContent = item.text;
      const meta = document.createElement("div");
      meta.className = "hi-meta";
      const engLabel = item.engine === "cloud" ? "ابری" : "آفلاین";
      const langLabel = item.lang === "en" ? "انگلیسی" : "فارسی";
      const timeStr = item.timestamp
        ? new Date(item.timestamp * 1000).toLocaleTimeString("fa-IR", { hour: "2-digit", minute: "2-digit" })
        : "";
      const info = document.createElement("span");
      info.textContent = `${engLabel} · ${langLabel}${timeStr ? " · " + timeStr : ""}`;
      const copyBtn = document.createElement("button");
      copyBtn.type = "button";
      copyBtn.className = "mini-btn";
      copyBtn.textContent = "کپی";
      copyBtn.addEventListener("click", async () => {
        try {
          await navigator.clipboard.writeText(item.text);
          toast("متن کپی شد");
        } catch (_) {
          toast("کپی ناموفق بود", true);
        }
      });
      meta.appendChild(info);
      meta.appendChild(copyBtn);
      box.appendChild(txt);
      box.appendChild(meta);
      container.appendChild(box);
    });
  } catch (_) {
    container.innerHTML = `<div class="empty-msg">خطا در خواندن تاریخچه</div>`;
  }
}

async function save() {
  const modeVal = $("hotkey_mode").value;
  const next = {
    ...curSettings,
    engine: selectedEngine,
    cloud_fallback: $("cloud_fallback").checked,
    hotkey: $("hotkey").value,
    hotkey_mode: modeVal === "auto" ? null : modeVal,
    lang_mode: Number($("lang_mode").value),
    local_beam: Number($("local_beam").value),
    local_threads: Number($("local_threads").value),
    preload_model: $("preload_model").checked,
    use_tinypar: $("use_tinypar").checked,
    input_device: $("input_device").value,
    show_pill: $("show_pill").checked,
    auto_paste: $("auto_paste").checked,
    preserve_clipboard: $("preserve_clipboard").checked,
    direct_type: $("direct_type").checked,
    privacy_mode: $("privacy_mode").checked,
    pill_pos: Number($("pill_pos").value),
    theme_id: selectedTheme,
    mic_gain_pct: Number($("mic_gain_pct").value),
    paste_delay_ms: Number($("paste_delay_ms").value) || 120,
    clipboard_restore_delay_ms: Number($("clipboard_restore_delay_ms").value) || 600,
    custom_api_key: $("custom_api_key").value.trim(),
    cloud_endpoint: $("cloud_endpoint").value.trim(),
    proxy_url: $("proxy_url").value.trim(),
    snippets: $("snippets").value
  };
  try {
    const saved = await invoke("save_settings", { newSettings: next });
    curSettings = saved;
    $("stat-words").textContent = Number(saved.total_words || 0).toLocaleString("fa-IR");
    $("stat-requests").textContent = Number(saved.total_requests || 0).toLocaleString("fa-IR");
    toast("تنظیمات ذخیره شد");
    await loadModelsStatus();
    await loadRuntimeInfo();
  } catch (e) {
    toast(String(e || "خطا در ذخیره تنظیمات"), true);
  }
}

document.addEventListener("DOMContentLoaded", async () => {
  setupTabs();
  $("eng-local").addEventListener("click", () => applyEngine("local"));
  $("eng-cloud").addEventListener("click", () => applyEngine("cloud"));
  document.querySelectorAll(".swatch").forEach(btn => {
    btn.addEventListener("click", () => applyTheme(btn.dataset.theme));
  });
  $("mic_gain_pct").addEventListener("input", e => {
    $("mic-gain-val").textContent = e.target.value + "%";
  });
  $("toggle-key").addEventListener("click", () => {
    const inp = $("custom_api_key");
    const isPwd = inp.type === "password";
    inp.type = isPwd ? "text" : "password";
    $("toggle-key").textContent = isPwd ? "مخفی" : "نمایش";
  });
  $("refresh-models").addEventListener("click", loadModelsStatus);
  $("refresh-mics").addEventListener("click", loadMics);
  $("open-models-dir").addEventListener("click", () => invoke("open_models_dir"));
  $("open-config-dir").addEventListener("click", () => invoke("open_config_dir"));
  $("clear-history").addEventListener("click", () => invoke("clear_history"));
  $("quick-rec").addEventListener("click", () => invoke("toggle_recording"));
  $("close-x").addEventListener("click", () => invoke("close_settings"));
  $("cancel").addEventListener("click", () => invoke("close_settings"));
  $("save").addEventListener("click", save);

  const settings = await invoke("get_settings");
  fillSettings(settings);
  await Promise.all([loadMics(), loadModelsStatus(), loadRuntimeInfo(), loadHistory()]);

  listen("settings-updated", e => fillSettings(e.payload));
  listen("history-updated", () => loadHistory());
});
