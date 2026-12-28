//! Capture-only proof of a rolling, bounded spatial Koch detail window.
//! This intentionally does not change interactive traversal or camera behavior.
use crate::curve::{Curve, RADIUS};
use glam::Vec3;

const DETAIL: usize = 5;
const MAX_CAPTURE_ADDRESS: usize = 256;

#[derive(Clone, Copy, Debug)]
struct Scope {
    tangent: Vec3,
    index_mod_3: usize,
    level_mod_3: usize,
}
impl Default for Scope {
    fn default() -> Self {
        Self {
            tangent: Vec3::X,
            index_mod_3: 0,
            level_mod_3: 0,
        }
    }
}

fn children(a: Vec3, b: Vec3, plane: usize) -> [Vec3; 5] {
    let d = (b - a) / 3.;
    let axis = [Vec3::X, Vec3::Y, Vec3::Z][plane];
    let perpendicular = d.cross(axis);
    let normal = if perpendicular.length_squared() > d.length_squared() * 0.01 {
        perpendicular.normalize()
    } else {
        d.cross([Vec3::Y, Vec3::Z, Vec3::X][plane]).normalize()
    };
    let q = a + d;
    let r = a + 2. * d;
    [
        a,
        q,
        q + 0.5 * d + normal * (d.length() * 3f32.sqrt() * 0.5),
        r,
        b,
    ]
}

impl Scope {
    fn descend(&mut self, child: usize) {
        let p = children(
            Vec3::ZERO,
            self.tangent,
            (self.index_mod_3 + self.level_mod_3) % 3,
        );
        // Rebase immediately into this child's coordinate window. Keeping only
        // a unit tangent and two residues avoids exponentially growing indices,
        // tiny coordinates and accumulated world positions.
        self.tangent = (p[child + 1] - p[child]).normalize();
        self.index_mod_3 = (4 * self.index_mod_3 + child) % 3;
        self.level_mod_3 = (self.level_mod_3 + 1) % 3;
    }

    fn points(self) -> Vec<Vec3> {
        let mut points = vec![Vec3::ZERO, self.tangent];
        let mut level = self.level_mod_3;
        for _ in 0..DETAIL {
            let mut next = Vec::with_capacity((points.len() - 1) * 4 + 1);
            for (i, edge) in points.windows(2).enumerate() {
                let p = children(edge[0], edge[1], (self.index_mod_3 + i + level) % 3);
                next.extend_from_slice(&p[..4]);
            }
            next.push(*points.last().unwrap());
            points = next;
            level = (level + 1) % 3;
        }
        points
    }
}

pub(crate) fn apply_capture_scope(curve: &mut Curve, address: &str) -> Result<(), String> {
    if address.len() > MAX_CAPTURE_ADDRESS {
        return Err("Capture scope address exceeds bounded input length".into());
    }
    let mut scope = Scope::default();
    for digit in address.bytes() {
        if !(b'0'..=b'3').contains(&digit) {
            return Err("Capture scope address uses digits 0–3".into());
        }
        scope.descend(usize::from(digit - b'0'));
    }
    let mut points = scope.points();
    let lo = points
        .iter()
        .copied()
        .fold(Vec3::splat(f32::INFINITY), Vec3::min);
    let hi = points
        .iter()
        .copied()
        .fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max);
    let center = (lo + hi) * 0.5;
    let radius = points
        .iter()
        .map(|p| (*p - center).length())
        .fold(0., f32::max);
    for p in &mut points {
        *p = (*p - center) * (RADIUS as f32 / radius);
    }
    curve.recurrence_steps = Some(points.len() - 1);
    curve.points = points;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rolling_scope_retains_constant_geometry_budget_at_deep_levels() {
        let mut s = Scope::default();
        for i in 0..10_000 {
            s.descend((i * 3 + 1) % 4);
            assert!(s.tangent.is_finite());
            assert!((s.tangent.length() - 1.).abs() < 0.00001);
        }
        let points = s.points();
        assert_eq!(points.len(), 4usize.pow(DETAIL as u32) + 1);
        assert!(points.iter().all(|p| p.is_finite()));
        let length = 3f32.powi(-(DETAIL as i32));
        assert!(points
            .windows(2)
            .all(|p| { (p[0].distance(p[1]) / length - 1.).abs() < 0.001 }));
    }
    #[test]
    fn child_scope_matches_parent_subtree_at_same_recursive_depth() {
        let parent = Scope::default();
        let p = parent.points();
        for child in 0..4 {
            let mut scope = parent;
            scope.descend(child);
            let q = scope.points();
            let start = child * 4usize.pow((DETAIL - 1) as u32);
            // The new scope adds one generation but matches the previous
            // child's exact ancestor corners after translation and scaling.
            for i in 0..=4usize.pow((DETAIL - 1) as u32) {
                let old = p[start + i] - p[start];
                let new = q[4 * i] / 3.;
                assert!(old.distance(new) < 0.00001);
            }
        }
    }
}
