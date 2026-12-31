//! Bounded, procedural ink for the optional station scene. All geometry is
//! built only when the caller presents the armed clock or the one-shot scene.
//! The existing projected graph is the platform; this module never draws one.
use egui::{
    epaint::{Mesh, Vertex, WHITE_UV},
    Align2, Color32, FontId, LayerId, Pos2, Rect, Shape, Vec2,
};

use crate::train_clock::LENGTH;
const CAR: f32 = 172.0;
const GAP: f32 = 5.0;
const TRAIN_LENGTH: f32 = 3.0 * CAR + 2.0 * GAP;

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

struct Ink {
    mesh: Mesh,
    scale: f32,
    phase: f32,
    alpha: f32,
}
impl Ink {
    fn new(scale: f32, phase: f32) -> Self {
        Self {
            mesh: Mesh::default(),
            scale,
            phase,
            alpha: 1.0,
        }
    }

    fn yellow(&self, intensity: f32, alpha: f32) -> Color32 {
        Color32::from_rgba_unmultiplied(
            255,
            (190.0 + 49.0 * intensity) as u8,
            (9.0 + 109.0 * intensity) as u8,
            (255.0 * (alpha * self.alpha).clamp(0.0, 1.0)) as u8,
        )
    }

    // Three narrow, irregular mathematical strands over one continuous path.
    // The core remains crisp; the other two traces are deliberately fainter.
    // Everything shares a single egui mesh with the built-in white texture.
    fn path(&mut self, origin: Pos2, points: &[(f32, f32)], weight: f32, spread: f32) {
        for strand in 0..3 {
            let strand = strand as f32;
            let mut along = 0.0;
            let opacity = if strand == 0.0 { 0.92 } else { 0.38 };
            let width = self.scale * weight * if strand == 0.0 { 0.46 } else { 0.28 };
            let width = width.max(0.22);
            let edge = (width + 0.65).max(0.85);
            let color = self.yellow(if strand == 0.0 { 0.92 } else { 0.36 }, opacity);
            let mut previous: Option<u32> = None;
            for (j, pair) in points.windows(2).enumerate() {
                let a = Vec2::new(pair[0].0, pair[0].1);
                let b = Vec2::new(pair[1].0, pair[1].1);
                let length = (b - a).length();
                if length < 0.001 {
                    continue;
                }
                let tangent = (b - a) / length;
                let perpendicular = Vec2::new(-tangent.y, tangent.x);
                let count = (length / 5.0).ceil().clamp(1.0, 80.0) as usize;
                for i in 0..=count {
                    // Duplicated corner sections give a continuous strip with
                    // a short bevel instead of an unbounded miter.
                    let t = i as f32 / count as f32;
                    let q = along + length * t;
                    let wave = if strand == 0.0 {
                        0.20 * (q * 0.14 + self.phase * 0.9).sin()
                    } else {
                        0.69 * (q * 0.125 + strand * 2.1 + self.phase * 1.3).sin()
                            + 0.31 * (q * 0.291 + strand * 4.3 + j as f32 * 0.15).sin()
                            + (strand - 1.5) * 0.62
                    };
                    let pos =
                        origin + (a + (b - a) * t + perpendicular * (spread * wave)) * self.scale;
                    let current = self.mesh.vertices.len() as u32;
                    for (offset, col) in [
                        (-edge, Color32::TRANSPARENT),
                        (-width, color),
                        (width, color),
                        (edge, Color32::TRANSPARENT),
                    ] {
                        self.mesh.vertices.push(Vertex {
                            pos: pos + perpendicular * offset,
                            uv: WHITE_UV,
                            color: col,
                        });
                    }
                    if let Some(last) = previous {
                        for k in 0..3 {
                            self.mesh.indices.extend_from_slice(&[
                                last + k,
                                current + k,
                                last + k + 1,
                                last + k + 1,
                                current + k,
                                current + k + 1,
                            ]);
                        }
                    }
                    previous = Some(current);
                }
                along += length;
            }
        }
    }

