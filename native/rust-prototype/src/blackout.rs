//! One opaque black window per secondary fullscreen output. No scene resources
//! or animation are created for these windows. Windows uses a native black fill
//! to avoid a secondary swapchain competing with the animated display.
#[cfg(not(windows))]
use crate::gpu;
use crate::gpu::Renderer;
use std::sync::Arc;
use winit::{dpi::PhysicalSize, window::Window};

#[cfg(any(not(windows), test))]
const BACKGROUND: wgpu::Color = wgpu::Color::BLACK;
#[cfg(not(windows))]
pub struct BlackWindow {
    pub window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    // Use the scene device when it supports this surface; a hybrid GPU or
    // external display may legitimately require its own compatible adapter.
    own: Option<(wgpu::Device, wgpu::Queue)>,
    drawable: bool,
}
#[cfg(not(windows))]
impl BlackWindow {
    pub async fn new(
        window: Arc<Window>,
        renderer: &Renderer,
        monitor_size: PhysicalSize<u32>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let surface = renderer.instance.create_surface(window.clone())?;
        let size = window.inner_size();
        let size = if size.width > 0 && size.height > 0 {
            size
        } else {
            monitor_size
        };
        let mut own = None;
        let mut config = if renderer.adapter.is_surface_supported(&surface) {
            surface.get_default_config(&renderer.adapter, size.width, size.height)
        } else {
            let adapter = renderer
                .instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    compatible_surface: Some(&surface),
                    force_fallback_adapter: false,
                })
                .await
                .ok_or("No graphics adapter for secondary display")?;
            let config = surface.get_default_config(&adapter, size.width, size.height);
            own = Some(gpu::request_device(&adapter).await?);
            config
        }
        .ok_or("Secondary display has no surface format")?;
        config.present_mode = wgpu::PresentMode::Fifo;
        config.desired_maximum_frame_latency = 1;
        let device = own.as_ref().map(|(d, _)| d).unwrap_or(&renderer.device);
        if !valid_size(size, device) {
            return Err("Invalid secondary display surface dimensions".into());
        }
        surface.configure(device, &config);
        let mut result = Self {
            window,
            surface,
            config,
            own,
            drawable: true,
        };
        // Present opaque black before showing the window; don't expose an
        // uninitialized buffer. Wayland maps on first committed buffer.
        result.paint(renderer)?;
        result.device(renderer).poll(wgpu::Maintain::Wait);
        Ok(result)
    }
    fn device<'a>(&'a self, renderer: &'a Renderer) -> &'a wgpu::Device {
        self.own
            .as_ref()
            .map(|(d, _)| d)
            .unwrap_or(&renderer.device)
    }
    fn queue<'a>(&'a self, renderer: &'a Renderer) -> &'a wgpu::Queue {
        self.own.as_ref().map(|(_, q)| q).unwrap_or(&renderer.queue)
    }
    pub fn show(&self) {
        self.window.set_visible(true);
        self.window.request_redraw();
    }
    pub fn resize(
        &mut self,
        renderer: &Renderer,
        size: PhysicalSize<u32>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if size.width == 0 || size.height == 0 {
            self.drawable = false;
            return Ok(());
        }
        if !valid_size(size, self.device(renderer)) {
            return Err("Invalid secondary display resize dimensions".into());
        }
        if !self.drawable || self.config.width != size.width || self.config.height != size.height {
            self.config.width = size.width;
            self.config.height = size.height;
            self.surface.configure(self.device(renderer), &self.config);
        }
        self.drawable = true;
        self.window.request_redraw();
        Ok(())
    }
    pub fn paint(&mut self, renderer: &Renderer) -> Result<(), wgpu::SurfaceError> {
        if !self.drawable {
            return Ok(());
        }
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(self.device(renderer), &self.config);
                self.surface.get_current_texture()?
            }
            Err(e) => return Err(e),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        clear_target(self.device(renderer), self.queue(renderer), &view);
        frame.present();
        Ok(())
    }
}
// Keep the window/event lifecycle identical to the GPU-backed implementation,
// but avoid a second graphics presentation queue on Windows.
#[cfg(windows)]
pub struct BlackWindow {
    pub window: Arc<Window>,
    drawable: bool,
}
#[cfg(windows)]
impl BlackWindow {
    pub async fn new(
        window: Arc<Window>,
        _renderer: &Renderer,
        monitor_size: PhysicalSize<u32>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        if monitor_size.width == 0 || monitor_size.height == 0 {
            return Err("Invalid secondary display dimensions".into());
        }
        let result = Self {
            window,
            drawable: true,
        };
        result.paint_native()?;
        Ok(result)
    }
    pub fn show(&self) {
        self.window.set_visible(true);
        self.window.request_redraw();
    }
    pub fn resize(
        &mut self,
        _renderer: &Renderer,
        size: PhysicalSize<u32>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.drawable = size.width > 0 && size.height > 0;
        if self.drawable {
            self.window.request_redraw();
        }
        Ok(())
    }
    pub fn paint(&mut self, _renderer: &Renderer) -> Result<(), std::io::Error> {
        if self.drawable {
            self.paint_native()?;
        }
        Ok(())
    }
    fn paint_native(&self) -> Result<(), std::io::Error> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use std::io::{Error, ErrorKind};
        let handle = self.window.window_handle().map_err(Error::other)?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return Err(Error::new(
                ErrorKind::Unsupported,
                "Expected Win32 secondary window",
            ));
        };
        // SAFETY: the live winit Window owns this borrowed HWND.
        unsafe { native_black::paint_window(handle.hwnd.get()) }
    }
}

