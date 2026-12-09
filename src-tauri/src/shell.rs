//! Системные мелочи для окна настроек: выбор файлов, миниатюры, автозапуск,
//! связь с движком и сколько он ест памяти и процессора.

use crate::settings::*;
use serde::Serialize;
use std::{process::Command, sync::Mutex};
use windows::{
    core::{w, Result, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, FILETIME, HWND, LPARAM, SIZE, WPARAM},
        Graphics::Gdi::*,
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED},
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2},
            Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ},
            Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{
            Shell::{Common::COMDLG_FILTERSPEC, *},
            WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE},
        },
    },
};

/* ------------------------------------------------------------------ движок */

pub fn engine_window() -> Option<HWND> {
    unsafe { FindWindowW(w!("ProryvWallpaperEngine"), PCWSTR::null()).ok() }
}

pub fn start_engine() {
    if engine_window().is_none() {
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new(exe).arg("--engine").spawn();
        }
    }
}

pub fn post(msg: u32) -> bool {
    match engine_window() {
        Some(h) => unsafe { PostMessageW(Some(h), msg, WPARAM(0), LPARAM(0)).is_ok() },
        None => false,
    }
}

pub fn quit_engine() {
    post(WM_CLOSE);
}

#[derive(Serialize, Default)]
pub struct EngineInfo {
    pub running: bool,
    /// Личная память в физической RAM — то, что показывает «Диспетчер задач».
    pub memory: u64,
    /// Выделенная личная память (commit).
    pub private: u64,
    /// Загрузка всего процессора в процентах, как в «Диспетчере задач».
    pub cpu: f64,
    pub status: Option<Status>,
}

static CPU: Mutex<Option<(u32, u64, std::time::Instant)>> = Mutex::new(None);

fn ft(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}

pub fn engine_info() -> EngineInfo {
    let Some(status) = Status::load().filter(|_| engine_window().is_some()) else {
        return EngineInfo::default();
    };
    let mut info = EngineInfo { running: true, ..Default::default() };
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, status.pid) {
            let mut pm = PROCESS_MEMORY_COUNTERS_EX2 { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
            if GetProcessMemoryInfo(h, &mut pm as *mut _ as *mut PROCESS_MEMORY_COUNTERS, pm.cb).is_ok() {
                info.memory = pm.PrivateWorkingSetSize as u64;
                info.private = pm.PrivateUsage as u64;
            }
            let (mut c, mut e, mut k, mut u) = Default::default();
            if GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u).is_ok() {
                let busy = ft(k) + ft(u);
                let now = std::time::Instant::now();
                let mut last = CPU.lock().unwrap();
                if let Some((pid, b0, t0)) = *last {
                    let wall = now.duration_since(t0).as_nanos() as f64 / 100.0;
                    if pid == status.pid && wall > 0.0 {
                        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
                        info.cpu = (busy.saturating_sub(b0) as f64 / wall / cores * 100.0).clamp(0.0, 100.0);
                    }
                }
                *last = Some((status.pid, busy, now));
            }
            let _ = CloseHandle(h);
        }
    }
    info.status = Some(status);
    info
}

/* -------------------------------------------------------------- автозапуск */

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_NAME: PCWSTR = w!("Proryv Wallpaper");

pub fn set_autostart(on: bool) {
    unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else { return };
            let cmd: Vec<u16> = format!("\"{}\" --engine", exe.display()).encode_utf16().chain(Some(0)).collect();
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, REG_SZ.0, Some(cmd.as_ptr() as _), (cmd.len() * 2) as u32);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME);
        }
    }
}

/* ----------------------------------------------------------- выбор файлов */

/// COM-диалогам нужен свой однопоточный поток.
fn in_sta<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let r = f();
        unsafe { CoUninitialize() };
        r
    })
    .join()
    .expect("поток диалога упал")
}

pub fn pick_files(owner: isize, en: bool) -> Vec<String> {
    in_sta(move || unsafe { pick(HWND(owner as _), en).unwrap_or_default() })
}

unsafe fn pick(owner: HWND, en: bool) -> Result<Vec<String>> {
    let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
    dlg.SetOptions(dlg.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
    let spec = w!("*.jpg;*.jpeg;*.jfif;*.png;*.bmp;*.webp;*.tif;*.tiff;*.heic;*.avif;*.gif;*.mp4;*.m4v;*.mov;*.webm;*.mkv;*.avi;*.wmv");
    let (name, title) = if en {
        (w!("Pictures, GIF and video"), w!("Choose wallpapers"))
    } else {
        (w!("Картинки, GIF и видео"), w!("Выберите обои"))
    };
    dlg.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: name, pszSpec: spec }])?;
    dlg.SetTitle(title)?;
    if dlg.Show(Some(owner)).is_err() {
        return Ok(Vec::new()); // отмена
    }
    let items = dlg.GetResults()?;
    let mut out = Vec::new();
    for i in 0..items.GetCount()? {
        let p: PWSTR = items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
        out.push(p.to_string().unwrap_or_default());
        CoTaskMemFree(Some(p.0 as _));
    }
    Ok(out)
}

/* --------------------------------------------------------------- миниатюры */

/// Миниатюра из кеша проводника (картинки, GIF и видео) — как data:-ссылка BMP.
pub fn thumbnail(path: String) -> Option<String> {
    in_sta(move || unsafe { thumb(&path).ok() })
}

unsafe fn thumb(path: &str) -> Result<String> {
    let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
    let bmp = item.GetImage(SIZE { cx: 320, cy: 180 }, SIIGBF_RESIZETOFIT)?;
    let mut bm = BITMAP::default();
    GetObjectW(bmp.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as _));
    let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: h, biPlanes: 1, biBitCount: 24, biCompression: BI_RGB.0, ..Default::default() },
        ..Default::default()
    };
    let stride = ((w * 3 + 3) & !3) as usize;
    let mut px = vec![0u8; stride * h as usize];
    let dc = GetDC(None);
    let n = GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
    ReleaseDC(None, dc);
    let _ = DeleteObject(bmp.into());
    if n == 0 {
        return Err(windows::core::Error::from_thread());
    }
    // Файл BMP: заголовок файла + заголовок картинки + строки снизу вверх (как отдал GetDIBits).
    let mut f = Vec::with_capacity(54 + px.len());
    f.extend_from_slice(b"BM");
    f.extend_from_slice(&((54 + px.len()) as u32).to_le_bytes());
    f.extend_from_slice(&[0; 4]);
    f.extend_from_slice(&54u32.to_le_bytes());
    for v in [40u32, w as u32, h as u32] {
        f.extend_from_slice(&v.to_le_bytes());
    }
    f.extend_from_slice(&1u16.to_le_bytes());
    f.extend_from_slice(&24u16.to_le_bytes());
    f.extend_from_slice(&[0; 24]);
    f.extend_from_slice(&px);
    Ok(format!("data:image/bmp;base64,{}", base64(&f)))
}

fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_rfc() {
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foobar"), "Zm9vYmFy");
    }
}
