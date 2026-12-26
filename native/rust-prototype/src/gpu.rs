use crate::{
    camera::{Camera, Follow},
    curve::{Curve, ARC_STEPS},
};
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::{dpi::PhysicalSize, window::Window};

const BASE_SEGMENTS: u32 = 4096;
fn segments_for_zoom(zoom: f32) -> u32 {
    // At 8x, the previous 2.46 phase-unit chord is visibly angular.
    // Leave the normal-view vertex budget unchanged.
    if zoom >= 6. {
        BASE_SEGMENTS * 8
    } else if zoom >= 3. {
        BASE_SEGMENTS * 4
    } else if zoom >= 1.5 {
        BASE_SEGMENTS * 2
    } else {
        BASE_SEGMENTS
    }
}
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    Gold,
    Teal,
    Blue,
    Violet,
    Pink,
    Garland,
}
impl Palette {
    pub const ALL: [Self; 6] = [
        Self::Gold,
        Self::Teal,
        Self::Blue,
        Self::Violet,
        Self::Pink,
        Self::Garland,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Gold => "Gold",
            Self::Teal => "Teal",
            Self::Blue => "Blue",
            Self::Violet => "Violet",
            Self::Pink => "Pink",
            Self::Garland => "Garland",
        }
    }
    pub fn color(self) -> egui::Color32 {
        let [r, g, b] = match self {
            Self::Gold => [255, 181, 53],
            Self::Teal => [66, 228, 218],
            Self::Blue => [138, 202, 255],
            Self::Violet => [190, 132, 255],
            Self::Pink => [255, 119, 157],
            Self::Garland => [63, 208, 122],
        };
        egui::Color32::from_rgb(r, g, b)
    }
    fn rgb(self) -> [f32; 4] {
        let c = self.color();
        [
            c.r() as f32 / 255.,
            c.g() as f32 / 255.,
            c.b() as f32 / 255.,
            if self == Self::Garland { 1. } else { 0. },
        ]
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointEffect {
    #[default]
    Comet,
    Star,
}
impl PointEffect {
    pub const ALL: [Self; 2] = [Self::Comet, Self::Star];
    pub fn label(self) -> &'static str {
        match self { Self::Comet => "Comet", Self::Star => "Star" }
    }
    pub fn from_label(value: Option<&str>) -> Self {
        match value { Some("Star") => Self::Star, _ => Self::Comet }
    }
}
#[derive(Clone, Copy)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Viewport {
    pub fn for_scene(width: u32, height: u32, editor: bool, focus: bool, scale: f32) -> Self {
        let w = width as f32;
        let h = height as f32;
        if editor && !focus {
            let left = (w * 0.30).max(315. * scale).min(w * 0.48);
            let right = w * 0.17;
            Self {
                x: left,
                y: 0.,
                w: (w - left - right).max(1.),
                h: h.max(1.),
            }
        } else {
            Self {
                x: 0.,
                y: 0.,
                w: w.max(1.),
                h: h.max(1.),
            }
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    scene: [f32; 4],
    camera: [f32; 4],
    focus: [f32; 4],
    tint: [f32; 4],
    right: [f32; 4],
    vertical: [f32; 4],
    forward: [f32; 4],
    eye: [f32; 4],
    head: [f32; 4],
}
pub struct SceneGpu {
    core: wgpu::RenderPipeline,
    glow: wgpu::RenderPipeline,
    head: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    curve: wgpu::Buffer,
    bind: wgpu::BindGroup,
    revision: u64,
    mesh: u32,
}
impl SceneGpu {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Scene parameters"),
            contents: bytemuck::bytes_of(&Params {
                scene: [0.; 4],
                camera: [0.; 4],
                focus: [0.; 4],
                tint: [0.; 4],
                right: [0.; 4],
                vertical: [0.; 4],
                forward: [0.; 4],
                eye: [0.; 4],
                head: [0.; 4],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let curve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Arc length samples"),
            size: ((ARC_STEPS + 1) * 16) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Curve and parameters"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: curve.as_entire_binding(),
                },
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native ribbon shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("trefoil.wgsl").into()),
        });
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let additive = wgpu::BlendState {
            color: add,
            alpha: wgpu::BlendComponent::REPLACE,
        };
        let make = |label, depth_write, compare, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: "vs",
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: "fs",
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: depth_write,
                    depth_compare: compare,
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
            })
        };
        let core = make(
            "Depth-tested ribbon",
            true,
            wgpu::CompareFunction::LessEqual,
            None,
        );
        let glow = make(
            "Tapered glow",
            false,
            wgpu::CompareFunction::LessEqual,
            Some(additive),
        );
        let head = make(
            "Glowing head",
            false,
            wgpu::CompareFunction::Always,
            Some(additive),
        );
        Self {
            core,
            glow,
            head,
            uniforms: uniform,
            curve,
            bind,
            revision: u64::MAX,
            mesh: BASE_SEGMENTS * 6,
        }
    }
    pub fn prepare(
        &mut self,
        queue: &wgpu::Queue,
        curve: &Curve,
        revision: u64,
        camera: &mut Camera,
        palette: Palette,
        point_effect: PointEffect,
        viewport: Viewport,
        elapsed: f32,
    ) {
        if revision != self.revision {
            queue.write_buffer(&self.curve, 0, bytemuck::cast_slice(&curve.gpu_points()));
            self.revision = revision;
        }
        let head = curve.track(camera.phase);
        let segments = segments_for_zoom(camera.zoom);
        self.mesh = segments * 6;
        let target = if camera.follow == Follow::Center {
            head
        } else {
            glam::Vec3::ZERO
        };
        let basis = if camera.follow == Follow::Chase {
            Some(camera.basis(curve))
        } else {
            None
        };
        let (right, vertical, forward, eye) = basis
            .map(|b| (b.right, b.vertical, b.forward, b.eye))
            .unwrap_or((
                glam::Vec3::X,
                glam::Vec3::Y,
                glam::Vec3::Z,
                glam::Vec3::ZERO,
            ));
        let v = Params {
            scene: [camera.phase, viewport.w, viewport.h, camera.zoom],
            camera: [
                camera.yaw,
                camera.pitch,
                camera.follow as u32 as f32,
                camera.view as u32 as f32,
            ],
            focus: [
                target.x,
                target.y,
                target.z,
                if curve.open { 1. } else { 0. },
            ],
            tint: palette.rgb(),
            right: [right.x, right.y, right.z, elapsed],
            vertical: [vertical.x, vertical.y, vertical.z, if point_effect == PointEffect::Star { 1. } else { 0. }],
            forward: [forward.x, forward.y, forward.z, 0.],
            eye: [eye.x, eye.y, eye.z, segments as f32],
            head: [head.x, head.y, head.z, ARC_STEPS as f32],
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&v));
    }
    pub fn paint<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, vp: Viewport) {
        pass.set_viewport(vp.x, vp.y, vp.w, vp.h, 0., 1.);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_pipeline(&self.core);
        pass.draw(2 * self.mesh..3 * self.mesh, 0..1);
        pass.set_pipeline(&self.glow);
        pass.draw(0..2 * self.mesh, 0..1);
        pass.set_pipeline(&self.head);
        pass.draw(3 * self.mesh..3 * self.mesh + 42, 0..1);
    }
}
pub fn depth_texture(device: &wgpu::Device, w: u32, h: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("Scene depth"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}
pub async fn request_device(
    adapter: &wgpu::Adapter,
) -> Result<(wgpu::Device, wgpu::Queue), wgpu::RequestDeviceError> {
    adapter
        .request_device(
            &wgpu::DeviceDescriptor {
                label: Some("MathSaver device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults()
                    .using_resolution(adapter.limits()),
            },
            None,
        )
        .await
}
pub fn encode_frame(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &SceneGpu,
    ui: &mut egui_wgpu::Renderer,
    color: &wgpu::TextureView,
    depth: &wgpu::TextureView,
    vp: Viewport,
    ctx: &egui::Context,
    output: egui::FullOutput,
    dimensions: [u32; 2],
) {
    let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: dimensions,
        pixels_per_point: output.pixels_per_point,
    };
    for (id, delta) in &output.textures_delta.set {
        ui.update_texture(device, queue, *id, delta);
    }
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Native frame"),
    });
    let commands = ui.update_buffers(device, queue, &mut enc, &jobs, &screen);
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        scene.paint(&mut pass, vp);
    }
    if !jobs.is_empty() {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Transparent interface"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        ui.render(&mut pass, &jobs, &screen);
    }
    queue.submit(commands.into_iter().chain(Some(enc.finish())));
    for id in &output.textures_delta.free {
        ui.free_texture(id);
    }
}
pub struct Renderer {
    surface: wgpu::Surface<'static>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth: wgpu::TextureView,
    pub scene: SceneGpu,
    ui: egui_wgpu::Renderer,
    pending_textures: egui::TexturesDelta,
}
impl Renderer {
    pub async fn new(window: Arc<Window>) -> Result<Self, Box<dyn std::error::Error>> {
        let size = window.inner_size();
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window)?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
            })
            .await
            .ok_or("No compatible graphics adapter")?;
        eprintln!("Graphics adapter: {:?}", adapter.get_info());
        let (device, queue) = request_device(&adapter).await?;
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: if format.is_srgb() {
                vec![format.remove_srgb_suffix()]
            } else {
                vec![]
            },
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        let depth = depth_texture(&device, config.width, config.height);
        let display_format = format.remove_srgb_suffix();
        let scene = SceneGpu::new(&device, display_format);
        let ui = egui_wgpu::Renderer::new(&device, display_format, None, 1);
        Ok(Self {
            surface,
            device,
            queue,
            config,
            depth,
            scene,
            ui,
            pending_textures: Default::default(),
        })
    }
    pub fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.device, &self.config);
        self.depth = depth_texture(&self.device, size.width, size.height);
    }
    pub fn dimensions(&self) -> [u32; 2] {
        [self.config.width, self.config.height]
    }
    pub fn render(
        &mut self,
        vp: Viewport,
        ctx: &egui::Context,
        mut output: egui::FullOutput,
    ) -> Result<(), wgpu::SurfaceError> {
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(error) => {
                self.pending_textures.append(output.textures_delta);
                return Err(error);
            }
        };
        self.pending_textures
            .append(std::mem::take(&mut output.textures_delta));
        output.textures_delta = std::mem::take(&mut self.pending_textures);
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.config.format.remove_srgb_suffix()),
            ..Default::default()
        });
        let dim = self.dimensions();
        encode_frame(
            &self.device,
            &self.queue,
            &self.scene,
            &mut self.ui,
            &view,
            &self.depth,
            vp,
            ctx,
            output,
            dim,
        );
        frame.present();
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn high_zoom_raises_mesh_density_only_as_needed() {
        use super::segments_for_zoom;
        assert_eq!(segments_for_zoom(1.), 4096);
        assert_eq!(segments_for_zoom(2.), 8192);
        assert_eq!(segments_for_zoom(4.), 16384);
        assert_eq!(segments_for_zoom(8.), 32768);
    }
    #[test]
    fn shader_is_valid_wgsl() {
        let module = naga::front::wgsl::parse_str(include_str!("trefoil.wgsl")).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }
    #[test]
    fn focus_viewport_fills_entire_surface() {
        let vp = super::Viewport::for_scene(1920, 1080, true, true, 1.);
        assert_eq!((vp.x, vp.y, vp.w, vp.h), (0., 0., 1920., 1080.));
    }
}