#[cfg(windows)]
mod native_black {
    use std::io::Error;

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetClientRect(hwnd: isize, rect: *mut Rect) -> i32;
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, dc: isize) -> i32;
        fn FillRect(dc: isize, rect: *const Rect, brush: isize) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn GetStockObject(index: i32) -> isize;
    }
    // The caller must provide a valid DC for this call.
    unsafe fn fill_black(dc: isize, rect: &Rect) -> Result<(), Error> {
        let brush = unsafe { GetStockObject(4) }; // BLACK_BRUSH (not owned)
        if brush == 0 || unsafe { FillRect(dc, rect, brush) } == 0 {
            return Err(Error::other("Native secondary black fill failed"));
        }
        Ok(())
    }
    // The caller must keep the window identified by hwnd alive on this thread.
    pub(super) unsafe fn paint_window(hwnd: isize) -> Result<(), Error> {
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        unsafe {
            if GetClientRect(hwnd, &mut rect) == 0 {
                return Err(Error::last_os_error());
            }
            let dc = GetDC(hwnd);
            if dc == 0 {
                return Err(Error::last_os_error());
            }
            // Always release the acquired DC, including when painting fails.
            let result = fill_black(dc, &rect);
            let released = ReleaseDC(hwnd, dc);
            if released == 0 {
                return Err(Error::other("Native secondary DC release failed"));
            }
            result
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[link(name = "gdi32")]
        extern "system" {
            fn CreateCompatibleDC(dc: isize) -> isize;
            fn CreateCompatibleBitmap(dc: isize, width: i32, height: i32) -> isize;
            fn SelectObject(dc: isize, object: isize) -> isize;
            fn DeleteObject(object: isize) -> i32;
            fn DeleteDC(dc: isize) -> i32;
            fn PatBlt(dc: isize, x: i32, y: i32, w: i32, h: i32, rop: u32) -> i32;
            fn GetPixel(dc: isize, x: i32, y: i32) -> u32;
        }

        #[test]
        fn native_black_fill_covers_every_pixel() {
            // A GDI memory surface needs neither a physical display nor a GPU.
            unsafe {
                let dc = CreateCompatibleDC(0);
                assert_ne!(dc, 0);
                let bitmap = CreateCompatibleBitmap(dc, 8, 8);
                if bitmap == 0 {
                    DeleteDC(dc);
                    panic!("CreateCompatibleBitmap failed");
                }
                let old = SelectObject(dc, bitmap);
                if old == 0 || old == -1 {
                    DeleteObject(bitmap);
                    DeleteDC(dc);
                    panic!("SelectObject failed");
                }
                let white = PatBlt(dc, 0, 0, 8, 8, 0x00ff0062) != 0
                    && GetPixel(dc, 3, 3) == 0x00ffffff;
                let result = fill_black(
                    dc,
                    &Rect {
                        left: 0,
                        top: 0,
                        right: 8,
                        bottom: 8,
                    },
                );
                let black = (0..8).all(|y| (0..8).all(|x| GetPixel(dc, x, y) == 0));
                SelectObject(dc, old);
                let deleted_bitmap = DeleteObject(bitmap);
                let deleted_dc = DeleteDC(dc);
                assert!(white, "white initial surface not established");
                result.expect("native black fill");
                assert!(black, "all 64 pixels must be black");
                assert_ne!(deleted_bitmap, 0);
                assert_ne!(deleted_dc, 0);
            }
        }
    }
}

#[cfg(any(not(windows), test))]
fn clear_target(device: &wgpu::Device, queue: &wgpu::Queue, view: &wgpu::TextureView) {
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Secondary display black clear"),
    });
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Opaque black secondary display"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(BACKGROUND),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        });
    }
    queue.submit(Some(encoder.finish()));
}
#[cfg(not(windows))]
fn valid_size(size: PhysicalSize<u32>, device: &wgpu::Device) -> bool {
    let max = device.limits().max_texture_dimension_2d;
    size.width > 0 && size.height > 0 && size.width <= max && size.height <= max
}
#[cfg(test)]
mod tests {
    #[test]
    fn actual_clear_target_is_opaque_black_when_adapter_available() {
        let instance = wgpu::Instance::default();
        let Some(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: false,
            }))
        else {
            eprintln!("No headless adapter: black clear GPU test unavailable");
            return;
        };
        let (device, queue) =
            pollster::block_on(crate::gpu::request_device(&adapter)).expect("headless device");
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Blackout clear test"),
            size: wgpu::Extent3d {
                width: 64,
                height: 8,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        super::clear_target(&device, &queue, &view);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 64 * 8 * 4,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &buffer,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(256),
                    rows_per_image: Some(8),
                },
            },
            wgpu::Extent3d {
                width: 64,
                height: 8,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(Some(encoder.finish()));
        let slice = buffer.slice(..);
        let (send, recv) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = send.send(r);
        });
        device.poll(wgpu::Maintain::Wait);
        recv.recv().unwrap().unwrap();
        let mapped = slice.get_mapped_range();
        assert!(mapped.chunks_exact(4).all(|p| p == [0, 0, 0, 255]));
        eprintln!("Black clear actual RGBA readback: 512 opaque black pixels");
    }
    #[test]
    fn background_is_opaque_black() {
        let c = super::BACKGROUND;
        assert_eq!((c.r, c.g, c.b, c.a), (0., 0., 0., 1.));
    }
}
