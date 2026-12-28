//! The pictures of a monitor or a window, from Windows.Graphics.Capture. Only used on the recording thread.
use windows::{
    Graphics::{Capture::*, DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat}},
    Win32::{
        Foundation::*,
        Graphics::{Direct3D::D3D_DRIVER_TYPE_HARDWARE, Direct3D11::*, Dxgi::IDXGIDevice, Gdi::HMONITOR},
        System::WinRT::{Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess}, Graphics::Capture::IGraphicsCaptureItemInterop},
    },
    core::*,
};

#[derive(Clone, Copy)]
pub enum Source {
    Monitor(isize),
    Window(isize),
}

pub struct Capture {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    staging: Option<(ID3D11Texture2D, u32, u32)>,
    /// Of what is captured, when it started.
    pub size: (u32, u32),
}

impl Capture {
    pub fn new(source: Source) -> Result<Self> {
        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe {
            match source {
                Source::Monitor(m) => interop.CreateForMonitor(HMONITOR(m as _))?,
                Source::Window(w) => interop.CreateForWindow(HWND(w as _))?,
            }
        };
        let (mut device, mut context) = (None, None);
        unsafe { D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, Default::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context)) }?;
        let (device, context) = (device.ok_or_else(Error::from_thread)?, context.ok_or_else(Error::from_thread)?);
        let winrt: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?) }?.cast()?;
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&winrt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
        let session = pool.CreateCaptureSession(&item)?;
        // Windows 11 lets the yellow frame around what is captured go; before, it stays.
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture()?;
        Ok(Self { device, context, pool, session, staging: None, size: (size.Width.max(1) as u32, size.Height.max(1) as u32) })
    }

    /// The newest picture since the last call, if there is one, cut to `area` (left, top, width, height) into
    /// `pixels`, row by row. What falls outside the picture stays black.
    pub fn next(&mut self, area: (u32, u32, u32, u32), pixels: &mut Vec<u32>) -> Result<bool> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            newest = Some(frame);
        }
        let Some(frame) = newest else { return Ok(false) };
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface() }?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut desc) };
        if self.staging.as_ref().is_none_or(|s| (s.1, s.2) != (desc.Width, desc.Height)) {
            let staging = D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..desc };
            let mut made = None;
            unsafe { self.device.CreateTexture2D(&staging, None, Some(&mut made)) }?;
            self.staging = Some((made.ok_or_else(Error::from_thread)?, desc.Width, desc.Height));
        }
        let Some((staging, ..)) = &self.staging else { return Ok(false) };
        let (x, y, w, h) = area;
        pixels.clear();
        pixels.resize((w * h) as usize, 0);
        // The window may have changed size: only what is still there.
        let content = frame.ContentSize()?;
        let (have_w, have_h) = (desc.Width.min(content.Width.max(0) as u32), desc.Height.min(content.Height.max(0) as u32));
        let row = w.min(have_w.saturating_sub(x)) as usize;
        unsafe {
            self.context.CopyResource(staging, &texture);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            for r in 0..h.min(have_h.saturating_sub(y)) {
                let from = (map.pData as *const u8).add(((y + r) * map.RowPitch) as usize + x as usize * 4);
                std::ptr::copy_nonoverlapping(from, pixels[(r * w) as usize..].as_mut_ptr() as *mut u8, row * 4);
            }
            self.context.Unmap(staging, 0);
        }
        frame.Close()?;
        Ok(true)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
