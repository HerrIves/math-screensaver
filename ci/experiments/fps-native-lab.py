"""Supplemental FPS experiment, not the mandatory resource gate.

Normal native renders and the Windows package use exact candidate source.
Timing uses a disclosed ephemeral patch only on the hosted Linux checkout:
timestamp scene+UI pass span, skip image readback, and measure equal simulated
seconds. This is software Vulkan work, not physical monitor or energy evidence.
"""
from pathlib import Path
import os, subprocess, tempfile, shutil, json, statistics, re
from PIL import Image, ImageDraw
import numpy as np

ROOT = Path.cwd()
RUST = ROOT / "native/rust-prototype"
OUT = ROOT / "fps-evidence"
OUT.mkdir(exist_ok=True)
BIN = RUST / "target/release/math-saver-native"
RATES = (30, 60, 100)
MODES = {
    "orbit": [],
    "center16": ["--follow", "--capture-zoom", "16"],
    "chase37": ["--chase", "--capture-zoom", "3.7"],
}

def run(args, **kw):
    return subprocess.run([str(x) for x in args], check=True, text=True, **kw)

def build():
    run(["cargo", "+1.101.0", "build", "--release", "--locked"], cwd=RUST)

def rate_args(hz):
    if hz == 100:
        return ["--experiment-fps", "display", "--capture-refresh-hz", "100"]
    return ["--experiment-fps", str(hz)]

def command(folder, filename, hz, mode, frames=1, size="1280x720", settings=False):
    args = [BIN, "--profile", folder/"profile", "--curve", "Christmas tree",
            "--garland", "--capture", folder/filename, "--capture-phase", "343.2",
            "--capture-size", size, "--capture-frames", str(frames),
            *rate_args(hz), *MODES[mode]]
    if settings:
        args += ["--capture-settings"]
    return args

def visual():
    build()
    normal_sha = run(["sha256sum", BIN], capture_output=True).stdout
    (OUT/"normal-binary-sha.txt").write_text(normal_sha)
    with tempfile.TemporaryDirectory() as td:
        tmp=Path(td)
        for hz in RATES:
            f=tmp/f"settings-{hz}"
            f.mkdir()
            run(command(f, "settings.ppm", hz, "chase37", settings=True))
            Image.open(f/"settings.ppm").save(OUT/f"settings-{hz}.png")
        stats=[]
        # Capture actual native frames at each rate; retain matched time samples
        # and a one-second 100fps side-by-side hold-sampled motion video.
        for mode in MODES:
            frames={}
            for hz in RATES:
                f=tmp/f"{mode}-{hz}"
                f.mkdir()
                run(command(f, "frame.ppm", hz, mode, hz+1))
                frames[hz]=f
                for tenth in range(11):
                    index=tenth*hz//10
                    im=Image.open(f/f"frame-{index:03}.ppm")
                    im.save(OUT/f"{mode}-{hz}-t{tenth:02}.png")
            names=[f"{mode}-{hz}-t{tenth:02}.png" for hz in RATES for tenth in range(11)]
            for tenth in range(11):
                ref=np.asarray(Image.open(OUT/f"{mode}-100-t{tenth:02}.png"),dtype=np.int16)
                for hz in (30,60):
                    other=np.asarray(Image.open(OUT/f"{mode}-{hz}-t{tenth:02}.png"),dtype=np.int16)
                    diff=np.abs(ref-other)
                    stats.append(dict(mode=mode,hz=hz,time=tenth/10,
                        changed_pixels=int(np.any(diff>0,axis=2).sum()),
                        mean_abs_rgb=float(diff.mean()), max_channel=int(diff.max())))
            if mode=="chase37":
                # Sample-and-hold native renders on a common 100Hz playback
                # timeline; this does not model actual compositor scheduling.
                p=subprocess.Popen(["ffmpeg","-v","error","-y","-f","rawvideo",
                    "-pix_fmt","rgb24","-s","1920x384","-r","100","-i","-",
                    "-c:v","libx264","-pix_fmt","yuv420p","-crf","20",
                    str(OUT/"Chase-30-60-100-offscreen-motion.mp4")],stdin=subprocess.PIPE)
                for tick in range(100):
                    sheet=Image.new("RGB",(1920,384),(18,18,18))
                    d=ImageDraw.Draw(sheet)
                    for i,hz in enumerate(RATES):
                        index=tick*hz//100
                        im=Image.open(frames[hz]/f"frame-{index:03}.ppm")
                        sheet.paste(im.resize((640,360),Image.Resampling.LANCZOS),(i*640,24))
                        d.text((i*640+8,6),f"{hz} fps native samples",fill="white")
                    p.stdin.write(sheet.tobytes())
                p.stdin.close()
                if p.wait()!=0: raise RuntimeError("video encode failed")
            for f in frames.values():
                shutil.rmtree(f)
        (OUT/"visual-differences.json").write_text(json.dumps(stats,indent=2))
    # Exercise the actual native event loop. This is only virtual X11 smoke;
    # software GPU may not sustain desired fps, and Xvfb does not prove 100Hz.
    logs=[]
    for mode, flag in [("orbit",[]),("center",["--follow"]),("chase",["--chase"]),("auto",["--auto-track"])]:
        rates=(30,60,100) if mode=="chase" else (30,)
        for hz in rates:
            with tempfile.TemporaryDirectory() as td:
                cmd=["xvfb-run","-a","timeout","20s",BIN,"--window","--seconds","4",
                     "--profile",Path(td)/"profile","--focus","--curve","Christmas tree","--garland",
                     "--experiment-fps", "display" if hz==100 else str(hz), *flag]
                r=subprocess.run([str(x) for x in cmd],text=True,capture_output=True)
                logs.append(dict(mode=mode,request="display" if hz==100 else hz,
                    exit=r.returncode,output=r.stdout+r.stderr))
    (OUT/"virtual-window-smoke.json").write_text(json.dumps(logs,indent=2))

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
            f64::from(measured)/f64::from(capture_hz), app.camera.phase);
    }
