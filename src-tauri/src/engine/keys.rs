//! Горячие клавиши: строка из окна настроек ("Ctrl+Alt+KeyP") → то, что понимает RegisterHotKey.

use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT};

fn number(s: &str, max: u32) -> Option<u32> {
    s.parse().ok().filter(|n| *n <= max)
}

/// Имя клавиши — KeyboardEvent.code. Список тот же, что в KEYS (ui/app.js).
fn vk(code: &str) -> Option<u32> {
    if let Some(c) = code.strip_prefix("Key") {
        return match c.as_bytes() {
            [b @ b'A'..=b'Z'] => Some(*b as u32),
            _ => None,
        };
    }
    if let Some(n) = code.strip_prefix("Digit") {
        return number(n, 9).map(|n| 0x30 + n);
    }
    if let Some(n) = code.strip_prefix('F') {
        return number(n, 24).filter(|n| *n > 0).map(|n| 0x6F + n);
    }
    if let Some(n) = code.strip_prefix("Numpad").and_then(|n| number(n, 9)) {
        return Some(0x60 + n);
    }
    Some(match code {
        "Pause" => 0x13,
        "Space" => 0x20,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "End" => 0x23,
        "Home" => 0x24,
        "ArrowLeft" => 0x25,
        "ArrowUp" => 0x26,
        "ArrowRight" => 0x27,
        "ArrowDown" => 0x28,
        "Insert" => 0x2D,
        "NumpadMultiply" => 0x6A,
        "NumpadAdd" => 0x6B,
        "NumpadSubtract" => 0x6D,
        "NumpadDecimal" => 0x6E,
        "NumpadDivide" => 0x6F,
        "ScrollLock" => 0x91,
        _ => return None,
    })
}

pub fn parse(s: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut parts: Vec<&str> = s.split('+').collect();
    let key = vk(parts.pop()?)?;
    let mut mods = MOD_NOREPEAT;
    for p in parts {
        mods |= match p {
            "Ctrl" => MOD_CONTROL,
            "Alt" => MOD_ALT,
            "Shift" => MOD_SHIFT,
            _ => return None,
        };
    }
    Some((mods, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_combos() {
        assert_eq!(parse("Ctrl+Alt+KeyP"), Some((MOD_NOREPEAT | MOD_CONTROL | MOD_ALT, 0x50)));
        assert_eq!(parse("Shift+F5"), Some((MOD_NOREPEAT | MOD_SHIFT, 0x74)));
        assert_eq!(parse("F24"), Some((MOD_NOREPEAT, 0x87)));
        assert_eq!(parse("Ctrl+Numpad7"), Some((MOD_NOREPEAT | MOD_CONTROL, 0x67)));
        assert_eq!(parse("Ctrl+Digit1"), Some((MOD_NOREPEAT | MOD_CONTROL, 0x31)));
        for bad in ["", "Ctrl", "Ctrl+", "F0", "F25", "Hyper+KeyA", "KeyЙ", "Digit10"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
