//! The diagnostics panel: one-minute graphs in the style of the screensaver.
//! A bright point is the present and its trail fades into the past.
//! At rest the panel is narrow and has no background; it opens under the pointer.
use crate::{
    app::{BORDER, MUTED, PANEL, TEXT},
    load::{Load, PowerSource},
};
use egui::{
    epaint::Mesh, pos2, text::LayoutJob, vec2, Align2, Color32, FontId, Galley, LayerId, Order,
    Painter, Pos2, Rect, Shape, Stroke, Vec2,
};
use std::{collections::VecDeque, sync::Arc};

const SAMPLES: usize = 60;
/// Seconds on the narrow panel.
const NEAR: usize = 20;
const OPEN_SECONDS: f32 = 0.15;
/// Room for the names and the numbers beside the graphs.
const NAMES_W: f32 = 60.;
const VALUES_W: f32 = 82.;
/// Keep the same full graph size on large screens. Text occupies its own column.
pub const GRAPH_WIDTH: f32 = 547.5;
const MIN_GRAPH_WIDTH: f32 = 400.;
const TEXT_WIDTH: f32 = 272.;
const COLUMN_GAP: f32 = 16.;
const TEXT_EXTRA: f32 = TEXT_WIDTH + COLUMN_GAP;

pub fn preferred_width(available: f32) -> f32 {
    if available >= MIN_GRAPH_WIDTH + TEXT_EXTRA {
        available.min(GRAPH_WIDTH + TEXT_EXTRA)
    } else {
        available.min(GRAPH_WIDTH).max(1.)
    }
}
pub fn graph_width(full: f32) -> f32 {
    if full >= MIN_GRAPH_WIDTH + TEXT_EXTRA {
        full - TEXT_EXTRA
    } else {
        full
    }
}
fn side_by_side(full: f32) -> bool {
    graph_width(full) < full
}
const GPU_H: f32 = 58.;
const POWER_H: f32 = 30.;
const ROW_H: f32 = 24.;
const ROW_GAP: f32 = 18.;
const LINE_H: f32 = 16.;
/// Outer radius of the glow around the present point.
const HEAD: f32 = 8.4;
const OPAQUE: Color32 = Color32::from_rgb(14, 13, 11);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Good,
    Fair,
    Heavy,
}
impl Level {
    fn load(value: f32, fair: f32, heavy: f32) -> Self {
        if value < fair {
            Self::Good
        } else if value <= heavy {
            Self::Fair
        } else {
            Self::Heavy
        }
    }
    fn rate(ratio: f32) -> Self {
        if ratio >= 0.95 {
            Self::Good
        } else if ratio >= 0.8 {
            Self::Fair
        } else {
            Self::Heavy
        }
    }
}
/// Changes only after three equal readings in a row, so that a value near a
/// limit does not make the mark flicker.
#[derive(Default)]
struct Settled {
    shown: Option<Level>,
    next: Option<Level>,
    count: u32,
}
impl Settled {
    fn push(&mut self, level: Level) {
        if self.shown.is_none() || self.shown == Some(level) {
            self.shown = Some(level);
            self.next = None;
            return;
        }
        self.count = if self.next == Some(level) {
            self.count + 1
        } else {
            1
        };
        self.next = Some(level);
        if self.count >= 3 {
            self.shown = Some(level);
            self.next = None;
        }
    }
}
#[derive(Clone, Copy)]
pub struct Reading {
    pub fps: f32,
    pub target: f32,
    /// Slowest frame interval but for the worst 5%, in milliseconds.
    pub p95_ms: f32,
    pub gaps: usize,
    pub load: Load,
}
#[derive(Default)]
pub struct History {
    readings: VecDeque<Reading>,
    gpu: Settled,
    cpu: Settled,
    fps: Settled,
    /// The power scale never shrinks: there is no fixed maximum to compare with.
    peak_watts: Option<f32>,
}
impl History {
    pub fn push(&mut self, r: Reading) {
        if let Some(g) = r.load.gpu {
            self.gpu.push(Level::load(g.total, 25., 50.));
        }
        if let Some(cpu) = r.load.cpu {
            self.cpu.push(Level::load(cpu, 5., 15.));
        }
        if r.target > 0. {
            self.fps.push(Level::rate(r.fps / r.target));
        }
        if let Some(w) = r.load.gpu_watts {
            self.peak_watts = Some(self.peak_watts.map_or(w, |p| p.max(w)));
        }
        self.readings.push_back(r);
        while self.readings.len() > SAMPLES {
            self.readings.pop_front();
        }
    }
    pub fn latest(&self) -> Option<&Reading> {
        self.readings.back()
    }
    fn chip_watts(&self) -> Option<f32> {
        self.recent(|r| r.load.chip_watts)
    }
    /// The present value; one late reading does not blank it.
    fn recent(&self, get: impl Fn(&Reading) -> Option<f32>) -> Option<f32> {
        self.readings.iter().rev().take(3).find_map(get)
    }
    fn summary_lines(&self) -> Vec<String> {
        if self.readings.is_empty() {
            return vec!["Measuring frame intervals…".into()];
        }
        let mut lines = Vec::new();
        if let Some(g) = self.latest().and_then(|r| r.load.gpu) {
            let (own, dwm, other) = g.rounded_parts();
            lines.push(format!("MathSaver max {:.0}%", g.saver_peak));
            lines.push(format!("Own engine: {}", g.saver_engine.label()));
            lines.push(format!("Busiest: {}", g.total_engine.label()));
            lines.push(format!("Saver {own:.0}% · DWM {dwm:.0}%"));
            lines.push(format!("Other {other:.0}%"));
        } else {
            lines.push("MathSaver own max: n/a".into());
            lines.push("Total-engine shares: n/a".into());
        }
        if let Some(r) = self.latest() {
            if r.load.power_source == PowerSource::NvidiaBoard && r.load.gpu_watts.is_none() {
                lines.push("NVIDIA board power: n/a".into());
            } else if r.load.power_source == PowerSource::IntelGraphics
                && r.load.gpu_watts.is_none()
            {
                lines.push("Intel GPU power: n/a".into());
            } else if r.load.gpu_watts.is_none() {
                lines.push("GPU power: n/a".into());
            }
            if let Some(clock) = r.load.graphics_mhz {
                let mem = r
                    .load
                    .memory_mhz
                    .map_or(String::new(), |v| format!(" · memory {v} MHz"));
                lines.push(format!("GPU clock {clock} MHz{mem}"));
            } else if let Some(clock) = r.load.memory_mhz {
                lines.push(format!("GPU memory {clock} MHz"));
            }
        }
        if let Some(w) = self.chip_watts() {
            lines.push(format!("CPU package {w:.1} W"));
        }
        lines
    }
    #[cfg(test)]
    pub fn height(&self, notes: usize) -> f32 {
        self.height_for_width(notes, GRAPH_WIDTH)
    }
    pub fn height_for_width(&self, notes: usize, width: f32) -> f32 {
        let power = self.peak_watts.map_or(0., |_| POWER_H + ROW_GAP);
        let lines = notes + self.summary_count();
        let graph_end = 18. + GPU_H + power + 2. * (ROW_H + ROW_GAP);
        if side_by_side(width) {
            // The camera summary, adapter and resolution have their own lines.
            (graph_end + 16.).max(26. + LINE_H * (lines + 3) as f32)
        } else {
            graph_end + 32. + LINE_H * lines as f32
        }
    }
    /// Layout needs counts only, not allocating or formatting the readings.
    fn summary_count(&self) -> usize {
        let Some(r) = self.latest() else { return 1 };
        let mut lines = if r.load.gpu.is_some() { 5 } else { 2 };
        lines += usize::from(r.load.gpu_watts.is_none());
        lines += usize::from(r.load.graphics_mhz.is_some() || r.load.memory_mhz.is_some());
        lines + usize::from(self.chip_watts().is_some())
    }
}
/// A round upper limit for the power graph.
fn scale_watts(peak: f32) -> f32 {
    [2., 4., 8., 16., 32., 64., 128.]
        .into_iter()
        .find(|v| peak <= *v)
        .unwrap_or((peak / 50.).ceil() * 50.)
}
/// Colors with zero alpha are added to the background, like the scene's own light.
fn light(c: Color32, a: f32) -> Color32 {
    let [r, g, b, _] = c.to_array().map(|v| (f32::from(v) * a) as u8);
    Color32::from_rgba_premultiplied(r, g, b, 0)
}
fn veil(c: Color32, a: f32) -> Color32 {
    let [r, g, b, _] = c.to_array().map(|v| (f32::from(v) * a) as u8);
    Color32::from_rgba_premultiplied(r, g, b, (a * 255.) as u8)
}
/// Older light is weaker. `age` is 0 at the left end and 1 at present.
fn fade(age: f32) -> f32 {
    age.clamp(0., 1.).powf(1.5)
}
/// One continuous strip per line: soft at both edges and without joints.
fn glow_line(points: &[Pos2], left: f32, width: f32, color: Color32) -> Mesh {
    const PROFILE: [(f32, f32); 8] = [
        (-4.5, 0.),
        (-2.2, 0.09),
        (-0.95, 0.24),
        (-0.4, 1.),
        (0.4, 1.),
        (0.95, 0.24),
        (2.2, 0.09),
        (4.5, 0.),
    ];
    let mut mesh = Mesh::default();
    for (i, p) in points.iter().enumerate() {
        let before = points[i.saturating_sub(1)];
        let after = points[(i + 1).min(points.len() - 1)];
        let normal = (after - before).normalized().rot90();
        let strength = 0.1 + 0.9 * fade((p.x - left) / width);
        for (offset, alpha) in PROFILE {
            mesh.colored_vertex(*p + normal * offset, light(color, alpha * strength));
        }
        if i > 0 {
            let row = PROFILE.len() as u32;
            let base = (i as u32 - 1) * row;
            for k in base..base + row - 1 {
                mesh.add_triangle(k, k + 1, k + row);
                mesh.add_triangle(k + 1, k + row + 1, k + row);
            }
        }
    }
    mesh
}
fn area_fill(points: &[Pos2], floor: f32, left: f32, width: f32, color: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    for (i, p) in points.iter().enumerate() {
        let c = veil(color, 0.05 + 0.27 * fade((p.x - left) / width));
        // One soft point above the edge instead of steps.
        mesh.colored_vertex(*p - vec2(0., 1.), Color32::TRANSPARENT);
        mesh.colored_vertex(*p, c);
        mesh.colored_vertex(pos2(p.x, floor), c);
        if i > 0 {
            let k = i as u32 * 3;
            for k in [k, k + 1] {
                mesh.add_triangle(k - 3, k - 2, k);
                mesh.add_triangle(k - 2, k + 1, k);
            }
        }
    }
    mesh
}
fn text(p: &Painter, at: Pos2, align: Align2, size: f32, color: Color32, s: &str) -> Rect {
    p.text(at, align, s, FontId::proportional(size), color)
}
/// Keeps letters readable where the figure passes behind them.
fn outline(p: &Painter, at: Pos2, galley: &Arc<Galley>) {
    for i in 0..8 {
        let way = Vec2::angled(i as f32 * std::f32::consts::TAU / 8.);
        let dark = Color32::from_black_alpha(150);
        p.galley_with_override_text_color(at + way * 1.4, galley.clone(), dark);
    }
}
fn mark(p: &Painter, c: Pos2, level: Level) {
    // The shape says the same as the color.
    match level {
        Level::Good => {
            p.circle_filled(c, 3.8, Color32::from_rgb(126, 208, 110));
        }
        Level::Fair => {
            let d = 5.;
            let corners = [vec2(0., -d), vec2(d, 0.), vec2(0., d), vec2(-d, 0.)];
            p.add(Shape::convex_polygon(
                corners.map(|v| c + v).to_vec(),
                Color32::from_rgb(255, 206, 90),
                Stroke::NONE,
            ));
        }
        Level::Heavy => {
            let corners = [vec2(0., -4.5), vec2(4.8, 4.), vec2(-4.8, 4.)];
            p.add(Shape::convex_polygon(
                corners.map(|v| c + v).to_vec(),
                Color32::from_rgb(255, 98, 88),
                Stroke::NONE,
            ));
        }
    }
}

