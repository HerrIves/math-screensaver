from pathlib import Path
import os,subprocess,tempfile,shutil,json,statistics,re,hashlib
from PIL import Image,ImageDraw
import numpy as np
ROOT=Path.cwd();EVIDENCE=ROOT/"trajectory-evidence";EVIDENCE.mkdir(exist_ok=True)
os.environ["CARGO_TARGET_DIR"]=str(ROOT/"shared-target")
BIN=ROOT/"shared-target/release/math-saver-native"
V=("before","after")
NEW=[("Recursive Nebula",2.2,4320.),("Thomas attractor",2.5,2880.),("Three-body orbit",2.4,2880.)]
OLD=("Trefoil","Christmas tree","Lissajous","Orbit","Rose","Star knot","Wave","Sin-Cos Map","Heighway dragon","Koch snowflake")
MODES=[("orbit",[],1.),("center",["--follow"],None),("chase",["--chase"],None)]
def run(a,**kw):return subprocess.run([str(x) for x in a],check=True,text=True,**kw)
def build():run(["cargo","+1.101.0","build","--release","--locked"],cwd=RUST)
def source(v):return ROOT/v/"native/rust-prototype"
def args(exe,f,curve,flags,zoom,phase,frames=1,size="1280x720",palette="Stardust Nebula",focus=False):
 profile=f/"profile";profile.mkdir(exist_ok=True);(profile/"curves.json").write_text(json.dumps({"palette":palette,"point_effect":"Comet","speed":0.6}))
 return [exe,"--profile",profile,"--curve",curve,"--capture",f/"frame.ppm","--capture-phase",str(phase),"--capture-size",size,"--capture-frames",str(frames),"--capture-zoom",str(zoom),*(["--focus"] if focus else []),*flags]
def slug(s):return s.lower().replace(" ","-")
def native_motion(curve,z,phase,mode,flags,zoom,turn=False):
 label=slug(curve)+"-"+mode+("-turnaround" if turn else "")
 with tempfile.TemporaryDirectory() as td:
  f=Path(td);frames=121
  run(args(ROOT/"native-after",f,curve,flags,zoom,phase,frames))
  im=Image.new("RGB",(2560,3*744),(16,16,16));d=ImageDraw.Draw(im)
  # six actual frames, including near the eased finite turnaround.
  for k,index in enumerate((0,24,48,72,96,120)):
   p=Image.open(f/f"frame-{index:03}.ppm");col=k%2;row=k//2
   im.paste(p,(col*1280,row*744+24));d.text((col*1280+8,row*744+4),f"{curve} {mode} phase start={phase} t={index/60:.2f}",fill="white")
  im.save(EVIDENCE/(label+".png"))
  p=subprocess.Popen(["ffmpeg","-v","error","-y","-f","rawvideo","-pix_fmt","rgb24","-s","1280x744","-r","60","-i","-","-c:v","libx264","-pix_fmt","yuv420p","-crf","20",str(EVIDENCE/(label+".mp4"))],stdin=subprocess.PIPE)
  for index in range(frames):
   im=Image.new("RGB",(1280,744),(16,16,16));im.paste(Image.open(f/f"frame-{index:03}.ppm"),(0,24))
   ImageDraw.Draw(im).text((8,4),f"{curve} {mode} t={index/60:.2f}s",fill="white");p.stdin.write(im.tobytes())
  p.stdin.close();assert p.wait()==0
def visual():
 for curve,z,phase in NEW:
  for mode,flags,zoom in MODES:
   native_motion(curve,z,phase,mode,flags,z if zoom is None else zoom)
  native_motion(curve,z,5750.,"chase",["--chase"],z,True)
  if curve=="Recursive Nebula":native_motion(curve,z,phase,"orbit-framed",[],1.65)
  with tempfile.TemporaryDirectory() as td:
   f=Path(td);cases=[("orbit-early",[],1.,720.),("orbit-mid",[],1.,2880.),("orbit-late",[],1.,5600.),("XY",["--capture-xy"],1.,phase),("XZ",["--capture-xz"],1.,phase),("YZ",["--capture-yz"],1.,phase),("center32",["--follow"],32.,phase),("chase64",["--chase"],64.,phase)]
   sheet=Image.new("RGB",(1280,4*384),(16,16,16));d=ImageDraw.Draw(sheet)
   for i,(label,flags,zoom,q) in enumerate(cases):
    sub=f/str(i);sub.mkdir();run(args(ROOT/"native-after",sub,curve,flags,zoom,q,size="640x360"));col=i%2;row=i//2
    sheet.paste(Image.open(sub/"frame.ppm"),(col*640,row*384+24));d.text((col*640+4,row*384+4),f"{curve} {label} phase={q}",fill="white")
   sheet.save(EVIDENCE/(slug(curve)+"-journey-projections.png"))
def comparison():
 cases=[("before","Koch snowflake",1.,343.2),("before","Heighway dragon",1.,343.2),*(("after",c,1.,q) for c,z,q in NEW),("after","Recursive Nebula",1.65,4320.)]
 sheet=Image.new("RGB",(1920,2*384),(16,16,16));d=ImageDraw.Draw(sheet)
 for i,(v,curve,z,q) in enumerate(cases):
  with tempfile.TemporaryDirectory() as td:
   f=Path(td);run(args(ROOT/f"native-{v}",f,curve,[],z,q,size="640x360",palette="Gold Satin"));col=i%3;row=i//3
   sheet.paste(Image.open(f/"frame.ppm"),(col*640,row*384+24));d.text((col*640+4,row*384+4),f"{curve} {z}x",fill="white")
 sheet.save(EVIDENCE/"old-vs-new-gold-satin.png")
