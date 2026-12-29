use crate::curve::Curve;
use glam::Vec3;

pub(super) const MAX_EDGES: usize = 32;
pub(super) const PERIOD: f32 = 2.8;
pub(super) const OFFSET: f32 = 0.65;
pub(super) const ACTIVE: f32 = 1.8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    Fork,
    Gap,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Contact {
    pub a: f64,
    pub b: f64,
    pub start: Vec3,
    pub end: Vec3,
}

pub(super) fn clock(elapsed: f32) -> (u64, f32) {
    let time = (elapsed.max(0.) + OFFSET) / PERIOD;
    (time.floor() as u64, time.fract() * PERIOD)
}

fn unit(seed: u32) -> f32 {
    let mut x = seed;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x >> 8) as f32 / 16_777_215.
}

fn perpendicular(v: Vec3) -> Vec3 {
    let axis = if v.x.abs() < 0.75 { Vec3::X } else { Vec3::Y };
    v.cross(axis).normalize_or_zero()
}

fn axis(curve: &Curve, phase: f64) -> Vec3 {
    (curve.track(phase + 1.) - curve.track(phase - 1.)).normalize_or_zero()
}

/// Find an actual pair of world-space samples on the visible history. Exclude
/// adjacent phase neighbours and merely longitudinal joins on a straight path.
pub(super) fn contact(curve: &Curve, phase: f64) -> Option<Contact> {
    let history: f64 = if curve.context_stride != 0 {
        360.
    } else if curve.recurrence_steps.is_some() {
        720.
    } else {
        10080.
    };
    let minimum = (history / 100.).clamp(34., 80.);
    let mut best: Option<(f32, Contact)> = None;
    for offset in [1.5, 12., 26.] {
        let q = phase - offset;
        let a = curve.track(q);
        let tangent = axis(curve, q);
        for i in 0..128 {
            // Fixed, camera-independent search budget at discharge birth;
            // both endpoints are exact trajectory evaluations, not proxies.
            let r = q - minimum - history * 0.35 * (i as f64 + 0.5) / 128.;
            let b = curve.track(r);
            let d = b - a;
            let length = d.length();
            if !(0.16..=0.88).contains(&length) {
                continue;
            }
            let direction = d / length;
            if tangent.dot(direction).abs() > 0.78 && axis(curve, r).dot(direction).abs() > 0.78 {
                continue;
            }
            // Prefer a small readable physical gap, not a projected crossing.
            let score =
                (length - 0.52).abs() + offset as f32 * 0.003 + ((q - r) / history) as f32 * 0.14;
            if best.is_none_or(|(old, _)| score < old) {
                best = Some((
                    score,
                    Contact {
                        a: q,
                        b: r,
                        start: a,
                        end: b,
                    },
                ));
            }
        }
    }
    best.map(|(_, pair)| pair)
}

/// Subdivide once at birth into exact connected world-space zigzags. Taper
/// secondary branches; no per-frame random displacement or camera anchoring.
fn jagged(a: Vec3, b: Vec3, depth: u32, seed: u32, amplitude: f32) -> Vec<Vec3> {
    let mut points = vec![a, b];
    let tangent = (b - a).normalize_or_zero();
    let u = perpendicular(tangent);
    let v = tangent.cross(u);
    for level in 0..depth {
        let mut next = Vec::with_capacity(points.len() * 2 - 1);
        for (i, ab) in points.windows(2).enumerate() {
            let hash = seed
                .wrapping_add(level * 17389)
                .wrapping_add(i as u32 * 137);
            let x = 2. * unit(hash) - 1.;
            let y = 2. * unit(hash.wrapping_add(8191)) - 1.;
            // Spend the same fixed segment budget preferentially near
            // both contacts, where high-zoom views magnify the geometry.
            let fraction = if level == 0 {
                0.5
            } else if i == 0 {
                0.27
            } else if i + 2 == points.len() {
                0.73
            } else {
                0.5
            };
            let scale = ab[0].distance(ab[1]) * amplitude;
            next.push(ab[0]);
            next.push(ab[0].lerp(ab[1], fraction) + (u * x + v * y) * scale);
        }
        next.push(*points.last().unwrap());
        points = next;
    }
    points
}

fn add(points: &[Vec3], out: &mut Vec<[f32; 4]>, power: impl Fn(f32) -> f32) {
    let last = (points.len() - 1) as f32;
    for (i, pair) in points.windows(2).enumerate() {
        for (j, point) in pair.iter().enumerate() {
            out.push([point.x, point.y, point.z, power((i + j) as f32 / last)]);
        }
    }
}

