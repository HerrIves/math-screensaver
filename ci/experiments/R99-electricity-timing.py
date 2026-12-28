"""One predeclared paired test, lab-only instrumentation; no product settings."""
import hashlib,json,math,os,re,statistics,subprocess
from pathlib import Path
ROOT=Path.cwd()
OUT=ROOT/"electricity-timing";OUT.mkdir()
APP=ROOT/"candidate/native/rust-prototype"
BIN=ROOT/"binaries";BIN.mkdir()
import shutil
ENV=os.environ.copy()
icds=list(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"));assert len(icds)==1
ENV.update(WGPU_BACKEND="vulkan",VK_DRIVER_FILES=str(icds[0]),VK_ICD_FILENAMES=str(icds[0]),CARGO_TARGET_DIR=str(ROOT/"target"))
os.sched_setaffinity(0,set(sorted(os.sched_getaffinity(0))[:2]))
H=lambda b:hashlib.sha256(b).hexdigest()
report={"scope":"software Vulkan llvmpipe; one 4K Chase16 native offscreen scene with native UI; readback and PNG-independent PPM file IO included in process time, not energy","head":subprocess.check_output(["git","rev-parse","HEAD"],cwd=APP,text=True).strip(),"case":{"curve":"Trefoil","phase":320,"zoom":16,"size":"3840x2160","follow":"Chase","speed":0.6,"effect":"Comet","palettes":["Neon Arc","Electric Lightning","Electric Corona"]},"AA":{},"AB":{}}
def save(): (OUT/"receipt.json").write_text(json.dumps(report,indent=2))
def build(name):
 with (OUT/(name+"-build.log")).open("w") as log:
  subprocess.run(["cargo","+1.101.0","build","--release","--locked","--bin","math-saver-native"],cwd=APP,env=ENV,stdout=log,stderr=subprocess.STDOUT,check=True)
 exe=BIN/name;shutil.copyfile(ROOT/"target/release/math-saver-native",exe);exe.chmod(0o755)
 report[name+"_binary_sha256"]=H(exe.read_bytes());save();return exe
def run(exe,name,palette,timing,key):
 global APP
 APP=ROOT/key/"native/rust-prototype"
 folder=OUT/name;folder.mkdir(parents=True)
 profile=folder/"profile";profile.mkdir()
 cfg=profile/"curves.json";cfg.write_text(json.dumps({"curves":[],"palette":palette,"point_effect":"Comet","speed":0.6}));(profile/"tour-seen").write_bytes(b"")
 before=cfg.read_bytes();path=folder/"frame.ppm"
 args=[str(exe),"--profile",str(profile),"--capture",str(path),"--curve","Trefoil","--capture-size","3840x2160","--capture-zoom","16","--capture-phase","320","--capture-frames","1","--chase"]
 result=subprocess.run(["/usr/bin/time","-o",str(folder/"time.txt"),"-f","%U %S %M %e",*args],cwd=APP,env=ENV,text=True,capture_output=True,timeout=300)
 log=result.stdout+result.stderr;(folder/"capture.log").write_text(log)
 assert result.returncode==0,(name,log[-2000:]);assert "llvmpipe" in log.lower() and "Vulkan" in log
 assert cfg.read_bytes()==before
 data=path.read_bytes(); assert data.startswith(b"P6\n3840 2160\n255\n")
 u,s,rss,wall=map(float,(folder/"time.txt").read_text().split())
 sample={"palette":palette,"image_sha256":H(data),"process_cpu_seconds":u+s,"rss_kib":rss,"wall_seconds":wall}
 if timing:
  rows=[tuple(map(float,x)) for x in re.findall(r"YELLOW_TIMING scene=([0-9.]+)ms total=([0-9.]+)ms",log)]
  assert len(rows)==4 and all(s>0 and t>=s for s,t in rows),rows
  sample["timestamps"]=rows;sample["scene_ms"]=statistics.median(r[0] for r in rows[-3:]);sample["complete_gpu_ms"]=statistics.median(r[1] for r in rows[-3:])
  assert sample["image_sha256"]==report["unmodified_reference"][key+"/"+palette]["image_sha256"],"instrumentation changed pixels"
  path.unlink()
 return sample
report["base_head"]=subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT/"base",text=True).strip()
assert report["base_head"]=="987dbb600deeab0678742b7a4384c248094b0c1e"
report["unmodified_reference"]={}
for key in ["base","candidate"]:
 APP=ROOT/key/"native/rust-prototype"
 exe=build(key+"-unmodified")
 for p in (["Neon Arc"] if key=="base" else ["Electric Lightning","Electric Corona"]):
  report["unmodified_reference"][key+"/"+p]=run(exe,"reference/"+key+"/"+p,p,False,key)
 save()
