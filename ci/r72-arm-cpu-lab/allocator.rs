// Separate diagnostic only. System allocator wrapper, active exclusively around
// the existing update+consume/drop operation. Timing from this binary is ignored.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool,AtomicU64,Ordering::Relaxed};
const ALLOC_MODE:bool=true;
static ACTIVE:AtomicBool=AtomicBool::new(false);
static ALLOC:AtomicU64=AtomicU64::new(0);
static BYTES:AtomicU64=AtomicU64::new(0);
static REALLOC:AtomicU64=AtomicU64::new(0);
static DEALLOC:AtomicU64=AtomicU64::new(0);
struct Counter;
#[global_allocator] static GLOBAL:Counter=Counter;
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self,l:Layout)->*mut u8 {if ACTIVE.load(Relaxed){ALLOC.fetch_add(1,Relaxed);BYTES.fetch_add(l.size() as u64,Relaxed);} unsafe{System.alloc(l)}}
    unsafe fn alloc_zeroed(&self,l:Layout)->*mut u8 {if ACTIVE.load(Relaxed){ALLOC.fetch_add(1,Relaxed);BYTES.fetch_add(l.size() as u64,Relaxed);} unsafe{System.alloc_zeroed(l)}}
    unsafe fn dealloc(&self,p:*mut u8,l:Layout){if ACTIVE.load(Relaxed){DEALLOC.fetch_add(1,Relaxed);} unsafe{System.dealloc(p,l)}}
    unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{if ACTIVE.load(Relaxed){REALLOC.fetch_add(1,Relaxed);BYTES.fetch_add(n as u64,Relaxed);} unsafe{System.realloc(p,l,n)}}
}
fn alloc_begin(){ALLOC.store(0,Relaxed);BYTES.store(0,Relaxed);REALLOC.store(0,Relaxed);DEALLOC.store(0,Relaxed);assert!(!ACTIVE.swap(true,Relaxed));}
fn alloc_end()->[u64;4]{assert!(ACTIVE.swap(false,Relaxed));[ALLOC.load(Relaxed),BYTES.load(Relaxed),REALLOC.load(Relaxed),DEALLOC.load(Relaxed)]}
