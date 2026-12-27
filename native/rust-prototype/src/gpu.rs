use crate::{
    camera::{Camera, Follow},
    curve::Curve,
};
use glam::Vec3;
use std::{collections::BTreeMap, sync::Arc};
use wgpu::util::DeviceExt;
use winit::{dpi::PhysicalSize, window::Window};

const BASE_SEGMENTS: u32 = 4096;
const MAX_SEGMENTS: u32 = BASE_SEGMENTS * 64;
const CACHE_EXTRA: u32 = 1024;
const HISTORY: f64 = 10080.;
const CACHE_POINTS: u32 = MAX_SEGMENTS + CACHE_EXTRA + 4;

fn phase_grid(phase: f64, segments: u32) -> (i64, f64) {
    phase_grid_with_history(phase, segments, HISTORY)
}
fn phase_grid_with_history(phase: f64, segments: u32, history: f64) -> (i64, f64) {
    let step = history / f64::from(segments);
    ((phase / step).floor() as i64, step)
}
#[derive(Default)]
struct PathCache {
    origin: i64,
    end: i64,
    segments: u32,
    revision: Option<u64>,
    bounds: BTreeMap<i64, BlockBounds>,
    errors: BTreeMap<i64, [f32; LEVELS]>,
    /// Samples of the newest block until it is complete.
    open_block: Vec<Vec3>,
    last_step: Option<Vec3>,
    corner: bool,
}
const BLOCK: i64 = 64;
/// Chords may be merged up to 2^6 = 64 samples.
const LEVELS: usize = 7;
/// Largest distance on screen, in pixels, between a merged chord and the exact path.
const CHORD_TOLERANCE: f32 = 0.05;

