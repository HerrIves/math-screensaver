// R72 supplemental CPU-only PathCache benchmark; installed only in hosted lab checkout.
use super::*;
pub(super) fn run() {
    let curve = crate::curve::compile(&crate::curve::builtin_formulas().unwrap()
        .into_iter().find(|f| f.name == "Trefoil").unwrap()).unwrap();
    let mut outputs = Vec::new();
    for segments in [16_384u32, MINI_MIN_SEGMENTS, MAX_SEGMENTS] {
        let step = HISTORY / f64::from(segments);
        let mut cache = PathCache::default();
        let start = -300_000i64;
        let _ = cache.update(&curve, start, segments, 1, step);
        let mut times = Vec::new();
        let mut points = 0usize;
        let mut fingerprint = 0u64;
        // Exact same grid sequence, initialization before timing, 16 warmup appends.
        for i in 1..=256 {
            let grid = start + i * 96;
            let begin = std::time::Instant::now();
            let (offset, slot, samples, full) = cache.update(&curve, grid, segments, 1, step);
            let ns = begin.elapsed().as_nanos() as u64;
            std::hint::black_box(&samples);
            assert!(!full, "unexpected full rebuild");
            if i > 16 {
                times.push(ns.max(1));
                points += samples.len();
                fingerprint = fingerprint.rotate_left(5) ^ u64::from(offset) ^ u64::from(slot);
                if let Some(p) = samples.first() {
                    for v in p { fingerprint = fingerprint.rotate_left(7) ^ u64::from(v.to_bits()); }
                }
            }
        }
        // Include actual cached bounds in deterministic parity fingerprint.
        for (key, b) in cache.bounds.iter().chain(cache.fine.iter()) {
            fingerprint = fingerprint.rotate_left(7) ^ *key as u64 ^ u64::from(b.count);
            for v in b.min.to_array().into_iter().chain(b.max.to_array()) {
                fingerprint = fingerprint.rotate_left(7) ^ u64::from(v.to_bits());
            }
        }
        outputs.push(serde_json::json!({"segments": segments, "raw_ns": times,
            "points": points, "fingerprint": format!("{fingerprint:016x}")}));
    }
    println!("R72_CPU_RAW {}", serde_json::to_string(&outputs).unwrap());
}
