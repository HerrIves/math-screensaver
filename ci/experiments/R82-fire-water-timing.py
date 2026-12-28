"""One predeclared paired test, lab-only instrumentation; no product settings."""
import hashlib,json,math,os,re,statistics,subprocess
from pathlib import Path
ROOT=Path.cwd()
OUT=ROOT/"element-timing";OUT.mkdir()
APP=ROOT/"candidate/native/rust-prototype"
ENV=os.environ.copy()
icds=list(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"));assert len(icds)==1
ENV.update(WGPU_BACKEND="vulkan",VK_DRIVER_FILES=str(icds[0]),VK_ICD_FILENAMES=str(icds[0]),CARGO_TARGET_DIR=str(ROOT/"target"))
os.sched_setaffinity(0,set(sorted(os.sched_getaffinity(0))[:2]))
H=lambda b:hashlib.sha256(b).hexdigest()
report={"scope":"software Vulkan llvmpipe; one 4K Center32 native offscreen scene with native UI; readback and PNG-independent PPM file IO included in process time, not energy","head":subprocess.check_output(["git","rev-parse","HEAD"],cwd=APP,text=True).strip(),"case":{"curve":"Christmas tree","phase":348,"zoom":32,"size":"3840x2160","follow":"Center","speed":0.6,"effect":"Comet","palettes":["Gold","Teal","Fire Ember","Fire Molten","Water Caustic","Water Current"]},"AA":{},"AB":{}}
def save(): (OUT/"receipt.json").write_text(json.dumps(report,indent=2))
def build(name):
 with (OUT/(name+"-build.log")).open("w") as log:
  subprocess.run(["cargo","+1.101.0","build","--release","--locked","--bin","math-saver-native"],cwd=APP,env=ENV,stdout=log,stderr=subprocess.STDOUT,check=True)
 exe=ROOT/"target/release/math-saver-native"
 report[name+"_binary_sha256"]=H(exe.read_bytes());save();return exe
def run(exe,name,palette,timing):
 folder=OUT/name;folder.mkdir(parents=True)
 profile=folder/"profile";profile.mkdir()
 cfg=profile/"curves.json";cfg.write_text(json.dumps({"curves":[],"palette":palette,"point_effect":"Comet","speed":0.6}));(profile/"tour-seen").write_bytes(b"")
 before=cfg.read_bytes();path=folder/"frame.ppm"
 args=[str(exe),"--profile",str(profile),"--capture",str(path),"--curve","Christmas tree","--capture-size","3840x2160","--capture-zoom","32","--capture-phase","348","--capture-frames","1","--follow"]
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
  assert sample["image_sha256"]==report["unmodified_reference"][palette]["image_sha256"],"instrumentation changed pixels"
  path.unlink()
 return sample
exe=build("unmodified")
report["unmodified_reference"]={p:run(exe,"reference/"+p,p,False) for p in ["Gold","Teal","Fire Ember","Fire Molten","Water Caustic","Water Current"]};save()
gpu=APP/"src/gpu.rs";old=gpu.read_text()
a=old.index("pub async fn request_device(");b=old.index("pub struct Renderer",a)
part=old[a:b]
def rep(x,y,n=1):
 global part
 assert part.count(x)>=n,x
 part=part.replace(x,y,n)
rep("required_features: wgpu::Features::empty(),","required_features: wgpu::Features::TIMESTAMP_QUERY,")
rep("    let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);",'''    let q = device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 4 });
    let qb = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 32, usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let qr = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 32, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);''')
rep("timestamp_writes: None,","timestamp_writes: Some(wgpu::RenderPassTimestampWrites { query_set: &q, beginning_of_pass_write_index: Some(0), end_of_pass_write_index: Some(1) }),")
rep("timestamp_writes: None,","timestamp_writes: Some(wgpu::RenderPassTimestampWrites { query_set: &q, beginning_of_pass_write_index: Some(2), end_of_pass_write_index: Some(3) }),")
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
new=old[:a]+part+old[b:];report["instrumented_gpu_rs_sha256"]=H(new.encode());save()
try:
 gpu.write_text(new)
 exe=build("instrumented")
 families={"Gold":["Fire Ember","Fire Molten"],"Teal":["Water Caustic","Water Current"]}
 for base,variants in families.items():
  report["AA"][base]=[]
  for i in range(3):
   order="ABBA" if i%2==0 else "BAAB";block=[]
   for j,label in enumerate(order):
    m=run(exe,f"AA/{base}/{i}/{j}",base,True);m["label"]=label;block.append(m)
   report["AA"][base].append(block);save()
  for variant in variants:
   report["AB"][variant]=[]
   for i in range(5):
    order="ABBA" if i%2==0 else "BAAB";block=[]
    for j,label in enumerate(order):
     m=run(exe,f"AB/{variant}/{i}/{j}",base if label=="A" else variant,True);m["label"]=label;block.append(m)
    report["AB"][variant].append(block);save()
finally:gpu.write_text(old)
def median(x):return statistics.median(x)
def ratio(block,k):
 a=[v[k] for v in block if v["label"]=="A"];b=[v[k] for v in block if v["label"]=="B"]
 return median(b)/median(a),min(b)>max(a)
summary={}
for base,variants in families.items():
 for variant in variants:
  metrics={}
  for k in ["scene_ms","complete_gpu_ms","process_cpu_seconds","rss_kib","wall_seconds"]:
   aa=[ratio(b,k)[0] for b in report["AA"][base]];ab=[ratio(b,k) for b in report["AB"][variant]]
   def pooled(rows):
    a=[v[k] for b in rows for v in b if v["label"]=="A"];b=[v[k] for b in rows for v in b if v["label"]=="B"];return median(a),median(b)
   ra,rb=pooled(report["AA"][base]);a,b=pooled(report["AB"][variant])
   envelope=max([abs(math.log(x)) for x in aa]+[abs(math.log(rb/ra))])
   delta=math.log(b/a)
   up=sum(x>1 for x,d in ab);dis=sum(d for x,d in ab);beyond=sum(math.log(x)>envelope for x,d in ab)
   metrics[k]={"base":a,"candidate":b,"percent":100*(b/a-1),"aa_resolution_percent":100*math.expm1(envelope),"pair_deltas_percent":[100*(x-1) for x,d in ab],"upward":up,"disjoint":dis,"beyond":beyond,"confirmed_increase":delta>envelope and up>=4 and dis>=3 and beyond>=3}
  summary[variant]={"baseline":base,"metrics":metrics}
report["summary"]=summary;save();print(json.dumps(summary,indent=2))
