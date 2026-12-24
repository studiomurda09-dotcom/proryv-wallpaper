"use strict";

const T = window.__TAURI__;
const invoke = T ? T.core.invoke : mockInvoke;
const listen = T ? T.event.listen : async () => () => {};
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

const ICON = {
  x: '<svg class="i" viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg>',
  plus: '<svg class="i" viewBox="0 0 24 24"><path d="M12 5v14M5 12h14"/></svg>',
  tune: '<svg class="i" viewBox="0 0 24 24"><path d="M4 8h9M19 8h1M4 16h1M11 16h9"/><circle cx="16" cy="8" r="2.6"/><circle cx="8" cy="16" r="2.6"/></svg>',
  image: '<svg class="i" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 16l5-5 4 4 3-3 6 6"/></svg>',
  video: '<svg class="i" viewBox="0 0 24 24"><rect x="3" y="5" width="13" height="14" rx="2"/><path d="M16 10l5-3v10l-5-3"/></svg>',
};

function fmtMB(b) {
  const mb = b / 1048576;
  return mb.toLocaleString(LOC, { maximumFractionDigits: mb < 10 ? 1 : 0 });
}
const kindOf = (p) => {
  const e = (p.split(".").pop() || "").toLowerCase();
  if (e === "gif") return "gif";
  if (["mp4", "m4v", "mov", "webm", "mkv", "avi", "wmv"].includes(e)) return "video";
  if (["jpg", "jpeg", "jfif", "png", "bmp", "webp", "tif", "tiff", "heic", "avif"].includes(e)) return "image";
  return "";
};
const baseName = (p) => p.split(/[\\/]/).pop();

function toast(text) {
  const t = $("#toast");
  t.textContent = text;
  t.classList.remove("hidden");
  clearTimeout(toast.t);
  toast.t = setTimeout(() => t.classList.add("hidden"), 2600);
}

function ask(title, text, ok = "Да", danger = false, cancel = "Отмена") {
  return new Promise((resolve) => {
    $("#mTitle").textContent = title;
    $("#mText").textContent = text;
    $("#mOk").textContent = ok;
    $("#mCancel").textContent = cancel;
    $("#mOk").className = "btn " + (danger ? "danger" : "primary");
    $("#modal").classList.remove("hidden");
    const done = (v) => { $("#modal").classList.add("hidden"); resolve(v); };
    $("#mOk").onclick = () => done(true);
    $("#mCancel").onclick = () => done(false);
  });
}

/* ---------- Окно и навигация ---------- */
if (T) {
  const w = T.window.getCurrentWindow();
  $("#btnMin").onclick = () => w.minimize();
  $("#btnClose").onclick = () => w.close();
  T.app.getVersion().then((v) => ($("#ver").textContent = $("#aboutVer").textContent = "v" + v));
}

document.querySelectorAll(".sidebar a").forEach((a) => (a.onclick = () => show(a.dataset.page)));
function show(page) {
  document.querySelectorAll(".sidebar a").forEach((a) => a.classList.toggle("active", a.dataset.page === page));
  document.querySelectorAll(".page").forEach((p) => p.classList.toggle("active", p.id === "page-" + page));
}

/* ---------- Волны и подсказки (как в Proryv) ---------- */
(function waves() {
  let d = "";
  for (let i = 0; i < 28; i++) {
    const o = i * 5.5;
    d += `<path d="M-20 ${200 + o * 0.4} C 110 ${120 + o}, 230 ${300 - o * 0.6}, 540 ${90 + o * 1.1}" stroke-opacity="${(0.05 + i * 0.006).toFixed(3)}"/>`;
  }
  document.querySelectorAll(".waves").forEach((w) => (w.innerHTML = d));
})();

const TIPS = [
  "Во время игры обои стоят на паузе и не занимают память.",
  "Окно настроек можно закрыть — обои продолжат работать из трея.",
  "Видео декодирует видеокарта, процессор почти не нагружается.",
  "Картинка в обоях не занимает процессор, а памяти ей нужно около 8 МБ на экран Full HD.",
  "Бесплатно навсегда: без рекламы, телеметрии и платных версий. Открытый код.",
];
let tipIdx = 0;
$("#dots").innerHTML = TIPS.map(() => "<span></span>").join("");
function showTip() {
  const p = $("#tip");
  p.style.opacity = 0;
  setTimeout(() => {
    p.textContent = TIPS[tipIdx];
    p.style.opacity = 1;
    document.querySelectorAll("#dots span").forEach((s, i) => s.classList.toggle("on", i === tipIdx));
    tipIdx = (tipIdx + 1) % TIPS.length;
  }, 250);
}
showTip();
setInterval(showTip, 6000);