    fn ellipse(&mut self, center: Pos2, rx: f32, ry: f32, angle: f32, weight: f32, spread: f32) {
        let (sin, cos) = angle.sin_cos();
        let points: [(f32, f32); 29] = std::array::from_fn(|i| {
            let t = std::f32::consts::TAU * i as f32 / 28.0;
            let x = rx * t.cos();
            let y = ry * t.sin();
            (x * cos - y * sin, x * sin + y * cos)
        });
        self.path(center, &points, weight, spread);
    }

    fn at(&self, origin: Pos2, x: f32, y: f32) -> Pos2 {
        origin + Vec2::new(x, y) * self.scale
    }

    fn window(&mut self, origin: Pos2, x: f32, y: f32, w: f32, h: f32) {
        let r = 2.5;
        self.path(
            origin,
            &[
                (x + r, y),
                (x + w - r, y),
                (x + w, y + r),
                (x + w, y + h - r),
                (x + w - r, y + h),
                (x + r, y + h),
                (x, y + h - r),
                (x, y + r),
                (x + r, y),
            ],
            0.72,
            0.47,
        );
    }
}

fn clock(ink: &mut Ink, foot: Pos2, time: (u8, u8, u8)) {
    let center = ink.at(foot, 0.0, -68.0);
    ink.path(foot, &[(0.0, -1.0), (0.0, -50.0)], 1.15, 0.72);
    ink.ellipse(center, 18.5, 18.5, 0.0, 1.08, 0.68);
    for hour in 0..12 {
        let a = std::f32::consts::TAU * hour as f32 / 12.0;
        let (s, c) = a.sin_cos();
        let r = if hour % 3 == 0 { 13.8 } else { 15.4 };
        ink.path(
            center,
            &[(s * r, -c * r), (s * 16.4, -c * 16.4)],
            0.54,
            0.04,
        );
    }
    let hour = f32::from(time.0 % 12) + f32::from(time.1) / 60.0;
    let minute = f32::from(time.1) + f32::from(time.2) / 60.0;
    for (angle, length, weight) in [
        (hour * std::f32::consts::TAU / 12.0, 10.1, 1.08),
        (minute * std::f32::consts::TAU / 60.0, 14.0, 0.88),
        (f32::from(time.2) * std::f32::consts::TAU / 60.0, 16.0, 0.38),
    ] {
        let (s, c) = angle.sin_cos();
        ink.path(
            center,
            &[(0.0, 0.0), (s * length, -c * length)],
            weight,
            0.08,
        );
    }
    ink.ellipse(center, 1.25, 1.25, 0.0, 0.62, 0.08);
}

