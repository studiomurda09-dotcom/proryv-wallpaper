//! Видео через Media Foundation Media Engine: аппаратное декодирование (DXVA) прямо в текстуру
//! Direct3D 11, масштабирование на видеокарте, звук — системный. Каждый проигрыватель живёт
//! в своём потоке; на паузе поток спит в ожидании команды и не тратит CPU.

use crate::settings::place;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering},
        mpsc::{channel, Receiver, Sender, TryRecvError},
        Arc,
    },
    thread::JoinHandle,
};
use windows::{
    core::{implement, Error, Interface, Result, BSTR, HRESULT},
    Win32::{
        Foundation::{HMODULE, HWND, RECT, S_OK},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dwm::DwmFlush,
            Dxgi::{Common::*, *},
        },
        Media::MediaFoundation::*,
        System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
    },
};

pub enum Cmd {
    Play,
    Pause,
    Volume(f64),
    Muted(bool),
    Speed(f64),
    Loop(bool),
    Fill(String),
    Stop,
}

#[derive(Default)]
pub struct Shared {
    pub ended: AtomicBool,
    pub error: AtomicBool,
    pub loaded: AtomicBool,
    pub alive: AtomicBool,
    /// Первый кадр уже в окне — можно начинать плавную смену.
    pub shown: AtomicBool,
    /// Код ошибки, если проигрыватель закрылся из-за неё.
    hr: AtomicI32,
    pos: AtomicU64,
}

impl Shared {
    pub fn position(&self) -> f64 {
        f64::from_bits(self.pos.load(Ordering::Relaxed))
    }
    pub fn hresult(&self) -> HRESULT {
        HRESULT(self.hr.load(Ordering::SeqCst))
    }
}

pub struct Opts {
    pub path: String,
    pub fill: String,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub looped: bool,
    pub start: f64,
    pub playing: bool,
    pub w: u32,
    pub h: u32,
}

pub struct Video {
    tx: Sender<Cmd>,
    thread: Option<JoinHandle<()>>,
    pub shared: Arc<Shared>,
}

impl Video {
    pub fn start(hwnd: HWND, o: Opts) -> Self {
        let (tx, rx) = channel();
        let shared = Arc::new(Shared::default());
        shared.alive.store(true, Ordering::SeqCst);
        shared.pos.store(o.start.to_bits(), Ordering::Relaxed);
        let sh = shared.clone();
        let raw = hwnd.0 as isize;
        let thread = std::thread::Builder::new()
            .name("video".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                let path = o.path.clone();
                if let Err(e) = run(HWND(raw as _), o, rx, &sh) {
                    crate::settings::log(format!("видео {path}: {e}"));
                    sh.hr.store(e.code().0, Ordering::SeqCst);
                    sh.error.store(true, Ordering::SeqCst);
                }
                sh.alive.store(false, Ordering::SeqCst);
                unsafe { CoUninitialize() };
            })
            .ok();
        Self { tx, thread, shared }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[implement(IMFMediaEngineNotify)]
struct Notify(Arc<Shared>);

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, _p1: usize, _p2: u32) -> Result<()> {
        match MF_MEDIA_ENGINE_EVENT(event as i32) {
            MF_MEDIA_ENGINE_EVENT_ENDED => self.0.ended.store(true, Ordering::SeqCst),
            MF_MEDIA_ENGINE_EVENT_ERROR => self.0.error.store(true, Ordering::SeqCst),
            MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA => self.0.loaded.store(true, Ordering::SeqCst),
            _ => {}
        }
        Ok(())
    }
}

fn device() -> Result<ID3D11Device> {
    let mut dev = None;
    let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
    unsafe {
        // Без поддержки видео на устройстве декодирование пойдёт программно — медленнее, но работает.
        if D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut dev), None, None).is_err() {
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, None)?;
        }
    }
    dev.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))
}

fn swapchain(dev: &ID3D11Device, hwnd: HWND, w: u32, h: u32) -> Result<IDXGISwapChain1> {
    unsafe {
        let factory: IDXGIFactory2 = dev.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
        let mut desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: w,
            Height: h,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            Scaling: DXGI_SCALING_STRETCH,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            ..Default::default()
        };
        match factory.CreateSwapChainForHwnd(dev, hwnd, &desc, None, None) {
            Ok(s) => Ok(s),
            Err(_) => {
                desc.SwapEffect = DXGI_SWAP_EFFECT_DISCARD;
                desc.BufferCount = 1;
                factory.CreateSwapChainForHwnd(dev, hwnd, &desc, None, None)
            }
        }
    }
}

fn run(hwnd: HWND, o: Opts, rx: Receiver<Cmd>, sh: &Arc<Shared>) -> Result<()> {
    unsafe {
        let dev = device()?;
        let _ = dev.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
        let mut token = 0;
        let mut mgr = None;
        MFCreateDXGIDeviceManager(&mut token, &mut mgr)?;
        let mgr = mgr.unwrap();
        mgr.ResetDevice(&dev, token)?;

        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 3)?;
        let attrs = attrs.unwrap();
        let notify: IMFMediaEngineNotify = Notify(sh.clone()).into();
        attrs.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &mgr)?;
        attrs.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
        attrs.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
        let factory: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
        let engine = factory.CreateInstance(0, &attrs)?;
        let res = play(&engine, &dev, hwnd, o, rx, sh);
        let _ = engine.Shutdown();
        res
    }
}