/* ---------- Мониторы и список обоев ---------- */
let settings = null;
let monitors = [];
let current = "all"; // какой экран сейчас редактируем
let info = { running: false, memory: 0, cpu: 0, status: null };
const thumbs = new Map();

let part = "day"; // какой список правим в режиме «день и ночь»

function screenId() {
  return settings.same_on_all ? "all" : current;
}
/* Что движок показывает на экране сейчас: та же логика, что в settings.rs, files_for. */
const activeFiles = (s) => (settings.day_night && isNight(new Date().getHours()) && (s.night_files || []).length ? s.night_files : s.files);
const listKey = () => (settings.day_night && part === "night" ? "night_files" : "files");
function filesOf(id) {
  const s = settings.screens.find((x) => x.id === id);
  return (s && s[listKey()]) || [];
}
function setFiles(id, files) {
  let s = settings.screens.find((x) => x.id === id);
  if (!s) settings.screens.push((s = { id, files: [], night_files: [] }));
  s[listKey()] = files;
  const used = new Set(settings.screens.flatMap((x) => [...x.files, ...(x.night_files || [])]));
  for (const f of Object.keys(settings.file_opts)) if (!used.has(f)) delete settings.file_opts[f];
  saveSoon(0);
  renderWalls();
}

/* Та же формула, что в движке (settings.rs, is_night). */
function isNight(hour) {
  const d = settings.day_from, n = settings.night_from;
  if (d === n) return false;
  return n > d ? hour >= n || hour < d : hour >= n && hour < d;
}
const hh = (h) => String(h).padStart(2, "0") + ":00";
document.querySelectorAll("select.hours").forEach((s) => (s.innerHTML = Array.from({ length: 24 }, (_, h) => `<option value="${h}">${hh(h)}</option>`).join("")));
$("#dnSeg").onclick = (e) => {
  if (!e.target.dataset.dn) return;
  part = e.target.dataset.dn;
  renderWalls();
};

function renderDayNight() {
  const on = settings.day_night;
  $("#dnBlock").classList.toggle("hidden", !on);
  $("#dayRow").classList.toggle("off", !on);
  $("#nightRow").classList.toggle("off", !on);
  if (!on) return;
  document.querySelectorAll("#dnSeg button").forEach((b) => b.classList.toggle("on", b.dataset.dn === part));
  const night = isNight(new Date().getHours());
  $("#dnNow").textContent = night
    ? L(`Сейчас ночь · день с ${hh(settings.day_from)}`, `Night now · day from ${hh(settings.day_from)}`)
    : L(`Сейчас день · ночь с ${hh(settings.night_from)}`, `Day now · night from ${hh(settings.night_from)}`);
}

function renderMonitors() {
  $("#monBlock").classList.toggle("hidden", monitors.length < 2);
  if (monitors.length < 2) return;
  const box = $("#monitors");
  const minX = Math.min(...monitors.map((m) => m.x)), minY = Math.min(...monitors.map((m) => m.y));
  const maxX = Math.max(...monitors.map((m) => m.x + m.w)), maxY = Math.max(...monitors.map((m) => m.y + m.h));
  const k = Math.min((box.clientWidth - 24) / (maxX - minX), 126 / (maxY - minY));
  const ox = (box.clientWidth - (maxX - minX) * k) / 2;
  box.innerHTML = monitors.map((m, i) => {
    const on = !settings.same_on_all && m.id === current;
    const first = filesOf(settings.same_on_all ? "all" : m.id)[0];
    const bg = first && thumbs.get(first) ? `background-image:url('${thumbs.get(first)}')` : "";
    return `<button class="mon ${on ? "on" : ""}" data-id="${esc(m.id)}" style="left:${ox + (m.x - minX) * k}px;top:${12 + (m.y - minY) * k}px;width:${m.w * k - 4}px;height:${m.h * k - 4}px;${bg}">
      <span>${i + 1}<small>${m.w}×${m.h}${m.primary ? " · " + L("главный", "main") : ""}</small></span></button>`;
  }).join("");
  box.querySelectorAll(".mon").forEach((b) => (b.onclick = () => {
    if (settings.same_on_all) setSetting("same_on_all", false);
    current = b.dataset.id;
    renderWalls();
  }));
}

function statusFor(id) {
  const st = info.status;
  if (!st) return null;
  return id === "all" ? st.screens[0] : st.screens.find((s) => s.id === id);
}

