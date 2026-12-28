"""Paired exact native camera still/motion and full-render work experiment.
Timing-only patch discloses GPU timestamp instrumentation; no user hardware."""
from pathlib import Path
import os, subprocess, tempfile, shutil, json, statistics, re
from PIL import Image, ImageDraw
import numpy as np
ROOT=Path.cwd()
EVIDENCE=ROOT/"r90-evidence"
EVIDENCE.mkdir(exist_ok=True)
os.environ["CARGO_TARGET_DIR"]=str(ROOT/"shared-target")
BIN=ROOT/"shared-target/release/math-saver-native"
VARIANTS=("before","after")
CURVES={"koch":("Koch snowflake",1.),"dragon":("Heighway dragon",3.7)}
MODES=(
 ("orbit",[],1.,61),
 ("center-iso",["--follow"],None,121),
 ("center-xy",["--follow","--capture-xy"],None,31),
 ("center-xz",["--follow","--capture-xz"],None,31),
 ("center-yz",["--follow","--capture-yz"],None,31),
 ("chase",["--chase"],None,121),
 ("center-high",["--follow"],16,31),
 ("chase-high",["--chase"],16,31),
)
def run(args,**kw):
    return subprocess.run([str(x) for x in args],check=True,text=True,**kw)
def build():
    run(["cargo","+1.101.0","build","--release","--locked"],cwd=RUST)
def capture(exe,folder,curve,flags,zoom,frames,start,size):
    return [exe,"--profile",folder/"profile","--curve",curve,
            "--garland","--capture",folder/"frame.ppm","--capture-phase",str(start),
            "--capture-size",size,"--capture-frames",str(frames),
            "--capture-zoom",str(zoom),*flags]
def source(var):
    return ROOT/var/"native/rust-prototype"
