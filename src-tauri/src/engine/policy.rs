//! Что сейчас происходит на экране: игра или окно на весь экран, батарея,
//! сколько рабочего стола видно на каждом мониторе. Опрашивается раз в секунду — это дёшево.

use crate::monitors::Monitor;
use windows::{
    core::BOOL,
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
            Gdi::*,
        },
        System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
        UI::{
            Shell::{SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN},
            WindowsAndMessaging::*,
        },
    },
};

pub struct Env {
    /// Игра или программа на весь экран — на каком мониторе (индекс), если есть.
    pub fullscreen: Option<usize>,
    pub battery: bool,
    /// Какая доля рабочей области монитора не закрыта окнами (0…1).
    pub visible: Vec<f32>,
    /// В фокусе сам рабочий стол.
    pub desktop_focused: bool,
}

fn class(h: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

fn is_shell(h: HWND) -> bool {
    matches!(class(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

fn frame(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, std::mem::size_of::<RECT>() as u32).is_err() {
            GetWindowRect(h, &mut r).ok()?;
        }
    }
    (r.right > r.left && r.bottom > r.top).then_some(r)
}

/// Окна, которые реально закрывают рабочий стол: видимые, не свёрнутые, не спрятанные системой,
/// не прозрачные оверлеи (FPS-счётчики, оверлей Discord и т. п.).
unsafe extern "system" fn collect(h: HWND, data: LPARAM) -> BOOL {
    let out = &mut *(data.0 as *mut Vec<RECT>);
    if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || is_shell(h) {
        return true.into();
    }
    let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
    if ex.contains(WS_EX_TRANSPARENT) || ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE) {
        return true.into();
    }
    let mut cloaked = 0u32;
    if DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4).is_ok() && cloaked != 0 {
        return true.into();
    }
    if let Some(r) = frame(h) {
        out.push(r);
    }
    true.into()
}

fn region_area(rgn: HRGN) -> i64 {
    unsafe {
        let size = GetRegionData(rgn, 0, None);
        if size == 0 {
            return 0;
        }
        let mut buf = vec![0u8; size as usize];
        if GetRegionData(rgn, size, Some(buf.as_mut_ptr() as *mut RGNDATA)) == 0 {
            return 0;
        }
        let hdr = &*(buf.as_ptr() as *const RGNDATAHEADER);
        let rects = std::slice::from_raw_parts(buf.as_ptr().add(hdr.dwSize as usize) as *const RECT, hdr.nCount as usize);
        rects.iter().map(|r| (r.right - r.left) as i64 * (r.bottom - r.top) as i64).sum()
    }
}

pub fn sample(monitors: &[Monitor]) -> Env {
    unsafe {
        let mut wins: Vec<RECT> = Vec::new();
        let _ = EnumWindows(Some(collect), LPARAM(&mut wins as *mut _ as isize));
        let visible = monitors
            .iter()
            .map(|m| {
                let [l, t, r, b] = m.work;
                let total = (r - l) as i64 * (b - t) as i64;
                if total <= 0 {
                    return 1.0;
                }
                let rgn = CreateRectRgn(l, t, r, b);
                for w in &wins {
                    if w.right <= l || w.left >= r || w.bottom <= t || w.top >= b {
                        continue;
                    }
                    let wr = CreateRectRgn(w.left, w.top, w.right, w.bottom);
                    CombineRgn(Some(rgn), Some(rgn), Some(wr), RGN_DIFF);
                    let _ = DeleteObject(wr.into());
                }
                let left = region_area(rgn);
                let _ = DeleteObject(rgn.into());
                left as f32 / total as f32
            })
            .collect();

        let fg = GetForegroundWindow();
        let desktop_focused = !fg.is_invalid() && is_shell(fg);
        let mut fullscreen = None;
        if !fg.is_invalid() && !desktop_focused {
            // QUNS_BUSY не берём: он «залипает» из-за оверлеев и записи экрана.
            let busy = matches!(SHQueryUserNotificationState(), Ok(s) if s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE);
            if let Some(r) = frame(fg) {
                let cx = r.left / 2 + r.right / 2;
                let cy = r.top / 2 + r.bottom / 2;
                let idx = monitors.iter().position(|m| cx >= m.x && cx < m.x + m.w && cy >= m.y && cy < m.y + m.h);
                if let Some(i) = idx {
                    let m = &monitors[i];
                    // Окно без рамок размером с монитор (так работают почти все игры) — тоже «на весь экран».
                    let covers = r.left <= m.x && r.top <= m.y && r.right >= m.x + m.w && r.bottom >= m.y + m.h;
                    if busy || covers {
                        fullscreen = Some(i);
                    }
                }
            }
        }

        let mut ps = SYSTEM_POWER_STATUS::default();
        let battery = GetSystemPowerStatus(&mut ps).is_ok() && (ps.ACLineStatus == 0 || ps.SystemStatusFlag == 1);
        Env { fullscreen, battery, visible, desktop_focused }
    }
}
