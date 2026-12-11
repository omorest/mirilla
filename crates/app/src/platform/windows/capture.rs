//! Screen capture on Windows: [`mirilla_core::ScreenCapturer`] on top of Windows Graphics
//! Capture.
//!
//! - WGC delivers the whole monitor as a GPU texture. The region is cropped on the GPU
//!   (`CopySubresourceRegion`), so only its pixels are copied to the CPU.
//! - Our own windows are left out with `SetWindowDisplayAffinity` (see `window_fx`), which
//!   works for every capture API, not just ours.
//! - No zero-copy path yet: frames always go through [`FrameOutput::Pixels`].

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mirilla_core::{
    CaptureError, CaptureRequest, CaptureSession, DisplayId, DisplayInfo, Frame, FrameOutput,
    FrameView, PixelRect, Rect, ScreenCapturer,
};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::{IDirect3DDevice, IDirect3DSurface};
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{HMODULE, LPARAM, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows::core::{BOOL, IInspectable, Interface, factory};

use super::window_fx;

const PIXEL_FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
/// How long to wait for the first frame of a screenshot.
const SCREENSHOT_TIMEOUT: Duration = Duration::from_secs(3);

fn backend(e: windows::core::Error) -> CaptureError {
    CaptureError::Backend(e.message())
}

pub struct WinCapturer;

impl WinCapturer {
    pub fn new() -> Self {
        // WinRT calls from threads that never initialised COM (the screenshot thread) then
        // join the process's multithreaded apartment instead of failing.
        // SAFETY: plain call; the cookie is never released, the apartment lives with the app.
        let _ = unsafe { CoIncrementMTAUsage() };
        Self
    }
}

struct Monitor {
    handle: HMONITOR,
    info: MONITORINFO,
    scale: f64,
}

impl Monitor {
    fn to_logical(&self, r: RECT) -> Rect {
        let s = self.scale;
        Rect::new(
            r.left as f64 / s,
            r.top as f64 / s,
            (r.right - r.left) as f64 / s,
            (r.bottom - r.top) as f64 / s,
        )
    }

    fn display_info(&self, id: DisplayId) -> DisplayInfo {
        DisplayInfo {
            id,
            bounds: self.to_logical(self.info.rcMonitor),
            scale: self.scale,
            is_primary: self.info.dwFlags & MONITORINFOF_PRIMARY != 0,
        }
    }
}

/// Every monitor, in the system's order. A display's id is its index in this list.
fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the `Vec` below, alive for the whole enumeration.
        let list = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
        list.push(m);
        true.into()
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback only touches `handles`, which outlives the call.
    let _ = unsafe {
        EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut handles as isize))
    };
    handles
        .into_iter()
        .filter_map(|handle| {
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let (mut dpi_x, mut dpi_y) = (96, 96);
            // SAFETY: plain calls with valid out-pointers.
            unsafe {
                if !GetMonitorInfoW(handle, &mut info).as_bool() {
                    return None;
                }
                let _ = GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
            }
            Some(Monitor {
                handle,
                info,
                scale: dpi_x.max(1) as f64 / 96.0,
            })
        })
        .collect()
}

fn find_monitor(id: DisplayId) -> Result<Monitor, CaptureError> {
    monitors()
        .into_iter()
        .nth(id as usize)
        .ok_or(CaptureError::DisplayNotFound(id))
}

/// Usable area (global logical points) of the display whose bounds are `bounds`: excludes
/// the taskbar. `None` if no display matches.
pub fn work_area(bounds: Rect) -> Option<Rect> {
    monitors().into_iter().find_map(|m| {
        let b = m.to_logical(m.info.rcMonitor);
        let matches = (b.x - bounds.x).abs() < 1.0
            && (b.y - bounds.y).abs() < 1.0
            && (b.width - bounds.width).abs() < 1.0;
        matches.then(|| m.to_logical(m.info.rcWork))
    })
}

/// A D3D11 device and its WinRT wrapper, which the frame pool needs.
struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt: IDirect3DDevice,
}

impl Gpu {
    fn new() -> Result<Self, CaptureError> {
        let (mut device, mut context) = (None, None);
        // SAFETY: valid out-pointers; BGRA support is what WGC frames need.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .map_err(backend)?;
        let (Some(device), Some(context)) = (device, context) else {
            return Err(CaptureError::Backend("no Direct3D device".into()));
        };
        let dxgi: IDXGIDevice = device.cast().map_err(backend)?;
        // SAFETY: plain call with a live DXGI device.
        let inspectable: IInspectable =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }.map_err(backend)?;
        Ok(Self {
            device,
            context,
            winrt: inspectable.cast().map_err(backend)?,
        })
    }
}