struct Row<'a> {
    name: &'a [&'a str],
    height: f32,
    max: f32,
    values: Vec<Option<f32>>,
    /// Shown at the right end; the mark needs a level.
    value: Option<String>,
    level: Option<Level>,
    /// Lines across the graph: value and its name while the pointer is here.
    scale: Vec<(f32, String)>,
    details: Vec<(&'static str, String)>,
}
struct Plot<'a> {
    painter: &'a Painter,
    rect: Rect,
    color: Color32,
    /// Distance between two readings; the same on the narrow and the open panel.
    step: f32,
    outlined: bool,
    pointer: Option<Pos2>,
}
impl Plot<'_> {
    fn left(&self) -> f32 {
        self.rect.left() + NAMES_W
    }
    fn right(&self) -> f32 {
        self.rect.right() - VALUES_W
    }
    fn width(&self) -> f32 {
        self.right() - self.left()
    }
    /// Unbroken runs of known values; a missing reading leaves a gap.
    fn runs(&self, values: &[Option<f32>], max: f32, floor: f32, height: f32) -> Vec<Vec<Pos2>> {
        let mut runs = vec![Vec::new()];
        for (i, v) in values.iter().enumerate() {
            match v {
                Some(v) => {
                    let x = self.right() - (values.len() - 1 - i) as f32 * self.step;
                    let y = floor - (v / max).clamp(0., 1.) * height;
                    if x > self.left() - 0.5 {
                        runs.last_mut().unwrap().push(pos2(x, y));
                    }
                }
                None => runs.push(Vec::new()),
            }
        }
        runs.retain(|r| !r.is_empty());
        runs
    }
    fn text(&self, at: Pos2, align: Align2, size: f32, color: Color32, s: &str) -> Rect {
        let p = self.painter;
        let galley = p.layout_no_wrap(s.into(), FontId::proportional(size), color);
        let rect = align.anchor_size(at, galley.size());
        self.galley(rect.min, galley, color);
        rect
    }
    fn galley(&self, at: Pos2, galley: Arc<Galley>, color: Color32) {
        if self.outlined {
            outline(self.painter, at, &galley);
        }
        self.painter.galley(at, galley, color);
    }
    /// Draws a row that stands on `floor`; true while the pointer is on it.
    fn row(&self, floor: f32, row: &Row, under: Option<&[Option<f32>]>) -> bool {
        let p = self.painter;
        let y = |v: f32| floor - (v / row.max).clamp(0., 1.) * row.height;
        let hair = Stroke::new(1.0_f32, veil(MUTED, 0.28));
        p.hline(self.left()..=self.right(), floor, hair);
        for (v, _) in &row.scale {
            p.hline(self.left()..=self.right(), y(*v), hair);
        }
        if let Some(values) = under {
            for run in self.runs(values, row.max, floor, row.height) {
                p.add(Shape::mesh(area_fill(
                    &run,
                    floor,
                    self.left(),
                    self.width(),
                    self.color,
                )));
            }
        }
        for run in self.runs(&row.values, row.max, floor, row.height) {
            let last = run[run.len() - 1];
            if run.len() > 1 {
                p.add(Shape::mesh(glow_line(
                    &run,
                    self.left(),
                    self.width(),
                    self.color,
                )));
            }
            if last.x > self.right() - 0.5 {
                for (r, a) in [(HEAD, 0.08), (5.8, 0.15), (3.7, 0.32)] {
                    p.circle_filled(last, r, light(self.color, a));
                }
                p.circle_filled(last, 2., Color32::from_rgb(255, 250, 238));
            }
        }
        let middle = floor - row.height / 2.;
        for (i, line) in row.name.iter().enumerate() {
            let at = middle + (i as f32 - (row.name.len() - 1) as f32 / 2.) * 14.;
            let at = pos2(self.rect.left() + 13., at);
            self.text(at, Align2::LEFT_CENTER, 12.5, TEXT, line);
        }
        let shown = row.value.as_deref().unwrap_or("n/a");
        let at = pos2(self.rect.right() - 12., middle);
        let color = if row.value.is_some() { TEXT } else { MUTED };
        let number = self.text(at, Align2::RIGHT_CENTER, 13.5, color, shown);
        if let Some(level) = row.level.filter(|_| row.value.is_some()) {
            mark(p, pos2(number.left() - 11., middle), level);
        }
        let area = Rect::from_min_max(
            pos2(self.rect.left(), floor - row.height - ROW_GAP / 2.),
            pos2(self.rect.right(), floor + ROW_GAP / 2.),
        );
        let hovered = self.pointer.is_some_and(|at| area.contains(at));
        if hovered {
            for (v, name) in &row.scale {
                let at = pos2(self.left() + 3., y(*v));
                let galley = p.layout_no_wrap(name.clone(), FontId::proportional(11.), TEXT);
                let size = vec2(galley.size().x + 8., 12.);
                let back = Rect::from_min_size(pos2(self.left(), at.y - 6.), size);
                p.rect_filled(back, 0., OPAQUE);
                p.galley(at - vec2(0., galley.size().y / 2.), galley, TEXT);
            }
        }
        hovered
    }
}
fn tip(ctx: &egui::Context, panel: Rect, size: Vec2, paint: impl FnOnce(&Painter, Rect)) {
    let layer = LayerId::new(Order::Tooltip, egui::Id::new("diagnostics-tip"));
    let p = ctx.layer_painter(layer);
    let top = (panel.top() - 8. - size.y).max(ctx.screen_rect().top());
    let rect = Rect::from_min_size(pos2(panel.left(), top), size);
    p.rect(
        rect,
        8.,
        Color32::from_rgb(28, 26, 22),
        Stroke::new(1.0_f32, BORDER),
    );
    paint(&p, rect);
}

