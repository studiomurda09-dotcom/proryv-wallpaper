//! Картинки и GIF. Готовый кадр храним в DIB и копируем в окно; окно перерисовывает
//! себя из него же (WM_PAINT). UpdateLayeredWindow для дочерних окон внутри WorkerW
//! Windows 11 24H2+ на экран не выводит — поэтому обычная отрисовка.

use crate::settings::place;
use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::{GENERIC_READ, HANDLE, HWND},
        Graphics::{
            Gdi::*,
            Imaging::*,
        },
        System::Com::{CoCreateInstance, StructuredStorage::{PropVariantClear, PropVariantToUInt32, PROPVARIANT}, CLSCTX_INPROC_SERVER},
        UI::WindowsAndMessaging::{GetPropW, RemovePropW, SetPropW},
    },
};

/// Кадр в памяти (32 бита, BGRA) — рисуем в него и отдаём окну.
pub struct Dib {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
}

impl Dib {
    pub fn new(w: i32, h: i32) -> Option<Self> {
        unsafe {
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let old = SelectObject(dc, bmp.into());
            Some(Self { dc, bmp, old, bits: bits as *mut u32, w, h })
        }
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }

    pub fn bytes(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bits as *mut u8, (self.w * self.h * 4) as usize) }
    }

    /// Копирует кадр в окно и запоминает его для WM_PAINT.
    pub fn present(&self, hwnd: HWND) {
        unsafe {
            let _ = SetPropW(hwnd, PROP, Some(HANDLE(self.dc.0)));
            let dc = GetDC(Some(hwnd));
            let _ = BitBlt(dc, 0, 0, self.w, self.h, Some(self.dc), 0, 0, SRCCOPY);
            ReleaseDC(Some(hwnd), dc);
        }
    }
}

/// Свойство окна с HDC кадра — по нему окно перерисовывает себя.
pub const PROP: PCWSTR = w!("ProryvWallpaperFrame");

/// Перерисовка окна из сохранённого кадра (вызывается из WM_PAINT).
pub fn paint(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let src = GetPropW(hwnd, PROP);
        if !src.is_invalid() {
            let r = ps.rcPaint;
            let _ = BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(HDC(src.0)), r.left, r.top, SRCCOPY);
        }
        let _ = EndPaint(hwnd, &ps);
    }
}