fn stickman(ink: &mut Ink, foot: Pos2, age: f32) {
    // Smooth anticipatory gestures: shrug, search the empty platform,
    // wave a hand in resignation, then step towards the opening door.
    let turn = if (3.0..6.0).contains(&age) {
        ((age - 3.0) * 4.0).sin() * 5.0
    } else {
        0.0
    };
    let bend = if age < 3.0 {
        -2.0 * (age * 3.2).sin()
    } else if age < 6.0 {
        turn * 0.5
    } else {
        1.5 * (age * 2.7).sin()
    };
    let walk = if age >= 12.0 {
        ((age - 12.0) * 8.0).sin() * 4.0
    } else {
        0.0
    };
    let torso = ink.at(foot, bend, -33.0);
    let head = ink.at(foot, bend + turn, -63.0 + 1.2 * (age * 2.7).sin());
    ink.path(
        torso,
        &[
            (-2.0, -19.0),
            (-8.0, -16.0),
            (-10.0, -6.0),
            (-9.0, 9.0),
            (-5.0, 13.0),
            (6.0, 12.0),
            (10.0, 6.0),
            (9.0, -7.0),
            (5.0, -17.0),
            (-2.0, -19.0),
        ],
        0.95,
        0.86,
    );
    ink.ellipse(head, 12.0, 8.1, 0.36 + turn * 0.04, 1.0, 0.85);
    ink.path(head, &[(-9.0, 5.5), (-1.0, 7.6), (11.0, 6.3)], 0.74, 0.46);
    ink.path(
        foot,
        &[
            (bend - 4.0, -20.0),
            (-8.0 + walk, -10.0),
            (-13.0 + walk, -1.0),
        ],
        0.92,
        0.70,
    );
    ink.path(
        foot,
        &[(bend + 4.0, -20.0), (8.0 - walk, -9.0), (14.0 - walk, -1.0)],
        0.92,
        0.70,
    );

    let shoulder_l = (-7.0, -13.0);
    let shoulder_r = (7.0, -13.0);
    let wave = 2.6 * (age * 4.4).sin();
    match age {
        t if t < 3.0 => {
            ink.path(
                torso,
                &[shoulder_l, (-20.0, -20.0), (-31.0, -31.0 + wave)],
                0.86,
                0.70,
            );
            ink.path(
                torso,
                &[shoulder_r, (20.0, -19.0), (31.0, -29.0 - wave)],
                0.86,
                0.70,
            );
        }
        t if t < 6.0 => {
            ink.path(
                torso,
                &[shoulder_l, (-18.0, -12.0), (-24.0, -19.0 + turn)],
                0.86,
                0.70,
            );
            ink.path(
                torso,
                &[shoulder_r, (18.0, -12.0), (24.0, -18.0 - turn)],
                0.86,
                0.70,
            );
        }
        t if t < 9.0 => {
            ink.path(
                torso,
                &[shoulder_l, (-12.0, 0.0), (-11.0, 11.0)],
                0.86,
                0.70,
            );
            ink.path(
                torso,
                &[shoulder_r, (19.0, -20.0), (27.0, -32.0 + wave)],
                0.86,
                0.70,
            );
        }
        _ => {
            ink.path(
                torso,
                &[shoulder_l, (-12.0, 0.0), (-11.0, 11.0)],
                0.86,
                0.70,
            );
            ink.path(torso, &[shoulder_r, (13.0, -1.0), (13.0, 10.0)], 0.86, 0.70);
        }
    }
}

