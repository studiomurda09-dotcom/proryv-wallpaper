//! Настройки и состояние — общие для окна настроек и для движка обоев.
//! Настройки пишет только окно настроек, движок их только читает.
//! Движок пишет status.json — окно настроек показывает из него, что сейчас на экранах.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

/// Сообщения движку (WM_APP + n).
pub const MSG_RELOAD: u32 = 0x8000 + 1;
pub const MSG_TOGGLE_PAUSE: u32 = 0x8000 + 2;
pub const MSG_NEXT: u32 = 0x8000 + 3;
/// Окно настроек записывает сочетание клавиш — движок на это время отпускает свои.
pub const MSG_KEYS_OFF: u32 = 0x8000 + 4;

pub fn data_dir() -> PathBuf {
    env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(env::temp_dir).join("ProryvWallpaper")
}

/// Соседний файл: settings.json → settings.json.bak
fn sibling(path: &Path, ext: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(ext);
    PathBuf::from(p)
}

/// Пауза, которую включил пользователь, переживает перезапуск: пока файл есть — пауза.
/// Отдельно от settings.json, потому что его пишет только окно настроек.
fn pause_file() -> PathBuf {
    data_dir().join("paused")
}
pub fn load_paused() -> bool {
    pause_file().exists()
}
pub fn save_paused(on: bool) {
    if on {
        let _ = fs::create_dir_all(data_dir());
        let _ = fs::write(pause_file(), "");
    } else {
        let _ = fs::remove_file(pause_file());
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Screen {
    /// Устройство монитора или "all", когда на всех мониторах одни обои.
    pub id: String,
    pub files: Vec<String>,
    /// Ночные обои — когда включён режим «день и ночь».
    pub night_files: Vec<String>,
}

/// Свои настройки одних обоев; чего нет — берётся из общих.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct FileOpts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    /// Одни обои растягиваются на все мониторы по очереди (каждый монитор — свой проигрыватель).
    pub same_on_all: bool,
    pub screens: Vec<Screen>,
    /// Путь файла → его собственные настройки.
    pub file_opts: BTreeMap<String, FileOpts>,
    /// Одни обои плавно переходят в другие.
    pub fade: bool,
    /// "cover" | "contain" | "stretch" | "center"
    pub fill: String,
    pub volume: u32,
    pub muted: bool,
    /// Звук только когда рабочий стол на виду.
    pub audio_desktop_only: bool,
    /// Скорость видео, 0.25…2.
    pub speed: f64,
    pub loop_video: bool,
    /// Смена обоев из списка, минут; 0 — не менять.
    pub change_minutes: u32,
    pub shuffle: bool,
    /// Днём одни обои, ночью другие.
    pub day_night: bool,
    /// С какого часа день и с какого ночь, 0…23.
    pub day_from: u32,
    pub night_from: u32,
    pub pause_fullscreen: bool,
    pub pause_battery: bool,
    pub pause_covered: bool,
    /// Через сколько секунд невидимое видео выгружается из памяти вместе с декодером.
    pub unload_after: u32,
    pub autostart: bool,
    /// Горячие клавиши вида "Ctrl+Alt+KeyP"; пусто — не заданы.
    pub hotkey_pause: String,
    pub hotkey_next: String,
    /// "ask" | "on" | "off": без согласия программа в интернет не ходит.
    pub check_updates: String,
    /// "system" | "ru" | "en"
    pub language: String,
    pub theme: String,
    pub accent: String,
    pub backdrop: String,
    pub animations: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            same_on_all: true,
            screens: Vec::new(),
            file_opts: BTreeMap::new(),
            fade: true,
            fill: "cover".into(),
            volume: 40,
            muted: true,
            audio_desktop_only: true,
            speed: 1.0,
            loop_video: true,
            change_minutes: 0,
            shuffle: false,
            day_night: false,
            day_from: 7,
            night_from: 21,
            pause_fullscreen: true,
            pause_battery: true,
            pause_covered: true,
            unload_after: 10,
            autostart: true,
            hotkey_pause: String::new(),
            hotkey_next: String::new(),
            check_updates: "ask".into(),
            language: "system".into(),
            theme: "dark".into(),
            accent: "#ff8a5c".into(),
            backdrop: "none".into(),
            animations: true,
        }
    }
}

impl Settings {
    fn path() -> PathBuf {
        data_dir().join("settings.json")
    }

    pub fn load() -> Self {
        Self::load_from(&Self::path())
    }