"""+marker)
    main.write_text(src)
    (OUT/"timing-only.patch").write_text(run(["git","diff","--","native/rust-prototype/src/main.rs","native/rust-prototype/src/gpu.rs"],capture_output=True).stdout)

def timing():
    timing_patch()
    build()
    (OUT/"timed-binary-sha.txt").write_text(run(["sha256sum",BIN],capture_output=True).stdout)
    records=[]
    orders=((30,60,100),(100,60,30),(60,30,100))
    for mode in MODES:
        for repeat, order in enumerate(orders):
            for hz in order:
                with tempfile.TemporaryDirectory() as td:
                    f=Path(td)
                    args=command(f,"unused.ppm",hz,mode,hz*3+1,size="1920x1080")
                    env={**os.environ,"MATHSAVER_LAB_TIMED_CAPTURE":"1"}
                    r=run(["/usr/bin/time","-o",f/"stats","-f","%U %S %e %M",*args],
                          env=env,capture_output=True)
                    log=r.stdout+r.stderr
                    (OUT/f"timing-{mode}-{hz}-{repeat}.log").write_text(log)
                    m=re.search(r"LAB_SUMMARY frames=(\d+) simulated_seconds=(\S+) gpu_span_ms=(\S+) render_wall_ms=(\S+) phase=(\S+)",log)
                    assert m and "llvmpipe" in log.lower() and "Vulkan" in log
                    count=int(m[1]);sim,gpu,wall,phase=map(float,m.groups()[1:])
                    assert count==hz*3 and sim==3.
                    us,sys,elapsed,rss=map(float,(f/"stats").read_text().split())
                    record=dict(mode=mode,hz=hz,repeat=repeat,frames=count,simulated_seconds=sim,
                        gpu_span_ms_per_sim_s=gpu/sim,render_wall_ms_per_sim_s=wall/sim,
                        full_process_cpu_s_per_sim_s=(us+sys)/sim,
                        full_process_elapsed_s_per_sim_s=elapsed/sim,rss_kib=rss,final_phase=phase)
                    print(json.dumps(record),flush=True)
                    records.append(record)
                    (OUT/"timing-runs.json").write_text(json.dumps(records,indent=2))
    summary=[]
    for mode in MODES:
        for hz in RATES:
            rows=[r for r in records if r["mode"]==mode and r["hz"]==hz]
            summary.append(dict(mode=mode,hz=hz,**{k:statistics.median(r[k] for r in rows)
                for k in ("gpu_span_ms_per_sim_s","render_wall_ms_per_sim_s","full_process_cpu_s_per_sim_s",
                          "full_process_elapsed_s_per_sim_s","rss_kib","final_phase")}))
    (OUT/"timing-summary.json").write_text(json.dumps(summary,indent=2))
    print("Final medians",json.dumps(summary),flush=True)

if __name__=="__main__":
    visual()
    timing()
