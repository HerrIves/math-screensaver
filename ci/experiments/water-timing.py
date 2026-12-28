from pathlib import Path
import os,subprocess,tempfile,shutil,json,statistics,re,hashlib
from PIL import Image,ImageDraw
import numpy as np
ROOT=Path.cwd();EVIDENCE=ROOT/"water-evidence";EVIDENCE.mkdir(exist_ok=True)
os.environ["CARGO_TARGET_DIR"]=str(ROOT/"shared-target")
BIN=ROOT/"shared-target/release/math-saver-native"
V=("before","after")
WATER=("Water Caustic","Water Current")
OLD=("Gold","Teal","Blue","Violet","Pink","Garland","Neon","Silver","Stardust","Neon Tube","Neon Arc","Gold Satin","Gold Mirror","Silver Mercury","Silver Chrome","Stardust Nebula","Stardust Trail","Yellow Arrow","Fire Ember","Fire Molten","Wind Zephyr","Wind Sirocco")
MODES=[("orbit",[],1.),("orbit-near",[],3.7),("chase",["--chase"],3.7),("chase-high",["--chase"],16.)]
def run(a,**kw):return subprocess.run([str(x) for x in a],check=True,text=True,**kw)
def build():run(["cargo","+1.101.0","build","--release","--locked"],cwd=RUST)
def source(v):return ROOT/v/"native/rust-prototype"
def args(exe,f,palette,flags,zoom,frames=1,size="1280x720",effect="Comet",curve="Trefoil"):
 profile=f/"profile";profile.mkdir(exist_ok=True);(profile/"curves.json").write_text(json.dumps({"palette":palette,"point_effect":effect}))
 return [exe,"--profile",profile,"--curve",curve,"--capture",f/"frame.ppm","--capture-phase","343.2","--capture-size",size,"--capture-frames",str(frames),"--capture-zoom",str(zoom),"--focus",*flags]
def visual():
 for palette in WATER:
  for mode,flags,zoom in MODES:
   with tempfile.TemporaryDirectory() as td:
    f=Path(td);frames=61
    for v in V:
     d=f/v;d.mkdir();run(args(ROOT/f"native-{v}",d,palette,flags,zoom,frames))
    out=Image.new("RGB",(2560,3*744),(16,16,16));draw=ImageDraw.Draw(out)
    for row,i in enumerate((0,30,60)):
     for col,v in enumerate(V):
      im=Image.open(f/v/f"frame-{i:03}.ppm");draw.text((col*1280+8,row*744+4),f"{palette} {mode} {v} t={i/60:.1f}",fill="white");out.paste(im,(col*1280,row*744+24))
    slug=palette.lower().replace(" ","-")+"-"+mode
    out.save(EVIDENCE/(slug+".png"))
    if mode in ("orbit","chase"):
     p=subprocess.Popen(["ffmpeg","-v","error","-y","-f","rawvideo","-pix_fmt","rgb24","-s","1280x384","-r","60","-i","-","-c:v","libx264","-pix_fmt","yuv420p","-crf","20",str(EVIDENCE/(slug+".mp4"))],stdin=subprocess.PIPE)
     for i in range(frames):
      im=Image.new("RGB",(1280,384),(16,16,16));d=ImageDraw.Draw(im)
      for col,v in enumerate(V):
       frame=Image.open(f/v/f"frame-{i:03}.ppm");im.paste(frame.resize((640,360),Image.Resampling.LANCZOS),(col*640,24));d.text((col*640+8,4),v,fill="white")
      p.stdin.write(im.tobytes())
     p.stdin.close();assert p.wait()==0
def parity():
 rows=[]
 for palette in OLD:
  for effect in ("Comet","Star","Christmas Star"):
   with tempfile.TemporaryDirectory() as td:
    f=Path(td);a=[]
    for v in V:
     d=f/v;d.mkdir();run(args(ROOT/f"native-{v}",d,palette,[],1.,size="640x360",effect=effect));a.append(hashlib.sha256((d/"frame.ppm").read_bytes()).hexdigest())
    rows.append(dict(palette=palette,effect=effect,before=a[0],after=a[1],exact=a[0]==a[1]))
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
 for palette in WATER:
  for mode,flags,zoom in [MODES[0],MODES[2]]:
   for rep,order in enumerate((("before","after"),("after","before"),("before","after"))):
    for v in order:
     with tempfile.TemporaryDirectory() as td:
      f=Path(td);env={**os.environ,"MATHSAVER_LAB_TIMED_CAPTURE":"1"}
      r=run(["/usr/bin/time","-o",f/"stats","-f","%U %S %e %M",*args(ROOT/f"timed-{v}",f,palette,flags,zoom,181,"1920x1080")],env=env,capture_output=True)
      log=r.stdout+r.stderr;(EVIDENCE/f"{palette}-{mode}-{rep}-{v}.log").write_text(log)
      m=re.search(r"LAB_SUMMARY frames=(\d+) simulated_seconds=(\S+) gpu_span_ms=(\S+) render_wall_ms=(\S+) phase=(\S+)",log);assert m and "llvmpipe" in log.lower()
      n=int(m[1]);sim,gpu,wall,phase=map(float,m.groups()[1:]);assert n==180 and sim==3
      us,ss,e,rss=map(float,(f/"stats").read_text().split())
      rows.append(dict(palette=palette,mode=mode,repeat=rep,variant=v,gpu_ms=gpu/n,wall_ms=wall/n,cpu_s=us+ss,rss_kib=rss,phase=phase))
      (EVIDENCE/"timing-runs.json").write_text(json.dumps(rows,indent=2))
def extreme():
 cases=[(c,[],1.) for c in ("Christmas tree","Lissajous","Orbit","Rose","Star knot","Wave","Heighway dragon","Koch snowflake","Sin-Cos Map")]
 cases += [("Trefoil",f,z) for f in (["--follow"],["--chase"]) for z in (32.,64.)]
 cases += [("Trefoil",["--capture-"+v],1.) for v in ("xy","xz","yz")]
 for palette in WATER:
  for i,(curve,flags,z) in enumerate(cases):
   with tempfile.TemporaryDirectory() as td:
    f=Path(td);sheet=Image.new("RGB",(1280,384),(16,16,16));draw=ImageDraw.Draw(sheet)
    for col,v in enumerate(V):
     d=f/v;d.mkdir();run(args(ROOT/f"native-{v}",d,palette,flags,z,size="640x360",curve=curve))
     im=Image.open(d/"frame.ppm");sheet.paste(im,(col*640,24));draw.text((col*640+4,4),f"{palette} {curve} {z} {flags} {v}",fill="white")
    sheet.save(EVIDENCE/f"{palette.replace(' ','-')}-{i:02}.png")
if __name__=="__main__":
 for v in V:
  RUST=source(v);build();shutil.copy2(BIN,ROOT/f"native-{v}")
 extreme()
 for v in V:
  RUST=source(v);OUT=EVIDENCE/v;OUT.mkdir(exist_ok=True);timing_patch();build();shutil.copy2(BIN,ROOT/f"timed-{v}")
 compare_timing()