fn play(engine: &IMFMediaEngine, dev: &ID3D11Device, hwnd: HWND, o: Opts, rx: Receiver<Cmd>, sh: &Arc<Shared>) -> Result<()> {
    unsafe {
        engine.SetLoop(o.looped)?;
        engine.SetMuted(o.muted)?;
        engine.SetVolume(o.volume)?;
        engine.SetDefaultPlaybackRate(o.speed)?;
        engine.SetPlaybackRate(o.speed)?;
        engine.SetAutoPlay(false)?;
        engine.SetSource(&BSTR::from(o.path.as_str()))?;
        let swap = swapchain(dev, hwnd, o.w, o.h)?;
        let black = MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 };
        let mut fill = o.fill;
        let mut playing = o.playing;
        let mut seek = (o.start > 0.0).then_some(o.start);
        let mut started = false;
        let mut have_frame = false;
        let mut redraw = false;
        let mut frames = 0u32;
        let mut waited = 0u32;
        loop {
            // Команды. На паузе ждём следующую, ничего не делая.
            loop {
                // Первый кадр на паузе может и не прийти — тогда через пару секунд перестаём ждать.
                let idle = !playing && started && (have_frame || waited > 120) && !redraw;
                let c = if idle {
                    match rx.recv() {
                        Ok(c) => c,
                        Err(_) => return Ok(()),
                    }
                } else {
                    match rx.try_recv() {
                        Ok(c) => c,
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => return Ok(()),
                    }
                };
                match c {
                    Cmd::Play => {
                        playing = true;
                        sh.ended.store(false, Ordering::SeqCst);
                        if started {
                            engine.Play()?;
                        }
                    }
                    Cmd::Pause => {
                        playing = false;
                        engine.Pause()?;
                        sh.pos.store(engine.GetCurrentTime().to_bits(), Ordering::Relaxed);
                    }
                    Cmd::Volume(v) => engine.SetVolume(v)?,
                    Cmd::Muted(m) => engine.SetMuted(m)?,
                    Cmd::Speed(s) => {
                        engine.SetDefaultPlaybackRate(s)?;
                        engine.SetPlaybackRate(s)?;
                    }
                    Cmd::Loop(l) => engine.SetLoop(l)?,
                    Cmd::Fill(f) => {
                        fill = f;
                        redraw = true;
                    }
                    Cmd::Stop => {
                        sh.pos.store(engine.GetCurrentTime().to_bits(), Ordering::Relaxed);
                        return Ok(());
                    }
                }
            }
            if sh.error.load(Ordering::SeqCst) {
                let ext = engine.GetError().ok().and_then(|err| {
                    let ext = err.GetExtendedErrorCode().err();
                    crate::settings::log(format!("Media Foundation: код {}, {:?}", err.GetErrorCode(), ext.as_ref().map(|e| e.message()).unwrap_or_default()));
                    // Без подробностей «источник не поддерживается» — это незнакомый или битый файл.
                    ext.or_else(|| (err.GetErrorCode() == MF_MEDIA_ENGINE_ERR_SRC_NOT_SUPPORTED.0 as u16).then(|| Error::from_hresult(MF_E_UNSUPPORTED_BYTESTREAM_TYPE)))
                });
                return Err(ext.unwrap_or_else(|| Error::from_hresult(windows::Win32::Foundation::E_FAIL)));
            }
            // Перемотку и запуск — когда файл открылся.
            if !started && sh.loaded.load(Ordering::SeqCst) {
                if let Some(t) = seek.take() {
                    let _ = engine.SetCurrentTime(t);
                }
                if playing {
                    engine.Play()?;
                }
                started = true;
            }

            let mut pts = 0i64;
            let tick = (Interface::vtable(engine).OnVideoStreamTick)(Interface::as_raw(engine), &mut pts);
            if (tick == S_OK && started) || (redraw && have_frame) {
                let (mut vw, mut vh) = (0, 0);
                engine.GetNativeVideoSize(Some(&mut vw), Some(&mut vh))?;
                let (s, d) = place(&fill, vw, vh, o.w, o.h);
                let src = MFVideoNormalizedRect { left: s[0], top: s[1], right: s[2], bottom: s[3] };
                let dst = RECT { left: d[0], top: d[1], right: d[0] + d[2], bottom: d[1] + d[3] };
                let back: ID3D11Texture2D = swap.GetBuffer(0)?;
                if engine.TransferVideoFrame(&back, Some(&src), &dst, Some(&black)).is_ok() {
                    swap.Present(1, DXGI_PRESENT(0)).ok()?;
                    have_frame = true;
                    sh.shown.store(true, Ordering::SeqCst);
                }
                redraw = false;
                frames += 1;
                if frames % 30 == 0 {
                    sh.pos.store(engine.GetCurrentTime().to_bits(), Ordering::Relaxed);
                }
            } else {
                // Нового кадра нет — ждём следующего обновления экрана.
                let _ = DwmFlush();
            }
            // Видео без зацикливания доиграло — стоим на последнем кадре, дальше решает движок.
            if sh.ended.load(Ordering::SeqCst) && playing && !engine.GetLoop().as_bool() {
                playing = false;
            }
            if !playing && started {
                waited += 1;
            }
        }
    }
}
