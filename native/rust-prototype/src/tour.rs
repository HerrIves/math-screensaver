//! Short first-run tour: one small card that moves from control to control
//! while the scene keeps running. It never dims or blocks the scene.
use crate::{
    app::{MUTED, TEXT},
    camera::View,
    curve::Curve,
};
use egui::{Align, Color32, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2};

/// A saver often starts with nobody watching, so an untouched card goes away.
const UNATTENDED_SECONDS: f64 = 45.;
const MOVE_SECONDS: f64 = 0.35;
const CARD: Color32 = Color32::from_rgba_premultiplied(15, 14, 12, 238);
pub const STEPS: [(&str, &str); 4] = [
    (
        "Every shape is a formula",
        "This is the one you are watching. Click it to pick another shape or write your own.",
    ),
    (
        "Take a look around",
        "Hold the right mouse button and drag to turn the shape. Scroll to zoom, double-click to go back.",
    ),
    (
        "Two quick controls",
        "Follow the moving point (G). Fade cycles Auto, Hide, Always; F toggles figure-only.",
    ),
    (
        "Collections and Settings",
        "Open the menu to choose a curve. Its Settings tab has palette, speed, effects and this tour. Press Esc to leave.",
    ),
];

/// Where the controls are on this screen.
pub struct Targets {
    pub formula: Rect,
    pub controls: Rect,
    /// The card stays above this line in the controls step, clear of the controls.
    pub controls_top: f32,
    pub settings: Rect,
}
#[derive(Default)]
pub struct Outcome {
    pub close: bool,
    /// New state of "Don't show again"; kept at once, because Esc ends the program.
    pub remember: Option<bool>,
}
pub struct Tour {
    pub step: usize,
    dont_show: bool,
    /// Started by itself rather than from Settings.
    automatic: bool,
    touched: Option<f64>,
    opened: Option<f64>,
    moved: f64,
    from: Option<Pos2>,
    at: Option<Pos2>,
    height: f32,
}
impl Tour {
    pub fn new(automatic: bool, dont_show: bool) -> Self {
        Self {
            step: 0,
            dont_show,
            automatic,
            touched: None,
            opened: None,
            moved: 0.,
            from: None,
            at: None,
            height: 230.,
        }
    }
    fn target(&self, t: &Targets) -> Option<Rect> {
        match self.step {
            0 => Some(t.formula),
            2 => Some(t.controls),
            3 => Some(t.settings),
            _ => None,
        }
    }
    fn place(&self, t: &Targets, screen: Rect, size: Vec2) -> Pos2 {
        let p = match self.step {
            // Beside the shape, so that it can be turned while reading.
            0 | 1 => t.formula.left_bottom() + Vec2::new(0., 26.),
            2 => Pos2::new(t.controls.left(), t.controls_top - size.y - 14.),
            _ => t.settings.left_bottom() + Vec2::new(-20., 26.),
        };
        let max = (screen.max - size - Vec2::splat(8.)).max(screen.min);
        p.clamp((screen.min + Vec2::splat(8.)).min(max), max)
    }
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        targets: &Targets,
        curve: &Curve,
        color: Color32,
    ) -> Outcome {
        let mut out = Outcome::default();
        let screen = ctx.screen_rect();
        let (now, active) = ctx.input(|i| (i.time, !i.events.is_empty()));
        let touched = *self.touched.get_or_insert(now);
        if active {
            self.touched = Some(now);
        } else if self.automatic && now - touched > UNATTENDED_SECONDS {
            out.close = true;
            return out;
        }
        let opened = *self.opened.get_or_insert(now);
        let alpha = (((now - opened) / 0.4) as f32).clamp(0., 1.);
        let w = 300_f32.min((screen.width() - 16.).max(60.));
        let goal = self.place(targets, screen, Vec2::new(w, self.height));
        let t = (((now - self.moved) / MOVE_SECONDS) as f32).clamp(0., 1.);
        let eased = 1. - (1. - t).powi(3);
        let pos = self.from.map_or(goal, |from| from.lerp(goal, eased));
        self.at = Some(pos);
        let card = Rect::from_min_size(pos, Vec2::new(w, self.height));
        if let Some(target) = self.target(targets) {
            let paint = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Middle,
                egui::Id::new("tour-pointer"),
            ));
            let pulse = 0.5 + 0.5 * (now * 2.6).sin() as f32;
            let ring = target.expand2(Vec2::new(8., 3.));
            let line = color.gamma_multiply(alpha * eased);
            paint.rect_stroke(
                ring.expand(4. * pulse),
                12.,
                Stroke::new(1.0_f32, line.gamma_multiply(0.45 * (1. - pulse))),
            );
            paint.rect_stroke(ring, 10., Stroke::new(1.4_f32, line));
            // A short stem joins the ring to the card when there is room for it.
            let x = target
                .center()
                .x
                .clamp(card.left() + 14., card.right() - 14.);
            let x = x.clamp(ring.left() + 8., (ring.right() - 8.).max(ring.left() + 8.));
            let stem = if card.top() > ring.bottom() {
                Some((ring.bottom(), card.top()))
            } else if card.bottom() < ring.top() {
                Some((card.bottom(), ring.top()))
            } else {
                None
            };
            if let Some((a, b)) = stem {
                paint.line_segment(
                    [Pos2::new(x, a), Pos2::new(x, b)],
                    Stroke::new(1.4_f32, line),
                );
            }
        }
        let last = self.step + 1 == STEPS.len();
        let mut go = None;
        let response = egui::Area::new(egui::Id::new("tour-card"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                ui.set_opacity(alpha);
                egui::Frame::none()
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.7)))
                    .rounding(14.)
                    .inner_margin(16.)
                    .show(ui, |ui| {
                        ui.set_width((w - 32.).max(40.));
                        ui.spacing_mut().item_spacing.y = 8.;
                        if screen.height() >= 420. {
                            emblem(ui, curve, color, now);
                        }
                        let (title, text) = STEPS[self.step];
                        ui.label(RichText::new(title).size(18.).color(color));
                        ui.label(RichText::new(text).size(14.).color(TEXT));
                        ui.add_space(2.);
                        ui.horizontal(|ui| {
                            ui.set_min_height(28.);
                            dots(ui, self.step, color);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let next = egui::Button::new(
                                    RichText::new(if last { "Done" } else { "Next" })
                                        .color(Color32::from_rgb(20, 17, 10)),
                                )
                                .fill(color)
                                .rounding(7.);
                                if ui.add_sized([72., 28.], next).clicked() {
                                    go = Some(self.step + 1);
                                }
                                if self.step > 0 {
                                    let back = egui::Button::new(RichText::new("Back").color(TEXT))
                                        .frame(false);
                                    if ui.add_sized([48., 28.], back).clicked() {
                                        go = Some(self.step - 1);
                                    }
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            // An unticked box needs a visible outline on the dark card.
                            ui.visuals_mut().widgets.inactive.bg_stroke =
                                Stroke::new(1.0_f32, MUTED);
                            let label = RichText::new("Don't show again").size(12.5).color(MUTED);
                            if ui.checkbox(&mut self.dont_show, label).changed() {
                                out.remember = Some(self.dont_show);
                            }
                            if !last {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let skip = RichText::new("Skip").size(12.5).color(MUTED);
                                    if ui.add(egui::Button::new(skip).frame(false)).clicked() {
                                        out.close = true;
                                    }
                                });
                            }
                        });
                    });
            })
            .response;
        self.height = response.rect.height();
        if let Some(step) = go {
            if step < STEPS.len() {
                self.step = step;
                self.from = self.at;
                self.moved = now;
            } else {
                out.close = true;
            }
        }
        out
    }
}
fn dots(ui: &mut egui::Ui, step: usize, color: Color32) {
    let (r, response) = ui.allocate_exact_size(Vec2::new(58., 10.), Sense::hover());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Label,
            format!("Step {} of {}", step + 1, STEPS.len()),
        )
    });
    let mut x = r.left() + 3.;
    for i in 0..STEPS.len() {
        let width = if i == step { 16. } else { 6. };
        let dot = Rect::from_min_size(Pos2::new(x, r.center().y - 3.), Vec2::new(width, 6.));
        let fill = color.gamma_multiply(if i == step { 1. } else { 0.3 });
        ui.painter().rect_filled(dot, 3., fill);
        x += width + 6.;
    }
}
/// The current shape in miniature, slowly turning, with its moving point.
fn emblem(ui: &mut egui::Ui, curve: &Curve, color: Color32, now: f64) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 76.), Sense::hover());
    let scale = r.height() / 7.2;
    let (sin, cos) = ((now * 0.5) as f32).sin_cos();
    let step = (curve.points.len() / 320).max(1);
    let points: Vec<Pos2> = curve
        .points
        .iter()
        .step_by(step)
        .chain(curve.points.last())
        .map(|p| {
            let p = View::Xy.project_for_curve(*p, curve);
            r.center() + Vec2::new(p.x * cos + p.z * sin, -p.y) * scale
        })
        .collect();
    if points.is_empty() {
        return;
    }
    let head = points[((now * 0.09).fract() * (points.len() - 1) as f64) as usize];
    let paint = ui.painter();
    paint.add(egui::Shape::line(
        points,
        Stroke::new(1.0_f32, color.gamma_multiply(0.75)),
    ));
    paint.circle_filled(head, 7., color.gamma_multiply(0.22));
    paint.circle_filled(head, 2.6, Color32::from_rgb(255, 250, 238));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn card_stays_on_screen_and_off_its_target() {
        let targets = Targets {
            formula: Rect::from_min_size(Pos2::new(51., 43.), Vec2::new(240., 190.)),
            controls: Rect::from_min_size(Pos2::new(60., 620.), Vec2::new(36., 90.)),
            controls_top: 596.,
            settings: Rect::from_min_size(Pos2::new(85., 14.), Vec2::splat(30.)),
        };
        for (w, h) in [(1280., 720.), (1920., 1080.), (320., 240.)] {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h));
            let size = Vec2::new(300_f32.min(w - 16.), if h < 420. { 170. } else { 250. });
            for step in 0..STEPS.len() {
                let mut tour = Tour::new(true, false);
                tour.step = step;
                let card = Rect::from_min_size(tour.place(&targets, screen, size), size);
                assert!(
                    screen.contains_rect(card),
                    "step {step} at {w}x{h}: {card:?}"
                );
                if let (Some(target), true) = (tour.target(&targets), h >= 720.) {
                    assert!(!card.intersects(target), "step {step} covers its target");
                }
            }
        }
    }
}