def visual():
    for slug,(curve,default_zoom) in CURVES.items():
        modes=list(MODES)
        # Native examples of each automatic perspective switch on both curves.
        modes += [("auto-orbit",["--auto-track"],1.,321),
                  ("auto-center",["--follow","--auto-track"],default_zoom,321),
                  ("auto-chase",["--chase","--auto-track"],default_zoom,321)]
        for label,flags,zoom,frames in modes:
            z=zoom if zoom is not None else default_zoom
            size="640x360" if label.startswith("auto-") else "1280x720"
            start=719 if not label.startswith("auto-") else 340
            with tempfile.TemporaryDirectory() as td:
                folder=Path(td)
                for var in VARIANTS:
                    sub=folder/var
                    sub.mkdir()
                    run(capture(ROOT/f"native-{var}",sub,curve,flags,z,frames,start,size))
                times=[0,frames//2,frames-1] if not label.startswith("auto-") else [285,300,320]
                width,height=map(int,size.split("x"))
                sheet=Image.new("RGB",(2*width,3*(height+24)),(18,18,18))
                d=ImageDraw.Draw(sheet)
                diffs=[]
                for row,index in enumerate(times):
                    a,b=[Image.open(folder/v/f"frame-{index:03}.ppm") for v in VARIANTS]
                    for i,(v,img) in enumerate(zip(VARIANTS,(a,b))):
                        d.text((i*width+6,row*(height+24)+6),f"{curve} | {label} | {v} | t={index/60:.2f}s",fill="white")
                        sheet.paste(img,(i*width,row*(height+24)+24))
                    x,y=np.asarray(a,dtype=np.int16),np.asarray(b,dtype=np.int16)
                    diff=np.abs(x-y)
                    diffs.append(dict(frame=index,changed_pixels=int(np.any(diff>0,axis=2).sum()),mean_abs_rgb=float(diff.mean())))
                sheet.save(EVIDENCE/f"{slug}-{label}.png")
                (EVIDENCE/f"{slug}-{label}-differences.json").write_text(json.dumps(diffs,indent=2))
                if label in ("orbit","center-iso","chase") or label.startswith("auto-"):
                    # Display actual original rendered frames, side by side, 60fps.
                    p=subprocess.Popen(["ffmpeg","-v","error","-y","-f","rawvideo","-pix_fmt","rgb24","-s","1280x384","-r","60","-i","-","-c:v","libx264","-pix_fmt","yuv420p","-crf","20",str(EVIDENCE/f"{slug}-{label}-motion.mp4")],stdin=subprocess.PIPE)
                    for index in range(frames):
                        im=Image.new("RGB",(1280,384),(18,18,18))
                        d=ImageDraw.Draw(im)
                        for i,var in enumerate(VARIANTS):
                            frame=Image.open(folder/var/f"frame-{index:03}.ppm")
                            im.paste(frame.resize((640,360),Image.Resampling.LANCZOS),(i*640,24))
                            d.text((i*640+8,6),f"{curve} | {label} | {var} | {index/60:.2f}s",fill="white")
                        p.stdin.write(im.tobytes())
                    p.stdin.close()
                    if p.wait()!=0: raise RuntimeError("video encode failed")
        print("Finished native views:",slug,flush=True)
def timing_patch():
    gpu=RUST/"src/gpu.rs"
    src=gpu.read_text()
    start=src.index("pub fn encode_frame(")
    end=src.index("pub struct Renderer",start)
    original=src[start:end]
    timed=original.replace("pub fn encode_frame(","pub fn lab_timed_frame(",1)
    marker="    dimensions: [u32; 2],\n) {"
    assert timed.count(marker)==1
    timed=timed.replace(marker,"    dimensions: [u32; 2],\n    timer: &LabFrameTimer,\n) -> f64 {")
    old="            timestamp_writes: None,"
    assert timed.count(old)==2
    timed=timed.replace(old,"""            timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                query_set: &timer.queries,
                beginning_of_pass_write_index: Some(0),
                end_of_pass_write_index: jobs.is_empty().then_some(1),
            }),""",1)
    timed=timed.replace(old,"""            timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                query_set: &timer.queries,
                beginning_of_pass_write_index: None,
                end_of_pass_write_index: Some(1),
            }),""",1)
    submit="    queue.submit(commands.into_iter().chain(Some(enc.finish())));"
    assert timed.count(submit)==1
    timed=timed.replace(submit,"""    enc.resolve_query_set(&timer.queries, 0..2, &timer.resolved, 0);
    enc.copy_buffer_to_buffer(&timer.resolved, 0, &timer.read, 0, 16);
"""+submit)
    tail="""    for id in &output.textures_delta.free {
        ui.free_texture(id);
    }
}
"""
    assert timed.endswith(tail)
    timed=timed[:-len(tail)]+"""    for id in &output.textures_delta.free {
        ui.free_texture(id);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    timer.read.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().unwrap().unwrap();
    let mapped = timer.read.slice(..).get_mapped_range();
    let a = u64::from_ne_bytes(mapped[0..8].try_into().unwrap());
    let b = u64::from_ne_bytes(mapped[8..16].try_into().unwrap());
    drop(mapped);
    timer.read.unmap();
    let ms = b.checked_sub(a).expect("invalid GPU span") as f64
        * f64::from(queue.get_timestamp_period()) / 1e6;
    assert!(ms.is_finite() && ms > 0.);
    ms
}
"""
    timer="""pub struct LabFrameTimer {
    queries: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    read: wgpu::Buffer,
}
impl LabFrameTimer {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: None, ty: wgpu::QueryType::Timestamp, count: 2,
            }),
            resolved: device.create_buffer(&wgpu::BufferDescriptor {
                label: None, size: 16,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            read: device.create_buffer(&wgpu::BufferDescriptor {
                label: None, size: 16,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }
}
"""
    gpu.write_text(src[:end]+timer+timed+src[end:])
    main=RUST/"src/main.rs"
    src=main.read_text()
    marker="    let (device, queue) = pollster::block_on(gpu::request_device(&adapter))?;"
    assert src.count(marker)==1
    src=src.replace(marker,"""    let timed_only = std::env::var_os("MATHSAVER_LAB_TIMED_CAPTURE").is_some();
    let (device, queue) = if timed_only {
        assert!(adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY));
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("Lab timestamp device"),
            required_features: wgpu::Features::TIMESTAMP_QUERY,
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        }, None))?
    } else {
        pollster::block_on(gpu::request_device(&adapter))?
    };""")
    marker="    for frame_index in 0..frames {"
    assert src.count(marker)==1
    src=src.replace(marker,"""    let timer = timed_only.then(|| gpu::LabFrameTimer::new(&device));
    if timed_only { device.poll(wgpu::Maintain::Wait); }
    let mut gpu_span_ms = 0.;
    let mut render_wall_ms = 0.;
    let mut measured = 0u32;
    for frame_index in 0..frames {
        let began = Instant::now();
        let mut frame_gpu = None;""")
    loop=src.index("    for frame_index in 0..frames {")
    call_start=src.index("            gpu::encode_frame(",loop)
    call_end=src.index("            );",call_start)+len("            );")
    call=src[call_start:call_end]
    timed_call=call.replace("gpu::encode_frame(","gpu::lab_timed_frame(").replace("                [w, h],","                [w, h],\n                timer,").replace("            );","            ));")
    timed_call=timed_call.replace("            gpu::lab_timed_frame(","            frame_gpu = Some(gpu::lab_timed_frame(")
    src=src[:call_start]+"""            if let Some(timer) = timer.as_ref() {
"""+timed_call+"""
            } else {
"""+call+"""
            }"""+src[call_end:]
    marker="        let bytes_per_row = w * 4;"
    assert src.count(marker)==1
    src=src.replace(marker,"""        if timed_only {
            if let Some(ms) = frame_gpu {
                let wall = began.elapsed().as_secs_f64()*1000.;
                gpu_span_ms += ms;
                render_wall_ms += wall;
                measured += 1;
                eprintln!("LAB_FRAME n={measured} gpu_ms={ms} render_wall_ms={wall}");
            }
            continue;
        }
"""+marker)
    marker="    Ok(())\n}\n\nfn next_orbit_deadline"
    assert src.count(marker)==1
    src=src.replace(marker,"""    if timed_only {
        assert_eq!(measured, frames - 1);
        eprintln!("LAB_SUMMARY frames={measured} simulated_seconds={} gpu_span_ms={gpu_span_ms} render_wall_ms={render_wall_ms} phase={}",
            f64::from(measured)/60., app.camera.phase);
    }
"""+marker)
    main.write_text(src)
    (OUT/"timing-only.patch").write_text(run(["git","diff","--","native/rust-prototype/src/main.rs","native/rust-prototype/src/gpu.rs"],cwd=RUST.parent.parent,capture_output=True).stdout)

def compare_timing():
    runs=[]
    for slug,(curve,zoom) in CURVES.items():
        for label,flags in [("center",["--follow"]),("chase",["--chase"])]:
            for repeat,order in enumerate((("before","after"),("after","before"),("before","after"))):
                for v in order:
                    with tempfile.TemporaryDirectory() as td:
                        f=Path(td)
                        args=capture(ROOT/f"timed-{v}",f,curve,flags,zoom,181,719,"1920x1080")
                        env={**os.environ,"MATHSAVER_LAB_TIMED_CAPTURE":"1"}
                        r=run(["/usr/bin/time","-o",f/"stats","-f","%U %S %e %M",*args],env=env,capture_output=True)
                        log=r.stdout+r.stderr
                        (EVIDENCE/f"timing-{slug}-{label}-{repeat}-{v}.log").write_text(log)
                        m=re.search(r"LAB_SUMMARY frames=(\d+) simulated_seconds=(\S+) gpu_span_ms=(\S+) render_wall_ms=(\S+) phase=(\S+)",log)
                        assert m and "llvmpipe" in log.lower() and "Vulkan" in log
                        count=int(m[1]);sim,gpu,wall,phase=map(float,m.groups()[1:])
                        assert count==180 and sim==3.
                        us,sys,e,rss=map(float,(f/"stats").read_text().split())
                        record=dict(curve=slug,mode=label,repeat=repeat,variant=v,frames=count,
                            gpu_ms_per_frame=gpu/count,render_wall_ms_per_frame=wall/count,
                            process_cpu_s=us+sys,process_elapsed_s=e,rss_kib=rss,final_phase=phase)
                        print(json.dumps(record),flush=True)
                        runs.append(record)
                        (EVIDENCE/"timing-runs.json").write_text(json.dumps(runs,indent=2))
    summary=[]
    for slug in CURVES:
        for mode in ("center","chase"):
            for v in VARIANTS:
                rows=[r for r in runs if r["curve"]==slug and r["mode"]==mode and r["variant"]==v]
                summary.append(dict(curve=slug,mode=mode,variant=v,**{k:statistics.median(r[k] for r in rows) for k in ("gpu_ms_per_frame","render_wall_ms_per_frame","process_cpu_s","process_elapsed_s","rss_kib","final_phase")}))
    (EVIDENCE/"timing-summary.json").write_text(json.dumps(summary,indent=2))
if __name__=="__main__":
    for var in VARIANTS:
        RUST=source(var)
        build()
        shutil.copy2(BIN,ROOT/f"native-{var}")
        (EVIDENCE/f"{var}-native-sha.txt").write_text(run(["sha256sum",ROOT/f"native-{var}"],capture_output=True).stdout)
        if var=="after":
            env={**os.environ,"MATHSAVER_FRACTAL_CAMERA_PROBE":str(EVIDENCE/"camera-probe.csv")}
            run(["cargo","+1.101.0","test","--release","--locked","camera::tests::emit_fractal_camera_probe_when_requested","--","--exact","--nocapture"],cwd=RUST,env=env)
    visual()
    for var in VARIANTS:
        RUST=source(var)
        OUT=EVIDENCE/var
        OUT.mkdir(exist_ok=True)
        timing_patch()
        build()
        shutil.copy2(BIN,ROOT/f"timed-{var}")
        (OUT/"timed-sha.txt").write_text(run(["sha256sum",ROOT/f"timed-{var}"],capture_output=True).stdout)
    compare_timing()
