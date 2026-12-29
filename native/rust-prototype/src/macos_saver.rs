//! Objective-C owns the view and CAMetalLayer. Rust owns one renderer per chosen
//! view; all calls occur on Apple's main thread. Nothing controls screen locking.
#[cfg(target_os = "macos")]
use crate::macos_display::NativeScreen;
use crate::{
    gpu::{self, SceneGpu},
    saver_scene::SaverScene,
};
use std::{
    ffi::c_void,
    panic::{catch_unwind, AssertUnwindSafe},
    time::Instant,
};
struct MetalHost {
    surface: wgpu::Surface<'static>,
    scene: SceneGpu,
    depth: wgpu::TextureView,
    state: SaverScene,
    queue: wgpu::Queue,
    device: wgpu::Device,
    config: wgpu::SurfaceConfiguration,
    _instance: wgpu::Instance,
    start: Instant,
    last: Instant,
}
impl MetalHost {
    // Safety: the caller owns a real CAMetalLayer until this host is destroyed.
    #[cfg(target_os = "macos")]
    unsafe fn new(
        layer: *mut c_void,
        width: u32,
        height: u32,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        if layer.is_null() || width == 0 || height == 0 {
            return Err("No drawable layer".into());
        }
        let state = SaverScene::load(None)?;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::METAL,
            ..Default::default()
        });
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer))?
        };
        Self::from_surface(instance, surface, state, width, height)
    }
    fn from_surface(
        instance: wgpu::Instance,
        surface: wgpu::Surface<'static>,
        state: SaverScene,
        width: u32,
        height: u32,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
        }))
        .ok_or("No Metal adapter")?;
        if adapter.get_info().backend != wgpu::Backend::Metal {
            return Err("Metal adapter required".into());
        }
        let (device, queue) = pollster::block_on(gpu::request_device(&adapter))?;
        if width > device.limits().max_texture_dimension_2d
            || height > device.limits().max_texture_dimension_2d
        {
            return Err("Display exceeds Metal texture limits".into());
        }
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .ok_or("No compatible surface format")?;
        let alpha = caps
            .alpha_modes
            .iter()
            .copied()
            .find(|m| *m == wgpu::CompositeAlphaMode::Opaque)
            .or_else(|| caps.alpha_modes.first().copied())
            .ok_or("No surface alpha mode")?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: alpha,
            view_formats: if format.is_srgb() {
                vec![format.remove_srgb_suffix()]
            } else {
                vec![]
            },
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        let depth = gpu::depth_texture(&device, width, height);
        let scene = SceneGpu::new(&device, format.remove_srgb_suffix());
        let now = Instant::now();
        Ok(Self {
            surface,
            scene,
            depth,
            state,
            queue,
            device,
            config,
            _instance: instance,
            start: now,
            last: now,
        })
    }
    fn draw(&mut self, width: u32, height: u32) -> Result<(), String> {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        if width == 0 || height == 0 {
            return Ok(());
        }
        if width > self.device.limits().max_texture_dimension_2d
            || height > self.device.limits().max_texture_dimension_2d
        {
            return Err("Display exceeds Metal texture limits".into());
        }
        if self.config.width != width || self.config.height != height {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
            self.depth = gpu::depth_texture(&self.device, width, height);
        }
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(format!("Metal surface: {e}")),
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.config.format.remove_srgb_suffix()),
            ..Default::default()
        });
        self.state.draw(
            &self.device,
            &self.queue,
            &mut self.scene,
            &view,
            &self.depth,
            [width, height],
            dt,
            now.duration_since(self.start).as_secs_f32(),
        );
        frame.present();
        Ok(())
    }
}
/// Trusted native shim passes a bounded array of active NSScreen identifiers.
/// No display/lock/window setters are used. Preview always draws its local view.
#[cfg(target_os = "macos")]
#[no_mangle]
pub unsafe extern "C" fn mathsaver_should_render(
    current: u32,
    screens: *const NativeScreen,
    count: usize,
    preview: u8,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        if preview != 0 {
            return 1;
        }
        if current == 0 || screens.is_null() || count == 0 || count > 64 {
            return 0;
        }
        let screens = unsafe { std::slice::from_raw_parts(screens, count) };
        let requested = crate::storage::Store::new(None)
            .ok()
            .and_then(|s| s.load().ok())
            .and_then(|p| p.display);
        u8::from(
            crate::host::macos_selected_display(screens, requested.as_deref()) == Some(current),
        )
    }))
    .unwrap_or(0)
}
#[cfg(target_os = "macos")]
#[no_mangle]
pub unsafe extern "C" fn mathsaver_create(
    layer: *mut c_void,
    width: u32,
    height: u32,
) -> *mut c_void {
    match catch_unwind(AssertUnwindSafe(|| unsafe {
        MetalHost::new(layer, width, height)
    })) {
        Ok(Ok(host)) => Box::into_raw(Box::new(host)).cast(),
        Ok(Err(e)) => {
            eprintln!("MathSaver Metal saver initialization: {e}");
            std::ptr::null_mut()
        }
        Err(_) => std::ptr::null_mut(),
    }
}
#[no_mangle]
pub unsafe extern "C" fn mathsaver_draw(host: *mut c_void, width: u32, height: u32) -> u8 {
    if host.is_null() {
        return 0;
    }
    match catch_unwind(AssertUnwindSafe(|| unsafe {
        (&mut *host.cast::<MetalHost>()).draw(width, height)
    })) {
        Ok(Ok(())) => 1,
        Ok(Err(e)) => {
            eprintln!("MathSaver Metal saver frame: {e}");
            0
        }
        Err(_) => 0,
    }
}
#[no_mangle]
pub unsafe extern "C" fn mathsaver_destroy(host: *mut c_void) {
    if !host.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
            drop(Box::from_raw(host.cast::<MetalHost>()))
        }));
    }
}
