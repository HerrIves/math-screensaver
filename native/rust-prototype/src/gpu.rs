use crate::{
    camera::{Camera, Follow, TransitionPose},
    curve::Curve,
};
use glam::{Vec2, Vec3};
use std::{
    collections::BTreeMap,
    ops::Range,
    sync::{mpsc, Arc},
};
use wgpu::util::DeviceExt;
use winit::{dpi::PhysicalSize, window::Window};

#[path = "changing_attractor_gpu.rs"]
mod changing_attractor_gpu;
#[path = "electric_discharge.rs"]
mod electric_discharge;
#[path = "ribbon_program.rs"]
mod ribbon_program;
#[path = "transition_program.rs"]
mod transition_program;
use ribbon_program::{RibbonCache, RibbonKey};

const BASE_SEGMENTS: u32 = 4096;
const MAX_SEGMENTS: u32 = BASE_SEGMENTS * 64;
const CACHE_EXTRA: u32 = 1024;
const HISTORY: f64 = 10080.;
const CACHE_POINTS: u32 = MAX_SEGMENTS + CACHE_EXTRA + 4;
// Static fractal context shares otherwise unused tail space when rendering
// bounded discrete meshes. No additional buffer or ordinary-scene allocation.
const CONTEXT_MAX_EDGES: u32 = 16384;
const CONTEXT_START: u32 = CACHE_POINTS - CONTEXT_MAX_EDGES * 2;
// The two approved bounded line presets may have up to 7^5 exact edges.
const TRAJECTORY_MAX_EDGES: u32 = 16807;
const TRAJECTORY_START: u32 = CACHE_POINTS - TRAJECTORY_MAX_EDGES * 2;
fn context_segments(curve: &Curve) -> (Vec<[f32; 4]>, u32) {
    if curve.context_stride == 0 {
        return (Vec::new(), 0);
    }
    let mut result = Vec::new();
    fn push_layer(result: &mut Vec<[f32; 4]>, points: &[Vec3], stride: usize, strength: f32) {
        let n = points.len() - 1;
        let mut start = 0;
        while start < n {
            let end = (start + stride).min(n);
            for v in [points[start], points[end]] {
                result.push([v.x, v.y, v.z, strength]);
            }
            start = end;
        }
    }
    let coarse;
    if curve.context_stride == crate::curve::TRAJECTORY_CONTEXT {
        push_layer(&mut result, &curve.points, 1, 0.42);
        coarse = (result.len() / 2) as u32;
        assert!(coarse <= TRAJECTORY_MAX_EDGES);
        return (result, coarse);
    }
    if curve.context_stride == 8 {
        for (i, points) in curve.context_levels.iter().enumerate() {
            push_layer(
                &mut result,
                points,
                if i == 0 { 6 } else { 2 },
                if i == 0 { 0.25 } else { 0.32 },
            );
        }
        coarse = (result.len() / 2) as u32;
        // Both actual smooth ancestor resolutions are cached at selection.
        // Fine version is used only when magnification resolves the chords.
        for (i, points) in curve.context_levels.iter().enumerate() {
            push_layer(&mut result, points, 1, if i == 0 { 0.25 } else { 0.32 });
        }
    } else {
        // Original finest edges and two ancestral recursion chord layers:
        // the endpoints at indices divisible by a recursion factor are the
        // actual ancestor knots of the old Koch/dragon construction.
        push_layer(&mut result, &curve.points, 1, 0.43);
        let parent = curve.context_stride.max(4);
        push_layer(&mut result, &curve.points, parent, 0.19);
        push_layer(&mut result, &curve.points, parent * 4, 0.11);
        coarse = (result.len() / 2) as u32;
    }
    assert!(result.len() / 2 <= CONTEXT_MAX_EDGES as usize);
    (result, coarse)
}
const CONTEXT_BLOCK: usize = 32;
#[derive(Clone)]
struct ContextBlock {
    edges: Range<u32>,
    min: Vec3,
    max: Vec3,
}
fn context_blocks(points: &[[f32; 4]], first: u32, last: u32) -> Vec<ContextBlock> {
    (first..last)
        .step_by(CONTEXT_BLOCK)
        .map(|start| {
            let end = (start + CONTEXT_BLOCK as u32).min(last);
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for p in &points[start as usize * 2..end as usize * 2] {
                let v = Vec3::new(p[0], p[1], p[2]);
                lo = lo.min(v);
                hi = hi.max(v);
            }
            ContextBlock {
                edges: start..end,
                min: lo,
                max: hi,
            }
        })
        .collect()
}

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
    fine: BTreeMap<i64, BlockBounds>,
}
const BLOCK: i64 = 256;
const MINI: i64 = 32;
const MINI_MIN_SEGMENTS: u32 = 65_536;
const INDEX_SEGMENTS: u32 = 16_384;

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
    fn complete(self, width: i64) -> bool {
        i64::from(self.count) == width + 1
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
    w_offset: f32,
}
impl Frustum {
    fn outside(self, b: BlockBounds) -> bool {
        self.outside_width(b, BLOCK)
    }
    fn outside_width(self, b: BlockBounds, width: i64) -> bool {
        if !b.complete(width) {
            return false;
        }
        self.outside_box(b.min, b.max)
    }
    fn outside_box(self, min: Vec3, max: Vec3) -> bool {
        let center = (min + max) * 0.5 - self.origin;
        let extent = (max - min) * 0.5;
        let min_dot = |axis: Vec3| axis.dot(center) - axis.abs().dot(extent);
        // Keep a margin beyond the shader's 12px ribbon width (14px for fire/electric) and
        // float error; reject only blocks strictly outside a common plane.
        let x = self.scale[0];
        let y = self.scale[1];
        let mx = self.margin[0];
        let my = self.margin[1];
        if self.perspective {
            if self.w_offset == 0. {
                // Keep the original manual perspective cull arithmetic.
                if min_dot(-self.forward) > -0.199 {
                    return true;
                }
                return [
                    self.right * x - self.forward * mx,
                    -self.right * x - self.forward * mx,
                    self.up * y - self.forward * my,
                    -self.up * y - self.forward * my,
                ]
                .iter()
                .any(|&axis| min_dot(axis) > 0.001);
            }
            if min_dot(-self.forward) > self.w_offset - 0.199 {
                return true;
            }
            [
                (self.right * x - self.forward * mx, mx),
                (-self.right * x - self.forward * mx, mx),
                (self.up * y - self.forward * my, my),
                (-self.up * y - self.forward * my, my),
            ]
            .iter()
            .any(|&(axis, margin)| min_dot(axis) > margin * self.w_offset + 0.001)
        } else {
            min_dot(self.right * x) > mx + 0.001
                || min_dot(-self.right * x) > mx + 0.001
                || min_dot(self.up * y) > my + 0.001
                || min_dot(-self.up * y) > my + 0.001
        }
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
            self.fine.clear();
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
        fn aggregate(
            bounds_map: &mut BTreeMap<i64, BlockBounds>,
            first: i64,
            points: &[[f32; 4]],
            width: i64,
        ) {
            let mut i = 0;
            while i < points.len() {
                let at = first + i as i64;
                let block = at.div_euclid(width);
                let boundary = at.rem_euclid(width) == 0;
                let n = ((block + 1) * width - at) as usize;
                let end = (i + n).min(points.len());
                let world = |p: &[f32; 4]| Vec3::new(p[0], p[1], p[2]);
                let first_world = world(&points[i]);
                if boundary {
                    bounds_map
                        .entry(block - 1)
                        .and_modify(|b| b.include(first_world))
                        .or_insert_with(|| BlockBounds::new(first_world));
                }
                let mut bounds = BlockBounds::new(first_world);
                for p in &points[i + 1..end] {
                    bounds.include(world(p));
                }
                bounds_map
                    .entry(block)
                    .and_modify(|b| {
                        b.min = b.min.min(bounds.min);
                        b.max = b.max.max(bounds.max);
                        b.count += bounds.count;
                    })
                    .or_insert(bounds);
                i = end;
            }
        }
        if segments >= 16_384 && !points.is_empty() {
            let oldest = self.end - cap + 1;
            aggregate(&mut self.bounds, first, &points, BLOCK);
            self.bounds.retain(|&key, _| (key + 1) * BLOCK >= oldest);
            if segments >= MINI_MIN_SEGMENTS {
                aggregate(&mut self.fine, first, &points, MINI);
                self.fine.retain(|&key, _| (key + 1) * MINI >= oldest);
            }
        }
        (self.slot(grid - i64::from(segments)), slot, points, full)
    }
    fn visible_minis(&self, grid: i64, frustum: Frustum) -> Vec<i32> {
        let start = grid - i64::from(self.segments);
        let mut blocks = Vec::new();
        let mut coarse = start.div_euclid(BLOCK);
        while coarse * BLOCK < grid {
            if !self
                .bounds
                .get(&coarse)
                .is_some_and(|&b| frustum.outside(b))
            {
                let first = (coarse * BLOCK).max(start).div_euclid(MINI);
                let end = ((coarse + 1) * BLOCK).min(grid);
                let mut mini = first;
                while mini * MINI < end {
                    if !self
                        .fine
                        .get(&mini)
                        .is_some_and(|&b| frustum.outside_width(b, MINI))
                    {
                        blocks.push((mini * MINI - start) as i32);
                    }
                    mini += 1;
                }
            }
            coarse += 1;
        }
        blocks
    }
    fn visible_ranges(&self, grid: i64, frustum: Frustum) -> Vec<Range<u32>> {
        let start = grid - i64::from(self.segments);
        let mut ranges: Vec<Range<u32>> = Vec::new();
        let mut pos = start;
        while pos < grid {
            let block = pos.div_euclid(BLOCK);
            let end = ((block + 1) * BLOCK).min(grid);
            if !self.bounds.get(&block).is_some_and(|&b| frustum.outside(b)) {
                let r = (pos - start) as u32..(end - start) as u32;
                // Coalesce short rejected gaps to avoid excessive draw calls.
                if let Some(last) = ranges
                    .last_mut()
                    .filter(|last| last.end + BLOCK as u32 >= r.start)
                {
                    last.end = r.end;
                } else {
                    ranges.push(r);
                }
            }
            pos = end;
        }
        // Exact moving head is not a cache endpoint. Always draw it.
        if let Some(last) = ranges
            .last_mut()
            .filter(|last| last.end + BLOCK as u32 >= self.segments)
        {
            last.end = self.segments + 1;
        } else {
            ranges.push(self.segments..self.segments + 1);
        }
        // Bound CPU draw submission overhead; merging only adds geometry.
        while ranges.len() > 64 {
            ranges = ranges
                .chunks(2)
                .map(|p| p[0].start..p.last().unwrap().end)
                .collect();
        }
        ranges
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
    Neon,
    Silver,
    Stardust,
    NeonTube,
    NeonArc,
    GoldSatin,
    GoldMirror,
    SilverMercury,
    SilverChrome,
    StardustNebula,
    StardustTrail,
    YellowArrow,
    FireEmber,
    FireMolten,
    WaterCaustic,
    WaterCurrent,
    WindZephyr,
    WindSirocco,
    ElectricLightning,
    ElectricCorona,
    // Retired internal fixture for historical discharge/shader regressions.
    // Deliberately absent from ALL; normal UI and profile loading cannot select it.
    ElectricGap,
}
impl Palette {
    pub const ALL: [Self; 26] = [
        Self::Gold,
        Self::Teal,
        Self::Blue,
        Self::Violet,
        Self::Pink,
        Self::Garland,
        Self::Neon,
        Self::Silver,
        Self::Stardust,
        Self::NeonTube,
        Self::NeonArc,
        Self::GoldSatin,
        Self::GoldMirror,
        Self::SilverMercury,
        Self::SilverChrome,
        Self::StardustNebula,
        Self::StardustTrail,
        Self::YellowArrow,
        Self::FireEmber,
        Self::FireMolten,
        Self::WaterCaustic,
        Self::WaterCurrent,
        Self::WindZephyr,
        Self::WindSirocco,
        Self::ElectricLightning,
        Self::ElectricCorona,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Gold => "Gold",
            Self::Teal => "Teal",
            Self::Blue => "Blue",
            Self::Violet => "Violet",
            Self::Pink => "Pink",
            Self::Garland => "Garland",
            Self::Neon => "Neon",
            Self::Silver => "Silver",
            Self::Stardust => "Stardust",
            Self::NeonTube => "Neon Tube",
            Self::NeonArc => "Neon Arc",
            Self::GoldSatin => "Gold Satin",
            Self::GoldMirror => "Gold Mirror",
            Self::SilverMercury => "Silver Mercury",
            Self::SilverChrome => "Silver Chrome",
            Self::StardustNebula => "Stardust Nebula",
            Self::StardustTrail => "Stardust Trail",
            Self::YellowArrow => "Yellow Arrow",
            Self::FireEmber => "Fire Ember",
            Self::FireMolten => "Fire Molten",
            Self::WaterCaustic => "Water Caustic",
            Self::WaterCurrent => "Water Current",
            Self::WindZephyr => "Wind Zephyr",
            Self::WindSirocco => "Wind Sirocco",
            Self::ElectricLightning => "Electric Lightning",
            Self::ElectricCorona => "Electric Corona",
            Self::ElectricGap => "Electric Gap",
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
            // Electric lime is distinguishable from both existing cyan Teal
            // and the coloured-bulb Garland. The same hot core and restrained
            // Gaussian glow remain; no new light/particle geometry.
            Self::Neon => [160, 255, 36],
            Self::Silver => [203, 224, 240],
            Self::Stardust => [165, 150, 199],
            Self::NeonTube => [255, 75, 35],
            Self::NeonArc => [101, 156, 255],
            Self::GoldSatin => [219, 164, 83],
            Self::GoldMirror => [250, 216, 152],
            Self::SilverMercury => [211, 221, 231],
            Self::SilverChrome => [240, 244, 249],
            Self::StardustNebula => [179, 160, 240],
            Self::StardustTrail => [205, 184, 231],
            Self::YellowArrow => [255, 215, 34],
            Self::FireEmber => [255, 105, 24],
            Self::FireMolten => [255, 65, 21],
            Self::WaterCaustic => [80, 236, 231],
            Self::WaterCurrent => [32, 149, 255],
            Self::WindZephyr => [156, 229, 200],
            Self::WindSirocco => [223, 177, 115],
            Self::ElectricLightning => [180, 219, 255],
            Self::ElectricCorona => [170, 125, 255],
            Self::ElectricGap => [143, 166, 239],
        };
        egui::Color32::from_rgb(r, g, b)
    }
    // geometry.w is reserved for optical materials; tint.w remains Garland.
    fn material_id(self) -> f32 {
        match self {
            Self::NeonTube => 1.,
            Self::NeonArc => 2.,
            Self::GoldSatin => 3.,
            Self::GoldMirror => 4.,
            Self::SilverMercury => 5.,
            Self::SilverChrome => 6.,
            Self::StardustNebula => 7.,
            Self::StardustTrail => 8.,
            Self::YellowArrow => 9.,
            Self::FireEmber => 10.,
            Self::FireMolten => 11.,
            Self::WaterCaustic => 12.,
            Self::WaterCurrent => 13.,
            Self::WindZephyr => 14.,
            Self::WindSirocco => 15.,
            Self::ElectricLightning => 16.,
            Self::ElectricCorona => 17.,
            Self::ElectricGap => 19.,
            _ => 0.,
        }
    }
    fn discharge(self) -> bool {
        self == Self::ElectricGap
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
    SparkFlint,
    ChristmasStar,
}
// Slow, independent optical diffraction-length modulation. Only the rays
// move; the white core, halo, particle emission, and background stay unchanged.
// Evaluate once per frame, rather than evaluating trigonometry per pixel.
fn christmas_ray_lengths(seconds: f32) -> [f32; 4] {
    let t = f64::from(seconds);
    let wave =
        |period: f64, phase: f64| (std::f64::consts::TAU * (t / period) + phase).sin() as f32;
    [
        1.0 + 0.39 * wave(3.6, 0.20) + 0.08 * wave(6.7, 1.2),
        1.0 + 0.39 * wave(4.4, 2.45) + 0.08 * wave(7.6, 0.4),
        1.0 + 0.34 * wave(3.9, 3.40) + 0.07 * wave(5.8, 2.2),
        1.0 + 0.34 * wave(4.8, 5.15) + 0.07 * wave(6.9, 0.8),
    ]
}

impl PointEffect {
    pub const ALL: [Self; 4] = [
        Self::Comet,
        Self::Star,
        Self::SparkFlint,
        Self::ChristmasStar,
    ];
    // Integer mode remains 0..3, optional exact binary fraction never crosses
    // any existing half-integer shader selection threshold.
    fn shader_mode(self, match_palette: bool) -> f32 {
        let mode = match self {
            Self::Comet => 0.,
            Self::ChristmasStar => 1.,
            Self::Star => 2.,
            Self::SparkFlint => 3.,
        };
        mode + if match_palette { 0.125 } else { 0. }
    }
    pub fn is_star(self) -> bool {
        matches!(self, Self::Star | Self::SparkFlint | Self::ChristmasStar)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Comet => "Comet",
            Self::Star => "Spark Needle",
            Self::SparkFlint => "Spark Flint",
            Self::ChristmasStar => "Christmas Star",
        }
    }
    pub fn profile_label(self) -> &'static str {
        if self == Self::Star {
            "Star"
        } else {
            self.label()
        }
    }
    pub fn from_label(value: Option<&str>) -> Self {
        match value {
            Some("Spark Needle" | "Spark" | "Star") => Self::Star,
            Some("Spark Flint") => Self::SparkFlint,
            Some("Christmas Star") => Self::ChristmasStar,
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
// Leave the raster viewport full-size. At the wide Orbit composition only,
// reserve the clock/greeting's space with the *projection*, not a smaller
// clip volume. Ease the framing out on magnification and during Auto flights.
fn holiday_framing(
    curve: &Curve,
    camera: &Camera,
    viewport: Viewport,
    transition: Option<TransitionPose>,
    (clock, greeting): (bool, bool),
) -> Option<(f32, Vec3)> {
    if !curve.xy_upright || !viewport.ambient || !(clock || greeting) || camera.zoom >= 1.5 {
        return None;
    }
    let tracking = match transition {
        Some(pose) => pose.tracking,
        None if camera.follow == Follow::Orbit => 0.,
        None => 1.,
    };
    let amount = smooth01((1.5 - camera.zoom) * 2.) * (1. - tracking);
    if amount <= 0. {
        return None;
    }
    let zoom = camera.zoom * (1. - 0.1 * amount);
    let direction = if clock { -0.1 } else { 0.1 };
    let offset = direction * amount;
    let up = if let Some(pose) = transition {
        pose.up
    } else {
        let (sa, ca) = camera.yaw.sin_cos();
        let (sb, cb) = camera.pitch.sin_cos();
        let r = Vec3::new(sb * sa, cb, -sb * ca);
        match camera.view.shader_index(curve) {
            0 | 4 => Vec3::new(r.x, -r.y, -r.z),
            2 => Vec3::new(r.x, -r.z, r.y),
            3 => Vec3::new(r.z, r.x, r.y),
            _ => r,
        }
    };
    Some((
        zoom,
        up * (offset * 3.65 * viewport.h / (viewport.w.min(viewport.h) * zoom)),
    ))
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
const fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    x
}
const fn rand01(seed: u32) -> f32 {
    (hash32(seed) >> 8) as f32 * (1. / 16777216.)
}
fn smooth01(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
#[derive(Clone, Copy)]
struct DistantStar {
    xy: [f32; 2],
    peak: f32,
    size: f32,
    inverse_period: f64,
    phase: f64,
    flare_center: f32,
    parallax: f32,
}
// Stable, deterministic sky anchors. Compute the seeded constants at compile
// time; no per-frame hashing, random relocation, allocation or buffer growth.
const fn distant_stars() -> [DistantStar; AMBIENT_MAX] {
    let mut stars = [DistantStar {
        xy: [0.; 2],
        peak: 0.,
        size: 0.,
        inverse_period: 0.,
        phase: 0.,
        flare_center: 0.,
        parallax: 0.,
    }; AMBIENT_MAX];
    let mut i = 0;
    while i < AMBIENT_MAX {
        let seed = (i as u32 + 1).wrapping_mul(0x9e3779b9);
        stars[i] = DistantStar {
            xy: [
                rand01(seed ^ 0x91c3) * 1.88 - 0.94,
                rand01(seed ^ 0x5e21) * 1.88 - 0.94,
            ],
            peak: 0.20 + 0.275 * rand01(seed ^ 0x7a35),
            size: 3.0 + 2.9 * rand01(seed ^ 0x9d1c),
            inverse_period: 1. / (8. + 9. * rand01(seed ^ 0x2c37)) as f64,
            phase: rand01(seed ^ 0x52bc) as f64,
            flare_center: 0.30 + 0.40 * rand01(seed ^ 0x64cd),
            parallax: 0.45 + 0.55 * rand01(seed ^ 0x7ed2),
        };
        i += 1;
    }
    stars
}
const DISTANT_STARS: [DistantStar; AMBIENT_MAX] = distant_stars();
#[derive(Default)]
struct DistantDrift {
    current: Vec2,
    elapsed: Option<f32>,
}
impl DistantDrift {
    fn update(&mut self, elapsed: f32, target: Vec2) -> Vec2 {
        // A slow bounded displacement rather than zooming or teleporting the
        // sky; an explicit camera-mode reframe also eases the sky itself.
        if let Some(previous) = self.elapsed {
            let dt = (elapsed - previous).clamp(0., 0.1);
            self.current = self.current.lerp(target, dt / (0.65 + dt));
        } else {
            self.current = target;
        }
        self.elapsed = Some(elapsed);
        self.current
    }
}
fn distant_shift(
    camera: &Camera,
    curve: &Curve,
    center_target: Vec3,
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
) -> Vec2 {
    let (turn, origin) = if camera.follow == Follow::Chase {
        (
            Vec2::new(forward.x, forward.y),
            Vec2::new(eye.dot(right), eye.dot(up)),
        )
    } else {
        let origin = camera.view.project_for_curve(center_target, curve);
        (
            Vec2::new(camera.yaw.sin(), camera.pitch.sin()),
            origin.truncate(),
        )
    };
    // These are very distant light sources. Ignore magnification and use a
    // bounded low-amplitude translation in screen pixels, independent of
    // formula scale, zoom and output resolution. At most 21 px on each axis.
    let bounded = origin / (Vec2::splat(2.) + origin.abs());
    -14. * turn - 7. * bounded
}
fn ambient_field(
    elapsed: f32,
    viewport: Viewport,
    drift: Vec2,
    festive: bool,
) -> ([[f32; 4]; AMBIENT_MAX], u32) {
    let mut field = [[0.; 4]; AMBIENT_MAX];
    if !viewport.ambient {
        return (field, 0);
    }
    let n =
        ((viewport.w * viewport.h / (1280. * 720.) * 42.).round() as usize).clamp(12, AMBIENT_MAX);
    let t = f64::from(elapsed.max(0.));
    // Convert once per frame; additionally bound small viewport movement so
    // stars remain within the sky, even at the edge of a tiny preview.
    let drift = (drift * Vec2::new(2. / viewport.w, 2. / viewport.h))
        .clamp(Vec2::splat(-0.055), Vec2::splat(0.055));
    for (index, (p, star)) in field
        .iter_mut()
        .zip(DISTANT_STARS.iter())
        .take(n)
        .enumerate()
    {
        let cycle = t * star.inverse_period + star.phase;
        let fraction = cycle.fract();
        let age = (fraction / 0.75) as f32;
        // A faint resting glint with a perceptible, independently timed
        // bright pulse. The slightly brighter and larger glow keeps its
        // existing smooth timing and duty cycle.
        let envelope = smooth01(age / 0.23) * smooth01((1. - age) / 0.31);
        let flare = smooth01(1. - (age - star.flare_center).abs() / 0.10);
        let mut light = star.peak * envelope * (0.40 + 1.85 * flare);
        let mut size = star.size;
        // A rare Garland burst occupies the end of the existing dark interval.
        // Encode signed progress in the otherwise-zero light slot: same
        // four-float ABI, anchors and count; only the intended radius grows.
        if festive && age >= 1. {
            let start = 0.79 + 0.10 * f64::from(star.flare_center);
            let progress = (fraction - start) / 0.10;
            let turn = (cycle.floor() as u64) % 11;
            if progress > 0. && progress < 1. && (turn + index as u64 * 7) % 11 == 0 {
                light = -(progress as f32);
                size = 7.2;
            }
        }
        *p = [
            star.xy[0] + drift.x * star.parallax,
            star.xy[1] + drift.y * star.parallax,
            light,
            size,
        ];
    }
    (field, n as u32)
}
/// Reuse the existing sky quads, no per-frame allocation or particle buffer.
/// All anchors get their first burst within 3.2 seconds, then independent
/// repeating bursts, with enough time left at the end for the final fade.
fn new_year_field(field: &mut [[f32; 4]; AMBIENT_MAX], count: u32, age: f32, viewport: Viewport) {
    if !(0. ..60.).contains(&age) {
        return;
    }
    let scale = (viewport.w.min(viewport.h) / 720.).clamp(0.5, 1.65);
    for (index, star) in field.iter_mut().take(count as usize).enumerate() {
        let seed = &DISTANT_STARS[index];
        let offset = (seed.phase * 2.8) as f32;
        let period = 4.5 + 2.8 * seed.flare_center;
        let since_first = age - offset;
        if since_first < 0. {
            continue;
        }
        let since_burst = since_first % period;
        let duration = 2.15 + 0.65 * seed.parallax;
        let start = age - since_burst;
        if since_burst > 0. && since_burst < duration && start + duration <= 60. {
            star[2] = -(since_burst / duration);
            star[3] = (35. + seed.parallax * 23.) * scale;
        }
    }
}
#[derive(Clone, Copy)]
struct StarSpark {
    born: f64,
    origin: Vec3,
    velocity: Vec3,
    acceleration: Vec3,
    trail: f32,
    lifetime: f64,
    energy: f32,
}
impl StarSpark {
    fn ballistic(self, seconds: f32) -> Vec3 {
        self.origin + self.velocity * seconds + self.acceleration * (0.5 * seconds * seconds)
    }
    fn molten_segment(self, time: f64, start: f32, end: f32, tip: bool) -> ([f32; 4], [f32; 4]) {
        let seconds = (time - self.born).max(0.) as f32;
        let age = (seconds / self.lifetime as f32).clamp(0., 1.);
        let light = self.energy * smooth01(seconds / 0.012) * (1. - age).powf(1.15);
        let tip_pos = self.ballistic(end);
        let tail_pos = self.ballistic(start);
        (
            [tip_pos.x, tip_pos.y, tip_pos.z, light],
            [
                tail_pos.x,
                tail_pos.y,
                tail_pos.z,
                age + if tip { 2. } else { 0. },
            ],
        )
    }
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
    effect: Option<PointEffect>,
}
// These are the exact R112 material endpoints. Compute seed-dependent
// colors on the host only for matching Needle/Flint; the large FXC fragment
// branch no longer needs to compile. Existing uniform payload is unchanged.
fn spark_material_endpoints(palette: Palette, seed: f32) -> Option<([f32; 4], [f32; 4])> {
    let v = |r, g, b| [r, g, b, 0.];
    let mix =
        |a: [f32; 4], b: [f32; 4], t: f32| std::array::from_fn(|i| a[i] * (1. - t) + b[i] * t);
    Some(match palette {
        Palette::Garland => {
            let cool = [
                v(1., 0.08, 0.08),
                v(1., 0.80, 0.06),
                v(0.10, 1., 0.22),
                v(0.03, 0.72, 1.),
                v(0.24, 0.20, 1.),
                v(0.98, 0.13, 0.80),
            ][((seed.clamp(0., 1.) * 6.) as usize).min(5)];
            (cool, mix(cool, v(1., 1., 1.), 0.38))
        }
        Palette::NeonArc => (
            mix(v(0.50, 0.025, 1.), v(0.10, 0.55, 1.), seed),
            mix(v(0.79, 0.83, 1.), v(0.61, 1., 1.), seed),
        ),
        Palette::StardustNebula => {
            let cool = mix(
                v(0.23, 0.57, 1.),
                mix(v(0.53, 0.40, 0.95), v(1., 0.54, 0.77), seed),
                seed,
            );
            (cool, mix(cool, v(0.85, 0.87, 1.), 0.60))
        }
        Palette::StardustTrail => (
            mix(v(0.23, 0.57, 1.), v(0.53, 0.40, 0.95), seed),
            mix(
                v(0.85, 0.87, 1.),
                v(1., 0.72, 0.43),
                (seed * 2. - 0.8).max(0.),
            ),
        ),
        Palette::NeonTube => (v(1., 0.18, 0.028), v(1., 0.82, 0.54)),
        Palette::GoldSatin => (v(0.98, 0.42, 0.09), v(1., 0.76, 0.38)),
        Palette::GoldMirror => (v(0.82, 0.44, 0.11), v(1., 0.96, 0.85)),
        Palette::SilverMercury => (v(0.70, 0.80, 0.91), v(0.96, 0.98, 1.)),
        Palette::SilverChrome => (v(0.53, 0.59, 0.66), v(0.96, 0.98, 1.)),
        Palette::YellowArrow => (v(1., 0.46, 0.012), v(1., 0.99, 0.73)),
        Palette::FireEmber => (v(1., 0.20, 0.009), v(1., 0.65, 0.13)),
        Palette::FireMolten => (v(1., 0.085, 0.005), v(1., 0.83, 0.31)),
        Palette::WaterCaustic => (v(0.65, 0.81, 1.), v(0.96, 0.98, 1.)),
        Palette::WaterCurrent => (v(0.14, 0.37, 1.), v(0.72, 0.86, 1.)),
        Palette::WindZephyr => (v(0.82, 0.88, 0.96), v(0.96, 0.98, 1.)),
        Palette::WindSirocco => (v(0.72, 0.59, 0.40), v(0.94, 0.85, 0.67)),
        Palette::ElectricLightning => (v(0.12, 0.36, 1.), v(0.77, 0.92, 1.)),
        Palette::ElectricCorona => (v(0.48, 0.24, 1.), v(0.82, 0.70, 1.)),
        Palette::ElectricGap => (v(0.46, 0.35, 1.), v(0.87, 0.93, 1.)),
        _ => return None,
    })
}
fn spark_emission_seed(energy: f32) -> f32 {
    ((energy - 0.66) / 0.33).clamp(0., 1.)
}

impl Sparkler {
    #[cfg(test)]
    fn write_palette_seeds(&self, effect: PointEffect, output: &mut [[f32; 4]; SPARKS]) {
        let slots = if effect == PointEffect::SparkFlint {
            2
        } else {
            1
        };
        for (i, spark) in self.sparks.iter().take(STAR_SPARKS / slots).enumerate() {
            let seed = spark_emission_seed(spark.energy);
            for j in 0..slots {
                let slot = i * slots + j;
                output[slot / 4][slot % 4] = seed;
            }
        }
    }
    fn write_palette_inks(
        &self,
        effect: PointEffect,
        palette: Palette,
        sparks: &mut [[f32; 4]; SPARKS],
        cools: &mut [[f32; 4]; DUST_COUNT],
        hots: &mut [[f32; 4]; DUST_COUNT],
    ) {
        let slots = if effect == PointEffect::SparkFlint {
            2
        } else {
            1
        };
        for (i, spark) in self.sparks.iter().take(STAR_SPARKS / slots).enumerate() {
            if let Some((cool, hot)) =
                spark_material_endpoints(palette, spark_emission_seed(spark.energy))
            {
                for j in 0..slots {
                    let k = i * slots + j;
                    if k < DUST_COUNT {
                        cools[k] = cool;
                        hots[k] = hot;
                    } else {
                        let extra = 8 + 2 * (k - DUST_COUNT);
                        sparks[extra] = cool;
                        sparks[extra + 1] = hot;
                    }
                }
            }
        }
    }
    fn emit(&mut self, curve: &Curve, phase: f64, time: f64, zoom: f32, effect: PointEffect) {
        let seed = self.serial.wrapping_mul(0x9e3779b9);
        self.serial = self.serial.wrapping_add(1);
        let angle = self.serial as f32 * 2.399963;
        let z = rand01(seed ^ 0x1256) * 2. - 1.;
        let radius = (1. - z * z).max(0.).sqrt();
        let radial = Vec3::new(radius * angle.cos(), radius * angle.sin(), z);
        let speed = 0.88 + 0.90 * rand01(seed ^ 0x513a);
        let (velocity, acceleration, trail, lifetime) = if effect == PointEffect::Star {
            // A welding pool ejects hot metal mostly behind and to the side
            // of the advancing source. Store each emission in world coordinates;
            // it does not rotate with the current path tangent.
            let tangent = (curve.track(phase + 0.1) - curve.track(phase - 0.1)).normalize_or_zero();
            let side = (radial - tangent * radial.dot(tangent)).normalize_or_zero();
            let sweep = 0.70 + 1.30 * rand01(seed ^ 0x159d);
            let velocity =
                (-tangent * 0.95 + side * sweep + radial * 0.15) * (1.58 * speed / zoom.max(1.));
            (
                velocity,
                Vec3::ZERO,
                0.17 + 0.11 * rand01(seed ^ 0xa2f9),
                0.32 + 0.18 * f64::from(rand01(seed ^ 0x9b1d)),
            )
        } else if effect == PointEffect::SparkFlint {
            let tangent = (curve.track(phase + 0.1) - curve.track(phase - 0.1)).normalize_or_zero();
            let velocity = (radial * 1.60 - tangent * 0.35) * (1.28 * speed / zoom.max(1.));
            // Sparse individual fragments cool while their world-space
            // ballistic trajectory bends away from the contact point.
            (
                velocity,
                Vec3::NEG_Y * (3.4 / zoom.max(1.)),
                0.10 + 0.065 * rand01(seed ^ 0xa2f9),
                0.34 + 0.20 * f64::from(rand01(seed ^ 0x9b1d)),
            )
        } else {
            (
                radial * speed / zoom.max(1.),
                Vec3::ZERO,
                0.,
                0.50 + 0.32 * f64::from(rand01(seed ^ 0x9b1d)),
            )
        };
        self.sparks.push(StarSpark {
            born: time,
            origin: curve.track(phase),
            velocity,
            acceleration,
            trail,
            lifetime,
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
        if !effect.is_star() {
            self.sparks.clear();
            self.previous = None;
            return (positions, origins);
        }
        let time = f64::from(elapsed);
        if self.effect != Some(effect) {
            self.previous = None;
            self.effect = Some(effect);
        }
        let interval = if effect == PointEffect::SparkFlint {
            0.056
        } else if effect == PointEffect::Star {
            0.018
        } else {
            STAR_INTERVAL
        };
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
                    effect,
                );
                self.next += interval;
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
                    effect,
                );
                self.next += interval;
            }
        }
        self.sparks.retain(|p| time - p.born < p.lifetime);
        self.previous = Some((time, phase, revision));
        if effect == PointEffect::ChristmasStar {
            for ((pos, origin), spark) in positions
                .iter_mut()
                .zip(origins.iter_mut())
                .zip(&self.sparks)
            {
                (*pos, *origin) = spark.sample(time);
            }
        } else {
            // Needle: one true world-space trail segment per particle.
            // Flint: two segments sample a curved ballistic flight; the
            // final segment carries a glowing molten tip. Both fit 32 slots.
            let flint = effect == PointEffect::SparkFlint;
            let slots = if flint { 2 } else { 1 };
            for (i, spark) in self.sparks.iter().take(STAR_SPARKS / slots).enumerate() {
                let seconds = (time - spark.born).max(0.) as f32;
                let start = (seconds - spark.trail).max(0.);
                let midpoint = (start + seconds) * 0.5;
                let first = spark.molten_segment(
                    time,
                    start,
                    if flint { midpoint } else { seconds },
                    false,
                );
                (positions[i * slots], origins[i * slots]) = first;
                if flint {
                    let last = spark.molten_segment(time, midpoint, seconds, true);
                    (positions[i * slots + 1], origins[i * slots + 1]) = last;
                }
            }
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
// Match the Comet's normal-to-close optical brightness smoothly. The
// geometry and radial spark energy stay unchanged.
fn ordinary_star_head_gain(zoom: f32) -> f32 {
    0.40 + 0.28 * smooth01((zoom - 1.) / 7.)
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
    transition: [f32; 4],
}
type RibbonPipelines = (wgpu::RenderPipeline, wgpu::RenderPipeline);
// The Windows shader compiler recurses deeply; the default 2 MiB is not enough
// headroom for a worker.
const SHADER_WORKER_STACK: usize = 16 * 1024 * 1024;

fn ribbon_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    [vertex_shader, fragment_shader]: [&wgpu::ShaderModule; 2],
    format: wgpu::TextureFormat,
    label: &str,
    vertex: &str,
) -> wgpu::RenderPipeline {
    let additive = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent::REPLACE,
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: vertex_shader,
            entry_point: vertex,
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: fragment_shader,
            entry_point: "fs",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(additive),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Always,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    })
}

fn build_auto_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
) -> RibbonPipelines {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Optional direct auto camera transition"),
        source: wgpu::ShaderSource::Wgsl(transition_program::source().into()),
    });
    (
        ribbon_pipeline(
            device,
            layout,
            [&shader; 2],
            format,
            "Auto camera ribbon",
            "vs",
        ),
        ribbon_pipeline(
            device,
            layout,
            [&shader; 2],
            format,
            "Auto camera compact ribbon",
            "compact_vs",
        ),
    )
}
// Optional material-only pipeline and tiny endpoint buffer. The original
// ribbon, auto and context pipelines, uniforms, and buffers remain unchanged.
struct ElectricGpu {
    pipeline: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    bind: wgpu::BindGroup,
    event: Option<(u64, u64)>,
    edges: u32,
    draw_edges: u32,
}
impl ElectricGpu {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat, uniforms: &wgpu::Buffer) -> Self {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Cached electric discharge endpoints"),
            size: (electric_discharge::MAX_EDGES * 2 * 16) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Electric discharge parameters and cached endpoints"),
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
            label: Some("Electric discharge"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: buffer.as_entire_binding(),
                },
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Electric discharge pipeline"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Isolated electric discharge shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("electric_discharge.wgsl").into()),
        });
        Self {
            pipeline: ribbon_pipeline(
                device,
                &pl,
                [&shader; 2],
                format,
                "Electric discharge",
                "vs",
            ),
            buffer,
            bind,
            event: None,
            edges: 0,
            draw_edges: 0,
        }
    }
    fn prepare(
        &mut self,
        queue: &wgpu::Queue,
        curve: &Curve,
        revision: u64,
        phase: f64,
        elapsed: f32,
    ) {
        let (epoch, age) = electric_discharge::clock(elapsed);
        self.draw_edges = 0;
        if age >= electric_discharge::ACTIVE {
            return;
        }
        let event = (revision, epoch);
        if self.event != Some(event) {
            let points = electric_discharge::segments(curve, phase, epoch);
            self.edges = (points.len() / 2) as u32;
            if !points.is_empty() {
                queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&points));
            }
            self.event = Some(event);
        }
        self.draw_edges = self.edges;
    }
}

