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
        label:Some("R72 switch app capture"),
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


fn render_frame(
    device:&wgpu::Device,queue:&wgpu::Queue,scene:&mut gpu::SceneGpu,
    renderer:&mut egui_wgpu::Renderer,view:&wgpu::TextureView,depth:&wgpu::TextureView,
    ctx:&egui::Context,app:&mut app::App,time:&mut f64,n:&mut u32,events:Vec<egui::Event>,
) -> (Vec<Option<Pos2>>,usize,f64,f64) {
    const W:u32=1920; const H:u32=1080;
    let begin=Instant::now();
    let output=ctx.run(egui::RawInput{
        screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(W as f32,H as f32))),
        time:Some(*time),events,..Default::default()
    },|ctx|app.ui(ctx));
    let shapes=output.shapes.len();
    let positions=gpu::Palette::ALL.into_iter().map(|palette| {
        output.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Circle(c) if c.radius==10. && c.fill==palette.color() && s.clip_rect.contains(c.center)=>Some(c.center),
            _=>None,
        })
    }).collect();
    app.camera.phase=165.+f64::from(*n)*0.36;
    let vp=gpu::Viewport::for_scene(W,H,app.editor,app.focus,1.);
    scene.prepare(queue,&app.curve,app.revision,&mut app.camera,app.palette,app.point_effect,vp,*n as f32/60.);
    let submit=Instant::now();
    gpu::encode_frame(device,queue,scene,renderer,view,depth,vp,ctx,output,[W,H]);
    device.poll(wgpu::Maintain::Wait);
    let submit_ms=submit.elapsed().as_secs_f64()*1000.;
    let wall_ms=begin.elapsed().as_secs_f64()*1000.;
    *n+=1;*time+=1./60.;
    (positions,shapes,wall_ms,submit_ms)
}
fn main() {
    const W:u32=1920;const H:u32=1080;
    let instance=wgpu::Instance::new(wgpu::InstanceDescriptor{backends:wgpu::Backends::VULKAN,..Default::default()});
    let adapter=pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions{
        power_preference:wgpu::PowerPreference::LowPower,compatible_surface:None,force_fallback_adapter:false
    })).expect("required software Vulkan adapter");
    let info=adapter.get_info();
    assert_eq!(info.backend,wgpu::Backend::Vulkan);
    assert_eq!(info.device_type,wgpu::DeviceType::Cpu);
    assert!(info.name.to_lowercase().contains("llvmpipe"));
    eprintln!("R72_SWITCH_ADAPTER {:?}",info);
    let (device,queue)=pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor{
        label:Some("R72 actual swatch transition"),
        required_features:wgpu::Features::empty(),
        required_limits:wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
    },None)).unwrap();
    let profile=PathBuf::from(std::env::var("R72_SWITCH_PROFILE").expect("synthetic profile"));
    let capture=std::env::var("R72_SWITCH_CAPTURE_DIR").ok().map(PathBuf::from);
    let mut app=app::App::new(Some(profile.clone()),false).unwrap();
    app.choose_named("Trefoil").unwrap();
    assert_eq!(app.palette,gpu::Palette::Gold);
    assert_eq!(app.point_effect,gpu::PointEffect::Comet);
    app.measure_load=false;app.editor=false;app.settings=true;app.focus=false;app.tour=None;
    let original=app.current_formula.clone();
    let revision=app.revision;
    let ctx=egui::Context::default();
    app::App::apply_style(&ctx);
    ctx.set_pixels_per_point(1.);
    let format=wgpu::TextureFormat::Rgba8Unorm;
    let cold=Instant::now();
    let mut scene=gpu::SceneGpu::new(&device,format);
    device.poll(wgpu::Maintain::Wait);
    let scene_new_ms=cold.elapsed().as_secs_f64()*1000.;
    let mut renderer=egui_wgpu::Renderer::new(&device,format,None,1);
    let (color,view,depth)=target(&device,W,H,format);
    let mut time=0.0;let mut n=0;
    let mut sample=render_frame(&device,&queue,&mut scene,&mut renderer,&view,&depth,&ctx,&mut app,&mut time,&mut n,vec![]);
    let cold_first_ms=sample.2;
    // Warm old Gold only; do not mask first-ever new-material transition.
    for _ in 0..7 {
        sample=render_frame(&device,&queue,&mut scene,&mut renderer,&view,&depth,&ctx,&mut app,&mut time,&mut n,vec![]);
    }
    assert!(sample.0.iter().all(Option::is_some),"all 17 swatches must be visible/hittable at test size");
    if let Some(ref dir)=capture {readback(&device,&queue,&color,W,H,dir.join("initial-gold.rgba"));}
    let mut rows=Vec::new();
    for pair in 0..72usize {
        // Exhaust all 9 old <-> 8 optical directed pairs exactly once.
        let old=pair%9;
        let new=9+pair/9;
        assert_eq!(app.palette,gpu::Palette::ALL[old]);
        for index in [new,(old+1)%9] {
            let from=app.palette;
            let to=gpu::Palette::ALL[index];
            let pos=sample.0[index].expect("visible swatch");
            let click=Instant::now();
            let pressed=render_frame(&device,&queue,&mut scene,&mut renderer,&view,&depth,&ctx,&mut app,&mut time,&mut n,
                vec![egui::Event::PointerMoved(pos),egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}]);
            assert_eq!(app.palette,from,"swatch must change at release, not setup");
            sample=render_frame(&device,&queue,&mut scene,&mut renderer,&view,&depth,&ctx,&mut app,&mut time,&mut n,
                vec![egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}]);
            let click_ms=click.elapsed().as_secs_f64()*1000.;
            assert_eq!(app.palette,to,"actual swatch click failed");
            assert_eq!(app.current_formula,original);
            assert_eq!(app.revision,revision);
            assert_eq!(app.point_effect,gpu::PointEffect::Comet);
            assert!(app.settings && sample.1>0);
            let persisted:serde_json::Value=serde_json::from_slice(&std::fs::read(profile.join("curves.json")).unwrap()).unwrap();
            assert_eq!(persisted["palette"].as_str(),Some(to.label()),"actual save did not persist click");
            assert_eq!(persisted["point_effect"].as_str(),Some("Comet"));
            let step=rows.len();
            rows.push(serde_json::json!({"from":from.label(),"to":to.label(),"x":pos.x,"y":pos.y,
                "press_shapes":pressed.1,"release_shapes":sample.1,"revision":app.revision,
                "persisted_palette":persisted["palette"],"persisted_effect":persisted["point_effect"],
                "click_ms":click_ms,"press_ms":pressed.2,"release_ms":sample.2,"release_submit_ms":sample.3}));
            if let Some(ref dir)=capture {
                if [0,1,71,72,143].contains(&step) { readback(&device,&queue,&color,W,H,dir.join(format!("switch-{step}.rgba"))); }
            }
        }
    }
    assert_eq!(rows.len(),144);
    assert_eq!(app.palette,gpu::Palette::Gold);
    let restarted=app::App::new(Some(profile),false).unwrap();
    assert_eq!(restarted.palette,app.palette);
    assert_eq!(restarted.point_effect,app.point_effect);
    assert_eq!(restarted.current_formula,app.current_formula);
    println!("R72_SWITCH_RAW {}",serde_json::to_string(&serde_json::json!({
        "scene_new_ms":scene_new_ms,"settings_first_frame_ms":cold_first_ms,
        "transitions":rows,"restart_palette":restarted.palette.label(),"restart_curve":restarted.current_formula.name,
        "restart_effect":restarted.point_effect.label()
    })).unwrap());
}
