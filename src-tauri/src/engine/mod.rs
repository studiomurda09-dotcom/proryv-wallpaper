//! Движок обоев: отдельный лёгкий процесс без WebView. Значок в трее, по окну на монитор
//! под значками рабочего стола, пауза и выгрузка видео, когда его никто не видит.
//! Окно настроек — другой процесс; он пишет settings.json и присылает сюда MSG_RELOAD.

mod desktop;
mod picture;
mod policy;
mod video;

use crate::{
    monitors::{self, Monitor},
    settings::*,
};
use picture::Gif;
use std::{
    cell::RefCell,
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
            HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW},
            WindowsAndMessaging::*,
        },
    },
};

const TIMER_TICK: usize = 1;
const TIMER_REBUILD: usize = 2;
const TIMER_GIF: usize = 100;
const WM_TRAY: u32 = WM_APP + 50;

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

struct Slot {
    mon: Monitor,
    files: Vec<String>,
    idx: usize,
    hwnd: Option<HWND>,
    layer: Layer,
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

fn usable(files: Vec<String>) -> Vec<String> {
    files.into_iter().filter(|f| kind_of(f).is_some() && std::path::Path::new(f).is_file()).collect()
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
        self.host = desktop::host();
        let mons = monitors::list();
        self.slots = Vec::new();
        self.hour = local_hour();
        for m in mons {
            let files = usable(self.s.files_for(&m.id, self.hour));
            let idx = self.first_index(files.len());
            self.slots.push(Slot {
                mon: m,
                files,
                idx,
                hwnd: None,
                layer: Layer::Empty,
                changed_at: Instant::now(),
                hidden_since: None,
                pos: 0.0,
                paused: false,
                muted: None,
                reason: "",
            });
        }
        for i in 0..self.slots.len() {
            self.load(i, 0.0);
        }
        self.tick();
    }

