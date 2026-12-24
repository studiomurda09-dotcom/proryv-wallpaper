//! Движок обоев: отдельный лёгкий процесс без WebView. Значок в трее, по окну на монитор
//! под значками рабочего стола, пауза и выгрузка видео, когда его никто не видит.
//! Окно настроек — другой процесс; он пишет settings.json и присылает сюда MSG_RELOAD.

mod desktop;
mod fade;
mod fail;
mod keys;
mod picture;
mod playlist;
mod policy;
mod video;

use crate::{
    monitors::{self, Monitor},
    settings::*,
};
use picture::Gif;
use playlist::{Pick, Recheck};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    process::Command,
    sync::atomic::Ordering,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use video::{Cmd, Opts, Video};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        Globalization::GetUserDefaultUILanguage,
        Media::MediaFoundation::{MFStartup, MFSTARTUP_LITE, MF_VERSION},
        System::{
            Com::{CoInitializeEx, COINIT_APARTMENTTHREADED},
            LibraryLoader::GetModuleHandleW,
            RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION},
        },
        UI::{
            Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey},
            HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW},
            WindowsAndMessaging::*,
        },
    },
};

const TIMER_TICK: usize = 1;
const TIMER_REBUILD: usize = 2;
const TIMER_FADE: usize = 3;
const TIMER_KEYS: usize = 4;
const TIMER_GIF: usize = 100;
const WM_TRAY: u32 = WM_APP + 50;
/// Фоновая проверка пропавших файлов закончилась; LPARAM — Box<Vec<String>> с найденными.
const WM_FOUND: u32 = WM_APP + 51;
const KEY_PAUSE: i32 = 1;
const KEY_NEXT: i32 = 2;

enum Layer {
    Empty,
    /// Кадр держим, пока картинка на экране: из него окно перерисовывает себя.
    Image(#[allow(dead_code)] picture::Dib),
    Gif(Gif),
    Video(Video),
    /// Видео или GIF выгружены, пока их никто не видит.
    Unloaded,
    Error,
}

/// Прежние обои под новыми, пока идёт плавная смена.
struct Prev {
    hwnd: HWND,
    layer: Layer,
    /// None — новые ещё готовят первый кадр, старые продолжают играть.
    started: Option<Instant>,
}

struct Slot {
    mon: Monitor,
    /// Только те файлы из настроек, которые сейчас есть на диске.
    files: Vec<String>,
    idx: usize,
    hwnd: Option<HWND>,
    layer: Layer,
    prev: Option<Prev>,
    /// Файл пропал с диска, вместо него показано другое: вернётся — покажем его.
    wanted: Option<String>,
    /// С какими заполнением и скоростью открыт текущий файл.
    fill: String,
    speed: f64,
    changed_at: Instant,
    hidden_since: Option<Instant>,
    /// Где остановилось выгруженное видео.
    pos: f64,
    paused: bool,
    muted: Option<bool>,
    reason: &'static str,
}

impl Slot {
    fn file(&self) -> Option<&str> {
        self.files.get(self.idx).map(|s| s.as_str())
    }
    fn kind(&self) -> Option<Kind> {
        self.file().and_then(kind_of)
    }
}

struct Engine {
    hwnd: HWND,
    s: Settings,
    host: Option<desktop::Host>,
    slots: Vec<Slot>,
    user_paused: bool,
    locked: bool,
    rng: u64,
    last_status: String,
    taskbar_created: u32,
    /// Час, по которому выбраны дневные или ночные обои.
    hour: u32,
    /// Файлы из настроек, которых нет на диске (внешний диск ещё не подключён).
    missing: BTreeSet<String>,
    recheck: Recheck,
    /// Проверка пропавших файлов уже идёт в своём потоке.
    checking: bool,
    /// Файлы, которые не открылись, и почему.
    bad: BTreeMap<String, &'static str>,
    keys_busy: Vec<String>,
}

fn local_hour() -> u32 {
    unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }.wHour as u32
}

thread_local! {
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Engine) -> R) -> Option<R> {
    ENGINE.with(|e| e.try_borrow_mut().ok().and_then(|mut e| e.as_mut().map(f)))
}