/* Почему файл не открылся: коды приходят из engine/fail.rs. */
const WHY = {
  missing: ["файл не найден. Если он на внешнем диске, обои вернутся сами, когда диск появится", "file not found. If it's on an external drive, the wallpaper comes back once the drive is connected"],
  denied: ["Windows не разрешает открыть этот файл", "Windows doesn't allow opening this file"],
  busy: ["файл занят другой программой", "the file is in use by another program"],
  codec: ["в Windows нет кодека для такого файла", "Windows has no codec for this file"],
  heif: ["в Windows нет кодека для HEIC и AVIF. Он бесплатно ставится из Microsoft Store: «Расширения для изображений HEIF»", "Windows has no codec for HEIC and AVIF. It's free in the Microsoft Store: “HEIF Image Extensions”"],
  broken: ["файл повреждён или его формат Windows не знает", "the file is damaged or its format is unknown to Windows"],
  memory: ["не хватило памяти", "not enough memory"],
  gpu: ["не ответила видеокарта. Обновите её драйвер или перезапустите обои", "the graphics card didn't respond. Update its driver or restart the wallpaper"],
  other: ["Windows не смогла открыть файл", "Windows couldn't open the file"],
};
function whyText(f) {
  const code = info.status && info.status.errors && info.status.errors[f];
  if (!code) return "";
  return L(...(WHY[code === "codec" && /\.(heic|avif)$/i.test(f) ? "heif" : code] || WHY.other));
}
const cap = (s) => s && s[0].toUpperCase() + s.slice(1);

/** Что сейчас на экране и что не открылось. */
function paintTiles() {
  const now = statusFor(screenId());
  document.querySelectorAll("#playlist .tile[data-f]").forEach((t) => {
    t.classList.toggle("now", !!now && now.state !== "error" && now.file === t.dataset.f);
    const why = cap(whyText(t.dataset.f)), el = t.querySelector(".why");
    if (el.textContent !== why) el.textContent = why;
  });
}

function renderWalls() {
  if (drag && drag.on) return; // перерисуем, когда карточку отпустят
  renderMonitors();
  renderDayNight();
  const id = screenId();
  const files = filesOf(id);
  const idx = monitors.findIndex((m) => m.id === id);
  $("#plTitle").textContent = settings.same_on_all || monitors.length < 2 ? L("Ваши обои", "Your wallpapers") : L(`Обои монитора ${idx + 1}`, `Monitor ${idx + 1} wallpapers`);
  $("#playlist").innerHTML = files.map((f, i) => {
    const k = kindOf(f);
    const t = thumbs.get(f);
    const label = { image: L("фото", "image"), gif: "GIF", video: L("видео", "video") }[k] || "?";
    return `<div class="tile" data-i="${i}" data-f="${esc(f)}" title="${esc(f)}">
      <div class="th" style="${t ? `background-image:url('${t}')` : ""}">${t ? "" : k === "video" ? ICON.video : ICON.image}</div>
      <div class="meta" data-raw><span>${esc(baseName(f))}</span><b class="badge">${label}</b></div>
      <small class="why" data-raw></small>
      <button class="gear ${settings.file_opts[f] ? "on" : ""}" data-opt="${i}" title="Свои настройки">${ICON.tune}</button>
      <button class="x" data-del="${i}" title="Убрать">${ICON.x}</button></div>`;
  }).join("") + `<button class="tile add" id="tileAdd"><span>${ICON.plus}${L("Добавить", "Add")}</span></button>`;
  $("#tileAdd").onclick = addFiles;
  $("#playlist").querySelectorAll("[data-del]").forEach((b) => (b.onclick = (e) => {
    e.stopPropagation();
    const list = filesOf(id).slice();
    list.splice(Number(b.dataset.del), 1);
    setFiles(id, list);
  }));
  $("#playlist").querySelectorAll("[data-opt]").forEach((b) => (b.onclick = () => openOpts(filesOf(id)[Number(b.dataset.opt)])));
  paintTiles();
  files.forEach(loadThumb);
}

/* ---------- Порядок обоев: карточку тянут мышью ----------
   Не HTML5 drag-and-drop: в окне Tauri его забирает перетаскивание файлов. */
