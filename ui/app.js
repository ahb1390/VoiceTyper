const { listen } = window.__TAURI__.event;
const { invoke } = window.__TAURI__.core;

const island = document.getElementById("island");
const glow = document.getElementById("glow");
const bars = Array.from(document.querySelectorAll("#bars i"));
const recTime = document.getElementById("rec-time");
const loadMsg = document.getElementById("load-msg");
const procMsg = document.getElementById("proc-msg");
const procChip = document.getElementById("proc-chip");
const doneMsg = document.getElementById("done-msg");
const errMsg = document.getElementById("err-msg");
const errView = document.getElementById("err-view");

let recStart = 0;
let timerId = null;
let hideId = null;
let currentTheme = 0;

function applyTheme(theme) {
  if (typeof theme === "number" && Number.isFinite(theme)) {
    currentTheme = theme;
  }
  document.body.className = currentTheme > 0 ? "theme-" + currentTheme : "";
}

function setView(name) {
  document.querySelectorAll(".view").forEach(v => {
    v.classList.toggle("on", v.dataset.view === name);
  });
}

function showState(payload) {
  const { state, msg, theme, engine } = payload || {};
  clearTimeout(hideId);
  clearInterval(timerId);
  applyTheme(theme);

  if (state === "hidden") {
    island.classList.remove("show");
    glow.classList.remove("on", "err", "done");
    hideId = setTimeout(() => invoke("hide_pill_window"), 230);
    return;
  }

  island.className = "show " + state;
  glow.className =
    state === "error" ? "on err" :
    state === "done" ? "on done" : "on";
  setView(state);

  if (state === "recording") {
    recStart = performance.now();
    recTime.textContent = "0.0s";
    timerId = setInterval(() => {
      recTime.textContent = ((performance.now() - recStart) / 1000).toFixed(1) + "s";
    }, 100);
  } else if (state === "loading") {
    loadMsg.textContent = msg || "در حال بارگذاری مدل...";
  } else if (state === "processing") {
    procMsg.textContent = msg || "در حال تبدیل...";
    procChip.textContent = engine === "cloud" ? "ابری" : "آفلاین";
  } else if (state === "done") {
    doneMsg.textContent = msg || "انجام شد";
    hideId = setTimeout(() => showState({ state: "hidden" }), 1600);
  } else if (state === "error") {
    errMsg.textContent = msg || "خطا در پردازش";
    hideId = setTimeout(() => showState({ state: "hidden" }), 4200);
  }
}

errView.addEventListener("click", () => invoke("retry_last"));

listen("pill-state", (e) => showState(e.payload));

listen("audio-level", (e) => {
  const lvl = Math.max(0.1, e.payload || 0);
  const t = performance.now() * 0.012;
  bars.forEach((b, i) => {
    const wave = 0.38 + 0.62 * Math.abs(Math.sin(t + i * 0.85));
    b.style.height = Math.round(4 + 17 * lvl * wave) + "px";
  });
});

invoke("get_settings").then(s => {
  if (s && typeof s.theme_id === "number") applyTheme(s.theme_id);
}).catch(() => {});
