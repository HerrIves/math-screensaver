//! R72 hosted lab-only real App + egui + exact encode_frame diagnostic.
#![allow(dead_code)]
#[path="../app.rs"] mod app;
#[path="../blackout.rs"] mod blackout;
#[path="../camera.rs"] mod camera;
#[path="../curve.rs"] mod curve;
#[path="../gpu.rs"] mod gpu;
#[path="../host.rs"] mod host;
#[path="../load.rs"] mod load;
#[path="../load_panel.rs"] mod load_panel;
#[path="../math_layout.rs"] mod math_layout;
#[path="../storage.rs"] mod storage;
#[path="../tour.rs"] mod tour;
use egui::{Color32, Pos2, Rect, Vec2};
use std::path::PathBuf;
use std::time::Instant;

fn target(device:&wgpu::Device,w:u32,h:u32,format:wgpu::TextureFormat)
    ->(wgpu::Texture,wgpu::TextureView,wgpu::TextureView) {
    let color=device.create_texture(&wgpu::TextureDescriptor {
        label:Some("R72 actual app capture"),
        size:wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1},
        mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,
        format,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::COPY_SRC,
        view_formats:&[],
    });
    let view=color.create_view(&Default::default());
    let depth=gpu::depth_texture(device,w,h);
    (color,view,depth)
}
fn readback(device:&wgpu::Device,queue:&wgpu::Queue,color:&wgpu::Texture,w:u32,h:u32,path:PathBuf) {
    assert_eq!((w*4)%256,0);
    let bytes=u64::from(w)*u64::from(h)*4;
    let read=device.create_buffer(&wgpu::BufferDescriptor {
        label:Some("R72 validation readback"),size:bytes,
        usage:wgpu::BufferUsages::MAP_READ|wgpu::BufferUsages::COPY_DST,
        mapped_at_creation:false,
    });
    let mut enc=device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::ImageCopyTexture{texture:color,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},
        wgpu::ImageCopyBuffer{buffer:&read,layout:wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(w*4),rows_per_image:Some(h)}},
        wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1}
    );
    queue.submit(Some(enc.finish()));
    let (tx,rx)=std::sync::mpsc::channel();
    read.slice(..).map_async(wgpu::MapMode::Read,move |r|{let _=tx.send(r);});
    device.poll(wgpu::Maintain::Wait);
    rx.recv().unwrap().unwrap();
    let mapped=read.slice(..).get_mapped_range();
    let lit=mapped.chunks_exact(4).filter(|p| p[..3].iter().any(|&v|v>4)).count();
    assert!(lit>100,"actual app frame blank");
    std::fs::write(path,&*mapped).unwrap();
    drop(mapped);read.unmap();
}

