//! Почему обои не открылись: код ошибки Windows → короткий код, который окно настроек
//! показывает понятными словами (REASONS в ui/app.js).

use windows::core::HRESULT;

pub const MISSING: &str = "missing";

/// WINCODEC_ERR_COMPONENTNOTFOUND
const WIC_NO_CODEC: u32 = 0x8898_2F50;

fn classify(hr: HRESULT) -> &'static str {
    match hr.0 as u32 {
        // Нет файла, папки, диска, устройства или сетевого пути
        0x8007_0002 | 0x8007_0003 | 0x8007_000F | 0x8007_0015 | 0x8007_0035 | 0x8007_0043 | 0x8007_048F | 0xC00D_001A => MISSING,
        0x8007_0005 => "denied",
        0x8007_0020 | 0x8007_0021 => "busy",
        // Второй — MF_E_TOPO_CODEC_NOT_FOUND
        WIC_NO_CODEC | 0xC00D_5212 => "codec",
        // WIC: неизвестный формат, битый заголовок, кадр или поток; MF: неподдерживаемый контейнер или формат
        0x8898_2F07 | 0x8898_2F60..=0x8898_2F63 | 0x8898_2F70 | 0x8898_2F72 | 0xC00D_36B4 | 0xC00D_36C4 | 0xC00D_36CB | 0xC00D_3E85 => "broken",
        0x8007_000E | 0x8007_0008 => "memory",
        // DXGI и Direct3D
        0x887A_0000..=0x887A_FFFF | 0x887C_0000..=0x887C_FFFF => "gpu",
        _ => "other",
    }
}

/// Файла может не быть, даже если ошибка об этом молчит (выдернули флешку во время показа).
pub fn reason(path: &str, hr: HRESULT) -> &'static str {
    let p = std::path::Path::new(path);
    if !p.is_file() {
        return MISSING;
    }
    // На битый JPG или PNG Windows тоже отвечает «нет кодека»; по-настоящему его не хватает HEIC и AVIF.
    let needs_codec = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("heic") || e.eq_ignore_ascii_case("avif"));
    if hr.0 as u32 == WIC_NO_CODEC && !needs_codec { "broken" } else { classify(hr) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        for (hr, want) in [
            (0x8007_0002u32, "missing"),
            (0x8007_0005, "denied"),
            (0x8898_2F50, "codec"),
            (0xC00D_5212, "codec"),
            (0x8898_2F07, "broken"),
            (0xC00D_36C4, "broken"),
            (0x887A_0005, "gpu"),
            (0x8000_4005, "other"),
        ] {
            assert_eq!(classify(HRESULT(hr as i32)), want, "{hr:#x}");
        }
        // Любой существующий файл с «обычным» расширением — повреждён, а не «нет кодека».
        assert_eq!(reason(&std::env::current_exe().unwrap().to_string_lossy(), HRESULT(WIC_NO_CODEC as i32)), "broken");
        assert_eq!(reason(r"Z:\нет\такого.jpg", HRESULT(0x8000_4005u32 as i32)), MISSING);
    }
}