    fn unload_slot(&mut self, i: usize) {
        let slot = &mut self.slots[i];
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_GIF + i);
        }
        if let Layer::Video(v) = &slot.layer {
            slot.pos = v.shared.position();
        }
        if let Some(h) = slot.hwnd {
            picture::forget(h);
        }
        slot.layer = Layer::Empty; // здесь закрываются проигрыватель и декодер
        if let Some(h) = slot.hwnd.take() {
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
        slot.muted = None;
    }

    fn clear(&mut self) {
        for i in 0..self.slots.len() {
            self.unload_slot(i);
        }
    }

    /// Показывает текущий файл монитора. Видео сразу на паузе, если сейчас пауза.
    fn load(&mut self, i: usize, start: f64) {
        self.unload_slot(i);
        let Some(host) = self.host else { return };
        let fill = self.s.fill.clone();
        let paused = self.slots[i].paused;
        let (volume, speed, looped) = (self.s.volume as f64 / 100.0, self.s.speed, self.s.loop_video);
        let slot = &mut self.slots[i];
        let (Some(file), Some(kind)) = (slot.file().map(str::to_string), slot.kind()) else {
            slot.layer = Layer::Empty;
            return;
        };
        let Some(h) = desktop::create_layer(&host, &slot.mon) else {
            slot.layer = Layer::Error;
            return;
        };
        slot.hwnd = Some(h);
        let (w, hh) = (slot.mon.w, slot.mon.h);
        slot.layer = match kind {
            Kind::Image => match picture::show_image(h, &file, &fill, w, hh) {
                Ok(dib) => Layer::Image(dib),
                Err(_) => Layer::Error,
            },
            Kind::Gif => match Gif::open(&file, &fill, w, hh) {
                Ok(mut g) => match g.step(h) {
                    Ok(delay) => {
                        if !paused && g.frames() > 1 {
                            unsafe { SetTimer(Some(self.hwnd), TIMER_GIF + i, delay, None) };
                        }
                        Layer::Gif(g)
                    }
                    Err(_) => Layer::Error,
                },
                Err(_) => Layer::Error,
            },
            Kind::Video => Layer::Video(Video::start(
                h,
                Opts { path: file, fill, volume, muted: true, speed, looped, start, playing: !paused, w: w as u32, h: hh as u32 },
            )),
        };
        slot.changed_at = Instant::now();
    }

    fn gif_step(&mut self, i: usize) {
        let hwnd = self.hwnd;
        let Some(slot) = self.slots.get_mut(i) else { return };
        let (Layer::Gif(g), Some(h)) = (&mut slot.layer, slot.hwnd) else { return };
        let delay = g.step(h).unwrap_or(1000);
        if !slot.paused {
            unsafe { SetTimer(Some(hwnd), TIMER_GIF + i, delay, None) };
        }
    }

    fn next(&mut self, i: usize) {
        let len = self.slots[i].files.len();
        if len < 2 {
            return;
        }
        let cur = self.slots[i].idx;
        self.slots[i].idx = if self.s.shuffle { (cur + 1 + self.rand(len - 1)) % len } else { (cur + 1) % len };
        self.load(i, 0.0);
    }

    fn next_all(&mut self) {
        for i in 0..self.slots.len() {
            self.next(i);
        }
        self.tick();
    }

    fn apply_settings(&mut self, new: Settings) {
        let old = std::mem::replace(&mut self.s, new);
        let mut reload_all = old.fill != self.s.fill || old.loop_video != self.s.loop_video;
        reload_all |= self.slots.len() != monitors::list().len();
        if reload_all {
            // Заполнение и зацикливание меняются на ходу у видео — остальное проще перерисовать.
            for i in 0..self.slots.len() {
                let files = usable(self.s.files_for(&self.slots[i].mon.id, self.hour));
                if files != self.slots[i].files {
                    self.slots[i].idx = self.first_index(files.len());
                    self.slots[i].files = files;
                    self.load(i, 0.0);
                    continue;
                }
                match &self.slots[i].layer {
                    Layer::Video(v) => {
                        v.send(Cmd::Fill(self.s.fill.clone()));
                        v.send(Cmd::Loop(self.s.loop_video));
                    }
                    Layer::Image(_) | Layer::Gif(_) => self.load(i, 0.0),
                    _ => {}
                }
            }
        } else {
            self.sync_files();
        }
        for slot in &mut self.slots {
            if let Layer::Video(v) = &slot.layer {
                v.send(Cmd::Volume(self.s.volume as f64 / 100.0));
                v.send(Cmd::Speed(self.s.speed));
            }
            slot.muted = None;
        }
        self.tick();
    }

    /// Список обоев поменялся (правка или смена дня и ночи): показываем новый,
    /// но текущий файл, если он остался в списке, не перезапускаем.
    fn sync_files(&mut self) {
        for i in 0..self.slots.len() {
            let files = usable(self.s.files_for(&self.slots[i].mon.id, self.hour));
            if files != self.slots[i].files {
                let cur = self.slots[i].file().map(str::to_string);
                let keep = cur.as_ref().and_then(|c| files.iter().position(|f| f == c));
                self.slots[i].files = files;
                match keep {
                    Some(k) => self.slots[i].idx = k,
                    None => {
                        self.slots[i].idx = self.first_index(self.slots[i].files.len());
                        self.load(i, 0.0);
                    }
                }
            }
        }
    }

    /// Раз в секунду: решаем, что играть, что поставить на паузу, а что выгрузить.
    fn tick(&mut self) {
        let hour = local_hour();
        if hour != self.hour {
            self.hour = hour;
            if self.s.day_night {
                self.sync_files();
            }
        }
        let mons: Vec<Monitor> = self.slots.iter().map(|s| s.mon.clone()).collect();
        let env = policy::sample(&mons);
        let s = &self.s;
        let audio_slot = self.slots.iter().position(|sl| matches!(sl.layer, Layer::Video(_)));
        let unload_after = Duration::from_secs(s.unload_after as u64);
        let mut reload = Vec::new();
        let mut advance = Vec::new();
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
                Layer::Video(_) | Layer::Gif(_) if long_hidden => {
                    // Никто не видит — освобождаем память и декодер. Окно тоже убираем:
                    // под ним обычные обои Windows, их и увидят первые доли секунды после возврата.
                    if let Layer::Video(v) = &slot.layer {
                        slot.pos = v.shared.position();
                    }
                    slot.layer = Layer::Unloaded;
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_GIF + i);
                    }
                    if let Some(h) = slot.hwnd.take() {
                        unsafe {
                            let _ = DestroyWindow(h);
                        }
                    }
                }
                Layer::Unloaded if !hidden => reload.push((i, slot.pos)),
                Layer::Video(v) => {
                    let sh = &v.shared;
                    if sh.error.load(Ordering::SeqCst) || !sh.alive.load(Ordering::SeqCst) {
                        if slot.files.len() > 1 {
                            advance.push(i);
                        } else {
                            slot.layer = Layer::Error;
                        }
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
        for (i, pos) in reload {
            self.load(i, pos);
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
            screens: self
                .slots
                .iter()
                .enumerate()
                .map(|(i, sl)| ScreenStatus {
                    id: sl.mon.id.clone(),
                    file: sl.file().unwrap_or_default().to_string(),
                    kind: match sl.kind() {
                        Some(Kind::Image) => "image",
                        Some(Kind::Gif) => "gif",
                        Some(Kind::Video) => "video",
                        None => "empty",
                    }
                    .into(),
                    state: match &sl.layer {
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
            user_paused: false,
            locked: false,
            rng: seed,
            last_status: String::new(),
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            hour: local_hour(),
        };
        ENGINE.with(|e| *e.borrow_mut() = Some(engine));
        tray(hwnd, NIM_ADD);
        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        with(|e| e.rebuild());
        SetTimer(Some(hwnd), TIMER_TICK, 1000, None);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