let drag = null; // { tile, x, y, on }
$("#playlist").addEventListener("pointerdown", (e) => {
  const tile = e.target.closest(".tile[data-i]");
  if (e.button || !tile || e.target.closest("button")) return;
  drag = { tile, x: e.clientX, y: e.clientY, on: false };
});
window.addEventListener("pointermove", (e) => {
  if (!drag) return;
  if (!drag.on) {
    if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 6) return;
    drag.on = true;
    drag.tile.classList.add("drag");
    $("#playlist").classList.add("dragging");
    $("#playlist").setPointerCapture(e.pointerId); // чтобы отпустить можно было и за окном
  }
  const box = $(".content"), r = box.getBoundingClientRect();
  if (e.clientY < r.top + 40) box.scrollTop -= 12;
  else if (e.clientY > r.bottom - 40) box.scrollTop += 12;
  const over = document.elementFromPoint(e.clientX, e.clientY)?.closest("#playlist .tile[data-i]");
  if (!over || over === drag.tile) return;
  const tiles = [...$("#playlist").children];
  if (tiles.indexOf(over) > tiles.indexOf(drag.tile)) over.after(drag.tile);
  else over.before(drag.tile);
});
function endDrag(save) {
  const was = drag;
  drag = null;
  if (!was || !was.on) return;
  $("#playlist").classList.remove("dragging");
  const files = filesOf(screenId());
  const order = [...document.querySelectorAll("#playlist .tile[data-i]")].map((t) => files[Number(t.dataset.i)]);
  if (save && order.some((f, i) => f !== files[i])) setFiles(screenId(), order);
  else renderWalls();
}
window.addEventListener("pointerup", () => endDrag(true));
window.addEventListener("pointercancel", () => endDrag(false));
window.addEventListener("keydown", (e) => e.key === "Escape" && endDrag(false));

/* ---------- Свои настройки одних обоев ---------- */
function openOpts(f) {
  const own = settings.file_opts[f] || {};
  const fillSelect = (sel, key) => {
    const all = [...$(`[data-setting="${key}"]`).options];
    const common = all.find((o) => o.value === String(settings[key]));
    sel.innerHTML = `<option value="">${esc(L("Как у всех", "Same as all"))}${common ? ": " + esc(common.textContent) : ""}</option>` + all.map((o) => `<option value="${o.value}">${esc(o.textContent)}</option>`).join("");
    sel.value = own[key] ?? "";
  };
  fillSelect($("#optFill"), "fill");
  fillSelect($("#optSpeed"), "speed");
  $("#optSpeedRow").classList.toggle("hidden", kindOf(f) !== "video");
  $("#optName").textContent = baseName(f);
  $("#optModal").classList.remove("hidden");
  const save = () => {
    const o = {};
    if ($("#optFill").value) o.fill = $("#optFill").value;
    if ($("#optSpeed").value) o.speed = Number($("#optSpeed").value);
    if (Object.keys(o).length) settings.file_opts[f] = o;
    else delete settings.file_opts[f];
    saveSoon(0);
    renderWalls();
  };
  $("#optFill").onchange = $("#optSpeed").onchange = save;
}
const closeOpts = () => $("#optModal").classList.add("hidden");
$("#optOk").onclick = closeOpts;
$("#optModal").onclick = (e) => e.target === $("#optModal") && closeOpts();

async function loadThumb(f) {
  if (thumbs.has(f)) return;
  thumbs.set(f, "");
  const url = await invoke("thumbnail", { path: f }).catch(() => null);
  if (!url) return;
  thumbs.set(f, url);
  clearTimeout(loadThumb.t);
  loadThumb.t = setTimeout(renderWalls, 60);
}

function addPaths(paths) {
  const ok = paths.filter((p) => kindOf(p));
  if (ok.length < paths.length) toast(L("Часть файлов пропущена: такой формат не поддерживается", "Some files were skipped: unsupported format"));
  if (!ok.length) return;
  const id = screenId();
  const list = filesOf(id).slice();
  for (const p of ok) if (!list.includes(p)) list.push(p);
  setFiles(id, list);
  // Добавили первые обои — сразу их и показываем.
  if (!info.running) invoke("engine_cmd", { cmd: "start" });
}

async function addFiles() {
  const paths = await invoke("pick_files", { en: LANG === "en" }).catch((e) => (toast(String(e)), []));
  addPaths(paths);
}
$("#btnAdd").onclick = addFiles;

$("#btnPause").onclick = async () => {
  if (!info.running) return invoke("engine_cmd", { cmd: "start" });
  await invoke("engine_cmd", { cmd: "pause" });
  setTimeout(poll, 300);
};
$("#btnNext").onclick = () => invoke("engine_cmd", { cmd: "next" }).then(() => setTimeout(poll, 600));

