//! Trial only. Draws ribbon shader variants from files next to the shared
//! program: MATHSAVER_LAB=folder with Palette-Follow-variant.wgsl, optionally
//! Palette-Follow-variant.vs.wgsl for a separate vertex module.
use super::*;
use std::time::Instant;

struct Target {
    format: wgpu::TextureFormat,
    texel: u32,
    color: wgpu::Texture,
    view: wgpu::TextureView,
}
struct Bench {
    device: Arc<wgpu::Device>,
    queue: wgpu::Queue,
    depth: wgpu::TextureView,
}
const W: u32 = 1280;
const H: u32 = 720;
const PASSES: u32 = 10;

impl Bench {
    fn target(&self, format: wgpu::TextureFormat, texel: u32) -> Target {
        let color = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = color.create_view(&Default::default());
        Target { format, texel, color, view }
    }
    fn pass(
        &self,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        scene: &SceneGpu,
        q: Option<(&wgpu::QuerySet, u32)>,
    ) {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: q.map(|(query_set, i)| wgpu::RenderPassTimestampWrites {
                query_set,
                beginning_of_pass_write_index: Some(i),
                end_of_pass_write_index: Some(i + 1),
            }),
            occlusion_query_set: None,
        });
        scene.paint(&mut pass, Viewport::for_scene(W, H, false, false, 1.));
    }
    fn map(&self, buffer: &wgpu::Buffer) -> Vec<u8> {
        let (tx, rx) = mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv().unwrap().unwrap();
        let bytes = buffer.slice(..).get_mapped_range().to_vec();
        buffer.unmap();
        bytes
    }
    fn buffer(&self, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage,
            mapped_at_creation: false,
        })
    }
    fn image(&self, target: &Target, scene: &SceneGpu) -> Vec<u8> {
        let row = (W * target.texel).next_multiple_of(256);
        let buffer = self.buffer(
            u64::from(row * H),
            wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        );
        let mut enc = self.device.create_command_encoder(&Default::default());
        self.pass(&mut enc, target, scene, None);
        enc.copy_texture_to_buffer(
            target.color.as_image_copy(),
            wgpu::ImageCopyBuffer {
                buffer: &buffer,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(enc.finish()));
        self.map(&buffer)
    }
    fn time(&self, target: &Target, scene: &SceneGpu, q: &wgpu::QuerySet) -> f64 {
        let size = u64::from(PASSES) * 16;
        let resolve = self.buffer(
            size,
            wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        );
        let read = self.buffer(
            size,
            wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        );
        let mut enc = self.device.create_command_encoder(&Default::default());
        for i in 0..PASSES {
            self.pass(&mut enc, target, scene, Some((q, i * 2)));
        }
        enc.resolve_query_set(q, 0..PASSES * 2, &resolve, 0);
        enc.copy_buffer_to_buffer(&resolve, 0, &read, 0, size);
        self.queue.submit(Some(enc.finish()));
        let stamps: Vec<u64> = self
            .map(&read)
            .chunks(8)
            .map(|b| u64::from_ne_bytes(b.try_into().unwrap()))
            .collect();
        let mut ms: Vec<f64> = stamps
            .chunks(2)
            .map(|p| (p[1] - p[0]) as f64 * f64::from(self.queue.get_timestamp_period()) / 1e6)
            .collect();
        ms.sort_by(f64::total_cmp);
        ms[ms.len() / 2]
    }
    fn install(&self, scene: &mut SceneGpu, format: wgpu::TextureFormat, vs: &str, fs: &str) {
        let module = |text: &str| {
            self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(text.to_owned().into()),
            })
        };
        let (vertex, fragment) = (module(vs), module(fs));
        let pipeline = |entry| two_module_pipeline(&self.device, &scene.pipeline_layout, &vertex, &fragment, format, entry);
        let pair = (pipeline("vs"), pipeline("compact_vs"));
        let (tx, rx) = mpsc::channel();
        tx.send(pair).ok().unwrap();
        let key = scene.ribbon_key.unwrap();
        scene.specialized = RibbonCache::new();
        scene.specialized.poll(key, Instant::now(), |_| Ok(rx));
        scene.specialized.poll(key, Instant::now(), |_| panic!("ready"));
        assert!(scene.specialized_ribbon().is_some());
    }
}
fn two_module_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    vertex: &wgpu::ShaderModule,
    fragment: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    entry: &str,
) -> wgpu::RenderPipeline {
    let add = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(layout),
        vertex: wgpu::VertexState { module: vertex, entry_point: entry, buffers: &[] },
        fragment: Some(wgpu::FragmentState {
            module: fragment,
            entry_point: "fs",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState { color: add, alpha: wgpu::BlendComponent::REPLACE }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Always,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    })
}

