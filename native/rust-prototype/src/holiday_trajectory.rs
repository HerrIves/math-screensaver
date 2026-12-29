//! Approved D: four narrow, slightly separated parametric orbits around an
//! authored mathematical outline. No glyph atlas, image, installed font, or
//! decorative overlay texture. All sampled vertices exist only during an event.
use crate::gpu::Palette;
use egui::{
    epaint::{Mesh, Vertex, WHITE_UV},
    Color32, Pos2, Rect, Shape, Vec2,
};

const CHUNK: usize = 8;
const GARLAND: [[f32; 3]; 7] = [
    [5., 229., 255.],
    [10., 115., 255.],
    [133., 0., 234.],
    [255., 8., 83.],
    [255., 200., 0.],
    [157., 255., 1.],
    [0., 235., 77.],
];
fn p(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}
fn line(points: &[(f32, f32)]) -> Vec<Vec2> {
    points.iter().map(|&(x, y)| p(x, y)).collect()
}
fn cubic(points: &mut Vec<Vec2>, a: (f32, f32), b: (f32, f32), c: (f32, f32)) {
    let start = *points.last().unwrap();
    for i in 1..=24 {
        let t = i as f32 / 24.;
        let u = 1. - t;
        points.push(
            start * u * u * u
                + p(a.0, a.1) * 3. * u * u * t
                + p(b.0, b.1) * 3. * u * t * t
                + p(c.0, c.1) * t * t * t,
        );
    }
}
fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32, start: f32) -> Vec<Vec2> {
    (0..=96)
        .map(|i| {
            let q = start + std::f32::consts::TAU * i as f32 / 96.;
            p(cx + rx * q.cos(), cy + ry * q.sin())
        })
        .collect()
}
fn paths(ch: u8) -> Vec<Vec<Vec2>> {
    match ch {
        b'0' => vec![ellipse(0.5, 0.5, 0.39, 0.47, -std::f32::consts::FRAC_PI_2)],
        b'1' => vec![
            line(&[(0.22, 0.25), (0.5, 0.03), (0.5, 0.97)]),
            line(&[(0.2, 0.97), (0.8, 0.97)]),
        ],
        b'2' => {
            let mut v = vec![p(0.10, 0.22)];
            cubic(&mut v, (0.14, -0.02), (0.84, -0.05), (0.87, 0.23));
            cubic(&mut v, (0.93, 0.47), (0.45, 0.57), (0.12, 0.97));
            v.push(p(0.9, 0.97));
            vec![v]
        }
        b'3' => {
            let mut v = vec![p(0.13, 0.14)];
            cubic(&mut v, (0.32, -0.04), (0.89, -0.04), (0.89, 0.23));
            cubic(&mut v, (0.89, 0.36), (0.63, 0.45), (0.48, 0.46));
            cubic(&mut v, (0.76, 0.44), (0.93, 0.57), (0.90, 0.76));
            cubic(&mut v, (0.85, 1.05), (0.32, 1.05), (0.13, 0.86));
            vec![v]
        }
        b'4' => vec![
            line(&[(0.68, 0.04), (0.10, 0.66), (0.91, 0.66)]),
            line(&[(0.68, 0.04), (0.68, 0.98)]),
        ],
        b'5' => {
            let mut v = line(&[(0.89, 0.04), (0.19, 0.04), (0.15, 0.43)]);
            cubic(&mut v, (0.35, 0.34), (0.86, 0.34), (0.89, 0.64));
            cubic(&mut v, (0.94, 0.93), (0.58, 1.05), (0.28, 0.97));
            cubic(&mut v, (0.14, 0.93), (0.10, 0.85), (0.10, 0.84));
            vec![v]
        }
        b'6' => {
            let mut v = vec![p(0.82, 0.12)];
            cubic(&mut v, (0.25, -0.11), (0.07, 0.45), (0.11, 0.73));
            cubic(&mut v, (0.16, 1.07), (0.88, 1.07), (0.90, 0.72));
            cubic(&mut v, (0.91, 0.42), (0.35, 0.37), (0.11, 0.71));
            vec![v]
        }
        b'7' => vec![line(&[(0.10, 0.05), (0.91, 0.05), (0.38, 0.97)])],
        b'8' => {
            let mut v = vec![p(0.50, 0.47)];
            cubic(&mut v, (0.01, 0.26), (0.08, 0.03), (0.50, 0.03));
            cubic(&mut v, (0.93, 0.03), (0.99, 0.33), (0.50, 0.47));
            cubic(&mut v, (0.06, 0.64), (0.04, 0.97), (0.50, 0.97));
            cubic(&mut v, (0.95, 0.97), (0.96, 0.64), (0.50, 0.47));
            vec![v]
        }
        b'9' => {
            let mut v = vec![p(0.16, 0.90)];
            cubic(&mut v, (0.72, 1.12), (0.93, 0.55), (0.88, 0.25));
            cubic(&mut v, (0.83, -0.06), (0.12, -0.06), (0.10, 0.25));
            cubic(&mut v, (0.08, 0.55), (0.67, 0.57), (0.88, 0.27));
            vec![v]
        }
        b':' => vec![
            ellipse(0.5, 0.31, 0.12, 0.10, 0.),
            ellipse(0.5, 0.72, 0.12, 0.10, 0.),
        ],
        b'H' => vec![
            line(&[(0.12, 0.03), (0.12, 0.98)]),
            line(&[(0.88, 0.03), (0.88, 0.98)]),
            line(&[(0.12, 0.50), (0.88, 0.50)]),
        ],
        b'A' => vec![
            line(&[(0.05, 0.98), (0.50, 0.03), (0.95, 0.98)]),
            line(&[(0.24, 0.60), (0.76, 0.60)]),
        ],
        b'P' | b'R' => {
            let mut v = line(&[(0.14, 0.98), (0.14, 0.03), (0.56, 0.03)]);
            cubic(&mut v, (0.96, 0.03), (0.98, 0.46), (0.56, 0.47));
            v.push(p(0.14, 0.47));
            let mut out = vec![v];
            if ch == b'R' {
                out.push(line(&[(0.50, 0.47), (0.94, 0.98)]));
            }
            out
        }
        b'Y' => vec![
            line(&[(0.04, 0.03), (0.50, 0.54), (0.96, 0.03)]),
            line(&[(0.50, 0.54), (0.50, 0.98)]),
        ],
        b'N' => vec![line(&[
            (0.12, 0.98),
            (0.12, 0.03),
            (0.88, 0.98),
            (0.88, 0.03),
        ])],
        b'E' => vec![
            line(&[(0.91, 0.03), (0.13, 0.03), (0.13, 0.98), (0.91, 0.98)]),
            line(&[(0.13, 0.48), (0.75, 0.48)]),
        ],
        b'W' => vec![line(&[
            (0.02, 0.03),
            (0.25, 0.98),
            (0.50, 0.43),
            (0.75, 0.98),
            (0.98, 0.03),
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
    let mut arc = vec![0.];
    for pair in points.windows(2) {
        arc.push(arc.last().unwrap() + (pair[1] - pair[0]).length());
    }
    let total = *arc.last().unwrap();
    let n = (total / step).ceil().max(2.) as usize;
    let mut i = 0;
    let mut result = Vec::with_capacity(n + 1);
    for j in 0..=n {
        let d = total * j as f32 / n as f32;
        while i + 2 < arc.len() && arc[i + 1] < d {
            i += 1;
        }
        let f = ((d - arc[i]) / (arc[i + 1] - arc[i]).max(1e-6)).clamp(0., 1.);
        result.push(points[i] + (points[i + 1] - points[i]) * f);
    }
    (result, total)
}
fn blend(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
fn color(palette: Palette, u: f32, phase: f32, strand: usize) -> Color32 {
    let hue = (3.2 * u + strand as f32 * 0.137 - 0.21 * 2.4).rem_euclid(1.) * 7.;
    let i = hue as usize;
    let base = palette.color().to_array();
    let theme = [base[0] as f32, base[1] as f32, base[2] as f32];
    let wave = 0.42 + 0.47 * (0.5 + 0.5 * phase.sin());
    let c = match palette {
        Palette::Garland => blend(GARLAND[i % 7], GARLAND[(i + 1) % 7], hue.fract()),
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
        (wave * 1.35).min(1.0)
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
    let phase =
        0.13 * q + 1.15 * 2.4 + k as f32 * 0.65 + std::f32::consts::TAU * strand as f32 / 4.;
    let spread = if matches!(palette, Palette::WindZephyr | Palette::WindSirocco) {
        0.12
    } else {
        0.091
    };
    let radius = h * spread * (0.54 + 0.46 * (q * 0.085 + 2.4 * 0.9).cos().powi(2));
    (
        pt + normal * (radius * phase.cos()) + tangent * (radius * 0.82 * phase.sin()),
        phase,
    )
}
fn strip(mesh: &mut Mesh, points: &[(Vec2, Color32)], height: f32, palette: Palette) {
    let (inner, outer) = match palette {
        Palette::NeonTube | Palette::NeonArc => (0.010, 0.049),
        Palette::WindZephyr | Palette::WindSirocco => (0.006, 0.035),
        _ => (0.008, 0.040),
    };
    let inner = (height * inner).max(0.28);
    let outer = (height * outer).max(0.8);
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
        let step = (h / 26.).max(0.75);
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
            let mut strands: [Vec<(Vec2, Color32)>; 4] =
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
                    strand.push((pos, color(palette, u, phase, j)));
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
                        (h * 0.024 * fade).max(0.45),
                        c.gamma_multiply(fade * 0.65),
                    );
                }
            }
            let pos = self.head[idx].1;
            painter.circle_filled(pos, (h * 0.027).max(0.75), Color32::from_rgb(255, 244, 185));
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
        digits: (u8, u8, u8),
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
        let (a, b, c) = digits;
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
                let mut label = Label::new(
                    &[ch],
                    Pos2::new(x + span / 2., rect.top() + h * 0.87),
                    span,
                    clock_h,
                    palette,
                    false,
                );
                // Advance hue phase across fixed cells, without ever altering
                // the geometry or the meaning of the digits.
                if palette == Palette::Garland {
                    for v in &mut label.full.vertices {
                        if v.color.a() > 0 {
                            let [r, g, b, _] = v.color.to_array();
                            v.color = match i % 3 {
                                1 => Color32::from_rgb(g, b, r),
                                2 => Color32::from_rgb(b, r, g),
                                _ => v.color,
                            };
                        }
                    }
                }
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