fn ru() -> bool {
    match Settings::load().language.as_str() {
        "ru" => true,
        "en" => false,
        // Русский, белорусский, украинский, казахский
        _ => matches!(unsafe { GetUserDefaultUILanguage() } & 0x3ff, 0x19 | 0x23 | 0x22 | 0x3f),
    }
}

fn tr(ru_s: &'static str, en: &'static str) -> &'static str {
    if ru() { ru_s } else { en }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Закрывает проигрыватель или кадр вместе с окном.
fn close(hwnd: Option<HWND>, layer: Layer) {
    if let Some(h) = hwnd {
        picture::forget(h);
    }
    drop(layer); // здесь закрываются проигрыватель и декодер
    if let Some(h) = hwnd {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

impl Engine {
    fn rand(&mut self, n: usize) -> usize {
        // xorshift — для перемешивания плейлиста больше не нужно
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng % n.max(1) as u64) as usize
    }

    fn first_index(&mut self, len: usize) -> usize {
        if self.s.shuffle && len > 1 { self.rand(len) } else { 0 }
    }

    /// Пересоздаёт всё: мониторы, окна, проигрыватели.
    fn rebuild(&mut self) {
        self.clear();
        self.scan();
        self.bad.clear();
        self.host = desktop::host();
        let mons = monitors::list();
        self.slots = Vec::new();
        self.hour = local_hour();
        for m in mons {
            let all = self.s.files_for(&m.id, self.hour);
            let files = self.present(&all);
            let idx = self.first_index(files.len());
            let wanted = all.into_iter().next().filter(|f| !self.s.shuffle && self.missing.contains(f));
            self.slots.push(Slot {
                mon: m,
                files,
                idx,
                hwnd: None,
                layer: Layer::Empty,
                prev: None,
                wanted,
                fill: String::new(),
                speed: 1.0,
                changed_at: Instant::now(),
                hidden_since: None,
                pos: 0.0,
                paused: false,
                muted: None,
                reason: "",
            });
        }
        for i in 0..self.slots.len() {
            self.load(i, 0.0, false);
        }
        self.tick();
    }

    /// Ищет на диске все файлы из настроек, чтобы потом переключаться без обращений к нему.
    fn scan(&mut self) {
        let all = self.s.screens.iter().flat_map(|s| s.files.iter().chain(&s.night_files));
        self.missing = all.filter(|f| !std::path::Path::new(f).is_file()).cloned().collect();
        self.recheck = Recheck::new(Instant::now());
    }

    fn present(&self, files: &[String]) -> Vec<String> {
        files.iter().filter(|f| kind_of(f).is_some() && !self.missing.contains(*f)).cloned().collect()
    }

    /// Пропавшие файлы ищем в отдельном потоке: отключённый сетевой диск отвечает долго.
    fn look_for_missing(&mut self) {
        if self.missing.is_empty() || self.checking || !self.recheck.due(Instant::now()) {
            return;
        }
        self.checking = true;
        let list: Vec<String> = self.missing.iter().cloned().collect();
        let hwnd = self.hwnd.0 as isize;
        std::thread::spawn(move || {
            let found: Vec<String> = list.into_iter().filter(|f| std::path::Path::new(f).is_file()).collect();
            let p = Box::into_raw(Box::new(found));
            unsafe {
                if PostMessageW(Some(HWND(hwnd as _)), WM_FOUND, WPARAM(0), LPARAM(p as isize)).is_err() {
                    drop(Box::from_raw(p));
                }
            }
        });
    }

    fn found(&mut self, files: Vec<String>) {
        self.checking = false;
        if files.is_empty() {
            return;
        }
        for f in files {
            self.missing.remove(&f);
        }
        self.sync_files();
        self.tick();
    }

    /// Занимает горячие клавиши и запоминает, какие уже заняты другой программой.
    fn bind_keys(&mut self) {
        self.release_keys();
        self.keys_busy.clear();
        for (id, name, key) in [(KEY_PAUSE, "pause", &self.s.hotkey_pause), (KEY_NEXT, "next", &self.s.hotkey_next)] {
            if key.is_empty() {
                continue;
            }
            let ok = keys::parse(key).is_some_and(|(mods, vk)| unsafe { RegisterHotKey(Some(self.hwnd), id, mods, vk) }.is_ok());
            if !ok {
                self.keys_busy.push(name.into());
            }
        }
    }

    fn release_keys(&self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_KEYS);
            let _ = UnregisterHotKey(Some(self.hwnd), KEY_PAUSE);
            let _ = UnregisterHotKey(Some(self.hwnd), KEY_NEXT);
        }
    }

    fn unload_slot(&mut self, i: usize) {
        let slot = &mut self.slots[i];
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_GIF + i);
        }
        if let Layer::Video(v) = &slot.layer {
            slot.pos = v.shared.position();
        }
        if let Some(p) = slot.prev.take() {
            close(Some(p.hwnd), p.layer);
        }
        close(slot.hwnd.take(), std::mem::replace(&mut slot.layer, Layer::Empty));
        slot.muted = None;
    }

    /// Освобождает место для новых обоев, оставляя прежние на экране до конца плавной смены.
    fn retire(&mut self, i: usize) {
        let slot = &mut self.slots[i];
        if slot.prev.as_ref().is_some_and(|p| p.started.is_none()) {
            // Новые так и не показались (быстро нажали «Следующие» или файл не открылся).
            close(slot.hwnd.take(), std::mem::replace(&mut slot.layer, Layer::Empty));
            slot.muted = None;
            return;
        }
        self.end_fade(i);
        let slot = &mut self.slots[i];
        match (slot.hwnd, &slot.layer) {
            (Some(hwnd), Layer::Image(_) | Layer::Gif(_) | Layer::Video(_)) => {
                slot.hwnd = None;
                slot.prev = Some(Prev { hwnd, layer: std::mem::replace(&mut slot.layer, Layer::Empty), started: None });
                slot.muted = None;
            }
            _ => self.unload_slot(i),
        }
    }

    /// Сразу показывает новые обои целиком и закрывает прежние.
    fn end_fade(&mut self, i: usize) {
        let slot = &mut self.slots[i];
        if let Some(p) = slot.prev.take() {
            if let Some(h) = slot.hwnd {
                desktop::set_alpha(h, 255);
            }
            close(Some(p.hwnd), p.layer);
            if p.started.is_none() {
                self.wake_gif(i);
            }
        }
    }

    /// Запускает анимацию GIF, если это он и не пауза.
    fn wake_gif(&self, i: usize) {
        let slot = &self.slots[i];
        if matches!(&slot.layer, Layer::Gif(g) if g.frames() > 1) && !slot.paused {
            unsafe { SetTimer(Some(self.hwnd), TIMER_GIF + i, 50, None) };
        }
    }

    /// Шаг плавной смены на всех мониторах сразу.
    fn fade_step(&mut self) {
        let mut active = false;
        for i in 0..self.slots.len() {
            let slot = &mut self.slots[i];
            let ready = match &slot.layer {
                Layer::Video(v) => v.shared.shown.load(Ordering::SeqCst) || slot.changed_at.elapsed() > fade::WAIT,
                Layer::Error => false, // чем заменить — решит tick
                _ => true,
            };
            let (Some(p), Some(h)) = (&mut slot.prev, slot.hwnd) else { continue };
            match p.started {
                None if ready => {
                    p.started = Some(Instant::now());
                    // Дальше прежние обои — неподвижный кадр: два видео сразу не декодируем.
                    if let Layer::Video(v) = &p.layer {
                        v.send(Cmd::Pause);
                    }
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_GIF + i);
                    }
                    self.wake_gif(i);
                    active = true;
                }
                None => active = true,
                Some(t) if t.elapsed() >= fade::TIME => self.end_fade(i),
                Some(t) => {
                    desktop::set_alpha(h, fade::alpha(t.elapsed()));
                    active = true;
                }
            }
        }
        if !active {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_FADE);
            }
        }
    }

    fn clear(&mut self) {
        for i in 0..self.slots.len() {
            self.unload_slot(i);
        }
    }

    /// Показывает текущий файл монитора. Видео сразу на паузе, если сейчас пауза.
    /// smooth — плавно сменить то, что на экране (если это включено и уместно).
    fn load(&mut self, i: usize, start: f64, smooth: bool) {
        if smooth && self.s.fade && fade::allowed(self.slots[i].reason) {
            self.retire(i);
        } else {
            self.unload_slot(i);
        }
        let Some(host) = self.host else { return };
        let paused = self.slots[i].paused;
        let (volume, looped) = (self.s.volume as f64 / 100.0, self.s.loop_video);
        let slot = &mut self.slots[i];
        slot.changed_at = Instant::now();
        let (Some(file), Some(kind)) = (slot.file().map(str::to_string), slot.kind()) else {
            self.unload_slot(i);
            return;
        };
        let fill = self.s.fill_for(&file).to_string();
        let speed = self.s.speed_for(&file);
        slot.fill = fill.clone();
        slot.speed = speed;
        let fading = slot.prev.is_some();
        let Some(h) = desktop::create_layer(&host, &slot.mon, if fading { 0 } else { 255 }) else {
            self.failed(i, "other");
            return;
        };
        let (w, hh) = (slot.mon.w, slot.mon.h);
        let layer = match kind {
            Kind::Image => picture::show_image(h, &file, &fill, w, hh).map(Layer::Image),
            Kind::Gif => Gif::open(&file, &fill, w, hh).and_then(|mut g| {
                let delay = g.step(h)?;
                if !paused && !fading && g.frames() > 1 {
                    unsafe { SetTimer(Some(self.hwnd), TIMER_GIF + i, delay, None) };
                }
                Ok(Layer::Gif(g))
            }),
            Kind::Video => Ok(Layer::Video(Video::start(
                h,
                Opts { path: file.clone(), fill, volume, muted: true, speed, looped, start, playing: !paused, w: w as u32, h: hh as u32 },
            ))),
        };
        slot.hwnd = Some(h);
        match layer {
            Ok(l) => {
                slot.layer = l;
                self.bad.remove(&file);
            }
            Err(e) => {
                log(format!("{file}: {e}"));
                self.failed(i, fail::reason(&file, e.code()));
            }
        }
        if fading {
            unsafe { SetTimer(Some(self.hwnd), TIMER_FADE, 15, None) };
        }
    }

    /// Текущий файл не открылся. Окно убираем (под ним прежние обои или картинка Windows),
    /// замену подберёт ближайший tick.
    fn failed(&mut self, i: usize, why: &'static str) {
        let slot = &mut self.slots[i];
        close(slot.hwnd.take(), std::mem::replace(&mut slot.layer, Layer::Error));
        slot.muted = None;
        if let Some(f) = slot.file().map(str::to_string) {
            self.bad.insert(f, why);
        }
    }

    /// Вместо неоткрывшегося файла — следующий годный; если таких нет, остаётся картинка Windows.
    fn replace_failed(&mut self, i: usize) {
        let Some(file) = self.slots[i].file().map(str::to_string) else { return };
        if !self.bad.contains_key(&file) {
            self.load(i, 0.0, true); // ошибку забыли — пора попробовать снова
        } else if self.bad[&file] == fail::MISSING {
            self.bad.remove(&file);
            self.missing.insert(file);
            self.recheck = Recheck::new(Instant::now());
            self.sync_files();
        } else if !self.advance(i) && self.slots[i].prev.is_some() {
            self.unload_slot(i);
            self.slots[i].layer = Layer::Error;
        }
    }

    fn gif_step(&mut self, i: usize) {
        let hwnd = self.hwnd;
        let Some(slot) = self.slots.get_mut(i) else { return };
        // Пока новые обои не готовы, играют прежние.
        let (layer, h) = match &mut slot.prev {
            Some(p) if p.started.is_none() => (&mut p.layer, Some(p.hwnd)),
            _ => (&mut slot.layer, slot.hwnd),
        };
        let (Layer::Gif(g), Some(h)) = (layer, h) else { return };
        let delay = g.step(h).unwrap_or(1000);
        if !slot.paused {
            unsafe { SetTimer(Some(hwnd), TIMER_GIF + i, delay, None) };
        }
    }

    /// Следующие обои. false — показывать больше нечего.
    fn advance(&mut self, i: usize) -> bool {
        let r = self.rand(usize::MAX);
        let slot = &self.slots[i];
        let Some(n) = playlist::next(slot.idx, slot.files.len(), self.s.shuffle, |k| self.bad.contains_key(&slot.files[k]), |n| r % n) else {
            return false;
        };
        self.slots[i].idx = n;
        if matches!(self.slots[i].layer, Layer::Unloaded) {
            self.slots[i].pos = 0.0; // обоев не видно — откроем, когда понадобятся
        } else {
            self.load(i, 0.0, true);
        }
        true
    }

    fn next(&mut self, i: usize) {
        if self.advance(i) {
            self.slots[i].wanted = None; // пользователь или таймер ушли дальше
        }
    }

    fn next_all(&mut self) {
        // Нажали сами — пробуем и то, что раньше не открылось: файл могли починить.
        self.bad.clear();
        for i in 0..self.slots.len() {
            self.next(i);
        }
        self.tick();
    }

    fn apply_settings(&mut self, new: Settings) {
        let old = std::mem::replace(&mut self.s, new);
        self.bind_keys();
        if old.screens != self.s.screens {
            self.bad.clear();
            self.scan();
        }
        self.sync_files();
        for i in 0..self.slots.len() {
            let slot = &mut self.slots[i];
            slot.muted = None;
            let Some(file) = slot.file().map(str::to_string) else { continue };
            let (fill, speed) = (self.s.fill_for(&file), self.s.speed_for(&file));
            match &slot.layer {
                // У видео всё меняется на ходу, картинки и GIF проще открыть заново.
                Layer::Video(v) => {
                    if slot.fill != fill {
                        v.send(Cmd::Fill(fill.into()));
                    }
                    if slot.speed != speed {
                        v.send(Cmd::Speed(speed));
                    }
                    v.send(Cmd::Loop(self.s.loop_video));
                    v.send(Cmd::Volume(self.s.volume as f64 / 100.0));
                    slot.fill = fill.into();
                    slot.speed = speed;
                }
                Layer::Image(_) | Layer::Gif(_) if slot.fill != fill => self.load(i, 0.0, true),
                _ => {}
            }
        }
        self.tick();
    }

    /// Список обоев поменялся (правка, смена дня и ночи, файл пропал или вернулся): показываем
    /// новый, но текущий файл, если он остался в списке, не перезапускаем.
    fn sync_files(&mut self) {
        for i in 0..self.slots.len() {
            let files = self.present(&self.s.files_for(&self.slots[i].mon.id, self.hour));
            if files == self.slots[i].files {
                continue;
            }
            let cur = self.slots[i].file().map(str::to_string);
            let pick = playlist::pick(&files, cur.as_deref(), self.slots[i].wanted.as_deref());
            self.slots[i].files = files;
            self.slots[i].idx = match pick {
                Pick::Keep(k) => {
                    self.slots[i].idx = k;
                    continue;
                }
                Pick::Load(k) => {
                    self.slots[i].wanted = None;
                    k
                }
                Pick::First => {
                    if let Some(c) = cur.filter(|c| self.missing.contains(c)) {
                        self.slots[i].wanted = Some(c);
                    }
                    self.first_index(self.slots[i].files.len())
                }
            };
            self.load(i, 0.0, true);
        }
    }

    /// Раз в секунду: решаем, что играть, что поставить на паузу, а что выгрузить.
    fn tick(&mut self) {
        let hour = local_hour();
        if hour != self.hour {
            self.hour = hour;
            self.bad.clear(); // раз в час пробуем снова то, что не открылось
            if self.s.day_night {
                self.sync_files();
            }
        }
        self.look_for_missing();
        let mons: Vec<Monitor> = self.slots.iter().map(|s| s.mon.clone()).collect();
        let env = policy::sample(&mons);
        let s = &self.s;
        let audio_slot = self.slots.iter().position(|sl| matches!(sl.layer, Layer::Video(_)));
        let unload_after = Duration::from_secs(s.unload_after as u64);
        let mut reload = Vec::new();
        let mut unload = Vec::new();
        let mut advance = Vec::new();
        let mut failed = Vec::new();
        let mut instant = Vec::new();
        for (i, slot) in self.slots.iter_mut().enumerate() {
            let visible = env.visible.get(i).copied().unwrap_or(1.0);
            let covered = visible < 0.03;
            let reason = if self.user_paused {
                "user"
            } else if self.locked {
                "locked"
            } else if s.pause_fullscreen && env.fullscreen.is_some() {
                "fullscreen"
            } else if s.pause_battery && env.battery {
                "battery"
            } else if s.pause_covered && covered {
                "covered"
            } else {
                ""
            };
            let hidden = self.locked || covered || env.fullscreen == Some(i);
            slot.reason = reason;
            let pause = !reason.is_empty();
            slot.hidden_since = if pause && hidden { slot.hidden_since.or(Some(Instant::now())) } else { None };
            let long_hidden = slot.hidden_since.is_some_and(|t| t.elapsed() >= unload_after);

            // Началась игра, стол закрыли, заблокировали — плавная смена больше не нужна.
            if slot.prev.is_some() && (!fade::allowed(reason) || long_hidden) && !matches!(slot.layer, Layer::Error) {
                instant.push(i);
            }

            if pause != slot.paused {
                slot.paused = pause;
                match &slot.layer {
                    Layer::Video(v) => v.send(if pause { Cmd::Pause } else { Cmd::Play }),
                    Layer::Gif(_) => unsafe {
                        if pause {
                            let _ = KillTimer(Some(self.hwnd), TIMER_GIF + i);
                        } else {
                            SetTimer(Some(self.hwnd), TIMER_GIF + i, 50, None);
                        }
                    },
                    _ => {}
                }
            }
            match &slot.layer {
                // Никто не видит — освобождаем память и декодер. Окно тоже убираем:
                // под ним обычные обои Windows, их и увидят первые доли секунды после возврата.
                Layer::Video(_) | Layer::Gif(_) if long_hidden => unload.push(i),
                Layer::Unloaded if !hidden => reload.push((i, slot.pos)),
                Layer::Error => failed.push((i, None)),
                Layer::Video(v) => {
                    let sh = &v.shared;
                    if !sh.alive.load(Ordering::SeqCst) {
                        failed.push((i, Some(sh.hresult())));
                    } else if sh.ended.load(Ordering::SeqCst) && !s.loop_video && slot.files.len() > 1 {
                        advance.push(i);
                    } else {
                        // Звук — только у одного видео и, если так настроено, только когда стол на виду.
                        let desk = env.desktop_focused || visible > 0.6;
                        let muted = s.muted || audio_slot != Some(i) || (s.audio_desktop_only && !desk);
                        if slot.muted != Some(muted) {
                            v.send(Cmd::Muted(muted));
                            slot.muted = Some(muted);
                        }
                    }
                }
                _ => {}
            }
            if !pause && s.change_minutes > 0 && slot.files.len() > 1 && slot.changed_at.elapsed() >= Duration::from_secs(s.change_minutes as u64 * 60) {
                advance.push(i);
            }
        }
        for i in instant {
            self.end_fade(i);
        }
        for i in unload {
            self.unload_slot(i);
            self.slots[i].layer = Layer::Unloaded;
        }
        for (i, pos) in reload {
            self.load(i, pos, false);
        }
        for (i, hr) in failed {
            if let Some(hr) = hr {
                let why = self.slots[i].file().map_or("other", |f| fail::reason(f, hr));
                self.failed(i, why);
            }
            self.replace_failed(i);
        }
        advance.dedup();
        for i in advance {
            self.next(i);
        }
        self.write_status(audio_slot);
    }

    fn write_status(&mut self, audio_slot: Option<usize>) {
        let st = Status {
            pid: std::process::id(),
            paused: self.user_paused,
            errors: self.bad.iter().map(|(f, why)| (f.clone(), why.to_string())).chain(self.missing.iter().map(|f| (f.clone(), fail::MISSING.to_string()))).collect(),
            keys_busy: self.keys_busy.clone(),
            screens: self
                .slots
                .iter()
                .enumerate()
                .map(|(i, sl)| {
                    // Обои выбраны, но ни одного файла нет на диске.
                    let lost = if sl.files.is_empty() { self.s.files_for(&sl.mon.id, self.hour).into_iter().next() } else { None };
                    let file = lost.clone().or(sl.file().map(str::to_string)).unwrap_or_default();
                    ScreenStatus {
                        id: sl.mon.id.clone(),
                        kind: match kind_of(&file) {
                            Some(Kind::Image) => "image",
                            Some(Kind::Gif) => "gif",
                            Some(Kind::Video) => "video",
                            None => "empty",
                        }
                        .into(),
                        file,
                        state: match &sl.layer {
                            _ if lost.is_some() => "error",
                            Layer::Empty => "empty",
                            Layer::Image(_) => "static",
                            Layer::Error => "error",
                            Layer::Unloaded => "unloaded",
                            Layer::Gif(_) | Layer::Video(_) if sl.paused => "paused",
                            _ => "playing",
                        }
                        .into(),
                        reason: sl.reason.into(),
                        audio: audio_slot == Some(i) && sl.muted == Some(false),
                    }
                })
                .collect(),
        };
        let json = serde_json::to_string(&st).unwrap_or_default();
        if json != self.last_status {
            st.save();
            self.last_status = json;
        }
    }

    fn shutdown(&mut self) {
        self.release_keys();
        self.clear();
        if self.host.is_some_and(|h| h.legacy) {
            desktop::refresh_wallpaper();
        }
        tray(self.hwnd, NIM_DELETE);
        Status::remove();
    }
}

