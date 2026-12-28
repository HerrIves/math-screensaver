//! Capture-only experimental scene scaling; not used by the window Renderer.
use crate::gpu::{self, SceneGpu, Viewport};
use std::time::Instant;

pub(crate) struct Config {
    pub scale: u32,
    pub timing: bool,
    pub ui_only: bool,
}
impl Config {
    pub fn from_env() -> Result<Self, Box<dyn std::error::Error>> {
        let scale = std::env::var("MATHSAVER_EXPERIMENT_SCENE_SCALE")
            .unwrap_or_else(|_| "100".into())
            .parse::<u32>()?;
        if !matches!(scale, 100 | 85 | 75) {
            return Err("Experimental capture scale must be 100, 85 or 75".into());
        }
        Ok(Self {
            scale,
            timing: std::env::var("MATHSAVER_EXPERIMENT_TIMING").as_deref() == Ok("1"),
            ui_only: std::env::var("MATHSAVER_EXPERIMENT_UI_ONLY").as_deref() == Ok("1"),
        })
    }
}

struct ScaledTarget {
    _texture: wgpu::Texture,
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    size: [u32; 2],
    bind: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
}
impl ScaledTarget {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat, size: [u32; 2]) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Experimental reduced-resolution scene"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let color = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let depth = gpu::depth_texture(device, size[0], size[1]);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Experimental linear upsample"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Experimental scene linear sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Experimental scene texture"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&color),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Experimental linear upsample shader"),
            source: wgpu::ShaderSource::Wgsl(
                r#"
@group(0) @binding(0) var source_tex: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;
struct Output { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> }
@vertex fn vs(@builtin(vertex_index) n: u32) -> Output {
    let uv=vec2<f32>(f32((n << 1u) & 2u), f32(n & 2u));
    var out: Output;
    out.pos=vec4<f32>(uv*vec2<f32>(2.0,-2.0)+vec2<f32>(-1.0,1.0),0.0,1.0);
    out.uv=uv;
    return out;
}
@fragment fn fs(v: Output) -> @location(0) vec4<f32> {
    return textureSample(source_tex,source_sampler,v.uv);
}
"#
                .into(),
            ),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Experimental linear upsample pipeline"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Experimental scene composite"),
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
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        Self {
            _texture: texture,
            color,
            depth,
            size,
            bind,
            pipeline,
        }
    }
}

struct Timer {
    query: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
}
impl Timer {
    fn new(device: &wgpu::Device) -> Self {
        let query = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("Experimental capture GPU pass timestamps"),
            ty: wgpu::QueryType::Timestamp,
            count: 6,
        });
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Experimental timestamp resolve"),
            size: 48,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Experimental timestamp readback"),
            size: 48,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            query,
            resolve,
            readback,
        }
    }
    fn writes(&self, n: u32) -> wgpu::RenderPassTimestampWrites<'_> {
        wgpu::RenderPassTimestampWrites {
            query_set: &self.query,
            beginning_of_pass_write_index: Some(n),
            end_of_pass_write_index: Some(n + 1),
        }
    }
    fn collect(&self, device: &wgpu::Device, queue: &wgpu::Queue, count: u32) -> Vec<f64> {
        let slice = self.readback.slice(..u64::from(count) * 8);
        let (send, receive) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = send.send(r);
        });
        device.poll(wgpu::Maintain::Wait);
        receive
            .recv()
            .expect("timestamp readback callback")
            .expect("timestamp readback");
        let mapped = slice.get_mapped_range();
        let stamps: Vec<u64> = mapped
            .chunks_exact(8)
            .map(|p| u64::from_le_bytes(p.try_into().unwrap()))
            .collect();
        let period = f64::from(queue.get_timestamp_period()) / 1_000_000.;
        let mut out: Vec<f64> = stamps
            .chunks_exact(2)
            .map(|p| (p[1].saturating_sub(p[0])) as f64 * period)
            .collect();
        out.push((stamps.last().unwrap().saturating_sub(stamps[0])) as f64 * period);
        drop(mapped);
        self.readback.unmap();
        out
    }
}

