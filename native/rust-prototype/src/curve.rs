use glam::Vec3;
#[path = "changing_attractor.rs"]
pub(crate) mod changing_attractor;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

pub const STEPS: usize = 720;
// The phase remains 720 units; render and tracking share a denser arc lookup.
pub const ARC_STEPS: usize = STEPS * 32;
const BASE_ARC_STEPS: usize = STEPS * 8;
pub const RADIUS: f64 = 2.86;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Formula {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub x: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub y: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub z: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurrence: Option<Recurrence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fractal: Option<Fractal>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Fractal {
    pub kind: FractalKind,
    pub depth: String,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum FractalKind {
    KochSnowflake,
    HeighwayDragon,
    SpatialKoch,
    SpatialDragon,
}
impl FractalKind {
    pub fn max_depth(self) -> usize {
        match self {
            Self::KochSnowflake | Self::SpatialKoch => 6,
            Self::HeighwayDragon | Self::SpatialDragon => 12,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::KochSnowflake => "Koch snowflake",
            Self::HeighwayDragon => "Heighway dragon",
            Self::SpatialKoch => "Spatial Koch",
            Self::SpatialDragon => "Spatial dragon",
        }
    }
    pub fn edges(self, depth: usize) -> usize {
        match self {
            Self::KochSnowflake | Self::SpatialKoch => 3 * 4usize.pow(depth as u32),
            Self::HeighwayDragon | Self::SpatialDragon => 1usize << depth,
        }
    }
}
impl Fractal {
    pub fn depth(&self) -> Result<usize, String> {
        let max = self.kind.max_depth();
        self.depth
            .parse::<usize>()
            .ok()
            .filter(|n| self.depth.len() <= 2 && (1..=max).contains(n))
            .ok_or_else(|| format!("Depth: enter an integer from 1 to {max}."))
    }
}
impl Formula {
    /// Backward-readable canonical frozen Sin-Cos Map. Older binaries render
    /// the static real recurrence; only this exact definition enables motion.
    pub fn is_changing_attractor(&self) -> bool {
        self.name == "Changing Attractor"
            && self.fractal.is_none()
            && [&self.x, &self.y, &self.z, &self.from, &self.to]
                .iter()
                .all(|s| s.is_empty())
            && self.recurrence.as_ref().is_some_and(|r| {
                r.kind == RecurrenceKind::SinCosMap
                    && r.a == "5.888"
                    && r.b == "3.83"
                    && r.x0 == "0.127"
                    && r.y0 == "0.218"
                    && r.iterations == "2048"
            })
    }
    /// Catalog retirement applies only to exact former canonical definitions.
    /// Saved custom copies are resolved before this fallback; keep parsers and
    /// mathematical generators for older profiles and explicit user formulas.
    pub(crate) fn is_retired_builtin(&self) -> bool {
        if self.trajectory_preset() == Some(TrajectoryPreset::Levy) {
            return true;
        }
        self.name == "Koch snowflake"
            && self.recurrence.is_none()
            && [&self.x, &self.y, &self.z, &self.from, &self.to]
                .iter()
                .all(|s| s.is_empty())
            && self.fractal.as_ref().is_some_and(|f| {
                matches!(
                    f.kind,
                    FractalKind::KochSnowflake | FractalKind::SpatialKoch
                ) && f.depth == "5"
            })
    }
    pub fn is_discrete(&self) -> bool {
        self.recurrence.is_some() || self.fractal.is_some() || self.trajectory_preset().is_some()
    }
    // Canonical old-readable root motif; older builds retain the profile and
    // can read this root instead of failing on an unknown enum.
    pub(crate) fn trajectory_preset(&self) -> Option<TrajectoryPreset> {
        if self.recurrence.is_some() || self.fractal.is_some() {
            return None;
        }
        match (
            self.name.as_str(),
            self.x.as_str(),
            self.y.as_str(),
            self.z.as_str(),
            self.from.as_str(),
            self.to.as_str(),
        ) {
            ("Spatial Levy C", "t", "0.5-abs(t-0.5)", "0", "0", "1") => {
                Some(TrajectoryPreset::Levy)
            }
            (
                "Spatial Gosper",
                "(6*t+7-abs(t-1)-9*abs(t-2)+4*abs(t-3)+6*abs(t-4)-4*abs(t-6))/28",
                "(4*t-21-3*abs(t-1)+abs(t-2)-2*abs(t-3)+4*abs(t-4)+2*abs(t-6))*sqrt(3)/28",
                "0",
                "0",
                "7",
            ) => Some(TrajectoryPreset::Gosper),
            _ => None,
        }
    }
    pub fn validate_fractal(&self) -> Result<(&Fractal, usize), String> {
        let f = self.fractal.as_ref().ok_or("Missing fractal")?;
        if self.name.trim().is_empty() || self.name.chars().count() > 42 {
            return Err("Enter a name (1–42 characters).".into());
        }
        if self.recurrence.is_some()
            || [&self.x, &self.y, &self.z, &self.from, &self.to]
                .iter()
                .any(|s| !s.is_empty())
        {
            return Err("Choose one fractal, recurrence, or parametric formula.".into());
        }
        Ok((f, f.depth()?))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TrajectoryPreset {
    Levy,
    Gosper,
}
impl TrajectoryPreset {
    pub(crate) fn count(self) -> usize {
        match self {
            Self::Levy => 1 << 14,
            Self::Gosper => 7usize.pow(5),
        }
    }
    pub(crate) fn depth(self) -> usize {
        match self {
            Self::Levy => 14,
            Self::Gosper => 5,
        }
    }
    pub(crate) fn rule(self) -> &'static str {
        match self {
            Self::Levy => "2 child edges, 45° curl",
            Self::Gosper => "7 child edges, 60° triangular grid",
        }
    }
    pub(crate) fn tracking_zoom(self) -> f32 {
        match self {
            Self::Levy => 3.2,
            Self::Gosper => 3.8,
        }
    }
    fn spans(self) -> usize {
        match self {
            Self::Levy => 8,
            Self::Gosper => 7,
        }
    }
}
/// Exact connected self-similar line; no additional geometry or surface.
/// Carry the binormal of each edge, fold each copy about its tangent. f64
/// generation matches the reference concept, then normalize once to f32.
fn trajectory_vertices(preset: TrajectoryPreset) -> Vec<glam::DVec3> {
    use glam::DVec3 as V;
    if preset == TrajectoryPreset::Gosper {
        return gosper_vertices();
    }
    let mut points = vec![V::ZERO, V::X];
    let mut frames = vec![V::Z];
    for level in 0..preset.depth() {
        let mut next = Vec::with_capacity(frames.len() * 2 + 1);
        let mut normals = Vec::with_capacity(frames.len() * 2);
        for (i, (w, &binormal)) in points.windows(2).zip(&frames).enumerate() {
            let a = w[0];
            let delta = w[1] - a;
            let length = delta.length();
            let u = delta / length;
            let v = (binormal - u * binormal.dot(u)).normalize();
            let n = v.cross(u);
            let magnitude: f64 = if level <= 2 {
                0.52
            } else if level <= 5 {
                0.14
            } else {
                0.016
            };
            let angle = if i % 2 == 0 { -magnitude } else { magnitude };
            let (sin, cos) = angle.sin_cos();
            let n2 = n * cos + v * sin;
            let v2 = u.cross(n2);
            next.extend([a, a + length * (u * 0.5 + n2 * 0.5)]);
            normals.extend([v2, v2]);
        }
        next.push(*points.last().unwrap());
        points = next;
        frames = normals;
    }
    points
}
/// Gosper's two oriented seven-edge replacement motifs, normalized to
/// identical endpoints. Carry the A/B symbol type and exact local frame down
/// the recursive tree; the spatial fold does not modify child edge lengths.
fn gosper_vertices() -> Vec<glam::DVec3> {
    use glam::DVec3 as V;
    const A: [(i32, i32); 7] = [(0, 0), (5, 1), (9, -1), (4, -2), (3, -5), (8, -4), (13, -3)];
    const B: [(i32, i32); 7] = [(0, 0), (1, 3), (6, 4), (11, 5), (10, 2), (5, 1), (9, -1)];
    const TYPES_A: [bool; 7] = [false, true, true, false, false, false, true];
    const TYPES_B: [bool; 7] = [false, true, true, true, false, false, true];
    let mut points = vec![V::ZERO, V::X];
    let mut frames = vec![V::Z];
    let mut types = vec![false];
    for level in 0..5 {
        let mut next = Vec::with_capacity(frames.len() * 7 + 1);
        let mut normals = Vec::with_capacity(frames.len() * 7);
        let mut child_types = Vec::with_capacity(frames.len() * 7);
        for (i, (w, &binormal)) in points.windows(2).zip(&frames).enumerate() {
            let a = w[0];
            let delta = w[1] - a;
            let length = delta.length();
            let u = delta / length;
            let v = (binormal - u * binormal.dot(u)).normalize();
            let n = v.cross(u);
            let magnitude: f64 = if level <= 2 { 0.63 } else { 0.26 };
            let angle = if i % 2 == 0 { -magnitude } else { magnitude };
            let (sin, cos) = angle.sin_cos();
            let n2 = n * cos + v * sin;
            let v2 = u.cross(n2);
            let motif = if types[i] { B } else { A };
            let children = if types[i] { TYPES_B } else { TYPES_A };
            for (j, (x, y)) in motif.into_iter().enumerate() {
                next.push(
                    a + length * (u * f64::from(x) / 14. + n2 * f64::from(y) * 3f64.sqrt() / 14.),
                );
                normals.push(v2);
                child_types.push(children[j]);
            }
        }
        next.push(*points.last().unwrap());
        points = next;
        frames = normals;
        types = child_types;
    }
    points
}
fn compile_trajectory(preset: TrajectoryPreset) -> Curve {
    use glam::DVec3 as V;
    let raw = trajectory_vertices(preset);
    let lo = raw.iter().copied().fold(V::splat(f64::INFINITY), V::min);
    let hi = raw
        .iter()
        .copied()
        .fold(V::splat(f64::NEG_INFINITY), V::max);
    let center = (lo + hi) * 0.5;
    let radius = raw
        .iter()
        .map(|p| (*p - center).length())
        .fold(0., f64::max);
    let points = raw
        .into_iter()
        .map(|p| ((p - center) * (RADIUS / radius)).as_vec3())
        .collect();
    Curve {
        points,
        arc: Vec::new(),
        open: true,
        xy_upright: false,
        recurrence_steps: Some(preset.count() / preset.spans()),
        fractal: true,
        context_stride: TRAJECTORY_CONTEXT,
        context_levels: Vec::new(),
        trajectory_spans: preset.spans(),
        preview_phases: Vec::new(),
        mesh_forward: Vec::new(),
        mesh_inverse: Vec::new(),
        source_error: 0.,
        attractor_preview: None,
    }
}
pub(crate) const TRAJECTORY_CONTEXT: usize = 16;
fn fractal_vertices(kind: FractalKind, depth: usize) -> Vec<[f64; 2]> {
    match kind {
        FractalKind::KochSnowflake => {
            let root3 = 3f64.sqrt();
            let mut p = vec![[0., 0.], [1., 0.], [0.5, root3 / 2.], [0., 0.]];
            for _ in 0..depth {
                let mut next = Vec::with_capacity((p.len() - 1) * 4 + 1);
                for edge in p.windows(2) {
                    let a = edge[0];
                    let b = edge[1];
                    let d = [(b[0] - a[0]) / 3., (b[1] - a[1]) / 3.];
                    let q = [a[0] + d[0], a[1] + d[1]];
                    let r = [a[0] + 2. * d[0], a[1] + 2. * d[1]];
                    next.extend([
                        a,
                        q,
                        [
                            q[0] + 0.5 * d[0] + root3 * 0.5 * d[1],
                            q[1] - root3 * 0.5 * d[0] + 0.5 * d[1],
                        ],
                        r,
                    ]);
                }
                next.push(*p.last().unwrap());
                p = next;
            }
            p
        }
        FractalKind::HeighwayDragon => {
            let mut turns: Vec<i8> = Vec::with_capacity((1usize << depth) - 1);
            for _ in 0..depth {
                let n = turns.len();
                turns.push(1);
                for i in (0..n).rev() {
                    turns.push(-turns[i]);
                }
            }
            let mut dir = [1i32, 0];
            let mut pos = [0i32, 0];
            let mut points = Vec::with_capacity(turns.len() + 2);
            points.push([0., 0.]);
            for i in 0..=turns.len() {
                pos[0] += dir[0];
                pos[1] += dir[1];
                points.push([f64::from(pos[0]), f64::from(pos[1])]);
                if let Some(&turn) = turns.get(i) {
                    dir = [-i32::from(turn) * dir[1], i32::from(turn) * dir[0]];
                }
            }
            points
        }
        FractalKind::SpatialKoch | FractalKind::SpatialDragon => unreachable!(),
    }
}
/// Three-dimensional recursive curves retain exact child edges and a bounded
/// number of vertices. Recursion changes the plane of the next smaller fold.
fn spatial_vertices(kind: FractalKind, depth: usize) -> Vec<Vec3> {
    match kind {
        FractalKind::SpatialKoch => {
            let mut points = vec![
                Vec3::ZERO,
                Vec3::X,
                Vec3::new(0.5, 3f32.sqrt() * 0.5, 0.),
                Vec3::ZERO,
            ];
            for level in 0..depth {
                let mut next = Vec::with_capacity((points.len() - 1) * 4 + 1);
                for (i, edge) in points.windows(2).enumerate() {
                    let a = edge[0];
                    let d = (edge[1] - a) / 3.;
                    let axis = [Vec3::X, Vec3::Y, Vec3::Z][(i + level) % 3];
                    let perpendicular = d.cross(axis);
                    let normal = if perpendicular.length_squared() > d.length_squared() * 0.01 {
                        perpendicular.normalize()
                    } else {
                        d.cross([Vec3::Y, Vec3::Z, Vec3::X][(i + level) % 3])
                            .normalize()
                    };
                    let q = a + d;
                    let r = a + 2. * d;
                    next.extend([
                        a,
                        q,
                        q + 0.5 * d + normal * (d.length() * 3f32.sqrt() * 0.5),
                        r,
                    ]);
                }
                next.push(*points.last().unwrap());
                points = next;
            }
            points
        }
        FractalKind::SpatialDragon => {
            let mut points = vec![Vec3::ZERO, Vec3::X];
            for level in 0..depth {
                let end = *points.last().unwrap();
                // Fold a congruent reversed copy about the endpoint in a
                // different coordinate plane at each scale.
                let guides = [Vec3::Z, Vec3::Y, Vec3::X];
                let axis = (0..3)
                    .map(|k| end.cross(guides[(level + k) % 3]))
                    .find(|v| v.length_squared() > end.length_squared() * 0.01)
                    .expect("nonzero chord has a perpendicular guide")
                    .normalize();
                let n = points.len();
                points.reserve(n - 1);
                for i in (0..n - 1).rev() {
                    let v = points[i] - end;
                    // A right-angle rotation around the perpendicular fold axis.
                    points.push(end + axis.cross(v) + axis * axis.dot(v));
                }
            }
            points
        }
        _ => unreachable!(),
    }
}
fn compile_fractal(f: &Formula) -> Result<Curve, String> {
    let (definition, depth) = f.validate_fractal()?;
    let points: Vec<Vec3> = match definition.kind {
        FractalKind::SpatialKoch | FractalKind::SpatialDragon => {
            let raw = spatial_vertices(definition.kind, depth);
            let lo = raw
                .iter()
                .copied()
                .fold(Vec3::splat(f32::INFINITY), Vec3::min);
            let hi = raw
                .iter()
                .copied()
                .fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max);
            let center = (lo + hi) * 0.5;
            let radius = raw
                .iter()
                .map(|p| (*p - center).length())
                .fold(0., f32::max);
            raw.into_iter()
                .map(|p| (p - center) * (RADIUS as f32 / radius))
                .collect()
        }
        _ => {
            let raw = fractal_vertices(definition.kind, depth);
            let mut lo = [f64::INFINITY; 2];
            let mut hi = [f64::NEG_INFINITY; 2];
            for p in &raw {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            let center = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
            let radius = raw
                .iter()
                .map(|p| (p[0] - center[0]).hypot(p[1] - center[1]))
                .fold(0., f64::max);
            raw.iter()
                .map(|p| {
                    Vec3::new(
                        ((p[0] - center[0]) * RADIUS / radius) as f32,
                        ((p[1] - center[1]) * RADIUS / radius) as f32,
                        0.,
                    )
                })
                .collect()
        }
    };
    debug_assert_eq!(points.len() - 1, definition.kind.edges(depth));
    // Both traverse exact consecutive edges then retrace (the snowflake's first
    // and last point coincide); no closing chord or smooth interpolation.
    Ok(Curve {
        // A discrete curve samples points directly; no duplicate arc atlas.
        arc: Vec::new(),
        points,
        open: true,
        xy_upright: false,
        recurrence_steps: Some(definition.kind.edges(depth)),
        fractal: true,
        context_stride: match (f.name.as_str(), definition.kind) {
            ("Koch snowflake", FractalKind::SpatialKoch) => 4,
            ("Heighway dragon", FractalKind::SpatialDragon) => 2,
            _ => 0,
        },
        context_levels: Vec::new(),
        trajectory_spans: 1,
        preview_phases: Vec::new(),
        mesh_forward: Vec::new(),
        mesh_inverse: Vec::new(),
        source_error: 0.,
        attractor_preview: None,
    })
}
/// Only the explicitly supported iterative map; no evaluated user expressions.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Recurrence {
    pub kind: RecurrenceKind,
    pub a: String,
    pub b: String,
    pub x0: String,
    pub y0: String,
    pub iterations: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum RecurrenceKind {
    #[serde(rename = "sin-cos-map")]
    SinCosMap,
    #[serde(rename = "recursive-nebula")]
    RecursiveNebula,
    #[serde(rename = "thomas-flow")]
    ThomasFlow,
    #[serde(rename = "three-body-orbit")]
    ThreeBodyOrbit,
}
impl RecurrenceKind {
    pub fn spatial(&self) -> bool {
        *self != Self::SinCosMap
    }
    pub fn title(&self) -> &'static str {
        match self {
            Self::SinCosMap => "Sin-Cos Map",
            Self::RecursiveNebula => "Recursive Nebula",
            Self::ThomasFlow => "Thomas attractor",
            Self::ThreeBodyOrbit => "Three-body orbit",
        }
    }
    pub fn mathematical_caption(&self) -> &'static str {
        match self {
            Self::SinCosMap => "2D discrete map",
            Self::RecursiveNebula => "Four recursive nested helix scales",
            Self::ThomasFlow => "x′ = sin(y) − 0.208186 x (cyclic)",
            Self::ThreeBodyOrbit => "Newtonian gravity, one of three bodies",
        }
    }
}
pub(crate) struct MapParameters {
    pub a: f64,
    pub b: f64,
    pub x0: f64,
    pub y0: f64,
    pub iterations: usize,
}
impl Recurrence {
    pub fn validate_spatial(&self) -> Result<(), String> {
        if !self.kind.spatial()
            || self.iterations != "16384"
            || [&self.a, &self.b, &self.x0, &self.y0]
                .iter()
                .any(|s| !s.is_empty())
        {
            return Err("Spatial dynamics use a fixed, bounded 16384-step preset.".into());
        }
        Ok(())
    }
    pub(crate) fn parameters(&self) -> Result<MapParameters, String> {
        if self.kind.spatial() {
            return Err("This is a fixed spatial trajectory, not the 2D map.".into());
        }
        fn number(s: &str, max: f64, name: &str) -> Result<f64, String> {
            let v = s.trim();
            if v.len() > 24 {
                return Err(format!("{name}: use a finite decimal value."));
            }
            let n = v
                .parse::<f64>()
                .map_err(|_| format!("{name}: use a finite decimal value."))?;
            if !n.is_finite() || n.abs() > max {
                return Err(format!("{name}: use a value between {} and {max}.", -max));
            }
            Ok(n)
        }
        let iterations = self
            .iterations
            .trim()
            .parse::<usize>()
            .map_err(|_| "Iterations: enter an integer from 32 to 2048.")?;
        if !(32..=2048).contains(&iterations) || self.iterations.len() > 8 {
            return Err("Iterations: enter an integer from 32 to 2048.".into());
        }
        Ok(MapParameters {
            a: number(&self.a, 100., "a")?,
            b: number(&self.b, 100., "b")?,
            x0: number(&self.x0, 10., "x0")?,
            y0: number(&self.y0, 10., "y0")?,
            iterations,
        })
    }
}
fn map_step(x: f64, y: f64, a: f64, b: f64) -> (f64, f64) {
    // Both right-hand sides use the same old pair (x_n,y_n).
    ((x * x - y * y + a).sin(), (2. * x * y + b).cos())
}
fn map_points(p: &MapParameters) -> Vec<[f64; 3]> {
    let mut result = Vec::with_capacity(p.iterations + 1);
    let mut x = p.x0;
    let mut y = p.y0;
    result.push([x, y, 0.]);
    for _ in 0..p.iterations {
        (x, y) = map_step(x, y, p.a, p.b);
        result.push([x, y, 0.]);
    }
    result
}
fn compile_recurrence(r: &Recurrence, include_context: bool) -> Result<Curve, String> {
    if r.kind.spatial() {
        return compile_spatial_trajectory(r, include_context);
    }
    let p = r.parameters()?;
    let raw = map_points(&p);
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for point in &raw {
        for k in 0..2 {
            lo[k] = lo[k].min(point[k]);
            hi[k] = hi[k].max(point[k]);
        }
    }
    let center = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
    let radius = raw
        .iter()
        .map(|p| (p[0] - center[0]).hypot(p[1] - center[1]))
        .fold(0., f64::max);
    if radius < 1e-8 {
        return Err("The iteration does not move; choose different parameters.".into());
    }
    let points: Vec<Vec3> = raw
        .iter()
        .map(|p| {
            Vec3::new(
                ((p[0] - center[0]) * RADIUS / radius) as f32,
                ((p[1] - center[1]) * RADIUS / radius) as f32,
                0.,
            )
        })
        .collect();
    // Exact ordered samples. Only the displayed traversal interpolates linearly
    // between adjacent samples, then retraces at the endpoint without an invented closing edge.
    Ok(Curve {
        arc: points.clone(),
        points,
        open: true,
        xy_upright: false,
        recurrence_steps: Some(p.iterations),
        fractal: false,
        context_stride: 0,
        context_levels: Vec::new(),
        trajectory_spans: 1,
        preview_phases: Vec::new(),
        mesh_forward: Vec::new(),
        mesh_inverse: Vec::new(),
        source_error: 0.,
        attractor_preview: None,
    })
}
// Eight history windows of 2048 exact source edges; the GPU always sees
// only its existing 720-phase rolling history. Playback is a bounded,
// reversible numerical atlas, not a claim of infinite geometry.
const SPATIAL_STEPS: usize = 16384;
const SPATIAL_WINDOWS: usize = 8;
fn recursive_nebula(include_context: bool) -> (Vec<glam::DVec3>, Vec<Vec<glam::DVec3>>) {
    use glam::DVec3;
    let radius = |t: f64| 0.35 + 0.65 * (2. * (t - 1.)).exp();
    let mut path = (0..=SPATIAL_STEPS)
        .map(|i| {
            let t = i as f64 / SPATIAL_STEPS as f64;
            let (sin, cos) = (48. * PI * t).sin_cos();
            DVec3::new(radius(t) * cos, radius(t) * sin, 2.4 * (t - 0.5))
        })
        .collect::<Vec<_>>();
    let mut context = Vec::new();
    if include_context {
        context.push(path.iter().step_by(4).copied().collect());
    }
    let mut next = Vec::with_capacity(path.len());
    let mut turns = 24.;
    let mut amplitude = 0.29;
    // A helix around a helix around a helix: each child winds three
    // times per parent turn and has 0.44 of the parent's amplitude.
    // Parallel-transport the transverse frame along the previous level
    // instead of rotating about a fixed axis or introducing corner flips.
    for level in 0..3 {
        turns *= 3.;
        let mut normal = DVec3::ZERO;
        for i in 0..path.len() {
            let tangent =
                (path[(i + 1).min(SPATIAL_STEPS)] - path[i.saturating_sub(1)]).normalize_or_zero();
            let transported = normal - tangent * normal.dot(tangent);
            normal = if transported.length_squared() > 1e-12 {
                transported.normalize()
            } else {
                let guide = if tangent.z.abs() < 0.9 {
                    DVec3::Z
                } else {
                    DVec3::X
                };
                tangent.cross(guide).normalize_or_zero()
            };
            let binormal = tangent.cross(normal);
            let t = i as f64 / SPATIAL_STEPS as f64;
            let (sin, cos) = (2. * PI * turns * t + f64::from(level) * 0.73).sin_cos();
            next.push(path[i] + amplitude * radius(t) * (normal * cos + binormal * sin));
        }
        std::mem::swap(&mut path, &mut next);
        if level == 0 && include_context {
            context.push(path.iter().step_by(4).copied().collect());
        }
        next.clear();
        amplitude *= 0.44;
    }
    (path, context)
}
fn thomas_step(p: glam::DVec3, dt: f64) -> glam::DVec3 {
    use glam::DVec3;
    let rhs = |v: DVec3| DVec3::new(v.y.sin(), v.z.sin(), v.x.sin()) - 0.208186 * v;
    let a = rhs(p);
    let b = rhs(p + a * (dt * 0.5));
    let c = rhs(p + b * (dt * 0.5));
    let d = rhs(p + c * dt);
    p + (a + 2. * b + 2. * c + d) * (dt / 6.)
}
const MASSES: [f64; 3] = [0.9, 1.1, 1.4];
type Bodies = [glam::DVec3; 3];
fn initial_three_body() -> (Bodies, Bodies) {
    use glam::DVec3;
    let m = MASSES[0] + MASSES[1];
    let total = m + MASSES[2];
    let inner = DVec3::X;
    let inner_v = DVec3::Y * m.sqrt();
    let inclination = 0.65_f64;
    let outer = DVec3::new(0., inclination.cos(), inclination.sin()) * 4.8;
    let outer_v = -DVec3::X * (total / 4.8).sqrt();
    let center = -outer * (MASSES[2] / total);
    let center_v = -outer_v * (MASSES[2] / total);
    (
        [
            center - inner * (MASSES[1] / m),
            center + inner * (MASSES[0] / m),
            outer * (m / total),
        ],
        [
            center_v - inner_v * (MASSES[1] / m),
            center_v + inner_v * (MASSES[0] / m),
            outer_v * (m / total),
        ],
    )
}
fn accelerations(p: Bodies) -> Result<Bodies, String> {
    let mut a = [glam::DVec3::ZERO; 3];
    for i in 0..3 {
        for j in i + 1..3 {
            let d = p[j] - p[i];
            let length = d.length();
            if !length.is_finite() || length < 0.05 {
                return Err("Three-body preset encountered a near collision.".into());
            }
            let direction = d / (length * length * length);
            a[i] += direction * MASSES[j];
            a[j] -= direction * MASSES[i];
        }
    }
    Ok(a)
}
fn three_body_step(p: &mut Bodies, v: &mut Bodies, dt: f64) -> Result<(), String> {
    // Velocity Verlet, equal-and-opposite pair forces, G = 1. No artificial
    // softening, collision teleport, or invented third-axis wobble.
    let a = accelerations(*p)?;
    for i in 0..3 {
        v[i] += a[i] * (dt * 0.5);
        p[i] += v[i] * dt;
    }
    let a = accelerations(*p)?;
    for i in 0..3 {
        v[i] += a[i] * (dt * 0.5);
    }
    Ok(())
}
fn compile_spatial_trajectory(r: &Recurrence, include_context: bool) -> Result<Curve, String> {
    r.validate_spatial()?;
    use glam::DVec3;
    let mut raw = Vec::with_capacity(SPATIAL_STEPS + 1);
    let mut context_raw = Vec::new();
    match r.kind {
        RecurrenceKind::RecursiveNebula => {
            (raw, context_raw) = recursive_nebula(include_context);
        }
        RecurrenceKind::ThomasFlow => {
            let mut p = DVec3::new(0.1, 0.02, 0.03);
            for _ in 0..2400 {
                p = thomas_step(p, 0.05);
            }
            raw.push(p);
            for _ in 0..SPATIAL_STEPS {
                p = thomas_step(p, 0.05);
                raw.push(p);
            }
        }
        RecurrenceKind::ThreeBodyOrbit => {
            let (mut p, mut v) = initial_three_body();
            raw.push(p[0]);
            for _ in 0..SPATIAL_STEPS {
                for _ in 0..4 {
                    three_body_step(&mut p, &mut v, 0.01)?;
                }
                raw.push(p[0]); // physically coupled body 1, same one-head renderer
            }
        }
        RecurrenceKind::SinCosMap => unreachable!(),
    }
    // Ease playback velocity at the two finite endpoints without changing
    // the rolling geometry grid or inventing a connecting chord. Resample
    // only 256 source edges at each end in-place in the safe direction.
    const EASE: usize = 256;
    let ease = |i: usize| {
        let t = i as f64 / EASE as f64;
        t * t * (2. - t) * EASE as f64
    };
    for i in (1..EASE).rev() {
        let t = ease(i);
        let j = t.floor() as usize;
        raw[i] = raw[j].lerp(raw[j + 1], t - j as f64);
    }
    for i in 1..EASE {
        let index = SPATIAL_STEPS - EASE + i;
        let t = SPATIAL_STEPS as f64 - ease(SPATIAL_STEPS - index);
        let j = t.floor() as usize;
        raw[index] = raw[j].lerp(raw[(j + 1).min(SPATIAL_STEPS)], t - j as f64);
    }
    let lo = raw
        .iter()
        .copied()
        .fold(DVec3::splat(f64::INFINITY), DVec3::min);
    let hi = raw
        .iter()
        .copied()
        .fold(DVec3::splat(f64::NEG_INFINITY), DVec3::max);
    let center = (lo + hi) * 0.5;
    let radius = raw.iter().map(|p| p.distance(center)).fold(0., f64::max);
    if !radius.is_finite() || radius < 1e-8 || raw.iter().any(|p| !p.is_finite()) {
        return Err("Spatial trajectory escaped its finite numerical envelope.".into());
    }
    let points = raw
        .into_iter()
        .map(|p| ((p - center) * (RADIUS / radius)).as_vec3())
        .collect();
    Ok(Curve {
        points,
        arc: Vec::new(),
        open: true,
        xy_upright: false,
        recurrence_steps: Some(SPATIAL_STEPS / SPATIAL_WINDOWS),
        fractal: r.kind == RecurrenceKind::RecursiveNebula,
        context_stride: if include_context { 8 } else { 0 },
        context_levels: context_raw
            .into_iter()
            .map(|level: Vec<DVec3>| {
                level
                    .into_iter()
                    .map(|p| ((p - center) * (RADIUS / radius)).as_vec3())
                    .collect()
            })
            .collect(),
        trajectory_spans: SPATIAL_WINDOWS,
        preview_phases: Vec::new(),
        mesh_forward: Vec::new(),
        mesh_inverse: Vec::new(),
        source_error: 0.,
        attractor_preview: None,
    })
}
#[derive(Clone, Debug)]
pub struct Curve {
    pub points: Vec<Vec3>,
    pub arc: Vec<Vec3>,
    pub open: bool,
    pub xy_upright: bool,
    pub recurrence_steps: Option<usize>,
    pub fractal: bool,
    pub(crate) context_stride: usize,
    pub(crate) context_levels: Vec<Vec<Vec3>>,
    trajectory_spans: usize,
    preview_phases: Vec<f32>,
    mesh_forward: Vec<f32>,
    mesh_inverse: Vec<f32>,
    source_error: f32,
    pub(crate) attractor_preview:
        Option<std::sync::Arc<std::sync::Mutex<changing_attractor::Preview>>>,
}
impl Curve {
    pub fn is_changing_attractor(&self) -> bool {
        self.attractor_preview.is_some()
    }
    pub fn spatial_discrete(&self) -> bool {
        self.fractal || self.trajectory_spans > 1
    }
    pub fn phase_period(&self) -> f64 {
        1440. * self.trajectory_spans as f64
    }
    // A curvature-weighted grid redistributes the existing GPU vertex budget
    // along the genuine world curve. Mapping remains strictly monotone and
    // periodic; animation phase, world geometry, colours and history are not warped.
    fn build_mesh_warp(&mut self) {
        const N: usize = STEPS * 4;
        let mut cumulative = Vec::with_capacity(N + 1);
        cumulative.push(0.0f64);
        for i in 0..N {
            let q = (i as f32 + 0.5) / 4.;
            let a = self.base_point(q - 0.60);
            let b = self.base_point(q + 0.60);
            let m = self.base_point(q);
            let d = b - a;
            let u = (m - a).dot(d) / d.length_squared().max(1e-12);
            let error = m.distance(a + d * u.clamp(0., 1.));
            // Chord error is quadratic in step length; directly allocate the
            // square root of the local deviation, with a conservative bound.
            let weight = (error / 0.00055).sqrt().clamp(1., 10.);
            cumulative.push(cumulative.last().unwrap() + f64::from(weight));
        }
        let total = *cumulative.last().unwrap();
        if total <= N as f64 * 1.00001 {
            return;
        }
        self.mesh_forward = cumulative
            .iter()
            .map(|x| (x * 720. / total) as f32)
            .collect();
        self.mesh_inverse = Vec::with_capacity(N + 1);
        let mut j = 0;
        for i in 0..=N {
            let u = i as f64 * total / N as f64;
            while j + 1 < N && cumulative[j + 1] < u {
                j += 1;
            }
            let f = (u - cumulative[j]) / (cumulative[j + 1] - cumulative[j]);
            self.mesh_inverse
                .push(((j as f64 + f) * 720. / N as f64) as f32);
        }
        self.mesh_forward[N] = 720.;
        self.mesh_inverse[N] = 720.;
    }
    pub fn has_mesh_warp(&self) -> bool {
        !self.mesh_inverse.is_empty()
    }
    fn map_mesh(&self, q: f64, table: &[f32]) -> f64 {
        if table.is_empty() {
            return q;
        }
        let period = if self.open { 1440. } else { 720. };
        let turns = (q / period).floor();
        let r = q - turns * period;
        let flip = self.open && r > 720.;
        let m = if flip { 1440. - r } else { r };
        let i = (m * (table.len() - 1) as f64 / 720.).min((table.len() - 1) as f64);
        let k = (i.floor() as usize).min(table.len() - 2);
        let t = i - k as f64;
        let mapped = f64::from(table[k]) * (1. - t) + f64::from(table[k + 1]) * t;
        turns * period + if flip { 1440. - mapped } else { mapped }
    }
    pub fn mesh_phase(&self, coordinate: f64) -> f64 {
        self.map_mesh(coordinate, &self.mesh_inverse)
    }
    pub fn mesh_coordinate(&self, phase: f64) -> f64 {
        if self.mesh_inverse.is_empty() {
            return phase;
        }
        let period = if self.open { 1440. } else { 720. };
        let turns = (phase / period).floor();
        let r = phase - turns * period;
        let flip = self.open && r > 720.;
        let m = if flip { 1440. - r } else { r };
        let n = self.mesh_inverse.len() - 1;
        let x = m * n as f64 / 720.;
        let i = (x.floor() as usize).min(n - 1);
        let t = x - i as f64;
        let approx =
            f64::from(self.mesh_forward[i]) * (1. - t) + f64::from(self.mesh_forward[i + 1]) * t;
        let mut j = ((approx * n as f64 / 720.).floor() as usize).min(n - 1);
        while j + 1 < n && f64::from(self.mesh_inverse[j + 1]) < m {
            j += 1;
        }
        while j > 0 && f64::from(self.mesh_inverse[j]) > m {
            j -= 1;
        }
        let a = f64::from(self.mesh_inverse[j]);
        let b = f64::from(self.mesh_inverse[j + 1]);
        let u = (j as f64 + (m - a) / (b - a)) * 720. / n as f64;
        turns * period + if flip { 1440. - u } else { u }
    }
    fn nominal_phase(&self, phase: f32) -> f32 {
        let u = phase.rem_euclid(1440.);
        let mut m = if self.open {
            u.min(1440. - u)
        } else {
            u % 720.
        };
        if self.open {
            let ease = |v: f32| v * v * (2. - v / 8.) / 8.;
            if m < 8. {
                m = ease(m)
            } else if m > 712. {
                m = 720. - ease(720. - m)
            }
        }
        m
    }
    /// Same nominal arc phase as the central path, but on the exact static
    /// decimated polyline drawn in the miniature previews. No scene wobble;
    /// each phase maps to one of the displayed segments in O(log n).
    pub fn preview_point(&self, phase: f64) -> Vec3 {
        if let Some(p) = &self.attractor_preview {
            let p = p.lock().unwrap();
            return if p.generation == 0 {
                *self.points.last().unwrap()
            } else {
                p.head
            };
        }

        if self.recurrence_steps.is_some() {
            return self.map_display_point(phase);
        }
        let m = self.nominal_phase(phase.rem_euclid(1440.) as f32);
        let last = self.preview_phases.len() - 1;
        let i = self
            .preview_phases
            .partition_point(|p| *p <= m)
            .saturating_sub(1)
            .min(last - 1);
        let before = self.preview_phases[i];
        let after = self.preview_phases[i + 1];
        let t = if after > before {
            ((m - before) / (after - before)).clamp(0., 1.)
        } else {
            1.
        };
        self.points[i * 2].lerp(self.points[(i + 1) * 2], t)
    }
    pub fn base_point(&self, phase: f32) -> Vec3 {
        if self.recurrence_steps.is_some() {
            return self.map_display_point(f64::from(phase));
        }
        let m = self.nominal_phase(phase);
        let arc_steps = self.arc.len() - 1;
        let sample = m * arc_steps as f32 / STEPS as f32;
        let i = (sample.floor() as usize).min(arc_steps - 1);
        let t = sample - i as f32;
        let lookup = |j: isize| {
            let k = if self.open {
                j.clamp(0, arc_steps as isize)
            } else {
                j.rem_euclid(arc_steps as isize)
            };
            self.arc[k as usize]
        };
        let a = lookup(i as isize - 1);
        let b = lookup(i as isize);
        let c = lookup(i as isize + 1);
        let d = lookup(i as isize + 2);
        // Catmull-Rom: shared C1 interpolation, including the closed seam.
        let v = (c - a) * 0.5;
        let w = (d - b) * 0.5;
        b + t * (v + t * (3. * (c - b) - 2. * v - w + t * (2. * (b - c) + v + w)))
    }
    fn map_display_point(&self, phase: f64) -> Vec3 {
        let n = self.recurrence_steps.expect("recurrence point");
        let period = self.phase_period();
        let u = phase.rem_euclid(period);
        let index = u.min(period - u) * n as f64 / 720.;
        let n = n * self.trajectory_spans;
        let i = (index.floor() as usize).min(n - 1);
        self.points[i].lerp(self.points[i + 1], (index - i as f64) as f32)
    }
    /// Local ancestor orientation for the new densely recursive curves.
    /// A fixed number of exact source vertices, smoothed across adjacent
    /// parent cells; keeps Chase oblique rather than looking down a fine line.
    pub(crate) fn trajectory_normal(&self, phase: f64, fallback: Vec3) -> Option<Vec3> {
        if self.context_stride != TRAJECTORY_CONTEXT {
            return None;
        }
        let count = self.points.len() - 1;
        let (stride, children) = if count.is_power_of_two() {
            (64, 2)
        } else {
            (49, 7)
        };
        let n = self.recurrence_steps?;
        let period = self.phase_period();
        let t = phase.rem_euclid(period);
        let index = t.min(period - t) * n as f64 / 720.;
        let blocks = count.div_ceil(stride);
        let u = (index / stride as f64 - 0.5).clamp(0., (blocks - 1) as f64);
        let block = u.floor() as usize;
        let frac = (u - block as f64) as f32;
        let normal = |b: usize| {
            let a = b * stride;
            let e = (a + stride).min(count);
            let m = (a + (e - a) / children).max(a + 1);
            let mut v = (self.points[m] - self.points[a])
                .cross(self.points[e] - self.points[a])
                .normalize_or_zero();
            if v.dot(fallback) < 0. {
                v = -v;
            }
            v
        };
        let a = normal(block);
        let b = normal((block + 1).min(blocks - 1));
        let w = frac * frac * (3. - 2. * frac);
        Some(a.lerp(b, w).normalize_or_zero())
    }
    pub fn track(&self, phase: impl Into<f64>) -> Vec3 {
        let q = phase.into();
        if self.is_changing_attractor() {
            return self.preview_point(q);
        }
        if self.recurrence_steps.is_some() {
            return self.map_display_point(q);
        }
        let t = q * std::f64::consts::PI / 360.;
        let a = t * 2_f64.sqrt() / 5.;
        let b = t * 3_f64.sqrt() / 7.;
        let r = (1. + 0.065 * a.cos()) as f32;
        // Reduce the repeating phase in f64 before converting lookup
        // coordinates; do not quantize animation after hours of uptime.
        let p = self.base_point(q.rem_euclid(1440.) as f32);
        Vec3::new(
            r * p.x + (0.105 * b.sin()) as f32,
            r * p.y + (0.105 * b.cos()) as f32,
            p.z + (0.21 * a.sin()) as f32,
        )
    }
}
#[derive(Clone, Debug, PartialEq)]
enum Token {
    Num(f64),
    Word(String),
    Char(char),
}
#[derive(Clone, Debug)]
pub(crate) enum Expr {
    Number(f64),
    Pi,
    T,
    Neg(Box<Expr>),
    Function(String, Box<Expr>),
    Binary(char, Box<Expr>, Box<Expr>),
}
impl Expr {
    fn eval(&self, t: f64) -> f64 {
        match self {
            Self::Number(n) => *n,
            Self::Pi => PI,
            Self::T => t,
            Self::Neg(a) => -a.eval(t),
            Self::Function(f, a) => {
                let v = a.eval(t);
                match f.as_str() {
                    "sin" => v.sin(),
                    "cos" => v.cos(),
                    "abs" => v.abs(),
                    "sqrt" => v.sqrt(),
                    _ => f64::NAN,
                }
            }
            Self::Binary(op, a, b) => {
                let x = a.eval(t);
                let y = b.eval(t);
                match op {
                    '+' => x + y,
                    '-' => x - y,
                    '*' => x * y,
                    '/' => x / y,
                    '^' => x.powf(y),
                    _ => f64::NAN,
                }
            }
        }
    }
}
struct Parser {
    tokens: Vec<Token>,
    i: usize,
    variable: bool,
}
impl Parser {
    fn take(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.i)?.clone();
        self.i += 1;
        Some(t)
    }
    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.take() == Some(Token::Char(c)) {
            Ok(())
        } else {
            Err(format!("Expected {c}"))
        }
    }
    fn read(&mut self, min: i32) -> Result<Expr, String> {
        let mut a = match self.take() {
            Some(Token::Num(n)) => Expr::Number(n),
            Some(Token::Word(w)) if w == "t" && self.variable => Expr::T,
            Some(Token::Word(w)) if w == "pi" => Expr::Pi,
            Some(Token::Char('-')) => Expr::Neg(Box::new(self.read(3)?)),
            Some(Token::Char('(')) => {
                let v = self.read(0)?;
                self.expect(')')?;
                v
            }
            Some(Token::Word(w)) if ["sin", "cos", "abs", "sqrt"].contains(&w.as_str()) => {
                self.expect('(')?;
                let v = self.read(0)?;
                self.expect(')')?;
                Expr::Function(w, Box::new(v))
            }
            _ => return Err("Use t, pi, sin, cos, abs, sqrt and arithmetic.".into()),
        };
        loop {
            let (op, precedence) = match self.tokens.get(self.i) {
                Some(Token::Char(c @ ('+' | '-'))) => (*c, 1),
                Some(Token::Char(c @ ('*' | '/'))) => (*c, 2),
                Some(Token::Char('^')) => ('^', 3),
                _ => break,
            };
            if precedence < min {
                break;
            }
            self.i += 1;
            let b = self.read(precedence + if precedence == 3 { 0 } else { 1 })?;
            a = Expr::Binary(op, Box::new(a), Box::new(b));
        }
        Ok(a)
    }
}
pub(crate) fn expression(s: &str, variable: bool) -> Result<Expr, String> {
    if s.chars().count() > 120 {
        return Err("Use up to 120 characters.".into());
    }
    let normalized = s.to_lowercase().replace('π', "pi").replace('−', "-");
    let v: Vec<char> = normalized.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let c = v[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < v.len() && v[i].is_ascii_digit() {
                i += 1
            }
            if i + 1 < v.len() && v[i] == '.' && v[i + 1].is_ascii_digit() {
                i += 1;
                while i < v.len() && v[i].is_ascii_digit() {
                    i += 1
                }
            }
            let n = v[start..i]
                .iter()
                .collect::<String>()
                .parse::<f64>()
                .map_err(|_| "Invalid number")?;
            tokens.push(Token::Num(n));
        } else if c.is_ascii_lowercase() {
            let start = i;
            i += 1;
            while i < v.len() && v[i].is_ascii_lowercase() {
                i += 1
            }
            tokens.push(Token::Word(v[start..i].iter().collect()));
        } else {
            tokens.push(Token::Char(c));
            i += 1
        }
    }
    let mut parser = Parser {
        tokens,
        i: 0,
        variable,
    };
    let expr = parser.read(0)?;
    if parser.i != parser.tokens.len() {
        return Err("Check operators. Use * for multiplication.".into());
    }
    Ok(expr)
}
pub fn compile(formula: &Formula) -> Result<Curve, String> {
    let coarse = compile_resolution(formula, BASE_ARC_STEPS)?;
    // Dense source evaluation only where measured parameter-space chord
    // deviation warrants it; regular curves already meet the source error
    // threshold. The adaptive render mesh is independent of this decision.
    if coarse.recurrence_steps.is_none() && coarse.source_error > 0.0005 {
        // Extremely tight mathematical features (e.g. the tree star) need
        // additional source fidelity at 64×; GPU ring bound is unchanged.
        compile_resolution(formula, ARC_STEPS * 2)
    } else if coarse.recurrence_steps.is_none() && coarse.source_error > 0.000035 {
        compile_resolution(formula, ARC_STEPS)
    } else {
        Ok(coarse)
    }
}
pub(crate) fn compile_resolution(formula: &Formula, arc_steps: usize) -> Result<Curve, String> {
    if formula.name.trim().is_empty() || formula.name.chars().count() > 42 {
        return Err("Enter a name (1–42 characters).".into());
    }
    if let Some(preset) = formula.trajectory_preset() {
        return Ok(compile_trajectory(preset));
    }
    if formula.fractal.is_some() {
        return compile_fractal(formula);
    }
    if let Some(recurrence) = &formula.recurrence {
        if [
            &formula.x,
            &formula.y,
            &formula.z,
            &formula.from,
            &formula.to,
        ]
        .iter()
        .any(|s| !s.is_empty())
        {
            return Err("Choose either a parametric formula or a recurrence, not both.".into());
        }
        let include_context = formula.name == "Recursive Nebula"
            && recurrence.kind == RecurrenceKind::RecursiveNebula;
        let mut curve = compile_recurrence(recurrence, include_context)?;
        if formula.is_changing_attractor() {
            curve.points = changing_attractor::initial_preview();
            curve.arc = curve.points.clone();
            curve.attractor_preview = Some(std::sync::Arc::new(std::sync::Mutex::new(
                changing_attractor::Preview::default(),
            )));
        }
        return Ok(curve);
    }
    let from = expression(&formula.from, false)?.eval(0.);
    let to = expression(&formula.to, false)?.eval(0.);
    if !(to > from && from >= -10_000. && to <= 10_000.) {
        return Err("Check the parameter range.".into());
    }
    let expr = [
        expression(&formula.x, true)?,
        expression(&formula.y, true)?,
        expression(&formula.z, true)?,
    ];
    let mut pts = Vec::with_capacity(arc_steps + 1);
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for i in 0..=arc_steps {
        let t = from + (to - from) * i as f64 / arc_steps as f64;
        let p = expr.each_ref().map(|e| e.eval(t));
        for k in 0..3 {
            if !p[k].is_finite() || p[k].abs() >= 1e6 {
                return Err("Invalid value on this interval.".into());
            }
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
        pts.push(p);
    }
    let mid = std::array::from_fn::<_, 3, _>(|k| (min[k] + max[k]) / 2.);
    let norm = |p: [f64; 3]| {
        ((p[0] - mid[0]).powi(2) + (p[1] - mid[1]).powi(2) + (p[2] - mid[2]).powi(2)).sqrt()
    };
    let radius = pts.iter().copied().map(norm).fold(0., f64::max);
    if radius < 1e-8 {
        return Err("The curve must move.".into());
    }
    let dense: Vec<Vec3> = pts
        .into_iter()
        .map(|p| {
            Vec3::from_array(std::array::from_fn(|k| {
                ((p[k] - mid[k]) * RADIUS / radius) as f32
            }))
        })
        .collect();
    let source_error = dense
        .windows(3)
        .map(|p| {
            let v = p[2] - p[0];
            let t = (p[1] - p[0]).dot(v) / v.length_squared().max(1e-12);
            p[1].distance(p[0] + v * t.clamp(0., 1.))
        })
        .fold(0., f32::max);
    let open = dense[0].distance(dense[arc_steps]) > 0.001;
    let mut lengths = Vec::with_capacity(arc_steps + 1);
    lengths.push(0.);
    for pair in dense.windows(2) {
        lengths.push(lengths.last().unwrap() + f64::from(pair[0].distance(pair[1])));
    }
    let length = *lengths.last().unwrap();
    if length <= 1e-6 {
        return Err("The curve must move.".into());
    }
    let mut index = 0;
    let mut arc = Vec::with_capacity(arc_steps + 1);
    for i in 0..=arc_steps {
        let d = length * i as f64 / arc_steps as f64;
        while index + 1 < arc_steps && lengths[index + 1] < d {
            index += 1
        }
        let span = lengths[index + 1] - lengths[index];
        let f = if span > 0. {
            ((d - lengths[index]) / span).clamp(0., 1.)
        } else {
            0.
        };
        arc.push(dense[index].lerp(dense[index + 1], f as f32));
    }
    arc[0] = dense[0];
    arc[arc_steps] = if open { dense[arc_steps] } else { dense[0] };
    // The preview uses every second source sample; record its dense arc
    // phase before discarding the cumulative lengths. One small bounded
    // table per curve; no allocation or path search in the frame loop.
    let preview_phases = lengths
        .iter()
        .step_by(2 * (arc_steps / STEPS))
        .map(|d| (720. * d / length) as f32)
        .collect();
    let points = dense.into_iter().step_by(arc_steps / STEPS).collect();
    // Match the canonical tree, not an arbitrary custom curve named Christmas tree.
    let xy_upright = formula.name == "Christmas tree"
        && BUILTIN_JSON.iter().any(|json| {
            serde_json::from_str::<Formula>(json).is_ok_and(|builtin| &builtin == formula)
        });
    let mut curve = Curve {
        points,
        arc,
        open,
        xy_upright,
        recurrence_steps: None,
        fractal: false,
        context_stride: 0,
        context_levels: Vec::new(),
        trajectory_spans: 1,
        preview_phases,
        mesh_forward: Vec::new(),
        mesh_inverse: Vec::new(),
        source_error,
        attractor_preview: None,
    };
    curve.build_mesh_warp();
    Ok(curve)
}
include!(concat!(env!("OUT_DIR"), "/builtins.rs"));
/// One unusable file must not keep the program from starting, so it is left out
/// here; `collection_files_are_valid` rejects it before a release.
pub fn builtin_formulas() -> Result<Vec<Formula>, String> {
    Ok(BUILTIN_JSON
        .iter()
        .filter_map(|s| serde_json::from_str::<Formula>(s).ok())
        .map(|mut formula| {
            if let Some(fractal) = formula.fractal.as_mut() {
                fractal.kind = match fractal.kind {
                    FractalKind::KochSnowflake => FractalKind::SpatialKoch,
                    FractalKind::HeighwayDragon => FractalKind::SpatialDragon,
                    other => other,
                };
            }
            formula
        })
        .collect())
}
#[cfg(test)]
pub(crate) fn retired_formula_fixtures() -> [Formula; 3] {
    [
        serde_json::from_str(
            r#"{"name":"Koch snowflake","fractal":{"kind":"koch-snowflake","depth":"5"}}"#,
        )
        .unwrap(),
        serde_json::from_str(
            r#"{"name":"Koch snowflake","fractal":{"kind":"spatial-koch","depth":"5"}}"#,
        )
        .unwrap(),
        serde_json::from_str(
            r#"{"name":"Spatial Levy C","x":"t","y":"0.5-abs(t-0.5)","z":"0","from":"0","to":"1"}"#,
        )
        .unwrap(),
    ]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retired_levy_definition_still_has_exact_ordered_edges_and_old_readable_root() {
        let f = retired_formula_fixtures()[2].clone();
        let preset = f.trajectory_preset().unwrap();
        let raw = trajectory_vertices(preset);
        assert_eq!(raw.len(), 16385);
        assert_eq!(raw[0], glam::DVec3::ZERO);
        assert_eq!(*raw.last().unwrap(), glam::DVec3::X);
        let length = raw[0].distance(raw[1]);
        assert!((length - 2f64.sqrt().powi(-14)).abs() < 1e-12);
        assert!(raw
            .windows(2)
            .all(|p| (p[0].distance(p[1]) - length).abs() < 1e-12));
        let c = compile(&f).unwrap();
        let lo = c
            .points
            .iter()
            .copied()
            .fold(Vec3::splat(f32::INFINITY), Vec3::min);
        let hi = c
            .points
            .iter()
            .copied()
            .fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max);
        let span = hi - lo;
        assert!(span.min_element() / span.max_element() > 0.60, "{span:?}");
        // Fixture coordinates from the approved offline f64 concept, with native radius normalization.
        for (i, p) in [
            (0, [-1.4481732, -0.8422148, 0.4070242]),
            (2048, [-1.8607554, -0.7923581, -0.5288674]),
            (4096, [-1.3524629, 0.0786599, -0.7065443]),
            (8192, [0., 0.4145377, -0.3125443]),
            (12288, [1.3524629, 0.5842968, 0.1765689]),
            (16384, [1.4481732, -0.8422148, 0.4070242]),
        ] {
            assert!(c.points[i].distance(Vec3::from_array(p)) < 2e-6);
        }
        assert_eq!(c.points.len(), preset.count() + 1);
        assert_eq!(c.phase_period(), 1440. * 8.);
        let step = 720. / c.recurrence_steps.unwrap() as f64;
        for (i, p) in c.points.iter().enumerate() {
            let phase = i as f64 * step;
            assert!(c.track(phase).distance(*p) < 1e-6);
            assert!(c.track(c.phase_period() - phase).distance(*p) < 1e-6);
            if i + 1 < c.points.len() {
                assert!(
                    c.track(phase + step * 0.5)
                        .distance(p.lerp(c.points[i + 1], 0.5))
                        < 1e-6
                );
            }
        }
        assert!(c.arc.is_empty());
        // Old strict schema can deserialize exactly these ordinary fields;
        // rename to exercise the exact plain root fallback rather than the preset.
        let text = serde_json::to_string(&f).unwrap();
        assert!(!text.contains("fractal") && !text.contains("recurrence"));
        assert_eq!(serde_json::from_str::<Formula>(&text).unwrap(), f);
        let mut root = f.clone();
        root.name = "Root reference".into();
        let root = compile(&root).unwrap();
        assert!(root.recurrence_steps.is_none() && !root.fractal);
    }
    #[test]
    fn approved_gosper_is_connected_equal_edge_spatial_and_exactly_traversed() {
        let f = builtin_formulas()
            .unwrap()
            .into_iter()
            .find(|f| f.name == "Spatial Gosper")
            .unwrap();
        let p = f.trajectory_preset().unwrap();
        let raw = trajectory_vertices(p);
        assert_eq!(raw.len(), 16808);
        assert_eq!(raw[0], glam::DVec3::ZERO);
        assert_eq!(*raw.last().unwrap(), glam::DVec3::X);
        let length = raw[0].distance(raw[1]);
        assert!((length - 7f64.sqrt().powi(-5)).abs() < 1e-12);
        assert!(raw
            .windows(2)
            .all(|p| (p[0].distance(p[1]) - length).abs() < 1e-12));
        let c = compile(&f).unwrap();
        let lo = c
            .points
            .iter()
            .copied()
            .fold(Vec3::splat(f32::INFINITY), Vec3::min);
        let hi = c
            .points
            .iter()
            .copied()
            .fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max);
        let span = hi - lo;
        assert!(span.min_element() / span.max_element() > 0.68, "{span:?}");
        for (i, p) in [
            (0, [-2.440896, 0.8790789, -1.1825058]),
            (2101, [-0.868581, 1.0484416, -1.0328811]),
            (4202, [-0.1340508, 0.8851007, -1.1819992]),
            (8404, [-1.6477555, -0.3915156, -0.5448933]),
            (12606, [1.0322912, -0.754628, 0.0135512]),
            (16807, [2.206544, 0.8790789, -1.1825058]),
        ] {
            assert!(c.points[i].distance(Vec3::from_array(p)) < 2e-6);
        }
        assert_eq!(c.points.len(), 16808);
        assert_eq!(c.phase_period(), 1440. * 7.);
        let step = 720. / c.recurrence_steps.unwrap() as f64;
        for (i, p) in c.points.iter().enumerate() {
            let phase = i as f64 * step;
            assert!(c.track(phase).distance(*p) < 1e-6);
            assert!(c.track(c.phase_period() - phase).distance(*p) < 1e-6);
            if i + 1 < c.points.len() {
                assert!(
                    c.track(phase + step * 0.5)
                        .distance(p.lerp(c.points[i + 1], 0.5))
                        < 1e-6
                );
            }
        }
        let mut root = f.clone();
        root.name = "Gosper root reference".into();
        let root = compile(&root).unwrap();
        assert_eq!(root.points.len(), 721);
        assert!(root.recurrence_steps.is_none());
        let text = serde_json::to_string(&f).unwrap();
        assert!(!text.contains("fractal") && !text.contains("recurrence"));
        assert_eq!(serde_json::from_str::<Formula>(&text).unwrap(), f);
    }
    #[test]
    fn changing_map_exact_signature_and_old_readable_fallback() {
        let f = builtin_formulas()
            .unwrap()
            .into_iter()
            .find(Formula::is_changing_attractor)
            .unwrap();
        let c = compile(&f).unwrap();
        assert!(c.is_changing_attractor());
        assert_eq!(c.points.len(), 2049);
        assert!(c.points.windows(2).all(|p| p[0].x == p[1].z));
        assert!(c.points.iter().any(|p| p.z.abs() > 0.5));
        assert_eq!(
            serde_json::from_slice::<Formula>(&serde_json::to_vec(&f).unwrap()).unwrap(),
            f
        );
        let mut copy = f.clone();
        copy.name.push_str(" copy");
        let fallback = compile(&copy).unwrap();
        assert!(!fallback.is_changing_attractor());
        assert!(fallback.points.iter().all(|p| p.z == 0.));
        let mut modified = f.clone();
        modified.recurrence.as_mut().unwrap().a = "5.86".into();
        assert!(!compile(&modified).unwrap().is_changing_attractor());
    }
    #[test]
    fn canonical_fractal_context_preserves_saved_definitions_and_exact_motion() {
        let mut formulas = builtin_formulas().unwrap();
        formulas.push(retired_formula_fixtures()[1].clone());
        let mut count = 0;
        for original in &formulas {
            let curve = compile(original).unwrap();
            if original.trajectory_preset().is_some() {
                assert_eq!(curve.context_stride, TRAJECTORY_CONTEXT);
                continue; // independently checked below; old readable root is intentionally simpler
            }
            let expected = matches!(
                original.name.as_str(),
                "Koch snowflake" | "Heighway dragon" | "Recursive Nebula"
            );
            assert_eq!(curve.context_stride != 0, expected);
            if !expected {
                continue;
            }
            count += 1;
            let mut custom = original.clone();
            custom.name.push_str(" copy");
            let reference = compile(&custom).unwrap();
            assert_eq!(reference.context_stride, 0);
            assert!(reference.context_levels.is_empty());
            assert_eq!(curve.points, reference.points);
            assert_eq!(curve.arc, reference.arc);
            assert_eq!(curve.phase_period(), reference.phase_period());
            for i in -5..=1500 {
                let t = curve.phase_period() * f64::from(i) / 1500.;
                assert_eq!(curve.track(t), reference.track(t));
            }
            assert_eq!(
                serde_json::from_slice::<Formula>(&serde_json::to_vec(original).unwrap()).unwrap(),
                *original
            );
            if original.name == "Recursive Nebula" {
                assert_eq!(curve.context_levels.len(), 2);
                for level in &curve.context_levels {
                    assert_eq!(level.len(), 4097);
                    assert!(level.iter().all(|p| p.is_finite()));
                }
            } else {
                assert!(curve.context_levels.is_empty());
            }
        }
        assert_eq!(count, 3);
    }
    #[test]
    fn miniature_phase_is_on_the_displayed_polyline_for_every_formula() {
        for formula in builtin_formulas().unwrap() {
            let curve = compile(&formula).unwrap();
            let step = if curve.recurrence_steps.is_some() {
                1
            } else {
                2
            };
            let points = curve
                .points
                .iter()
                .step_by(step)
                .copied()
                .collect::<Vec<_>>();
            for i in 0..=1440 {
                let phase = i as f64 + 0.271;
                let p = curve.preview_point(phase);
                let dist = points
                    .windows(2)
                    .map(|w| {
                        let d = w[1] - w[0];
                        let t = (p - w[0]).dot(d) / d.length_squared().max(1e-12);
                        p.distance(w[0] + d * t.clamp(0., 1.))
                    })
                    .fold(f32::INFINITY, f32::min);
                assert!(dist < 2e-6, "{} phase {phase}: {dist}", formula.name);
                if curve.recurrence_steps.is_some() {
                    assert_eq!(p, curve.track(phase));
                }
                assert!(
                    p.distance(curve.preview_point(phase + curve.phase_period() * 10000.)) < 1e-4
                );
            }
        }
    }
    /// Both collections with the parser that the program uses; CI runs this too.
    #[test]
    fn spatial_trajectories_are_long_bounded_and_nonplanar() {
        let formulas = builtin_formulas().unwrap();
        let mut count = 0;
        for f in formulas
            .iter()
            .filter(|f| f.recurrence.as_ref().is_some_and(|r| r.kind.spatial()))
        {
            count += 1;
            let c = compile(f).unwrap();
            assert!(c.spatial_discrete() && c.open);
            assert_eq!(c.points.len(), SPATIAL_STEPS + 1);
            assert_eq!(c.recurrence_steps, Some(SPATIAL_STEPS / SPATIAL_WINDOWS));
            assert_eq!(c.phase_period(), 1440. * SPATIAL_WINDOWS as f64);
            let m = c
                .points
                .iter()
                .copied()
                .fold(Vec3::splat(f32::INFINITY), Vec3::min);
            let n = c
                .points
                .iter()
                .copied()
                .fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max);
            assert!((n - m).min_element() > 0.4, "{}", f.name);
            assert!(c
                .points
                .iter()
                .all(|p| p.is_finite() && p.length() <= RADIUS as f32 + 1e-5));
            assert!(c.track(2000.).distance(c.track(3440.)) > 0.1, "{}", f.name);
            for endpoint in [0., 5760.] {
                let left = c.track(endpoint) - c.track(endpoint - 0.05);
                let right = c.track(endpoint + 0.05) - c.track(endpoint);
                assert!(
                    left.length() < 0.0001 && right.length() < 0.0001,
                    "{} {}",
                    f.name,
                    endpoint
                );
                assert!((left + right).length() < 1e-6);
            }
            for phase in [0., 719.5, 1440., 3500., 5760., 11520.] {
                assert!(c.track(phase).distance(c.track(phase + c.phase_period())) < 1e-6);
                assert_eq!(c.preview_point(phase), c.track(phase));
            }
        }
        assert_eq!(count, 3);
    }

    #[test]
    fn three_body_integrator_conserves_barycenter_momentum_and_energy() {
        let (mut p, mut v) = initial_three_body();
        let energy = |p: Bodies, v: Bodies| {
            let mut e = 0.;
            for i in 0..3 {
                e += 0.5 * MASSES[i] * v[i].length_squared();
                for j in i + 1..3 {
                    e -= MASSES[i] * MASSES[j] / p[i].distance(p[j]);
                }
            }
            e
        };
        let initial = energy(p, v);
        let mut largest_error: f64 = 0.;
        for _ in 0..SPATIAL_STEPS * 4 {
            three_body_step(&mut p, &mut v, 0.01).unwrap();
            largest_error = largest_error.max(((energy(p, v) - initial) / initial).abs());
        }
        let center = (p[0] * MASSES[0] + p[1] * MASSES[1] + p[2] * MASSES[2]).length();
        let momentum = (v[0] * MASSES[0] + v[1] * MASSES[1] + v[2] * MASSES[2]).length();
        assert!(center < 1e-7 && momentum < 1e-8);
        assert!(largest_error < 0.002, "energy drift {largest_error}");
    }

    #[test]
    fn collection_files_are_valid() {
        let mut names = std::collections::HashSet::new();
        for json in BUILTIN_JSON {
            let formula: Formula =
                serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}: {json}"));
            compile(&formula).unwrap_or_else(|e| panic!("{}: {e}", formula.name));
            assert!(
                names.insert(formula.name.trim().to_lowercase()),
                "Duplicate name: {}",
                formula.name
            );
        }
        assert!(!names.is_empty());
    }
    #[test]
    fn exact_simultaneous_map_and_bounded_recurrence() {
        let map = builtin_formulas()
            .unwrap()
            .into_iter()
            .find(|f| f.recurrence.is_some())
            .unwrap();
        let r = map.recurrence.as_ref().unwrap();
        let p = r.parameters().unwrap();
        let raw = map_points(&p);
        assert_eq!(raw[0], [0.11, 0.13, 0.]);
        for (i, (x, y)) in [
            (0.6405390374627725, -0.0006036731684382785),
            (0.8958275527884566, -0.02997253619786729),
            (0.9976074874158826, -0.08280918538346393),
        ]
        .into_iter()
        .enumerate()
        {
            assert!((raw[i + 1][0] - x).abs() < 1e-13 && (raw[i + 1][1] - y).abs() < 1e-13);
        }
        assert_eq!(raw.len(), 385);
        assert_eq!(raw, map_points(&p));
        assert!(raw
            .iter()
            .skip(1)
            .all(|p| p[0].abs() <= 1. && p[1].abs() <= 1. && p[2] == 0.));
        let c = compile(&map).unwrap();
        assert_eq!(c.recurrence_steps, Some(384));
        assert!(c.open);
        for n in 0..=384 {
            let phase = n as f64 * 720. / 384.;
            assert!(c.track(phase).distance(c.points[n]) < 1e-5);
            assert!(c.track(1440. - phase).distance(c.points[n]) < 1e-5);
        }
        let midpoint = 360.5 * 720. / 384.;
        assert!(
            c.track(midpoint)
                .distance(c.points[360].lerp(c.points[361], 0.5))
                < 1e-5
        );
        assert!(c.points.iter().all(|v| v.z == 0.));
        for bad in ["NaN", "inf", "101", "2+3", ""] {
            let mut r = r.clone();
            r.a = bad.into();
            assert!(r.parameters().is_err());
        }
        let mut bad = r.clone();
        bad.iterations = "2049".into();
        assert!(bad.parameters().is_err());
        let serialized = serde_json::to_value(&map).unwrap();
        assert!(serialized.get("x").is_none());
        assert_eq!(serde_json::from_value::<Formula>(serialized).unwrap(), map);
        let mut ambiguous = map.clone();
        ambiguous.x = "0".into();
        assert!(compile(&ambiguous).is_err());
    }
    #[test]
    fn spatial_fractals_keep_exact_edges_and_nonplanar_extent() {
        for kind in [FractalKind::SpatialKoch, FractalKind::SpatialDragon] {
            for depth in 3..=kind.max_depth() {
                let p = spatial_vertices(kind, depth);
                assert_eq!(p.len(), kind.edges(depth) + 1);
                if kind == FractalKind::SpatialDragon {
                    let chord = p[0].distance(*p.last().unwrap());
                    let expected = 2f32.sqrt().powi(depth as i32);
                    assert!((chord / expected - 1.).abs() < 0.0001);
                }
                let length = p[0].distance(p[1]);
                for edge in p.windows(2) {
                    assert!((edge[0].distance(edge[1]) / length - 1.).abs() < 0.001);
                }
                let lo = p
                    .iter()
                    .copied()
                    .fold(Vec3::splat(f32::INFINITY), Vec3::min);
                let hi = p
                    .iter()
                    .copied()
                    .fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max);
                let span = hi - lo;
                assert!(
                    span.min_element() > span.max_element() * 0.05,
                    "{kind:?}: {span:?}"
                );
            }
        }
    }
    #[test]
    fn exact_fractal_rules_and_depth_limits() {
        let koch = fractal_vertices(FractalKind::KochSnowflake, 1);
        assert_eq!(koch.len(), 13);
        assert_eq!(koch[0], koch[koch.len() - 1]);
        assert!((koch[2][0] - 0.5).abs() < 1e-12 && (koch[2][1] + 3f64.sqrt() / 6.).abs() < 1e-12);
        let dragon = fractal_vertices(FractalKind::HeighwayDragon, 2);
        assert_eq!(
            dragon,
            vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.], [0., 2.]]
        );
        for kind in [FractalKind::KochSnowflake, FractalKind::HeighwayDragon] {
            for depth in 1..=kind.max_depth() {
                let raw = fractal_vertices(kind, depth);
                assert_eq!(raw.len(), kind.edges(depth) + 1);
                let length = match kind {
                    FractalKind::KochSnowflake => 3f64.powi(-(depth as i32)),
                    FractalKind::HeighwayDragon => 1.,
                    _ => unreachable!(),
                };
                for w in raw.windows(2) {
                    assert!(((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) - length).abs() < 1e-10);
                }
                if kind == FractalKind::KochSnowflake {
                    assert_eq!(raw.first(), raw.last());
                } else {
                    assert_ne!(raw.first(), raw.last());
                    for w in raw.windows(3) {
                        let cross = (w[1][0] - w[0][0]) * (w[2][0] - w[1][0])
                            + (w[1][1] - w[0][1]) * (w[2][1] - w[1][1]);
                        assert_eq!(cross, 0.);
                    }
                }
            }
        }
        for f in builtin_formulas()
            .unwrap()
            .into_iter()
            .chain(retired_formula_fixtures().into_iter().take(2))
            .filter(|f| f.fractal.is_some())
        {
            let kind = f.fractal.as_ref().unwrap().kind;
            let mut max = f.clone();
            max.fractal.as_mut().unwrap().depth = kind.max_depth().to_string();
            let c = compile(&max).unwrap();
            let n = kind.edges(kind.max_depth());
            assert!(c.fractal && c.open && c.recurrence_steps == Some(n));
            assert_eq!(c.points.len(), n + 1);
            assert!(c.arc.is_empty());
            // Exact every edge, including the seam and the retraced open Dragon.
            let step = 720. / n as f64;
            for k in 0..n {
                let a = k as f64 * step;
                let b = (k + 1) as f64 * step;
                assert!(c.track(a).distance(c.points[k]) < 2e-6);
                assert!(
                    c.track((a + b) * 0.5)
                        .distance(c.points[k].lerp(c.points[k + 1], 0.5))
                        < 2e-6
                );
                assert!(c.track(1440. - a).distance(c.points[k]) < 2e-6);
            }
            assert_eq!(c.track(720.), *c.points.last().unwrap());
            assert_eq!(c.track(1440.), c.points[0]);
            assert_eq!(
                serde_json::from_str::<Formula>(&serde_json::to_string(&f).unwrap()).unwrap(),
                f
            );
            let mut invalid = f.clone();
            invalid.fractal.as_mut().unwrap().depth = (kind.max_depth() + 1).to_string();
            assert!(compile(&invalid).is_err());
            invalid.fractal.as_mut().unwrap().depth = "0".into();
            assert!(compile(&invalid).is_err());
            invalid = f;
            invalid.x = "t".into();
            assert!(compile(&invalid).is_err());
        }
    }
    #[test]
    fn builtins_compile() {
        let all = builtin_formulas().unwrap();
        assert_eq!(
            all.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
            [
                "Trefoil",
                "Christmas tree",
                "Lissajous",
                "Orbit",
                "Rose",
                "Star knot",
                "Wave",
                "Sin-Cos Map",
                "Heighway dragon",
                "Recursive Nebula",
                "Thomas attractor",
                "Three-body orbit",
                "Spatial Gosper",
                "Changing Attractor",
            ]
        );
        assert!(all.iter().any(|f| f.name == "Christmas tree"));
        for f in all {
            assert_eq!(
                compile(&f).unwrap().points.len(),
                f.recurrence
                    .as_ref()
                    .map(|m| if m.kind.spatial() {
                        SPATIAL_STEPS + 1
                    } else {
                        m.parameters().unwrap().iterations + 1
                    })
                    .or_else(|| f
                        .fractal
                        .as_ref()
                        .map(|f| f.kind.edges(f.depth().unwrap()) + 1))
                    .or_else(|| f.trajectory_preset().map(|p| p.count() + 1))
                    .unwrap_or(721)
            )
        }
    }
    #[test]
    fn only_canonical_tree_requests_upright_xy() {
        for f in builtin_formulas().unwrap() {
            assert_eq!(compile(&f).unwrap().xy_upright, f.name == "Christmas tree");
        }
        let mut f = builtin_formulas().unwrap().remove(0);
        f.name = "Christmas tree".into();
        assert!(!compile(&f).unwrap().xy_upright);
    }
    #[test]
    fn grammar_precedence_and_safety() {
        assert_eq!(expression("-2^2", true).unwrap().eval(0.), -4.);
        assert_eq!(expression("2^3^2", true).unwrap().eval(0.), 512.);
        assert!((expression("sin(π/2) + abs(−2)", true).unwrap().eval(0.) - 3.).abs() < 1e-9);
        for bad in [
            "eval(2)",
            "window",
            "x=1",
            "sin(t);foo",
            "2t",
            "1e5",
            "'hello'",
        ] {
            assert!(expression(bad, true).is_err(), "{bad}")
        }
        assert!(expression("t", false).is_err());
    }
    #[test]
    fn invalid_formula_does_not_compile() {
        let mut f = builtin_formulas().unwrap().remove(0);
        f.x = "1/0".into();
        assert!(compile(&f).is_err());
        f.x = "0".into();
        f.y = "0".into();
        f.z = "0".into();
        assert!(compile(&f).is_err());
    }
    #[test]
    fn dense_curve_has_continuous_tangent_across_knots_and_seams() {
        for formula in builtin_formulas().unwrap() {
            let c = compile(&formula).unwrap();
            if c.recurrence_steps.is_some() {
                continue;
            }
            assert!(
                c.arc.len() == ARC_STEPS + 1
                    || c.arc.len() == ARC_STEPS * 2 + 1
                    || c.arc.len() == super::BASE_ARC_STEPS + 1
            );
            if formula.name == "Christmas tree" {
                assert_eq!(c.arc.len(), ARC_STEPS * 2 + 1);
            }
            let eps = 0.001;
            // Relative angular change at exact dense atlas knots and wrap/reflection seams.
            for q in (0..=1440 * 8).step_by(17).map(|i| i as f32 / 8.) {
                let left = c.base_point(q) - c.base_point(q - eps);
                let right = c.base_point(q + eps) - c.base_point(q);
                assert!(left.is_finite() && right.is_finite());
                if !c.open || (q.rem_euclid(720.) > 0.05 && q.rem_euclid(720.) < 719.95) {
                    assert!((left - right).length() < 0.002, "{} at {q}", formula.name);
                }
            }
            // Fine tessellation must greatly reduce maximum chord error around the Christmas star.
            if formula.name == "Christmas tree" {
                let error = |step: f32| {
                    (0..(1440. / step) as u32)
                        .map(|i| {
                            let a = i as f32 * step;
                            c.track(a + step * 0.5)
                                .distance((c.track(a) + c.track(a + step)) * 0.5)
                        })
                        .fold(0.0, f32::max)
                };
                assert!(error(10080. / 32768.) < error(10080. / 4096.) * 0.25);
            }
        }
    }
    #[test]
    fn curvature_grid_is_monotone_periodic_and_preserves_phase() {
        for f in builtin_formulas().unwrap() {
            let c = compile(&f).unwrap();
            let mut last = c.mesh_coordinate(-1440.);
            for i in 1..=1440 * 8 {
                let q = -1440. + i as f64 / 4.;
                let u = c.mesh_coordinate(q);
                assert!(u > last, "{} {q}", f.name);
                last = u;
                assert!((c.mesh_phase(u) - q).abs() < 1e-7, "{} {q} {u}", f.name);
                assert!((c.mesh_coordinate(q + 10080.) - u - 10080.).abs() < 1e-7);
            }
        }
    }
    #[test]
    fn denser_atlas_against_independently_sampled_formula_reference() {
        let mut worst_improvement = 0.;
        for f in builtin_formulas().unwrap() {
            if f.is_discrete() {
                continue;
            }
            let old = super::compile_resolution(&f, STEPS * 8).unwrap();
            let candidate = compile(&f).unwrap();
            eprintln!(
                "Adaptive source {}: {} samples, coarse chord {:.8}, warp {}",
                f.name,
                candidate.arc.len() - 1,
                old.source_error,
                candidate.has_mesh_warp()
            );
            let reference = super::compile_resolution(&f, STEPS * 128).unwrap();
            let mut errors = [0.0f32; 2];
            for i in 0..=STEPS * 32 {
                let q = i as f32 / 32.;
                let p = reference.base_point(q);
                errors[0] = errors[0].max(p.distance(old.base_point(q)));
                errors[1] = errors[1].max(p.distance(candidate.base_point(q)));
            }
            eprintln!(
                "Dense expression reference {}: max world error old {:.8} candidate {:.8}",
                f.name, errors[0], errors[1]
            );
            assert!(
                errors[1] < errors[0] * 1.05 + 0.000002,
                "{} {:?}",
                f.name,
                errors
            );
            if f.name == "Christmas tree" {
                worst_improvement = errors[1] / errors[0];
            }
        }
        assert!(worst_improvement < 0.55, "tree ratio {worst_improvement}");
    }
    #[test]
    fn arc_length_and_end_easing() {
        let f = Formula {
            name: "Open".into(),
            x: "t^2".into(),
            y: "0".into(),
            z: "0".into(),
            from: "0".into(),
            to: "3".into(),
            recurrence: None,
            fractal: None,
        };
        let c = compile(&f).unwrap();
        assert!(c.open);
        assert!(
            (c.base_point(100.).distance(c.base_point(101.))
                - c.base_point(400.).distance(c.base_point(401.)))
            .abs()
                < 0.0001
        );
        assert!(
            c.base_point(0.).distance(c.base_point(1.))
                < c.base_point(100.).distance(c.base_point(101.))
        );
        assert!(c.base_point(720. - 2.).distance(c.base_point(720. + 2.)) < 1e-5);
    }
}