fn car(ink: &mut Ink, origin: Pos2, front: bool, rear: bool, open: f32) {
    // Side elevation of a modern Munich-area electric multiple unit:
    // rounded vertical cab, windscreen, double doors, continuous window belt,
    // short connected cars. No logos or copied bitmap assets.
    let left = if front { 5.0 } else { 1.5 };
    let top_left = if front { 20.0 } else { 7.5 };
    let right = if rear { CAR - 5.0 } else { CAR - 1.5 };
    let top_right = if rear { CAR - 20.0 } else { CAR - 7.5 };
    ink.path(
        origin,
        &[
            (left, -13.0),
            (left, -39.0),
            (top_left - 7.0, -65.0),
            (top_left, -73.0),
            (top_left + 12.0, -75.0),
            (top_right - 12.0, -75.0),
            (top_right, -73.0),
            (top_right + 7.0, -65.0),
            (right, -39.0),
            (right, -13.0),
            (right - 6.0, -6.0),
            (left + 6.0, -6.0),
            (left, -13.0),
        ],
        1.18,
        1.18,
    );
    ink.path(
        origin,
        &[(left + 2.0, -12.0), (right - 2.0, -12.0)],
        0.72,
        0.62,
    );
    ink.path(
        origin,
        &[(left + 3.0, -32.0), (right - 3.0, -32.0)],
        0.58,
        0.65,
    );
    if !front {
        ink.path(
            origin,
            &[(top_left + 10.0, -70.0), (top_right - 10.0, -70.0)],
            0.60,
            0.77,
        );
    }

    if front {
        ink.path(
            origin,
            &[
                (10.0, -39.0),
                (18.0, -61.0),
                (37.0, -61.0),
                (37.0, -42.0),
                (10.0, -39.0),
            ],
            0.82,
            0.55,
        );
        ink.path(origin, &[(7.0, -20.0), (15.0, -20.0)], 1.12, 0.12);
        ink.path(origin, &[(4.0, -10.0), (-3.0, -10.0)], 0.7, 0.1);
    }
    if rear {
        ink.path(
            origin,
            &[
                (CAR - 10.0, -39.0),
                (CAR - 18.0, -61.0),
                (CAR - 37.0, -61.0),
                (CAR - 37.0, -42.0),
                (CAR - 10.0, -39.0),
            ],
            0.82,
            0.55,
        );
        ink.path(
            origin,
            &[(CAR - 7.0, -20.0), (CAR - 15.0, -20.0)],
            1.12,
            0.12,
        );
    }

    for x in if front {
        [43.0, 112.0]
    } else if rear {
        [36.0, 105.0]
    } else {
        [36.0, 108.0]
    } {
        ink.path(
            origin,
            &[(x, -14.0), (x, -61.5), (x + 25.0, -61.5), (x + 25.0, -14.0)],
            0.72,
            0.54,
        );
        let shift = if front && x == 43.0 { open * 8.0 } else { 0.0 };
        ink.path(
            origin,
            &[(x + 12.5 - shift, -15.0), (x + 12.5 - shift, -61.0)],
            0.62,
            0.35,
        );
        if shift > 0.1 {
            ink.path(
                origin,
                &[(x + 12.5 + shift, -15.0), (x + 12.5 + shift, -61.0)],
                0.62,
                0.35,
            );
        }
        for dx in [3.0, 15.0] {
            ink.window(origin, x + dx, -56.0, 7.0, 17.0);
        }
    }
    for (x, w) in if front {
        [(76.0, 28.0), (145.0, 18.0), (0.0, 0.0)]
    } else if rear {
        [(12.0, 18.0), (69.0, 29.0), (0.0, 0.0)]
    } else {
        [(12.0, 18.0), (68.0, 29.0), (141.0, 20.0)]
    } {
        if w > 0.0 {
            ink.window(origin, x, -60.0, w, 23.0);
        }
    }
    for x in [29.0, CAR - 29.0] {
        ink.ellipse(ink.at(origin, x, -4.4), 5.0, 3.8, 0.0, 0.83, 0.38);
    }
}

// At activation the real clock stands alone. The visitor appears, speaks
// in three separate beats, then boards at the end of the eased arrival.
fn actor_alpha(age: f32) -> f32 {
    smooth((age - 3.0) / 2.0) * (1.0 - smooth((age - 34.2) / 1.4))
}

fn caption_span(age: f32) -> Option<(&'static str, f32, f32)> {
    if (5.0..12.0).contains(&age) {
        Some(("Damn it. This stupid train is late again.", 5.0, 12.0))
    } else if (13.0..19.0).contains(&age) {
        Some(("And of course, not a single bench.", 13.0, 19.0))
    } else if (20.0..26.0).contains(&age) {
        Some(("Time to move to Malaysia.", 20.0, 26.0))
    } else {
        None
    }
}

// Reuse the approved original gesture curves, retimed to longer beats.
fn actor_pose(age: f32) -> f32 {
    if (5.0..12.0).contains(&age) {
        (age - 5.0) * 3.0 / 7.0
    } else if (13.0..19.0).contains(&age) {
        3.0 + (age - 13.0) * 0.5
    } else if (20.0..26.0).contains(&age) {
        6.0 + (age - 20.0) * 0.5
    } else if age >= 33.0 {
        12.0 + (age - 33.0) * 2.0 / 3.0
    } else {
        9.0 + (age - 27.0).clamp(0.0, 6.0) * 0.5
    }
}

fn train_x(screen: Rect, scale: f32, stop: f32, age: f32) -> f32 {
    if age < 33.0 {
        mix(screen.right() + 8.0, stop, smooth((age - 27.0) / 6.0))
    } else if age < 36.0 {
        stop
    } else {
        mix(
            stop,
            screen.left() - TRAIN_LENGTH * scale - 12.0,
            smooth((age - 36.0) / 6.0),
        )
    }
}

#[derive(Clone, Copy, PartialEq)]
struct ClockKey {
    foot: Pos2,
    scale: f32,
    time: (u8, u8, u8),
}

