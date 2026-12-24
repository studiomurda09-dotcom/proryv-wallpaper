//! Окно под значками рабочего стола.
//! Windows 11 24H2+: Progman → WorkerW (дочернее) — в него и кладём свои окна.
//! Старые версии: после сообщения 0x052C за окном со значками появляется отдельный WorkerW.

use windows::{
    core::{w, BOOL, PCWSTR},
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::MapWindowPoints,
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
};

use crate::monitors::Monitor;

#[derive(Clone, Copy)]
pub struct Host {
    pub parent: HWND,
    /// Старая схема: свой WorkerW, который после выхода надо перерисовать.
    pub legacy: bool,
}

unsafe extern "system" fn find_defview(h: HWND, data: LPARAM) -> BOOL {
    if FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok() {
        if let Ok(worker) = FindWindowExW(None, Some(h), w!("WorkerW"), PCWSTR::null()) {
            *(data.0 as *mut HWND) = worker;
            return false.into();
        }
    }
    true.into()
}

pub fn host() -> Option<Host> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), PCWSTR::null()).ok()?;
        // Просим проводник создать слой между картинкой и значками.
        let mut res = 0usize;
        let _ = SendMessageTimeoutW(progman, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, Some(&mut res));
        let _ = SendMessageTimeoutW(progman, 0x052C, WPARAM(0), LPARAM(0), SMTO_NORMAL, 1000, Some(&mut res));
        if let Ok(worker) = FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null()) {
            return Some(Host { parent: worker, legacy: false });
        }
        let mut worker = HWND::default();
        let _ = EnumWindows(Some(find_defview), LPARAM(&mut worker as *mut _ as isize));
        if !worker.is_invalid() {
            return Some(Host { parent: worker, legacy: true });
        }
        Some(Host { parent: progman, legacy: true })
    }
}

unsafe extern "system" fn layer_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // Клики проходят насквозь — к рабочему столу.
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            super::picture::paint(h);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

pub fn register_class() {
    unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(layer_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            lpszClassName: w!("ProryvWallpaperLayer"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
    }
}

/// Прямоугольник монитора в координатах родительского окна.
pub fn local_rect(host: &Host, m: &Monitor) -> RECT {
    let mut pts = [POINT { x: m.x, y: m.y }, POINT { x: m.x + m.w, y: m.y + m.h }];
    unsafe {
        MapWindowPoints(None, Some(host.parent), &mut pts);
    }
    RECT { left: pts[0].x, top: pts[0].y, right: pts[1].x, bottom: pts[1].y }
}

/// Слоёное (layered) дочернее окно: так его показывает и новый рабочий стол Windows 11.
/// alpha — начальная непрозрачность: при плавной смене окно сначала не видно.
pub fn create_layer(host: &Host, m: &Monitor, alpha: u8) -> Option<HWND> {
    let r = local_rect(host, m);
    unsafe {
        let h = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            w!("ProryvWallpaperLayer"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_DISABLED,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            Some(host.parent),
            None,
            Some(GetModuleHandleW(None).ok()?.into()),
            None,
        )
        .map_err(|e| crate::settings::log(format!("окно обоев: {e}")))
        .ok()?;
        // Слоёное окно с обычной отрисовкой: видео рисует цепочка DXGI,
        // картинки и GIF — WM_PAINT. UpdateLayeredWindow здесь не годится: Windows 11 24H2+
        // такие дочерние окна внутри WorkerW не показывает.
        set_alpha(h, alpha);
        let _ = SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        Some(h)
    }
}

pub fn set_alpha(h: HWND, alpha: u8) {
    unsafe {
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), alpha, LWA_ALPHA);
    }
}

/// После выхода в старой схеме Windows не всегда сама перерисовывает картинку — просим её.
pub fn refresh_wallpaper() {
    unsafe {
        let mut buf = [0u16; 520];
        if SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr() as _), Default::default()).is_ok() {
            let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(buf.as_mut_ptr() as _), Default::default());
        }
    }
}
