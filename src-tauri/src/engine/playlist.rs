//! Что показывать дальше: выбор следующих обоев и файлы, которых сейчас нет на диске.

use std::time::{Duration, Instant};

/// Следующие обои после cur, пропуская те, что не открылись. rand(n) — случайное 0…n-1.
pub fn next(cur: usize, len: usize, shuffle: bool, bad: impl Fn(usize) -> bool, rand: impl FnOnce(usize) -> usize) -> Option<usize> {
    let good: Vec<usize> = (1..len).map(|k| (cur + k) % len).filter(|&i| !bad(i)).collect();
    match good.len() {
        0 => None,
        n if shuffle => Some(good[rand(n)]),
        _ => Some(good[0]),
    }
}

/// Список поменялся: оставить текущий файл (он теперь на этом месте), показать другой или начать список сначала.
#[derive(Debug, PartialEq)]
pub enum Pick {
    Keep(usize),
    Load(usize),
    First,
}

/// cur — что на экране, wanted — что было бы на экране, если бы файл не пропал с диска.
pub fn pick(files: &[String], cur: Option<&str>, wanted: Option<&str>) -> Pick {
    let find = |f: Option<&str>| f.and_then(|f| files.iter().position(|x| x == f));
    if let Some(i) = find(wanted) {
        return Pick::Load(i);
    }
    find(cur).map_or(Pick::First, Pick::Keep)
}

/// Когда снова поискать пропавшие файлы: сначала часто, потом всё реже — диск зря не будим.
/// Новый диск или флешка (WM_DEVICECHANGE) начинают отсчёт заново.
pub struct Recheck {
    at: Instant,
    delay: Duration,
}

impl Recheck {
    const FIRST: Duration = Duration::from_secs(2);
    const MAX: Duration = Duration::from_secs(120);

    pub fn new(now: Instant) -> Self {
        Self { at: now + Self::FIRST, delay: Self::FIRST }
    }

    pub fn due(&mut self, now: Instant) -> bool {
        if now < self.at {
            return false;
        }
        self.delay = (self.delay * 2).min(Self::MAX);
        self.at = now + self.delay;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn next_skips_bad_and_wraps() {
        let ok = |_| false;
        assert_eq!(next(0, 3, false, ok, |_| 0), Some(1));
        assert_eq!(next(2, 3, false, ok, |_| 0), Some(0));
        assert_eq!(next(0, 3, false, |i| i == 1, |_| 0), Some(2));
        assert_eq!(next(0, 1, false, ok, |_| 0), None);
        assert_eq!(next(0, 0, false, ok, |_| 0), None);
        assert_eq!(next(0, 3, false, |_| true, |_| 0), None);
        // Вперемешку: тот же файл два раза подряд не выпадает.
        for r in 0..3 {
            assert_ne!(next(1, 4, true, ok, |n| r % n), Some(1));
        }
    }

    #[test]
    fn returned_file_comes_back() {
        // Диск отвалился: показываем b, ждём a. Диск вернулся — снова a.
        assert_eq!(pick(&v(&["b"]), Some("a"), None), Pick::First);
        assert_eq!(pick(&v(&["b"]), Some("b"), Some("a")), Pick::Keep(0));
        assert_eq!(pick(&v(&["a", "b"]), Some("b"), Some("a")), Pick::Load(0));
        // Единственные обои вернулись на пустой экран.
        assert_eq!(pick(&v(&["a"]), None, Some("a")), Pick::Load(0));
        // Поменяли порядок — текущие обои не перезапускаются.
        assert_eq!(pick(&v(&["c", "b", "a"]), Some("a"), None), Pick::Keep(2));
    }

    #[test]
    fn recheck_slows_down() {
        let t0 = Instant::now();
        let mut r = Recheck::new(t0);
        let checks = (0..3600).filter(|s| r.due(t0 + Duration::from_secs(*s))).count();
        assert!((25..=40).contains(&checks), "за час {checks} проверок");
        assert!(!Recheck::new(t0).due(t0));
    }
}