/// Copies part of a frame from the GPU to the CPU.
struct Reader {
    gpu: Gpu,
    /// CPU-readable texture, reused while the crop keeps its size.
    staging: Option<(ID3D11Texture2D, u32, u32)>,
}

// SAFETY: the D3D11 objects are only used by one thread at a time (behind a `Mutex`), which
// is all an immediate context requires.
unsafe impl Send for Reader {}

impl Reader {
    /// Call `f` with the pixels of `crop` (frame pixels; clamped to the frame).
    fn read(
        &mut self,
        surface: &IDirect3DSurface,
        crop: Option<PixelRect>,
        f: impl FnOnce(FrameView<'_>),
    ) -> Result<(), CaptureError> {
        let access: IDirect3DDxgiInterfaceAccess = surface.cast().map_err(backend)?;
        // SAFETY: plain COM call; the surface wraps a 2D texture.
        let texture: ID3D11Texture2D = unsafe { access.GetInterface() }.map_err(backend)?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: valid out-pointer.
        unsafe { texture.GetDesc(&mut desc) };

        let crop = crop.unwrap_or(PixelRect::new(0, 0, desc.Width, desc.Height));
        let x = crop.x.min(desc.Width);
        let y = crop.y.min(desc.Height);
        let w = crop.width.min(desc.Width - x);
        let h = crop.height.min(desc.Height - y);
        if w == 0 || h == 0 {
            return Ok(());
        }

        let staging = match &self.staging {
            Some((t, sw, sh)) if (*sw, *sh) == (w, h) => t.clone(),
            _ => {
                let staging_desc = D3D11_TEXTURE2D_DESC {
                    Width: w,
                    Height: h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: desc.Format,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_STAGING,
                    BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    MiscFlags: 0,
                };
                let mut t = None;
                // SAFETY: valid description and out-pointer.
                unsafe {
                    self.gpu
                        .device
                        .CreateTexture2D(&staging_desc, None, Some(&mut t))
                }
                .map_err(backend)?;
                let t = t.ok_or(CaptureError::Backend("no staging texture".into()))?;
                self.staging = Some((t.clone(), w, h));
                t
            }
        };

        let region = D3D11_BOX {
            left: x,
            top: y,
            front: 0,
            right: x + w,
            bottom: y + h,
            back: 1,
        };
        let context = &self.gpu.context;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: both textures are live and share a format; the box lies inside the source.
        // The mapped memory is only read before `Unmap`.
        unsafe {
            context.CopySubresourceRegion(&staging, 0, 0, 0, 0, &texture, 0, Some(&region));
            context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(backend)?;
            let stride = mapped.RowPitch as usize;
            let len = (h as usize - 1) * stride + w as usize * 4;
            let data = std::slice::from_raw_parts(mapped.pData.cast::<u8>(), len);
            f(FrameView {
                width: w,
                height: h,
                stride,
                data,
            });
            context.Unmap(&staging, 0);
        }
        Ok(())
    }
}

/// The WinRT Direct3D device, for the frame handler to recreate the pool.
struct AgileDevice(IDirect3DDevice);

// SAFETY: the device returned by `CreateDirect3D11DeviceFromDXGIDevice` is agile (it can be
// used from any thread), which the generated bindings don't express.
unsafe impl Send for AgileDevice {}
// SAFETY: as above.
unsafe impl Sync for AgileDevice {}

impl AgileDevice {
    /// A method, so closures capture the wrapper and not the field.
    fn get(&self) -> &IDirect3DDevice {
        &self.0
    }
}

/// A running WGC capture of one monitor.
struct Stream {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    token: i64,
}

impl Stream {
    /// `on_frame` runs on a system thread for every new frame.
    fn start(
        monitor: &Monitor,
        device: &IDirect3DDevice,
        show_cursor: bool,
        on_frame: impl Fn(&IDirect3DSurface) + Send + Sync + 'static,
    ) -> Result<Self, CaptureError> {
        if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
            return Err(CaptureError::Backend(
                "screen capture needs Windows 10 version 2004 or later".into(),
            ));
        }
        let interop =
            factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().map_err(backend)?;
        // SAFETY: plain COM call with a monitor handle from `EnumDisplayMonitors`.
        let item: GraphicsCaptureItem =
            unsafe { interop.CreateForMonitor(monitor.handle) }.map_err(backend)?;
        let size = item.Size().map_err(backend)?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(device, PIXEL_FORMAT, 2, size)
            .map_err(backend)?;
        let device = AgileDevice(device.clone());
        let current = Mutex::new(size);
        let handler =
            TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |pool, _| {
                let Some(pool) = pool.as_ref() else {
                    return Ok(());
                };
                let frame = pool.TryGetNextFrame()?;
                let size = frame.ContentSize()?;
                // The monitor changed resolution: following frames come at the new size.
                if let Ok(mut current) = current.lock()
                    && *current != size
                {
                    *current = size;
                    pool.Recreate(device.get(), PIXEL_FORMAT, 2, size)?;
                }
                on_frame(&frame.Surface()?);
                frame.Close()
            });
        let token = pool.FrameArrived(&handler).map_err(backend)?;
        let session = pool.CreateCaptureSession(&item).map_err(backend)?;
        let _ = session.SetIsCursorCaptureEnabled(show_cursor);
        // Best effort: the yellow frame Windows draws around a captured screen can only be
        // turned off on recent versions.
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture().map_err(backend)?;
        Ok(Self {
            pool,
            session,
            token,
        })
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.pool.RemoveFrameArrived(self.token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

impl ScreenCapturer for WinCapturer {
    fn displays(&self) -> Result<Vec<DisplayInfo>, CaptureError> {
        Ok(monitors()
            .iter()
            .enumerate()
            .map(|(i, m)| m.display_info(i as DisplayId))
            .collect())
    }

    fn screenshot(&self, id: DisplayId) -> Result<Frame, CaptureError> {
        let monitor = find_monitor(id)?;
        let gpu = Gpu::new()?;
        let device = gpu.winrt.clone();
        let reader = Mutex::new(Reader { gpu, staging: None });
        let (tx, rx) = mpsc::sync_channel::<Result<Frame, CaptureError>>(1);
        let tx = Mutex::new(Some(tx));
        let stream = Stream::start(&monitor, &device, false, move |surface| {
            let Some(tx) = tx.lock().ok().and_then(|mut t| t.take()) else {
                return;
            };
            let mut frame = Frame::default();
            let result = lock(&reader)
                .and_then(|mut r| r.read(surface, None, |view| frame.copy_from(&view)))
                .map(|()| frame);
            let _ = tx.send(result);
        })?;
        let result = rx
            .recv_timeout(SCREENSHOT_TIMEOUT)
            .map_err(|_| CaptureError::Backend("no screenshot from the screen".into()))?;
        drop(stream);
        result
    }

    fn start(
        &self,
        request: CaptureRequest,
        output: FrameOutput,
    ) -> Result<Box<dyn CaptureSession>, CaptureError> {
        let FrameOutput::Pixels(sink) = output else {
            return Err(CaptureError::Backend(
                "direct window output is not supported on Windows".into(),
            ));
        };
        let monitor = find_monitor(request.display)?;
        let scale = monitor.scale;
        let crop = Arc::new(Mutex::new(request.region.to_pixels(scale)));
        let gpu = Gpu::new()?;
        let device = gpu.winrt.clone();
        let reader = Mutex::new(Reader { gpu, staging: None });
        let frame_crop = crop.clone();
        let stream = Stream::start(&monitor, &device, request.show_cursor, move |surface| {
            let Ok(crop) = lock(&frame_crop).map(|c| *c) else {
                return;
            };
            if let Ok(mut reader) = reader.lock() {
                let _ = reader.read(surface, Some(crop), |view| sink.push(view));
            }
        })?;
        // WGC sends a frame on every screen change, up to the refresh rate. Best effort:
        // only Windows 11 24H2 and later can be asked to send fewer.
        let interval = TimeSpan {
            duration: 10_000_000 / i64::from(request.fps.max(1)),
        };
        let _ = stream.session.SetMinUpdateInterval(interval);
        Ok(Box::new(WinSession {
            _stream: stream,
            crop,
            scale,
        }))
    }
}

fn lock<T>(m: &Mutex<T>) -> Result<std::sync::MutexGuard<'_, T>, CaptureError> {
    m.lock()
        .map_err(|_| CaptureError::Backend("capture state poisoned".into()))
}

struct WinSession {
    _stream: Stream,
    /// The region in monitor pixels, read by the frame handler.
    crop: Arc<Mutex<PixelRect>>,
    scale: f64,
}

impl Drop for WinSession {
    fn drop(&mut self) {
        let _ = window_fx::keep_in_capture(&[]);
    }
}

impl CaptureSession for WinSession {
    fn set_region(&mut self, region: Rect) -> Result<(), CaptureError> {
        *lock(&self.crop)? = region.to_pixels(self.scale);
        Ok(())
    }

    fn set_visible_windows(&mut self, ids: &[u64]) -> Result<(), CaptureError> {
        window_fx::keep_in_capture(ids).map_err(CaptureError::Backend)
    }
}
