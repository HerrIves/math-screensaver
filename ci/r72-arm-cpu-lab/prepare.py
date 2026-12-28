"""Transplant exact registered CPU trace into each reviewed scratch checkout.
Only adapters differ for the reviewed inline return API. No new runtime deps.
"""
import argparse,hashlib
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('source',type=Path);p.add_argument('adapter',choices=['vec','inline']);p.add_argument('mode',choices=['timed','alloc']);a=p.parse_args();d=Path(__file__).parent
src=a.source/'native/rust-prototype/src';gpu=src/'gpu.rs';original=gpu.read_text();h=(d/'append-harness-original.rs').read_text();assert hashlib.sha256(h.encode()).hexdigest()=='e01117b370f338e3c19156e21f5fb41e6cd678a63efde5b0eac707e566c0e701'
# No fixture changes: only wrap update adapter, raw upload dump and optional allocation receipt.
h=h.replace('    noop: Vec<f64>,','    noop: Vec<f64>,\n    alloc: BTreeMap<&\'static str, Vec<[u64; 4]>>,')
h=h.replace('s: &mut Samples) {','s: &mut Samples, output: &mut Option<std::fs::File>) {')
start=h.index('    let start = std::time::Instant::now();');end=h.index('    c.calls += 1;',start)
if a.adapter=='vec':
 adapter='''    let (offset, slot, points, full) = cache.update(curve, input.grid, input.segments, input.revision, input.step);
    let n=points.len();
    consume(slot, points.as_slice());
    drop(points);
'''
else:
 adapter='''    let (offset, slot, n, full) = cache.update(curve, input.grid, input.segments, input.revision, input.step, &mut consume);
'''
h=h[:start]+'''    use std::io::Write;
    let mut consumed = None;
    let mut consume = |slot:u32, points:&[[f32;4]]| {
        std::hint::black_box((slot, points));
        assert!(consumed.replace((slot, points.len())).is_none());
        if let Some(file)=output.as_mut(){
            file.write_all(&slot.to_le_bytes()).unwrap();
            file.write_all(&(points.len() as u64).to_le_bytes()).unwrap();
            file.write_all(bytemuck::cast_slice(points)).unwrap();
        }
    };
    crate::alloc_begin();
    let start = std::time::Instant::now();
'''+adapter+'''    let ms = start.elapsed().as_secs_f64()*1000.;
    let allocation = crate::alloc_end();
    assert!(ms.is_finite() && ms>0.);
    assert_eq!(consumed,Some((slot,n)));
    std::hint::black_box((offset,slot,n,full));
    if let Some(file)=output.as_mut(){
        file.write_all(&offset.to_le_bytes()).unwrap();
        file.write_all(&[u8::from(full)]).unwrap();
    }
    if crate::ALLOC_MODE {
        let kind=if full {"cold"} else if n==0 {"noop"} else if n<=512 {"append"} else {"large_append"};
        s.alloc.entry(kind).or_default().push(allocation);
    }
'''+h[end:]
h=h.replace('points.len() as u64;\n    c.coarse_pruned','n as u64;\n    c.coarse_pruned').replace('slot as usize + points.len() >','slot as usize + n >').replace('} else if points.is_empty() {','} else if n==0 {').replace('if points.len() <= 512 {','if n <= 512 {')
h=h.replace('"noop":s.noop}})','"noop":s.noop},"alloc":s.alloc})')
assert '"alloc":s.alloc' in h
h=h.replace('    let formulas = crate::curve::builtin_formulas().unwrap();','    let formulas = crate::curve::builtin_formulas().unwrap();\n    let mut output=std::env::var_os("R72_UPLOAD_PATH").map(|p|std::fs::File::create(p).unwrap());\n    assert!(!(crate::ALLOC_MODE && output.is_some()));')
import re
h,n=re.subn(r'(&mut s,\n)(\s*)\);',r'\1\2    &mut output,\n\2);',h);assert n==6,n
# Rust callback lifetime is synchronous, assert byte layout for host; ARM Linux is little endian.
(src/'r72_arm_append.rs').write_text(h)
gpu.write_text(original+'\n#[path="r72_arm_append.rs"] mod r72_arm_append;\npub(crate) fn r72_arm_entry(){r72_arm_append::receipt();}\n')
entry=src/'bin/r72-arm-cpu.rs';entry.parent.mkdir(exist_ok=True)
entry.write_text('''#![allow(dead_code)]
#[path="../camera.rs"] mod camera;
#[path="../curve.rs"] mod curve;
#[path="../gpu.rs"] mod gpu;
fn main(){ assert!(cfg!(target_endian="little")); gpu::r72_arm_entry(); }
'''+(d/'allocator.rs').read_text() if a.mode=='alloc' else '''#![allow(dead_code)]
#[path="../camera.rs"] mod camera;
#[path="../curve.rs"] mod curve;
#[path="../gpu.rs"] mod gpu;
fn main(){ assert!(cfg!(target_endian="little")); gpu::r72_arm_entry(); }
const ALLOC_MODE:bool=false;
#[inline(always)] fn alloc_begin(){}
#[inline(always)] fn alloc_end()->[u64;4]{[0;4]}
''')
print('modified_harness_sha256',hashlib.sha256(h.encode()).hexdigest(),'entry_sha256',hashlib.sha256(entry.read_bytes()).hexdigest())