    fn read(path: &Path) -> Option<Self> {
        fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok())
    }

    /// Файл испорчен (выключили свет посреди записи) — берём копию .bak, а не сбрасываем всё.
    pub fn load_from(path: &Path) -> Self {
        let mut s = Self::read(path).or_else(|| Self::read(&sibling(path, ".bak"))).unwrap_or_default();
        s.speed = clamp_speed(s.speed);
        s.volume = s.volume.min(100);
        s.day_from = s.day_from.min(23);
        s.night_from = s.night_from.min(23);
        s
    }

    pub fn fill_for(&self, file: &str) -> &str {
        self.file_opts.get(file).and_then(|o| o.fill.as_deref()).unwrap_or(&self.fill)
    }

    pub fn speed_for(&self, file: &str) -> f64 {
        self.file_opts.get(file).and_then(|o| o.speed).map_or(self.speed, clamp_speed)
    }

    /// Ночь ли сейчас по часам пользователя (hour — текущий час, 0…23).
    pub fn is_night(&self, hour: u32) -> bool {
        let (d, n) = (self.day_from, self.night_from);
        if d == n {
            return false;
        }
        // Обычно ночь переходит через полночь: с 21 до 7.
        if n > d { hour >= n || hour < d } else { hour >= n && hour < d }
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&Self::path())
    }

    /// Через временный файл: settings.json всегда либо старый, либо новый целиком.
    /// Прошлая исправная версия остаётся рядом в .bak.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = sibling(path, ".tmp");
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(self)?)?;
        f.sync_all()?;
        drop(f);
        // Испорченный файл поверх исправной копии не кладём.
        if Self::read(path).is_some() {
            let _ = fs::copy(path, sibling(path, ".bak"));
        }
        fs::rename(tmp, path)
    }

    /// Список файлов для монитора. Ночью — ночной, если режим включён и ночные обои есть.
    pub fn files_for(&self, monitor: &str, hour: u32) -> Vec<String> {
        let id = if self.same_on_all { "all" } else { monitor };
        let Some(s) = self.screens.iter().find(|s| s.id == id) else { return Vec::new() };
        if self.day_night && self.is_night(hour) && !s.night_files.is_empty() {
            s.night_files.clone()
        } else {
            s.files.clone()
        }
    }
}