// Перетаскивание файлов в окно
if (T) {
  listen("tauri://drag-enter", () => $("#drop").classList.remove("hidden"));
  listen("tauri://drag-leave", () => $("#drop").classList.add("hidden"));
  listen("tauri://drag-drop", (e) => {
    $("#drop").classList.add("hidden");
    addPaths((e.payload && e.payload.paths) || []);
  });
}

/* ---------- Состояние движка ---------- */
const REASON = {
  user: ["на паузе", "paused"],
  fullscreen: ["пауза: игра или окно на весь экран", "paused: game or full-screen window"],
  battery: ["пауза: работа от батареи", "paused: on battery"],
  covered: ["пауза: рабочий стол закрыт окнами", "paused: desktop is covered"],
  locked: ["пауза: компьютер заблокирован", "paused: PC is locked"],
};

function renderInfo() {
  const st = info.status;
  const any = settings.screens.some((s) => s.files.length || (settings.day_night && (s.night_files || []).length));
  const scr = st && st.screens.find((s) => s.state !== "empty");
  let label, sub;
  if (!info.running) {
    label = L("ОБОИ ВЫКЛЮЧЕНЫ", "WALLPAPER IS OFF");
    sub = any ? L("Нажмите «Включить», чтобы вернуть живые обои.", "Press “Turn on” to bring the wallpaper back.") : L("Добавьте картинку, GIF или видео — они встанут на рабочий стол под значки.", "Add a picture, GIF or video — it goes on the desktop under the icons.");
  } else if (!scr) {
    label = L("ОБОИ НЕ ВЫБРАНЫ", "NO WALLPAPER YET");
    sub = L("Добавьте картинку, GIF или видео — они встанут на рабочий стол под значки.", "Add a picture, GIF or video — it goes on the desktop under the icons.");
  } else {
    const what = { image: L("картинка", "picture"), gif: "GIF", video: L("видео", "video") }[scr.kind] || "";
    const state = scr.state === "playing" ? L("играет", "playing")
      : scr.state === "static" ? L("стоит", "on screen")
      : scr.state === "unloaded" ? L("выгружено из памяти", "unloaded from memory")
      : scr.state === "error" ? [L("не открылось", "failed to open"), whyText(scr.file)].filter(Boolean).join(": ")
      : L(...(REASON[scr.reason] || REASON.user));
    label = L("ПАМЯТЬ ОБОЕВ", "WALLPAPER MEMORY");
    sub = `${cap(what)} · ${state}${scr.audio ? L(" · со звуком", " · with sound") : ""}`;
  }
  $("#stLabel").textContent = label;
  $("#bigNum").textContent = info.running ? fmtMB(info.memory) : "0";
  $("#stSub").textContent = sub;
  $("#btnPause").textContent = !info.running ? L("Включить", "Turn on") : st && st.paused ? L("Продолжить", "Resume") : L("Пауза", "Pause");
  $("#btnNext").classList.toggle("hidden", !info.running || !settings.screens.some((s) => (settings.same_on_all ? s.id === "all" : monitors.some((m) => m.id === s.id)) && activeFiles(s).length > 1));
  const cpu = info.running ? info.cpu : 0;
  $("#cpuNum").textContent = cpu.toLocaleString(LOC, { maximumFractionDigits: 1, minimumFractionDigits: cpu < 10 ? 1 : 0 });
  $("#cpuBar").style.width = Math.min(100, cpu * 10) + "%";
  $("#memSub").textContent = info.running
    ? L(`Обои сейчас занимают ${fmtMB(info.memory)} МБ памяти. Само окно настроек в это число не входит и после закрытия память не держит.`, `The wallpaper uses ${fmtMB(info.memory)} MB of memory right now. This settings window isn't counted and frees its memory once closed.`)
    : L("Обои выключены — ни памяти, ни процессора они не занимают.", "Wallpaper is off — no memory or CPU used.");
  paintTiles();
  paintKeys();
}

async function poll() {
  if (document.hidden) return;
  info = await invoke("engine_info").catch(() => info);
  renderInfo();
  if (settings) renderDayNight(); // окно могло быть открыто, пока наступила ночь
}
setInterval(poll, 1500);

