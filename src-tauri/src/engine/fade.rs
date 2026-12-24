//! Плавная смена обоев. Новые обои рисуются в своём окне поверх старых, окно из прозрачного
//! становится непрозрачным — смешивает их видеокарта (DWM), одинаково для картинок, GIF и видео.
//! Старое видео на время перехода замирает, так что два видео одновременно не декодируются.

use std::time::Duration;

pub const TIME: Duration = Duration::from_millis(700);
/// Столько ждём первый кадр нового видео (старые обои всё это время на экране).
pub const WAIT: Duration = Duration::from_secs(3);

/// Непрозрачность нового окна спустя t от начала: плавный разгон и торможение.
pub fn alpha(t: Duration) -> u8 {
    let x = (t.as_secs_f32() / TIME.as_secs_f32()).min(1.0);
    (x * x * (3.0 - 2.0 * x) * 255.0).round() as u8
}

/// Игра, закрытый стол, блокировка, батарея — меняем сразу, без лишней работы.
/// На ручной паузе пользователь смотрит на стол и сам нажал «Следующие» — там переход нужен.
pub fn allowed(pause_reason: &str) -> bool {
    matches!(pause_reason, "" | "user")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_grows_from_zero_to_full() {
        assert_eq!(alpha(Duration::ZERO), 0);
        assert_eq!(alpha(TIME / 2), 128);
        assert_eq!(alpha(TIME), 255);
        assert_eq!(alpha(TIME * 9), 255);
        let v: Vec<u8> = (0..=70).map(|i| alpha(Duration::from_millis(i * 10))).collect();
        assert!(v.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn no_fade_when_saving_power() {
        assert!(allowed("") && allowed("user"));
        for r in ["fullscreen", "battery", "covered", "locked"] {
            assert!(!allowed(r), "{r}");
        }
    }
}
