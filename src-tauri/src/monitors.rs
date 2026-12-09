//! Список мониторов в физических пикселях. Нужен и движку, и окну настроек (схема экранов).

use serde::Serialize;
use windows::{
    core::{BOOL, PCWSTR},
    Win32::{
        Foundation::{LPARAM, RECT},
        Graphics::Gdi::{EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, DISPLAY_DEVICEW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW},
        UI::WindowsAndMessaging::{EDD_GET_DEVICE_INTERFACE_NAME, MONITORINFOF_PRIMARY},
    },
};

#[derive(Serialize, Clone, Debug)]
pub struct Monitor {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub primary: bool,
    /// Рабочая область (без панели задач): left, top, right, bottom.
    #[serde(skip)]
    pub work: [i32; 4],
}

fn wstr(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let out = &mut *(data.0 as *mut Vec<Monitor>);
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(m, &mut mi as *mut _ as *mut MONITORINFO).as_bool() {
        let device = wstr(&mi.szDevice);
        let mut dd = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // Путь устройства монитора не меняется при перестановке разъёмов — им и помечаем экран.
        let (id, name) = if EnumDisplayDevicesW(PCWSTR(mi.szDevice.as_ptr()), 0, &mut dd, EDD_GET_DEVICE_INTERFACE_NAME).as_bool() {
            (wstr(&dd.DeviceID), wstr(&dd.DeviceString))
        } else {
            (device.clone(), device.clone())
        };
        let r = mi.monitorInfo.rcMonitor;
        out.push(Monitor {
            id: if id.is_empty() { device } else { id },
            name,
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
            primary: mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            work: [mi.monitorInfo.rcWork.left, mi.monitorInfo.rcWork.top, mi.monitorInfo.rcWork.right, mi.monitorInfo.rcWork.bottom],
        });
    }
    true.into()
}

pub fn list() -> Vec<Monitor> {
    let mut v: Vec<Monitor> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|m| (!m.primary, m.x, m.y));
    v
}