/* ---------- Горячие клавиши (как в Soundpad) ---------- */
const MODS = ["Control", "Alt", "Shift", "Meta", "AltGraph", "OS"];
// Тот же список, что в engine/keys.rs.
const KEYS = /^(Key[A-Z]|Digit\d|F([1-9]|1\d|2[0-4])|Numpad(\d|Multiply|Add|Subtract|Decimal|Divide)|Pause|Space|PageUp|PageDown|End|Home|Insert|Arrow(Left|Up|Right|Down)|ScrollLock)$/;
// Без Ctrl и Alt можно только клавиши, которыми не печатают.
const SOLO = /^(F\d{1,2}|Pause|ScrollLock)$/;
const HOTKEYS = [
  { btn: "#keyPause", hint: "#keyPauseHint", key: "hotkey_pause", id: "pause", name: () => L("Пауза и продолжение", "Pause and resume"), text: () => L("Работает и когда это окно закрыто.", "Works with this window closed too.") },
  { btn: "#keyNext", hint: "#keyNextHint", key: "hotkey_next", id: "next", name: () => L("Следующие обои", "Next wallpaper"), text: () => L("Включает следующие обои из списка на всех мониторах.", "Switches to the next wallpaper from the list on every monitor.") },
];
const keyLabel = (k) => k.split("+").map((p) => p.replace(/^(Key|Digit|Arrow)/, "").replace(/^Numpad/, "Num ")).join(" + ");
let recording = false;

/** Ждёт нажатия. Возвращает сочетание, "" — убрать, null — отмена. */
async function recordKey(btn) {
  recording = true;
  btn.classList.add("rec");
  btn.textContent = L("Нажмите сочетание…", "Press keys…");
  // Иначе уже занятое нами сочетание сработает вместо того, чтобы записаться.
  await invoke("engine_cmd", { cmd: "keys_off" }).catch(() => {});
  return new Promise((resolve) => {
    const finish = (v) => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("blur", cancel);
      document.removeEventListener("mousedown", cancel, true);
      btn.classList.remove("rec");
      recording = false;
      resolve(v);
    };
    const cancel = () => finish(null);
    const onKey = (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (MODS.includes(e.key)) return;
      const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift"].filter(Boolean);
      if (!mods.length && e.code === "Escape") return finish(null);
      if (!mods.length && (e.code === "Backspace" || e.code === "Delete")) return finish("");
      if (!KEYS.test(e.code)) return void (btn.textContent = L("Эта клавиша не подойдёт", "This key won't work"));
      if (!e.ctrlKey && !e.altKey && !SOLO.test(e.code)) return void (btn.textContent = L("Добавьте Ctrl или Alt", "Add Ctrl or Alt"));
      finish([...mods, e.code].join("+"));
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("blur", cancel);
    document.addEventListener("mousedown", cancel, true);
  });
}

function paintKeys() {
  if (recording) return;
  const busy = (info.status && info.status.keys_busy) || [];
  for (const h of HOTKEYS) {
    const k = settings[h.key], bad = !!k && busy.includes(h.id);
    $(h.btn).textContent = k ? keyLabel(k) : L("Задать клавишу", "Set hotkey");
    $(h.btn).title = L("Нажмите, чтобы задать. Backspace — убрать.", "Click to set. Backspace clears.");
    $(h.btn).classList.toggle("set", !!k);
    $(h.btn).classList.toggle("bad", bad);
    $(h.hint).textContent = bad ? L("Это сочетание уже занято другой программой — выберите другое.", "This combination is taken by another program — pick another.") : h.text();
    $(h.hint).classList.toggle("warn-text", bad);
  }
}
for (const h of HOTKEYS) {
  $(h.btn).onclick = async () => {
    if (recording) return;
    const k = await recordKey($(h.btn));
    const other = k && HOTKEYS.find((o) => o !== h && settings[o.key] === k);
    if (other) toast(L(`Это сочетание уже стоит на «${other.name()}»`, `This combination is already used for “${other.name()}”`));
    else if (k !== null) settings[h.key] = k;
    // Сохранение заодно возвращает движку клавиши, которые он отпустил на время записи.
    if (info.running || (k !== null && !other)) saveSoon(0);
    paintKeys();
  };
}

/* ---------- Настройки и внешний вид (как в Proryv) ---------- */
const ACCENTS = ["#ff8a5c", "#ffffff", "#7cc4e4", "#9fb4a3", "#a78bfa", "#f472b6", "#facc15", "#4ade80", "#60a5fa"];
let lastBackdrop = null;

function contrastText(hex) {
  const n = parseInt(hex.slice(1), 16), r = n >> 16, g = (n >> 8) & 255, b = n & 255;
  return (r * 299 + g * 587 + b * 114) / 1000 > 140 ? "#111111" : "#ffffff";
}