pub(crate) struct CaptureExperiment {
    config: Config,
    native: [u32; 2],
    native_depth: Option<wgpu::TextureView>,
    scaled: Option<ScaledTarget>,
    timer: Option<Timer>,
}
impl CaptureExperiment {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        native: [u32; 2],
        config: Config,
    ) -> Self {
        let actual = if config.scale == 100 {
            native
        } else {
            native.map(|v| ((v * config.scale + 50) / 100).max(1))
        };
        let scaled = (config.scale != 100 && !config.ui_only)
            .then(|| ScaledTarget::new(device, format, actual));
        let native_depth = (config.scale == 100 && !config.ui_only)
            .then(|| gpu::depth_texture(device, native[0], native[1]));
        let timer = (config.timing && device.features().contains(wgpu::Features::TIMESTAMP_QUERY))
            .then(|| Timer::new(device));
        eprintln!(
            "EXPERIMENT_CAPTURE scale={} native={}x{} scene={}x{} ui_only={} gpu_timestamps={}",
            config.scale,
            native[0],
            native[1],
            actual[0],
            actual[1],
            config.ui_only,
            timer.is_some()
        );
        Self {
            config,
            native,
            native_depth,
            scaled,
            timer,
        }
    }
    pub fn encode(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &SceneGpu,
        ui: &mut egui_wgpu::Renderer,
        color: &wgpu::TextureView,
        vp: Viewport,
        ctx: &egui::Context,
        output: egui::FullOutput,
    ) {
        if self.config.scale == 100 && !self.config.timing && !self.config.ui_only {
            // The uninstrumented 100% reference remains the exact original path.
            gpu::encode_frame(
                device,
                queue,
                scene,
                ui,
                color,
                self.native_depth.as_ref().unwrap(),
                vp,
                ctx,
                output,
                self.native,
            );
            return;
        }
        let start = Instant::now();
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: self.native,
            pixels_per_point: output.pixels_per_point,
        };
        for (id, delta) in &output.textures_delta.set {
            ui.update_texture(device, queue, *id, delta);
        }
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Experimental capture frame"),
        });
        let commands = ui.update_buffers(device, queue, &mut enc, &jobs, &screen);
        let mut count = 0u32;
        let mut labels = Vec::new();
        {
            let (target, depth, paint_vp) = if let Some(s) = &self.scaled {
                let sx = s.size[0] as f32 / self.native[0] as f32;
                let sy = s.size[1] as f32 / self.native[1] as f32;
                (
                    &s.color,
                    Some(&s.depth),
                    Viewport {
                        x: vp.x * sx,
                        y: vp.y * sy,
                        w: vp.w * sx,
                        h: vp.h * sy,
                        ambient: vp.ambient,
                    },
                )
            } else {
                (color, self.native_depth.as_ref(), vp)
            };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Experimental scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: depth.map(|view| {
                    wgpu::RenderPassDepthStencilAttachment {
                        view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.),
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }
                }),
                timestamp_writes: self.timer.as_ref().map(|t| t.writes(count)),
                occlusion_query_set: None,
            });
            count += 2;
            labels.push("scene");
            if !self.config.ui_only {
                scene.paint(&mut pass, paint_vp);
            }
        }
        if let Some(s) = &self.scaled {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Experimental linear scene upscale"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: self.timer.as_ref().map(|t| t.writes(count)),
                occlusion_query_set: None,
            });
            count += 2;
            labels.push("upscale");
            pass.set_pipeline(&s.pipeline);
            pass.set_bind_group(0, &s.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        if !jobs.is_empty() {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Transparent interface at native size"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: self.timer.as_ref().map(|t| t.writes(count)),
                occlusion_query_set: None,
            });
            count += 2;
            labels.push("ui");
            ui.render(&mut pass, &jobs, &screen);
        }
        if let Some(t) = &self.timer {
            enc.resolve_query_set(&t.query, 0..count, &t.resolve, 0);
            enc.copy_buffer_to_buffer(&t.resolve, 0, &t.readback, 0, u64::from(count) * 8);
        }
        queue.submit(commands.into_iter().chain(Some(enc.finish())));
        let submit_wall_ms = start.elapsed().as_secs_f64() * 1000.;
        for id in &output.textures_delta.free {
            ui.free_texture(id);
        }
        if let Some(t) = &self.timer {
            let times = t.collect(device, queue, count);
            for (name, ms) in labels.iter().zip(times.iter()) {
                eprint!("EXPERIMENT_GPU {}={:.6}ms ", name, ms);
            }
            eprintln!(
                "total={:.6}ms host_submit={:.6}ms host_complete={:.6}ms",
                times.last().unwrap(),
                submit_wall_ms,
                start.elapsed().as_secs_f64() * 1000.
            );
        }
    }
}