fn tray(hwnd: HWND, op: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE) {
    unsafe {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            ..Default::default()
        };
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let size = GetSystemMetrics(SM_CXSMICON);
        // Значок программы зашит в exe под номером 32512 (так делает tauri-build).
        nid.hIcon = LoadImageW(Some(hinst.into()), PCWSTR(32512 as _), IMAGE_ICON, size, size, LR_DEFAULTCOLOR)
            .map(|h| HICON(h.0))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .unwrap_or_default();
        let tip = wide("Proryv Wallpaper");
        nid.szTip[..tip.len()].copy_from_slice(&tip);
        let _ = Shell_NotifyIconW(op, &nid);
    }
}

fn open_settings() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe).spawn();
    }
}

fn menu(hwnd: HWND) {
    let paused = with(|e| e.user_paused).unwrap_or(false);
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let item = |id: usize, text: &str, flags: MENU_ITEM_FLAGS| {
            let t = wide(text);
            let _ = AppendMenuW(m, MF_STRING | flags, id, PCWSTR(t.as_ptr()));
        };
        item(1, tr("Настройки", "Settings"), MF_DEFAULT);
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        item(2, if paused { tr("Продолжить", "Resume") } else { tr("Пауза", "Pause") }, MENU_ITEM_FLAGS(0));
        item(3, tr("Следующие обои", "Next wallpaper"), MENU_ITEM_FLAGS(0));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        item(4, tr("Выйти и вернуть обычные обои", "Exit and restore wallpaper"), MENU_ITEM_FLAGS(0));
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        // Без этого меню не закрывается по клику мимо.
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, Some(0), hwnd, None);
        let _ = DestroyMenu(m);
        match cmd.0 {
            1 => open_settings(),
            2 => toggle_pause(),
            3 => {
                with(|e| e.next_all());
            }
            4 => {
                let _ = DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

fn toggle_pause() {
    with(|e| {
        e.user_paused = !e.user_paused;
        save_paused(e.user_paused);
        e.tick();
    });
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            match wp.0 {
                TIMER_TICK => {
                    with(|e| e.tick());
                }
                TIMER_REBUILD => {
                    let _ = KillTimer(Some(h), TIMER_REBUILD);
                    with(|e| e.rebuild());
                }
                TIMER_FADE => {
                    with(|e| e.fade_step());
                }
                TIMER_KEYS => {
                    with(|e| e.bind_keys());
                }
                id if id >= TIMER_GIF => {
                    let _ = KillTimer(Some(h), id);
                    with(|e| e.gif_step(id - TIMER_GIF));
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_TRAY => {
            match lp.0 as u32 {
                WM_LBUTTONDBLCLK => open_settings(),
                WM_RBUTTONUP | WM_LBUTTONUP => menu(h),
                _ => {}
            }
            LRESULT(0)
        }
        MSG_RELOAD => {
            with(|e| e.apply_settings(Settings::load()));
            LRESULT(0)
        }
        MSG_TOGGLE_PAUSE => {
            toggle_pause();
            LRESULT(0)
        }
        MSG_NEXT => {
            with(|e| e.next_all());
            LRESULT(0)
        }
        MSG_KEYS_OFF => {
            with(|e| e.release_keys());
            // Обычно клавиши вернёт сохранение настроек; если окно закрыли — вернём сами.
            SetTimer(Some(h), TIMER_KEYS, 20_000, None);
            LRESULT(0)
        }
        WM_HOTKEY => {
            match wp.0 as i32 {
                KEY_PAUSE => toggle_pause(),
                KEY_NEXT => {
                    with(|e| e.next_all());
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_FOUND => {
            let files = *Box::from_raw(lp.0 as *mut Vec<String>);
            with(|e| e.found(files));
            LRESULT(0)
        }
        // Подключили диск или флешку: вдруг там пропавшие обои.
        WM_DEVICECHANGE => {
            with(|e| e.recheck = Recheck::new(Instant::now()));
            LRESULT(1)
        }
        // Мониторы, разрешение, панель задач, выход из сна — всё пересобираем чуть погодя.
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            SetTimer(Some(h), TIMER_REBUILD, 800, None);
            LRESULT(0)
        }
        WM_SETTINGCHANGE if wp.0 as u32 == SPI_SETWORKAREA.0 => {
            SetTimer(Some(h), TIMER_REBUILD, 800, None);
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            if wp.0 == 0x12 {
                // PBT_APMRESUMEAUTOMATIC: видеокарта могла «потерять» устройство
                SetTimer(Some(h), TIMER_REBUILD, 1500, None);
            }
            LRESULT(1)
        }
        WM_WTSSESSION_CHANGE => {
            let lock = match wp.0 as u32 {
                7 => Some(true),  // WTS_SESSION_LOCK
                8 => Some(false), // WTS_SESSION_UNLOCK
                _ => None,
            };
            if let Some(l) = lock {
                with(|e| {
                    e.locked = l;
                    e.tick();
                });
            }
            LRESULT(0)
        }
        WM_CLOSE | WM_ENDSESSION => {
            let _ = DestroyWindow(h);
            LRESULT(0)
        }
        WM_DESTROY => {
            with(|e| e.shutdown());
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => {
            // Проводник перезапустился — заново значок в трее и окна под значками.
            if with(|e| e.taskbar_created).is_some_and(|m| m == msg && m != 0) {
                tray(h, NIM_ADD);
                SetTimer(Some(h), TIMER_REBUILD, 1500, None);
                return LRESULT(0);
            }
            DefWindowProcW(h, msg, wp, lp)
        }
    }
}

pub fn run() {
    unsafe {
        // Одна копия движка.
        if FindWindowW(w!("ProryvWallpaperEngine"), PCWSTR::null()).is_ok() {
            return;
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = MFStartup(MF_VERSION, MFSTARTUP_LITE);
        desktop::register_class();
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst.into(), lpszClassName: w!("ProryvWallpaperEngine"), ..Default::default() };
        RegisterClassW(&wc);
        // Обычное (не message-only) невидимое окно: ему приходят широковещательные сообщения
        // и вежливое закрытие от taskkill / установщика.
        let Ok(hwnd) = CreateWindowExW(WS_EX_TOOLWINDOW, w!("ProryvWallpaperEngine"), w!("Proryv Wallpaper Engine"), WS_POPUP, 0, 0, 0, 0, None, None, Some(hinst.into()), None) else {
            return;
        };
        let seed = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
        let engine = Engine {
            hwnd,
            s: Settings::load(),
            host: None,
            slots: Vec::new(),
            user_paused: load_paused(),
            locked: false,
            rng: seed,
            last_status: String::new(),
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            hour: local_hour(),
            missing: BTreeSet::new(),
            recheck: Recheck::new(Instant::now()),
            checking: false,
            bad: BTreeMap::new(),
            keys_busy: Vec::new(),
        };
        ENGINE.with(|e| *e.borrow_mut() = Some(engine));
        tray(hwnd, NIM_ADD);
        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        with(|e| {
            e.bind_keys();
            e.rebuild();
        });
        SetTimer(Some(hwnd), TIMER_TICK, 1000, None);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