#[test]
#[ignore = "needs MATHSAVER_LAB"]
fn ribbon_shader_lab() {
    let folder = std::path::PathBuf::from(std::env::var("MATHSAVER_LAB").unwrap());
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::util::backend_bits_from_env().unwrap_or(wgpu::Backends::PRIMARY),
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(request_device_features(
        &adapter,
        wgpu::Features::TIMESTAMP_QUERY,
    ))
    .unwrap();
    let depth = depth_texture(&device, W, H);
    let lab = Bench { device: Arc::new(device), queue, depth };
    let queries = lab.device.create_query_set(&wgpu::QuerySetDescriptor {
        label: None,
        ty: wgpu::QueryType::Timestamp,
        count: PASSES * 2,
    });
    let targets = [
        lab.target(wgpu::TextureFormat::Bgra8Unorm, 4),
        lab.target(wgpu::TextureFormat::Rgba16Float, 8),
    ];
    let mut scenes = targets.each_ref().map(|t| SceneGpu::new(&lab.device, t.format));
    let curves = ["Trefoil", "Rose"].map(|name| {
        let formulas = crate::curve::builtin_formulas().unwrap();
        crate::curve::compile(formulas.iter().find(|f| f.name == name).unwrap()).unwrap()
    });
    let mut files: Vec<String> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|f| f.ends_with(".wgsl") && !f.ends_with(".vs.wgsl"))
        .collect();
    files.sort();
    let rounds: usize = std::env::var("MATHSAVER_LAB_ROUNDS").map_or(0, |v| v.parse().unwrap());
    let dump = std::env::var_os("MATHSAVER_LAB_DUMP").is_some();
    for file in files {
        let name = file.trim_end_matches(".wgsl");
        let part: Vec<&str> = name.splitn(3, '-').collect();
        let palette = Palette::ALL.into_iter().find(|p| format!("{p:?}") == part[0]).unwrap();
        let (follow, zoom) = match part[1] {
            "Orbit" => (Follow::Orbit, 1.),
            "Center" => (Follow::Center, 6.),
            "Chase" => (Follow::Chase, 2.),
            other => panic!("{other}"),
        };
        let fs = std::fs::read_to_string(folder.join(&file)).unwrap();
        let vs = std::fs::read_to_string(folder.join(format!("{name}.vs.wgsl"))).unwrap_or_else(|_| fs.clone());
        for (c, curve) in curves.iter().enumerate() {
            let mut line = format!("LAB {name} curve={c}");
            for (target, scene) in targets.iter().zip(&mut scenes) {
                let mut camera = Camera::default();
                camera.set_follow(follow);
                camera.capture_zoom(zoom);
                camera.phase = 20333.7;
                let effect = [PointEffect::Comet, PointEffect::Star][c];
                scene.prepare(&lab.queue, curve, c as u64 + 1, &mut camera, palette, effect, Viewport::for_scene(W, H, false, false, 1.), 12.);
                scene.specialized_enabled = true;
                lab.install(scene, target.format, &vs, &fs);
                let special = lab.image(target, scene);
                scene.specialized_enabled = false;
                let shared = lab.image(target, scene);
                if dump {
                    for (kind, bytes) in [("shared", &shared), ("special", &special)] {
                        std::fs::write(folder.join(format!("{name}-{c}-{kind}.{}", target.texel)), bytes).unwrap();
                    }
                }
                if target.texel == 4 {
                    let count = |least: u8| shared.iter().zip(&special).filter(|(a, b)| a.abs_diff(**b) >= least).count();
                    line += &format!(" steps1={} steps2={} steps3={}", count(1), count(2), count(3));
                } else {
                    let halves = |bytes: &[u8]| bytes.chunks(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>();
                    let changed = halves(&shared).iter().zip(&halves(&special)).filter(|(a, b)| a != b).count();
                    line += &format!(" half_changed={changed}");
                }
                if rounds > 0 && target.texel == 4 {
                    let mut ms = [Vec::new(), Vec::new()];
                    for round in 0..rounds + 2 {
                        for step in 0..2 {
                            let special = (round + step) % 2 == 1;
                            scene.specialized_enabled = special;
                            let t = lab.time(target, scene, &queries);
                            if round >= 2 {
                                ms[usize::from(special)].push(t);
                            }
                        }
                    }
                    let [a, b] = ms.map(|mut v| {
                        v.sort_by(f64::total_cmp);
                        v[v.len() / 2]
                    });
                    line += &format!(" gpu_ms {a:.3} -> {b:.3} ({:.1}%)", 100. * b / a);
                }
            }
            eprintln!("{line}");
        }
    }
}
