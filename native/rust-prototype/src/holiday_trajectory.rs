//! Approved B: three thin, sharp mathematical branch trajectories around an
//! authored mathematical outline. No glyph atlas, image, installed font, or
//! decorative overlay texture. All sampled vertices exist only during an event.
use crate::gpu::Palette;
use egui::{
    epaint::{Mesh, Vertex, WHITE_UV},
    Color32, Pos2, Rect, Shape, Vec2,
};

const CHUNK: usize = 8;
fn p(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}
fn line(points: &[(f32, f32)]) -> Vec<Vec2> {
    points.iter().map(|&(x, y)| p(x, y)).collect()
}
fn paths(ch: u8) -> Vec<Vec<Vec2>> {
    match ch {
        b'0' => vec![line(&[
            (0.500, 0.020),
            (0.840, 0.160),
            (0.940, 0.500),
            (0.830, 0.840),
            (0.500, 0.980),
            (0.160, 0.840),
            (0.060, 0.500),
            (0.160, 0.160),
            (0.500, 0.020),
        ])],
        b'1' => vec![
            line(&[(0.190, 0.250), (0.500, 0.020), (0.500, 0.980)]),
            line(&[(0.180, 0.980), (0.820, 0.980)]),
        ],
        b'2' => vec![line(&[
            (0.080, 0.220),
            (0.240, 0.020),
            (0.750, 0.020),
            (0.920, 0.200),
            (0.880, 0.350),
            (0.090, 0.980),
            (0.920, 0.980),
        ])],
        b'3' => vec![line(&[
            (0.100, 0.100),
            (0.450, 0.020),
            (0.840, 0.100),
            (0.930, 0.300),
            (0.520, 0.460),
            (0.930, 0.610),
            (0.890, 0.840),
            (0.520, 0.980),
            (0.100, 0.880),
        ])],
        b'4' => vec![
            line(&[(0.700, 0.030), (0.080, 0.660), (0.910, 0.660)]),
            line(&[(0.700, 0.030), (0.700, 0.980)]),
        ],
        b'5' => vec![line(&[
            (0.890, 0.020),
            (0.180, 0.020),
            (0.130, 0.460),
            (0.550, 0.380),
            (0.910, 0.550),
            (0.920, 0.790),
            (0.620, 0.980),
            (0.200, 0.930),
            (0.080, 0.820),
        ])],
        b'6' => vec![line(&[
            (0.820, 0.050),
            (0.390, 0.120),
            (0.120, 0.450),
            (0.090, 0.780),
            (0.330, 0.980),
            (0.720, 0.980),
            (0.920, 0.780),
            (0.860, 0.550),
            (0.530, 0.430),
            (0.120, 0.570),
        ])],
        b'7' => vec![line(&[(0.080, 0.020), (0.940, 0.020), (0.350, 0.980)])],
        b'8' => vec![line(&[
            (0.500, 0.460),
            (0.080, 0.290),
            (0.170, 0.080),
            (0.500, 0.020),
            (0.830, 0.080),
            (0.920, 0.290),
            (0.500, 0.460),
            (0.080, 0.670),
            (0.170, 0.890),
            (0.500, 0.980),
            (0.830, 0.890),
            (0.920, 0.670),
            (0.500, 0.460),
        ])],
        b'9' => vec![line(&[
            (0.160, 0.940),
            (0.580, 0.880),
            (0.850, 0.550),
            (0.920, 0.220),
            (0.680, 0.020),
            (0.280, 0.020),
            (0.080, 0.220),
            (0.140, 0.450),
            (0.470, 0.570),
            (0.880, 0.430),
        ])],
        b':' => vec![
            line(&[
                (0.500, 0.230),
                (0.720, 0.310),
                (0.500, 0.390),
                (0.280, 0.310),
                (0.500, 0.230),
            ]),
            line(&[
                (0.500, 0.640),
                (0.720, 0.720),
                (0.500, 0.800),
                (0.280, 0.720),
                (0.500, 0.640),
            ]),
        ],
        b'H' => vec![
            line(&[(0.120, 0.020), (0.120, 0.980)]),
            line(&[(0.880, 0.020), (0.880, 0.980)]),
            line(&[(0.120, 0.500), (0.880, 0.500)]),
        ],
        b'A' => vec![
            line(&[(0.050, 0.980), (0.500, 0.020), (0.950, 0.980)]),
            line(&[(0.240, 0.600), (0.760, 0.600)]),
        ],
        b'P' => vec![line(&[
            (0.130, 0.980),
            (0.130, 0.020),
            (0.630, 0.020),
            (0.900, 0.170),
            (0.900, 0.340),
            (0.630, 0.480),
            (0.130, 0.480),
        ])],
        b'R' => vec![
            line(&[
                (0.130, 0.980),
                (0.130, 0.020),
                (0.630, 0.020),
                (0.900, 0.170),
                (0.900, 0.340),
                (0.630, 0.480),
                (0.130, 0.480),
            ]),
            line(&[(0.520, 0.480), (0.960, 0.980)]),
        ],
        b'Y' => vec![
            line(&[(0.040, 0.020), (0.500, 0.540), (0.960, 0.020)]),
            line(&[(0.500, 0.540), (0.500, 0.980)]),
        ],
        b'N' => vec![line(&[
            (0.120, 0.980),
            (0.120, 0.020),
            (0.880, 0.980),
            (0.880, 0.020),
        ])],
        b'E' => vec![
            line(&[
                (0.910, 0.020),
                (0.130, 0.020),
                (0.130, 0.980),
                (0.910, 0.980),
            ]),
            line(&[(0.130, 0.480), (0.750, 0.480)]),
        ],
        b'W' => vec![line(&[
            (0.020, 0.020),
            (0.250, 0.980),
            (0.500, 0.430),
            (0.750, 0.980),
            (0.980, 0.020),
        ])],
        _ => Vec::new(),
    }
}
fn width(ch: u8) -> f32 {
    match ch {
        b' ' => 0.42,
        b':' => 0.32,
        _ => 0.76,
    }
}
fn resample(points: &[Vec2], step: f32) -> (Vec<Vec2>, f32) {
    let mut result = Vec::new();
    let mut total = 0.;
    for segment in points.windows(2) {
        let v = segment[1] - segment[0];
        let len = v.length();
        if len <= 1e-6 {
            continue;
        }
        let count = (len / step).ceil().max(1.) as usize;
        result.extend((0..count).map(|i| segment[0] + v * (i as f32 / count as f32)));
        total += len;
    }
    result.push(*points.last().unwrap());
    (result, total)
}
fn blend(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
fn color(palette: Palette, u: f32, phase: f32, strand: usize) -> Color32 {
    let along = (u * 23. + strand as f32 * 0.43).max(0.);
    let i = along.floor();
    let d = along.fract() - 0.5;
    let hue = (i * 0.618 + 0.16).fract() * 6.;
    let bulb: [f32; 3] =
        [0., 4., 2.].map(|off| (((hue + off).rem_euclid(6.) - 3.).abs() - 1.).clamp(0., 1.));
    let light = 0.6 + 0.4 * (0.25 + i * 2.4).sin();
    let christmas = blend(
        [0.03 * 255., 0.56 * 255., 0.16 * 255.],
        bulb.map(|b| b * light * 2.4 * 255.),
        (-d * d * 12.).exp(),
    );
    let base = palette.color().to_array();
    let theme = [base[0] as f32, base[1] as f32, base[2] as f32];
    let wave = 0.42 + 0.47 * (0.5 + 0.5 * phase.sin());
    let c = match palette {
        Palette::Garland => christmas,
        Palette::NeonTube | Palette::NeonArc => {
            blend(theme, [255., 239., 211.], 0.08 + 0.30 * phase.cos().abs())
        }
        Palette::WindZephyr => blend(
            [187., 205., 216.],
            [220., 248., 236.],
            0.25 * phase.sin().abs(),
        ),
        Palette::WindSirocco => blend(theme, [242., 220., 177.], 0.25 * phase.sin().abs()),
        _ => blend(theme, [243., 247., 255.], 0.25 * phase.sin().abs()),
    };
    let gain = if matches!(palette, Palette::WindZephyr | Palette::WindSirocco) {
        0.52 + 0.40 * wave
    } else {
        (0.65 + wave * 0.55).min(1.0)
    };
    let bright = c.map(|v| (v * gain).clamp(0., 255.) as u8);
    Color32::from_rgb(bright[0], bright[1], bright[2])
}
fn orbit_point(
    pt: Vec2,
    tangent: Vec2,
    q: f32,
    h: f32,
    k: usize,
    strand: usize,
    palette: Palette,
) -> (Vec2, f32) {
    let normal = p(-tangent.y, tangent.x);
    let factor = 0.095;
    let period = 49.0 + strand as f32 * 7.;
    let phase = (q / period + strand as f32 * 0.28 + k as f32 * 0.11).rem_euclid(1.);
    let tri = if phase < 0.23 {
        -1. + 2. * phase / 0.23
    } else {
        1. - 2. * (phase - 0.23) / 0.77
    };
    let spread = h
        * factor
        * if matches!(palette, Palette::WindZephyr | Palette::WindSirocco) {
            1.20
        } else {
            1.0
        };
    // Offset only across the trajectory: long sharp sweeps, never small closed rings.
    let spread = spread * if strand == 0 { 0.48 } else { 1.0 };
    let offset = normal * (spread * tri);

    (pt + offset, phase * std::f32::consts::TAU)
}
fn strip(mesh: &mut Mesh, points: &[(Vec2, Color32)], height: f32, palette: Palette) {
    let (inner, outer) = match palette {
        Palette::NeonTube | Palette::NeonArc => (0.005, 0.022),
        Palette::WindZephyr | Palette::WindSirocco => (0.0035, 0.019),
        _ => (0.0034, 0.020),
    };
    let inner = (height * inner).max(0.15);
    let outer = (height * outer).max(0.62);
    let base = mesh.vertices.len() as u32;
    for (i, (pt, c)) in points.iter().enumerate() {
        let t =
            (points[(i + 1).min(points.len() - 1)].0 - points[i.saturating_sub(1)].0).normalized();
        let normal = p(-t.y, t.x);
        for (off, col) in [
            (-outer, Color32::TRANSPARENT),
            (-inner, *c),
            (inner, *c),
            (outer, Color32::TRANSPARENT),
        ] {
            let x = *pt + normal * off;
            mesh.vertices.push(Vertex {
                pos: Pos2::new(x.x, x.y),
                uv: WHITE_UV,
                color: col,
            });
        }
        if i > 0 {
            let a = base + (i as u32 - 1) * 4;
            let b = a + 4;
            for j in 0..3 {
                mesh.indices.extend_from_slice(&[
                    a + j,
                    b + j,
                    a + j + 1,
                    a + j + 1,
                    b + j,
                    b + j + 1,
                ]);
            }
        }
    }
}
#[derive(Default)]
struct Label {
    full: Mesh,
    chunks: Vec<(f32, Mesh)>,
    head: Vec<(f32, Pos2)>,
}
impl Label {
    fn new(
        text: &[u8],
        center: Pos2,
        width_px: f32,
        h: f32,
        palette: Palette,
        reveal: bool,
    ) -> Self {
        let units = text.iter().map(|&ch| width(ch)).sum::<f32>() + 0.17 * (text.len() - 1) as f32;
        let factor = width_px / units;
        let mut x = center.x - width_px / 2.;
        let y = center.y - h / 2.;
        // Bound native sampling by logical screen height. All mathematical
        // corners are sampled naturally at a compact point spacing.
        let step = (h / 18.).max(0.9);
        let mut ordered = Vec::new();
        let mut total = 0.;
        for &ch in text {
            let w = width(ch);
            for mut path in paths(ch) {
                for pt in &mut path {
                    pt.x = pt.x * w * factor + x;
                    pt.y = pt.y * h + y;
                }
                let (pts, len) = resample(&path, step);
                if len > 0.0 {
                    total += len;
                    ordered.push((pts, len));
                }
            }
            x += (w + 0.17) * factor;
        }
        let mut result = Self::default();
        let mut cursor = 0.;
        for (k, (pts, len)) in ordered.into_iter().enumerate() {
            let n = pts.len();
            let mut strands: [Vec<(Vec2, Color32)>; 3] =
                std::array::from_fn(|_| Vec::with_capacity(n));
            // q retains original 720-point scene units as viewport scales.
            let physical_scale = h / 45.36;
            for i in 0..n {
                let q = len * i as f32 / (n - 1) as f32;
                let u = (cursor + q) / total;
                let tangent = (pts[(i + 1).min(n - 1)] - pts[i.saturating_sub(1)]).normalized();
                for (j, strand) in strands.iter_mut().enumerate() {
                    let (pos, phase) = orbit_point(
                        pts[i],
                        tangent,
                        q / physical_scale.max(0.1),
                        h,
                        k,
                        j,
                        palette,
                    );
                    strand.push((
                        pos,
                        color(palette, (cursor + q) / 320. + x * 0.0014, phase, j),
                    ));
                }
                result
                    .head
                    .push((u, Pos2::new(strands[0][i].0.x, strands[0][i].0.y)));
            }
            for strand in &strands {
                strip(&mut result.full, strand, h, palette);
            }
            if reveal {
                let mut start = 0;
                while start < n - 1 {
                    let end = (start + CHUNK).min(n - 1);
                    let mut m = Mesh::default();
                    for strand in &strands {
                        strip(&mut m, &strand[start..=end], h, palette);
                    }
                    let threshold = (cursor + len * end as f32 / (n - 1) as f32) / total;
                    result.chunks.push((threshold, m));
                    start = end;
                }
            }
            cursor += len;
        }
        result
    }
    fn draw(
        &mut self,
        painter: &egui::Painter,
        progress: f32,
        age: f32,
        animate: bool,
        palette: Palette,
        h: f32,
    ) {
        if progress >= 1. {
            self.chunks.clear();
            painter.add(Shape::mesh(self.full.clone()));
        } else {
            for (threshold, mesh) in &self.chunks {
                if *threshold <= progress {
                    painter.add(Shape::mesh(mesh.clone()));
                } else {
                    break;
                }
            }
        }
        if animate {
            self.trace(painter, progress, age, palette, h);
        }
    }
    fn trace(&self, painter: &egui::Painter, progress: f32, age: f32, palette: Palette, h: f32) {
        // A single actual trajectory head with a short colored moving trail;
        // sampling the cached path, never generating a new glyph each frame.
        if !self.head.is_empty() {
            let u = if progress < 1. {
                progress
            } else {
                (age * 0.24).rem_euclid(1.)
            };
            let idx = self
                .head
                .partition_point(|(q, _)| *q <= u)
                .saturating_sub(1)
                .min(self.head.len() - 1);
            {
                for j in (0..=4).rev() {
                    let at = idx.saturating_sub(j);
                    let (q, pos) = self.head[at];
                    let c = color(palette, q, age + j as f32, 0);
                    let fade = (5 - j) as f32 / 5.;
                    painter.circle_filled(
                        pos,
                        (h * 0.018 * fade).max(0.35),
                        c.gamma_multiply(fade * 0.65),
                    );
                }
            }
            let pos = self.head[idx].1;
            painter.circle_filled(pos, (h * 0.022).max(0.60), Color32::from_rgb(255, 244, 185));
        }
    }
}
#[derive(Default)]
pub(super) struct Artwork {
    key: Option<(Rect, Palette)>,
    clock: [Option<(u8, Label)>; 8],
    clock_mesh: Mesh,
    greeting: Option<Label>,
}
impl Artwork {
    pub fn paint(
        &mut self,
        ctx: &egui::Context,
        palette: Palette,
        digits: Option<(u8, u8, u8)>,
        clock_motion: f32,
        greeting_age: Option<f32>,
    ) {
        let rect = ctx.screen_rect();
        let key = (rect, palette);
        if self.key != Some(key) {
            *self = Self {
                key: Some(key),
                ..Self::default()
            };
        }
        let h = rect.height();
        let w = rect.width();
        let clock_h = (h * 0.063).min(w * 0.13);
        let greeting_h = (h * 0.054).min(w * 0.09);
        let painter = ctx.layer_painter(egui::LayerId::background());
        if let Some((a, b, c)) = digits {
            let text = [
                b'0' + a / 10,
                b'0' + a % 10,
                b':',
                b'0' + b / 10,
                b'0' + b % 10,
                b':',
                b'0' + c / 10,
                b'0' + c % 10,
            ];
            let clock_width = (w * 0.33).min(h * 0.42);
            let units = text.iter().map(|&ch| width(ch)).sum::<f32>() + 0.17 * 7.;
            let factor = clock_width / units;
            let mut x = rect.center().x - clock_width / 2.;
            let head_cell = ((clock_motion * 1.1).rem_euclid(8.)) as usize;
            let mut dirty = false;
            for (i, &ch) in text.iter().enumerate() {
                let span = width(ch) * factor;
                if self.clock[i].as_ref().is_none_or(|(old, _)| *old != ch) {
                    // Only changed digits are resampled. The six other digit/colon
                    // cell paths are retained in the persistent Tree clock.
                    let label = Label::new(
                        &[ch],
                        Pos2::new(x + span / 2., rect.top() + h * 0.87),
                        span,
                        clock_h,
                        palette,
                        false,
                    );
                    self.clock[i] = Some((ch, label));
                    dirty = true;
                }
                x += span + 0.17 * factor;
            }
            if dirty {
                self.clock_mesh.clear();
                for (_, label) in self.clock.iter().flatten() {
                    self.clock_mesh.append_ref(&label.full);
                }
            }
            painter.add(Shape::mesh(self.clock_mesh.clone()));
            if let Some((_, label)) = self.clock[head_cell].as_ref() {
                label.trace(&painter, 1., clock_motion, palette, clock_h);
            }
        } else if self.clock.iter().any(Option::is_some) {
            self.clock = Default::default();
            self.clock_mesh = Mesh::default();
        }
        if let Some(age) = greeting_age {
            if age < 2.1 && self.greeting.as_ref().is_some_and(|g| g.chunks.is_empty()) {
                self.greeting = None;
            }
            let greeting = self.greeting.get_or_insert_with(|| {
                Label::new(
                    b"HAPPY NEW YEAR",
                    Pos2::new(rect.center().x, rect.top() + h * 0.082),
                    (w * 0.45).min(h * 0.66),
                    greeting_h,
                    palette,
                    true,
                )
            });
            greeting.draw(
                &painter,
                (age / 2.1).clamp(0., 1.),
                age,
                true,
                palette,
                greeting_h,
            );
        } else {
            self.greeting = None;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn orbital_glyphs_are_finite_bounded_and_progressive() {
        let label = Label::new(
            b"HAPPY NEW YEAR",
            Pos2::new(640., 60.),
            475.2,
            38.88,
            Palette::Garland,
            true,
        );
        assert!(!label.full.vertices.is_empty());
        assert!(label.full.vertices.len() < 40_000);
        assert!(label.full.is_valid());
        assert!(label.full.vertices.iter().all(|v| v.pos.is_finite()));
        assert!(label.chunks.windows(2).all(|p| p[0].0 <= p[1].0));
        assert!((label.chunks.last().unwrap().0 - 1.).abs() < 1e-5);
        assert!(label.head.windows(2).all(|p| p[0].0 <= p[1].0));
        for material in [Palette::Garland, Palette::NeonTube, Palette::WindZephyr] {
            let label = Label::new(
                b"23:59:58",
                Pos2::new(160., 200.),
                100.,
                15.,
                material,
                false,
            );
            assert!(label.full.is_valid() && !label.full.vertices.is_empty());
            assert!(label.chunks.is_empty());
        }
    }
}