/// `count` chords of `2^level` samples each, starting at sample `first`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Draw {
    first: u32,
    count: u32,
    level: u32,
    /// Neighbouring chords use the same two vertices at their common sample.
    shared: bool,
}
impl Draw {
    fn new(first: u32, end: u32, level: u32, shared: bool) -> Self {
        Self {
            first,
            count: (end - first) >> level,
            level,
            shared,
        }
    }
    /// The whole curve at full detail. The tail and the head have their own ends.
    fn whole(segments: u32) -> Vec<Self> {
        vec![
            Self::new(0, 1, 0, false),
            Self::new(1, segments, 0, true),
            Self::new(segments, segments + 1, 0, false),
        ]
    }
    #[cfg(test)]
    fn vertices(self) -> u32 {
        if self.shared {
            self.count * 2 + 2
        } else {
            self.count * 4
        }
    }
    fn end(self) -> u32 {
        self.first + (self.count << self.level)
    }
}
fn turns(a: Vec3, b: Vec3) -> bool {
    // More than about five degrees.
    let lengths = a.length_squared() * b.length_squared();
    lengths > 0. && (a.dot(b) <= 0. || a.dot(b).powi(2) < 0.9924 * lengths)
}
/// Largest distance of the skipped samples from their chord, per chord length.
/// Infinite where a merged chord would swallow a corner: the ribbon narrows at
/// a corner, and a long chord would spread that over its whole length.
fn chord_errors(p: &[Vec3]) -> [f32; LEVELS] {
    let mut errors = [0f32; LEVELS];
    for level in 1..LEVELS {
        for chord in p.windows((1 << level) + 1).step_by(1 << level) {
            let (a, b) = (chord[0], chord[chord.len() - 1]);
            let along = b - a;
            let scale = 1. / along.length_squared().max(1e-20);
            if turns(chord[1] - a, along) || turns(b - chord[chord.len() - 2], along) {
                errors[level] = f32::INFINITY;
                break;
            }
            for &q in &chord[1..chord.len() - 1] {
                let t = ((q - a).dot(along) * scale).clamp(0., 1.);
                errors[level] = errors[level].max(q.distance_squared(a + along * t));
            }
        }
    }
    errors.map(f32::sqrt)
}
/// Quads in one indexed draw: 16-bit indices, four corners each at most.
const QUADS: u32 = 16_383;
fn quad_indices(shared: bool) -> Vec<u16> {
    // Corners in order: start left, end left, end right, start right.
    let (step, corners) = if shared {
        (2, [0, 2, 3, 1])
    } else {
        (4, [0, 1, 2, 3])
    };
    (0..QUADS)
        .flat_map(|q| [0, 1, 2, 0, 2, 3].map(|c| (q * step + corners[c]) as u16))
        .collect()
}
// Bounds enclose exact cached line endpoints; never approximate the path.
#[derive(Clone, Copy)]
struct BlockBounds {
    min: Vec3,
    max: Vec3,
    count: u16,
}
impl BlockBounds {
    fn new(p: Vec3) -> Self {
        Self {
            min: p,
            max: p,
            count: 1,
        }
    }
    fn include(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
        self.count += 1;
    }
    fn complete(self) -> bool {
        i64::from(self.count) == BLOCK + 1
    }
}
#[derive(Clone, Copy)]
struct Frustum {
    origin: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    scale: [f32; 2],
    margin: [f32; 2],
    perspective: bool,
}
impl Frustum {
    fn outside(self, b: BlockBounds) -> bool {
        if !b.complete() {
            return false;
        }
        let center = (b.min + b.max) * 0.5 - self.origin;
        let extent = (b.max - b.min) * 0.5;
        let min_dot = |axis: Vec3| axis.dot(center) - axis.abs().dot(extent);
        // Keep a margin beyond the shader's maximum 12px ribbon width and
        // float error; reject only blocks strictly outside a common plane.
        let x = self.scale[0];
        let y = self.scale[1];
        let mx = self.margin[0];
        let my = self.margin[1];
        if self.perspective {
            if min_dot(-self.forward) > -0.199 {
                return true;
            }
            [
                self.right * x - self.forward * mx,
                -self.right * x - self.forward * mx,
                self.up * y - self.forward * my,
                -self.up * y - self.forward * my,
            ]
            .iter()
            .any(|&axis| min_dot(axis) > 0.001)
        } else {
            min_dot(self.right * x) > mx + 0.001
                || min_dot(-self.right * x) > mx + 0.001
                || min_dot(self.up * y) > my + 0.001
                || min_dot(-self.up * y) > my + 0.001
        }
    }
}
impl Frustum {
    /// Smallest depth of the block in front of the camera.
    fn near(self, b: BlockBounds) -> f32 {
        let center = (b.min + b.max) * 0.5 - self.origin;
        self.forward.dot(center) - self.forward.abs().dot((b.max - b.min) * 0.5)
    }
    /// Longest chords of this block that stay within the tolerance.
    fn level(self, b: BlockBounds, errors: &[f32; LEVELS], pixels: f32, tolerance: f32) -> u32 {
        let per_unit = if self.perspective {
            pixels / self.near(b).max(0.2)
        } else {
            pixels
        };
        (1..LEVELS)
            .rev()
            .find(|&l| errors[l] * per_unit <= tolerance)
            .unwrap_or(0) as u32
    }
}
const CACHE_PREFETCH: i64 = 64;
impl PathCache {
    fn capacity(segments: u32) -> u32 {
        segments + CACHE_EXTRA + 4
    }
    fn slot(&self, absolute: i64) -> u32 {
        (absolute - self.origin).rem_euclid(i64::from(Self::capacity(self.segments))) as u32
    }
    // Return the lookup offset and at most one short forward update. The
    // fixed-size ring never recreates its entire history during normal motion.
    fn update(
        &mut self,
        curve: &Curve,
        grid: i64,
        segments: u32,
        revision: u64,
        step: f64,
    ) -> (u32, u32, Vec<[f32; 4]>, bool) {
        let cap = i64::from(Self::capacity(segments));
        let needed_start = grid - i64::from(segments) - 1;
        let needed_end = grid + 2;
        let full = self.segments != segments
            || self.revision != Some(revision)
            || needed_start < self.end - cap + 1
            || needed_end > self.end + cap / 2;
        let (first, count) = if full {
            self.bounds.clear();
            self.errors.clear();
            self.open_block.clear();
            self.last_step = None;
            self.corner = false;
            self.origin = needed_start;
            self.segments = segments;
            self.revision = Some(revision);
            self.end = needed_start + cap - 1;
            (needed_start, cap)
        } else if needed_end > self.end {
            let first = self.end + 1;
            self.end = needed_end + CACHE_PREFETCH;
            (first, self.end - first + 1)
        } else {
            (self.end + 1, 0)
        };
        let slot = self.slot(first);
        let points: Vec<[f32; 4]> = (0..count)
            .map(|i| {
                let phase = curve.mesh_phase((first + i) as f64 * step);
                let p = curve.track(phase);
                [p.x, p.y, p.z, phase.rem_euclid(1440.) as f32]
            })
            .collect();
        // Aggregate contiguous samples before touching the BTreeMap: one
        // lookup per block, not one lookup per sample during a cold rebuild.
        let mut i = 0;
        while segments >= 16_384 && i < points.len() {
            let at = first + i as i64;
            let block = at.div_euclid(BLOCK);
            let boundary = at.rem_euclid(BLOCK) == 0;
            let n = ((block + 1) * BLOCK - at) as usize;
            let end = (i + n).min(points.len());
            let world = |p: &[f32; 4]| Vec3::new(p[0], p[1], p[2]);
            let first_world = world(&points[i]);
            if boundary {
                self.bounds
                    .entry(block - 1)
                    .and_modify(|b| b.include(first_world))
                    .or_insert_with(|| BlockBounds::new(first_world));
            }
            let mut bounds = BlockBounds::new(first_world);
            for p in &points[i + 1..end] {
                bounds.include(world(p));
            }
            self.bounds
                .entry(block)
                .and_modify(|b| {
                    b.min = b.min.min(bounds.min);
                    b.max = b.max.max(bounds.max);
                    b.count += bounds.count;
                })
                .or_insert(bounds);
            i = end;
        }
        if segments >= 16_384 {
            for (i, p) in points.iter().enumerate() {
                let at = first + i as i64;
                if self.open_block.is_empty() && at.rem_euclid(BLOCK) != 0 {
                    continue;
                }
                let p = Vec3::new(p[0], p[1], p[2]);
                let corner = self.open_block.len() == 1
                    && self
                        .last_step
                        .is_some_and(|s| turns(s, p - self.open_block[0]));
                if corner {
                    // A corner exactly between two blocks belongs to both.
                    self.corner = true;
                    if let Some(e) = self.errors.get_mut(&(at.div_euclid(BLOCK) - 1)) {
                        e[1..].fill(f32::INFINITY);
                    }
                }
                self.last_step = self.open_block.last().map(|&last| p - last);
                self.open_block.push(p);
                if self.open_block.len() as i64 == BLOCK + 1 {
                    let mut errors = chord_errors(&self.open_block);
                    if std::mem::take(&mut self.corner) {
                        errors[1..].fill(f32::INFINITY);
                    }
                    self.errors.insert(at.div_euclid(BLOCK) - 1, errors);
                    self.open_block.clear();
                    self.open_block.push(p);
                }
            }
        }
        if segments >= 16_384 && !points.is_empty() {
            let oldest = self.end - cap + 1;
            self.bounds.retain(|&key, _| (key + 1) * BLOCK >= oldest);
            self.errors.retain(|&key, _| (key + 1) * BLOCK >= oldest);
        }
        (self.slot(grid - i64::from(segments)), slot, points, full)
    }
    fn visible_draws(&self, grid: i64, frustum: Frustum, pixels: f32, tolerance: f32) -> Vec<Draw> {
        let start = grid - i64::from(self.segments);
        let mut draws: Vec<Draw> = Vec::new();
        let mut pos = start;
        while pos < grid {
            let block = pos.div_euclid(BLOCK);
            let end = ((block + 1) * BLOCK).min(grid);
            let bounds = self.bounds.get(&block).copied();
            if !bounds.is_some_and(|b| frustum.outside(b)) {
                // The blocks cut by the tail and by the head keep every sample.
                let (level, shared) = match (bounds, self.errors.get(&block)) {
                    (Some(b), Some(errors)) if end - pos == BLOCK && pos > start => (
                        frustum.level(b, errors, pixels, tolerance),
                        !frustum.perspective || frustum.near(b) > 0.21,
                    ),
                    _ => (0, false),
                };
                let draw = Draw::new((pos - start) as u32, (end - start) as u32, level, shared);
                match draws.last_mut() {
                    Some(last)
                        if last.end() == draw.first
                            && (last.level, last.shared) == (level, shared) =>
                    {
                        last.count += draw.count
                    }
                    _ => draws.push(draw),
                }
            }
            pos = end;
        }
        // Bound CPU draw submission overhead; merging only adds geometry.
        while draws.len() > 512 {
            draws = draws
                .chunks(2)
                .map(|p| {
                    let level = p.iter().map(|d| d.level).min().unwrap_or(0);
                    let shared = p.iter().all(|d| d.shared);
                    Draw::new(p[0].first, p[p.len() - 1].end(), level, shared)
                })
                .collect();
        }
        // Exact moving head is not a cache endpoint. Always draw it.
        draws.push(Draw::new(self.segments, self.segments + 1, 0, false));
        draws
    }
}
fn segments_for_zoom(zoom: f32) -> u32 {
    // At 8x, the previous 2.46 phase-unit chord is visibly angular.
    // Leave the normal-view vertex budget unchanged.
    if zoom >= 20. {
        BASE_SEGMENTS * 32
    } else if zoom >= 12. {
        BASE_SEGMENTS * 16
    } else if zoom >= 6. {
        BASE_SEGMENTS * 8
    } else if zoom >= 3. {
        BASE_SEGMENTS * 4
    } else if zoom >= 1.5 {
        BASE_SEGMENTS * 2
    } else {
        BASE_SEGMENTS
    }
}
fn continuous_segments(target: u32) -> u32 {
    // One analytic ribbon means two times the geometric resolution with
    // fewer submitted vertices than three former layer passes.
    (target * 2).min(MAX_SEGMENTS)
}
fn warped_segments(target: u32, detail: f32, warp: bool) -> u32 {
    // Curvature allocation improves the worst chord by a wide margin. At
    // high detail reclaim 1/8 of uniform vertices to preserve cold and steady workload.
    if warp && detail >= 12. {
        target * 7 / 8
    } else {
        target
    }
}
fn recurrence_segments(target: u32, iterations: usize) -> u32 {
    // All discrete iterates lie on anchored mesh boundaries; no chord skips
    // an iteration. Additional subdivisions only interpolate within an edge.
    let n = iterations as u32;
    (target.div_ceil(n).min(MAX_SEGMENTS / n)) * n
}
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    Gold,
    Teal,
    Blue,
    Violet,
    Pink,
    Garland,
}
impl Palette {
    pub const ALL: [Self; 6] = [
        Self::Gold,
        Self::Teal,
        Self::Blue,
        Self::Violet,
        Self::Pink,
        Self::Garland,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Gold => "Gold",
            Self::Teal => "Teal",
            Self::Blue => "Blue",
            Self::Violet => "Violet",
            Self::Pink => "Pink",
            Self::Garland => "Garland",
        }
    }
    pub fn color(self) -> egui::Color32 {
        let [r, g, b] = match self {
            Self::Gold => [255, 181, 53],
            Self::Teal => [66, 228, 218],
            Self::Blue => [138, 202, 255],
            Self::Violet => [190, 132, 255],
            Self::Pink => [255, 119, 157],
            Self::Garland => [63, 208, 122],
        };
        egui::Color32::from_rgb(r, g, b)
    }
    fn rgb(self) -> [f32; 4] {
        let c = self.color();
        [
            c.r() as f32 / 255.,
            c.g() as f32 / 255.,
            c.b() as f32 / 255.,
            if self == Self::Garland { 1. } else { 0. },
        ]
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointEffect {
    #[default]
    Comet,
    Star,
}
impl PointEffect {
    pub const ALL: [Self; 2] = [Self::Comet, Self::Star];
    pub fn label(self) -> &'static str {
        match self {
            Self::Comet => "Comet",
            Self::Star => "Star",
        }
    }
    pub fn from_label(value: Option<&str>) -> Self {
        match value {
            Some("Star") => Self::Star,
            _ => Self::Comet,
        }
    }
}
#[derive(Clone, Copy)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub ambient: bool,
}
impl Viewport {
    pub fn for_scene(width: u32, height: u32, _editor: bool, focus: bool, _scale: f32) -> Self {
        Self {
            x: 0.,
            y: 0.,
            w: (width as f32).max(1.),
            h: (height as f32).max(1.),
            ambient: !focus,
        }
    }
}
const SPARKS: usize = 16;
const SPARK_INTERVAL: f64 = 0.065;
const SPARK_LIFETIME: f64 = 0.94;
const DUST_COUNT: usize = 30;
const DUST_INTERVAL: f64 = 0.03;
const DUST_LIFETIME: f64 = 0.84;
const STAR_SPARKS: usize = 32;
const STAR_INTERVAL: f64 = 0.027;
const STAR_MAX_LIFETIME: f64 = 0.82;
const AMBIENT_MAX: usize = 64;
fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    x
}
fn rand01(seed: u32) -> f32 {
    (hash32(seed) >> 8) as f32 * (1. / 16777216.)
}
fn smooth01(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
// Independent, deterministic distant glints. Each slot is dark at a cycle
// boundary so a new position is never visible as a jump. No curve or camera
// coordinates are used; the field therefore survives switching the formula.
fn ambient_field(elapsed: f32, viewport: Viewport) -> ([[f32; 4]; AMBIENT_MAX], u32) {
    let mut field = [[0.; 4]; AMBIENT_MAX];
    if !viewport.ambient {
        return (field, 0);
    }
    let n =
        ((viewport.w * viewport.h / (1280. * 720.) * 42.).round() as usize).clamp(12, AMBIENT_MAX);
    for (i, p) in field.iter_mut().enumerate().take(n) {
        let seed = (i as u32 + 1).wrapping_mul(0x9e3779b9);
        let period = 8. + 9. * rand01(seed ^ 0x2c37);
        let time = f64::from(elapsed.max(0.)) + f64::from(period * rand01(seed ^ 0x52bc));
        let cycle = (time / f64::from(period)).floor() as u32;
        let frac = (time / f64::from(period)).fract() as f32;
        let age = frac / 0.75;
        let envelope = smooth01(age / 0.23) * smooth01((1. - age) / 0.31);
        let e = seed.wrapping_add(cycle.wrapping_mul(0x85ebca6b));
        let tint = 0.17 + 0.26 * rand01(e ^ 0x7a35);
        let size = 2.6 + 2.6 * rand01(e ^ 0x9d1c);
        *p = [
            rand01(e ^ 0x91c3) * 1.94 - 0.97,
            rand01(e ^ 0x5e21) * 1.94 - 0.97,
            tint * envelope,
            size,
        ];
    }
    (field, n as u32)
}
#[derive(Clone, Copy)]
struct StarSpark {
    born: f64,
    origin: Vec3,
    velocity: Vec3,
    lifetime: f64,
    energy: f32,
}
impl StarSpark {
    fn sample(self, time: f64) -> ([f32; 4], [f32; 4]) {
        let seconds = (time - self.born).max(0.) as f32;
        let age = (seconds / self.lifetime as f32).clamp(0., 1.);
        let light = self.energy * smooth01(seconds / 0.055) * (1. - age).powf(1.05);
        let pos = self.origin + self.velocity * seconds;
        (
            [pos.x, pos.y, pos.z, light],
            [self.origin.x, self.origin.y, self.origin.z, age],
        )
    }
}
#[derive(Default)]
struct Sparkler {
    sparks: Vec<StarSpark>,
    previous: Option<(f64, f64, u64)>,
    next: f64,
    serial: u32,
}
impl Sparkler {
    fn emit(&mut self, curve: &Curve, phase: f64, time: f64, zoom: f32) {
        let seed = self.serial.wrapping_mul(0x9e3779b9);
        self.serial = self.serial.wrapping_add(1);
        let angle = self.serial as f32 * 2.399963;
        let z = rand01(seed ^ 0x1256) * 2. - 1.;
        let radius = (1. - z * z).max(0.).sqrt();
        let radial = Vec3::new(radius * angle.cos(), radius * angle.sin(), z);
        let speed = 0.88 + 0.90 * rand01(seed ^ 0x513a);
        let velocity = radial * speed / zoom.max(1.);
        self.sparks.push(StarSpark {
            born: time,
            origin: curve.track(phase),
            velocity,
            lifetime: 0.50 + 0.32 * f64::from(rand01(seed ^ 0x9b1d)),
            energy: 0.66 + 0.33 * rand01(seed ^ 0x8bc3),
        });
        if self.sparks.len() > STAR_SPARKS {
            self.sparks.remove(0);
        }
    }
    fn update(
        &mut self,
        curve: &Curve,
        revision: u64,
        phase: f64,
        elapsed: f32,
        zoom: f32,
        effect: PointEffect,
        speed: f32,
    ) -> ([[f32; 4]; STAR_SPARKS], [[f32; 4]; STAR_SPARKS]) {
        let mut positions = [[0.; 4]; STAR_SPARKS];
        let mut origins = [[0.; 4]; STAR_SPARKS];
        if effect != PointEffect::Star {
            self.sparks.clear();
            self.previous = None;
            return (positions, origins);
        }
        let time = f64::from(elapsed);
        let previous = self
            .previous
            .filter(|(t, p, rev)| *rev == revision && time >= *t && time - *t < 1. && phase >= *p);
        if let Some((last, last_phase, _)) = previous {
            while self.next <= time {
                let t = ((self.next - last) / (time - last).max(0.000001)).clamp(0., 1.);
                self.emit(
                    curve,
                    last_phase + (phase - last_phase) * t,
                    self.next,
                    zoom,
                );
                self.next += STAR_INTERVAL;
            }
        } else {
            self.sparks.clear();
            self.serial = 0;
            self.next = time - STAR_MAX_LIFETIME;
            while self.next <= time {
                let d = time - self.next;
                self.emit(
                    curve,
                    phase - d * f64::from(36. * speed / zoom.max(1.).sqrt()),
                    self.next,
                    zoom,
                );
                self.next += STAR_INTERVAL;
            }
        }
        self.sparks.retain(|p| time - p.born < p.lifetime);
        self.previous = Some((time, phase, revision));
        for ((pos, origin), spark) in positions
            .iter_mut()
            .zip(origins.iter_mut())
            .zip(&self.sparks)
        {
            (*pos, *origin) = spark.sample(time);
        }
        (positions, origins)
    }
}

#[derive(Clone, Copy)]
struct DustPuff {
    born: f64,
    origin: glam::Vec3,
    direction: glam::Vec3,
    velocity: glam::Vec3,
}
impl DustPuff {
    fn sample(self, time: f64) -> ([f32; 4], [f32; 4]) {
        let age = (time - self.born).max(0.) as f32;
        let t = (age / DUST_LIFETIME as f32).clamp(0., 1.);
        let rise = (age / 0.04).clamp(0., 1.);
        let light = rise * rise * (3. - 2. * rise) * (1. - t).powf(1.25);
        let at = self.origin + self.velocity * age;
        (
            [at.x, at.y, at.z, t],
            [self.direction.x, self.direction.y, self.direction.z, light],
        )
    }
}

#[derive(Clone, Copy)]
struct Spark {
    born: f64,
    origin: glam::Vec3,
    velocity: glam::Vec3,
    lifetime: f64,
    energy: f32,
}
impl Spark {
    fn sample(self, time: f64) -> [f32; 4] {
        let age = (time - self.born) as f32;
        let t = (age / self.lifetime as f32).clamp(0., 1.);
        let rise = (age / 0.035).clamp(0., 1.);
        let onset = rise * rise * (3. - 2. * rise);
        let position = self.origin + self.velocity * age;
        [
            position.x,
            position.y,
            position.z,
            self.energy * onset * (1. - t).powf(1.4),
        ]
    }
}
#[derive(Default)]
struct Comet {
    sparks: Vec<Spark>,
    dust: Vec<DustPuff>,
    previous: Option<(f64, f64, u64)>,
    next: f64,
    next_dust: f64,
    serial: u32,
    dust_serial: u32,
}
impl Comet {
    fn emit(&mut self, curve: &Curve, phase: f64, time: f64, zoom: f32) {
        use glam::Vec3;
        let origin = curve.track(phase);
        let tangent = (curve.track(phase + 0.15) - curve.track(phase - 0.15)).normalize_or_zero();
        let fallback = if tangent.y.abs() < 0.9 {
            Vec3::Y
        } else {
            Vec3::X
        };
        let right = tangent.cross(fallback).normalize_or_zero();
        let up = tangent.cross(right).normalize_or_zero();
        let angle = self.serial as f32 * 2.399963;
        let scatter = right * angle.cos() + up * angle.sin();
        let spread = 0.075 + (self.serial % 4) as f32 * 0.012;
        let backward = 0.72 + (self.serial % 5) as f32 * 0.035;
        let velocity = (scatter * spread - tangent * backward) / zoom.max(1.);
        let lifetime = SPARK_LIFETIME * (0.67 + 0.33 * (self.serial % 5) as f64 / 4.);
        let energy = 0.56 + 0.44 * (self.serial % 7) as f32 / 6.;
        self.serial = self.serial.wrapping_add(1);
        self.sparks.push(Spark {
            born: time,
            origin,
            velocity,
            lifetime,
            energy,
        });
        if self.sparks.len() > SPARKS {
            self.sparks.remove(0);
        }
    }
    fn emit_dust(&mut self, curve: &Curve, phase: f64, time: f64, zoom: f32) {
        use glam::Vec3;
        let origin = curve.track(phase);
        let tangent = (curve.track(phase + 0.15) - curve.track(phase - 0.15)).normalize_or_zero();
        let reference = if tangent.y.abs() < 0.9 {
            Vec3::Y
        } else {
            Vec3::X
        };
        let right = tangent.cross(reference).normalize_or_zero();
        let up = tangent.cross(right).normalize_or_zero();
        let angle = self.dust_serial as f32 * 2.399963;
        self.dust_serial = self.dust_serial.wrapping_add(1);
        let scatter = right * angle.cos() + up * angle.sin();
        // Continuous, individually advected emission history: movement
        // changes future dust directions, not those already emitted.
        self.dust.push(DustPuff {
            born: time,
            origin,
            direction: -tangent,
            velocity: (-tangent * 0.78 + scatter * 0.055) / zoom.max(1.),
        });
        if self.dust.len() > DUST_COUNT {
            self.dust.remove(0);
        }
    }
    fn update(
        &mut self,
        curve: &Curve,
        revision: u64,
        phase: f64,
        elapsed: f32,
        zoom: f32,
        effect: PointEffect,
        speed: f32,
    ) -> [[f32; 4]; SPARKS] {
        let time = f64::from(elapsed);
        if effect != PointEffect::Comet {
            self.sparks.clear();
            self.dust.clear();
            self.previous = None;
            return [[0.; 4]; SPARKS];
        }
        let previous = self
            .previous
            .filter(|(t, p, rev)| *rev == revision && time >= *t && time - *t < 1.0 && phase >= *p);
        if let Some((last, last_phase, _)) = previous {
            while self.next <= time {
                let t = ((self.next - last) / (time - last).max(0.000001)).clamp(0., 1.);
                self.emit(
                    curve,
                    last_phase + (phase - last_phase) * t,
                    self.next,
                    zoom,
                );
                self.next += SPARK_INTERVAL;
            }
            while self.next_dust <= time {
                let t = ((self.next_dust - last) / (time - last).max(0.000001)).clamp(0., 1.);
                self.emit_dust(
                    curve,
                    last_phase + (phase - last_phase) * t,
                    self.next_dust,
                    zoom,
                );
                self.next_dust += DUST_INTERVAL;
            }
        } else {
            // Initial history only; once emitted particles have their own fixed world trajectory.
            self.sparks.clear();
            self.dust.clear();
            self.next = time - SPARK_LIFETIME;
            while self.next <= time {
                let delta = time - self.next;
                self.emit(
                    curve,
                    phase - delta * f64::from(36. * speed / zoom.max(1.).sqrt()),
                    self.next,
                    zoom,
                );
                self.next += SPARK_INTERVAL;
            }
            self.next_dust = time - DUST_LIFETIME;
            while self.next_dust <= time {
                let delta = time - self.next_dust;
                self.emit_dust(
                    curve,
                    phase - delta * f64::from(36. * speed / zoom.max(1.).sqrt()),
                    self.next_dust,
                    zoom,
                );
                self.next_dust += DUST_INTERVAL;
            }
        }
        self.sparks
            .retain(|spark| time - spark.born < spark.lifetime);
        self.dust.retain(|p| time - p.born < DUST_LIFETIME);
        self.previous = Some((time, phase, revision));
        let mut data = [[0.; 4]; SPARKS];
        for (out, spark) in data.iter_mut().zip(&self.sparks) {
            *out = spark.sample(time);
        }
        data
    }
    fn spark_ages(&self, elapsed: f32) -> [[f32; 4]; 4] {
        let mut ages = [[0.; 4]; 4];
        for (i, spark) in self.sparks.iter().enumerate() {
            ages[i / 4][i % 4] =
                ((f64::from(elapsed) - spark.born) / DUST_LIFETIME).clamp(0., 1.15) as f32;
        }
        ages
    }
    fn dust_data(&self, elapsed: f32) -> ([[f32; 4]; DUST_COUNT], [[f32; 4]; DUST_COUNT]) {
        let mut positions = [[0.; 4]; DUST_COUNT];
        let mut vectors = [[0.; 4]; DUST_COUNT];
        for ((pos, vec), puff) in positions.iter_mut().zip(vectors.iter_mut()).zip(&self.dust) {
            (*pos, *vec) = puff.sample(f64::from(elapsed));
        }
        (positions, vectors)
    }
}
// A screen-space folding measure, evaluated once per frame, rather than a
// formula-specific or phase-specific exception. Smoothly reduce the apparent
// coma on small/dense shapes; at high magnification keep detail readable.
fn comet_appearance(zoom: f32, points: &[glam::Vec2]) -> [f32; 4] {
    fn smooth(a: f32, b: f32, x: f32) -> f32 {
        let t = ((x - a) / (b - a)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }
    let span: f32 = points.windows(2).map(|p| p[0].distance(p[1])).sum();
    let chord = points
        .first()
        .zip(points.last())
        .map_or(0., |(a, b)| a.distance(*b));
    let folded = if span > 0.001 {
        1. - (chord / span).clamp(0., 1.)
    } else {
        1.
    };
    let tight = smooth(0.13, 0.70, folded) * (1. - smooth(40., 150., span));
    let close = smooth(1., 8., zoom);
    let core = (0.78 + 0.22 * close) * (1. - 0.23 * tight);
    let width = (0.78 + 0.22 * close) * (1. - 0.40 * tight);
    let energy = (0.84 + 0.16 * close) * (1. - 0.52 * tight);
    let extent = 1. - 0.18 * tight;
    [core, width, energy, extent]
}
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    scene: [f32; 4],
    camera: [f32; 4],
    focus: [f32; 4],
    tint: [f32; 4],
    right: [f32; 4],
    vertical: [f32; 4],
    forward: [f32; 4],
    eye: [f32; 4],
    head: [f32; 4],
    sparks: [[f32; 4]; SPARKS],
    dust_positions: [[f32; 4]; DUST_COUNT],
    dust_vectors: [[f32; 4]; DUST_COUNT],
    appearance: [f32; 4],
    spark_ages: [[f32; 4]; 4],
    geometry: [f32; 4],
    star_positions: [[f32; 4]; STAR_SPARKS],
    star_origins: [[f32; 4]; STAR_SPARKS],
    ambient_field: [[f32; 4]; AMBIENT_MAX],
}
pub struct SceneGpu {
    core: wgpu::RenderPipeline,
    head: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    curve: wgpu::Buffer,
    bind: wgpu::BindGroup,
    cache: PathCache,
    mesh: u32,
    draws: Vec<Draw>,
    indices: [wgpu::Buffer; 2],
    tolerance: f32,
    comet: Comet,
    sparkler: Sparkler,
    head_count: u32,
    ambient_count: u32,
    cache_event: Option<(u32, f32, bool)>,
}
impl SceneGpu {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Scene parameters"),
            contents: bytemuck::bytes_of(&Params {
                scene: [0.; 4],
                camera: [0.; 4],
                focus: [0.; 4],
                tint: [0.; 4],
                right: [0.; 4],
                vertical: [0.; 4],
                forward: [0.; 4],
                eye: [0.; 4],
                head: [0.; 4],
                sparks: [[0.; 4]; SPARKS],
                dust_positions: [[0.; 4]; DUST_COUNT],
                dust_vectors: [[0.; 4]; DUST_COUNT],
                appearance: [1.; 4],
                spark_ages: [[0.; 4]; 4],
                geometry: [0.; 4],
                star_positions: [[0.; 4]; STAR_SPARKS],
                star_origins: [[0.; 4]; STAR_SPARKS],
                ambient_field: [[0.; 4]; AMBIENT_MAX],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let curve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Phase-anchored cached world samples"),
            size: u64::from(CACHE_POINTS) * 16,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Curve and parameters"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: curve.as_entire_binding(),
                },
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native ribbon shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("trefoil.wgsl").into()),
        });
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let additive = wgpu::BlendState {
            color: add,
            alpha: wgpu::BlendComponent::REPLACE,
        };
        let make = |label, depth_write, compare, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: "vs",
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: "fs",
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: depth_write,
                    depth_compare: compare,
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
            })
        };
        let indices = [false, true].map(|shared| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Ribbon quads"),
                contents: bytemuck::cast_slice(&quad_indices(shared)),
                usage: wgpu::BufferUsages::INDEX,
            })
        });
        let core = make(
            "Continuously composited luminous core",
            false,
            wgpu::CompareFunction::Always,
            Some(additive),
        );
        let head = make(
            "Glowing head",
            false,
            wgpu::CompareFunction::Always,
            Some(additive),
        );
        Self {
            core,
            head,
            uniforms: uniform,
            curve,
            bind,
            cache: PathCache::default(),
            mesh: (BASE_SEGMENTS + 1) * 6,
            draws: Draw::whole(BASE_SEGMENTS),
            indices,
            tolerance: CHORD_TOLERANCE,
            comet: Comet::default(),
            sparkler: Sparkler::default(),
            head_count: (SPARKS + DUST_COUNT + 1) as u32,
            ambient_count: 0,
            cache_event: None,
        }
    }
    pub fn prepare(
        &mut self,
        queue: &wgpu::Queue,
        curve: &Curve,
        revision: u64,
        camera: &mut Camera,
        palette: Palette,
        point_effect: PointEffect,
        viewport: Viewport,
        elapsed: f32,
    ) {
        let head = curve.track(camera.phase);
        // Screen-space chord size also grows with physical resolution and perspective.
        let screen_scale = if camera.zoom >= 1.5 || camera.follow == Follow::Chase {
            (viewport.w.min(viewport.h) / 720.).max(1.)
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
        let cache_start = std::time::Instant::now();
        let (offset, slot, points, full) = self.cache.update(curve, grid, segments, revision, step);
        if !points.is_empty() {
            let capacity = PathCache::capacity(segments) as usize;
            let first = points.len().min(capacity - slot as usize);
            queue.write_buffer(
                &self.curve,
                u64::from(slot) * 16,
                bytemuck::cast_slice(&points[..first]),
            );
            if first < points.len() {
                queue.write_buffer(&self.curve, 0, bytemuck::cast_slice(&points[first..]));
            }
            self.cache_event = Some((
                points.len() as u32,
                cache_start.elapsed().as_secs_f32() * 1000.,
                full,
            ));
        } else {
            self.cache_event = None;
        }
        // Extra segment joins the last anchored grid sample to the precise head.
        self.mesh = (segments + 1) * 6;
        let local_phase = camera.phase.rem_euclid(1440.) as f32;
        let fraction = (camera.phase - curve.mesh_phase(grid as f64 * step)).max(0.) as f32;
        let target = if camera.follow == Follow::Center {
            head
        } else {
            glam::Vec3::ZERO
        };
        let basis = if camera.follow == Follow::Chase {
            Some(camera.basis(curve))
        } else {
            None
        };
        let (right, vertical, forward, eye) = basis
            .map(|b| (b.right, b.vertical, b.forward, b.eye))
            .unwrap_or((
                glam::Vec3::X,
                glam::Vec3::Y,
                glam::Vec3::Z,
                glam::Vec3::ZERO,
            ));
        if segments >= 16_384 {
            let view = camera.view.shader_index(curve);
            let (sa, ca) = camera.yaw.sin_cos();
            let (sb, cb) = camera.pitch.sin_cos();
            let row = |r: Vec3| match view {
                0 | 4 => Vec3::new(r.x, -r.y, -r.z),
                2 => Vec3::new(r.x, -r.z, r.y),
                3 => Vec3::new(r.z, r.x, r.y),
                _ => r,
            };
            let (right, up, forward, origin) = if camera.follow == Follow::Chase {
                (right, vertical, forward, eye)
            } else {
                (
                    row(Vec3::new(ca, 0., sa)),
                    row(Vec3::new(sb * sa, cb, -sb * ca)),
                    row(Vec3::new(-cb * sa, sb, cb * ca)),
                    target,
                )
            };
            let span = viewport.w.min(viewport.h);
            let scale = [
                span / viewport.w * camera.zoom / 3.65,
                span / viewport.h * camera.zoom / 3.65,
            ];
            let half_screen = viewport.w.max(viewport.h) * 0.5;
            let pixels = span * camera.zoom / 7.3;
            self.draws = self.cache.visible_draws(
                grid,
                Frustum {
                    origin,
                    right,
                    up,
                    forward,
                    scale,
                    margin: [1. + 32. / viewport.w, 1. + 32. / viewport.h],
                    perspective: camera.follow == Follow::Chase,
                },
                if camera.follow == Follow::Chase {
                    pixels.hypot(half_screen)
                } else {
                    pixels
                },
                self.tolerance,
            );
        } else {
            // Ordinary view keeps exactly the original vertex and shader path.
            self.draws = Draw::whole(segments);
        }
        let sparks = self.comet.update(
            curve,
            revision,
            camera.phase,
            elapsed,
            camera.zoom,
            point_effect,
            camera.speed(),
        );
        let (dust_positions, dust_vectors) = self.comet.dust_data(elapsed);
        let appearance = if point_effect == PointEffect::Comet {
            let scale = viewport.w.min(viewport.h) * camera.zoom / (2. * 3.65);
            let [a, b] = [camera.yaw, camera.pitch];
            let (sa, ca) = a.sin_cos();
            let (sb, cb) = b.sin_cos();
            let mut projected = [glam::Vec2::ZERO; 13];
            for (i, p) in projected.iter_mut().enumerate() {
                let q = camera.phase - i as f64 * 2.2 * f64::from(camera.speed() / 0.6);
                let world = curve.track(q);
                let v = if camera.follow == Follow::Chase {
                    let d = world - eye;
                    glam::Vec3::new(d.dot(right), d.dot(vertical), d.dot(forward))
                } else {
                    let d = world - target;
                    let d = match camera.view.shader_index(curve) {
                        0 | 4 => glam::Vec3::new(d.x, -d.y, -d.z),
                        2 => glam::Vec3::new(d.x, d.z, -d.y),
                        3 => glam::Vec3::new(d.y, d.z, d.x),
                        _ => d,
                    };
                    let x = ca * d.x + sa * d.z;
                    let z = -sa * d.x + ca * d.z;
                    glam::Vec3::new(x, cb * d.y - sb * z, sb * d.y + cb * z)
                };
                *p = glam::Vec2::new(v.x, v.y) * scale
                    / if camera.follow == Follow::Chase {
                        v.z.max(0.20)
                    } else {
                        1.
                    };
            }
            comet_appearance(camera.zoom, &projected)
        } else {
            [1.; 4]
        };

        let (star_positions, star_origins) = self.sparkler.update(
            curve,
            revision,
            camera.phase,
            elapsed,
            camera.zoom,
            point_effect,
            camera.speed(),
        );
        let (ambient_field, ambient_count) = ambient_field(elapsed, viewport);
        self.ambient_count = ambient_count;
        self.head_count = if point_effect == PointEffect::Star {
            (STAR_SPARKS + 1) as u32
        } else {
            (SPARKS + DUST_COUNT + 1) as u32
        };
        let v = Params {
            scene: [local_phase, viewport.w, viewport.h, camera.zoom],
            camera: [
                camera.yaw,
                camera.pitch,
                camera.follow as u32 as f32,
                camera.view.shader_index(curve) as f32,
            ],
            focus: [
                target.x,
                target.y,
                target.z,
                if curve.recurrence_steps.is_some() {
                    2.
                } else if curve.open {
                    1.
                } else {
                    0.
                },
            ],
            tint: palette.rgb(),
            right: [right.x, right.y, right.z, elapsed],
            vertical: [
                vertical.x,
                vertical.y,
                vertical.z,
                if point_effect == PointEffect::Star {
                    1.
                } else {
                    0.
                },
            ],
            forward: [forward.x, forward.y, forward.z, fraction],
            eye: [eye.x, eye.y, eye.z, segments as f32],
            head: [head.x, head.y, head.z, offset as f32],
            sparks,
            dust_positions,
            dust_vectors,
            appearance,
            spark_ages: self.comet.spark_ages(elapsed),
            geometry: [if curve.has_mesh_warp() { 1. } else { 0. }, 0., 0., 0.],
            star_positions,
            star_origins,
            ambient_field,
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&v));
    }
    pub fn take_cache_event(&mut self) -> Option<(u32, f32, bool)> {
        self.cache_event.take()
    }
    pub fn paint<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, vp: Viewport) {
        pass.set_viewport(vp.x, vp.y, vp.w, vp.h, 0., 1.);
        pass.set_bind_group(0, &self.bind, &[]);
        if self.ambient_count > 0 {
            pass.set_pipeline(&self.head);
            let start = 3 * self.mesh + ((SPARKS + DUST_COUNT + 1) as u32) * 6;
            pass.draw(start..start + self.ambient_count * 6, 0..1);
        }
        pass.set_pipeline(&self.core);
        for draw in &self.draws {
            pass.set_index_buffer(
                self.indices[usize::from(draw.shared)].slice(..),
                wgpu::IndexFormat::Uint16,
            );
            let mut done = 0;
            while done < draw.count {
                let count = (draw.count - done).min(QUADS);
                let first = draw.first + (done << draw.level);
                let part = first << 4 | u32::from(draw.shared) << 3 | draw.level;
                pass.draw_indexed(0..count * 6, 0, part..part + 1);
                done += count;
            }
        }
        pass.set_pipeline(&self.head);
        pass.draw(3 * self.mesh..3 * self.mesh + self.head_count * 6, 0..1);
    }
}
pub fn depth_texture(device: &wgpu::Device, w: u32, h: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("Scene depth"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}
pub async fn request_device(
    adapter: &wgpu::Adapter,
) -> Result<(wgpu::Device, wgpu::Queue), wgpu::RequestDeviceError> {
    adapter
        .request_device(
            &wgpu::DeviceDescriptor {
                label: Some("MathSaver device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults()
                    .using_resolution(adapter.limits()),
            },
            None,
        )
        .await
}
pub fn encode_frame(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &SceneGpu,
    ui: &mut egui_wgpu::Renderer,
    color: &wgpu::TextureView,
    depth: &wgpu::TextureView,
    vp: Viewport,
    ctx: &egui::Context,
    output: egui::FullOutput,
    dimensions: [u32; 2],
) {
    let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: dimensions,
        pixels_per_point: output.pixels_per_point,
    };
    for (id, delta) in &output.textures_delta.set {
        ui.update_texture(device, queue, *id, delta);
    }
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Native frame"),
    });
    let commands = ui.update_buffers(device, queue, &mut enc, &jobs, &screen);
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        scene.paint(&mut pass, vp);
    }
    if !jobs.is_empty() {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Transparent interface"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        ui.render(&mut pass, &jobs, &screen);
    }
    queue.submit(commands.into_iter().chain(Some(enc.finish())));
    for id in &output.textures_delta.free {
        ui.free_texture(id);
    }
}
pub struct Renderer {
    pub adapter_name: String,
    pub(crate) instance: wgpu::Instance,
    pub(crate) adapter: wgpu::Adapter,
    surface: wgpu::Surface<'static>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth: wgpu::TextureView,
    pub scene: SceneGpu,
    ui: egui_wgpu::Renderer,
    pending_textures: egui::TexturesDelta,
}
impl Renderer {
    pub async fn new(window: Arc<Window>) -> Result<Self, Box<dyn std::error::Error>> {
        let size = window.inner_size();
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window)?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
            })
            .await
            .ok_or("No compatible graphics adapter")?;
        let info = adapter.get_info();
        let adapter_name = format!("{} ({:?})", info.name, info.backend);
        eprintln!("Graphics adapter: {:?}", info);
        let (device, queue) = request_device(&adapter).await?;
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: if format.is_srgb() {
                vec![format.remove_srgb_suffix()]
            } else {
                vec![]
            },
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        let depth = depth_texture(&device, config.width, config.height);
        let display_format = format.remove_srgb_suffix();
        let scene = SceneGpu::new(&device, display_format);
        let ui = egui_wgpu::Renderer::new(&device, display_format, None, 1);
        Ok(Self {
            adapter_name,
            instance,
            adapter,
            surface,
            device,
            queue,
            config,
            depth,
            scene,
            ui,
            pending_textures: Default::default(),
        })
    }
    pub fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.device, &self.config);
        self.depth = depth_texture(&self.device, size.width, size.height);
    }
    pub fn dimensions(&self) -> [u32; 2] {
        [self.config.width, self.config.height]
    }
    pub fn render(
        &mut self,
        vp: Viewport,
        ctx: &egui::Context,
        mut output: egui::FullOutput,
    ) -> Result<(), wgpu::SurfaceError> {
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(error) => {
                self.pending_textures.append(output.textures_delta);
                return Err(error);
            }
        };
        self.pending_textures
            .append(std::mem::take(&mut output.textures_delta));
        output.textures_delta = std::mem::take(&mut self.pending_textures);
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.config.format.remove_srgb_suffix()),
            ..Default::default()
        });
        let dim = self.dimensions();
        encode_frame(
            &self.device,
            &self.queue,
            &self.scene,
            &mut self.ui,
            &view,
            &self.depth,
            vp,
            ctx,
            output,
            dim,
        );
        frame.present();
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn high_zoom_raises_mesh_density_only_as_needed() {
        use super::segments_for_zoom;
        assert_eq!(segments_for_zoom(1.), 4096);
        assert_eq!(segments_for_zoom(2.), 8192);
        assert_eq!(segments_for_zoom(4.), 16384);
        assert_eq!(segments_for_zoom(8.), 32768);
        assert_eq!(segments_for_zoom(16.), 65536);
        assert_eq!(segments_for_zoom(32.), 131072);
    }
    #[test]
    fn wave_mesh_doubles_detail_and_preserves_exact_curve() {
        let c = crate::curve::compile(
            &crate::curve::builtin_formulas()
                .unwrap()
                .into_iter()
                .find(|f| f.name == "Wave")
                .unwrap(),
        )
        .unwrap();
        for zoom in [1., 3., 8., 16., 32.] {
            let old = super::segments_for_zoom(zoom);
            let new = super::continuous_segments(old);
            assert_eq!(new, old * 2);
            assert!(new <= super::MAX_SEGMENTS);
            assert!(new * 6 < old * 18);
            let step = super::HISTORY / f64::from(old);
            let mut old_error = 0f32;
            let mut new_error = 0f32;
            // Mathematical path itself is untouched; finer samples reduce chord error.
            for i in 0..(720. / step).ceil() as u32 {
                let a = f64::from(i) * step;
                let b = a + step;
                let m = (a + b) * 0.5;
                old_error = old_error.max(c.track(m).distance(c.track(a).lerp(c.track(b), 0.5)));
                for (u, v) in [(a, m), (m, b)] {
                    new_error = new_error.max(
                        c.track((u + v) * 0.5)
                            .distance(c.track(u).lerp(c.track(v), 0.5)),
                    );
                }
            }
            assert!(
                new_error < old_error * 0.70,
                "{zoom}x {new_error} vs {old_error}"
            );
        }
    }
    #[test]
    fn recurrence_grid_keeps_every_iterate_on_a_vertex() {
        for n in [32, 384, 1001, 2048] {
            for zoom in [1., 8., 16.] {
                let target = super::segments_for_zoom(zoom);
                let segments = super::recurrence_segments(target, n);
                assert_eq!(segments % n as u32, 0);
                assert!(segments <= super::MAX_SEGMENTS);
                let (_, step) = super::phase_grid_with_history(0., segments, 720.);
                assert!(((720. / n as f64) / step - (segments / n as u32) as f64).abs() < 1e-8);
            }
        }
    }
    // Explicit, serialized offscreen render benchmark. No disk/frame readback.
    // Use identical harness on baseline with its original depth attachment.
    #[test]
    #[ignore = "explicit render performance measurement"]
    fn follow_modes_gpu_benchmark() {
        // Real GPU time of the scene pass, exact chords against merged ones, in
        // one process and alternating, so clock changes affect both the same way.
        use super::*;
        const PASSES: u32 = 8;
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: None,
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
        }))
        .expect("benchmark needs a GPU adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("GPU benchmark"),
                required_features: wgpu::Features::TIMESTAMP_QUERY,
                required_limits:
                    wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            },
            None,
        ))
        .expect("benchmark needs GPU timestamps");
        let env = |name: &str, default: u32| {
            std::env::var(name)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        };
        let frames = env("MATHSAVER_BENCH_FRAMES", 40).clamp(4, 600);
        let (w, h) = (
            env("MATHSAVER_BENCH_WIDTH", 3440),
            env("MATHSAVER_BENCH_HEIGHT", 1440),
        );
        let row = (w * 4).div_ceil(256) * 256;
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: None,
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        });
        let buffer = |size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        use wgpu::BufferUsages as Use;
        let resolve = buffer(16, Use::QUERY_RESOLVE | Use::COPY_SRC);
        let times = buffer(16, Use::COPY_DST | Use::MAP_READ);
        let pixels = buffer(u64::from(row * h), Use::COPY_DST | Use::MAP_READ);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let depth = depth_texture(&device, w, h);
        let vp = Viewport::for_scene(w, h, false, false, 1.);
        let read = |buffer: &wgpu::Buffer| -> Vec<u8> {
            buffer
                .slice(..)
                .map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::Maintain::Wait);
            let bytes = buffer.slice(..).get_mapped_range().to_vec();
            buffer.unmap();
            bytes
        };
        let render = |scene: &SceneGpu, copy: bool| -> f64 {
            let mut enc = device.create_command_encoder(&Default::default());
            // Several passes per submit keep the GPU busy enough for a steady clock.
            for n in 0..PASSES {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &depth,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.),
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                        query_set: &queries,
                        beginning_of_pass_write_index: (n == 0).then_some(0),
                        end_of_pass_write_index: (n + 1 == PASSES).then_some(1),
                    })
                    .filter(|_| n == 0 || n + 1 == PASSES),
                    occlusion_query_set: None,
                });
                scene.paint(&mut pass, vp);
            }
            enc.resolve_query_set(&queries, 0..2, &resolve, 0);
            enc.copy_buffer_to_buffer(&resolve, 0, &times, 0, 16);
            if copy {
                enc.copy_texture_to_buffer(
                    texture.as_image_copy(),
                    wgpu::ImageCopyBuffer {
                        buffer: &pixels,
                        layout: wgpu::ImageDataLayout {
                            offset: 0,
                            bytes_per_row: Some(row),
                            rows_per_image: None,
                        },
                    },
                    texture.size(),
                );
            }
            queue.submit(Some(enc.finish()));
            let t = read(&times);
            let at = |i: usize| u64::from_ne_bytes(t[i..i + 8].try_into().unwrap());
            at(8).saturating_sub(at(0)) as f64 * f64::from(queue.get_timestamp_period())
                / 1e6
                / f64::from(PASSES)
        };
        eprintln!(
            "BENCH {w}x{h}, {frames} frames, {}",
            adapter.get_info().name
        );
        for formula in crate::curve::builtin_formulas().unwrap() {
            if !["Trefoil", "Christmas tree", "Sin-Cos Map"].contains(&formula.name.as_str()) {
                continue;
            }
            let curve = crate::curve::compile(&formula).unwrap();
            for (mode, follow, zoom) in [
                ("orbit 1x", Follow::Orbit, 1.),
                ("chase 3x", Follow::Chase, 3.),
                ("chase 16x", Follow::Chase, 16.),
                ("center 16x", Follow::Center, 16.),
                ("center 64x", Follow::Center, 64.),
            ] {
                let mut cam = Camera::default();
                cam.set_follow(follow);
                cam.zoom = zoom;
                let mut scenes = [0., CHORD_TOLERANCE].map(|tolerance| {
                    let mut scene = SceneGpu::new(&device, format);
                    scene.tolerance = tolerance;
                    scene
                });
                let mut gpu = [Vec::new(), Vec::new()];
                let mut cpu = [Vec::new(), Vec::new()];
                let mut chords = [0u64; 2];
                let mut images = [Vec::new(), Vec::new()];
                for i in 0..frames + 6 {
                    cam.advance(1. / 60., true);
                    for k in if i % 2 == 0 { [0, 1] } else { [1, 0] } {
                        let begin = std::time::Instant::now();
                        scenes[k].prepare(
                            &queue,
                            &curve,
                            1,
                            &mut cam,
                            Palette::Garland,
                            PointEffect::Star,
                            vp,
                            i as f32 / 60.,
                        );
                        let prepare = begin.elapsed().as_secs_f64() * 1000.;
                        let last = i == frames + 5;
                        let ms = render(&scenes[k], last);
                        if i >= 6 {
                            gpu[k].push(ms);
                            cpu[k].push(prepare);
                            chords[k] += scenes[k]
                                .draws
                                .iter()
                                .map(|d| u64::from(d.vertices()))
                                .sum::<u64>();
                        }
                        if last {
                            images[k] = read(&pixels);
                        }
                    }
                }
                let median = |v: &mut Vec<f64>| {
                    v.sort_by(f64::total_cmp);
                    v[v.len() / 2]
                };
                if let Ok(dir) = std::env::var("MATHSAVER_BENCH_DUMP") {
                    for (name, data) in ["exact", "merged"].iter().zip(&images) {
                        std::fs::write(format!("{dir}/{} {mode} {name}.rgba", formula.name), data)
                            .unwrap();
                    }
                }
                let diffs: Vec<u8> = images[0]
                    .iter()
                    .zip(&images[1])
                    .map(|(a, b)| a.abs_diff(*b))
                    .collect();
                eprintln!(
                    "BENCH {:<14} {mode:<10} gpu ms {:6.2} -> {:5.2} | prepare ms {:.2} -> {:.2} | vertices {:6} -> {:6} | draws {:3} | image max {} over8 {}",
                    formula.name,
                    median(&mut gpu[0]),
                    median(&mut gpu[1]),
                    median(&mut cpu[0]),
                    median(&mut cpu[1]),
                    chords[0] / u64::from(frames),
                    chords[1] / u64::from(frames),
                    scenes[1].draws.len(),
                    diffs.iter().max().unwrap(),
                    diffs.iter().filter(|d| **d > 8).count(),
                );
            }
        }
    }
    #[test]
    #[ignore = "holds a steady frame rate so that a GPU load counter can be read"]
    fn paced_full_frames() {
        use super::*;
        let text = |name: &str| std::env::var(name).unwrap_or_default();
        let number = |name: &str, default: f32| text(name).parse().unwrap_or(default);
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: None,
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
        }))
        .expect("needs a GPU adapter");
        let (device, queue) = pollster::block_on(request_device(&adapter)).unwrap();
        let (w, h) = (number("W", 3440.) as u32, number("H", 1440.) as u32);
        let format = wgpu::TextureFormat::Bgra8Unorm;
        let view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let depth = depth_texture(&device, w, h);
        let profile = std::env::temp_dir().join(format!("mathsaver-paced-{}", std::process::id()));
        let mut app = crate::app::App::new(Some(profile), false).unwrap();
        app.palette = Palette::Garland;
        app.point_effect = PointEffect::Star;
        let name = Some(text("CURVE")).filter(|n| !n.is_empty());
        app.choose_named(name.as_deref().unwrap_or("Christmas tree"))
            .unwrap();
        app.focus = text("UI") == "0";
        app.camera.set_follow(match text("MODE").as_str() {
            "center" => Follow::Center,
            "orbit" => Follow::Orbit,
            _ => Follow::Chase,
        });
        app.camera.zoom = number("ZOOM", app.camera.zoom);
        let mut scene = SceneGpu::new(&device, format);
        scene.tolerance = number("TOL", CHORD_TOLERANCE);
        if text("SCENE") == "0" {
            scene.draws.clear();
        }
        let mut ui = egui_wgpu::Renderer::new(&device, format, None, 1);
        let ctx = egui::Context::default();
        crate::app::App::apply_style(&ctx);
        let fps = f64::from(number("FPS", 60.));
        let start = std::time::Instant::now();
        let mut frame = 0u32;
        while start.elapsed().as_secs_f32() < number("SECONDS", 6.) {
            let due = std::time::Duration::from_secs_f64(f64::from(frame) / fps);
            if let Some(wait) = due.checked_sub(start.elapsed()) {
                std::thread::sleep(wait);
            }
            frame += 1;
            app.camera.advance(1. / fps as f32, true);
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::Vec2::new(w as f32, h as f32),
                    )),
                    time: Some(start.elapsed().as_secs_f64()),
                    ..Default::default()
                },
                |ctx| app.ui(ctx),
            );
            let vp = Viewport::for_scene(w, h, false, app.focus, 1.);
            scene.prepare(
                &queue,
                &app.curve,
                app.revision,
                &mut app.camera,
                app.palette,
                app.point_effect,
                vp,
                start.elapsed().as_secs_f32(),
            );
            if text("SCENE") == "0" {
                scene.draws.clear();
            }
            encode_frame(
                &device,
                &queue,
                &scene,
                &mut ui,
                &view,
                &depth,
                vp,
                &ctx,
                output,
                [w, h],
            );
            device.poll(wgpu::Maintain::Wait);
        }
        eprintln!(
            "PACED {:.1} fps",
            f64::from(frame) / start.elapsed().as_secs_f64()
        );
    }
    /// Vertices and pixels the GPU really shades per frame, for every formula in
    /// every camera mode. Counts do not depend on the speed of the machine, so
    /// this also works on a software GPU in CI (it is required there, see
    /// `MATHSAVER_REQUIRE_GPU`). If a limit fails, make the frame cheaper; raise
    /// the limit only together with a measurement on a real GPU.
    #[test]
    fn frame_work_stays_within_budget() {
        use super::*;
        // Thousands per frame, worst formula: vertices, pixels. About 20% above
        // Mesa llvmpipe, which counts whole 2x2 pixel blocks (a real GPU reports less).
        const LIMITS: [(&str, Follow, f32, u64, u64); 5] = [
            ("orbit 1x", Follow::Orbit, 1., 20, 3_000),
            ("chase 3x", Follow::Chase, 3., 92, 5_200),
            ("chase 16x", Follow::Chase, 16., 20, 1_550),
            ("center 16x", Follow::Center, 16., 12, 1_500),
            ("center 64x", Follow::Center, 64., 4, 500),
        ];
        let required = std::env::var_os("MATHSAVER_REQUIRE_GPU").is_some();
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: None,
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
        }))
        .filter(|a| {
            a.features()
                .contains(wgpu::Features::PIPELINE_STATISTICS_QUERY)
        });
        let Some(adapter) = adapter else {
            assert!(!required, "no GPU adapter with pipeline statistics");
            eprintln!("skipped: no GPU adapter with pipeline statistics");
            return;
        };
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: None,
                required_features: wgpu::Features::PIPELINE_STATISTICS_QUERY,
                required_limits:
                    wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            },
            None,
        ))
        .unwrap();
        let (w, h) = (1920, 1080);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let depth = depth_texture(&device, w, h);
        let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: None,
            ty: wgpu::QueryType::PipelineStatistics(
                wgpu::PipelineStatisticsTypes::VERTEX_SHADER_INVOCATIONS
                    | wgpu::PipelineStatisticsTypes::FRAGMENT_SHADER_INVOCATIONS,
            ),
            count: 1,
        });
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage,
                mapped_at_creation: false,
            })
        };
        use wgpu::BufferUsages as Use;
        let resolve = buffer(Use::QUERY_RESOLVE | Use::COPY_SRC);
        let counts = buffer(Use::COPY_DST | Use::MAP_READ);
        let vp = Viewport::for_scene(w, h, false, false, 1.);
        let formulas = crate::curve::builtin_formulas().unwrap();
        let mut failures = Vec::new();
        for (mode, follow, zoom, max_vertices, max_pixels) in LIMITS {
            let mut worst = [(0, ""); 2];
            for formula in &formulas {
                let curve = crate::curve::compile(formula).unwrap();
                let mut scene = SceneGpu::new(&device, format);
                let mut cam = Camera::default();
                cam.set_follow(follow);
                cam.zoom = zoom;
                let mut sums = [0; 2];
                const FRAMES: u32 = 4;
                for i in 0..FRAMES {
                    // Spread the frames over the path, not over one place.
                    cam.phase += 97.;
                    cam.advance(1. / 60., true);
                    scene.prepare(
                        &queue,
                        &curve,
                        1,
                        &mut cam,
                        Palette::Garland,
                        PointEffect::Star,
                        vp,
                        i as f32 / 60.,
                    );
                    let mut enc = device.create_command_encoder(&Default::default());
                    {
                        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: None,
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view: &view,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                    store: wgpu::StoreOp::Store,
                                },
                            })],
                            depth_stencil_attachment: Some(
                                wgpu::RenderPassDepthStencilAttachment {
                                    view: &depth,
                                    depth_ops: Some(wgpu::Operations {
                                        load: wgpu::LoadOp::Clear(1.),
                                        store: wgpu::StoreOp::Discard,
                                    }),
                                    stencil_ops: None,
                                },
                            ),
                            timestamp_writes: None,
                            occlusion_query_set: None,
                        });
                        pass.begin_pipeline_statistics_query(&queries, 0);
                        scene.paint(&mut pass, vp);
                        pass.end_pipeline_statistics_query();
                    }
                    enc.resolve_query_set(&queries, 0..1, &resolve, 0);
                    enc.copy_buffer_to_buffer(&resolve, 0, &counts, 0, 16);
                    queue.submit(Some(enc.finish()));
                    counts
                        .slice(..)
                        .map_async(wgpu::MapMode::Read, |r| r.unwrap());
                    device.poll(wgpu::Maintain::Wait);
                    {
                        let mapped = counts.slice(..).get_mapped_range();
                        for (sum, bytes) in sums.iter_mut().zip(mapped.chunks_exact(8)) {
                            *sum += u64::from_ne_bytes(bytes.try_into().unwrap());
                        }
                    }
                    counts.unmap();
                }
                for (worst, sum) in worst.iter_mut().zip(sums) {
                    *worst = (*worst).max((sum / u64::from(FRAMES) / 1000, &formula.name));
                }
            }
            let [vertices, pixels] = worst;
            let line = format!(
                "{mode}: vertices {}k of {max_vertices}k ({}), pixels {}k of {max_pixels}k ({})",
                vertices.0, vertices.1, pixels.0, pixels.1
            );
            eprintln!("WORK {line}");
            if vertices.0 > max_vertices || pixels.0 > max_pixels {
                failures.push(line);
            }
        }
        assert!(
            failures.is_empty(),
            "the frame became more expensive for the GPU:\n{}",
            failures.join("\n")
        );
    }
    #[test]
    fn block_culling_only_removes_complete_outside_geometry() {
        use super::*;
        let f = Frustum {
            origin: Vec3::ZERO,
            right: Vec3::X,
            up: Vec3::Y,
            forward: Vec3::Z,
            scale: [2., 2.],
            margin: [1.03, 1.03],
            perspective: false,
        };
        let bounds = |min, max| BlockBounds {
            min,
            max,
            count: (BLOCK + 1) as u16,
        };
        assert!(f.outside(bounds(Vec3::new(0.7, -0.1, 1.), Vec3::new(1.0, 0.1, 1.1))));
        assert!(!f.outside(bounds(Vec3::new(-1., -0.1, 1.), Vec3::new(1., 0.1, 1.1))));
        assert!(!f.outside(BlockBounds {
            count: 1,
            ..bounds(Vec3::splat(9.), Vec3::splat(10.))
        }));
        let f = Frustum {
            perspective: true,
            ..f
        };
        assert!(f.outside(bounds(Vec3::new(1., 0., 0.5), Vec3::new(1.1, 0.1, 1.))));
        assert!(!f.outside(bounds(Vec3::new(1., 0., 0.5), Vec3::new(1.1, 0.1, 4.))));
        assert!(f.outside(bounds(Vec3::splat(-2.), Vec3::splat(-1.))));
        assert!(!f.outside(bounds(Vec3::splat(-1.), Vec3::splat(1.))));
        let mut cache = PathCache {
            segments: 1024,
            ..Default::default()
        };
        for k in -16..0 {
            cache
                .bounds
                .insert(k, bounds(Vec3::splat(20.), Vec3::splat(21.)));
        }
        // Use extreme horizontal bounds rather than far perspective depth.
        let ortho = Frustum {
            perspective: false,
            ..f
        };
        let head = Draw::new(1024, 1025, 0, false);
        assert_eq!(cache.visible_draws(0, ortho, 100., 0.1), vec![head]);
        cache.bounds.remove(&-8);
        assert_eq!(
            cache.visible_draws(0, ortho, 100., 0.1),
            vec![Draw::new(512, 576, 0, false), head]
        );
    }
    #[test]
    fn ring_cache_updates_small_batches_without_periodic_rebuilds() {
        use super::{phase_grid, PathCache, CACHE_PREFETCH};
        let curve = crate::curve::compile(&crate::curve::builtin_formulas().unwrap()[0]).unwrap();
        let n = 4096;
        let (g, step) = phase_grid(165., n);
        let mut cache = PathCache::default();
        let cap = PathCache::capacity(n) as usize;
        let mut ring = vec![[0.; 4]; cap];
        for advance in 0..(cap as i64 * 3) {
            let grid = g + advance;
            let (offset, slot, points, full) = cache.update(&curve, grid, n, 42, step);
            assert_eq!(full, advance == 0);
            if advance > 0 {
                assert!(points.len() <= CACHE_PREFETCH as usize + 1);
            }
            for (i, p) in points.iter().enumerate() {
                ring[(slot as usize + i) % cap] = *p;
            }
            for k in [
                -1,
                0,
                10,
                n as i64 / 2,
                n as i64,
                n as i64 + 1,
                n as i64 + 2,
            ] {
                let phase = curve.mesh_phase((grid - i64::from(n) + k) as f64 * step);
                let p = curve.track(phase);
                assert_eq!(
                    ring[(i64::from(offset) + k).rem_euclid(cap as i64) as usize],
                    [p.x, p.y, p.z, phase.rem_euclid(1440.) as f32]
                );
            }
        }
        assert!(cache.update(&curve, g, n, 42, step).3);
        assert!(cache.update(&curve, g, n, 43, step).3);
    }
    #[test]
    fn old_dust_keeps_its_emission_direction_across_turn_and_expires() {
        let formulas = crate::curve::builtin_formulas().unwrap();
        let curve = crate::curve::compile(
            formulas
                .iter()
                .find(|f| f.name == "Christmas tree")
                .unwrap(),
        )
        .unwrap();
        let mut c = super::Comet::default();
        c.update(&curve, 1, 719.4, 0., 1., super::PointEffect::Comet, 0.6);
        let old = *c.dust.last().unwrap();
        let before = old.sample(0.10);
        c.update(&curve, 1, 720.7, 0.10, 1., super::PointEffect::Comet, 0.6);
        let retained = c.dust.iter().find(|p| p.born == old.born).unwrap();
        assert_eq!(retained.direction, old.direction);
        assert_eq!(retained.sample(0.10), before);
        assert_ne!(old.sample(0.20).0, old.sample(0.10).0);
        c.update(&curve, 1, 739., 1.0, 1., super::PointEffect::Comet, 0.6);
        assert!(c.dust.iter().all(|p| p.born > old.born));
        c.update(&curve, 1, 740., 1.1, 1., super::PointEffect::Star, 0.6);
        assert!(c.dust.is_empty());
    }
    #[test]
    fn comet_particles_move_independently_and_expire() {
        use super::{Comet, PointEffect, SPARK_LIFETIME};
        let curve = crate::curve::compile(&crate::curve::builtin_formulas().unwrap()[0]).unwrap();
        let mut comet = Comet::default();
        comet.update(&curve, 1, 200., 0., 1., PointEffect::Comet, 0.6);
        let spark = *comet.sparks.last().unwrap();
        let a = spark.sample(0.);
        let b = spark.sample(0.2);
        assert!(a[3] > b[3]);
        assert_ne!(&a[..3], &b[..3]);
        comet.update(&curve, 1, 250., 0.2, 1., PointEffect::Comet, 0.6);
        let old = comet.sparks.iter().find(|p| p.born == spark.born).unwrap();
        assert_eq!(old.sample(0.2), b);
        comet.update(
            &curve,
            1,
            275.,
            SPARK_LIFETIME as f32 + 0.1,
            1.,
            PointEffect::Comet,
            0.6,
        );
        assert!(comet.sparks.iter().all(|p| p.born > spark.born));
        let data = comet.update(&curve, 1, 275., 1., 1., PointEffect::Star, 0.6);
        assert!(data.iter().all(|p| p[3] == 0.));
    }
    #[test]
    fn analytic_stripe_energy_is_stable_across_subpixel_displacement() {
        fn strength(d: f64, fade: f64, new: bool) -> f64 {
            let g = 12. * fade;
            let m = 7. * fade;
            let r = 1.2 * fade;
            let sq = d * d;
            if new {
                if d.abs() > (12. * fade).max(1.2 * fade + 2.4) {
                    return 0.;
                }
                let u = ((fade - 0.35) / 0.45).clamp(0., 1.);
                let aa = 1.2 + (0.52 - 1.2) * u * u * (3. - 2. * u);
                let gw = (g * g + 1.44).sqrt();
                let mw = (m * m + 1.44).sqrt();
                let rw = (r * r + aa * aa).sqrt();
                0.035 * (-4. * sq / (gw * gw)).exp() * g / gw
                    + 0.18 * (-4. * sq / (mw * mw)).exp() * m / mw
                    + 1.15 * (-2.7 * sq / (rw * rw)).exp() * r / rw
            } else {
                let rw = (r * r + 0.52 * 0.52).sqrt();
                (if d.abs() <= g {
                    0.035 * (-4. * sq / (g * g)).exp()
                } else {
                    0.
                }) + (if d.abs() <= m {
                    0.18 * (-4. * sq / (m * m)).exp()
                } else {
                    0.
                }) + (if d.abs() <= r + 1.2 {
                    1.15 * (-2.7 * sq / (rw * rw)).exp() * r / rw
                } else {
                    0.
                })
            }
        }
        for fade in [0.05, 0.1, 0.25, 0.5, 0.75, 1.] {
            for deg in [0_f64, 17., 45., 89.] {
                let (s, c) = deg.to_radians().sin_cos();
                let ratio = |new: bool| {
                    let energies: Vec<f64> = (0..=16)
                        .map(|phase| {
                            let shift = f64::from(phase) / 16.;
                            let mut total = 0.;
                            for y in -44..=44 {
                                for x in -44..=44 {
                                    let x = f64::from(x) + 0.5;
                                    let y = f64::from(y) + 0.5;
                                    let d = -x * s + y * c - shift;
                                    let along = x * c + y * s;
                                    total += strength(d, fade, new) * (-along * along / 260.).exp();
                                }
                            }
                            total
                        })
                        .collect();
                    energies.iter().copied().fold(0., f64::max)
                        / energies.iter().copied().fold(f64::INFINITY, f64::min)
                };
                let old = ratio(false);
                let new = ratio(true);
                assert!(
                    new <= 1.13 && new <= old.max(1.035),
                    "{fade} {deg}: {old} -> {new}"
                );
            }
        }
    }
    #[test]
    fn actual_gpu_ring_append_matches_fresh_scene_after_old_rebuild_boundary() {
        use super::*;
        let instance = wgpu::Instance::default();
        let Some(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: false,
            }))
        else {
            return;
        };
        let (device, queue) = pollster::block_on(request_device(&adapter)).unwrap();
        let curve = crate::curve::compile(&crate::curve::builtin_formulas().unwrap()[0]).unwrap();
        let size = [320, 240];
        let vp = Viewport::for_scene(size[0], size[1], false, true, 1.);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let mut rolling = SceneGpu::new(&device, format);
        let mut fresh = SceneGpu::new(&device, format);
        rolling.tolerance = 0.;
        let mut cam = Camera::default();
        cam.set_follow(Follow::Center);
        let mut full = 0;
        let mut appended = 0;
        for i in 0..=90 {
            cam.phase = 220. + f64::from(i) * 1.5;
            rolling.prepare(
                &queue,
                &curve,
                1,
                &mut cam,
                Palette::Gold,
                PointEffect::Star,
                vp,
                i as f32 / 60.,
            );
            if let Some((count, _, all)) = rolling.take_cache_event() {
                if all {
                    full += 1;
                } else {
                    assert!(count < 100);
                    appended += 1;
                }
            }
            queue.submit(std::iter::empty());
        }
        assert_eq!(full, 1);
        assert!(appended > 1);
        fresh.prepare(
            &queue,
            &curve,
            1,
            &mut cam,
            Palette::Gold,
            PointEffect::Star,
            vp,
            1.5,
        );
        // Reference draw submits every ribbon (no CPU block culling).
        fresh.draws = Draw::whole(fresh.cache.segments);
        // Compare only geometry and luminous nucleus: the live sparkler
        // has independent emission history, intentionally not fresh-cache identical.
        rolling.head_count = 1;
        fresh.head_count = 1;
        let render = |scene: &SceneGpu| -> Vec<u8> {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("ring equality target"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = tex.create_view(&Default::default());
            let depth = depth_texture(&device, size[0], size[1]);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(size[0] * size[1] * 4),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &depth,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.),
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                scene.paint(&mut pass, vp);
            }
            enc.copy_texture_to_buffer(
                wgpu::ImageCopyTexture {
                    texture: &tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::ImageCopyBuffer {
                    buffer: &buffer,
                    layout: wgpu::ImageDataLayout {
                        offset: 0,
                        bytes_per_row: Some(size[0] * 4),
                        rows_per_image: Some(size[1]),
                    },
                },
                wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
            );
            queue.submit(Some(enc.finish()));
            let (tx, rx) = std::sync::mpsc::channel();
            buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                tx.send(r).unwrap();
            });
            device.poll(wgpu::Maintain::Wait);
            rx.recv().unwrap().unwrap();
            let bytes = buffer.slice(..).get_mapped_range().to_vec();
            buffer.unmap();
            bytes
        };
        let a = render(&rolling);
        let b = render(&fresh);
        assert!(a.chunks_exact(4).any(|p| p[0] > 8));
        assert_eq!(
            a, b,
            "ring update must equal fresh scene for identical phase and camera"
        );
        // Merged chords must not be visible either.
        rolling.tolerance = CHORD_TOLERANCE;
        rolling.prepare(
            &queue,
            &curve,
            1,
            &mut cam,
            Palette::Gold,
            PointEffect::Star,
            vp,
            1.5,
        );
        rolling.head_count = 1;
        assert!(rolling.draws.iter().any(|d| d.level > 0));
        let merged = render(&rolling);
        let changed = merged
            .chunks_exact(4)
            .zip(b.chunks_exact(4))
            .filter(|(m, e)| m.iter().zip(*e).any(|(m, e)| m.abs_diff(*e) > 8))
            .count();
        let largest = merged.iter().zip(&b).map(|(m, e)| m.abs_diff(*e)).max();
        eprintln!("Merged chords: {changed} pixels differ by more than 8, at most {largest:?}");
        assert!(changed * 1000 < b.len() / 4, "{changed} pixels changed");
        eprintln!(
            "Actual GPU ring append equality: {appended} bounded updates, {} identical RGBA pixels",
            a.len() / 4
        );
    }
    #[test]
    fn projected_smooth_chord_receipt() {
        use crate::camera::{Camera, Follow};
        use crate::curve::{builtin_formulas, compile_resolution, STEPS};
        use glam::{Vec2, Vec3};
        for f in builtin_formulas().unwrap() {
            if f.recurrence.is_some() {
                continue;
            }
            let old = compile_resolution(&f, STEPS * 8).unwrap();
            let new = crate::curve::compile(&f).unwrap();
            let reference = compile_resolution(&f, STEPS * 128).unwrap();
            let phases = if f.name == "Christmas tree" {
                vec![
                    120., 299.62, 319.5, 338.4, 348.421, 360., 371.6, 400., 492.04, 620.,
                ]
            } else {
                vec![220., 570.]
            };
            for (zoom, follow) in [
                (1., Follow::Orbit),
                (3., Follow::Chase),
                (8., Follow::Chase),
                (16., Follow::Chase),
                (32., Follow::Chase),
                (64., Follow::Chase),
                (3., Follow::Center),
                (8., Follow::Center),
                (16., Follow::Center),
                (32., Follow::Center),
                (64., Follow::Center),
            ] {
                let detail = zoom * if follow == Follow::Chase { 2. } else { 1. };
                let segments = super::continuous_segments(super::segments_for_zoom(detail));
                let mut worst = [(0.0f32, 0.0f64, 0.0f64); 2];
                let mut far = [(0.0f32, 0.0f64, 0.0f64); 2];
                for phase in &phases {
                    let mut cam = Camera::default();
                    cam.set_follow(follow);
                    cam.zoom = zoom;
                    cam.phase = *phase;
                    let basis = if follow == Follow::Chase {
                        Some(cam.basis(&new))
                    } else {
                        None
                    };
                    let target = if follow == Follow::Center {
                        new.track(*phase)
                    } else {
                        Vec3::ZERO
                    };
                    let project = |p: Vec3| -> Option<Vec2> {
                        let (v, z) = if let Some(b) = basis {
                            let d = p - b.eye;
                            let v = Vec3::new(d.dot(b.right), d.dot(b.vertical), d.dot(b.forward));
                            if v.z < 0.205 {
                                return None;
                            }
                            (v, v.z)
                        } else {
                            let d = p - target;
                            (Vec3::new(d.x, -d.y, -d.z), 1.)
                        };
                        Some(Vec2::new(v.x, -v.y) * 720. * zoom / (2. * 3.65 * z))
                    };
                    for (j, curve) in [&old, &new].into_iter().enumerate() {
                        let segments = if j == 0 {
                            segments
                        } else {
                            super::warped_segments(segments, detail, curve.has_mesh_warp())
                        };
                        let coordinate = if j == 0 {
                            *phase
                        } else {
                            curve.mesh_coordinate(*phase)
                        };
                        let (grid, step) = super::phase_grid(coordinate, segments);
                        let start = (grid - i64::from(segments)) as f64 * step;
                        for i in 0..segments {
                            let x = start + i as f64 * step;
                            let q = if j == 0 { x } else { curve.mesh_phase(x) };
                            let q1 = if j == 0 {
                                x + step
                            } else {
                                curve.mesh_phase(x + step)
                            };
                            let Some(mid) = project(reference.track((q + q1) * 0.5)) else {
                                continue;
                            };
                            if mid.x.abs() > 645. || mid.y.abs() > 365. {
                                continue;
                            }
                            let (Some(a), Some(b)) =
                                (project(curve.track(q)), project(curve.track(q1)))
                            else {
                                continue;
                            };
                            let d = b - a;
                            let u = (mid - a).dot(d) / d.length_squared().max(1e-12);
                            let e = mid.distance(a + d * u.clamp(0., 1.));
                            if e > worst[j].0 {
                                worst[j] = (e, *phase, q);
                            }
                            let wrapped = q.rem_euclid(720.);
                            if !(330. ..=390.).contains(&wrapped) && e > far[j].0 {
                                far[j] = (e, *phase, q);
                            }
                        }
                    }
                }
                eprintln!(
                    "Projected {} zoom {} {:?} N {} max old/new {:?}, outside central star {:?}",
                    f.name, zoom, follow, segments, worst, far
                );
                assert!(
                    worst[1].0 <= worst[0].0 + 0.025,
                    "{} {zoom} {:?}: {:?}",
                    f.name,
                    follow,
                    worst
                );
                if f.name == "Christmas tree" && worst[0].0 > 1.0 {
                    assert!(worst[1].0 < worst[0].0 * 0.8, "tree {:?}", worst);
                }
            }
        }
    }
    #[test]
    fn sparkler_radial_world_emissions_are_bounded_continuous_and_independent() {
        use super::{PointEffect, Sparkler, STAR_INTERVAL, STAR_MAX_LIFETIME, STAR_SPARKS};
        let curve = crate::curve::compile(&crate::curve::builtin_formulas().unwrap()[0]).unwrap();
        assert!(STAR_MAX_LIFETIME / STAR_INTERVAL < STAR_SPARKS as f64);
        let mut s = Sparkler::default();
        let (p, o) = s.update(&curve, 1, 719.9, 0., 64., PointEffect::Star, 0.6);
        assert!(p.iter().any(|a| a[3] > 0.));
        let spark = *s.sparks.iter().find(|p| p.born < -0.10).unwrap();
        let before = spark.sample(0.).0;
        let _ = s.update(&curve, 1, 720.1, 0.01, 64., PointEffect::Star, 0.6);
        let stored = s.sparks.iter().find(|p| p.born == spark.born).unwrap();
        assert_eq!(stored.velocity, spark.velocity);
        assert_ne!(stored.sample(0.01).0, before);
        assert!(
            spark.sample(spark.born).0[3] == 0.
                && spark.sample(spark.born + spark.lifetime + 0.001).0[3] == 0.
        );
        for axis in 0..3 {
            assert!(
                s.sparks.iter().any(|p| p.velocity[axis] > 0.)
                    && s.sparks.iter().any(|p| p.velocity[axis] < 0.)
            );
        }
        let (empty, _) = s.update(&curve, 1, 720.2, 0.02, 64., PointEffect::Comet, 0.6);
        assert!(empty.iter().all(|p| *p == [0.; 4]));
        assert!(o.iter().all(|p| p[3] >= 0. && p[3] <= 1.));
    }
    #[test]
    fn ambient_glints_are_bounded_deterministic_and_absent_in_focus() {
        use super::{ambient_field, Viewport, AMBIENT_MAX};
        let vp = Viewport::for_scene(1280, 720, false, false, 1.);
        let (a, n) = ambient_field(3., vp);
        assert_eq!((a, n), ambient_field(3., vp));
        assert!(n > 10 && n <= AMBIENT_MAX as u32);
        assert!(a
            .iter()
            .all(|p| p[0].abs() <= 1. && p[1].abs() <= 1. && p[2] >= 0. && p[2] <= 0.44));
        for i in 0..720 {
            let (a, _) = ambient_field(i as f32 / 60., vp);
            let (b, _) = ambient_field((i + 1) as f32 / 60., vp);
            for (a, b) in a.iter().zip(b.iter()) {
                if a[0] != b[0] || a[1] != b[1] {
                    assert!(a[2] < 0.002 && b[2] < 0.002);
                } else {
                    assert!((a[2] - b[2]).abs() < 0.015);
                }
            }
        }
        let clean = Viewport::for_scene(1280, 720, false, true, 1.);
        assert_eq!(ambient_field(3., clean).1, 0);
    }
    #[test]
    fn comet_sparks_keep_independent_longer_narrow_emissions() {
        use super::{Comet, SPARKS, SPARK_INTERVAL, SPARK_LIFETIME};
        assert!(SPARK_LIFETIME > 0.72 && SPARK_LIFETIME / SPARK_INTERVAL < SPARKS as f64);
        let formulas = crate::curve::builtin_formulas().unwrap();
        let curve =
            crate::curve::compile(formulas.iter().find(|f| f.name == "Trefoil").unwrap()).unwrap();
        let mut comet = Comet::default();
        for i in 0..16 {
            comet.emit(&curve, 220. + i as f64, 0., 1.);
        }
        for (i, spark) in comet.sparks.iter().enumerate() {
            let phase = 220. + i as f64;
            let tangent = (curve.track(phase + 0.15) - curve.track(phase - 0.15)).normalize();
            let longitudinal = -spark.velocity.dot(tangent);
            let transverse = (spark.velocity + tangent * longitudinal).length();
            assert!(longitudinal >= 0.719 && transverse >= 0.074 && transverse <= 0.112);
            assert!(transverse / longitudinal < 0.16);
            assert!(spark.sample(0.5)[3] > 0.);
        }
        assert!(comet.sparks.iter().all(|p| p.sample(1.)[3] == 0.));
    }
    #[test]
    fn comet_compacts_smoothly_at_folded_projected_turns() {
        use glam::Vec2;
        let straight = [Vec2::ZERO, Vec2::new(10., 0.), Vec2::new(20., 0.)];
        let folded = [Vec2::ZERO, Vec2::new(10., 0.), Vec2::ZERO];
        let a = super::comet_appearance(1., &straight);
        let b = super::comet_appearance(1., &folded);
        assert!(b[0] < a[0] && b[1] < a[1] && b[2] < a[2]);
        for p in [&straight, &folded] {
            let mut previous = super::comet_appearance(1., p);
            for i in 1..=150 {
                let next = super::comet_appearance(1. + i as f32 * 0.1, p);
                assert!(next.iter().all(|v| v.is_finite() && *v >= 0.35 && *v <= 1.));
                assert!(next
                    .iter()
                    .zip(previous)
                    .all(|(a, b)| (a - b).abs() < 0.008));
                previous = next;
            }
        }
        assert_eq!(super::comet_appearance(16., &straight), [1.; 4]);
    }
    #[test]
    fn shader_is_valid_wgsl() {
        let module = naga::front::wgsl::parse_str(include_str!("trefoil.wgsl")).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }
    #[test]
    fn menus_and_focus_leave_full_scene_viewport_unchanged() {
        for editor in [false, true] {
            for focus in [false, true] {
                let vp = super::Viewport::for_scene(1920, 1080, editor, focus, 1.5);
                assert_eq!((vp.x, vp.y, vp.w, vp.h), (0., 0., 1920., 1080.));
            }
        }
    }
}