fn is_metal(device: &wgpu::Device) -> bool {
    // SAFETY: check the backend handle's presence, without accessing it.
    #[cfg(target_os = "macos")]
    return unsafe { device.as_hal::<wgpu::hal::api::Metal, _, _>(|d| d.is_some()) }
        .unwrap_or(false);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = device;
        false
    }
}
fn is_vulkan(device: &wgpu::Device) -> bool {
    // SAFETY: the handle is only checked for presence, never used or destroyed.
    #[cfg(not(target_os = "macos"))]
    return unsafe { device.as_hal::<wgpu::hal::api::Vulkan, _, _>(|d| d.is_some()) }
        .unwrap_or(false);
    #[cfg(target_os = "macos")]
    {
        let _ = device;
        false
    }
}
/// Only the fragment program is specialized. A specialized vertex program also
/// rounds positions differently, which changed Fire Molten by 2 of 255 on
/// Intel Iris Xe with Vulkan. See also `ribbon_program::KEEP_INPUTS`.
fn build_specialized_ribbon(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shared: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    key: RibbonKey,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Specialized ribbon shader"),
        source: wgpu::ShaderSource::Wgsl(ribbon_program::source(key, is_vulkan(device)).into()),
    });
    ribbon_pipeline(
        device,
        layout,
        [shared, &shader],
        format,
        "Specialized ribbon",
        if key.compact { "compact_vs" } else { "vs" },
    )
}
pub struct SceneGpu {
    specialized_enabled: bool,
    ribbon_key: Option<RibbonKey>,
    specialized: RibbonCache<wgpu::RenderPipeline>,
    shared_shader: Arc<wgpu::ShaderModule>,
    core: wgpu::RenderPipeline,
    pipeline_layout: Arc<wgpu::PipelineLayout>,
    format: wgpu::TextureFormat,
    transition_core: Option<RibbonPipelines>,
    transition_loading: Option<mpsc::Receiver<RibbonPipelines>>,
    transition_active: bool,
    quad_indices: wgpu::Buffer,
    metal_absolute_indices: Option<wgpu::Buffer>,
    indexed_enabled: bool,
    mini_buffer: wgpu::Buffer,
    packed_count: u32,
    packed_enabled: bool,
    uniforms: wgpu::Buffer,
    curve: wgpu::Buffer,
    bind: wgpu::BindGroup,
    cache: PathCache,
    context_revision: Option<u64>,
    context_count: u32,
    context_coarse: u32,
    context_blocks: Vec<ContextBlock>,
    context_ranges: Vec<Range<u32>>,
    context_pipeline: Option<wgpu::RenderPipeline>,
    trajectory_pipeline: Option<wgpu::RenderPipeline>,
    trajectory_active: bool,
    attractor: Option<Box<changing_attractor_gpu::AttractorGpu>>,
    electric: Option<Box<ElectricGpu>>,
    mesh: u32,
    ranges: Vec<Range<u32>>,
    comet: Comet,
    sparkler: Sparkler,
    match_particle_palette: bool,
    head_count: u32,
    ambient_count: u32,
    holiday_requested: (bool, bool),
    new_year_age: Option<f32>,
    distant_drift: DistantDrift,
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
                transition: [0.; 4],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let curve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Phase-anchored cached world samples"),
            size: u64::from(CACHE_POINTS) * 16,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mini_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Visible exact ribbon mini-block indices"),
            size: u64::from(MAX_SEGMENTS / MINI as u32 + 2) * 4,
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
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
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
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: mini_buffer.as_entire_binding(),
                },
            ],
        });
        let pl = Arc::new(
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[&layout],
                push_constant_ranges: &[],
            }),
        );
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native ribbon shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("trefoil.wgsl").into()),
        });
        let core = ribbon_pipeline(
            device,
            &pl,
            [&shader; 2],
            format,
            "Continuously composited luminous core",
            "vs",
        );
        // A 192 KiB local index template; base_vertex selects an absolute
        // group. Preserve the exact triangle order (including near clipping).
        let indices: Vec<u16> = (0..INDEX_SEGMENTS)
            .flat_map(|seg| {
                let b = (seg * 4) as u16;
                [b, b + 1, b + 2, b, b + 2, b + 3]
            })
            .collect();
        let quad_indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Exact quad index template"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        // Some Metal implementations lose the ribbon in the base-vertex/
        // base-instance indexed draw. Use absolute direct-vertex IDs instead:
        // same two triangles and four corners, no offset draw and no new shader.
        let metal_absolute_indices = is_metal(device).then(|| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Metal absolute ribbon indices"),
                size: u64::from(MAX_SEGMENTS + 1) * 6 * 4,
                usage: wgpu::BufferUsages::INDEX,
                mapped_at_creation: true,
            });
            {
                let mut mapped = buffer.slice(..).get_mapped_range_mut();
                for (seg, quad) in bytemuck::cast_slice_mut::<u8, u32>(&mut mapped)
                    .chunks_exact_mut(6)
                    .enumerate()
                {
                    let b = seg as u32 * 6;
                    quad.copy_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 5]);
                }
            }
            buffer.unmap();
            buffer
        });
        Self {
            // MATHSAVER_SPECIALIZED=0 keeps the shared program, for comparisons.
            specialized_enabled: std::env::var_os("MATHSAVER_SPECIALIZED")
                .map_or(true, |v| v != "0"),
            ribbon_key: None,
            specialized: RibbonCache::new(),
            shared_shader: Arc::new(shader),
            core,
            pipeline_layout: pl,
            format,
            transition_core: None,
            transition_loading: None,
            transition_active: false,
            quad_indices,
            metal_absolute_indices,
            indexed_enabled: false,
            mini_buffer,
            packed_count: 0,
            packed_enabled: false,
            uniforms: uniform,
            curve,
            bind,
            cache: PathCache::default(),
            context_revision: None,
            context_count: 0,
            context_coarse: 0,
            context_blocks: Vec::new(),
            context_ranges: Vec::new(),
            context_pipeline: None,
            trajectory_pipeline: None,
            trajectory_active: false,
            attractor: None,
            electric: None,
            mesh: (BASE_SEGMENTS + 1) * 6,
            ranges: vec![0..BASE_SEGMENTS + 1],
            comet: Comet::default(),
            sparkler: Sparkler::default(),
            match_particle_palette: false,
            head_count: (SPARKS + DUST_COUNT + 1) as u32,
            ambient_count: 0,
            holiday_requested: (false, false),
            new_year_age: None,
            distant_drift: DistantDrift::default(),
            cache_event: None,
        }
    }
    // Deterministic offscreen capture advances virtual time faster than wall
    // time. Prepare here before the capture starts, not between its frames.
    pub fn prepare_auto_capture(&mut self, device: &wgpu::Device) {
        self.transition_core = Some(build_auto_pipelines(
            device,
            &self.pipeline_layout,
            self.format,
        ));
    }
    // Live rendering continues through the original pipeline while an
    // explicitly requested Auto camera compiles on a worker. If compilation
    // outlasts the dwell, Camera postpones only its next mode switch.
    pub fn poll_auto_pipeline(
        &mut self,
        device: &Arc<wgpu::Device>,
        requested: bool,
    ) -> Result<bool, ()> {
        if let Some(rx) = &self.transition_loading {
            match rx.try_recv() {
                Ok(pair) => {
                    self.transition_loading = None;
                    if requested {
                        self.transition_core = Some(pair);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => (),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.transition_loading = None;
                    if requested {
                        return Err(());
                    }
                }
            }
        }
        if !requested {
            self.transition_core = None;
            self.transition_active = false;
            return Ok(true);
        }
        if self.transition_core.is_some() {
            return Ok(true);
        }
        if self.transition_loading.is_none() {
            let device = Arc::clone(device);
            let layout = Arc::clone(&self.pipeline_layout);
            let format = self.format;
            let (tx, rx) = mpsc::channel();
            std::thread::Builder::new()
                .name("mathsaver-auto-camera".into())
                .spawn(move || {
                    let _ = tx.send(build_auto_pipelines(&device, &layout, format));
                })
                .map_err(|_| ())?;
            self.transition_loading = Some(rx);
        }
        Ok(false)
    }
    // A small isolated cheap context shader is created only on the first
    // relevant collection selection. Ordinary rendering compiles no extra
    // pipeline, binds no additional buffer and submits no context draws.
    pub fn prepare_context_pipeline(&mut self, device: &wgpu::Device, curve: &Curve) {
        if curve.is_changing_attractor() {
            if self.attractor.is_none() {
                self.attractor = Some(Box::new(changing_attractor_gpu::AttractorGpu::new(
                    device,
                    self.format,
                    &self.curve,
                )));
            }
            return;
        }
        if self.attractor.take().is_some() {
            // The point cloud owns the shared world buffer while selected.
            // Invalidate all old ribbon/context contents before restoring them.
            self.cache = PathCache::default();
            self.context_revision = None;
        }

        if curve.context_stride == crate::curve::TRAJECTORY_CONTEXT {
            if self.trajectory_pipeline.is_none() {
                let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("Exact finite trajectory context"),
                    source: wgpu::ShaderSource::Wgsl(
                        include_str!("trajectory_context.wgsl").into(),
                    ),
                });
                self.trajectory_pipeline = Some(ribbon_pipeline(
                    device,
                    &self.pipeline_layout,
                    [&shader; 2],
                    self.format,
                    "Ordered trajectory context",
                    "vs",
                ));
            }
            return;
        }
        if curve.context_stride == 0 || self.context_pipeline.is_some() {
            return;
        }
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Fractal ancestor context"),
            source: wgpu::ShaderSource::Wgsl(include_str!("fractal_context.wgsl").into()),
        });
        self.context_pipeline = Some(ribbon_pipeline(
            device,
            &self.pipeline_layout,
            [&shader; 2],
            self.format,
            "Fractal context",
            "vs",
        ));
    }
    /// Update the mathematical samples before egui reads the same frame's
    /// projection markers. prepare() consumes the pending camera delta without
    /// generating duplicate samples.
    pub fn prepare_attractor_preview(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        curve: &Curve,
        revision: u64,
        speed: f32,
        elapsed: f32,
    ) {
        if curve.is_changing_attractor() {
            self.prepare_context_pipeline(device, curve);
            self.attractor
                .as_mut()
                .expect("prepared attractor pipeline")
                .advance_history(queue, &self.curve, curve, revision, speed, elapsed);
        }
    }
    pub fn prepare_electric_pipeline(&mut self, device: &wgpu::Device, palette: Palette) {
        if palette.discharge() {
            if self.electric.is_none() {
                self.electric = Some(Box::new(ElectricGpu::new(
                    device,
                    self.format,
                    &self.uniforms,
                )));
            }
        } else {
            // Deselection releases all optional material allocations.
            self.electric = None;
        }
    }
    pub fn set_new_year(&mut self, clock: bool, greeting: bool, age: Option<f32>) {
        self.holiday_requested = (clock, greeting);
        self.new_year_age = age.filter(|age| (0. ..60.).contains(age));
    }
    /// Compile the program for the current material and camera mode on a worker.
    /// The shared program keeps drawing until it is ready, and stays the
    /// fallback when the compilation fails.
    pub fn poll_specialized_ribbon(&mut self, device: &Arc<wgpu::Device>) {
        let Some(key) = self.specialized_key() else {
            return;
        };
        let (layout, shared) = (&self.pipeline_layout, &self.shared_shader);
        let format = self.format;
        self.specialized
            .poll(key, std::time::Instant::now(), |key| {
                let device = Arc::clone(device);
                let layout = Arc::clone(layout);
                let shared = Arc::clone(shared);
                let (tx, rx) = mpsc::channel();
                std::thread::Builder::new()
                    .name("mathsaver-ribbon".into())
                    .stack_size(SHADER_WORKER_STACK)
                    .spawn(move || {
                        let ribbon =
                            build_specialized_ribbon(&device, &layout, &shared, format, key);
                        let _ = tx.send(ribbon);
                    })?;
                Ok(rx)
            });
    }
    /// A frame draws nearly all of its ribbon with one vertex program.
    fn specialized_key(&self) -> Option<RibbonKey> {
        let key = self.ribbon_key.filter(|_| self.specialized_enabled)?;
        Some(RibbonKey {
            compact: self.packed_enabled
                || (self.indexed_enabled && self.metal_absolute_indices.is_none()),
            ..key
        })
    }
    /// The program for exactly this frame, never one for another material.
    fn specialized_ribbon(&self) -> Option<&wgpu::RenderPipeline> {
        if self.transition_active {
            return None;
        }
        self.specialized.get(self.specialized_key()?)
    }
    pub fn set_particle_palette(&mut self, enabled: bool) {
        self.match_particle_palette = enabled;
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
        if curve.is_changing_attractor() {
            self.ribbon_key = None;
            self.transition_active = false;
            self.cache_event = None;
            self.attractor
                .as_mut()
                .expect("prepared attractor pipeline")
                .prepare(
                    queue,
                    &self.curve,
                    curve,
                    revision,
                    camera,
                    palette,
                    viewport,
                    elapsed,
                );
            return;
        }
        let head = curve.track(camera.phase);
        let basis = if camera.follow == Follow::Chase {
            Some(camera.basis(curve))
        } else {
            None
        };
        let transition = camera.transition_pose(curve, head, basis);
        self.transition_active = transition.is_some();
        // The retired internal Electric Gap fixture retains its historical
        // material ID and independent discharge pipeline for regression tests.
        // Never specialize this old test path as a supported material.
        let material = palette.material_id() as u8;
        self.ribbon_key = (material <= 17).then_some(RibbonKey {
            material,
            garland: palette.rgb()[3] > 0.5,
            follow: camera.follow as u8,
            compact: false,
        });
        // Screen-space chord size also grows with physical resolution and perspective.
        let (screen_scale, perspective_scale) = if let Some(pose) = transition {
            let physical_scale = (viewport.w.min(viewport.h) / 720.).max(1.);
            let screen = if camera.zoom >= 1.5 {
                physical_scale
            } else {
                1. + (physical_scale - 1.) * pose.perspective
            };
            (screen, 1. + pose.perspective)
        } else {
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
            (screen_scale, perspective_scale)
        };
        let detail = camera.zoom * screen_scale * perspective_scale;
        let baseline = segments_for_zoom(detail);
        let continuous_detail =
            warped_segments(continuous_segments(baseline), detail, curve.has_mesh_warp());
        let trajectory = curve.context_stride == crate::curve::TRAJECTORY_CONTEXT;
        self.trajectory_active = trajectory && self.trajectory_pipeline.is_some();
        let has_context = if trajectory {
            self.trajectory_active
        } else {
            curve.context_stride != 0 && self.context_pipeline.is_some()
        };
        self.context_ranges.clear();
        if has_context {
            if self.context_revision != Some(revision) {
                let (context, coarse) = context_segments(curve);
                self.context_count = (context.len() / 2) as u32;
                self.context_coarse = coarse;
                self.context_blocks = context_blocks(&context, 0, coarse);
                if coarse < self.context_count {
                    self.context_blocks.extend(context_blocks(
                        &context,
                        coarse,
                        self.context_count,
                    ));
                }
                queue.write_buffer(
                    &self.curve,
                    u64::from(if self.trajectory_active {
                        TRAJECTORY_START
                    } else {
                        CONTEXT_START
                    }) * 16,
                    bytemuck::cast_slice(&context),
                );
                self.context_revision = Some(revision);
            }
        } else {
            self.context_count = 0;
            self.context_coarse = 0;
            self.context_blocks.clear();
            self.context_revision = None;
        }
        let (segments, grid, step) = if let Some(iterations) = curve.recurrence_steps {
            let segments = if self.trajectory_active {
                iterations as u32 // 720-phase history = one exact anchored edge per cell
            } else if has_context {
                (iterations / 2) as u32
            } else {
                recurrence_segments(baseline, iterations)
            };
            debug_assert!(if self.trajectory_active {
                PathCache::capacity(segments) <= TRAJECTORY_START
            } else {
                !has_context
                    || (iterations % 2 == 0 && PathCache::capacity(segments) <= CONTEXT_START)
            });
            let (grid, step) = phase_grid_with_history(
                camera.phase,
                segments,
                if has_context && !self.trajectory_active {
                    360.
                } else {
                    720.
                },
            );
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
        let target =
            transition.map_or_else(|| camera.scene_center_target(curve, head), |p| p.focus);
        let (right, vertical, forward, eye) = if let Some(pose) = transition {
            (pose.right, pose.up, pose.back, pose.focus)
        } else {
            basis
                .map(|b| (b.right, b.vertical, b.forward, b.eye))
                .unwrap_or((
                    glam::Vec3::X,
                    glam::Vec3::Y,
                    glam::Vec3::Z,
                    glam::Vec3::ZERO,
                ))
        };
        let framing = holiday_framing(curve, camera, viewport, transition, self.holiday_requested);
        let (render_zoom, render_target, render_eye) = if let Some((zoom, offset)) = framing {
            (zoom, target + offset, eye + offset)
        } else {
            (camera.zoom, target, eye)
        };
        let mut trajectory_rows = None;
        if segments >= 16_384 || has_context {
            let view = camera.view.shader_index(curve);
            let (sa, ca) = camera.yaw.sin_cos();
            let (sb, cb) = camera.pitch.sin_cos();
            let row = |r: Vec3| match view {
                0 | 4 => Vec3::new(r.x, -r.y, -r.z),
                2 => Vec3::new(r.x, -r.z, r.y),
                3 => Vec3::new(r.z, r.x, r.y),
                _ => r,
            };
            let (right, up, forward, origin) = if let Some(pose) = transition {
                // w = offset + dot(forward, world - focus). This gives
                // conservative affine culling for every intermediate plane.
                (
                    pose.right,
                    pose.up,
                    -pose.back * pose.perspective,
                    render_eye,
                )
            } else if camera.follow == Follow::Chase {
                (right, vertical, forward, render_eye)
            } else {
                (
                    row(Vec3::new(ca, 0., sa)),
                    row(Vec3::new(sb * sa, cb, -sb * ca)),
                    row(Vec3::new(-cb * sa, sb, cb * ca)),
                    render_target,
                )
            };
            if self.trajectory_active && transition.is_none() && camera.follow != Follow::Chase {
                // The exact same already-computed view rows drive the new
                // line shader. Core non-Chase material code ignores xyz.
                trajectory_rows = Some((right, up, forward));
            }
            let span = viewport.w.min(viewport.h);
            let scale = [
                span / viewport.w * render_zoom / 3.65,
                span / viewport.h * render_zoom / 3.65,
            ];
            let frustum = Frustum {
                origin,
                right,
                up,
                forward,
                scale,
                margin: [1. + 32. / viewport.w, 1. + 32. / viewport.h],
                perspective: transition.is_some() || camera.follow == Follow::Chase,
                w_offset: transition.map_or(0., |p| 1. + 0.3 * p.perspective),
            };
            if has_context {
                let fine = self.context_count > self.context_coarse && detail > 4.;
                let (start, end) = if fine {
                    (self.context_coarse, self.context_count)
                } else {
                    (0, self.context_coarse)
                };
                if camera.follow == Follow::Orbit && camera.zoom <= 1.5 {
                    self.context_ranges.push(start..end);
                } else {
                    for block in self
                        .context_blocks
                        .iter()
                        .filter(|b| b.edges.start >= start && b.edges.end <= end)
                    {
                        if frustum.outside_box(block.min, block.max) {
                            continue;
                        }
                        if let Some(last) = self
                            .context_ranges
                            .last_mut()
                            .filter(|r| r.end == block.edges.start)
                        {
                            last.end = block.edges.end;
                        } else {
                            self.context_ranges.push(block.edges.clone());
                        }
                    }
                }
            }
            if segments >= 16_384 {
                self.ranges = self.cache.visible_ranges(grid, frustum);
            } else {
                self.ranges.clear();
                self.ranges.push(0..segments + 1);
            }
            self.packed_enabled = false;
            self.packed_count = 0;
            let old_count = self.ranges.iter().map(|r| r.len()).sum::<usize>();
            if segments >= MINI_MIN_SEGMENTS && old_count < 16_000 {
                let blocks = self.cache.visible_minis(grid, frustum);
                let count = blocks.len() * MINI as usize;
                if count + 1 < old_count * 60 / 100 {
                    if !blocks.is_empty() {
                        queue.write_buffer(&self.mini_buffer, 0, bytemuck::cast_slice(&blocks));
                    }
                    self.packed_count = count as u32;
                    self.packed_enabled = true;
                }
            }
        } else {
            self.packed_enabled = false;
            self.packed_count = 0;
            // Ordinary view keeps exactly the original vertex and shader path.
            self.ranges.clear();
            self.ranges.push(0..segments + 1);
        }
        // The shader discards every fragment when freshness <= .07:
        // the analytic maximum strength*value is < .00138 (threshold .002).
        // Cull only through .065, leaving margin for f32 interpolation.
        let history = if has_context && !self.trajectory_active {
            360.
        } else if curve.recurrence_steps.is_some() {
            720.
        } else {
            HISTORY
        };
        let cutoff = camera.phase - history * 0.935;
        let start = grid - i64::from(segments);
        let mut lo = 0u32;
        let mut hi = segments;
        while lo < hi {
            let mid = lo + (hi - lo + 1) / 2;
            if curve.mesh_phase((start + i64::from(mid)) as f64 * step) <= cutoff {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let oldest_visible = lo;
        self.ranges.retain_mut(|r| {
            r.start = r.start.max(oldest_visible);
            r.start < r.end
        });
        // An indexed list reuses four corners on dense views; preserve the direct triangle
        // path when there are few visible segments (same exact triangles).
        self.indexed_enabled =
            !self.packed_enabled && self.ranges.iter().map(|r| r.len()).sum::<usize>() >= 16_000;
        let mut sparks = self.comet.update(
            curve,
            revision,
            camera.phase,
            elapsed,
            camera.zoom,
            point_effect,
            camera.effective_speed(),
        );
        let (mut dust_positions, mut dust_vectors) = self.comet.dust_data(elapsed);
        let appearance = if point_effect == PointEffect::Comet {
            let scale = viewport.w.min(viewport.h) * render_zoom / (2. * 3.65);
            let [a, b] = [camera.yaw, camera.pitch];
            let (sa, ca) = a.sin_cos();
            let (sb, cb) = b.sin_cos();
            let mut projected = [glam::Vec2::ZERO; 13];
            for (i, p) in projected.iter_mut().enumerate() {
                let q = camera.phase - i as f64 * 2.2 * f64::from(camera.effective_speed() / 0.6);
                let world = curve.track(q);
                let v = if let Some(pose) = transition {
                    if let Some((_, offset)) = framing {
                        pose.camera(world - offset)
                    } else {
                        pose.camera(world)
                    }
                } else if camera.follow == Follow::Chase {
                    let d = world - render_eye;
                    glam::Vec3::new(d.dot(right), d.dot(vertical), d.dot(forward))
                } else {
                    let d = world - render_target;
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
                    / if let Some(pose) = transition {
                        pose.projection_w(v.z).max(0.20)
                    } else if camera.follow == Follow::Chase {
                        v.z.max(0.20)
                    } else {
                        1.
                    };
            }
            comet_appearance(camera.zoom, &projected)
        } else if point_effect == PointEffect::ChristmasStar {
            christmas_ray_lengths(elapsed)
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
            camera.effective_speed(),
        );
        if self.match_particle_palette
            && matches!(point_effect, PointEffect::Star | PointEffect::SparkFlint)
            && (palette == Palette::Garland || palette.material_id() > 0.)
        {
            self.sparkler.write_palette_inks(
                point_effect,
                palette,
                &mut sparks,
                &mut dust_positions,
                &mut dust_vectors,
            );
        }
        let drift = if viewport.ambient {
            self.distant_drift.update(
                elapsed,
                if let Some(pose) = transition {
                    let ortho_origin = camera.view.project_for_curve(pose.focus, curve).truncate();
                    let chase_origin =
                        Vec2::new(pose.focus.dot(pose.right), pose.focus.dot(pose.up));
                    let origin = ortho_origin.lerp(chase_origin, pose.perspective);
                    let turn = Vec2::new(camera.yaw.sin(), camera.pitch.sin())
                        .lerp(Vec2::new(-pose.back.x, -pose.back.y), pose.perspective);
                    -14. * turn - 7. * (origin / (Vec2::splat(2.) + origin.abs()))
                } else {
                    distant_shift(camera, curve, target, eye, right, vertical, forward)
                },
            )
        } else {
            Vec2::ZERO
        };
        let (mut ambient_field, ambient_count) =
            ambient_field(elapsed, viewport, drift, palette == Palette::Garland);
        if curve.xy_upright && viewport.ambient && self.holiday_requested.1 {
            if let Some(age) = self.new_year_age {
                new_year_field(&mut ambient_field, ambient_count, age, viewport);
            }
        }
        self.ambient_count = ambient_count;
        self.head_count = if point_effect.is_star() {
            (STAR_SPARKS + 1) as u32
        } else {
            (SPARKS + DUST_COUNT + 1) as u32
        };
        let (right, vertical, forward) = trajectory_rows.unwrap_or((right, vertical, forward));
        let v = Params {
            scene: [local_phase, viewport.w, viewport.h, render_zoom],
            camera: [
                camera.yaw,
                camera.pitch,
                camera.follow as u32 as f32,
                camera.view.shader_index(curve) as f32,
            ],
            focus: [
                render_target.x,
                render_target.y,
                render_target.z,
                if has_context && !self.trajectory_active {
                    3.
                } else if curve.recurrence_steps.is_some() {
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
                point_effect.shader_mode(self.match_particle_palette),
            ],
            forward: [forward.x, forward.y, forward.z, fraction],
            eye: [render_eye.x, render_eye.y, render_eye.z, segments as f32],
            head: [head.x, head.y, head.z, offset as f32],
            sparks,
            dust_positions,
            dust_vectors,
            appearance,
            spark_ages: self.comet.spark_ages(elapsed),
            geometry: [
                if curve.has_mesh_warp() { 1. } else { 0. },
                if self.packed_enabled { 1. } else { 0. },
                if point_effect == PointEffect::Star {
                    ordinary_star_head_gain(camera.zoom)
                } else {
                    1.
                },
                palette.material_id(),
            ],
            star_positions,
            star_origins,
            ambient_field,
            transition: transition.map_or([0.; 4], |p| [1., p.perspective, p.tracking, 0.]),
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&v));
        if let Some(discharge) = self.electric.as_mut() {
            if palette.discharge() {
                discharge.prepare(queue, curve, revision, camera.phase, elapsed);
            } else {
                discharge.draw_edges = 0;
            }
        }
    }
    pub fn take_cache_event(&mut self) -> Option<(u32, f32, bool)> {
        self.cache_event.take()
    }
    pub fn paint<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, vp: Viewport) {
        if let Some(attractor) = self.attractor.as_ref() {
            pass.set_viewport(vp.x, vp.y, vp.w, vp.h, 0., 1.);
            attractor.paint(pass);
            return;
        }

        let (core, compact_core) = if self.transition_active {
            let pair = self
                .transition_core
                .as_ref()
                .expect("prepared transition pipeline");
            (&pair.0, &pair.1)
        } else {
            (&self.core, &self.core)
        };
        // Only the ribbon draws change; background and particles keep `core`.
        let specialized = self.specialized_ribbon();
        pass.set_viewport(vp.x, vp.y, vp.w, vp.h, 0., 1.);
        pass.set_bind_group(0, &self.bind, &[]);
        if self.ambient_count > 0 {
            pass.set_pipeline(core);
            let start = 3 * self.mesh + ((SPARKS + DUST_COUNT + 1) as u32) * 6;
            pass.draw(start..start + self.ambient_count * 6, 0..1);
        }
        if !self.context_ranges.is_empty() {
            if self.trajectory_active {
                pass.set_pipeline(
                    self.trajectory_pipeline
                        .as_ref()
                        .expect("prepared trajectory"),
                );
                pass.set_index_buffer(self.quad_indices.slice(..), wgpu::IndexFormat::Uint16);
                for range in &self.context_ranges {
                    let mut start = range.start;
                    while start < range.end {
                        let origin = start / INDEX_SEGMENTS * INDEX_SEGMENTS;
                        let end = range.end.min(origin + INDEX_SEGMENTS);
                        pass.draw_indexed(
                            (start - origin) * 6..(end - origin) * 6,
                            (origin * 4) as i32,
                            0..1,
                        );
                        start = end;
                    }
                }
            } else {
                pass.set_pipeline(self.context_pipeline.as_ref().expect("prepared context"));
                for range in &self.context_ranges {
                    pass.draw(range.start * 6..range.end * 6, 0..1);
                }
            }
        }
        if self.packed_enabled {
            if self.packed_count > 0 {
                pass.set_pipeline(specialized.unwrap_or(compact_core));
                pass.draw(0..self.packed_count * 6, 1..2);
            }
            // One moving segment is not worth a second compilation.
            pass.set_pipeline(core);
            pass.draw(
                (self.cache.segments) * 6..(self.cache.segments + 1) * 6,
                0..1,
            );
        } else if self.indexed_enabled && self.metal_absolute_indices.is_none() {
            pass.set_pipeline(specialized.unwrap_or(compact_core));
            pass.set_index_buffer(self.quad_indices.slice(..), wgpu::IndexFormat::Uint16);
            for range in &self.ranges {
                let mut start = range.start;
                while start < range.end {
                    let group = start / INDEX_SEGMENTS;
                    let origin = group * INDEX_SEGMENTS;
                    let end = range.end.min(origin + INDEX_SEGMENTS);
                    pass.draw_indexed(
                        (start - origin) * 6..(end - origin) * 6,
                        (origin * 4) as i32,
                        1..2,
                    );
                    start = end;
                }
            }
        } else {
            pass.set_pipeline(specialized.unwrap_or(core));
            if let Some(indices) = self
                .metal_absolute_indices
                .as_ref()
                .filter(|_| self.indexed_enabled)
            {
                pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                for range in &self.ranges {
                    pass.draw_indexed(range.start * 6..range.end * 6, 0, 0..1);
                }
            } else {
                for range in &self.ranges {
                    pass.draw(range.start * 6..range.end * 6, 0..1);
                }
            }
        }
        if let Some(discharge) = self.electric.as_ref().filter(|d| d.draw_edges > 0) {
            pass.set_pipeline(&discharge.pipeline);
            pass.set_bind_group(0, &discharge.bind, &[]);
            pass.draw(0..discharge.draw_edges * 6, 0..1);
            pass.set_bind_group(0, &self.bind, &[]);
        }
        pass.set_pipeline(core);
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
    request_device_features(adapter, wgpu::Features::empty()).await
}
async fn request_device_features(
    adapter: &wgpu::Adapter,
    features: wgpu::Features,
) -> Result<(wgpu::Device, wgpu::Queue), wgpu::RequestDeviceError> {
    adapter
        .request_device(
            &wgpu::DeviceDescriptor {
                label: Some("MathSaver device"),
                required_features: features,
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
    encode_frame_timed(
        device, queue, scene, ui, color, depth, vp, ctx, output, dimensions, None,
    );
}
fn encode_frame_timed(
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
    timing: Option<&GpuTiming>,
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
            timestamp_writes: timing.map(|t| wgpu::RenderPassTimestampWrites {
                query_set: &t.queries,
                beginning_of_pass_write_index: Some(0),
                end_of_pass_write_index: Some(1),
            }),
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
    if let Some(t) = timing {
        enc.resolve_query_set(&t.queries, 0..2, &t.resolve, 0);
        enc.copy_buffer_to_buffer(&t.resolve, 0, &t.read, 0, 16);
    }
    queue.submit(commands.into_iter().chain(Some(enc.finish())));
    for id in &output.textures_delta.free {
        ui.free_texture(id);
    }
}
struct GpuTiming {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    pending: Option<std::sync::mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>>,
    last_sample: Option<std::time::Instant>,
    value: Option<f64>,
}
impl GpuTiming {
    fn new(device: &wgpu::Device) -> Self {
        let buffer = |label, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: 16,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("Benchmark scene timestamps"),
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            }),
            resolve: buffer(
                "Benchmark timestamp resolve",
                wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            ),
            read: buffer(
                "Benchmark timestamp read",
                wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            ),
            pending: None,
            last_sample: None,
            value: None,
        }
    }
    fn ready(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        if let Some(rx) = &self.pending {
            // Poll without blocking: no synchronous GPU wait in the benchmark.
            device.poll(wgpu::Maintain::Poll);
            match rx.try_recv() {
                Ok(Ok(())) => {
                    let mapped = self.read.slice(..).get_mapped_range();
                    let a = u64::from_ne_bytes(mapped[0..8].try_into().unwrap());
                    let b = u64::from_ne_bytes(mapped[8..16].try_into().unwrap());
                    drop(mapped);
                    self.read.unmap();
                    self.value = Some(
                        b.saturating_sub(a) as f64 * f64::from(queue.get_timestamp_period()) / 1e6,
                    );
                    self.pending = None;
                }
                Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            }
        }
        let now = std::time::Instant::now();
        if self
            .last_sample
            .is_some_and(|last| now.duration_since(last).as_secs_f32() < 0.5)
        {
            return false;
        }
        self.last_sample = Some(now);
        true
    }
    fn submitted(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.read
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        self.pending = Some(rx);
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackendChoice {
    #[default]
    Auto,
    Dx12,
    Vulkan,
}
impl BackendChoice {
    fn requested(self) -> Option<(wgpu::Backends, wgpu::Backend)> {
        match self {
            Self::Auto => None,
            Self::Dx12 => Some((wgpu::Backends::DX12, wgpu::Backend::Dx12)),
            Self::Vulkan => Some((wgpu::Backends::VULKAN, wgpu::Backend::Vulkan)),
        }
    }

    pub fn instance(self) -> Result<wgpu::Instance, String> {
        if self == Self::Dx12 && !cfg!(target_os = "windows") {
            return Err("DX12 requires Windows".into());
        }
        if self == Self::Vulkan && !cfg!(any(target_os = "windows", target_os = "linux")) {
            return Err("Vulkan comparison requires Windows or Linux".into());
        }
        Ok(match self.requested() {
            None => wgpu::Instance::default(),
            Some((backends, _)) => wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends,
                ..Default::default()
            }),
        })
    }

    pub fn missing(self) -> String {
        match self {
            Self::Auto => "No compatible graphics adapter".into(),
            _ => format!("No compatible {self:?} graphics adapter; no fallback"),
        }
    }

    fn validate_device(self, backend: wgpu::Backend, kind: wgpu::DeviceType) -> Result<(), String> {
        if let Some((_, requested)) = self.requested() {
            if backend != requested {
                return Err(format!(
                    "Requested {requested:?}, got {backend:?}; no fallback"
                ));
            }
            if !matches!(
                kind,
                wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
            ) {
                return Err(format!(
                    "Requested physical {requested:?} adapter, got {kind:?}; no fallback"
                ));
            }
        }
        Ok(())
    }

    pub async fn request_adapter(
        self,
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        nvidia: bool,
    ) -> Result<wgpu::Adapter, String> {
        if nvidia {
            let (backends, _) = self
                .requested()
                .ok_or("--adapter-vendor requires explicit backend")?;
            let candidates = instance
                .enumerate_adapters(backends)
                .into_iter()
                .filter(|adapter| {
                    let info = adapter.get_info();
                    self.is_nvidia_candidate(info.vendor, info.backend, info.device_type)
                        && surface.map_or(true, |s| adapter.is_surface_supported(s))
                });
            return self.unique_nvidia(candidates);
        }
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: surface,
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| self.missing())?;
        self.validate(&adapter.get_info())?;
        Ok(adapter)
    }

    fn is_nvidia_candidate(
        self,
        vendor: u32,
        backend: wgpu::Backend,
        kind: wgpu::DeviceType,
    ) -> bool {
        vendor == 0x10de
            && self.requested().is_some()
            && self.validate_device(backend, kind).is_ok()
    }

    fn unique_nvidia<T>(self, mut candidates: impl Iterator<Item = T>) -> Result<T, String> {
        let adapter = candidates
            .next()
            .ok_or_else(|| format!("No compatible physical NVIDIA {self:?} adapter"))?;
        if candidates.next().is_some() {
            return Err("Multiple compatible NVIDIA adapters; comparison is ambiguous".into());
        }
        Ok(adapter)
    }

    pub fn display_name(self, info: &wgpu::AdapterInfo) -> String {
        match self {
            Self::Auto => format!("{} ({:?})", info.name, info.backend),
            _ => format!(
                "{:?} {:04X}-{:04X} ({})",
                info.backend, info.vendor, info.device, info.name
            ),
        }
    }

    pub fn validate(self, info: &wgpu::AdapterInfo) -> Result<(), String> {
        self.validate_device(info.backend, info.device_type)
            .map_err(|error| format!("{error} ({})", info.name))
    }
}
pub struct FramePhases {
    pub acquire_ms: f64,
    pub encode_ms: f64,
    pub present_ms: f64,
    pub gpu_scene_ms: Option<f64>,
}
fn supported_test_present_mode(requested: wgpu::PresentMode, supported: &[wgpu::PresentMode]) -> wgpu::PresentMode {
    if supported.contains(&requested) { requested } else { wgpu::PresentMode::Fifo }
}
#[cfg(test)]
#[test]
fn presentation_test_never_selects_unsupported_mode() {
    use wgpu::PresentMode::*;
    assert_eq!(supported_test_present_mode(Mailbox, &[Fifo, Immediate]), Fifo);
    assert_eq!(supported_test_present_mode(Immediate, &[Fifo, Mailbox]), Fifo);
    assert_eq!(supported_test_present_mode(Mailbox, &[Fifo, Mailbox]), Mailbox);
    assert_eq!(supported_test_present_mode(Fifo, &[Fifo, Immediate]), Fifo);
}
pub struct Renderer {
    pub adapter_name: String,
    pub(crate) instance: wgpu::Instance,
    pub(crate) adapter: wgpu::Adapter,
    surface: wgpu::Surface<'static>,
    pub device: Arc<wgpu::Device>,
    pub queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth: wgpu::TextureView,
    pub scene: SceneGpu,
    ui: egui_wgpu::Renderer,
    pending_textures: egui::TexturesDelta,
    benchmark_timing: Option<GpuTiming>,
    diagnostic_timing: Option<GpuTiming>,
}
impl Renderer {
    pub async fn new(
        window: Arc<Window>,
        backend: BackendChoice,
        nvidia: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let size = window.inner_size();
        let instance = backend.instance()?;
        let surface = instance.create_surface(window)?;
        let adapter = backend
            .request_adapter(&instance, Some(&surface), nvidia)
            .await?;
        let info = adapter.get_info();
        let adapter_name = backend.display_name(&info);
        eprintln!("Graphics adapter: {:?}", info);
        let timing_feature = adapter.features() & wgpu::Features::TIMESTAMP_QUERY;
        let (device, queue) = match request_device_features(&adapter, timing_feature).await {
            Ok(device) => device,
            Err(_) if !timing_feature.is_empty() => request_device(&adapter).await?,
            Err(error) => return Err(error.into()),
        };
        let device = Arc::new(device);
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
            benchmark_timing: None,
            diagnostic_timing: None,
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
    fn capacity_mode(&self) -> Option<wgpu::PresentMode> {
        let caps = self.surface.get_capabilities(&self.adapter);
        [wgpu::PresentMode::Immediate, wgpu::PresentMode::Mailbox]
            .into_iter()
            .find(|mode| caps.present_modes.contains(mode))
    }
    pub fn benchmark_mode_name(&self) -> Option<&'static str> {
        match self.capacity_mode() {
            Some(wgpu::PresentMode::Immediate) => Some("Immediate"),
            Some(wgpu::PresentMode::Mailbox) => Some("Mailbox"),
            _ => None,
        }
    }
    pub fn set_benchmark_stage(&mut self, active: bool, capacity: bool) -> bool {
        let mode = if active && capacity {
            self.capacity_mode().unwrap_or(wgpu::PresentMode::Fifo)
        } else {
            wgpu::PresentMode::Fifo
        };
        if mode != self.config.present_mode {
            self.config.present_mode = mode;
            self.surface.configure(&self.device, &self.config);
            self.benchmark_timing = None;
        }
        let enabled = active && mode != wgpu::PresentMode::Fifo;
        if enabled
            && self
                .device
                .features()
                .contains(wgpu::Features::TIMESTAMP_QUERY)
        {
            if self.benchmark_timing.is_none() {
                self.benchmark_timing = Some(GpuTiming::new(&self.device));
            }
        } else {
            self.benchmark_timing = None;
        }
        enabled
    }
    pub fn set_test_present_mode(&mut self, requested: Option<wgpu::PresentMode>) {
        let requested = requested.unwrap_or(wgpu::PresentMode::Fifo);
        let caps = self.surface.get_capabilities(&self.adapter);
        let mode = supported_test_present_mode(requested, &caps.present_modes);
        if mode != self.config.present_mode {
            self.config.present_mode = mode;
            self.surface.configure(&self.device, &self.config);
            self.benchmark_timing = None;
            self.diagnostic_timing = None;
        }
    }
    pub fn present_mode(&self) -> wgpu::PresentMode { self.config.present_mode }
    pub fn take_benchmark_gpu_ms(&mut self) -> Option<f64> {
        self.benchmark_timing.as_mut()?.value.take()
    }
    pub fn render(
        &mut self,
        vp: Viewport,
        ctx: &egui::Context,
        mut output: egui::FullOutput,
        diagnostics: bool,
    ) -> Result<Option<FramePhases>, wgpu::SurfaceError> {
        let begin = diagnostics.then(std::time::Instant::now);
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(error) => {
                self.pending_textures.append(output.textures_delta);
                return Err(error);
            }
        };
        let acquired = diagnostics.then(std::time::Instant::now);
        self.pending_textures
            .append(std::mem::take(&mut output.textures_delta));
        output.textures_delta = std::mem::take(&mut self.pending_textures);
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.config.format.remove_srgb_suffix()),
            ..Default::default()
        });
        let dim = self.dimensions();
        let diagnostic = diagnostics && self.benchmark_timing.is_none();
        if diagnostic && self.device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            if self.diagnostic_timing.is_none() {
                self.diagnostic_timing = Some(GpuTiming::new(&self.device));
            }
        } else {
            self.diagnostic_timing = None;
        }
        let timing = if diagnostic { &mut self.diagnostic_timing } else { &mut self.benchmark_timing };
        let sample = timing.as_mut().is_some_and(|t| t.ready(&self.device, &self.queue));
        encode_frame_timed(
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
            if sample {
                timing.as_ref()
            } else {
                None
            },
        );
        if sample {
            timing.as_mut().unwrap().submitted();
        }
        let encoded = diagnostics.then(std::time::Instant::now);
        let gpu_scene_ms = if diagnostic { timing.as_mut().and_then(|t| t.value.take()) } else { None };
        frame.present();
        Ok(begin.zip(acquired).zip(encoded).map(|((b, a), e)| FramePhases {
            acquire_ms: a.duration_since(b).as_secs_f64()*1000.,
            encode_ms: e.duration_since(a).as_secs_f64()*1000.,
            present_ms: e.elapsed().as_secs_f64()*1000.,
            gpu_scene_ms,
        }))
    }
}
#[cfg(test)]
#[path = "ribbon_picture_tests.rs"]
mod ribbon_picture_tests;
#[cfg(test)]
mod tests {
    #[test]
    fn explicit_backend_selection_never_accepts_another_backend_or_software() {
        use super::BackendChoice;
        use wgpu::{Backend, Backends, DeviceType};
        assert_eq!(BackendChoice::Auto.requested(), None);
        for (choice, bits, requested, different) in [
            (
                BackendChoice::Dx12,
                Backends::DX12,
                Backend::Dx12,
                Backend::Vulkan,
            ),
            (
                BackendChoice::Vulkan,
                Backends::VULKAN,
                Backend::Vulkan,
                Backend::Dx12,
            ),
        ] {
            assert_eq!(choice.requested(), Some((bits, requested)));
            assert!(choice
                .validate_device(requested, DeviceType::DiscreteGpu)
                .is_ok());
            assert!(choice
                .validate_device(requested, DeviceType::IntegratedGpu)
                .is_ok());
            assert!(choice
                .validate_device(different, DeviceType::DiscreteGpu)
                .is_err());
            for kind in [DeviceType::Cpu, DeviceType::VirtualGpu, DeviceType::Other] {
                assert!(choice.validate_device(requested, kind).is_err());
            }
        }
        assert!(BackendChoice::Auto
            .validate_device(Backend::Vulkan, DeviceType::Cpu)
            .is_ok());
        let d = BackendChoice::Dx12;
        assert!(d.is_nvidia_candidate(0x10de, Backend::Dx12, DeviceType::DiscreteGpu));
        assert!(!d.is_nvidia_candidate(0x8086, Backend::Dx12, DeviceType::IntegratedGpu));
        assert!(!d.is_nvidia_candidate(0x10de, Backend::Vulkan, DeviceType::DiscreteGpu));
        assert!(!d.is_nvidia_candidate(0x10de, Backend::Dx12, DeviceType::Cpu));
        assert!(d.unique_nvidia(0..0).is_err());
        assert_eq!(d.unique_nvidia(10..11).unwrap(), 10);
        assert!(d.unique_nvidia(10..12).is_err());
    }