pub(super) fn segments(kind: Kind, curve: &Curve, phase: f64, epoch: u64) -> Vec<[f32; 4]> {
    let seed = (epoch as u32).wrapping_mul(7919).wrapping_add(73);
    let mut result = Vec::with_capacity(MAX_EDGES * 2);
    match kind {
        Kind::Fork => {
            let q = phase - 1.5;
            let a = curve.track(q);
            let tangent = axis(curve, q);
            let tangent = if tangent == Vec3::ZERO {
                Vec3::Z
            } else {
                tangent
            };
            let outward = (a - tangent * a.dot(tangent)).normalize_or_zero();
            let outward = if outward == Vec3::ZERO {
                perpendicular(tangent)
            } else {
                outward
            };
            let cross = tangent.cross(outward).normalize_or_zero();
            let outward = (outward
                + tangent * (unit(seed) - 0.5) * 0.45
                + cross * (unit(seed.wrapping_add(31)) - 0.5) * 0.55)
                .normalize_or_zero();
            let span = 0.93 + 0.25 * unit(seed.wrapping_add(93));
            let trunk = jagged(a, a + outward * span, 4, seed, 0.19);
            add(&trunk, &mut result, |t| 1.00 * (1. - t * 0.63));
            let first = 5 + (unit(seed.wrapping_add(711)) * 3.) as usize;
            let second = 9 + (unit(seed.wrapping_add(813)) * 3.) as usize;
            for (i, sign, depth, fraction) in [(first, -1., 3, 0.65), (second, 1., 2, 0.48)] {
                let root = trunk[i];
                let side =
                    (outward * 0.55 + tangent * sign * 0.80 + cross * 0.22).normalize_or_zero();
                let fork = jagged(
                    root,
                    root + side * span * fraction,
                    depth,
                    seed.wrapping_add(i as u32 * 127),
                    0.18,
                );
                add(&fork, &mut result, |t| 0.64 * (1. - t) + 0.055);
                if depth == 3 {
                    // Shorter filament forks again, with low energy and finer taper.
                    let root = fork[3];
                    let twig = jagged(
                        root,
                        root + (side * 0.35 - cross * 0.85 + outward * 0.25).normalize_or_zero()
                            * span
                            * 0.29,
                        1,
                        seed.wrapping_add(961),
                        0.20,
                    );
                    add(&twig, &mut result, |t| 0.36 * (1. - t) + 0.015);
                }
            }
            // Small, gently modulated attachment glow; no extra lights or bloom pass.
            let cap = [a.x, a.y, a.z, 1.8];
            result.extend([cap, cap]);
        }
        Kind::Gap => {
            let Some(pair) = contact(curve, phase) else {
                return result;
            };
            let trunk = jagged(pair.start, pair.end, 4, seed, 0.13);
            add(&trunk, &mut result, |t| 0.90 + 0.10 * (2. * t - 1.).abs());
            let root = trunk[7];
            let direction = (pair.end - pair.start).normalize_or_zero();
            let side = (perpendicular(direction) * 0.86 + direction * 0.32).normalize_or_zero();
            let fork = jagged(
                root,
                root + side * pair.start.distance(pair.end) * 0.45,
                3,
                seed.wrapping_add(271),
                0.10,
            );
            add(&fork, &mut result, |t| 0.58 * (1. - t) + 0.06);
            // Two tiny contact glows are centred at the actual endpoints.
            for point in [pair.start, pair.end] {
                let cap = [point.x, point.y, point.z, 2.];
                result.extend([cap, cap]);
            }
        }
    }
    debug_assert!(result.len() <= MAX_EDGES * 2);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn trefoil() -> Curve {
        let formula = crate::curve::builtin_formulas()
            .unwrap()
            .into_iter()
            .find(|f| f.name == "Trefoil")
            .unwrap();
        crate::curve::compile(&formula).unwrap()
    }
    fn xyz(p: [f32; 4]) -> Vec3 {
        Vec3::new(p[0], p[1], p[2])
    }
    #[test]
    fn bounded_fork_has_exact_anchor_connections_and_taper() {
        let curve = trefoil();
        let data = segments(Kind::Fork, &curve, 348., 3);
        assert_eq!(data.len(), 62);
        assert_eq!(data, segments(Kind::Fork, &curve, 348., 3));
        assert_ne!(data, segments(Kind::Fork, &curve, 348., 4));
        assert_eq!(xyz(data[0]), curve.track(346.5));
        for pair in data[..32].chunks_exact(2).collect::<Vec<_>>().windows(2) {
            assert_eq!(pair[0][1], pair[1][0]);
        }
        assert!(data[..32].iter().any(|p| xyz(*p) == xyz(data[32])));
        assert!(data[32..48].iter().any(|p| xyz(*p) == xyz(data[48])));
        assert!(data[..32].iter().any(|p| xyz(*p) == xyz(data[52])));
        assert_eq!(xyz(data[60]), xyz(data[0]));
        assert!(data[31][3] < data[0][3]);
        assert!(data.iter().flatten().all(|v| v.is_finite()));
    }
    #[test]
    fn gap_connects_two_real_nonadjacent_3d_samples() {
        let curve = trefoil();
        let count = (0..720)
            .step_by(30)
            .filter(|q| {
                let Some(pair) = contact(&curve, *q as f64) else {
                    return false;
                };
                assert!(pair.a - pair.b >= 80.);
                assert_eq!(pair.start, curve.track(pair.a));
                assert_eq!(pair.end, curve.track(pair.b));
                assert!((0.16..=0.88).contains(&pair.start.distance(pair.end)));
                let data = segments(Kind::Gap, &curve, *q as f64, 0);
                assert_eq!(xyz(data[0]), pair.start);
                assert_eq!(xyz(data[31]), pair.end);
                assert_eq!(data.len(), 52);
                assert_eq!(xyz(data[48]), pair.start);
                assert_eq!(xyz(data[50]), pair.end);
                assert_eq!(data, segments(Kind::Gap, &curve, *q as f64, 0));
                true
            })
            .count();
        assert!(
            count >= 6,
            "gap should be available on a tangled trajectory"
        );
    }
    #[test]
    fn event_clock_has_idle_intervals_and_no_camera_dependency() {
        assert_eq!(clock(0.).0, 0);
        assert!(clock(0.).1 > 0. && clock(0.).1 < ACTIVE);
        assert!(clock(1.6).1 > ACTIVE);
        assert_eq!(clock(3.).0, 1);
    }
}