fn main() {
    let instance=wgpu::Instance::new(wgpu::InstanceDescriptor{
        backends:wgpu::Backends::VULKAN,..Default::default()
    });
    let adapter=pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions{
        power_preference:wgpu::PowerPreference::LowPower,compatible_surface:None,force_fallback_adapter:false
    })).expect("required software Vulkan adapter");
    let info=adapter.get_info();
    assert_eq!(info.backend,wgpu::Backend::Vulkan);
    assert_eq!(info.device_type,wgpu::DeviceType::Cpu);
    assert!(info.name.to_lowercase().contains("llvmpipe"));
    assert!(adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY),"timestamp feature unavailable");
    eprintln!("R72_APP_ADAPTER {:?}",info);
    let (device,queue)=pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor{
        label:Some("R72 actual app probe"),
        required_features:wgpu::Features::TIMESTAMP_QUERY,
        required_limits:wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
    },None)).unwrap();
    gpu::r72_lab_init(&device);
    let profile=PathBuf::from(std::env::var("R72_APP_PROFILE").expect("synthetic profile"));
    let capture=std::env::var("R72_APP_CAPTURE_DIR").ok().map(PathBuf::from);
    let mut app=app::App::new(Some(profile),false).unwrap();
    app.choose_named("Trefoil").unwrap();
    assert_eq!(app.palette,gpu::Palette::Gold);
    assert_eq!(app.point_effect,gpu::PointEffect::Comet);
    app.measure_load=false;app.editor=false;app.settings=false;app.focus=false;app.tour=None;
    let ctx=egui::Context::default();
    app::App::apply_style(&ctx);
    let format=wgpu::TextureFormat::Rgba8Unorm;
    let mut scene=gpu::SceneGpu::new(&device,format);
    let mut ui=egui_wgpu::Renderer::new(&device,format,None,1);
    let mut time=0.0f64;
    let mut n=0u32;
    let mut texture=None;
    let mut output=Vec::new();
    for (state,w,h,ppp) in [("awake",1920u32,1080u32,1.0f32),("hidden",1920,1080,1.0),("wake-resize",2560,1440,1.25)] {
        if state=="hidden"{time+=30.;}
        ctx.set_pixels_per_point(ppp);
        let (color,view,depth)=target(&device,w,h,format);
        let mut rows=Vec::new();
        let mut hidden_set=0usize; let mut hidden_free=0usize;
        for i in 0..56u32 {
            if state=="hidden" && i==16 {
                texture=Some(ctx.load_texture("r72-hidden-texture",
                    egui::ColorImage::new([2,2],Color32::from_rgb(35,75,120)),egui::TextureOptions::LINEAR));
            }
            if state=="hidden" && i==24 {drop(texture.take());}
            let events=if state=="hidden"{vec![]}else{
                vec![egui::Event::PointerMoved(Pos2::new(w as f32/ppp*0.61+(i%5) as f32,h as f32/ppp*0.53))]
            };
            let begin=Instant::now();
            let frame=ctx.run(egui::RawInput{
                screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(w as f32/ppp,h as f32/ppp))),
                time:Some(time),events,..Default::default()
            },|ctx|app.ui(ctx));
            let ui_ms=begin.elapsed().as_secs_f64()*1000.;
            app.camera.phase=165.+f64::from(n)*0.36;
            let vp=gpu::Viewport::for_scene(w,h,app.editor,app.focus,1.);
            let prep=Instant::now();
            scene.prepare(&queue,&app.curve,app.revision,&mut app.camera,app.palette,app.point_effect,vp,n as f32/60.);
            let prepare_ms=prep.elapsed().as_secs_f64()*1000.;
            let submit=Instant::now();
            gpu::encode_frame(&device,&queue,&scene,&mut ui,&view,&depth,vp,&ctx,frame,[w,h]);
            let submit_ms=submit.elapsed().as_secs_f64()*1000.;
            device.poll(wgpu::Maintain::Wait);
            let wall_ms=begin.elapsed().as_secs_f64()*1000.;
            let (scene_ms,interface_ms,shapes,jobs,set,free)=gpu::r72_lab_read(&device,&queue);
            if state=="hidden" {
                assert_eq!(jobs,0,"Auto idle unexpectedly emitted render jobs");
                hidden_set+=set;hidden_free+=free;
            } else if i>=8 {
                assert!(jobs>0,"awake/wake did not actually paint UI");
            }
            if state=="wake-resize" && i==0 {
                assert!(jobs>0,"pointer wake must restore UI on same frame");
            }
            if i>=8 {
                rows.push(serde_json::json!({"ui_ms":ui_ms,"prepare_ms":prepare_ms,"submit_ms":submit_ms,
                    "wall_ms":wall_ms,"gpu_scene_ms":scene_ms,"gpu_interface_ms":interface_ms,
                    "shapes":shapes,"jobs":jobs,"set":set,"free":free}));
            }
            if let Some(ref dir)=capture {
                if i==55 || (state=="hidden" && [0,16,24].contains(&i)) || (state=="wake-resize" && i==0) {
                    readback(&device,&queue,&color,w,h,dir.join(format!("{state}-{i}-{w}x{h}.rgba")));
                }
            }
            n+=1;time+=1./60.;
        }
        if state=="hidden" {
            assert!(hidden_set>0 && hidden_free>0,"hidden texture set/free lifecycle not exercised");
        }
        output.push(serde_json::json!({"state":state,"width":w,"height":h,"pixels_per_point":ppp,
            "hidden_set":hidden_set,"hidden_free":hidden_free,"frames":rows}));
    }
    println!("R72_APP_RAW {}",serde_json::to_string(&output).unwrap());
}