def instrument(key):
 global APP
 APP=ROOT/key/"native/rust-prototype"
 gpu=APP/"src/gpu.rs";old=gpu.read_text()
 a=old.index("pub async fn request_device(");b=old.index("pub struct Renderer",a)
 part=old[a:b]
 def rep(x,y,n=1):
  nonlocal part
  assert part.count(x)>=n,x
  part=part.replace(x,y,n)
 rep("request_device_features(adapter, wgpu::Features::empty()).await","request_device_features(adapter, wgpu::Features::TIMESTAMP_QUERY).await")
 rep("    let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);",'''    let q = device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 4 });
     let qb = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 32, usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
     let qr = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 32, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
     let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);''')
 rep("""timestamp_writes: timing.map(|t| wgpu::RenderPassTimestampWrites {
                query_set: &t.queries,
                beginning_of_pass_write_index: Some(0),
                end_of_pass_write_index: Some(1),
            }),""","timestamp_writes: Some(wgpu::RenderPassTimestampWrites { query_set: &q, beginning_of_pass_write_index: Some(0), end_of_pass_write_index: Some(1) }),")
 rep("timestamp_writes: None,","timestamp_writes: Some(wgpu::RenderPassTimestampWrites { query_set: &q, beginning_of_pass_write_index: Some(2), end_of_pass_write_index: Some(3) }),")
 rep("""    if let Some(t) = timing {
        enc.resolve_query_set(&t.queries, 0..2, &t.resolve, 0);
        enc.copy_buffer_to_buffer(&t.resolve, 0, &t.read, 0, 16);
    }""","")
 rep("    queue.submit(commands.into_iter().chain(Some(enc.finish())));",'''    let count = if jobs.is_empty() { 2 } else { 4 };
     enc.resolve_query_set(&q, 0..count, &qb, 0);
     enc.copy_buffer_to_buffer(&qb, 0, &qr, 0, u64::from(count)*8);
     queue.submit(commands.into_iter().chain(Some(enc.finish())));
     let (tx, rx) = std::sync::mpsc::channel();
     qr.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
     device.poll(wgpu::Maintain::Wait);
     rx.recv().unwrap().unwrap();
     let mapped = qr.slice(..).get_mapped_range();
     let vals: Vec<u64> = mapped.chunks_exact(8).map(|p| u64::from_ne_bytes(p.try_into().unwrap())).collect();
     let period = f64::from(queue.get_timestamp_period())/1e6;
     let scene_ms = vals[1].saturating_sub(vals[0]) as f64 * period;
     let total_ms = vals[(count-1) as usize].saturating_sub(vals[0]) as f64 * period;
     eprintln!("YELLOW_TIMING scene={scene_ms:.6}ms total={total_ms:.6}ms");
     drop(mapped); qr.unmap();''')
 new=old[:a]+part+old[b:];report[key+"_instrumented_gpu_rs_sha256"]=H(new.encode());save()
 try:
  gpu.write_text(new)
  return build(key+"-instrumented")
 finally:gpu.write_text(old)
exes={key:instrument(key) for key in ["base","candidate"]}
for palette in ["Electric Lightning","Electric Corona"]:
 for typ,n in [("AA",3),("AB",5)]:
  report[typ][palette]=[]
  for i in range(n):
   order="ABBA" if i%2==0 else "BAAB";block=[]
   for j,label in enumerate(order):
    key="base" if label=="A" or typ=="AA" else "candidate"
    m=run(exes[key],f"{typ}/{palette}/{i}/{j}",("Neon Arc" if key=="base" else palette),True,key);m["label"]=label;block.append(m)
   report[typ][palette].append(block);save()
def median(x):return statistics.median(x)
def ratio(block,k):
 a=[v[k] for v in block if v["label"]=="A"];b=[v[k] for v in block if v["label"]=="B"]
 return median(b)/median(a),min(b)>max(a)
summary={}
for palette in ["Electric Lightning","Electric Corona"]:
 metrics={}
 for k in ["scene_ms","complete_gpu_ms","process_cpu_seconds","rss_kib","wall_seconds"]:
  aa=[ratio(b,k)[0] for b in report["AA"][palette]];ab=[ratio(b,k) for b in report["AB"][palette]]
  def pooled(rows):
   a=[v[k] for b in rows for v in b if v["label"]=="A"];b=[v[k] for b in rows for v in b if v["label"]=="B"];return median(a),median(b)
  ra,rb=pooled(report["AA"][palette]);a,b=pooled(report["AB"][palette])
  envelope=max([abs(math.log(x)) for x in aa]+[abs(math.log(rb/ra))])
  delta=math.log(b/a)
  up=sum(x>1 for x,d in ab);dis=sum(d for x,d in ab);beyond=sum(math.log(x)>envelope for x,d in ab)
  metrics[k]={"base":a,"candidate":b,"percent":100*(b/a-1),"aa_resolution_percent":100*math.expm1(envelope),"pair_deltas_percent":[100*(x-1) for x,d in ab],"upward":up,"disjoint":dis,"beyond":beyond,"confirmed_increase":delta>envelope and up>=4 and dis>=3 and beyond>=3}
 summary[palette]=metrics
report["summary"]=summary;save();print(json.dumps(summary,indent=2))