    #[test]
    fn gold_materials_append_distinct_ids_without_changing_original_palette_abi() {
        use super::Palette;
        assert_eq!(
            Palette::ALL[11..13],
            [Palette::GoldSatin, Palette::GoldMirror]
        );
        assert!(Palette::ALL[..9].iter().all(|p| p.material_id() == 0.));
        for (p, label, material_id) in [
            (Palette::GoldSatin, "Gold Satin", 3.),
            (Palette::GoldMirror, "Gold Mirror", 4.),
        ] {
            assert_eq!(p.label(), label);
            assert_eq!(p.material_id(), material_id);
            assert_eq!(p.rgb()[3], 0.); // Garland remains the sole flag owner.
            assert_ne!(p.color(), Palette::Gold.color());
        }
        assert_ne!(Palette::GoldSatin.color(), Palette::GoldMirror.color());
    }
    #[test]
    fn extended_palettes_keep_original_rgb_and_shader_abi() {
        use super::Palette;
        let expected = [
            (Palette::Gold, "Gold", [255, 181, 53]),
            (Palette::Teal, "Teal", [66, 228, 218]),
            (Palette::Blue, "Blue", [138, 202, 255]),
            (Palette::Violet, "Violet", [190, 132, 255]),
            (Palette::Pink, "Pink", [255, 119, 157]),
            (Palette::Garland, "Garland", [63, 208, 122]),
            (Palette::Neon, "Neon", [160, 255, 36]),
            (Palette::Silver, "Silver", [203, 224, 240]),
            (Palette::Stardust, "Stardust", [165, 150, 199]),
            (Palette::NeonTube, "Neon Tube", [255, 75, 35]),
            (Palette::NeonArc, "Neon Arc", [101, 156, 255]),
            (Palette::GoldSatin, "Gold Satin", [219, 164, 83]),
            (Palette::GoldMirror, "Gold Mirror", [250, 216, 152]),
            (Palette::SilverMercury, "Silver Mercury", [211, 221, 231]),
            (Palette::SilverChrome, "Silver Chrome", [240, 244, 249]),
            (Palette::StardustNebula, "Stardust Nebula", [179, 160, 240]),
            (Palette::StardustTrail, "Stardust Trail", [205, 184, 231]),
            (Palette::YellowArrow, "Yellow Arrow", [255, 215, 34]),
            (Palette::FireEmber, "Fire Ember", [255, 105, 24]),
            (Palette::FireMolten, "Fire Molten", [255, 65, 21]),
            (Palette::WaterCaustic, "Water Caustic", [80, 236, 231]),
            (Palette::WaterCurrent, "Water Current", [32, 149, 255]),
            (Palette::WindZephyr, "Wind Zephyr", [156, 229, 200]),
            (Palette::WindSirocco, "Wind Sirocco", [223, 177, 115]),
            (
                Palette::ElectricLightning,
                "Electric Lightning",
                [180, 219, 255],
            ),
            (Palette::ElectricCorona, "Electric Corona", [170, 125, 255]),
        ];
        assert_eq!(Palette::ALL.len(), expected.len());
        // Retired IDs 18 and 19 are not reassigned or exposed in ALL.
        assert!(!Palette::ALL.contains(&Palette::ElectricGap));
        assert_eq!(Palette::ElectricGap.material_id(), 19.);
        for (i, (palette, label, [r, g, b])) in expected.into_iter().enumerate() {
            assert_eq!(Palette::ALL[i], palette);
            let id = match palette {
                Palette::WindZephyr => 14.,
                Palette::WindSirocco => 15.,
                _ => i.saturating_sub(8) as f32,
            };
            assert_eq!(palette.material_id(), id);
            assert_eq!(palette.label(), label);
            assert_eq!(palette.color(), egui::Color32::from_rgb(r, g, b));
            assert_eq!(
                palette.rgb(),
                [
                    r as f32 / 255.,
                    g as f32 / 255.,
                    b as f32 / 255.,
                    if palette == Palette::Garland { 1. } else { 0. },
                ]
            );
        }
    }