/// The waiting clock is sampled once when its hands or screen anchor change.
/// No trajectory generation in the render loop on intervening frames.
#[derive(Default)]
pub struct Artwork {
    clock: Option<(ClockKey, Mesh)>,
}
impl Artwork {
    fn clock_mesh(&mut self, foot: Pos2, scale: f32, time: (u8, u8, u8)) -> &Mesh {
        let key = ClockKey { foot, scale, time };
        if self.clock.as_ref().is_none_or(|(old, _)| *old != key) {
            let mut ink = Ink::new(scale, 0.0);
            clock(&mut ink, foot, time);
            self.clock = Some((key, ink.mesh));
        }
        &self.clock.as_ref().unwrap().1
    }

    /// Draw the armed live clock, and optionally the bounded 42-second scene.
    /// Y is the actual graph line, not a separately drawn platform. The observer
    /// supplies its projected endpoints; limit the artwork to the visible span
    /// in case a user has zoomed the graph beyond the display.
    pub fn paint(
        &mut self,
        ctx: &egui::Context,
        platform: Rect,
        time: (u8, u8, u8),
        age: Option<f32>,
    ) {
        if age.is_some_and(|t| !(0.0..LENGTH).contains(&t)) {
            self.clock = None;
            return;
        }
        let screen = ctx.screen_rect();
        let left = platform.left().max(screen.left() + 16.0);
        let right = platform.right().min(screen.right() - 16.0);
        let y = platform.center().y;
        if !y.is_finite()
            || !(screen.top() + 60.0..screen.bottom()).contains(&y)
            || right - left < 80.0
        {
            self.clock = None;
            return;
        }
        let width = right - left;
        let scale = (width / 500.0)
            .min(screen.height() / 640.0)
            .min((y - screen.top()) / 185.0);
        if scale < 0.16 || !scale.is_finite() {
            self.clock = None;
            return;
        }
        let painter = ctx.layer_painter(LayerId::background());
        let clock_mesh = self.clock_mesh(Pos2::new(left + width * 0.09, y), scale, time);
        // egui 0.27 Shape owns Mesh by value; use its established cached-mesh
        // clone path, not Arc (which is unsupported in this locked version).
        painter.add(Shape::mesh(clock_mesh.clone()));
        let Some(t) = age else {
            return;
        };
        if t < 3.0 {
            return;
        }
        let mut ink = Ink::new(scale, t);
        let mut caption = None;
        let mut route = None;

        {
            let man = left + width * 0.47;
            let stop = man - 72.0 * scale;
            let alpha = actor_alpha(t);
            if alpha > 0.0 {
                let boarding = smooth((t - 33.0) / 2.6);
                ink.alpha = alpha;
                stickman(
                    &mut ink,
                    Pos2::new(man - 16.5 * scale * boarding, y),
                    actor_pose(t),
                );
                ink.alpha = 1.0;
            }
            if let Some((line, start, end)) = caption_span(t) {
                let visibility =
                    smooth((t - start) / 0.35) * (1.0 - smooth((t - end + 0.45) / 0.45));
                ink.alpha = visibility;
                let origin = Pos2::new(man + 12.0 * scale, y - 81.0 * scale);
                ink.path(
                    origin,
                    &[(0.0, 0.0), (8.0, -8.0), (14.0, -17.0), (18.0, -29.0)],
                    0.58,
                    0.36,
                );
                ink.alpha = 1.0;
                caption = Some((
                    Pos2::new(man + 18.0 * scale, y - 133.0 * scale),
                    line,
                    visibility,
                ));
            }
            if t >= 27.0 {
                let nose = train_x(screen, scale, stop, t);
                let open = smooth((t - 33.0) / 0.6) * (1.0 - smooth((t - 35.4) / 0.6));
                for i in 0..3 {
                    let x = nose + i as f32 * (CAR + GAP) * scale;
                    if x < screen.right() + 4.0 && x + CAR * scale > screen.left() - 4.0 {
                        car(&mut ink, Pos2::new(x, y - 1.0), i == 0, i == 2, open);
                    }
                }
                if nose + 80.0 * scale > screen.left() && nose + 80.0 * scale < screen.right() {
                    route = Some(Pos2::new(nose + 87.0 * scale, y - 66.5 * scale));
                }
            }
        }
        painter.add(Shape::mesh(ink.mesh));
        if let Some((pos, line, visibility)) = caption {
            let color = Color32::from_rgba_unmultiplied(255, 222, 47, (255.0 * visibility) as u8);
            let font = FontId::proportional((16.0 * scale).clamp(11.0, 29.0));
            let galley = painter.layout_no_wrap(line.to_owned(), font, color);
            let half = galley.size().x * 0.5;
            let x = pos.x.clamp(
                screen.left() + half + 4.0,
                (screen.right() - half - 4.0).max(screen.left() + half + 4.0),
            );
            painter.galley(
                Pos2::new(x - half, pos.y - galley.size().y * 0.5),
                galley,
                color,
            );
        }
        if let Some(pos) = route {
            painter.text(
                pos,
                Align2::CENTER_CENTER,
                "S1 Flughafen",
                FontId::proportional((8.2 * scale).clamp(6.0, 17.0)),
                Color32::from_rgb(255, 229, 96),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_reuses_mesh_until_civil_second_or_anchor_changes() {
        let mut art = Artwork::default();
        let foot = Pos2::new(500.0, 400.0);
        let same = (10, 23, 58);
        let first = art.clock_mesh(foot, 1.0, same);
        assert!(first.is_valid() && first.vertices.len() < 5_000);
        assert!(first.vertices.iter().all(|v| v.pos.is_finite()));
        let ptr = first.vertices.as_ptr();
        assert_eq!(art.clock_mesh(foot, 1.0, same).vertices.as_ptr(), ptr);
        let old_second = art.clock_mesh(foot, 1.0, same).vertices.clone();
        let changed = art.clock_mesh(foot, 1.0, (10, 23, 59));
        assert_ne!(old_second, changed.vertices);
        let changed_anchor = art.clock_mesh(foot + Vec2::new(10.0, 0.0), 1.0, same);
        assert!((changed_anchor.vertices[0].pos.x - old_second[0].pos.x - 10.0).abs() < 0.01);
    }

    #[test]
    fn clock_only_then_gradual_actor_and_extended_dialogue() {
        assert_eq!(LENGTH, 42.0);
        for age in [0.0, 1.5, 2.99, 3.0] {
            assert_eq!(actor_alpha(age), 0.0);
            assert!(caption_span(age).is_none());
        }
        assert!(actor_alpha(3.5) > 0.0 && actor_alpha(3.5) < actor_alpha(4.5));
        assert_eq!(actor_alpha(5.0), 1.0);
        for (age, expected) in [
            (8.0, "Damn it. This stupid train is late again."),
            (16.0, "And of course, not a single bench."),
            (23.0, "Time to move to Malaysia."),
        ] {
            assert_eq!(caption_span(age).unwrap().0, expected);
        }
        for age in [4.5, 12.5, 19.5, 26.5, 33.0, 42.0] {
            assert!(caption_span(age).is_none());
        }
        assert!(actor_alpha(34.8) < 1.0 && actor_alpha(34.8) > 0.0);
        assert_eq!(actor_alpha(36.0), 0.0);
    }

    #[test]
    fn train_enters_stops_and_leaves_completely_in_both_aspects() {
        for width in [1920.0, 3440.0] {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 1080.0));
            let stop = screen.center().x - 130.0;
            let scale = 1.45;
            assert!(train_x(screen, scale, stop, 27.0) > screen.right());
            assert!(train_x(screen, scale, stop, 30.0) < screen.right());
            assert_eq!(train_x(screen, scale, stop, 33.0), stop);
            assert_eq!(train_x(screen, scale, stop, 35.9), stop);
            assert!(train_x(screen, scale, stop, LENGTH) + TRAIN_LENGTH * scale < screen.left());
        }
    }
}