def parity():
 rows=[]
 for curve in OLD:
  for mode,flags,zoom in [("orbit",[],1.),("center",["--follow"],16.),("chase",["--chase"],3.7)]:
   with tempfile.TemporaryDirectory() as td:
    f=Path(td);a=[]
    for v in V:
     d=f/v;d.mkdir();run(args(ROOT/f"native-{v}",d,curve,flags,zoom,343.2,size="640x360"));a.append(hashlib.sha256((d/"frame.ppm").read_bytes()).hexdigest())
    rows.append(dict(curve=curve,mode=mode,before=a[0],after=a[1],exact=a[0]==a[1]))
 (EVIDENCE/"old-parity.json").write_text(json.dumps(rows,indent=2));assert all(r["exact"] for r in rows)
def timing_patch():
    gpu=RUST/"src/gpu.rs"
    src=gpu.read_text()
    start=src.index("fn encode_frame_timed(")
    end=src.index("struct GpuTiming",start)
    original=src[start:end]
    timed=original.replace("fn encode_frame_timed(","pub fn lab_timed_frame(",1)
    marker="    timing: Option<&GpuTiming>,\n) {"
    assert timed.count(marker)==1
    timed=timed.replace(marker,"    timer: &LabFrameTimer,\n) -> f64 {")
    old="""            timestamp_writes: timing.map(|t| wgpu::RenderPassTimestampWrites {
                query_set: &t.queries,
                beginning_of_pass_write_index: Some(0),
                end_of_pass_write_index: Some(1),
            }),"""
    assert timed.count(old)==1
    timed=timed.replace(old,"""            timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                query_set: &timer.queries,
                beginning_of_pass_write_index: Some(0),
                end_of_pass_write_index: jobs.is_empty().then_some(1),
            }),""")
    old="            timestamp_writes: None,"
    assert timed.count(old)==1
    timed=timed.replace(old,"""            timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                query_set: &timer.queries,
                beginning_of_pass_write_index: None,
                end_of_pass_write_index: Some(1),
            }),""")
    old="""    if let Some(t) = timing {
        enc.resolve_query_set(&t.queries, 0..2, &t.resolve, 0);
        enc.copy_buffer_to_buffer(&t.resolve, 0, &t.read, 0, 16);
    }"""
    assert timed.count(old)==1
    timed=timed.replace(old,"""    enc.resolve_query_set(&timer.queries, 0..2, &timer.resolved, 0);
    enc.copy_buffer_to_buffer(&timer.resolved, 0, &timer.read, 0, 16);""")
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
    (OUT/"timing-only.patch").write_text(run(["git","diff","--","native/rust-prototype/src/main.rs","native/rust-prototype/src/gpu.rs"],cwd=RUST.parent.parent,capture_output=True).stdout)


def compare_timing():
 rows=[]
 # These are different geometries, not an identical-work A/B.
 scenarios=[("before","Koch snowflake",1.,343.2),("before","Heighway dragon",3.7,343.2),*(("after",*c) for c in NEW)]
 for mode,flags,zoom in MODES:
  for repeat in range(3):
   for v,curve,z,q in scenarios[::(-1 if repeat==1 else 1)]:
    with tempfile.TemporaryDirectory() as td:
     f=Path(td);env={**os.environ,"MATHSAVER_LAB_TIMED_CAPTURE":"1"}
     r=run(["/usr/bin/time","-o",f/"stats","-f","%U %S %e %M",*args(ROOT/f"timed-{v}",f,curve,flags,z if zoom is None else zoom,q,181,"1920x1080")],env=env,capture_output=True)
     log=r.stdout+r.stderr;(EVIDENCE/f"{slug(curve)}-{mode}-{repeat}.log").write_text(log)
     m=re.search(r"LAB_SUMMARY frames=(\d+) simulated_seconds=(\S+) gpu_span_ms=(\S+) render_wall_ms=(\S+) phase=(\S+)",log);assert m and "llvmpipe" in log.lower()
     n=int(m[1]);sim,gpu,wall,phase=map(float,m.groups()[1:]);assert n==180 and sim==3
     us,ss,e,rss=map(float,(f/"stats").read_text().split())
     rows.append(dict(curve=curve,mode=mode,repeat=repeat,variant=v,zoom=z if zoom is None else zoom,gpu_ms=gpu/n,wall_ms=wall/n,cpu_s=us+ss,rss_kib=rss,phase=phase))
     (EVIDENCE/"timing-runs.json").write_text(json.dumps(rows,indent=2))
if __name__=="__main__":
 for v in V:
  RUST=source(v);build();shutil.copy2(BIN,ROOT/f"native-{v}")
 visual()
 comparison()
 parity()
 for v in V:
  RUST=source(v);OUT=EVIDENCE/v;OUT.mkdir(exist_ok=True);timing_patch();build();shutil.copy2(BIN,ROOT/f"timed-{v}")
 compare_timing()