/// Перед тем как освободить кадр, отвязываем его от окна.
pub fn forget(hwnd: HWND) {
    unsafe {
        let _ = RemovePropW(hwnd, PROP);
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

const BLACK: u32 = 0xFF00_0000;

fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Вписывает источник в кадр по режиму заполнения.
fn draw_into(f: &IWICImagingFactory, src: &IWICBitmapSource, fill: &str, dib: &mut Dib) -> Result<()> {
    unsafe {
        let (mut sw, mut sh) = (0, 0);
        src.GetSize(&mut sw, &mut sh)?;
        let (s, d) = place(fill, sw, sh, dib.w as u32, dib.h as u32);
        if d[2] <= 0 || d[3] <= 0 {
            return Ok(());
        }
        // Размер всей картинки после масштабирования; видимую часть вырежем из неё.
        let fw = ((d[2] as f64) / (s[2] - s[0]) as f64).round().max(1.0) as u32;
        let fh = ((d[3] as f64) / (s[3] - s[1]) as f64).round().max(1.0) as u32;
        let conv = f.CreateFormatConverter()?;
        conv.Initialize(src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let scaled: IWICBitmapSource = if (fw, fh) == (sw, sh) {
            conv.into()
        } else {
            let sc = f.CreateBitmapScaler()?;
            sc.Initialize(&conv, fw, fh, WICBitmapInterpolationModeHighQualityCubic)?;
            sc.into()
        };
        let x = ((s[0] as f64) * fw as f64).round() as i32;
        let y = ((s[1] as f64) * fh as f64).round() as i32;
        let rc = WICRect { X: x, Y: y, Width: d[2].min(fw as i32 - x), Height: d[3].min(fh as i32 - y) };
        let stride = dib.w as u32 * 4;
        let off = ((d[1] * dib.w + d[0]) * 4) as usize;
        scaled.CopyPixels(&rc, stride, &mut dib.bytes()[off..])?;
        Ok(())
    }
}

/// Статичная картинка: рисуем один раз и сразу освобождаем всю память под кадр.
pub fn show_image(hwnd: HWND, path: &str, fill: &str, w: i32, h: i32) -> Result<Dib> {
    let f = factory()?;
    unsafe {
        let dec = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let frame = dec.GetFrame(0)?;
        let mut dib = Dib::new(w, h).ok_or_else(windows::core::Error::from_thread)?;
        dib.pixels().fill(BLACK);
        draw_into(&f, &frame.into(), fill, &mut dib)?;
        dib.present(hwnd);
        Ok(dib)
    }
}

struct FrameInfo {
    left: u32,
    top: u32,
    w: u32,
    h: u32,
    delay_ms: u32,
    disposal: u32,
}

/// Анимированный GIF: держим открытый декодер и холст размером с сам GIF.
/// Кадры собираем по одному, а растягиваем на экран средствами GDI — это в разы дешевле,
/// чем масштабировать каждый кадр через WIC.
pub struct Gif {
    f: IWICImagingFactory,
    dec: IWICBitmapDecoder,
    count: u32,
    next: u32,
    gw: u32,
    gh: u32,
    canvas: Vec<u32>,
    saved: Option<Vec<u32>>,
    prev: Option<FrameInfo>,
    dib: Dib,
    src: [i32; 4],
    dst: [i32; 4],
}

fn meta(r: &IWICMetadataQueryReader, name: &str) -> u32 {
    unsafe {
        let mut v = PROPVARIANT::default();
        if r.GetMetadataByName(&HSTRING::from(name), &mut v).is_err() {
            return 0;
        }
        let n = PropVariantToUInt32(&v).unwrap_or(0);
        let _ = PropVariantClear(&mut v);
        n
    }
}

/// Не чаще 30 кадров в секунду: глазу на обоях хватает, процессору — легче.
const MIN_FRAME_MS: u32 = 33;

impl Gif {
    pub fn open(path: &str, fill: &str, w: i32, h: i32) -> Result<Self> {
        let f = factory()?;
        unsafe {
            let dec = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
            let count = dec.GetFrameCount()?.max(1);
            let r = dec.GetMetadataQueryReader()?;
            let (mut gw, mut gh) = (meta(&r, "/logscrdesc/Width"), meta(&r, "/logscrdesc/Height"));
            if gw == 0 || gh == 0 {
                dec.GetFrame(0)?.GetSize(&mut gw, &mut gh)?;
            }
            let mut dib = Dib::new(w, h).ok_or_else(windows::core::Error::from_thread)?;
            dib.pixels().fill(BLACK);
            let (s, d) = place(fill, gw, gh, w as u32, h as u32);
            let src = [
                (s[0] * gw as f32).round() as i32,
                (s[1] * gh as f32).round() as i32,
                ((s[2] - s[0]) * gw as f32).round() as i32,
                ((s[3] - s[1]) * gh as f32).round() as i32,
            ];
            SetStretchBltMode(dib.dc, COLORONCOLOR);
            let _ = SetBrushOrgEx(dib.dc, 0, 0, None);
            Ok(Self { f, dec, count, next: 0, gw, gh, canvas: vec![BLACK; (gw * gh) as usize], saved: None, prev: None, dib, src, dst: d })
        }
    }

    pub fn frames(&self) -> u32 {
        self.count
    }

    /// Накладывает следующий кадр на холст. Возвращает его задержку (мс).
    fn compose(&mut self) -> Result<u32> {
        let (gw, gh) = (self.gw, self.gh);
        // Чистим место предыдущего кадра так, как он просил.
        if let Some(p) = self.prev.take() {
            match p.disposal {
                2 => {
                    for y in p.top..(p.top + p.h).min(gh) {
                        let row = (y * gw) as usize;
                        self.canvas[row + p.left.min(gw) as usize..row + (p.left + p.w).min(gw) as usize].fill(BLACK);
                    }
                }
                3 => {
                    if let Some(s) = self.saved.take() {
                        self.canvas = s;
                    }
                }
                _ => {}
            }
        }
        if self.next == 0 {
            self.canvas.fill(BLACK);
        }
        unsafe {
            let frame = self.dec.GetFrame(self.next)?;
            let r = frame.GetMetadataQueryReader()?;
            let (mut fw, mut fh) = (0, 0);
            frame.GetSize(&mut fw, &mut fh)?;
            let info = FrameInfo {
                left: meta(&r, "/imgdesc/Left"),
                top: meta(&r, "/imgdesc/Top"),
                w: fw,
                h: fh,
                delay_ms: meta(&r, "/grctlext/Delay") * 10,
                disposal: meta(&r, "/grctlext/Disposal"),
            };
            if info.disposal == 3 {
                self.saved = Some(self.canvas.clone());
            }
            let conv = self.f.CreateFormatConverter()?;
            conv.Initialize(&frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            let mut px = vec![0u32; (fw * fh) as usize];
            conv.CopyPixels(std::ptr::null(), fw * 4, std::slice::from_raw_parts_mut(px.as_mut_ptr() as *mut u8, px.len() * 4))?;
            for y in 0..fh.min(gh.saturating_sub(info.top)) {
                let src = &px[(y * fw) as usize..][..fw.min(gw.saturating_sub(info.left)) as usize];
                let dst = &mut self.canvas[((info.top + y) * gw + info.left) as usize..][..src.len()];
                // Прозрачные точки кадра оставляют то, что было под ними.
                for (d, &s) in dst.iter_mut().zip(src) {
                    if s >> 24 != 0 {
                        *d = s | BLACK;
                    }
                }
            }
            let delay = info.delay_ms;
            self.prev = Some(info);
            self.next = (self.next + 1) % self.count;
            // Как в браузерах: «0 мс» и слишком короткие задержки — это 100 мс.
            Ok(if delay < 20 { 100 } else { delay })
        }
    }

    /// Рисует следующий кадр и возвращает, сколько его показывать (мс).
    pub fn step(&mut self, hwnd: HWND) -> Result<u32> {
        let mut delay = self.compose()?;
        // Слишком частые кадры склеиваем, чтобы не рисовать больше 30 в секунду.
        while delay < MIN_FRAME_MS && self.next != 0 {
            delay += self.compose()?;
        }
        unsafe {
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: self.gw as i32,
                    biHeight: -(self.gh as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let ([sx, sy, sw, sh], [dx, dy, dw, dh]) = (self.src, self.dst);
            // У DIB строки снизу вверх при отрицательной высоте — GDI ждёт y от низа картинки.
            StretchDIBits(self.dib.dc, dx, dy, dw, dh, sx, self.gh as i32 - sy - sh, sw, sh, Some(self.canvas.as_ptr() as _), &bi, DIB_RGB_COLORS, SRCCOPY);
        }
        self.dib.present(hwnd);
        Ok(delay)
    }
}
