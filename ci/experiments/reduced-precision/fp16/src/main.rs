//! The product's own scene (curve, camera, renderer) on wgpu 27, so that one
//! program can draw it with 32-bit and with 16-bit colour arithmetic.
#![allow(dead_code)]
mod camera;
mod curve;
mod gpu;
/// The renderer only needs this one type from egui, for its menu colours.
pub mod egui {
    pub struct Color32([u8; 3]);
    impl Color32 {
        pub fn from_rgb(r: u8, g: u8, b: u8) -> Self {
            Self([r, g, b])
        }
        pub fn r(&self) -> u8 {
            self.0[0]
        }
        pub fn g(&self) -> u8 {
            self.0[1]
        }
        pub fn b(&self) -> u8 {
            self.0[2]
        }
    }
}
use camera::{Camera, Follow};
use gpu::{Palette, PointEffect, SceneGpu, Viewport};
use std::{env, time::Instant};

const SHADERS: [(&str, &str); 3] = [
    ("f32", include_str!("trefoil.wgsl")),
    // The f16 source with every f16 replaced by f32: same operations, only wider.
    ("control", include_str!("control.wgsl")),
    ("f16", include_str!("trefoil_f16.wgsl")),
];
pub fn shader_source() -> &'static str {
    let wanted = env::var("LAB_SHADER").expect("LAB_SHADER");
    SHADERS.iter().find(|s| s.0 == wanted).expect("shader").1
}
type Case = (&'static str, Follow, f32, u32, u32, Palette, PointEffect, f64);
fn case(id: &str) -> Case {
    use Palette as P;
    use PointEffect as E;
    const TREE: &str = "Christmas tree";
    match id {
        "trefoil-orbit-fhd" => ("Trefoil", Follow::Orbit, 1., 1920, 1080, P::Gold, E::Comet, 165.),
        "trefoil-orbit-4k" => ("Trefoil", Follow::Orbit, 1., 3840, 2160, P::Gold, E::Comet, 165.),
        "map-chase16" => ("Sin-Cos Map", Follow::Chase, 16., 1920, 1080, P::Gold, E::Star, 719.),
        "tree-center64-4k" => (TREE, Follow::Center, 64., 3840, 2160, P::Garland, E::Comet, 348.),
        "tree-chase64-4k" => (TREE, Follow::Chase, 64., 3840, 2160, P::Garland, E::Star, 320.),
        "mercury-center16" => (TREE, Follow::Center, 16., 1920, 1080, P::SilverMercury, E::Comet, 348.),
        "chrome-orbit-fhd" => ("Trefoil", Follow::Orbit, 1., 1920, 1080, P::SilverChrome, E::Comet, 165.),
        "satin-orbit-fhd" => ("Trefoil", Follow::Orbit, 1., 1920, 1080, P::GoldSatin, E::Comet, 165.),
        "arc-orbit-fhd" => ("Orbit", Follow::Orbit, 1., 1920, 1080, P::NeonArc, E::Star, 165.),
        "nebula-orbit-fhd" => ("Trefoil", Follow::Orbit, 1., 1920, 1080, P::StardustNebula, E::Comet, 165.),
        _ => panic!("unknown case {id}"),
    }
}
struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    timestamps: bool,
}
fn open(f16: bool) -> Gpu {
    let mut desc = wgpu::InstanceDescriptor::from_env_or_default();
    if let Ok(path) = env::var("LAB_DXC") {
        desc.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::DynamicDxc {
            dxc_path: path,
            max_shader_model: wgpu::DxcShaderModel::V6_6,
        };
    }
    let instance = wgpu::Instance::new(&desc);
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        ..Default::default()
    }))
    .expect("graphics adapter");
    let info = adapter.get_info();
    let has = adapter.features();
    println!("GATE_ADAPTER {:?} {:?}", info.backend, info.name);
    println!(
        "LAB_ADAPTER type={:?} driver={:?} info={:?} shader_f16={} timestamps={}",
        info.device_type,
        info.driver,
        info.driver_info,
        has.contains(wgpu::Features::SHADER_F16),
        has.contains(wgpu::Features::TIMESTAMP_QUERY)
    );
    let timestamps = has.contains(wgpu::Features::TIMESTAMP_QUERY);
    let mut wanted = wgpu::Features::empty();
    if timestamps {
        wanted |= wgpu::Features::TIMESTAMP_QUERY;
    }
    if f16 {
        assert!(has.contains(wgpu::Features::SHADER_F16), "NO_SHADER_F16 on this adapter");
        wanted |= wgpu::Features::SHADER_F16;
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("fp16 lab"),
        required_features: wanted,
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .expect("device");
    Gpu { device, queue, timestamps }
}
/// Draws `frames` consecutive frames at 60 Hz after `warm` unmeasured ones.
fn draw(gpu: &Gpu, id: &str, warm: u32, frames: u32, save: Option<&str>, focus: bool) {
    let Gpu { device, queue, timestamps } = gpu;
    let (name, follow, zoom, w, h, palette, effect, phase) = case(id);
    let formulas = curve::builtin_formulas().unwrap();
    let curve = curve::compile(formulas.iter().find(|f| f.name == name).unwrap()).unwrap();
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let vp = Viewport::for_scene(w, h, false, focus, 1.);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let depth = gpu::depth_texture(device, w, h);
    let queries = timestamps.then(|| {
        device.create_query_set(&wgpu::QuerySetDescriptor {
            label: None,
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        })
    });
    let buffer = |size, usage| {
        device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false })
    };
    let resolved = buffer(256, wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
    let read = buffer(256, wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
    let wait = || {
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    };
    let mut scene = SceneGpu::new(device, format);
    let mut cam = Camera::default();
    cam.set_follow(follow);
    cam.zoom = zoom;
    let (mut prep, mut wall, mut gpu_ms) = (vec![], vec![], vec![]);
    let mut cold = 0.;
    for i in 0..warm + frames {
        let elapsed = f64::from(i) / 60.;
        cam.phase = phase + elapsed * 21.6 / f64::from(zoom).sqrt();
        cam.yaw = if follow == Follow::Orbit { (elapsed * 0.12) as f32 } else { 0. };
        let begin = Instant::now();
        scene.prepare(queue, &curve, 1, &mut cam, palette, effect, vp, elapsed as f32);
        let prepared = begin.elapsed().as_secs_f64() * 1000.;
        if i == 0 {
            cold = prepared;
        }
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: queries.as_ref().map(|q| wgpu::RenderPassTimestampWrites {
                    query_set: q,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                }),
                occlusion_query_set: None,
            });
            scene.paint(&mut pass, vp);
        }
        if let Some(q) = &queries {
            enc.resolve_query_set(q, 0..2, &resolved, 0);
            enc.copy_buffer_to_buffer(&resolved, 0, &read, 0, Some(16));
        }
        queue.submit(Some(enc.finish()));
        wait();
        let wall_ms = begin.elapsed().as_secs_f64() * 1000.;
        let mut on_gpu = wall_ms;
        if queries.is_some() {
            read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            wait();
            let bytes = read.slice(..).get_mapped_range();
            let a = u64::from_ne_bytes(bytes[0..8].try_into().unwrap());
            let b = u64::from_ne_bytes(bytes[8..16].try_into().unwrap());
            drop(bytes);
            read.unmap();
            on_gpu = b.saturating_sub(a) as f64 * f64::from(queue.get_timestamp_period()) / 1e6;
        }
        if i >= warm {
            prep.push(prepared);
            wall.push(wall_ms);
            gpu_ms.push(on_gpu);
            if let Some(path) = save {
                write_frame(gpu, &texture, w, h, &format!("{path}-{:03}.ppm", i - warm));
            }
        }
    }
    println!("GATE_RAW {id} cold={cold} prepare={prep:?} wall={wall:?} gpu={gpu_ms:?} submitted=1 vertices=1 total=1");
}
fn write_frame(gpu: &Gpu, texture: &wgpu::Texture, w: u32, h: u32, path: &str) {
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(w * h * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    gpu.queue.submit(Some(enc.finish()));
    buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for px in buffer.slice(..).get_mapped_range().chunks_exact(4) {
        out.extend_from_slice(&px[..3]);
    }
    std::fs::write(path, out).unwrap();
}
/// What each compiler accepts, and what the drivers would be given.
fn emit(dir: &str) {
    for (name, source) in SHADERS {
        let old = match naga019::front::wgsl::parse_str(source) {
            Err(e) => format!("rejected by the parser: {}", e.message()),
            Ok(module) => match naga019::valid::Validator::new(
                naga019::valid::ValidationFlags::all(),
                naga019::valid::Capabilities::all(),
            )
            .validate(&module)
            {
                Ok(_) => "accepted".into(),
                Err(e) => format!("rejected by the validator: {e:?}"),
            },
        };
        println!("NAGA_0_19_2 {name}: {old}");
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
        println!("NAGA_27_0_3 {name}: accepted");
        let mut fake = naga::back::msl::Options::default();
        fake.fake_missing_bindings = true;
        fake.lang_version = (2, 4);
        match naga::back::msl::write_string(&module, &info, &fake, &Default::default()) {
            Ok((text, _)) => std::fs::write(format!("{dir}/{name}.metal"), text).unwrap(),
            Err(e) => println!("MSL {name}: {e:?}"),
        }
        let mut options = naga::back::hlsl::Options::default();
        options.fake_missing_bindings = true;
        options.shader_model = naga::back::hlsl::ShaderModel::V6_2;
        let pipeline = naga::back::hlsl::PipelineOptions::default();
        let mut text = String::new();
        match naga::back::hlsl::Writer::new(&mut text, &options, &pipeline).write(&module, &info, None) {
            Ok(_) => std::fs::write(format!("{dir}/{name}.hlsl"), text).unwrap(),
            Err(e) => println!("HLSL {name}: {e:?}"),
        }
        match naga::back::spv::write_vec(&module, &info, &Default::default(), None) {
            Ok(words) => std::fs::write(format!("{dir}/{name}.spv"), bytemuck::cast_slice(&words)).unwrap(),
            Err(e) => println!("SPIR-V {name}: {e:?}"),
        }
    }
}
fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let f16 = env::var("LAB_SHADER").as_deref() == Ok("f16");
    match args[0].as_str() {
        "emit" => emit(&args[1]),
        "probe" => drop(open(f16)),
        "bench" => {
            let gpu = open(f16);
            let frames = env::var("PERF_GATE_FRAMES").unwrap().parse().unwrap();
            for id in env::var("PERF_GATE_CASES").unwrap().split(',') {
                draw(&gpu, id, 8, frames, None, true);
            }
        }
        "capture" => {
            let gpu = open(f16);
            draw(&gpu, &args[1], 2, args[3].parse().unwrap(), Some(&args[2]), false);
        }
        other => panic!("unknown mode {other}"),
    }
}
