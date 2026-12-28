//! Supplemental CPU-only PathCache receipt: same source transplanted into
//! exact baseline/candidate scratch trees. This is diagnostic, not system GPU/FPS.
use super::*;

#[derive(Clone, Copy, Default)]
struct Counters {
    calls: u64,
    full: u64,
    appends: u64,
    small_appends: u64,
    large_appends: u64,
    noops: u64,
    points: u64,
    coarse_pruned: u64,
    fine_pruned: u64,
    split_uploads: u64,
}
#[derive(Default)]
struct Samples {
    cold: Vec<f64>,
    append: Vec<f64>,
    large_append: Vec<f64>,
    noop: Vec<f64>,
}
fn edges(map: &BTreeMap<i64, BlockBounds>) -> Option<(i64, i64, usize)> {
    let (&first, _) = map.first_key_value()?;
    let (&last, _) = map.last_key_value().unwrap();
    // Aggregated ring samples span a contiguous block interval. Prove this
    // before deriving removed key count from the sorted endpoints.
    assert_eq!(last - first + 1, map.len() as i64);
    Some((first, last, map.len()))
}
fn removed(before: Option<(i64, i64, usize)>, after: Option<(i64, i64, usize)>, full: bool) -> u64 {
    if full {
        return 0;
    }
    match (before, after) {
        (Some((first, last, len)), Some((new_first, new_last, _))) => {
            assert!(new_first >= first && new_last >= last);
            let removed = (new_first - first) as u64;
            assert!(removed <= len as u64);
            removed
        }
        (None, _) => 0,
        (Some((_, _, len)), None) => len as u64,
    }
}
#[derive(Clone, Copy)]
struct Input {
    grid: i64,
    segments: u32,
    revision: u64,
    step: f64,
}
fn real_input(curve: &Curve, camera: &Camera, width: u32, height: u32) -> Input {
    // Exact grid/segment derivation copied from the tested baseline prepare.
    let screen_scale = if camera.zoom >= 1.5 || camera.follow == Follow::Chase {
        (width.min(height) as f32 / 720.).max(1.)
    } else {
        1.
    };
    let perspective_scale = if camera.follow == Follow::Chase {
        2.0
    } else {
        1.0
    };
    let detail = camera.zoom * screen_scale * perspective_scale;
    let baseline = segments_for_zoom(detail);
    let continuous_detail =
        warped_segments(continuous_segments(baseline), detail, curve.has_mesh_warp());
    let (segments, grid, step) = if let Some(iterations) = curve.recurrence_steps {
        let segments = recurrence_segments(baseline, iterations);
        let (grid, step) = phase_grid_with_history(camera.phase, segments, 720.);
        (segments, grid, step)
    } else {
        let (grid, step) = phase_grid(curve.mesh_coordinate(camera.phase), continuous_detail);
        (continuous_detail, grid, step)
    };
    Input {
        grid,
        segments,
        revision: 1,
        step,
    }
}
fn update(curve: &Curve, cache: &mut PathCache, input: Input, c: &mut Counters, s: &mut Samples) {
    // Constant-time counter reads outside timed interval for both revisions.
    let coarse_before = edges(&cache.bounds);
    let fine_before = edges(&cache.fine);
    let start = std::time::Instant::now();
    let (offset, slot, points, full) = cache.update(
        curve,
        input.grid,
        input.segments,
        input.revision,
        input.step,
    );
    std::hint::black_box((offset, slot, points.as_slice()));
    let ms = start.elapsed().as_secs_f64() * 1000.;
    assert!(ms.is_finite() && ms > 0.);
    c.calls += 1;
    c.points += points.len() as u64;
    c.coarse_pruned += removed(coarse_before, edges(&cache.bounds), full);
    c.fine_pruned += removed(fine_before, edges(&cache.fine), full);
    c.split_uploads +=
        u64::from(slot as usize + points.len() > PathCache::capacity(input.segments) as usize);
    if full {
        c.full += 1;
        s.cold.push(ms);
    } else if points.is_empty() {
        c.noops += 1;
        s.noop.push(ms);
    } else {
        c.appends += 1;
        if points.len() <= 512 {
            c.small_appends += 1;
            s.append.push(ms);
        } else {
            c.large_appends += 1;
            s.large_append.push(ms);
        }
    }
}
fn emit(id: &str, c: Counters, s: Samples) {
    assert!(
        c.appends > 0 && c.small_appends > 0 && c.coarse_pruned > 0 && c.fine_pruned > 0,
        "workload missed pruning: {id}"
    );
    eprintln!(
        "R72_PATHCACHE {}",
        serde_json::json!({"id":id,"counts":{"calls":c.calls,"full":c.full,"appends":c.appends,"small_appends":c.small_appends,"large_appends":c.large_appends,"noops":c.noops,"points":c.points,"coarse_pruned":c.coarse_pruned,"fine_pruned":c.fine_pruned,"split_uploads":c.split_uploads},"ms":{"cold":s.cold,"append":s.append,"large_append":s.large_append,"noop":s.noop}})
    );
}
pub(super) fn receipt() {
    let formulas = crate::curve::builtin_formulas().unwrap();
    // Real grid-speed traces: exact camera.advance, fixed dt=1/60s and speed
    // 0.6, 60s simulated duration. No draw or GPU use in this harness.
    for (id, name, follow, zoom, w, h, phase) in [
        (
            "trefoil-center64-fhd-real60",
            "Trefoil",
            Follow::Center,
            64.,
            1920,
            1080,
            165.,
        ),
        (
            "tree-chase64-wide-real60",
            "Christmas tree",
            Follow::Chase,
            64.,
            3440,
            1440,
            348.,
        ),
        (
            "map-chase16-fhd-real60",
            "Sin-Cos Map",
            Follow::Chase,
            16.,
            1920,
            1080,
            719.,
        ),
    ] {
        let curve =
            crate::curve::compile(formulas.iter().find(|f| f.name == name).unwrap()).unwrap();
        let mut camera = Camera::default();
        camera.set_follow(follow);
        camera.capture_zoom(zoom);
        camera.initialize_speed(0.6);
        camera.phase = phase;
        let mut cache = PathCache::default();
        let mut c = Counters::default();
        let mut s = Samples::default();
        for frame in 0..3601 {
            if frame > 0 {
                camera.advance(1. / 60., false);
            }
            update(
                &curve,
                &mut cache,
                real_input(&curve, &camera, w, h),
                &mut c,
                &mut s,
            );
        }
        emit(id, c, s);
    }
    // Accelerated stress: 120 small prefetched appends, 4 large appends below
    // half-ring rebuild threshold, and forward/backward cold rebuilds. This
    // intentionally accelerates grid movement and is not ordinary frame rate.
    let curve =
        crate::curve::compile(formulas.iter().find(|f| f.name == "Trefoil").unwrap()).unwrap();
    let segments = MAX_SEGMENTS;
    let cap = i64::from(PathCache::capacity(segments));
    let step = HISTORY / f64::from(segments);
    let mut grid = -393_290_i64;
    let mut cache = PathCache::default();
    let mut c = Counters::default();
    let mut s = Samples::default();
    update(
        &curve,
        &mut cache,
        Input {
            grid,
            segments,
            revision: 1,
            step,
        },
        &mut c,
        &mut s,
    );
    grid += 1025;
    for _ in 0..120 {
        update(
            &curve,
            &mut cache,
            Input {
                grid,
                segments,
                revision: 1,
                step,
            },
            &mut c,
            &mut s,
        );
        grid += CACHE_PREFETCH + 1;
    }
    for _ in 0..4 {
        grid += cap / 3;
        update(
            &curve,
            &mut cache,
            Input {
                grid,
                segments,
                revision: 1,
                step,
            },
            &mut c,
            &mut s,
        );
    }
    grid += cap * 2;
    update(
        &curve,
        &mut cache,
        Input {
            grid,
            segments,
            revision: 1,
            step,
        },
        &mut c,
        &mut s,
    );
    grid -= cap * 3;
    update(
        &curve,
        &mut cache,
        Input {
            grid,
            segments,
            revision: 2,
            step,
        },
        &mut c,
        &mut s,
    );
    assert!(c.large_appends >= 4 && c.full >= 3 && c.split_uploads > 0);
    emit("trefoil-max-grid-stress", c, s);
}
