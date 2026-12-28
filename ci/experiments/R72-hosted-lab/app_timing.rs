// R72 lab-only timestamp instrumentation of the exact encode_frame function.
// One fixed query set/buffer pair, identical on both experimental source trees.
pub(crate) struct R72LabTiming {
    query: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    read: wgpu::Buffer,
    shapes: std::sync::atomic::AtomicUsize,
    jobs: std::sync::atomic::AtomicUsize,
    set: std::sync::atomic::AtomicUsize,
    free: std::sync::atomic::AtomicUsize,
}
static R72_LAB_TIMING: std::sync::OnceLock<R72LabTiming> = std::sync::OnceLock::new();
pub(crate) fn r72_lab_init(device: &wgpu::Device) {
    use std::sync::atomic::AtomicUsize;
    let timing = R72LabTiming {
        query:device.create_query_set(&wgpu::QuerySetDescriptor{
            label:Some("R72 actual encode_frame test timestamps"),
            ty:wgpu::QueryType::Timestamp,count:4,
        }),
        resolved:device.create_buffer(&wgpu::BufferDescriptor{
            label:Some("R72 timestamp resolve"),size:32,
            usage:wgpu::BufferUsages::QUERY_RESOLVE|wgpu::BufferUsages::COPY_SRC,mapped_at_creation:false,
        }),
        read:device.create_buffer(&wgpu::BufferDescriptor{
            label:Some("R72 timestamp read"),size:32,
            usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,mapped_at_creation:false,
        }),
        shapes:AtomicUsize::new(0),jobs:AtomicUsize::new(0),set:AtomicUsize::new(0),free:AtomicUsize::new(0),
    };
    assert!(R72_LAB_TIMING.set(timing).is_ok(),"R72 timing initialized twice");
}
pub(crate) fn r72_lab_read(device:&wgpu::Device,queue:&wgpu::Queue)->(f64,f64,usize,usize,usize,usize) {
    use std::sync::atomic::Ordering::Relaxed;
    let l=R72_LAB_TIMING.get().unwrap();
    let jobs=l.jobs.load(Relaxed);
    let count=if jobs==0 {2} else {4};
    let slice=l.read.slice(..count*8);
    let (tx,rx)=std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read,move |r|{let _=tx.send(r);});
    device.poll(wgpu::Maintain::Wait);
    rx.recv().unwrap().unwrap();
    let m=slice.get_mapped_range();
    let q=|i:usize|u64::from_ne_bytes(m[i*8..(i+1)*8].try_into().unwrap());
    let period=f64::from(queue.get_timestamp_period())/1e6;
    let scene=q(1).checked_sub(q(0)).expect("invalid scene timestamp") as f64*period;
    let interface=if jobs>0 {q(3).checked_sub(q(2)).expect("invalid UI timestamp") as f64*period}else{0.};
    drop(m);l.read.unmap();
    assert!(scene.is_finite() && scene>0. && interface.is_finite() && (jobs==0 || interface>0.));
    (scene,interface,l.shapes.load(Relaxed),jobs,l.set.load(Relaxed),l.free.load(Relaxed))
}