function applyLook() {
  const s = settings;
  const body = document.body;
  const acc = s.theme === "light" && s.accent.toLowerCase() === "#ffffff" ? "#1b1b1b" : s.accent;
  document.documentElement.style.setProperty("--accent", acc);
  document.documentElement.style.setProperty("--accent-fg", contrastText(acc));
  body.classList.toggle("no-anim", !s.animations);
  body.classList.remove("theme-light", "theme-black", "backdrop-mica", "backdrop-acrylic", "sim-backdrop");
  if (s.theme !== "dark") body.classList.add("theme-" + s.theme);
  if (s.backdrop !== "none") {
    body.classList.add("backdrop-" + s.backdrop);
    if (!T) body.classList.add("sim-backdrop");
  }
  if (T && s.backdrop !== lastBackdrop) invoke("set_backdrop", { backdrop: s.backdrop }).catch(() => {});
  lastBackdrop = s.backdrop;
  document.querySelectorAll("#swatches button").forEach((b) => b.classList.toggle("sel", b.dataset.color === s.accent));
  $("#volVal").textContent = s.volume + "%";
  $("#volRow").classList.toggle("off", s.muted);
  $("#deskRow").classList.toggle("off", s.muted);
}

function syncControls() {
  document.querySelectorAll("[data-setting]").forEach((el) => {
    const v = settings[el.dataset.setting];
    if (el.type === "checkbox") el.checked = !!v;
    else el.value = v;
  });
  applyLook();
  paintKeys();
}

/** Язык применяется перезагрузкой окна — проще и без остатков старого текста. */
async function switchLang() {
  try { localStorage.setItem("lang", settings.language); } catch {}
  clearTimeout(saveTimer);
  await invoke("save_settings", { settings }).catch((e) => toast(String(e)));
  location.reload();
}

let saveTimer;
function saveSoon(delay = 300) {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => invoke("save_settings", { settings }).then(() => setTimeout(poll, 700)).catch((e) => toast(L("Не удалось сохранить: ", "Could not save: ") + e)), delay);
}
function setSetting(key, value) {
  settings[key] = value;
  if (key === "language") return switchLang();
  syncControls();
  if (key === "day_night" && value) part = isNight(new Date().getHours()) ? "night" : "day";
  if (["same_on_all", "day_night", "day_from", "night_from"].includes(key)) renderWalls();
  saveSoon();
}

document.addEventListener("change", (e) => {
  const el = e.target;
  if (!el.dataset || !el.dataset.setting) return;
  const v = el.type === "checkbox" ? el.checked : el.type === "range" || "num" in el.dataset ? Number(el.value) : el.value;
  setSetting(el.dataset.setting, v);
});
document.addEventListener("input", (e) => {
  if (e.target.type === "range" && e.target.dataset.setting) setSetting(e.target.dataset.setting, Number(e.target.value));
});

$("#swatches").innerHTML = ACCENTS.map((c) => `<button data-color="${c}" style="background:${c}" title="${c}"></button>`).join("");
$("#swatches").onclick = (e) => e.target.dataset.color && setSetting("accent", e.target.dataset.color);

$("#quitEngine").onclick = async () => {
  await invoke("engine_cmd", { cmd: "quit" });
  toast(L("Обои выключены — вернулась обычная картинка Windows", "Wallpaper is off — your usual Windows picture is back"));
  setTimeout(poll, 800);
};

$("#resetAll").onclick = async () => {
  if (!(await ask("Сбросить настройки?", "Тема, цвет, звук и экономия вернутся к стандартным. Список обоев останется.", "Сбросить", true))) return;
  const d = await invoke("default_settings");
  settings = { ...d, screens: settings.screens, file_opts: settings.file_opts, same_on_all: settings.same_on_all, language: settings.language, check_updates: settings.check_updates };
  syncControls();
  saveSoon(0);
  toast("Настройки сброшены");
};

document.querySelectorAll("[data-discord]").forEach((b) => (b.onclick = () => (T ? invoke("open_link", { kind: "discord" }).catch((e) => toast(String(e))) : toast("Откроется Discord"))));