fn narrow(full: f32) -> f32 {
    let beside = NAMES_W + VALUES_W;
    beside + (full - beside) * (NEAR - 1) as f32 / (SAMPLES - 1) as f32
}
/// How far the panel is open, from 0 to 1. Only the visible part reacts, so
/// that the figure beside a narrow panel can still be dragged.
fn opening(ui: &egui::Ui, full: Rect, closed_width: f32) -> (bool, f32) {
    let ctx = ui.ctx();
    let id = ui.id().with("open");
    let was_open = ctx.data(|d| d.get_temp(id)).unwrap_or(false);
    let mut area = full;
    if !was_open {
        area.set_width(closed_width);
    }
    let own = ui.layer_id();
    let inside = ctx.pointer_hover_pos().is_some_and(|at| {
        area.contains(at)
            && ctx.layer_id_at(at).map_or(true, |layer| {
                layer == own || layer.order == Order::Background
            })
    });
    // Dragging the camera across the panel does not open it.
    let open = inside && (was_open || !ctx.input(|i| i.pointer.any_down()));
    ctx.data_mut(|d| d.insert_temp(id, open));
    (open, ctx.animate_bool_with_time(id, open, OPEN_SECONDS))
}

/// `full` is the place of the open panel.
/// `line` is the camera and adapter; `notes` are the errors to show, if any.
pub fn draw(
    ui: &mut egui::Ui,
    full: Rect,
    history: &History,
    color: Color32,
    line: &str,
    notes: &[&str],
    show_details: bool,
) {
    let ctx = ui.ctx().clone();
    let wide_graph = graph_width(full.width());
    let text_extra = full.width() - wide_graph;
    let (open, part) = opening(ui, full, narrow(wide_graph) + text_extra);
    let shown_graph = egui::lerp(narrow(wide_graph)..=wide_graph, part);
    let mut graph = full;
    graph.set_width(shown_graph);
    let mut rect = graph;
    rect.set_width(shown_graph + text_extra);
    ui.allocate_exact_size(rect.size(), egui::Sense::hover());
    let plot = Plot {
        painter: ui.painter(),
        rect: graph,
        color,
        step: (wide_graph - NAMES_W - VALUES_W) / (SAMPLES - 1) as f32,
        outlined: part < 1.,
        pointer: ctx.pointer_hover_pos().filter(|_| open && show_details),
    };
    let p = plot.painter;
    if part > 0. {
        let border = Stroke::new(1.0_f32, BORDER.gamma_multiply(part));
        p.rect(rect, 10., PANEL.gamma_multiply(part), border);
    }

    let all = |get: &dyn Fn(&Reading) -> Option<f32>| -> Vec<Option<f32>> {
        history.readings.iter().map(get).collect()
    };
    let known = |v: &[Option<f32>]| v.iter().flatten().copied().collect::<Vec<f32>>();
    let peak = |v: &[Option<f32>]| known(v).into_iter().reduce(f32::max);
    let mean = |v: &[Option<f32>]| {
        let k = known(v);
        (!k.is_empty()).then(|| k.iter().sum::<f32>() / k.len() as f32)
    };
    let mut details: Option<Vec<(&'static str, String)>> = None;
    let mut show = |floor: f32, row: Row, under: Option<&[Option<f32>]>| {
        if plot.row(floor, &row, under) {
            details = Some(row.details);
        }
    };

    let mut floor = rect.top() + 18. + GPU_H;
    let gpu = all(&|r| r.load.gpu.map(|g| g.total));
    let saver = all(&|r| r.load.gpu.map(|g| g.saver));
    let now = history.latest().and_then(|r| r.load.gpu.map(|g| g.total));
    let mut rows = Vec::new();
    if let Some(g) = history.latest().and_then(|r| r.load.gpu) {
        // Rounded so that the three parts add up to the number in the row.
        let (own, dwm, other) = g.rounded_parts();
        rows.push((
            "Busiest engine total",
            format!("{:.0}% ({})", g.total, g.total_engine.label()),
        ));
        rows.push((
            "MathSaver own max",
            format!("{:.0}% ({})", g.saver_peak, g.saver_engine.label()),
        ));
        rows.push(("MathSaver share", format!("{own:.0}%")));
        rows.push(("DWM compositor", format!("{dwm:.0}%")));
        rows.push(("Other apps", format!("{other:.0}%")));
    }
    if let Some(v) = peak(&gpu) {
        rows.push(("Peak, 1 min", format!("{v:.0}%")));
    }
    let row = Row {
        name: &["GPU", "total"],
        height: GPU_H,
        max: 100.,
        value: now.map(|v| format!("{v:.0}%")),
        level: history.gpu.shown,
        scale: vec![
            (100., "100%".into()),
            (50., "50".into()),
            (25., "25".into()),
        ],
        details: rows,
        values: gpu,
    };
    show(floor, row, Some(&saver));

    if let Some(top) = history.peak_watts {
        floor += POWER_H + ROW_GAP;
        let watts = all(&|r| r.load.gpu_watts);
        let max = scale_watts(top);
        let mut rows = Vec::new();
        if let (Some(mean), Some(peak)) = (mean(&watts), peak(&watts)) {
            rows.push(("Average, 1 min", format!("{mean:.1} W")));
            rows.push(("Peak, 1 min", format!("{peak:.1} W")));
        }
        let source = history
            .latest()
            .map_or(PowerSource::Unavailable, |r| r.load.power_source);
        if source == PowerSource::NvidiaBoard {
            rows.push(("Scope", "Whole board".into()));
            if let Some(j) = history.latest().and_then(|r| r.load.board_energy_j) {
                rows.push(("Since driver reload", format!("{j:.0} J")));
            }
        }
        let row = Row {
            name: if source == PowerSource::NvidiaBoard {
                &["Board", "power"]
            } else {
                &["GPU", "power"]
            },
            height: POWER_H,
            max,
            value: history
                .latest()
                .and_then(|r| r.load.gpu_watts)
                .map(|w| format!("{w:.1} W")),
            level: None,
            scale: vec![(max, format!("{max:.0} W"))],
            details: rows,
            values: watts,
        };
        show(floor, row, None);
    }

    floor += ROW_H + ROW_GAP;
    let cpu = all(&|r| r.load.cpu);
    let mut rows = Vec::new();
    if let Some(mb) = history.recent(|r| r.load.memory_mb) {
        rows.push(("Memory", format!("{mb:.0} MB")));
    }
    if let Some(v) = peak(&cpu) {
        rows.push(("Peak, 1 min", format!("{v:.0}%")));
    }
    let row = Row {
        name: &["CPU"],
        height: ROW_H,
        max: 100.,
        value: history.recent(|r| r.load.cpu).map(|v| format!("{v:.0}%")),
        level: history.cpu.shown,
        scale: vec![(100., "100%".into())],
        details: rows,
        values: cpu,
    };
    show(floor, row, None);

    floor += ROW_H + ROW_GAP;
    let fps = all(&|r| Some(r.fps));
    let latest = history.latest();
    let target = latest.map_or(60., |r| r.target);
    let mut rows = Vec::new();
    if let (Some(r), Some(mean)) = (latest, mean(&fps)) {
        let lowest = known(&fps).into_iter().fold(f32::MAX, f32::min);
        rows.push(("Average, 1 min", format!("{mean:.1}")));
        rows.push((
            "Target",
            if target > 0. {
                format!("{target:.0}")
            } else {
                "Uncapped attempt".into()
            },
        ));
        rows.push(("Lowest, 1 min", format!("{lowest:.0}")));
        rows.push(("95% of frames within", format!("{:.1} ms", r.p95_ms)));
        rows.push(("Long gaps, last second", r.gaps.to_string()));
    }
    let row = Row {
        name: &["FPS"],
        height: ROW_H,
        max: peak(&fps).unwrap_or(0.).max(target * 1.1).max(1.),
        value: latest.map(|r| format!("{:.0}", r.fps)),
        level: if target > 0. { history.fps.shown } else { None },
        scale: if target > 0. {
            vec![(target, format!("{target:.0}"))]
        } else {
            Vec::new()
        },
        details: rows,
        values: fps,
    };
    show(floor, row, None);

    let summary = history.summary_lines();
    let side = text_extra > 0.;
    let text_rect = if side {
        Rect::from_min_max(pos2(graph.right() + COLUMN_GAP, rect.top()), rect.max)
    } else {
        rect
    };
    let mut hidden_text = None;
    // On wide screens all three status components remain separately readable.
    // The original compact graph layout keeps the short camera line at rest.
    let mut status = [None; 3];
    if side {
        let mut parts = line.rsplitn(3, " | ");
        if let (Some(size), Some(adapter), Some(camera)) =
            (parts.next(), parts.next(), parts.next())
        {
            status = [Some(camera), Some(adapter), Some(size)];
        } else {
            status[0] = Some(line);
        }
    } else {
        let fits = |s: &str| {
            let size = p.layout_no_wrap(s.into(), FontId::proportional(12.), MUTED);
            size.size().x <= text_rect.width() - 25.
        };
        let mut line = line;
        while !open && !fits(line) {
            match line.rfind(" | ") {
                Some(end) => line = &line[..end],
                None => break,
            }
        }
        status[0] = Some(line);
    }
    let mut y = if side {
        // Center the block as a whole beside the actual graph stack. If
        // text is taller, retain the top padding and let the existing
        // panel-height calculation reserve the remaining space.
        let lines = notes.len() + summary.len() + status.iter().flatten().count();
        let graph_top = rect.top() + 18.;
        let text_span = LINE_H * lines.saturating_sub(1) as f32;
        graph_top + ((floor - graph_top - text_span).max(0.) * 0.5)
    } else {
        floor + 16.
    };
    for (i, s) in notes
        .iter()
        .copied()
        .chain(summary.iter().map(String::as_str))
        .chain(status.into_iter().flatten())
        .enumerate()
    {
        let color = if i < notes.len() { TEXT } else { MUTED };
        let mut job = LayoutJob::simple_singleline(s.into(), FontId::proportional(12.), color);
        job.wrap.max_width = text_rect.width() - 25.;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = p.layout_job(job);
        let at = pos2(text_rect.left() + 13., y - galley.size().y / 2.);
        let area = Rect::from_center_size(
            pos2(text_rect.center().x, y),
            vec2(text_rect.width(), LINE_H),
        );
        if galley.elided && plot.pointer.is_some_and(|at| area.contains(at)) {
            hidden_text = Some(s);
        }
        plot.galley(at, galley, color);
        y += LINE_H;
    }
    if let Some(rows) = details.filter(|rows| !rows.is_empty()) {
        let size = vec2(232., rows.len() as f32 * 17. + 13.);
        tip(&ctx, rect, size, |p, tip| {
            for (i, (name, value)) in rows.iter().enumerate() {
                let y = tip.top() + 15. + i as f32 * 17.;
                let (l, r) = (pos2(tip.left() + 12., y), pos2(tip.right() - 12., y));
                text(p, l, Align2::LEFT_CENTER, 12., MUTED, name);
                text(p, r, Align2::RIGHT_CENTER, 12., TEXT, value);
            }
        });
    } else if let Some(s) = hidden_text {
        let galley = p.layout(
            s.into(),
            FontId::proportional(12.),
            TEXT,
            text_rect.width() - 24.,
        );
        let size = galley.size() + vec2(24., 16.);
        tip(&ctx, rect, size, |p, tip| {
            p.galley(tip.min + vec2(12., 8.), galley, TEXT);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load::GpuLoad;

    const TOP: f32 = 200.;
    fn reading(gpu: f32, watts: Option<f32>, cpu: f32, fps: f32, target: f32) -> Reading {
        Reading {
            fps,
            target,
            p95_ms: 17.,
            gaps: 0,
            load: Load {
                gpu: Some(GpuLoad {
                    total: gpu,
                    saver: gpu / 2.,
                    windows: gpu / 2.,
                    saver_peak: gpu / 2.,
                    ..GpuLoad::default()
                }),
                cpu: Some(cpu),
                memory_mb: Some(142.),
                gpu_watts: watts,
                chip_watts: watts.map(|w| w + 9.),
                ..Load::default()
            },
        }
    }
    fn full(r: Reading) -> History {
        let mut h = History::default();
        (0..SAMPLES).for_each(|_| h.push(r));
        h
    }
    const LINE: &str =
        "Chase | zoom 1.00x | speed 1.00x | Intel Iris Xe Graphics (Vulkan) | 3440x1440";
    /// Draws the real panel and returns its rectangle and all shapes.
    fn paint(
        ctx: &egui::Context,
        h: &History,
        notes: &[&str],
        pointer: Option<Pos2>,
    ) -> (Rect, Vec<Shape>) {
        paint_width(ctx, h, notes, pointer, GRAPH_WIDTH)
    }
    fn paint_width(
        ctx: &egui::Context,
        h: &History,
        notes: &[&str],
        pointer: Option<Pos2>,
        width: f32,
    ) -> (Rect, Vec<Shape>) {
        let panel = Rect::from_min_size(
            pos2(60., TOP),
            vec2(width, h.height_for_width(notes.len(), width)),
        );
        let mut shapes = Vec::new();
        // One second per frame: the panel finishes opening or closing.
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
                time: Some(ctx.input(|i| i.time) + 1.),
                events: vec![pointer.map_or(egui::Event::PointerGone, egui::Event::PointerMoved)],
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::Area::new(egui::Id::new("test"))
                    .fixed_pos(panel.min)
                    .show(ctx, |ui| {
                        draw(
                            ui,
                            panel,
                            h,
                            Color32::from_rgb(66, 228, 218),
                            LINE,
                            notes,
                            true,
                        );
                    });
            });
            shapes = out.shapes.into_iter().map(|s| s.shape).collect();
        }
        (panel, shapes)
    }
    fn at_rest(mut panel: Rect) -> Rect {
        let graph = graph_width(panel.width());
        panel.set_width(narrow(graph) + panel.width() - graph);
        panel
    }
    /// Opens the panel, but is on no row.
    const CORNER: Pos2 = pos2(70., TOP + 2.);
    fn texts(shapes: &[Shape]) -> Vec<(String, Rect)> {
        let text = |s: &Shape| match s {
            // The dark outline repeats every text.
            Shape::Text(t) if t.override_text_color.is_none() => Some((
                t.galley.text().to_owned(),
                Rect::from_min_size(t.pos, t.galley.size()),
            )),
            _ => None,
        };
        shapes.iter().filter_map(text).collect()
    }
    fn heads(shapes: &[Shape]) -> Vec<Pos2> {
        let head = |s: &Shape| match s {
            Shape::Circle(c) if c.radius == HEAD => Some(c.center),
            _ => None,
        };
        shapes.iter().filter_map(head).collect()
    }
    fn has(shapes: &[Shape], wanted: &str) -> bool {
        texts(shapes).iter().any(|(t, _)| t == wanted)
    }
    fn assert_clean(panel: Rect, shapes: &[Shape], what: &str) {
        let inside = panel.expand(0.6);
        for s in shapes.iter().filter(|s| !matches!(s, Shape::Noop)) {
            let b = s.visual_bounding_rect();
            assert!(
                !b.is_positive() || inside.contains_rect(b),
                "{what}: {b:?} leaves the panel"
            );
        }
        let heads = heads(shapes);
        for (i, a) in heads.iter().enumerate() {
            for b in &heads[..i] {
                assert!((a.y - b.y).abs() >= 2. * HEAD, "{what}: points touch");
            }
        }
        // Line height includes empty space above and below the letters.
        let texts: Vec<_> = texts(shapes)
            .into_iter()
            .map(|(t, r)| (t, r.shrink2(vec2(0., 2.5))))
            .collect();
        for (i, (t, r)) in texts.iter().enumerate() {
            for (other, q) in &texts[..i] {
                assert!(!r.intersects(*q), "{what}: {t} over {other}");
            }
            for head in &heads {
                let glow = Rect::from_center_size(*head, Vec2::splat(2. * HEAD));
                assert!(!r.intersects(glow), "{what}: point over {t}");
            }
        }
    }
    #[test]
    fn exact_extremes_never_overlap_or_leave_the_panel() {
        let ctx = egui::Context::default();
        for gpu in [0., 25., 50., 100.] {
            for watts in [None, Some(0.), Some(2.), Some(28.4), Some(180.)] {
                for cpu in [0., 50., 100.] {
                    for (fps, target) in [
                        (0., 60.),
                        (30., 30.),
                        (30., 60.),
                        (60., 60.),
                        (75., 60.),
                        (144., 144.),
                        (240., 60.),
                    ] {
                        let h = full(reading(gpu, watts, cpu, fps, target));
                        let what = format!("{gpu} {watts:?} {cpu} {fps}/{target}");
                        for at in [None, Some(CORNER)] {
                            let (panel, shapes) = paint(&ctx, &h, &[], at);
                            let panel = if at.is_some() { panel } else { at_rest(panel) };
                            assert_eq!(heads(&shapes).len(), if watts.is_some() { 4 } else { 3 });
                            assert_clean(panel, &shapes, &what);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn nvidia_board_scope_and_missing_power_are_explicit() {
        let mut r = reading(60., Some(126.5), 4., 60., 60.);
        r.load.power_source = PowerSource::NvidiaBoard;
        r.load.graphics_mhz = Some(1700);
        r.load.memory_mhz = Some(7500);
        r.load.board_energy_j = Some(42.);
        let mut h = full(r);
        let ctx = egui::Context::default();
        let (panel, shapes) = paint(&ctx, &h, &[], Some(CORNER));
        assert!(has(&shapes, "Board") && has(&shapes, "126.5 W"));
        assert!(h.summary_lines().iter().any(|s| s == "Busiest: engine"));
        assert!(h.summary_lines().iter().any(|s| s == "Saver 30% · DWM 30%"));
        assert!(h.summary_lines().iter().any(|s| s == "Other 0%"));
        assert_clean(panel, &shapes, "NVIDIA power");
        r.load.gpu_watts = None;
        r.load.gpu = None;
        h.push(r);
        let (_, missing) = paint(&ctx, &h, &[], Some(CORNER));
        assert!(has(&missing, "n/a") && has(&missing, "NVIDIA board power: n/a"));
        assert!(!has(&missing, "126.5 W"));
    }
    #[test]
    fn gpu_shares_fit_the_narrowest_graph_without_elision() {
        let mut r = reading(100., Some(126.5), 4., 60., 60.);
        let g = r.load.gpu.as_mut().unwrap();
        g.total_engine = crate::load::EngineKind::VideoDecode;
        g.saver_engine = crate::load::EngineKind::VideoEncode;
        g.saver_peak = 100.;
        g.saver = 100.;
        g.windows = 0.;
        let h = full(r);
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            for s in h.summary_lines() {
                let galley =
                    ctx.fonts(|f| f.layout_no_wrap(s.clone(), FontId::proportional(12.), MUTED));
                assert!(
                    galley.size().x <= narrow(400.) - 25.,
                    "{s}: {}",
                    galley.size().x
                );
            }
        });
    }
    #[test]
    fn side_by_side_keeps_graph_geometry_and_text_in_the_same_row() {
        let mut r = reading(60., Some(126.5), 4., 60., 60.);
        r.load.power_source = PowerSource::NvidiaBoard;
        r.load.graphics_mhz = Some(1700);
        r.load.memory_mhz = Some(7500);
        let h = full(r);
        assert_eq!(h.summary_count(), h.summary_lines().len());
        let ctx = egui::Context::default();
        let (_, stack) = paint(&ctx, &h, &[], None);
        let width = preferred_width(900.);
        let (panel, rest) = paint_width(&ctx, &h, &[], None, width);
        let panel_rest = at_rest(panel);
        assert_eq!(
            heads(&stack),
            heads(&rest),
            "same graph sample positions and spans"
        );
        assert_clean(panel_rest, &rest, "side-by-side diagnostics");
        let text = texts(&rest)
            .into_iter()
            .find(|(t, _)| t == "MathSaver max 30%")
            .unwrap()
            .1;
        let graphs_right = panel.left() + narrow(GRAPH_WIDTH);
        assert!(text.left() > graphs_right + COLUMN_GAP);
        let last = texts(&rest)
            .into_iter()
            .find(|(t, _)| t == "3440x1440")
            .unwrap()
            .1;
        let graph_center =
            panel.top() + 18. + (GPU_H + POWER_H + ROW_GAP + 2. * (ROW_H + ROW_GAP)) * 0.5;
        let text_center = (text.center().y + last.center().y) * 0.5;
        assert!((text_center - graph_center).abs() < 0.01);
        assert!((text.left() - last.left()).abs() < 0.01);
        assert!(has(&rest, "Chase | zoom 1.00x | speed 1.00x"));
        assert!(has(&rest, "Intel Iris Xe Graphics (Vulkan)"));
        assert!(has(&rest, "3440x1440"));
        let (_, open) = paint_width(&ctx, &h, &[], Some(CORNER), width);
        assert_clean(panel, &open, "open side-by-side");
        assert!(heads(&open)[0].x > heads(&rest)[0].x);
        let (_, tip) = paint_width(&ctx, &h, &[], Some(pos2(150., panel.top() + 47.)), width);
        assert!(has(&tip, "MathSaver share"));
        let (_, text_hover) = paint_width(
            &ctx,
            &h,
            &[],
            Some(pos2(panel.right() - 70., panel.top() + 48.)),
            width,
        );
        assert!(
            !has(&text_hover, "MathSaver share"),
            "text is not a graph hit target"
        );
        // Preserve the prior graph width or compact stack when window is narrow.
        assert_eq!(preferred_width(500.), 500.);
        assert_eq!(graph_width(preferred_width(500.)), 500.);
        assert_eq!(preferred_width(320.), 320.);
    }
    #[test]
    fn side_text_is_centered_when_short_and_keeps_top_padding_when_tall() {
        let ctx = egui::Context::default();
        let width = preferred_width(900.);
        let h = History::default();
        let (panel, rest) = paint_width(&ctx, &h, &[], None, width);
        let first = texts(&rest)
            .into_iter()
            .find(|(t, _)| t == "Measuring frame intervals…")
            .unwrap()
            .1;
        let last = texts(&rest)
            .into_iter()
            .find(|(t, _)| t == "3440x1440")
            .unwrap()
            .1;
        let graph_center = panel.top() + 18. + (GPU_H + 2. * (ROW_H + ROW_GAP)) * 0.5;
        assert!(((first.center().y + last.center().y) * 0.5 - graph_center).abs() < 0.01);
        let (_, open) = paint_width(&ctx, &h, &[], Some(CORNER), width);
        let open_first = texts(&open)
            .into_iter()
            .find(|(t, _)| t == "Measuring frame intervals…")
            .unwrap()
            .1;
        assert!((open_first.center().y - first.center().y).abs() < 0.01);
        assert!(open_first.left() > first.left());
        assert_clean(panel, &open, "centered open text");

        let notes = [
            "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten",
        ];
        let (panel, rest) = paint_width(&ctx, &h, &notes, None, width);
        let first = texts(&rest)
            .into_iter()
            .find(|(t, _)| t == "One")
            .unwrap()
            .1;
        assert!((first.center().y - panel.top() - 18.).abs() < 0.01);
        assert_clean(at_rest(panel), &rest, "tall text remains inside the panel");
    }
    #[test]
    fn graph_height_is_the_true_share_of_its_scale() {
        let ctx = egui::Context::default();
        let y = |v: f32| {
            let h = full(reading(v, Some(32. * v / 100.), v, 60. * v / 100., 60.));
            let mut h = h;
            h.peak_watts = Some(32.);
            let ys: Vec<f32> = heads(&paint(&ctx, &h, &[], None).1)
                .iter()
                .map(|p| p.y)
                .collect();
            ys
        };
        let (low, half, high) = (y(0.), y(50.), y(100.));
        for i in 0..4 {
            assert!(((low[i] + high[i]) / 2. - half[i]).abs() < 0.01, "row {i}");
            assert!(low[i] - high[i] > 20.);
        }
    }
    #[test]
    fn spikes_short_history_and_missing_readings_stay_inside() {
        let ctx = egui::Context::default();
        for count in [1, 2, 7, 60, 75] {
            let mut h = History::default();
            for i in 0..count {
                let v = if i % 9 == 0 { 100. } else { 0. };
                let mut r = reading(v, Some(v), v, 60. - v / 2., 60.);
                if i % 5 == 3 {
                    r.load = Load::default();
                }
                h.push(r);
            }
            assert!(h.readings.len() <= SAMPLES);
            let (panel, shapes) = paint(&ctx, &h, &[], None);
            assert_clean(at_rest(panel), &shapes, &format!("{count} readings"));
            let (panel, shapes) = paint(&ctx, &h, &[], Some(CORNER));
            assert_clean(panel, &shapes, &format!("{count} readings, open"));
        }
        let (panel, shapes) = paint(&ctx, &History::default(), &["One", "Two"], None);
        assert_clean(at_rest(panel), &shapes, "nothing measured");
        assert!(heads(&shapes).is_empty() && has(&shapes, "n/a"));
        assert!(has(&shapes, "Measuring frame intervals…") && has(&shapes, "Two"));
    }
    #[test]
    fn scale_and_details_appear_only_under_the_pointer() {
        let ctx = egui::Context::default();
        let h = full(reading(50., Some(16.), 4., 60., 60.));
        let (panel, shapes) = paint(&ctx, &h, &[], None);
        assert!(has(&shapes, "50%") && !has(&shapes, "100%") && !has(&shapes, "MathSaver share"));
        for (y, scale, detail, value) in [
            (47., "100%", "MathSaver share", "25%"),
            (109., "16 W", "Average, 1 min", "16.0 W"),
            (154., "100%", "Memory", "142 MB"),
            (196., "60", "Target", "60"),
        ] {
            let at = pos2(150., panel.top() + y);
            let (_, shapes) = paint(&ctx, &h, &[], Some(at));
            for wanted in [scale, detail, value] {
                assert!(has(&shapes, wanted), "{wanted} at {y}");
            }
            let tip = texts(&shapes).into_iter().find(|(t, _)| t == detail);
            assert!(tip.unwrap().1.bottom() < panel.top());
        }
        let (_, shapes) = paint(&ctx, &h, &[], Some(pos2(20., 300.)));
        assert!(!has(&shapes, "MathSaver share"));
    }
    #[test]
    fn panel_is_narrow_and_clear_until_the_pointer_comes() {
        let ctx = egui::Context::default();
        let h = full(reading(50., Some(16.), 4., 60., 60.));
        let background = |shapes: &[Shape]| {
            let wide = |s: &&Shape| matches!(s, Shape::Rect(r) if r.rect.height() > 100.);
            shapes.iter().find(wide).map(|s| s.visual_bounding_rect())
        };
        let newest = |shapes: &[Shape]| heads(shapes)[0].x;
        let (panel, rest) = paint(&ctx, &h, &[], None);
        assert!(background(&rest).is_none());
        assert!(has(&rest, "Chase | zoom 1.00x | speed 1.00x") && !has(&rest, LINE));
        // 20 of 60 readings with the same distance between them.
        let graph = |right: f32| right - panel.left() - NAMES_W;
        let (open_panel, open) = paint(&ctx, &h, &[], Some(CORNER));
        let share = graph(newest(&rest)) / graph(newest(&open));
        assert!((share - 19. / 59.).abs() < 0.001, "{share}");
        assert!(has(&open, LINE));
        assert!((background(&open).unwrap().width() - open_panel.width()).abs() < 2.);
        // The empty place beside the narrow panel belongs to the figure.
        let beside = pos2(panel.right() - 30., panel.center().y);
        let (_, shapes) = paint(&ctx, &h, &[], Some(beside));
        assert!(background(&shapes).is_some(), "an open panel stays open");
        paint(&ctx, &h, &[], None);
        let (_, shapes) = paint(&ctx, &h, &[], Some(beside));
        assert!(background(&shapes).is_none() && !ctx.is_pointer_over_area());
        let (_, shapes) = paint(&ctx, &h, &[], None);
        assert!(background(&shapes).is_none());
    }
    #[test]
    fn long_error_is_shortened_and_complete_under_the_pointer() {
        let ctx = egui::Context::default();
        let h = full(reading(0., None, 0., 60., 60.));
        let long = "Write profile/diagnostics.log: PermissionDenied, OS error Some(5) — live metrics continue; toggle diagnostics to retry.";
        let (panel, shapes) = paint(&ctx, &h, &[long], None);
        assert_clean(at_rest(panel), &shapes, "long error");
        let at = pos2(
            200.,
            panel.bottom() - 32. - LINE_H * h.summary_lines().len() as f32,
        );
        let (_, shapes) = paint(&ctx, &h, &[long], Some(at));
        let above = |(t, r): &(String, Rect)| t == long && r.bottom() < panel.top();
        assert!(texts(&shapes).iter().any(above));
    }
    #[test]
    fn mark_waits_for_three_equal_readings() {
        let mut s = Settled::default();
        s.push(Level::Fair);
        for _ in 0..10 {
            s.push(Level::Heavy);
            s.push(Level::Heavy);
            s.push(Level::Fair);
            assert_eq!(s.shown, Some(Level::Fair));
        }
        (0..3).for_each(|_| s.push(Level::Heavy));
        assert_eq!(s.shown, Some(Level::Heavy));
        assert_eq!(Level::load(24.9, 25., 50.), Level::Good);
        assert_eq!(Level::load(50., 25., 50.), Level::Fair);
        assert_eq!(Level::load(50.1, 25., 50.), Level::Heavy);
        assert_eq!(Level::rate(0.95), Level::Good);
        assert_eq!(Level::rate(0.5), Level::Heavy);
    }
    #[test]
    fn power_scale_is_round_and_does_not_shrink() {
        assert_eq!(
            [0., 2., 2.1, 128., 128.5].map(scale_watts),
            [2., 2., 4., 128., 150.]
        );
        let mut h = full(reading(9., Some(30.), 1., 60., 60.));
        (0..200).for_each(|_| h.push(reading(1., Some(1.), 1., 60., 60.)));
        assert_eq!(h.peak_watts, Some(30.));
    }
}