    #[test]
    fn neon_and_wind_materials_submit_the_same_geometry_and_particles() {
        use super::*;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::util::backend_bits_from_env().unwrap_or(wgpu::Backends::PRIMARY),
            ..Default::default()
        });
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
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let mut scenes = [
            SceneGpu::new(&device, format),
            SceneGpu::new(&device, format),
            SceneGpu::new(&device, format),
            SceneGpu::new(&device, format),
            SceneGpu::new(&device, format),
        ];
        let vp = Viewport::for_scene(1280, 720, false, false, 1.);
        let count = |scene: &SceneGpu| {
            let segments = if scene.packed_enabled {
                scene.packed_count as usize + 1
            } else {
                scene.ranges.iter().map(|r| r.len()).sum::<usize>()
            };
            let vertices = if scene.indexed_enabled {
                segments * 4
            } else {
                segments * 6
            };
            (
                segments,
                vertices,
                scene.indexed_enabled,
                scene.packed_enabled,
                scene.head_count,
                scene.ambient_count,
                scene.ranges.clone(),
            )
        };
        for (index, formula) in crate::curve::builtin_formulas().unwrap().iter().enumerate() {
            let curve = crate::curve::compile(formula).unwrap();
            // This test checks ribbon geometry; the point-only renderer has
            // an independent actual draw/readback test below.
            if curve.is_changing_attractor() {
                continue;
            }

            for (follow, zoom) in [
                (Follow::Orbit, 1.),
                (Follow::Center, 16.),
                (Follow::Chase, 64.),
            ] {
                for (scene, palette) in scenes.iter_mut().zip([
                    Palette::Neon,
                    Palette::NeonTube,
                    Palette::NeonArc,
                    Palette::WindZephyr,
                    Palette::WindSirocco,
                ]) {
                    let mut camera = Camera::default();
                    camera.set_follow(follow);
                    camera.capture_zoom(zoom);
                    camera.phase = 320.;
                    scene.prepare(
                        &queue,
                        &curve,
                        index as u64 + 1,
                        &mut camera,
                        palette,
                        PointEffect::Comet,
                        vp,
                        0.,
                    );
                    queue.submit(std::iter::empty());
                }
                let expected = count(&scenes[0]);
                assert_eq!(expected, count(&scenes[1]));
                assert_eq!(expected, count(&scenes[2]));
                assert_eq!(expected, count(&scenes[3]));
                assert_eq!(expected, count(&scenes[4]));
                eprintln!("NEON_COUNTS {} {:?} {}x segments={} vertices={} heads={} ambient={} indexed={} packed={}",formula.name,follow,zoom,expected.0,expected.1,expected.4,expected.5,expected.2,expected.3);
            }
        }
        device.poll(wgpu::Maintain::Wait);
    }

    #[test]
    fn silver_materials_have_distinct_ids_and_neutral_ui_colors() {
        use super::Palette;
        let mercury = Palette::SilverMercury;
        let chrome = Palette::SilverChrome;
        assert_eq!(Palette::ALL[13..15], [mercury, chrome]);
        assert_eq!((mercury.material_id(), chrome.material_id()), (5., 6.));
        for p in [mercury, chrome] {
            assert_eq!(p.rgb()[3], 0.);
            let c = p.color();
            assert!(c.b() - c.r() < 24);
            assert_ne!(p.color(), Palette::Silver.color());
            assert_ne!(p.color(), Palette::Blue.color());
        }
        assert_ne!(mercury.color(), chrome.color());
    }

    #[test]
    fn silver_materials_respect_oldest_fragment_cull_bound() {
        // For each Gaussian, exp <= 1 and sqrt(width^2+aa^2) >= aa.
        // The shader's RGB components, near visibility, and studio key are
        // <= 1, and its final gain <= 1.05*fade.
        let mercury_width_sum = 2.0 * 0.18 + 1.20 * 1.32 + 0.65 * 0.52;
        let chrome_width_sum = 1.9 * 0.13 + 0.48 * 1.97 + 0.52 * 0.87;
        for freshness in [0.0_f32, 0.0649, 0.065, 0.0651, 0.0699, 0.07] {
            let fade = freshness.powf(1.5);
            // Every tracking mode and zoom has exactly unit optical lift
            // below fade .10 (smoothstep lower bound). No cull change.
            assert!(fade <= 0.10);
            let aa = 0.90 - 0.36 * fade;
            for width_sum in [mercury_width_sum, chrome_width_sum] {
                for depth in [-100., -3., 0., 3., 100.] {
                    for near_visibility in [0.0_f32, 0.002, 0.5, 1.] {
                        let depth_gain = (0.90_f32 + 0.10 * depth).clamp(0.65, 1.05);
                        assert!(
                            depth_gain * near_visibility * fade * fade * width_sum / aa < 0.002
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn stardust_materials_have_distinct_ids_and_never_set_garland_flag() {
        use super::Palette;
        let nebula = Palette::ALL
            .iter()
            .position(|p| *p == Palette::StardustNebula)
            .unwrap();
        let trail = Palette::ALL
            .iter()
            .position(|p| *p == Palette::StardustTrail)
            .unwrap();
        assert!(nebula >= 9);
        assert_eq!(trail, nebula + 1);
        assert_eq!(Palette::StardustNebula.material_id(), 7.);
        assert_eq!(Palette::StardustTrail.material_id(), 8.);
        assert_eq!(Palette::StardustNebula.rgb()[3], 0.);
        assert_eq!(Palette::StardustTrail.rgb()[3], 0.);
    }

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
        for n in [32, 384, 1001, 2048, 3072, 4096, 12_288] {
            for zoom in [1., 8., 16., 32., 64.] {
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
    fn paired_render_work_benchmark() {
        use super::*;
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: None,
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
        }))
        .expect("benchmark needs a GPU adapter");
        let timestamp = adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("paired render benchmark"),
                required_features: if timestamp {
                    wgpu::Features::TIMESTAMP_QUERY
                } else {
                    wgpu::Features::empty()
                },
                required_limits:
                    wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            },
            None,
        ))
        .unwrap();
        let queries = timestamp.then(|| {
            device.create_query_set(&wgpu::QuerySetDescriptor {
                label: None,
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            })
        });
        let query_buffer = timestamp.then(|| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        });
        let query_read = timestamp.then(|| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });
        let frames = std::env::var("MATHSAVER_BENCH_FRAMES")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(60)
            .clamp(10, 300);
        let curve = crate::curve::compile(
            &crate::curve::builtin_formulas()
                .unwrap()
                .into_iter()
                .find(|f| f.name == "Christmas tree")
                .unwrap(),
        )
        .unwrap();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let percentile = |samples: &mut Vec<f64>, q: f64| -> f64 {
            samples.sort_by(f64::total_cmp);
            samples[((samples.len() - 1) as f64 * q).ceil() as usize]
        };
        eprintln!(
            "benchmark adapter={:?}, timestamp_query={timestamp}, frames={frames}",
            adapter.get_info()
        );
        for [w, h] in [[1920, 1080], [3440, 1440]] {
            let vp = Viewport::for_scene(w, h, false, true, 1.);
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("benchmark color"),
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
            });
            let view = texture.create_view(&Default::default());
            let depth = depth_texture(&device, w, h);
            for (follow, zoom) in [
                (Follow::Orbit, 1.),
                (Follow::Center, 3.),
                (Follow::Center, 16.),
                (Follow::Center, 32.),
                (Follow::Center, 64.),
                (Follow::Chase, 3.),
                (Follow::Chase, 16.),
                (Follow::Chase, 32.),
                (Follow::Chase, 64.),
            ] {
                let mut cam = Camera::default();
                cam.set_follow(follow);
                cam.capture_zoom(zoom);
                cam.phase = 320.;
                if let Ok(filter) = std::env::var("MATHSAVER_BENCH_FILTER") {
                    let key = format!("{w}x{h}:{follow:?}:{zoom}");
                    if !filter.split(',').any(|value| key.contains(value)) {
                        continue;
                    }
                }
                let mut scene = SceneGpu::new(&device, format);
                let mut prepare = Vec::new();
                let mut wall = Vec::new();
                let mut gpu = Vec::new();
                let mut submitted = 0u64;
                let mut total = 0u64;
                let mut vertices = 0u64;
                let mut cold_ms = 0.;
                for i in 0..frames + 8 {
                    if i > 0 {
                        cam.advance(1. / 60., true);
                    }
                    let begin = std::time::Instant::now();
                    scene.prepare(
                        &queue,
                        &curve,
                        1,
                        &mut cam,
                        Palette::Garland,
                        PointEffect::ChristmasStar,
                        vp,
                        i as f32 / 60.,
                    );
                    let prep_ms = begin.elapsed().as_secs_f64() * 1000.;
                    if i == 0 {
                        cold_ms = prep_ms;
                    }
                    let mut enc = device.create_command_encoder(&Default::default());
                    {
                        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("benchmark scene"),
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
                            timestamp_writes: queries.as_ref().map(|query_set| {
                                wgpu::RenderPassTimestampWrites {
                                    query_set,
                                    beginning_of_pass_write_index: Some(0),
                                    end_of_pass_write_index: Some(1),
                                }
                            }),
                            occlusion_query_set: None,
                        });
                        scene.paint(&mut pass, vp);
                    }
                    if let (Some(q), Some(b), Some(r)) = (&queries, &query_buffer, &query_read) {
                        enc.resolve_query_set(q, 0..2, b, 0);
                        enc.copy_buffer_to_buffer(b, 0, r, 0, 16);
                    }
                    queue.submit(Some(enc.finish()));
                    device.poll(wgpu::Maintain::Wait);
                    let wall_ms = begin.elapsed().as_secs_f64() * 1000.;
                    let mut gpu_ms = None;
                    if let Some(r) = &query_read {
                        let (tx, rx) = std::sync::mpsc::channel();
                        r.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                            let _ = tx.send(r);
                        });
                        device.poll(wgpu::Maintain::Wait);
                        rx.recv().unwrap().unwrap();
                        let mapped = r.slice(..).get_mapped_range();
                        let a = u64::from_ne_bytes(mapped[0..8].try_into().unwrap());
                        let b = u64::from_ne_bytes(mapped[8..16].try_into().unwrap());
                        drop(mapped);
                        r.unmap();
                        gpu_ms = Some(
                            b.saturating_sub(a) as f64 * f64::from(queue.get_timestamp_period())
                                / 1e6,
                        );
                    }
                    if i >= 8 {
                        prepare.push(prep_ms);
                        wall.push(wall_ms);
                        if let Some(ms) = gpu_ms {
                            gpu.push(ms);
                        }
                        submitted += if scene.packed_enabled {
                            u64::from(scene.packed_count) + 1
                        } else {
                            scene
                                .ranges
                                .iter()
                                .map(|r| u64::from(r.end - r.start))
                                .sum::<u64>()
                        };
                        total += u64::from(scene.cache.segments) + 1;
                        vertices += if scene.packed_enabled {
                            (u64::from(scene.packed_count) + 1) * 6
                        } else {
                            scene
                                .ranges
                                .iter()
                                .map(|r| u64::from(r.end - r.start))
                                .sum::<u64>()
                                * if scene.indexed_enabled { 4 } else { 6 }
                        };
                    }
                }
                eprintln!(
                    "RAW {w}x{h}:{follow:?}:{zoom} prepare={prepare:?} wall={wall:?} gpu={gpu:?}"
                );
                let gpu_report = if gpu.is_empty() {
                    "unavailable".into()
                } else {
                    format!(
                        "{:.3}/{:.3}",
                        percentile(&mut gpu, 0.5),
                        percentile(&mut gpu, 0.95)
                    )
                };
                eprintln!("BENCH {w}x{h} {follow:?} {zoom}x cold_prepare_ms={cold_ms:.3} prepare_p50/p95={:.3}/{:.3} serialized_p50/p95={:.3}/{:.3} gpu_ms_p50/p95={} submitted_segments_pct={:.2} submitted_vertices_pct={:.2}",
                    percentile(&mut prepare,0.5),percentile(&mut prepare,0.95),
                    percentile(&mut wall,0.5),percentile(&mut wall,0.95),gpu_report,100.*submitted as f64/total as f64,100.*vertices as f64/(total as f64*6.));
            }
        }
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
            w_offset: 0.,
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
        for k in -4..0 {
            cache
                .bounds
                .insert(k, bounds(Vec3::splat(20.), Vec3::splat(21.)));
        }
        // Use extreme horizontal bounds rather than far perspective depth.
        let ortho = Frustum {
            perspective: false,
            ..f
        };
        assert_eq!(cache.visible_ranges(0, ortho), vec![1024..1025]);
        cache.bounds.remove(&-2);
        let ranges = cache.visible_ranges(0, ortho);
        assert!(ranges.iter().any(|r| r.contains(&512)));
        assert!(ranges.iter().any(|r| r.contains(&1024)));
    }
    #[test]
    fn intermediate_affine_frustum_culls_only_complete_outside_blocks() {
        use super::*;
        let f = Frustum {
            origin: Vec3::ZERO,
            right: Vec3::X,
            up: Vec3::Y,
            forward: Vec3::Z * 0.5,
            scale: [2., 2.],
            margin: [1.03, 1.03],
            perspective: true,
            w_offset: 1.15,
        };
        let bounds = |min, max| BlockBounds {
            min,
            max,
            count: (BLOCK + 1) as u16,
        };
        assert!(f.outside(bounds(Vec3::new(0.9, -0.1, 0.), Vec3::new(1.0, 0.1, 0.1))));
        assert!(!f.outside(bounds(Vec3::new(0.6, -0.1, 1.), Vec3::new(0.7, 0.1, 1.1))));
        assert!(f.outside(bounds(Vec3::new(-0.1, -0.1, -3.), Vec3::new(0.1, 0.1, -2.))));
        assert!(!f.outside(bounds(Vec3::new(-0.1, -0.1, -3.), Vec3::new(0.1, 0.1, 1.))));
    }
    #[test]
    fn invisible_tail_bound_and_mini_alignment() {
        use super::*;
        let f = 0.07_f32;
        let fade = f.powf(1.5);
        let bound = |width: f32| width / (width * width + 1.44).sqrt();
        let strength =
            0.035 * bound(12. * fade) + 0.18 * bound(7. * fade) + 1.15 * bound(1.2 * fade);
        let value = fade * 1.1 * 1.43 + 0.55 * (-(1. - f) * 420.).exp();
        assert!(strength * value < 0.0014);
        let cache = PathCache {
            segments: 100,
            ..Default::default()
        };
        let frustum = Frustum {
            origin: Vec3::ZERO,
            right: Vec3::X,
            up: Vec3::Y,
            forward: Vec3::Z,
            scale: [1.; 2],
            margin: [1.; 2],
            perspective: false,
            w_offset: 0.,
        };
        let offsets = cache.visible_minis(11, frustum);
        let visible: Vec<_> = offsets
            .iter()
            .flat_map(|&offset| offset..offset + MINI as i32)
            .filter(|&i| (0..100).contains(&i))
            .collect();
        assert_eq!(visible, (0..100).collect::<Vec<_>>());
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
        fresh.ranges = vec![0..fresh.cache.segments + 1];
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
        eprintln!(
            "Actual GPU ring append equality: {appended} bounded updates, {} identical RGBA pixels",
            a.len() / 4
        );
        // R70: real device readback of both conductor profiles, identical
        // camera/phase/curve, with deterministic scene work and no particles.
        let mut silver_images = Vec::new();
        let mut silver_work = Vec::new();
        for palette in [
            Palette::Silver,
            Palette::SilverMercury,
            Palette::SilverChrome,
        ] {
            let mut scene = SceneGpu::new(&device, format);
            let mut camera = Camera::default();
            camera.phase = 355.;
            camera.set_follow(Follow::Orbit);
            camera.capture_zoom(1.);
            scene.prepare(
                &queue,
                &curve,
                1,
                &mut camera,
                palette,
                PointEffect::Comet,
                vp,
                0.,
            );
            let ribbons = if scene.packed_enabled {
                scene.packed_count + 1
            } else {
                scene.ranges.iter().map(|r| r.end - r.start).sum::<u32>()
            };
            silver_work.push((
                scene.mesh,
                ribbons,
                scene.ranges.clone(),
                scene.packed_enabled,
                scene.indexed_enabled,
                scene.head_count,
                scene.ambient_count,
            ));
            scene.head_count = 0;
            scene.ambient_count = 0;
            let image = render(&scene);
            // Same actual material and exact same uniform, submit hidden
            // oldest ribbons as well. This tests the conservative cutoff
            // against readback rather than only testing the algebra.
            assert!(!scene.packed_enabled);
            scene.ranges = vec![0..scene.cache.segments + 1];
            assert_eq!(
                image,
                render(&scene),
                "{palette:?} oldest-tail/frustum cull changed pixels"
            );
            let visible = image.chunks_exact(4).filter(|pixel| pixel[2] > 8).count();
            assert!(visible > 100, "{palette:?}, visible pixels {visible}");
            silver_images.push(image);
        }
        assert_eq!(silver_work[0], silver_work[1]);
        assert_eq!(silver_work[0], silver_work[2]);
        assert_ne!(silver_images[0], silver_images[1]);
        assert_ne!(silver_images[0], silver_images[2]);
        assert_ne!(silver_images[1], silver_images[2]);
        eprintln!(
            "Silver three distinct native readbacks; identical draw work: {:?}",
            silver_work[0]
        );
        // Physical fire branches use a wider but still conservatively
        // padded ribbon. Validate native readback before/after removing
        // oldest-tail culling for both new materials.
        let mut fire_images = Vec::new();
        for palette in [
            Palette::FireEmber,
            Palette::FireMolten,
            Palette::ElectricLightning,
            Palette::ElectricCorona,
        ] {
            let mut scene = SceneGpu::new(&device, format);
            let mut camera = Camera::default();
            camera.phase = 355.;
            camera.set_follow(Follow::Orbit);
            camera.capture_zoom(1.);
            scene.prepare(
                &queue,
                &curve,
                1,
                &mut camera,
                palette,
                PointEffect::Comet,
                vp,
                0.,
            );
            scene.head_count = 0;
            scene.ambient_count = 0;
            let image = render(&scene);
            assert!(!scene.packed_enabled);
            scene.ranges = vec![0..scene.cache.segments + 1];
            assert_eq!(
                image,
                render(&scene),
                "{palette:?} material cull changed pixels"
            );
            assert!(image.chunks_exact(4).any(|p| p[0] > 8));
            fire_images.push(image);
        }
        assert_ne!(fire_images[0], fire_images[1]);
        assert_ne!(fire_images[2], fire_images[3]);
        // R42: inspect the real diffraction head on its own, without
        // overlaying ribbons, particles or ambient glints.
        fresh.ranges.clear();
        let glow = render(&fresh);
        let sample = |x: usize, y: usize| &glow[(y * size[0] as usize + x) * 4..][..3];
        let core = sample(160, 120);
        // The welding spark has a warm optical footprint, without diffraction rays.
        let halo = sample(170, 124);
        let ray = sample(160, 132);
        assert!(core.iter().all(|c| *c >= 245), "{core:?}");
        assert!(halo[0] >= halo[2], "{halo:?}");
        assert!(ray[0] >= ray[2], "{ray:?}");
        assert_eq!(
            sample(215, 120),
            [0, 0, 0],
            "compact welding-spark halo boundary"
        );
        eprintln!(
            "Actual isolated Spark readback: core {core:?}, warm halo {halo:?}, edge {ray:?}"
        );
        let mut lengths = Vec::new();
        let mut previous_ray = None;
        for i in 0..=240 {
            fresh.prepare(
                &queue,
                &curve,
                1,
                &mut cam,
                Palette::Gold,
                PointEffect::ChristmasStar,
                vp,
                i as f32 / 60.,
            );
            fresh.ranges.clear();
            fresh.ambient_count = 0;
            fresh.head_count = 1;
            let pixels = render(&fresh);
            let at = |x: usize, y: usize| pixels[(y * size[0] as usize + x) * 4 + 2];
            assert_eq!(at(160, 120), 255);
            let horizontal = (0..62).rev().find(|&x| at(160 + x, 120) >= 20).unwrap();
            let vertical = (0..62).rev().find(|&y| at(160, 120 + y) >= 20).unwrap();
            if let Some((x, y)) = previous_ray {
                assert!(
                    horizontal.abs_diff(x) <= 1 && vertical.abs_diff(y) <= 1,
                    "ray endpoint jumped from {x},{y} to {horizontal},{vertical}"
                );
            }
            previous_ray = Some((horizontal, vertical));
            lengths.push((horizontal, vertical));
        }
        let x_min = lengths.iter().map(|p| p.0).min().unwrap();
        let x_max = lengths.iter().map(|p| p.0).max().unwrap();
        let y_min = lengths.iter().map(|p| p.1).min().unwrap();
        let y_max = lengths.iter().map(|p| p.1).max().unwrap();
        assert!(
            x_max - x_min >= 8 && y_max - y_min >= 8,
            "insufficient ray length variation: {x_min}..{x_max}, {y_min}..{y_max}"
        );
        eprintln!("Christmas Star isolated shader at 60 Hz: horizontal {x_min}..{x_max}px, vertical {y_min}..{y_max}px, fixed white core, endpoint changes <= 1px");
        // The optimized paths must preserve the same original quads and
        // rendering order; exercise each against an unculled direct draw.
        cam.set_follow(Follow::Chase);
        cam.capture_zoom(64.);
        cam.phase = 320.;
        fresh.prepare(
            &queue,
            &curve,
            1,
            &mut cam,
            Palette::Garland,
            PointEffect::ChristmasStar,
            vp,
            1.5,
        );
        fresh.head_count = 1;
        fresh.ambient_count = 0;
        assert!(fresh.packed_enabled, "expected packed high-zoom path");
        let packed = render(&fresh);
        fresh.packed_enabled = false;
        fresh.indexed_enabled = false;
        fresh.ranges = vec![0..fresh.cache.segments + 1];
        assert_eq!(
            packed,
            render(&fresh),
            "packed visibility must not change any rendered pixel"
        );
        cam.set_follow(Follow::Center);
        cam.capture_zoom(3.);
        fresh.prepare(
            &queue,
            &curve,
            1,
            &mut cam,
            Palette::Garland,
            PointEffect::ChristmasStar,
            vp,
            1.5,
        );
        fresh.head_count = 1;
        fresh.ambient_count = 0;
        fresh.packed_enabled = false;
        fresh.ranges = vec![0..fresh.cache.segments + 1];
        fresh.indexed_enabled = false;
        let direct = render(&fresh);
        fresh.indexed_enabled = true;
        let indexed = render(&fresh);
        let max_delta = direct
            .iter()
            .zip(&indexed)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        let changed = direct
            .chunks_exact(4)
            .zip(indexed.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        eprintln!("Exact ribbon GPU readback: packed equality; indexed max channel difference {max_delta}, changed pixels {changed}");
        assert_eq!(
            direct, indexed,
            "indexed triangle order must preserve the exact raster output"
        );
        // Switch between all scene render paths and cache densities in a
        // live sequence (no restart). Reference is the full direct drawing
        // of the same prepared scene, including the identical moving head.
        for (frame, (follow, zoom)) in [
            (Follow::Orbit, 1.),
            (Follow::Center, 3.),
            (Follow::Center, 16.),
            (Follow::Chase, 32.),
            (Follow::Chase, 64.),
            (Follow::Center, 16.),
            (Follow::Orbit, 1.),
        ]
        .into_iter()
        .enumerate()
        {
            cam.set_follow(follow);
            cam.capture_zoom(zoom);
            cam.advance(1. / 60., true);
            fresh.prepare(
                &queue,
                &curve,
                1,
                &mut cam,
                Palette::Garland,
                PointEffect::ChristmasStar,
                vp,
                2. + frame as f32 / 60.,
            );
            let optimized = render(&fresh);
            fresh.packed_enabled = false;
            fresh.indexed_enabled = false;
            fresh.ranges = vec![0..fresh.cache.segments + 1];
            assert_eq!(
                optimized,
                render(&fresh),
                "render changed at zoom/follow transition {follow:?} {zoom}"
            );
        }
        // R63 actual GPU readback: isolate the EXISTING ambient pass,
        // compare the same time with fixed and rotating camera, and verify
        // that figure-only mode still produces no ambient pixels.
        let ambient_vp = Viewport::for_scene(size[0], size[1], false, false, 1.);
        let mut fixed = SceneGpu::new(&device, format);
        let mut turned = SceneGpu::new(&device, format);
        let mut fixed_cam = Camera::default();
        let mut turned_cam = Camera::default();
        for frame in 0..=120 {
            turned_cam.yaw = frame as f32 * 0.012;
            for (scene, camera) in [(&mut fixed, &mut fixed_cam), (&mut turned, &mut turned_cam)] {
                scene.prepare(
                    &queue,
                    &curve,
                    1,
                    camera,
                    Palette::Gold,
                    PointEffect::Comet,
                    ambient_vp,
                    frame as f32 / 60.,
                );
                queue.submit(std::iter::empty());
            }
        }
        for scene in [&mut fixed, &mut turned] {
            assert_eq!(scene.ambient_count, 12);
            scene.ranges.clear();
            scene.packed_enabled = false;
            scene.indexed_enabled = false;
            scene.head_count = 0;
        }
        let a = render(&fixed);
        let b = render(&turned);
        let lit = |pixels: &[u8]| {
            pixels
                .chunks_exact(4)
                .filter(|p| p[..3].iter().any(|&v| v > 4))
                .count()
        };
        assert!(lit(&a) > 20 && lit(&b) > 20);
        assert_ne!(
            a, b,
            "camera motion must gently shift the background itself"
        );
        turned.prepare(
            &queue,
            &curve,
            1,
            &mut turned_cam,
            Palette::Gold,
            PointEffect::Comet,
            vp,
            2.,
        );
        turned.ranges.clear();
        turned.packed_enabled = false;
        turned.indexed_enabled = false;
        turned.head_count = 0;
        assert_eq!(turned.ambient_count, 0);
        assert_eq!(lit(&render(&turned)), 0);
        eprintln!(
            "R63 native isolated ambient readback: fixed {} lit pixels, rotated {}, focus 0",
            lit(&a),
            lit(&b)
        );
        // R71 materials only shade the existing submitted ribbon. Isolate
        // that ribbon from moving head/ambient effects to test the material
        // itself, then compare the optimized and full direct draw paths.
        for (follow, zoom) in [(Follow::Orbit, 1.), (Follow::Chase, 32.)] {
            cam.set_follow(follow);
            cam.capture_zoom(zoom);
            cam.phase = 320.;
            let mut images = Vec::new();
            let mut counts = None;
            for palette in [
                Palette::Stardust,
                Palette::StardustNebula,
                Palette::StardustTrail,
                Palette::Stardust,
            ] {
                fresh.prepare(
                    &queue,
                    &curve,
                    1,
                    &mut cam,
                    palette,
                    PointEffect::Comet,
                    vp,
                    2.,
                );
                let current = (
                    fresh.cache.segments,
                    fresh.head_count,
                    fresh.ambient_count,
                    fresh.packed_count,
                    fresh.ranges.clone(),
                );
                if let Some(ref expected) = counts {
                    assert_eq!(expected, &current);
                }
                counts = Some(current);
                fresh.head_count = 0;
                fresh.ambient_count = 0;
                let optimized = render(&fresh);
                fresh.packed_enabled = false;
                fresh.indexed_enabled = false;
                fresh.ranges = vec![0..fresh.cache.segments + 1];
                assert_eq!(optimized, render(&fresh));
                assert!(optimized.chunks_exact(4).any(|p| p[2] > 8));
                images.push(optimized);
            }
            assert_eq!(
                images[0], images[3],
                "base Stardust raster changes after switching materials"
            );
            assert_ne!(
                images[0], images[1],
                "Nebula must shade the ribbon differently"
            );
            assert_ne!(
                images[0], images[2],
                "Trail must shade the ribbon differently"
            );
            assert_ne!(
                images[1], images[2],
                "Variants must be independently distinguishable"
            );
        }
        eprintln!("R71 actual Stardust ribbon readback: distinct materials, unchanged submitted geometry, old material restored and exact culling parity");
    }
    #[test]
    fn projected_smooth_chord_receipt() {
        use crate::camera::{Camera, Follow};
        use crate::curve::{builtin_formulas, compile_resolution, STEPS};
        use glam::{Vec2, Vec3};
        for f in builtin_formulas().unwrap() {
            if f.is_discrete() {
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
        let (p, o) = s.update(&curve, 1, 719.9, 0., 64., PointEffect::ChristmasStar, 0.6);
        assert!(p.iter().any(|a| a[3] > 0.));
        let spark = *s.sparks.iter().find(|p| p.born < -0.10).unwrap();
        let before = spark.sample(0.).0;
        let _ = s.update(&curve, 1, 720.1, 0.01, 64., PointEffect::ChristmasStar, 0.6);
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
    fn particle_palette_fraction_never_changes_effect_mode() {
        use super::PointEffect;
        for (effect, expected) in [
            (PointEffect::Comet, 0.),
            (PointEffect::ChristmasStar, 1.),
            (PointEffect::Star, 2.),
            (PointEffect::SparkFlint, 3.),
        ] {
            let off = effect.shader_mode(false);
            let on = effect.shader_mode(true);
            assert_eq!(off, expected);
            assert_eq!(on.fract(), 0.125);
            assert_eq!(on.round(), expected);
            for threshold in [0.5, 1.5, 2.5] {
                assert_eq!(off > threshold, on > threshold);
            }
        }
    }
    #[test]
    fn material_spark_seeds_are_stable_across_retirement_and_flint_halves() {
        use super::{PointEffect, Sparkler, SPARKS};
        let curve = crate::curve::compile(&crate::curve::builtin_formulas().unwrap()[0]).unwrap();
        let mut sparkler = Sparkler::default();
        for i in 0..12 {
            sparkler.emit(&curve, 300., f64::from(i), 1., PointEffect::Star);
        }
        let mut before = [[0.; 4]; SPARKS];
        sparkler.write_palette_seeds(PointEffect::Star, &mut before);
        let seed = |values: &[[f32; 4]; SPARKS], i: usize| values[i / 4][i % 4];
        assert!((0..12).all(|i| (0.0..=1.0).contains(&seed(&before, i))));
        assert!((1..12).any(|i| seed(&before, i) != seed(&before, 0)));
        sparkler.sparks.remove(0);
        let mut after = [[0.; 4]; SPARKS];
        sparkler.write_palette_seeds(PointEffect::Star, &mut after);
        for i in 0..11 {
            assert_eq!(seed(&before, i + 1), seed(&after, i));
        }
        let mut flint = [[0.; 4]; SPARKS];
        sparkler.write_palette_seeds(PointEffect::SparkFlint, &mut flint);
        for i in 0..11 {
            assert_eq!(seed(&after, i), seed(&flint, i * 2));
            assert_eq!(seed(&flint, i * 2), seed(&flint, i * 2 + 1));
        }
    }
    #[test]
    fn spark_material_endpoints_use_only_reserved_dust_and_extra_slots() {
        use super::{
            spark_material_endpoints, Palette, PointEffect, Sparkler, DUST_COUNT, SPARKS,
            STAR_SPARKS,
        };
        let sentinel = [-1.; 4];
        let curve = crate::curve::compile(&crate::curve::builtin_formulas().unwrap()[0]).unwrap();
        let mut sparkler = Sparkler::default();
        for i in 0..STAR_SPARKS {
            sparkler.emit(
                &curve,
                300.,
                f64::from(i as u32),
                1.,
                PointEffect::SparkFlint,
            );
        }
        for palette in Palette::ALL {
            let ink = spark_material_endpoints(palette, 0.5);
            assert_eq!(
                ink.is_some(),
                palette == Palette::Garland || palette.material_id() > 0.
            );
            let mut sparks = [sentinel; SPARKS];
            let mut cools = [sentinel; DUST_COUNT];
            let mut hots = [sentinel; DUST_COUNT];
            sparkler.write_palette_inks(
                PointEffect::SparkFlint,
                palette,
                &mut sparks,
                &mut cools,
                &mut hots,
            );
            assert_eq!(sparks[..8], [sentinel; 8]);
            assert_eq!(sparks[12..], [sentinel; 4]);
            if ink.is_some() {
                assert_ne!(cools[0], sentinel);
                assert_eq!(cools[0], cools[1]);
                assert_eq!(hots[0], hots[1]);
                assert_ne!(sparks[8], sentinel);
                assert_eq!(sparks[8], sparks[10]);
                assert_eq!(sparks[9], sparks[11]);
            } else {
                assert_eq!(sparks, [sentinel; SPARKS]);
                assert_eq!(cools, [sentinel; DUST_COUNT]);
                assert_eq!(hots, [sentinel; DUST_COUNT]);
            }
        }
    }
    #[test]
    fn welding_sparks_are_backward_biased_short_lived_and_legacy_label_compatible() {
        use super::{PointEffect, Sparkler};
        assert_eq!(PointEffect::from_label(Some("Star")), PointEffect::Star);
        assert_eq!(PointEffect::from_label(Some("Spark")), PointEffect::Star);
        assert_eq!(PointEffect::Star.label(), "Spark Needle");
        assert_eq!(
            PointEffect::from_label(Some("Spark Flint")),
            PointEffect::SparkFlint
        );
        assert_eq!(PointEffect::SparkFlint.profile_label(), "Spark Flint");
        assert_eq!(PointEffect::Star.profile_label(), "Star");
        let curve = crate::curve::compile(&crate::curve::builtin_formulas().unwrap()[0]).unwrap();
        let tangent = (curve.track(300.1) - curve.track(299.9)).normalize_or_zero();
        let mut sparkler = Sparkler::default();
        for i in 0..32 {
            sparkler.emit(&curve, 300., f64::from(i), 1., PointEffect::Star);
        }
        let mean = sparkler
            .sparks
            .iter()
            .map(|p| p.velocity.dot(tangent))
            .sum::<f32>()
            / 32.;
        assert!(mean < -0.3);
        assert!(sparkler.sparks.iter().all(|p| p.lifetime <= 0.671));
        let (positions, origins) =
            sparkler.update(&curve, 2, 300., 0.5, 16., PointEffect::SparkFlint, 0.6);
        assert!(positions.iter().any(|p| p[3] > 0.));
        let occupied = positions.iter().filter(|p| p[3] > 0.).count();
        assert!(occupied <= 20, "Flint is sparse: {occupied}");
        assert!(origins.iter().any(|p| p[3] >= 2.));
        assert!(sparkler.sparks.iter().all(|p| p.acceleration.length() > 0.));
    }
    #[test]
    fn fractal_context_storage_and_recursion_layers_are_bounded() {
        use super::*;
        for f in crate::curve::builtin_formulas().unwrap() {
            let curve = crate::curve::compile(&f).unwrap();
            let (points, coarse) = context_segments(&curve);
            if curve.context_stride == 0 {
                assert!(points.is_empty() && coarse == 0);
                continue;
            }
            assert!(coarse > 0 && points.len() % 2 == 0);
            if curve.context_stride == crate::curve::TRAJECTORY_CONTEXT {
                assert!(points.len() / 2 <= TRAJECTORY_MAX_EDGES as usize);
                assert_eq!(points.len() / 2, curve.points.len() - 1);
                assert!(
                    PathCache::capacity(curve.recurrence_steps.unwrap() as u32) <= TRAJECTORY_START
                );
            } else {
                assert!(points.len() / 2 <= CONTEXT_MAX_EDGES as usize);
                assert!(
                    PathCache::capacity((curve.recurrence_steps.unwrap() / 2) as u32)
                        <= CONTEXT_START
                );
            }
            assert!(points
                .iter()
                .all(|p| p.iter().all(|v| v.is_finite()) && p[3] > 0. && p[3] <= 1.));
            if curve.context_stride != 8 {
                // Full original exact path comes first, before ancestor chords.
                for (i, p) in curve.points.windows(2).enumerate() {
                    for (j, v) in p.iter().enumerate() {
                        assert_eq!(&points[i * 2 + j][..3], &v.to_array());
                    }
                }
            }
            for b in context_blocks(&points, 0, coarse) {
                for p in &points[b.edges.start as usize * 2..b.edges.end as usize * 2] {
                    let v = Vec3::new(p[0], p[1], p[2]);
                    assert!(v.cmpge(b.min).all() && v.cmple(b.max).all());
                }
            }
        }
        assert_eq!(CONTEXT_START, 230404);
        let source = include_str!("fractal_context.wgsl");
        let module = naga::front::wgsl::parse_str(source).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }
    #[test]
    fn changing_attractor_actual_points_and_restored_ribbon_are_rendered() {
        use super::*;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..Default::default()
        });
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .expect("native Vulkan adapter");
        let (device, queue) = pollster::block_on(request_device(&adapter)).unwrap();
        let size = [256, 144];
        let vp = Viewport::for_scene(size[0], size[1], false, true, 1.);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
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
        let view = texture.create_view(&Default::default());
        let depth = depth_texture(&device, size[0], size[1]);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(size[0] * size[1] * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let render = |scene: &SceneGpu| -> Vec<u8> {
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
                    texture: &texture,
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
            buffer
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
            device.poll(wgpu::Maintain::Wait);
            rx.recv().unwrap().unwrap();
            let bytes = buffer.slice(..).get_mapped_range().to_vec();
            buffer.unmap();
            bytes
        };
        let forms = crate::curve::builtin_formulas().unwrap();
        let old = crate::curve::compile(&forms[0]).unwrap();
        let cloud =
            crate::curve::compile(forms.iter().find(|f| f.is_changing_attractor()).unwrap())
                .unwrap();
        let mut scene = SceneGpu::new(&device, format);
        let prepare =
            |scene: &mut SceneGpu, curve: &Curve, revision, mode, view, elapsed, palette| {
                let mut camera = Camera::default();
                camera.set_tracking_zoom(Some(1.65));
                camera.set_follow(mode);
                camera.view = view;
                scene.prepare_context_pipeline(&device, curve);
                scene.prepare(
                    &queue,
                    curve,
                    revision,
                    &mut camera,
                    palette,
                    PointEffect::Comet,
                    vp,
                    elapsed,
                );
            };
        use crate::camera::View;
        prepare(
            &mut scene,
            &old,
            1,
            Follow::Orbit,
            View::Iso,
            0.,
            Palette::Gold,
        );
        let mut control = SceneGpu::new(&device, format);
        prepare(
            &mut control,
            &old,
            1,
            Follow::Orbit,
            View::Iso,
            0.,
            Palette::Gold,
        );
        assert!(render(&control) == render(&scene));
        assert!(scene.attractor.is_none());
        for (i, palette) in [Palette::Gold, Palette::StardustNebula, Palette::WindZephyr]
            .into_iter()
            .enumerate()
        {
            prepare(
                &mut scene,
                &cloud,
                2,
                Follow::Orbit,
                View::Iso,
                i as f32 / 30.,
                palette,
            );
            let image = render(&scene);
            assert!(
                image
                    .chunks_exact(4)
                    .filter(|p| p[..3].iter().any(|x| *x > 8))
                    .count()
                    > 1000
            );
            assert!(scene.attractor.is_some());
        }
        let head = cloud.preview_point(0.);
        prepare(
            &mut scene,
            &cloud,
            2,
            Follow::Orbit,
            View::Iso,
            2. / 30.,
            Palette::WindZephyr,
        );
        let a = render(&scene);
        prepare(
            &mut scene,
            &cloud,
            2,
            Follow::Orbit,
            View::Iso,
            2. / 30.,
            Palette::WindZephyr,
        );
        assert_eq!(a, render(&scene));
        assert_eq!(head, cloud.preview_point(0.));
        for mode in [Follow::Center, Follow::Chase] {
            for view in View::SIDES {
                prepare(
                    &mut scene,
                    &cloud,
                    2,
                    mode,
                    view,
                    0.2,
                    Palette::StardustNebula,
                );
                assert!(
                    render(&scene)
                        .chunks_exact(4)
                        .filter(|p| p[..3].iter().any(|x| *x > 8))
                        .count()
                        > 100
                );
            }
        }
        scene.prepare_attractor_preview(&device, &queue, &cloud, 2, 0.6, 0.25);
        let same_frame = cloud.preview_point(0.);
        prepare(
            &mut scene,
            &cloud,
            2,
            Follow::Chase,
            View::Iso,
            0.25,
            Palette::StardustNebula,
        );
        assert_eq!(same_frame, cloud.preview_point(0.));
        let frozen = render(&scene);
        prepare(
            &mut scene,
            &cloud,
            2,
            Follow::Chase,
            View::Iso,
            0.25,
            Palette::StardustNebula,
        );
        assert!(
            frozen == render(&scene),
            "paused mid-transition camera and actual samples unchanged"
        );
        prepare(
            &mut scene,
            &old,
            3,
            Follow::Orbit,
            View::Iso,
            0.,
            Palette::Gold,
        );
        assert!(scene.attractor.is_none());
        // The original Comet keeps its emission serial across a selection.
        // Match that exact old-old sequence instead of comparing different
        // particle histories; this checks the shared ring restoration.
        prepare(
            &mut control,
            &old,
            3,
            Follow::Orbit,
            View::Iso,
            0.,
            Palette::Gold,
        );
        assert!(
            render(&control) == render(&scene),
            "shared ribbon cache rebuilt after attractor"
        );
        // Integration regression: cloud writes the beginning of shared world
        // storage; the ordered presets use a reserved tail. Switching from
        // cloud to either preset must rebuild the ribbon in the same frame.
        let mut forms = forms;
        forms.push(crate::curve::retired_formula_fixtures()[2].clone());
        for (i, name) in [
            "Spatial Levy C",
            "Spatial Gosper",
            "Heighway dragon",
            "Recursive Nebula",
        ]
        .into_iter()
        .enumerate()
        {
            let shape =
                crate::curve::compile(forms.iter().find(|f| f.name == name).unwrap()).unwrap();
            let revision = 4 + 2 * i as u64;
            prepare(
                &mut scene,
                &cloud,
                revision,
                Follow::Orbit,
                View::Iso,
                0.,
                Palette::Gold,
            );
            assert!(scene.attractor.is_some());
            prepare(
                &mut scene,
                &shape,
                revision + 1,
                Follow::Orbit,
                View::Iso,
                0.,
                Palette::Gold,
            );
            assert!(scene.attractor.is_none());
            let mut reference = SceneGpu::new(&device, format);
            prepare(
                &mut reference,
                &shape,
                revision + 1,
                Follow::Orbit,
                View::Iso,
                0.,
                Palette::Gold,
            );
            // Compare actual context and ribbon pixels without differently
            // aged point particles, which intentionally survive selections.
            for s in [&mut scene, &mut reference] {
                s.head_count = 0;
                s.ambient_count = 0;
            }
            let actual = render(&scene);
            assert!(
                actual
                    .chunks_exact(4)
                    .any(|p| p[..3].iter().any(|b| *b != 0)),
                "{name}"
            );
            assert_eq!(
                actual,
                render(&reference),
                "{name}: restored context/ribbon image"
            );
        }
    }
    #[test]
    fn actual_fractal_context_culling_preserves_rendered_pixels() {
        use super::*;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..Default::default()
        });
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .expect("native Vulkan adapter");
        let (device, queue) = pollster::block_on(request_device(&adapter)).unwrap();
        let size = [256, 144];
        let vp = Viewport::for_scene(size[0], size[1], false, true, 1.);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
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
        let view = texture.create_view(&Default::default());
        let depth = depth_texture(&device, size[0], size[1]);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(size[0] * size[1] * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let render = |scene: &SceneGpu| -> Vec<u8> {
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
                    texture: &texture,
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
            buffer
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
            device.poll(wgpu::Maintain::Wait);
            rx.recv().unwrap().unwrap();
            let bytes = buffer.slice(..).get_mapped_range().to_vec();
            buffer.unmap();
            bytes
        };
        let mut scene = SceneGpu::new(&device, format);
        let mut visible = 0;
        for (i, f) in crate::curve::builtin_formulas().unwrap().iter().enumerate() {
            let curve = crate::curve::compile(f).unwrap();
            if curve.context_stride == 0 {
                if i == 0 {
                    scene.prepare_context_pipeline(&device, &curve);
                    assert!(scene.context_pipeline.is_none());
                }
                continue;
            }
            scene.prepare_context_pipeline(&device, &curve);
            for (follow, view) in [
                (Follow::Center, crate::camera::View::Iso),
                (Follow::Center, crate::camera::View::Xy),
                (Follow::Center, crate::camera::View::Xz),
                (Follow::Center, crate::camera::View::Yz),
                (Follow::Chase, crate::camera::View::Iso),
            ] {
                let mut cam = Camera::default();
                cam.set_follow(follow);
                cam.view = view;
                cam.capture_zoom(16.);
                cam.phase = 1370.;
                scene.prepare(
                    &queue,
                    &curve,
                    i as u64,
                    &mut cam,
                    Palette::StardustNebula,
                    PointEffect::Comet,
                    vp,
                    0.,
                );
                scene.ranges.clear();
                scene.head_count = 0;
                scene.ambient_count = 0;
                let compact = render(&scene);
                let full = if scene.context_coarse < scene.context_count {
                    scene.context_coarse..scene.context_count
                } else {
                    0..scene.context_coarse
                };
                let drawn = scene.context_ranges.iter().map(|r| r.len()).sum::<usize>();
                assert!(drawn <= full.len());
                visible += usize::from(
                    compact
                        .chunks_exact(4)
                        .any(|p| p[..3].iter().any(|b| *b != 0)),
                );
                scene.context_ranges = vec![full];
                assert!(
                    compact == render(&scene),
                    "{} {:?} {:?}",
                    f.name,
                    follow,
                    view
                );
            }
        }
        assert!(visible >= 10);
    }
    #[test]
    fn minute_fireworks_reuse_anchors_and_finish_in_time() {
        use super::{ambient_field, new_year_field, Vec2, Viewport, AMBIENT_MAX};
        let vp = Viewport::for_scene(1280, 720, false, false, 1.);
        let (ordinary, n) = ambient_field(0., vp, Vec2::ZERO, true);
        let mut first_bursts = [false; AMBIENT_MAX];
        let mut max_active = 0;
        for i in 1..1800 {
            let time = i as f32 / 30.;
            let mut field = ordinary;
            new_year_field(&mut field, n, time, vp);
            let mut active = 0;
            for k in 0..n as usize {
                assert_eq!(field[k][..2], ordinary[k][..2]);
                if field[k][3] > 10. {
                    assert!(field[k][2] < 0. && field[k][2] > -1.);
                    active += 1;
                    if time <= 4. {
                        first_bursts[k] = true;
                    }
                }
            }
            assert_eq!(field[n as usize..], ordinary[n as usize..]);
            max_active = max_active.max(active);
        }
        assert!(first_bursts[..n as usize].iter().all(|seen| *seen));
        assert!(max_active < n, "bursts must not all flash together");
        for age in [-0.01, 60., 61.] {
            let mut field = ordinary;
            new_year_field(&mut field, n, age, vp);
            assert_eq!(field, ordinary);
        }
    }

    #[test]
    fn ambient_glints_are_bounded_deterministic_and_absent_in_focus() {
        use super::{ambient_field, smooth01, Vec2, Viewport, AMBIENT_MAX, DISTANT_STARS};
        let vp = Viewport::for_scene(1280, 720, false, false, 1.);
        let (a, n) = ambient_field(3., vp, Vec2::ZERO, false);
        assert_eq!((a, n), ambient_field(3., vp, Vec2::ZERO, false));
        assert_eq!(n, 42);
        assert!(n <= AMBIENT_MAX as u32);
        assert!(a
            .iter()
            .all(|p| p[0].abs() <= 1. && p[1].abs() <= 1. && p[2] >= 0. && p[2] <= 1.10));
        let mut previous = ambient_field(0., vp, Vec2::ZERO, false).0;
        let mut flare_counts = [0; AMBIENT_MAX];
        let mut light_sum = 0_f64;
        let mut prior_envelope_sum = 0_f64;
        for i in 1..=2400 {
            let next = ambient_field(i as f32 / 60., vp, Vec2::ZERO, false).0;
            let mut active_flares = 0;
            for (j, (a, b)) in previous
                .iter()
                .zip(next.iter())
                .take(n as usize)
                .enumerate()
            {
                // No random teleport, even at the exact cycle wrap.
                assert_eq!((a[0], a[1], a[3]), (b[0], b[1], b[3]));
                assert!((a[2] - b[2]).abs() < 0.045);
                assert!((3.0..=5.9).contains(&a[3]));
                let star = DISTANT_STARS[j];
                let age = ((f64::from(i as f32 / 60.) * star.inverse_period + star.phase).fract()
                    / 0.75) as f32;
                let prior = star.peak * smooth01(age / 0.23) * smooth01((1. - age) / 0.31);
                assert!(b[2] >= 0.40 * prior - 1e-6 && b[2] <= 2.25 * prior + 1e-6);
                light_sum += f64::from(b[2]);
                prior_envelope_sum += f64::from(prior);
                if b[2] > prior * 0.40 + 0.10 {
                    flare_counts[j] += 1;
                    active_flares += 1;
                }
            }
            assert!(active_flares < 12);
            previous = next;
        }
        assert!(
            flare_counts
                .iter()
                .take(n as usize)
                .filter(|&&c| c > 0)
                .count()
                > 25
        );
        // Preserve the pulse duty fraction relative to the envelope.
        assert!((0.58..=0.75).contains(&(light_sum / prior_envelope_sum)));
        let clean = Viewport::for_scene(1280, 720, false, true, 1.);
        assert_eq!(ambient_field(3., clean, Vec2::ZERO, false).1, 0);
    }
    #[test]
    fn festive_distant_fireworks_only_reuse_dark_glints_and_stay_rare() {
        use super::{ambient_field, smooth01, Vec2, Viewport, AMBIENT_MAX};
        let vp = Viewport::for_scene(1280, 720, false, false, 1.);
        let clean = Viewport::for_scene(1280, 720, false, true, 1.);
        assert_eq!(ambient_field(17., clean, Vec2::ZERO, true).1, 0);
        let mut starts = 0;
        let initial = ambient_field(0., vp, Vec2::ZERO, true).0;
        let mut last = initial.map(|p| p[2]);
        let mut max_active = 0;
        for i in 1..=120 * 60 {
            let t = i as f32 / 60.;
            let (regular, n) = ambient_field(t, vp, Vec2::ZERO, false);
            let (festive, m) = ambient_field(t, vp, Vec2::ZERO, true);
            assert_eq!(n, m);
            let mut active = 0;
            for k in 0..n as usize {
                let (a, b) = (regular[k], festive[k]);
                assert_eq!((a[0], a[1]), (b[0], b[1]));
                if b[2] < 0. {
                    assert_eq!(b[3], 7.2);
                    assert_eq!(a[2], 0.);
                    let age = -b[2];
                    assert!((0. ..=1.).contains(&age));
                    if last[k] >= 0. {
                        starts += 1;
                        assert!(smooth01(age / 0.22) < 0.06);
                    } else {
                        assert!((b[2] - last[k]).abs() < 0.025);
                    }
                    active += 1;
                } else {
                    assert_eq!((a[2], a[3]), (b[2], b[3]));
                    if last[k] < 0. {
                        assert!(smooth01((1. + last[k]) / 0.52) < 0.04);
                    }
                }
                last[k] = b[2];
            }
            max_active = max_active.max(active);
        }
        assert!(
            (10..=80).contains(&starts),
            "bursts over 120 seconds: {starts}"
        );
        assert!(max_active <= 4, "simultaneous bursts: {max_active}");
    }
    #[test]
    fn distant_glints_drift_continuously_with_small_depth_difference() {
        use super::{
            ambient_field, distant_shift, Camera, DistantDrift, Follow, Vec2, Vec3, Viewport,
        };
        let vp = Viewport::for_scene(1280, 720, false, false, 1.);
        let formulas = crate::curve::builtin_formulas().unwrap();
        let curve = crate::curve::compile(&formulas[0]).unwrap();
        let mut camera = Camera::default();
        let mut state = DistantDrift::default();
        let mut previous = state.update(0., Vec2::ZERO);
        for i in 1..=1200 {
            if i == 401 {
                camera.set_follow(Follow::Center);
            }
            if i == 801 {
                camera.set_follow(Follow::Chase);
            }
            camera.advance(1. / 60., true);
            let head = curve.track(camera.phase);
            let (eye, right, up, forward) = if camera.follow == Follow::Chase {
                let b = camera.basis(&curve);
                (b.eye, b.right, b.vertical, b.forward)
            } else {
                (Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z)
            };
            let target = distant_shift(
                &camera,
                &curve,
                camera.center_target(head),
                eye,
                right,
                up,
                forward,
            );
            assert!(target.abs().max_element() <= 21.01);
            let drift = state.update(i as f32 / 60., target);
            assert!((drift - previous).abs().max_element() < 1.1);
            previous = drift;
        }
        let base = ambient_field(3., vp, Vec2::ZERO, false).0;
        let moved = ambient_field(3., vp, Vec2::new(20., -20.), false).0;
        let delta0 = moved[0][0] - base[0][0];
        let delta1 = moved[1][0] - base[1][0];
        assert!((delta0 - delta1).abs() > 0.0001);
        for (a, b) in base.iter().zip(moved.iter()).take(42) {
            assert!(b[0].abs() < 1. && b[1].abs() < 1.);
            assert!(b[0] > a[0] && b[1] < a[1]);
            assert_eq!((a[2], a[3]), (b[2], b[3]));
        }
        // Same absolute pixel shift for FHD, ultrawide and normal desktop;
        // tiny preview additionally clamps NDC to stay within the sky.
        let mut expected = None;
        for (w, h) in [
            (640, 360),
            (1280, 720),
            (1920, 1080),
            (3440, 1440),
            (3840, 2160),
        ] {
            let vp = Viewport::for_scene(w, h, false, false, 1.);
            let fixed = ambient_field(3., vp, Vec2::ZERO, false).0;
            let shifted = ambient_field(3., vp, Vec2::new(19., -19.), false).0;
            let displacement = Vec2::new(
                (shifted[0][0] - fixed[0][0]) * w as f32 * 0.5,
                (shifted[0][1] - fixed[0][1]) * h as f32 * 0.5,
            );
            assert!(displacement.abs().max_element() <= 19.001);
            if w >= 1280 {
                if let Some(expected) = expected {
                    let diff: Vec2 = displacement - expected;
                    assert!(diff.abs().max_element() < 0.0003);
                } else {
                    expected = Some(displacement);
                }
            }
            assert!(shifted.iter().all(|p| p[0].abs() < 1. && p[1].abs() < 1.));
        }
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
    fn ordinary_star_head_light_matches_normal_to_close_smoothly() {
        let gain = super::ordinary_star_head_gain;
        assert_eq!(gain(0.25), 0.40);
        assert_eq!(gain(1.), 0.40);
        assert!((gain(8.) - 0.68).abs() < 0.00001);
        assert_eq!(gain(8.), gain(64.));
        let mut previous = gain(1.);
        for i in 1..=700 {
            let next = gain(1. + i as f32 * 0.01);
            assert!(next >= previous && next - previous < 0.001);
            previous = next;
        }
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
    fn actual_track_button_after_center_changes_rendered_view() {
        use super::*;
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: None,
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
        }))
        .expect("native test GPU");
        let (device, queue) = pollster::block_on(request_device(&adapter)).unwrap();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let size = [640, 360];
        let vp = Viewport::for_scene(size[0], size[1], false, true, 1.);
        let mut scene = SceneGpu::new(&device, format);
        let path =
            std::env::temp_dir().join(format!("mathsaver-track-render-{}", std::process::id()));
        let mut app = crate::app::App::new(Some(path.clone()), false).unwrap();
        app.choose_named("Trefoil").unwrap();
        app.palette = Palette::Gold;
        app.camera.phase = 320.;
        let ctx = crate::fonts::context();
        crate::app::App::apply_style(&ctx);
        let mut time = 0.;
        let mut ui_frame = |app: &mut crate::app::App, events: Vec<egui::Event>| {
            time += 0.1;
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::Vec2::new(size[0] as f32, size[1] as f32),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| app.ui(ctx),
            )
        };
        let mut output = ui_frame(&mut app, vec![]);
        for _ in 0..3 {
            output = ui_frame(&mut app, vec![]);
        }
        let pos = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Circle(c)
                    if c.radius == 9. && c.center.x < 80. && c.center.y > 200. =>
                {
                    Some(c.center)
                }
                _ => None,
            })
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .expect("actual upper Track control");
        let event = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let mut render = |app: &mut crate::app::App| -> Vec<u8> {
            scene.prepare(
                &queue,
                &app.curve,
                app.revision,
                &mut app.camera,
                app.palette,
                app.point_effect,
                vp,
                0.,
            );
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Tracking click rendered scene"),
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
            let view = texture.create_view(&Default::default());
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
                    texture: &texture,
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
        let orbit = render(&mut app);
        ui_frame(
            &mut app,
            vec![egui::Event::PointerMoved(pos), event(true), event(false)],
        );
        assert_eq!(app.camera.follow, Follow::Center);
        let center = render(&mut app);
        assert_ne!(orbit, center, "click must reframe actual scene");
        // Both queued clicks start inside visible Center tracking. Following
        // a slow frame, the complete sequence is Center -> Chase -> Auto.
        ui_frame(
            &mut app,
            vec![event(true), event(false), event(true), event(false)],
        );
        assert_eq!(app.camera.follow, Follow::Chase);
        assert!(app.camera.auto_tracking(), "both clicks must be applied");
        let chase = render(&mut app);
        assert_ne!(
            center, chase,
            "second tracking action must change actual scene"
        );
        for pixels in [&orbit, &center, &chase] {
            assert!(pixels.chunks_exact(4).any(|p| p[0] > 8));
        }
        ui_frame(&mut app, vec![event(true), event(false)]);
        assert_eq!(app.camera.follow, Follow::Orbit);
        assert!(!app.camera.auto_tracking());
        assert_ne!(
            chase,
            render(&mut app),
            "Auto stop must change rendered view"
        );
        drop(app);
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn auto_pipeline_compiles_while_steady_frames_continue() {
        use super::*;
        use std::time::{Duration, Instant};
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: None,
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
        }))
        .expect("native test GPU");
        let (device, queue) = pollster::block_on(request_device(&adapter)).unwrap();
        let device = Arc::new(device);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let mut scene = SceneGpu::new(&device, format);
        let ctx = crate::fonts::context();
        let mut ui = egui_wgpu::Renderer::new(&device, format, None, 1);
        let size = [640, 360];
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Auto camera activation test"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let depth = depth_texture(&device, size[0], size[1]);
        let vp = Viewport::for_scene(size[0], size[1], false, true, 1.);
        let formula = crate::curve::builtin_formulas()
            .unwrap()
            .into_iter()
            .find(|f| f.name == "Trefoil")
            .unwrap();
        let curve = crate::curve::compile(&formula).unwrap();
        let mut camera = Camera::default();
        let mut frame = |scene: &mut SceneGpu, camera: &mut Camera, palette: Palette| {
            let time = Instant::now();
            let output = ctx.run(egui::RawInput::default(), |_| {});
            scene.prepare(
                &queue,
                &curve,
                0,
                camera,
                palette,
                PointEffect::Comet,
                vp,
                0.,
            );
            encode_frame(
                &device, &queue, scene, &mut ui, &view, &depth, vp, &ctx, output, size,
            );
            device.poll(wgpu::Maintain::Wait);
            time.elapsed().as_secs_f64() * 1000.
        };
        assert!(scene.poll_auto_pipeline(&device, false).unwrap());
        assert!(scene.transition_core.is_none() && scene.transition_loading.is_none());
        let _ = frame(&mut scene, &mut camera, Palette::Gold);
        let steady: Vec<_> = (0..20)
            .map(|_| frame(&mut scene, &mut camera, Palette::Gold))
            .collect();
        let activation = Instant::now();
        camera.enable_auto_tracking();
        let ready = scene.poll_auto_pipeline(&device, true).unwrap();
        assert!(!ready);
        let spawn_ms = activation.elapsed().as_secs_f64() * 1000.;
        camera.set_auto_pipeline_ready(false);
        let mut pending = Vec::new();
        loop {
            pending.push(frame(&mut scene, &mut camera, Palette::Gold));
            let ready = scene.poll_auto_pipeline(&device, true).unwrap();
            camera.set_auto_pipeline_ready(ready);
            if ready {
                break;
            }
            assert!(activation.elapsed() < Duration::from_secs(10));
        }
        let ready_ms = activation.elapsed().as_secs_f64() * 1000.;
        assert!(scene.transition_core.is_some());
        // One actual post-dwell transitional draw, then the original shader
        // is used again at manual interruption and the optional pair drops.
        for _ in 0..600 {
            camera.advance(1. / 60., false);
        }
        let transition_ms = frame(&mut scene, &mut camera, Palette::Gold);
        assert!(scene.transition_active);
        for match_palette in [false, true] {
            scene.set_particle_palette(match_palette);
            for palette in [Palette::ElectricLightning, Palette::ElectricCorona] {
                let _ = frame(&mut scene, &mut camera, palette);
                assert!(scene.transition_active);
            }
        }
        scene.set_particle_palette(false);
        camera.set_follow(Follow::Orbit);
        assert!(scene.poll_auto_pipeline(&device, false).unwrap());
        let _ = frame(&mut scene, &mut camera, Palette::Gold);
        assert!(scene.transition_core.is_none() && !scene.transition_active);
        eprintln!(
            "R92_ACTIVATION spawn_ms={spawn_ms:.3} ready_ms={ready_ms:.3} steady_frames={steady:?} pending_frames={pending:?} first_transition_ms={transition_ms:.3}"
        );
    }

    #[test]
    fn electric_discharge_is_lazy_bounded_and_stable_across_camera_and_time() {
        use super::*;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::util::backend_bits_from_env().unwrap_or(wgpu::Backends::PRIMARY),
            ..Default::default()
        });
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
        let mut scene = SceneGpu::new(&device, wgpu::TextureFormat::Rgba8Unorm);
        let curve = crate::curve::compile(
            &crate::curve::builtin_formulas()
                .unwrap()
                .into_iter()
                .find(|f| f.name == "Trefoil")
                .unwrap(),
        )
        .unwrap();
        let mut camera = Camera::default();
        camera.phase = 165.;
        let vp = Viewport::for_scene(1280, 720, false, true, 1.);
        scene.prepare_electric_pipeline(&device, Palette::ElectricLightning);
        assert!(scene.electric.is_none());
        scene.prepare_electric_pipeline(&device, Palette::ElectricGap);
        scene.prepare(
            &queue,
            &curve,
            1,
            &mut camera,
            Palette::ElectricGap,
            PointEffect::Comet,
            vp,
            0.,
        );
        let first = scene.electric.as_ref().unwrap();
        assert_eq!(first.draw_edges, 26);
        let event = first.event;
        camera.phase += 5.;
        camera.yaw += 0.2;
        camera.capture_zoom(16.);
        scene.prepare(
            &queue,
            &curve,
            1,
            &mut camera,
            Palette::ElectricGap,
            PointEffect::Comet,
            vp,
            0.2,
        );
        let next = scene.electric.as_ref().unwrap();
        assert_eq!(next.event, event);
        assert_eq!(next.draw_edges, 26);
        scene.prepare(
            &queue,
            &curve,
            1,
            &mut camera,
            Palette::ElectricGap,
            PointEffect::Comet,
            vp,
            1.6,
        );
        assert_eq!(scene.electric.as_ref().unwrap().draw_edges, 0);
        scene.prepare(
            &queue,
            &curve,
            1,
            &mut camera,
            Palette::ElectricGap,
            PointEffect::Comet,
            vp,
            3.,
        );
        assert_ne!(scene.electric.as_ref().unwrap().event, event);
        camera.phase = 165.;
        scene.prepare_electric_pipeline(&device, Palette::ElectricCorona);
        assert!(scene.electric.is_none());
        scene.prepare_electric_pipeline(&device, Palette::ElectricGap);
        scene.prepare(
            &queue,
            &curve,
            1,
            &mut camera,
            Palette::ElectricGap,
            PointEffect::Comet,
            vp,
            0.,
        );
        assert_eq!(scene.electric.as_ref().unwrap().draw_edges, 26);
        scene.prepare_electric_pipeline(&device, Palette::ElectricCorona);
        assert!(scene.electric.is_none());
    }

    #[test]
    fn shader_is_valid_wgsl() {
        let transition = super::transition_program::source();
        for src in [
            include_str!("trefoil.wgsl"),
            transition.as_str(),
            include_str!("electric_discharge.wgsl"),
        ] {
            let module = naga::front::wgsl::parse_str(src).unwrap();
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .unwrap();
        }
    }
    #[test]
    fn seasonal_wide_framing_retains_the_tree_position_without_a_crop() {
        use super::*;
        let formulas = crate::curve::builtin_formulas().unwrap();
        let tree = formulas
            .iter()
            .map(crate::curve::compile)
            .find_map(|curve| curve.ok().filter(|curve| curve.xy_upright))
            .unwrap();
        let mut camera = Camera::default();
        for (w, h) in [(1920, 1080), (3440, 1440)] {
            let vp = Viewport::for_scene(w, h, false, false, 1.);
            let (zoom, offset) = holiday_framing(&tree, &camera, vp, None, (true, false)).unwrap();
            assert!((zoom - 0.9).abs() < 1e-6);
            // At yaw=pitch=0 the upright shader's screen-up axis is -Y.
            // Reproduce the original 90% viewport's center at y=0.45H.
            let projected_y = offset.y * zoom * vp.w.min(vp.h) / (3.65 * vp.h);
            assert!((projected_y - 0.1).abs() < 1e-6);
            let (_, greeting) = holiday_framing(&tree, &camera, vp, None, (false, true)).unwrap();
            assert_eq!(offset, -greeting);
            assert!(holiday_framing(&tree, &camera, vp, None, (false, false)).is_none());
            let vp_hidden = Viewport::for_scene(w, h, false, true, 1.);
            assert!(holiday_framing(&tree, &camera, vp_hidden, None, (true, false)).is_none());
            camera.capture_zoom(16.);
            assert!(holiday_framing(&tree, &camera, vp, None, (true, false)).is_none());
            camera.capture_zoom(1.);
        }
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