fn clamp_speed(v: f64) -> f64 {
    if v.is_finite() { v.clamp(0.25, 2.0) } else { 1.0 }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct ScreenStatus {
    pub id: String,
    pub file: String,
    /// "image" | "gif" | "video" | "empty" | "error"
    pub kind: String,
    /// "playing" | "paused" | "unloaded" | "static" | "empty" | "error"
    pub state: String,
    /// Почему на паузе: "user" | "fullscreen" | "battery" | "covered" | "locked"
    pub reason: String,
    /// Звук идёт с этого монитора.
    pub audio: bool,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Status {
    pub pid: u32,
    pub paused: bool,
    pub screens: Vec<ScreenStatus>,
    /// Файлы, которые не открылись, и почему (коды — в engine/fail.rs).
    pub errors: BTreeMap<String, String>,
    /// "pause" и/или "next" — сочетания, которые заняла другая программа.
    pub keys_busy: Vec<String>,
}

impl Status {
    fn path() -> PathBuf {
        data_dir().join("status.json")
    }
    pub fn load() -> Option<Self> {
        fs::read(Self::path()).ok().and_then(|b| serde_json::from_slice(&b).ok())
    }
    pub fn save(&self) {
        let _ = fs::create_dir_all(data_dir());
        let tmp = Self::path().with_extension("tmp");
        if fs::write(&tmp, serde_json::to_vec(self).unwrap_or_default()).is_ok() {
            let _ = fs::rename(tmp, Self::path());
        }
    }
    pub fn remove() {
        let _ = fs::remove_file(Self::path());
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Image,
    Gif,
    Video,
}

pub fn kind_of(path: &str) -> Option<Kind> {
    let ext = path.rsplit('.').next()?.to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "jfif" | "png" | "bmp" | "webp" | "tif" | "tiff" | "heic" | "avif" => Some(Kind::Image),
        "gif" => Some(Kind::Gif),
        "mp4" | "m4v" | "mov" | "webm" | "mkv" | "avi" | "wmv" => Some(Kind::Video),
        _ => None,
    }
}

/// Как вписать картинку src в экран dst. Возвращает (обрезка в нормализованных координатах
/// исходника [l, t, r, b], прямоугольник на экране [x, y, w, h]).
pub fn place(fill: &str, sw: u32, sh: u32, dw: u32, dh: u32) -> ([f32; 4], [i32; 4]) {
    let (sw, sh, dw, dh) = (sw.max(1) as f64, sh.max(1) as f64, dw.max(1) as f64, dh.max(1) as f64);
    let (kx, ky) = match fill {
        "stretch" => (dw / sw, dh / sh),
        "contain" => {
            let k = (dw / sw).min(dh / sh);
            (k, k)
        }
        "center" => (1.0, 1.0),
        _ => {
            let k = (dw / sw).max(dh / sh);
            (k, k)
        }
    };
    let (w, h) = (sw * kx, sh * ky);
    let (ox, oy) = ((dw - w) / 2.0, (dh - h) / 2.0);
    // Видимая часть картинки на экране
    let (x0, y0) = (ox.max(0.0), oy.max(0.0));
    let (x1, y1) = ((ox + w).min(dw), (oy + h).min(dh));
    let src = [
        ((x0 - ox) / w) as f32,
        ((y0 - oy) / h) as f32,
        ((x1 - ox) / w) as f32,
        ((y1 - oy) / h) as f32,
    ];
    let dst = [x0.round() as i32, y0.round() as i32, (x1 - x0).round() as i32, (y1 - y0).round() as i32];
    (src, dst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_modes() {
        // 4:3 картинка на 16:9 экране
        let (s, d) = place("cover", 800, 600, 1920, 1080);
        assert_eq!(d, [0, 0, 1920, 1080]);
        assert!((s[1] - 0.125).abs() < 1e-3 && (s[3] - 0.875).abs() < 1e-3);
        let (s, d) = place("contain", 800, 600, 1920, 1080);
        assert_eq!(d, [240, 0, 1440, 1080]);
        assert_eq!(s, [0.0, 0.0, 1.0, 1.0]);
        let (_, d) = place("stretch", 800, 600, 1920, 1080);
        assert_eq!(d, [0, 0, 1920, 1080]);
        let (s, d) = place("center", 800, 600, 1920, 1080);
        assert_eq!(d, [560, 240, 800, 600]);
        assert_eq!(s, [0.0, 0.0, 1.0, 1.0]);
        let (s, d) = place("center", 4000, 2000, 1920, 1080);
        assert_eq!(d, [0, 0, 1920, 1080]);
        assert!((s[0] - 0.26).abs() < 1e-3);
    }

    #[test]
    fn day_and_night() {
        let mut s = Settings { day_night: true, ..Default::default() };
        s.screens.push(Screen { id: "all".into(), files: vec!["day.jpg".into()], night_files: vec!["night.mp4".into()] });
        // По умолчанию день с 7, ночь с 21.
        assert_eq!(s.files_for("A", 6), ["night.mp4"]);
        assert_eq!(s.files_for("A", 7), ["day.jpg"]);
        assert_eq!(s.files_for("A", 20), ["day.jpg"]);
        assert_eq!(s.files_for("A", 21), ["night.mp4"]);
        assert_eq!(s.files_for("A", 0), ["night.mp4"]);
        // Ночь днём (кто работает ночью): ночь с 9 до 18.
        (s.day_from, s.night_from) = (18, 9);
        assert_eq!(s.files_for("A", 12), ["night.mp4"]);
        assert_eq!(s.files_for("A", 19), ["day.jpg"]);
        // Ночных обоев нет — показываем дневные.
        s.screens[0].night_files.clear();
        assert_eq!(s.files_for("A", 12), ["day.jpg"]);
        // Режим выключен — всегда дневные.
        s.screens[0].night_files = vec!["night.mp4".into()];
        s.day_night = false;
        assert_eq!(s.files_for("A", 12), ["day.jpg"]);
        // Одинаковые часы — ночи нет.
        (s.day_night, s.day_from, s.night_from) = (true, 8, 8);
        assert_eq!(s.files_for("A", 23), ["day.jpg"]);
    }

    #[test]
    fn day_and_night_per_monitor() {
        let mut s = Settings { day_night: true, same_on_all: false, ..Default::default() };
        s.screens.push(Screen { id: "A".into(), files: vec!["a-day.jpg".into()], night_files: vec!["a-night.mp4".into()] });
        s.screens.push(Screen { id: "B".into(), files: vec!["b-day.gif".into()], night_files: Vec::new() });
        // Переход через полночь: 23 → 0 → 6 → 7.
        for (hour, a, b) in [(23, "a-night.mp4", "b-day.gif"), (0, "a-night.mp4", "b-day.gif"), (6, "a-night.mp4", "b-day.gif"), (7, "a-day.jpg", "b-day.gif")] {
            assert_eq!(s.files_for("A", hour), [a], "монитор A в {hour}:00");
            assert_eq!(s.files_for("B", hour), [b], "монитор B в {hour}:00");
        }
        // Монитор без своего списка — пусто, чужие обои не берём.
        assert!(s.files_for("C", 23).is_empty());
    }

    #[test]
    fn old_settings_still_load() {
        let s: Settings = serde_json::from_str(r#"{"screens":[{"id":"all","files":["a.jpg"]}],"volume":30}"#).unwrap();
        assert!(!s.day_night);
        assert_eq!(s.files_for("X", 23), ["a.jpg"]);
        assert_eq!(s.volume, 30);
    }

    fn tmp(name: &str) -> PathBuf {
        let d = env::temp_dir().join(format!("proryv-wallpaper-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d.join("settings.json")
    }

    /// Файл ровно в том виде, как его пишет 0.2.0: ничего не теряется, новое — по умолчанию.
    #[test]
    fn settings_0_2_0_survive() {
        let p = tmp("old");
        fs::write(
            &p,
            r##"{"same_on_all":false,"screens":[{"id":"A","files":["C:\\a.jpg","D:\\b.mp4"],"night_files":["C:\\n.gif"]}],
            "fill":"contain","volume":15,"muted":false,"audio_desktop_only":false,"speed":0.5,"loop_video":false,"change_minutes":30,
            "shuffle":true,"day_night":true,"day_from":8,"night_from":22,"pause_fullscreen":false,"pause_battery":false,"pause_covered":false,
            "unload_after":60,"autostart":false,"check_updates":"on","language":"en","theme":"light","accent":"#60a5fa","backdrop":"mica","animations":false}"##,
        )
        .unwrap();
        let old: serde_json::Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
        let s = Settings::load_from(&p);
        s.save_to(&p).unwrap();
        let new: serde_json::Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
        for (k, v) in old.as_object().unwrap() {
            assert_eq!(new.get(k), Some(v), "поле {k}");
        }
        assert!(s.fade && s.file_opts.is_empty() && s.hotkey_pause.is_empty() && s.hotkey_next.is_empty());
        let _ = fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn broken_file_restored_from_backup() {
        let p = tmp("bak");
        let mut s = Settings { volume: 11, ..Default::default() };
        s.screens.push(Screen { id: "all".into(), files: vec!["a.jpg".into()], night_files: Vec::new() });
        s.save_to(&p).unwrap();
        s.volume = 22;
        s.save_to(&p).unwrap(); // вторая запись кладёт первую в .bak
        fs::write(&p, "{\"screens\": [").unwrap();
        let mut back = Settings::load_from(&p);
        assert_eq!(back.volume, 11);
        assert_eq!(back.screens[0].files, ["a.jpg"]);
        // Сохранение поверх испорченного файла исправную копию не затирает.
        back.volume = 33;
        back.save_to(&p).unwrap();
        fs::write(&p, "").unwrap();
        assert_eq!(Settings::load_from(&p).volume, 11);
        // Нет ни файла, ни копии — настройки по умолчанию.
        let _ = fs::remove_dir_all(p.parent().unwrap());
        assert_eq!(Settings::load_from(&p).volume, 40);
    }

    #[test]
    fn own_options_override_common() {
        let mut s = Settings { fill: "contain".into(), speed: 1.5, ..Default::default() };
        s.file_opts.insert("a.mp4".into(), FileOpts { fill: Some("stretch".into()), speed: None });
        s.file_opts.insert("b.mp4".into(), FileOpts { fill: None, speed: Some(99.0) });
        assert_eq!((s.fill_for("a.mp4"), s.speed_for("a.mp4")), ("stretch", 1.5));
        assert_eq!((s.fill_for("b.mp4"), s.speed_for("b.mp4")), ("contain", 2.0));
        assert_eq!((s.fill_for("c.mp4"), s.speed_for("c.mp4")), ("contain", 1.5));
    }

    #[test]
    fn kinds() {
        assert_eq!(kind_of(r"C:\a\B.JPG"), Some(Kind::Image));
        assert_eq!(kind_of("x.gif"), Some(Kind::Gif));
        assert_eq!(kind_of("x.webm"), Some(Kind::Video));
        assert_eq!(kind_of("x.txt"), None);
    }
}

/// Короткий журнал движка (engine.log) — чтобы понять, почему файл не открылся.
pub fn log(msg: impl AsRef<str>) {
    let path = data_dir().join("engine.log");
    // Больше 64 КБ не копим: начинаем заново.
    let append = fs::metadata(&path).map(|m| m.len() < 64 * 1024).unwrap_or(false);
    let _ = fs::create_dir_all(data_dir());
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(append).write(true).truncate(!append).open(&path) {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = writeln!(f, "{t} {}", msg.as_ref());
    }
}
