use std::{sync::Arc, time::{Duration, Instant}};
use wgpu::util::DeviceExt;
use winit::{
    dpi::PhysicalSize,
    event::{Event, WindowEvent, ElementState},
    event_loop::{ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Fullscreen, Window, WindowBuilder},
};

const SEGMENTS: u32 = 1536;
const VERTICES: u32 = SEGMENTS * 6 * 2 + 6;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    scene: [f32; 4],
    camera: [f32; 4],
}

struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl Renderer {
    async fn new(window: Arc<Window>) -> Result<Self, Box<dyn std::error::Error>> {
        let size = window.inner_size();
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window)?;
        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
        }).await.ok_or("No compatible graphics adapter")?;
        eprintln!("Graphics adapter: {:?}", adapter.get_info());
        let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("MathSaver device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults(),
        }, None).await?;
        let caps = surface.get_capabilities(&adapter);
        let format = caps.formats.iter().copied().find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        let params = Params { scene: [0.,1.,1.,0.], camera: [0.,0.,1.,0.] };
        let uniforms = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Frame parameters"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Trefoil shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("trefoil.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None, layout: &layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() }],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None, bind_group_layouts: &[&layout], push_constant_ranges: &[],
        });
        let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Trefoil pipeline"), layout: Some(&pl),
            vertex: wgpu::VertexState { module: &shader, entry_point: "vs", buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &shader, entry_point: "fs",
                targets: &[Some(wgpu::ColorTargetState { format,
                    blend: Some(wgpu::BlendState { color: add, alpha: wgpu::BlendComponent::REPLACE }),
                    write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState::default(), depth_stencil: None,
            multisample: wgpu::MultisampleState::default(), multiview: None,
        });
        Ok(Self { surface, device, queue, config, pipeline, uniforms, group })
    }
    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 { return; }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.device, &self.config);
    }
    fn render(&mut self, elapsed: f32, follow: bool, zoom: f32) -> Result<(), wgpu::SurfaceError> {
        let frame = self.surface.get_current_texture()?;
        let w = self.config.width as f32;
        let h = self.config.height as f32;
        let params = Params {
            scene: [elapsed, w, h, if follow { 1. } else { 0. }],
            camera: [elapsed * 0.14, 0.42 + 0.26 * (elapsed * 0.17).sin(), zoom, 0.],
        };
        self.queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&params));
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Trefoil frame"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.draw(0..VERTICES, 0..1);
        }
        self.queue.submit(Some(encoder.finish()));
        frame.present();
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help") {
        println!("MathSaver native prototype: --window (1280x720), --seconds N (timed run), --follow; Esc exit, F follow, +/- zoom");
        return Ok(());
    }
    // This prototype is a standalone viewer, not a system screensaver or authentication provider.
    let seconds = args.iter().position(|a| a == "--seconds")
        .map(|i| -> Result<u64, &'static str> {
            let v = args.get(i + 1).ok_or("Missing --seconds value")?;
            let n = v.parse::<u64>().map_err(|_| "Invalid --seconds value")?;
            if n == 0 { return Err("--seconds must be positive"); }
            Ok(n)
        }).transpose()?;
    let event_loop = EventLoop::new()?;
    let window = Arc::new(WindowBuilder::new()
        .with_title("MathSaver • Rust prototype")
        .with_inner_size(PhysicalSize::new(1280,720))
        .with_fullscreen(if args.iter().any(|a| a == "--window") { None } else {
            Some(Fullscreen::Borderless(None))
        }).build(&event_loop)?);
    let mut renderer = pollster::block_on(Renderer::new(window.clone()))?;
    let start = Instant::now();
    let mut next = start;
    let interval = Duration::from_secs_f64(1.0 / 30.);
    let mut frames = 0u64;
    let mut follow = args.iter().any(|a| a == "--follow");
    let mut zoom = if follow { 2.4f32 } else { 1. };
    let mut occluded = false;
    let mut drawable = true;
    event_loop.run(move |event, target| {
        match event {
            Event::WindowEvent { window_id, event } if window_id == window.id() => match event {
                WindowEvent::CloseRequested => target.exit(),
                WindowEvent::Resized(size) => {
                    drawable = size.width > 0 && size.height > 0;
                    renderer.resize(size);
                },
                WindowEvent::Occluded(value) => occluded = value,
                WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !event.repeat => {
                    match event.logical_key.as_ref() {
                        Key::Named(NamedKey::Escape) => target.exit(),
                        Key::Character("f" | "F") => { follow = !follow; zoom = if follow { 2.4 } else { 1. }; },
                        Key::Character("+" | "=") => zoom = (zoom * 1.15).min(8.),
                        Key::Character("-") => zoom = (zoom / 1.15).max(0.35),
                        _ => {}
                    }
                },
                WindowEvent::RedrawRequested if !occluded && drawable => {
                    match renderer.render(start.elapsed().as_secs_f32(), follow, zoom) {
                        Ok(()) => frames += 1,
                        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => renderer.resize(window.inner_size()),
                        Err(wgpu::SurfaceError::OutOfMemory) => target.exit(),
                        Err(wgpu::SurfaceError::Timeout) => (),
                    }
                },
                _ => {}
            },
            Event::AboutToWait => {
                if seconds.is_some_and(|s| start.elapsed().as_secs() >= s) {
                    target.exit(); return;
                }
                let now = Instant::now();
                if !occluded && drawable && now >= next {
                    window.request_redraw();
                    next = now + interval;
                }
                let wake = if occluded || !drawable { now + Duration::from_secs(1) } else { next };
                target.set_control_flow(ControlFlow::WaitUntil(wake));
            },
            Event::LoopExiting => {
                let elapsed = start.elapsed().as_secs_f64();
                eprintln!("Presented {frames} frames in {elapsed:.3}s ({:.1} fps)", frames as f64 / elapsed.max(0.001));
            },
            _ => {}
        }
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn shader_is_valid_wgsl() {
        let module = naga::front::wgsl::parse_str(include_str!("trefoil.wgsl")).unwrap();
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module).unwrap();
    }
}