/* ---------- Обновления ---------- */
let update = null;
function showUpdate(text) {
  $("#upText").textContent = text;
  $("#upBtn").textContent = update ? L("Обновить", "Update") : L("Проверить", "Check");
  $("#navUpdate").classList.toggle("hidden", !update);
  if (update) $("#navUpdateText").textContent = L("Версия ", "Version ") + update.version;
}
async function checkUpdate(quiet) {
  if (!quiet) showUpdate("Проверяем…");
  try {
    update = await invoke("update_check");
    if (update || !quiet) showUpdate(update ? L(`Доступна версия ${update.version} (${fmtMB(update.size)} МБ)`, `Version ${update.version} is available (${fmtMB(update.size)} MB)`) : "Установлена последняя версия");
  } catch (e) {
    if (!quiet) showUpdate(String(e));
  }
}
async function installUpdate() {
  const ok = await ask(L(`Обновить до ${update.version}?`, `Update to ${update.version}?`), L("Программа скачает установщик с GitHub, проверит его и перезапустится. Настройки и список обоев сохранятся.", "The app will download the installer from GitHub, verify it and restart. Settings and your wallpapers are kept."), "Обновить", false, "Позже");
  if (!ok) return;
  $("#upBtn").disabled = true;
  showUpdate("Скачиваем…");
  try {
    await invoke("update_install");
  } catch (e) {
    showUpdate(String(e));
    toast(String(e));
  } finally {
    $("#upBtn").disabled = false;
  }
}
$("#upBtn").onclick = () => (update ? installUpdate() : checkUpdate(false));
$("#navUpdate").onclick = () => { show("about"); installUpdate(); };

async function startUpdates() {
  if (settings.check_updates === "ask") {
    const yes = await ask("Проверять обновления?", "При запуске Proryv Wallpaper будет спрашивать у GitHub номер последней версии. Больше ничего не отправляется. Ставится обновление только по вашему нажатию.", "Проверять", false, "Нет");
    setSetting("check_updates", yes ? "on" : "off");
  }
  if (settings.check_updates === "on") checkUpdate(true);
}

window.addEventListener("resize", () => settings && renderMonitors());

(async function init() {
  settings = await invoke("get_settings");
  if (settings.language !== savedLang) {
    try { localStorage.setItem("lang", settings.language); } catch {}
    if (resolveLang(settings.language) !== LANG && localStorage.getItem("lang") === settings.language) return location.reload();
  }
  monitors = await invoke("monitors");
  current = (monitors.find((m) => m.primary) || monitors[0] || { id: "all" }).id;
  syncControls();
  renderWalls();
  await poll();
  // Автозапуск включён по умолчанию — записываем его сразу, а не после первой правки.
  saveSoon(0);
  startUpdates();
})();

/* ---------- Заглушка для просмотра в обычном браузере ---------- */
function mockInvoke(cmd, args) {
  const DEF = { same_on_all: false, screens: [{ id: "A", files: ["C:\\Обои\\Ночной город.mp4", "C:\\Обои\\горы.jpg", "C:\\Обои\\пиксели.gif", "E:\\Обои\\море.mp4"] }], file_opts: { "C:\\Обои\\горы.jpg": { fill: "contain" } }, fade: true, fill: "cover", volume: 40, muted: true, audio_desktop_only: true, speed: 1, loop_video: true, change_minutes: 0, shuffle: false, day_night: false, day_from: 7, night_from: 21, pause_fullscreen: true, pause_battery: true, pause_covered: true, unload_after: 10, autostart: true, hotkey_pause: "Ctrl+Alt+KeyP", hotkey_next: "", check_updates: "off", language: savedLang, theme: "dark", accent: "#ff8a5c", backdrop: "none", animations: true };
  mockInvoke.s ||= structuredClone(DEF);
  switch (cmd) {
    case "get_settings": return Promise.resolve(structuredClone(mockInvoke.s));
    case "default_settings": return Promise.resolve(structuredClone(DEF));
    case "save_settings": mockInvoke.s = args.settings; return Promise.resolve();
    case "monitors": return Promise.resolve([{ id: "A", name: "", x: 0, y: 0, w: 2560, h: 1440, primary: true }, { id: "B", name: "", x: 2560, y: 200, w: 1920, h: 1080, primary: false }]);
    case "engine_info": return Promise.resolve({ running: true, memory: 61.4 * 1048576, private: 9e7, cpu: 0.6, status: { pid: 1, paused: false, errors: { "E:\\Обои\\море.mp4": "missing" }, keys_busy: [], screens: [{ id: "A", file: "C:\\Обои\\Ночной город.mp4", kind: "video", state: "playing", reason: "", audio: true }, { id: "B", file: "", kind: "empty", state: "empty", reason: "", audio: false }] } });
    case "pick_files": return Promise.resolve(["C:\\Обои\\закат.webp"]);
    case "thumbnail": return Promise.resolve(null);
    case "update_check": return Promise.resolve(null);
    default: return Promise.resolve(null);
  }
}
