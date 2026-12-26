use crate::{
    camera::{Camera, Follow},
    curve::Curve,
};
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::{dpi::PhysicalSize, window::Window};

const BASE_SEGMENTS: u32 = 4096;
const MAX_SEGMENTS: u32 = BASE_SEGMENTS * 64;
const CACHE_EXTRA: u32 = 1024;
const HISTORY: f64 = 10080.;
const CACHE_POINTS: u32 = MAX_SEGMENTS + CACHE_EXTRA + 4;

fn phase_grid(phase: f64, segments: u32) -> (i64, f64) {
    phase_grid_with_history(phase, segments, HISTORY)
}
fn phase_grid_with_history(phase: f64, segments: u32, history: f64) -> (i64, f64) {
    let step = history / f64::from(segments);
    ((phase / step).floor() as i64, step)
}
#[derive(Default)]
struct PathCache {
    start: i64,
    segments: u32,
    revision: Option<u64>,
}
impl PathCache {
    fn offset(&self, grid: i64, segments: u32, revision: u64) -> Option<u32> {
        if self.segments != segments || self.revision != Some(revision) {
            return None;
        }
        let offset = grid - i64::from(segments) - self.start;
        if offset < 1 || offset > i64::from(CACHE_EXTRA + 1) {
            None
        } else {
            Some(offset as u32)
        }
    }
    fn rebuild(
        &mut self,
        curve: &Curve,
        grid: i64,
        segments: u32,
        revision: u64,
        step: f64,
    ) -> Vec<[f32; 4]> {
        self.start = grid - i64::from(segments) - 1;
        self.segments = segments;
        self.revision = Some(revision);
        (0..segments + CACHE_EXTRA + 4)
            .map(|i| {
                let p = curve.track((self.start + i64::from(i)) as f64 * step);
                [p.x, p.y, p.z, 0.]
            })
            .collect()
    }
}
fn segments_for_zoom(zoom: f32) -> u32 {
    // At 8x, the previous 2.46 phase-unit chord is visibly angular.
    // Leave the normal-view vertex budget unchanged.
    if zoom >= 20. {
        BASE_SEGMENTS * 32
    } else if zoom >= 12. {
        BASE_SEGMENTS * 16
    } else if zoom >= 6. {
        BASE_SEGMENTS * 8
    } else if zoom >= 3. {
        BASE_SEGMENTS * 4
    } else if zoom >= 1.5 {
        BASE_SEGMENTS * 2
    } else {
        BASE_SEGMENTS
    }
}
fn continuous_segments(target: u32) -> u32 {
    // One analytic ribbon means two times the geometric resolution with
    // fewer submitted vertices than three former layer passes.
    (target * 2).min(MAX_SEGMENTS)
}
fn recurrence_segments(target: u32, iterations: usize) -> u32 {
    // All discrete iterates lie on anchored mesh boundaries; no chord skips
    // an iteration. Additional subdivisions only interpolate within an edge.
    let n = iterations as u32;
    (target.div_ceil(n).min(MAX_SEGMENTS / n)) * n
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
        match self {
            Self::Comet => "Comet",
            Self::Star => "Star",
        }
    }
    pub fn from_label(value: Option<&str>) -> Self {
        match value {
            Some("Star") => Self::Star,
            _ => Self::Comet,
        }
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
    pub fn for_scene(width: u32, height: u32, _editor: bool, _focus: bool, _scale: f32) -> Self {
        Self {
            x: 0.,
            y: 0.,
            w: (width as f32).max(1.),
            h: (height as f32).max(1.),
        }
    }
}
const SPARKS: usize = 16;
const SPARK_INTERVAL: f64 = 0.050;
const SPARK_LIFETIME: f64 = 0.72;
#[derive(Clone, Copy)]
struct Spark {
    born: f64,
    origin: glam::Vec3,
    velocity: glam::Vec3,
    lifetime: f64,
    energy: f32,
}
impl Spark {
    fn sample(self, time: f64) -> [f32; 4] {
        let age = (time - self.born) as f32;
        let t = (age / self.lifetime as f32).clamp(0., 1.);
        let rise = (age / 0.018).clamp(0., 1.);
        let onset = rise * rise * (3. - 2. * rise);
        let position = self.origin + self.velocity * age;
        [
            position.x,
            position.y,
            position.z,
            self.energy * onset * (1. - t).powf(1.6),
        ]
    }
}
#[derive(Default)]
struct Comet {
    sparks: Vec<Spark>,
    previous: Option<(f64, f64, u64)>,
    next: f64,
    serial: u32,
}
impl Comet {
    fn emit(&mut self, curve: &Curve, phase: f64, time: f64, zoom: f32) {
        use glam::Vec3;
        let origin = curve.track(phase);
        let tangent = (curve.track(phase + 0.15) - curve.track(phase - 0.15)).normalize_or_zero();
        let fallback = if tangent.y.abs() < 0.9 {
            Vec3::Y
        } else {
            Vec3::X
        };
        let right = tangent.cross(fallback).normalize_or_zero();
        let up = tangent.cross(right).normalize_or_zero();
        let angle = self.serial as f32 * 2.399963;
        let scatter = right * angle.cos() + up * angle.sin();
        let speed = 0.19 + (self.serial % 4) as f32 * 0.055;
        let velocity = (scatter * speed - tangent * 0.06) / zoom.max(1.).sqrt();
        let lifetime = SPARK_LIFETIME * (0.67 + 0.33 * (self.serial % 5) as f64 / 4.);
        let energy = 0.56 + 0.44 * (self.serial % 7) as f32 / 6.;
        self.serial = self.serial.wrapping_add(1);
        self.sparks.push(Spark {
            born: time,
            origin,
            velocity,
            lifetime,
            energy,
        });
        if self.sparks.len() > SPARKS {
            self.sparks.remove(0);
        }
    }
    fn update(
        &mut self,
        curve: &Curve,
        revision: u64,
        phase: f64,
        elapsed: f32,
        zoom: f32,
        effect: PointEffect,
        speed: f32,
    ) -> [[f32; 4]; SPARKS] {
        let time = f64::from(elapsed);
        if effect != PointEffect::Comet {
            self.sparks.clear();
            self.previous = None;
            return [[0.; 4]; SPARKS];
        }
        let previous = self
            .previous
            .filter(|(t, p, rev)| *rev == revision && time >= *t && time - *t < 1.0 && phase >= *p);
        if let Some((last, last_phase, _)) = previous {
            while self.next <= time {
                let t = ((self.next - last) / (time - last).max(0.000001)).clamp(0., 1.);
                self.emit(
                    curve,
                    last_phase + (phase - last_phase) * t,
                    self.next,
                    zoom,
                );
                self.next += SPARK_INTERVAL;
            }
        } else {
            // Initial history only; once emitted particles have their own fixed world trajectory.
            self.sparks.clear();
            self.next = time - SPARK_LIFETIME;
            while self.next <= time {
                let delta = time - self.next;
                self.emit(
                    curve,
                    phase - delta * f64::from(36. * speed / zoom.max(1.).sqrt()),
                    self.next,
                    zoom,
                );
                self.next += SPARK_INTERVAL;
            }
        }
        self.sparks
            .retain(|spark| time - spark.born < spark.lifetime);
        self.previous = Some((time, phase, revision));
        let mut data = [[0.; 4]; SPARKS];
        for (out, spark) in data.iter_mut().zip(&self.sparks) {
            *out = spark.sample(time);
        }
        data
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
    sparks: [[f32; 4]; SPARKS],
}
pub struct SceneGpu {
    core: wgpu::RenderPipeline,
    head: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    curve: wgpu::Buffer,
    bind: wgpu::BindGroup,
    cache: PathCache,
    mesh: u32,
    comet: Comet,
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
                sparks: [[0.; 4]; SPARKS],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let curve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Phase-anchored cached world samples"),
            size: u64::from(CACHE_POINTS) * 16,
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
            "Continuously composited luminous core",
            false,
            wgpu::CompareFunction::Always,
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
            head,
            uniforms: uniform,
            curve,
            bind,
            cache: PathCache::default(),
            mesh: (BASE_SEGMENTS + 1) * 6,
            comet: Comet::default(),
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
        let head = curve.track(camera.phase);
        // Screen-space chord size also grows with physical resolution and perspective.
        let screen_scale = if camera.zoom >= 1.5 || camera.follow == Follow::Chase {
            (viewport.w.min(viewport.h) / 720.).max(1.)
        } else {
            1.
        };
        let perspective_scale = if camera.follow == Follow::Chase {
            2.0
        } else {
            1.0
        };
        let detail = camera.zoom * screen_scale * perspective_scale;
        let baseline = segments_for_zoom(detail);
        let continuous_detail = continuous_segments(baseline);
        let (segments, grid, step) = if let Some(iterations) = curve.recurrence_steps {
            let segments = recurrence_segments(baseline, iterations);
            let (grid, step) = phase_grid_with_history(camera.phase, segments, 720.);
            (segments, grid, step)
        } else {
            let (grid, step) = phase_grid(camera.phase, continuous_detail);
            (continuous_detail, grid, step)
        };
        let offset = self
            .cache
            .offset(grid, segments, revision)
            .unwrap_or_else(|| {
                let points = self.cache.rebuild(curve, grid, segments, revision, step);
                queue.write_buffer(&self.curve, 0, bytemuck::cast_slice(&points));
                1
            });
        // Extra segment joins the last anchored grid sample to the precise head.
        self.mesh = (segments + 1) * 6;
        let local_phase = camera.phase.rem_euclid(1440.) as f32;
        let fraction = (camera.phase - grid as f64 * step) as f32;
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
        let sparks = self.comet.update(
            curve,
            revision,
            camera.phase,
            elapsed,
            camera.zoom,
            point_effect,
            camera.speed(),
        );
        let v = Params {
            scene: [local_phase, viewport.w, viewport.h, camera.zoom],
            camera: [
                camera.yaw,
                camera.pitch,
                camera.follow as u32 as f32,
                camera.view.shader_index(curve) as f32,
            ],
            focus: [
                target.x,
                target.y,
                target.z,
                if curve.recurrence_steps.is_some() {
                    2.
                } else if curve.open {
                    1.
                } else {
                    0.
                },
            ],
            tint: palette.rgb(),
            right: [right.x, right.y, right.z, elapsed],
            vertical: [
                vertical.x,
                vertical.y,
                vertical.z,
                if point_effect == PointEffect::Star {
                    1.
                } else {
                    0.
                },
            ],
            forward: [forward.x, forward.y, forward.z, fraction],
            eye: [eye.x, eye.y, eye.z, segments as f32],
            head: [head.x, head.y, head.z, offset as f32],
            sparks,
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&v));
    }
    pub fn paint<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, vp: Viewport) {
        pass.set_viewport(vp.x, vp.y, vp.w, vp.h, 0., 1.);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_pipeline(&self.core);
        pass.draw(0..self.mesh, 0..1);
        pass.set_pipeline(&self.head);
        pass.draw(
            3 * self.mesh..3 * self.mesh + ((SPARKS as u32 + 1) * 6),
            0..1,
        );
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
    pub adapter_name: String,
    pub(crate) instance: wgpu::Instance,
    pub(crate) adapter: wgpu::Adapter,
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
        let info = adapter.get_info();
        let adapter_name = format!("{} ({:?})", info.name, info.backend);
        eprintln!("Graphics adapter: {:?}", info);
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
            adapter_name,
            instance,
            adapter,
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
        assert_eq!(segments_for_zoom(16.), 65536);
        assert_eq!(segments_for_zoom(32.), 131072);
    }
    #[test]
    fn wave_mesh_doubles_detail_and_preserves_exact_curve() {
        let c = crate::curve::compile(
            &crate::curve::builtin_formulas()
                .unwrap()
                .into_iter()
                .find(|f| f.name == "Wave")
                .unwrap(),
        )
        .unwrap();
        for zoom in [1., 3., 8., 16., 32.] {
            let old = super::segments_for_zoom(zoom);
            let new = super::continuous_segments(old);
            assert_eq!(new, old * 2);
            assert!(new <= super::MAX_SEGMENTS);
            assert!(new * 6 < old * 18);
            let step = super::HISTORY / f64::from(old);
            let mut old_error = 0f32;
            let mut new_error = 0f32;
            // Mathematical path itself is untouched; finer samples reduce chord error.
            for i in 0..(720. / step).ceil() as u32 {
                let a = f64::from(i) * step;
                let b = a + step;
                let m = (a + b) * 0.5;
                old_error = old_error.max(c.track(m).distance(c.track(a).lerp(c.track(b), 0.5)));
                for (u, v) in [(a, m), (m, b)] {
                    new_error = new_error.max(
                        c.track((u + v) * 0.5)
                            .distance(c.track(u).lerp(c.track(v), 0.5)),
                    );
                }
            }
            assert!(
                new_error < old_error * 0.70,
                "{zoom}x {new_error} vs {old_error}"
            );
        }
    }
    #[test]
    fn recurrence_grid_keeps_every_iterate_on_a_vertex() {
        for n in [32, 384, 1001, 2048] {
            for zoom in [1., 8., 16.] {
                let target = super::segments_for_zoom(zoom);
                let segments = super::recurrence_segments(target, n);
                assert_eq!(segments % n as u32, 0);
                assert!(segments <= super::MAX_SEGMENTS);
                let (_, step) = super::phase_grid_with_history(0., segments, 720.);
                assert!(((720. / n as f64) / step - (segments / n as u32) as f64).abs() < 1e-8);
            }
        }
    }
    #[test]
    fn anchored_cache_reuses_world_points_without_per_frame_resampling() {
        use super::{phase_grid, PathCache};
        let curve = crate::curve::compile(&crate::curve::builtin_formulas().unwrap()[0]).unwrap();
        let n = 32768;
        let (g, step) = phase_grid(165., n);
        let mut cache = PathCache::default();
        let points = cache.rebuild(&curve, g, n, 42, step);
        assert_eq!(cache.offset(g, n, 42), Some(1));
        assert_eq!(cache.offset(g + 1, n, 42), Some(2));
        let p = curve.track(g as f64 * step);
        assert_eq!(points[1 + n as usize], [p.x, p.y, p.z, 0.]);
        assert_eq!(cache.offset(g + 1024, n, 42), Some(1025));
        assert_eq!(cache.offset(g + 1025, n, 42), None);
        assert_eq!(cache.offset(g, n, 43), None);
        assert_eq!(cache.offset(g, n / 2, 42), None);
    }
    #[test]
    fn comet_particles_move_independently_and_expire() {
        use super::{Comet, PointEffect, SPARK_LIFETIME};
        let curve = crate::curve::compile(&crate::curve::builtin_formulas().unwrap()[0]).unwrap();
        let mut comet = Comet::default();
        comet.update(&curve, 1, 200., 0., 1., PointEffect::Comet, 0.6);
        let spark = *comet.sparks.last().unwrap();
        let a = spark.sample(0.);
        let b = spark.sample(0.2);
        assert!(a[3] > b[3]);
        assert_ne!(&a[..3], &b[..3]);
        comet.update(&curve, 1, 250., 0.2, 1., PointEffect::Comet, 0.6);
        let old = comet.sparks.iter().find(|p| p.born == spark.born).unwrap();
        assert_eq!(old.sample(0.2), b);
        comet.update(
            &curve,
            1,
            275.,
            SPARK_LIFETIME as f32 + 0.1,
            1.,
            PointEffect::Comet,
            0.6,
        );
        assert!(comet.sparks.iter().all(|p| p.born > spark.born));
        let data = comet.update(&curve, 1, 275., 1., 1., PointEffect::Star, 0.6);
        assert!(data.iter().all(|p| p[3] == 0.));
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
    fn menus_and_focus_leave_full_scene_viewport_unchanged() {
        for editor in [false, true] {
            for focus in [false, true] {
                let vp = super::Viewport::for_scene(1920, 1080, editor, focus, 1.5);
                assert_eq!((vp.x, vp.y, vp.w, vp.h), (0., 0., 1920., 1080.));
            }
        }
    }
}
