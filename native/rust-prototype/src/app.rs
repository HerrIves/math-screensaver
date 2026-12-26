use crate::{
    camera::{Camera, Follow, View, DEFAULT_SPEED},
    curve::{builtin_formulas, compile, Curve, Formula},
    gpu::{Palette, PointEffect},
    storage::{open_donation, open_project, LocalData, Store, APPROVED_DONATION},
};
use egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::{collections::VecDeque, path::PathBuf};
const TEXT: Color32 = Color32::from_rgb(221, 207, 183);
const PANEL: Color32 = Color32::from_rgba_premultiplied(16, 15, 13, 200);
const BORDER: Color32 = Color32::from_rgb(67, 60, 49);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Selection {
    Builtin(usize),
    Local(usize),
}
#[derive(Clone)]
struct Entry {
    formula: Formula,
    curve: Curve,
}
impl Entry {
    fn new(formula: Formula) -> Result<Self, String> {
        let curve = compile(&formula)?;
        Ok(Self { formula, curve })
    }
}
#[derive(Default)]
struct Diagnostics {
    enabled: bool,
    adapter: String,
    last_present: Option<f64>,
    last_sample: f64,
    intervals: u32,
    interval_sum: f64,
    latest: String,
    lines: VecDeque<String>,
    render_error: &'static str,
    disk_error: String,
}
fn safe_adapter(text: &str) -> String {
    text.lines()
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || " ._()-".contains(*c))
        .take(80)
        .collect()
}
pub struct App {
    builtins: Vec<Entry>,
    local: Vec<Entry>,
    selected: Selection,
    draft: Formula,
    pub current_formula: Formula,
    pub curve: Curve,
    pub revision: u64,
    pub camera: Camera,
    pub palette: Palette,
    pub point_effect: PointEffect,
    pub settings: bool,
    pub palette_open: bool,
    pub focus: bool,
    pub editor: bool,
    pub typing: bool,
    search: String,
    message: String,
    export_json: Option<String>,
    diagnostics: Diagnostics,
    save_error: String,
    store: Store,
    persistence_ok: bool,
    overlay_focus: Option<egui::Id>,
}
impl App {
    pub fn new(profile: Option<PathBuf>, configure: bool) -> Result<Self, String> {
        let store = Store::new(profile)?;
        let (data, message, persistence_ok) = match store.load() {
            Ok(d) => (d, String::new(), true),
            Err(e) => (LocalData::default(), e, false),
        };
        let fresh = data.selected.is_none()
            && data.palette.is_none()
            && data.curves.is_empty()
            && persistence_ok;
        let point_effect = PointEffect::from_label(data.point_effect.as_deref());
        let mut camera = Camera::default();
        camera.set_speed(data.speed.unwrap_or(DEFAULT_SPEED));
        let palette = Palette::ALL
            .into_iter()
            .find(|color| Some(color.label()) == data.palette.as_deref())
            .unwrap_or(if fresh {
                Palette::Garland
            } else {
                Palette::Gold
            });
        let builtins = builtin_formulas()?
            .into_iter()
            .map(Entry::new)
            .collect::<Result<Vec<_>, _>>()?;
        if builtins.is_empty() {
            return Err("Built-in collection missing".into());
        }
        let local = data
            .curves
            .into_iter()
            .map(Entry::new)
            .collect::<Result<Vec<_>, _>>()?;
        let selected = data
            .selected
            .as_ref()
            .and_then(|f| {
                builtins
                    .iter()
                    .position(|e| &e.formula == f)
                    .map(Selection::Builtin)
                    .or_else(|| {
                        local
                            .iter()
                            .position(|e| &e.formula == f)
                            .map(Selection::Local)
                    })
            })
            .unwrap_or_else(|| {
                Selection::Builtin(if fresh {
                    builtins
                        .iter()
                        .position(|e| e.formula.name == "Christmas tree")
                        .unwrap_or(0)
                } else {
                    0
                })
            });
        let entry = match selected {
            Selection::Builtin(i) => &builtins[i],
            Selection::Local(i) => &local[i],
        };
        Ok(Self {
            current_formula: entry.formula.clone(),
            draft: entry.formula.clone(),
            curve: entry.curve.clone(),
            builtins,
            local,
            selected,
            revision: 1,
            camera,
            palette,
            point_effect,
            settings: false,
            palette_open: false,
            focus: false,
            editor: configure,
            typing: false,
            search: String::new(),
            message,
            export_json: None,
            diagnostics: Diagnostics::default(),
            save_error: String::new(),
            store,
            persistence_ok,
            overlay_focus: None,
        })
    }
    fn entry(&self, id: Selection) -> &Entry {
        match id {
            Selection::Builtin(i) => &self.builtins[i],
            Selection::Local(i) => &self.local[i],
        }
    }
    fn update_curve(&mut self, formula: Formula, curve: Curve) {
        self.curve = curve;
        self.current_formula = formula;
        self.revision = self.revision.wrapping_add(1);
        self.camera.curve_changed();
    }
    fn data(&self) -> LocalData {
        LocalData {
            curves: self.local.iter().map(|e| e.formula.clone()).collect(),
            selected: Some(self.entry(self.selected).formula.clone()),
            palette: Some(self.palette.label().into()),
            point_effect: Some(self.point_effect.label().into()),
            speed: Some(self.camera.speed()),
        }
    }
    fn choose(&mut self, id: Selection, persist: bool) {
        let e = self.entry(id).clone();
        self.selected = id;
        self.draft = e.formula.clone();
        self.update_curve(e.formula, e.curve);
        self.export_json = None;
        if persist {
            self.remember_settings("choice");
        } else if self.persistence_ok {
            self.message.clear();
        }
    }
    fn remember_settings(&mut self, label: &str) {
        if self.persistence_ok {
            self.message = match self.store.save(&self.data()) {
                Ok(()) => {
                    self.save_error.clear();
                    String::new()
                }
                Err(e) => {
                    self.save_error = e.clone();
                    format!("Could not remember {label}: {e}")
                }
            };
        } else {
            self.save_error = "Profile could not be read; original file kept".into();
            self.message =
                "Local collection could not be read; original file was not changed.".into();
        }
    }
    pub fn set_adapter(&mut self, name: &str) {
        self.diagnostics.adapter = safe_adapter(name);
    }
    pub fn surface_error(&mut self, label: &'static str) {
        if self.diagnostics.enabled {
            self.diagnostics.render_error = label;
        }
    }
    pub fn reset_present_clock(&mut self) {
        self.diagnostics.last_present = None;
    }
    pub fn record_present(&mut self, elapsed: f64) {
        let d = &mut self.diagnostics;
        if !d.enabled {
            return;
        }
        if let Some(previous) = d.last_present {
            let interval = elapsed - previous;
            if interval > 0. && interval.is_finite() {
                d.intervals += 1;
                d.interval_sum += interval;
            }
        }
        d.last_present = Some(elapsed);
        if d.last_sample == 0. {
            d.last_sample = elapsed;
        }
        if elapsed - d.last_sample < 1. || d.intervals == 0 {
            return;
        }
        let mean = d.interval_sum / f64::from(d.intervals);
        d.latest = format!(
            "{:.1} FPS / {:.1} ms | {:?} | zoom {:.2}x | speed {:.2}x",
            1. / mean,
            mean * 1000.,
            self.camera.follow,
            self.camera.zoom,
            self.camera.speed()
        );
        // Log only a fixed metric schema, allowlisted adapter characters and safe save stages.
        let line = format!(
            "t={:.1}s {} | GPU {} | surface {} | save {}",
            elapsed,
            d.latest,
            d.adapter,
            d.render_error,
            if self.save_error.is_empty() {
                "OK"
            } else {
                self.save_error.as_str()
            }
        );
        d.lines.push_back(line);
        while d.lines.len() > 20 {
            d.lines.pop_front();
        }
        let mut log = d.lines.iter().cloned().collect::<Vec<_>>().join("\n");
        while log.len() > 8192 {
            d.lines.pop_front();
            log = d.lines.iter().cloned().collect::<Vec<_>>().join("\n");
        }
        d.disk_error = self.store.write_diagnostics(&log).err().unwrap_or_default();
        d.intervals = 0;
        d.interval_sum = 0.;
        d.last_sample = elapsed;
    }
    fn toggle_diagnostics(&mut self, enabled: bool) {
        let d = &mut self.diagnostics;
        d.enabled = enabled;
        d.last_present = None;
        d.last_sample = 0.;
        d.intervals = 0;
        d.interval_sum = 0.;
        d.latest.clear();
        d.lines.clear();
        d.render_error = "";
        d.disk_error.clear();
    }
    fn choose_palette(&mut self, color: Palette) {
        self.palette = color;
        self.palette_open = false;
        self.remember_settings("palette");
    }
    fn choose_point_effect(&mut self, effect: PointEffect) {
        if self.point_effect == effect {
            return;
        }
        self.point_effect = effect;
        self.remember_settings("point effect");
    }
    fn preview(&mut self) {
        self.export_json = None;
        match compile(&self.draft) {
            Ok(c) => {
                self.update_curve(self.draft.clone(), c);
                self.message.clear()
            }
            Err(e) => self.message = e,
        }
    }
    fn save(&mut self) {
        if !self.persistence_ok {
            self.save_error = "Profile could not be read; original file kept".into();
            self.message =
                "Local collection could not be read; original file was not changed.".into();
            return;
        }
        let f = self.draft.clone();
        let entry = match Entry::new(f.clone()) {
            Ok(e) => e,
            Err(e) => {
                self.message = e;
                return;
            }
        };
        let mut data = self.data();
        let i = if let Selection::Local(i) = self.selected {
            data.curves[i] = f.clone();
            i
        } else {
            data.curves.push(f.clone());
            data.curves.len() - 1
        };
        data.selected = Some(f.clone());
        if let Err(e) = self.store.save(&data) {
            self.save_error = e.clone();
            self.message = e;
            return;
        }
        if i == self.local.len() {
            self.local.push(entry.clone())
        } else {
            self.local[i] = entry.clone()
        }
        self.save_error.clear();
        self.selected = Selection::Local(i);
        self.update_curve(entry.formula, entry.curve);
        self.message = "Saved on this device.".into();
        self.export_json = None;
    }
    pub fn choose_named(&mut self, name: &str) -> Result<(), String> {
        let id = self
            .builtins
            .iter()
            .position(|e| e.formula.name.eq_ignore_ascii_case(name))
            .map(Selection::Builtin)
            .or_else(|| {
                self.local
                    .iter()
                    .position(|e| e.formula.name.eq_ignore_ascii_case(name))
                    .map(Selection::Local)
            })
            .ok_or_else(|| format!("Unknown curve: {name}"))?;
        self.choose(id, false);
        Ok(())
    }
    fn open_collection(&mut self) {
        self.editor = true;
        self.settings = false;
        self.choose(self.selected, false);
    }
    fn close_collection(&mut self) {
        self.editor = false;
        self.typing = false;
        self.choose(self.selected, false);
    }
    pub fn shortcut(&mut self, key: egui::Key) {
        if self.typing {
            return;
        }
        match key {
            egui::Key::F => self.focus = !self.focus,
            egui::Key::G => self.camera.cycle(),
            _ => {}
        }
    }
    pub fn native_shortcut(&mut self, ctx: &egui::Context, key: egui::Key) {
        if self.typing {
            return;
        }
        if key == egui::Key::F {
            if self.focus {
                self.shortcut(key);
                if let Some(id) = self.overlay_focus.take() {
                    ctx.memory_mut(|m| m.request_focus(id));
                }
            } else {
                self.overlay_focus = ctx.memory(|m| m.focused());
                self.shortcut(key);
            }
        } else {
            self.shortcut(key)
        }
    }
    pub fn apply_style(ctx: &egui::Context) {
        let mut visual = egui::Visuals::dark();
        visual.override_text_color = Some(TEXT);
        visual.window_fill = PANEL;
        visual.panel_fill = PANEL;
        visual.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(28, 26, 22, 185);
        visual.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        visual.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(45, 34, 22, 205);
        visual.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
        visual.widgets.active.bg_fill = Color32::from_rgba_unmultiplied(61, 44, 21, 220);
        visual.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
        visual.extreme_bg_color = Color32::from_rgba_unmultiplied(11, 11, 10, 170);
        visual.window_stroke = Stroke::new(1.0_f32, BORDER);
        ctx.set_visuals(visual);
    }
    pub fn ui(&mut self, ctx: &egui::Context) {
        self.typing = false;
        if self.focus {
            return;
        }
        let screen = ctx.screen_rect();
        let width = screen.width();
        let height = screen.height();
        if self.editor {
            self.collection_ui(ctx, screen);
        } else {
            let formula_area = egui::Area::new(egui::Id::new("formula"))
                .fixed_pos(Pos2::new(width * 0.04, height.mul_add(0.06, 0.).max(42.)))
                .show(ctx, |ui| {
                    ui.set_max_width((width * 0.20).max(110.));
                    let f = &self.current_formula;
                    let label = format!(
                        "x(t) = {}\ny(t) = {}\nz(t) = {}\n{} ≤ t ≤ {}",
                        f.x, f.y, f.z, f.from, f.to
                    );
                    let text = RichText::new(label)
                        .size((width * 0.0135).clamp(12., 25.))
                        .italics()
                        .color(TEXT);
                    if ui
                        .add(egui::Button::new(text).frame(false))
                        .on_hover_text("Open collection")
                        .clicked()
                    {
                        self.open_collection();
                    }
                });
            egui::Area::new(egui::Id::new("collection-toggle"))
                .fixed_pos(Pos2::new(width * 0.04, height * 0.02))
                .show(ctx, |ui| {
                    let (r, response) = ui.allocate_exact_size(Vec2::splat(30.), Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, "Open collection")
                    });
                    let c = r.center();
                    let paint = ui.painter();
                    let stroke = Stroke::new(
                        1.3_f32,
                        if response.hovered() || response.has_focus() {
                            TEXT
                        } else {
                            Color32::from_rgb(170, 154, 127)
                        },
                    );
                    paint.rect_stroke(
                        Rect::from_center_size(c + Vec2::new(3., -3.), Vec2::new(16., 12.)),
                        2.,
                        stroke,
                    );
                    paint.rect_filled(
                        Rect::from_center_size(c + Vec2::new(-2., 2.), Vec2::new(16., 12.)),
                        2.,
                        Color32::BLACK,
                    );
                    paint.rect_stroke(
                        Rect::from_center_size(c + Vec2::new(-2., 2.), Vec2::new(16., 12.)),
                        2.,
                        stroke,
                    );
                    if response.on_hover_text("Open collection").clicked() {
                        self.open_collection()
                    }
                });
            egui::Area::new(egui::Id::new("settings-toggle"))
                .fixed_pos(Pos2::new(width * 0.04 + 34., height * 0.02))
                .show(ctx, |ui| {
                    let (r, response) = ui.allocate_exact_size(Vec2::splat(30.), Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, "Open settings")
                    });
                    let c = r.center();
                    let stroke = Stroke::new(
                        1.3_f32,
                        if self.settings || response.hovered() || response.has_focus() {
                            TEXT
                        } else {
                            Color32::from_rgb(170, 154, 127)
                        },
                    );
                    let paint = ui.painter();
                    paint.circle_stroke(c, 8., stroke);
                    paint.circle_stroke(c, 3., stroke);
                    for i in 0..8 {
                        let angle = i as f32 * std::f32::consts::TAU / 8.;
                        let d = Vec2::new(angle.cos(), angle.sin());
                        paint.line_segment([c + d * 8., c + d * 12.], stroke);
                    }
                    if response.on_hover_text("Open settings").clicked() {
                        self.settings = !self.settings;
                        self.palette_open = false;
                    }
                });
            if self.settings && !self.editor {
                self.settings_ui(ctx, screen, formula_area.response.rect.bottom());
            }
            egui::Area::new(egui::Id::new("follow"))
                .fixed_pos(Pos2::new(width * 0.04, height * 0.81))
                .show(ctx, |ui| {
                    let title = match self.camera.follow {
                        Follow::Orbit => "Track point (G)",
                        Follow::Center => "Chase point (G)",
                        Follow::Chase => "Return to orbit (G)",
                    };
                    let (r, response) = ui.allocate_exact_size(Vec2::splat(30.), Sense::click());
                    response
                        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, title));
                    let color = if self.camera.follow == Follow::Orbit {
                        TEXT
                    } else {
                        self.palette.color()
                    };
                    ui.painter()
                        .circle_stroke(r.center(), 9., Stroke::new(1.3_f32, color));
                    ui.painter()
                        .circle_stroke(r.center(), 3., Stroke::new(1.3_f32, color));
                    if response.on_hover_text(title).clicked() {
                        self.camera.cycle()
                    }
                });
            egui::Area::new(egui::Id::new("palette"))
                .fixed_pos(Pos2::new(width * 0.04, height * 0.89))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if swatch(ui, self.palette, "Palette", true) {
                            self.palette_open = !self.palette_open
                        }
                        if self.palette_open {
                            for color in Palette::ALL {
                                if swatch(ui, color, color.label(), false) {
                                    self.choose_palette(color);
                                }
                            }
                        }
                    });
                });
        }
        egui::Area::new(egui::Id::new("projections"))
            .fixed_pos(Pos2::new(width * 0.80, height * 0.04))
            .show(ctx, |ui| {
                let w = (width * 0.15).max(42.);
                let h = (height * 0.27).max(30.);
                for side in View::SIDES {
                    let view = self.camera.side_view(side);
                    if projection(ui, &self.curve, view, w, h, self.palette.color(), true) {
                        self.camera.choose_projection(side);
                    }
                }
            });
        if self.diagnostics.enabled {
            let d = &self.diagnostics;
            let position = Pos2::new(screen.width() * 0.32, screen.height() * 0.02);
            egui::Area::new(egui::Id::new("diagnostics-overlay"))
                .fixed_pos(position)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(PANEL)
                        .rounding(7.)
                        .inner_margin(7.)
                        .show(ui, |ui| {
                            ui.small(if d.latest.is_empty() {
                                "Measuring frame intervals…"
                            } else {
                                &d.latest
                            });
                            ui.small(format!("GPU: {}", d.adapter));
                            if !d.render_error.is_empty() {
                                ui.small(format!("Surface: {}", d.render_error));
                            }
                            if !self.save_error.is_empty() {
                                ui.small(&self.save_error);
                            }
                            if !d.disk_error.is_empty() {
                                ui.small(&d.disk_error);
                            }
                        });
                });
        }
    }
    fn settings_ui(&mut self, ctx: &egui::Context, screen: Rect, formula_bottom: f32) {
        let w = 248.0_f32.min((screen.width() - 24.).max(60.));
        let y = (formula_bottom + 12.).min((screen.bottom() - 300.).max(0.));
        let mut close = false;
        let mut chosen = None;
        let mut speed = self.camera.speed();
        let mut speed_commit = false;
        let mut diagnostic_enabled = self.diagnostics.enabled;
        let mut donate = false;
        let mut project = false;
        let frame = egui::Frame::none()
            .fill(PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .rounding(12.)
            .inner_margin(10.);
        egui::Area::new(egui::Id::new("point-settings-panel"))
            .fixed_pos(Pos2::new(screen.width() * 0.02, y))
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.set_width(w);
                    ui.horizontal(|ui| {
                        ui.heading("Settings");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("×").on_hover_text("Close settings").clicked() {
                                close = true;
                            }
                        });
                    });
                    egui::ScrollArea::vertical()
                        .id_source("settings-scroll")
                        .max_height((screen.bottom() - y - 48.).max(65.))
                        .show(ui, |ui| {
                            ui.label("Point effect");
                            for effect in PointEffect::ALL {
                                let checked = self.point_effect == effect;
                                let (r, response) =
                                    ui.allocate_exact_size(Vec2::new(w, 36.), Sense::click());
                                response.widget_info(|| {
                                    egui::WidgetInfo::selected(
                                        egui::WidgetType::RadioButton,
                                        checked,
                                        effect.label(),
                                    )
                                });
                                let accent = Color32::from_rgb(255, 194, 88);
                                let painter = ui.painter();
                                let fill = if checked || response.hovered() {
                                    Color32::from_rgba_unmultiplied(38, 29, 19, 190)
                                } else {
                                    PANEL
                                };
                                painter.rect_filled(r, 6., fill);
                                painter.rect_stroke(
                                    r,
                                    6.,
                                    Stroke::new(1.0_f32, if checked { accent } else { BORDER }),
                                );
                                let c = Pos2::new(r.left() + 22., r.center().y);
                                painter.circle_filled(
                                    c,
                                    6.,
                                    Color32::from_rgba_unmultiplied(255, 189, 70, 65),
                                );
                                painter.circle_filled(c, 2.8, TEXT);
                                match effect {
                                    PointEffect::Comet => {
                                        for i in 1..=3 {
                                            painter.circle_filled(
                                                c - Vec2::new(i as f32 * 4.5, 0.),
                                                (4 - i) as f32 * 0.45,
                                                accent,
                                            );
                                        }
                                    }
                                    PointEffect::Star => {
                                        painter.line_segment(
                                            [c - Vec2::new(10., 0.), c + Vec2::new(10., 0.)],
                                            Stroke::new(1.0_f32, accent),
                                        );
                                        painter.line_segment(
                                            [c - Vec2::new(0., 10.), c + Vec2::new(0., 10.)],
                                            Stroke::new(1.0_f32, accent),
                                        );
                                    }
                                }
                                painter.text(
                                    Pos2::new(r.left() + 46., r.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    effect.label(),
                                    egui::FontId::proportional(14.),
                                    TEXT,
                                );
                                let radio = Pos2::new(r.right() - 14., r.center().y);
                                painter.circle_stroke(
                                    radio,
                                    6.5,
                                    Stroke::new(1.1_f32, if checked { accent } else { TEXT }),
                                );
                                if checked {
                                    painter.circle_filled(radio, 4., accent);
                                }
                                if response.clicked() {
                                    chosen = Some(effect);
                                }
                            }
                            ui.separator();
                            ui.label("Movement speed");
                            let slider = ui.add(
                                egui::Slider::new(&mut speed, 0.25..=2.0)
                                    .step_by(0.05)
                                    .suffix("×"),
                            );
                            speed_commit =
                                slider.drag_stopped() || (slider.changed() && !slider.dragged());
                            ui.checkbox(&mut diagnostic_enabled, "Show diagnostics");
                            if self.message.is_empty() {
                                ui.small("Applies immediately");
                            } else {
                                ui.small(&self.message);
                            }
                            if !self.save_error.is_empty() {
                                ui.small(format!(
                                    "Profile: {}",
                                    self.store.profile_path().display()
                                ));
                            }
                            ui.separator();
                            if ui
                                .add_sized([w, 26.], egui::Button::new("Donate via PayPal"))
                                .clicked()
                            {
                                donate = true;
                            }
                            if ui
                                .add_sized([w, 26.], egui::Button::new("GitHub"))
                                .clicked()
                            {
                                project = true;
                            }
                        });
                });
            });
        if let Some(effect) = chosen {
            self.choose_point_effect(effect);
        }
        if self.camera.speed() != speed {
            self.camera.set_speed(speed);
        }
        if speed_commit {
            self.remember_settings("speed");
        }
        if diagnostic_enabled != self.diagnostics.enabled {
            self.toggle_diagnostics(diagnostic_enabled);
        }
        if donate {
            if let Err(e) = open_donation(APPROVED_DONATION) {
                self.message = e;
            }
        }
        if project {
            if let Err(e) = open_project() {
                self.message = e;
            }
        }
        if close {
            self.settings = false;
        }
    }
    fn collection_ui(&mut self, ctx: &egui::Context, screen: Rect) {
        let width = (screen.width() * 0.24)
            .clamp(280., 390.)
            .min((screen.width() - 12.).max(80.));
        let max_height = (screen.height() - 20.).max(60.);
        let mut close = false;
        let mut selected = None;
        let mut changed = false;
        let mut save = false;
        let mut prepare = false;
        let mut export = false;
        let frame = egui::Frame::none()
            .fill(PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .rounding(14.)
            .inner_margin(12.);
        egui::Area::new(egui::Id::new("collection-panel")).fixed_pos(Pos2::new(screen.width()*0.02,screen.height()*0.03)).show(ctx,|ui|{
            frame.show(ui,|ui|{
                ui.set_width((width-24.).max(60.));ui.set_max_height(max_height);
                ui.horizontal(|ui|{ui.heading("Collection");ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{if ui.button("×").on_hover_text("Close collection").clicked(){close=true;}});});
                egui::ScrollArea::vertical().id_source("collection-scroll").max_height((max_height-46.).max(30.)).show(ui,|ui|{
                    let r=ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search curves").desired_width(f32::INFINITY).char_limit(100));
                    self.typing|=r.has_focus();
                    let q=self.search.to_lowercase();let card_w=((width-42.)/2.).max(28.);
                    let entries=self.builtins.iter().enumerate().map(|(i,e)|(Selection::Builtin(i),e))
                        .chain(self.local.iter().enumerate().map(|(i,e)|(Selection::Local(i),e)));
                    let mut visible=0;
                    egui::ScrollArea::vertical().id_source("cards").max_height((screen.height()*0.25).clamp(100.,230.)).auto_shrink([false,true]).show(ui,|ui|{
                        egui::Grid::new("gallery-grid").num_columns(2).spacing(Vec2::splat(6.)).show(ui,|ui|{
                            for (id,e) in entries.filter(|(_,e)|e.formula.name.to_lowercase().contains(&q)){
                                if card(ui,e,card_w,id==self.selected){selected=Some(id)}
                                visible+=1;if visible%2==0{ui.end_row();}
                            }
                        });
                        if visible==0{ui.label("No matches");}
                    });
                    ui.separator();ui.label(RichText::new("My formula").size(17.));
                    let fields:[(&str,&mut String,usize);6]=[
                        ("Name",&mut self.draft.name,42),("x(t)",&mut self.draft.x,120),("y(t)",&mut self.draft.y,120),
                        ("z(t)",&mut self.draft.z,120),("From",&mut self.draft.from,120),("To",&mut self.draft.to,120)];
                    egui::Grid::new("formula-fields").num_columns(2).show(ui,|ui|{
                        for(label,field,limit) in fields{
                            ui.label(label);
                            let r=ui.add(egui::TextEdit::singleline(field).char_limit(limit).desired_width((width-88.).max(28.)));
                            changed|=r.changed();self.typing|=r.has_focus();ui.end_row();
                        }
                    });
                    if !self.message.is_empty(){ui.label(RichText::new(&self.message).color(Color32::from_rgb(255,206,133)));}
                    if ui.add_sized([ui.available_width(),30.],egui::Button::new(RichText::new("Save locally").color(Color32::from_rgb(33,22,6))).fill(Color32::from_rgba_unmultiplied(244,181,70,215))).clicked(){save=true}
                    if ui.add_sized([ui.available_width(),28.],egui::Button::new("Propose to collection")).clicked(){prepare=true}
                    if let Some(json)=&self.export_json{
                        ui.separator();ui.label("Review the JSON before exporting:");
                        ui.label(RichText::new(json).monospace().small());
                        if ui.button("Export JSON").clicked(){export=true}
                        ui.small("Add the exported file under collections/ in a pull request. Nothing is sent automatically.");
                    }
                });
            });
        });
        if let Some(id) = selected {
            self.choose(id, true)
        }
        if changed {
            self.preview()
        }
        if save {
            self.save()
        }
        if prepare {
            match compile(&self.draft)
                .and_then(|_| serde_json::to_string_pretty(&self.draft).map_err(|e| e.to_string()))
            {
                Ok(s) => {
                    self.export_json = Some(s);
                    self.message.clear()
                }
                Err(e) => self.message = e,
            }
        }
        if export {
            match self.store.export(&self.draft) {
                Ok(path) => self.message = format!("Exported: {}", path.display()),
                Err(e) => self.message = e,
            }
        }
        if close {
            self.close_collection()
        }
    }
}
fn swatch(ui: &mut egui::Ui, palette: Palette, label: &str, selected: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(Vec2::splat(26.), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, label));
    let c = r.center();
    ui.painter().circle_filled(c, 10., palette.color());
    if palette == Palette::Garland {
        for (i, color) in [
            Color32::RED,
            Color32::YELLOW,
            Color32::GREEN,
            Color32::BLUE,
            Color32::from_rgb(190, 132, 255),
        ]
        .iter()
        .enumerate()
        {
            let a = i as f32 * std::f32::consts::TAU / 5.;
            ui.painter()
                .circle_filled(c + Vec2::new(a.cos(), a.sin()) * 5., 3.4, *color);
        }
    }
    if selected || response.hovered() || response.has_focus() {
        ui.painter()
            .circle_stroke(c, 12., Stroke::new(1.0_f32, Color32::WHITE));
    }
    response.on_hover_text(label).clicked()
}
fn draw_curve(
    painter: &egui::Painter,
    r: Rect,
    curve: &Curve,
    view: View,
    color: Color32,
    axes: bool,
    step: usize,
) {
    let c = r.center();
    let scale = r.width().min(r.height()) / 7.6;
    if axes && view != View::Iso {
        let stroke = Stroke::new(0.6_f32, Color32::from_gray(68));
        painter.line_segment(
            [c - Vec2::X * scale * 3.5, c + Vec2::X * scale * 3.5],
            stroke,
        );
        painter.line_segment(
            [c - Vec2::Y * scale * 3.5, c + Vec2::Y * scale * 3.5],
            stroke,
        );
    }
    let pts = curve
        .points
        .iter()
        .step_by(step)
        .map(|p| {
            let v = view.project(*p);
            c + Vec2::new(v.x, -v.y) * scale
        })
        .collect();
    painter.add(egui::Shape::line(pts, Stroke::new(1.0_f32, color)));
}
fn projection(
    ui: &mut egui::Ui,
    curve: &Curve,
    view: View,
    w: f32,
    h: f32,
    color: Color32,
    axes: bool,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let p = ui.painter();
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, format!("Show {}", view.label()))
    });
    let font = (w * 0.11).clamp(11., 23.);
    p.text(
        rect.center_top(),
        egui::Align2::CENTER_TOP,
        view.label(),
        egui::FontId::proportional(font),
        TEXT,
    );
    let r = Rect::from_min_max(rect.min + Vec2::new(0., font * 1.5), rect.max);
    if r.height() > 0. {
        draw_curve(p, r, curve, view, color, axes, 2);
    }
    if response.hovered() || response.has_focus() {
        p.rect_stroke(rect, 4., Stroke::new(0.8_f32, TEXT));
    }
    response
        .on_hover_text(format!("Show {}", view.label()))
        .clicked()
}
fn card(ui: &mut egui::Ui, entry: &Entry, w: f32, selected: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(Vec2::new(w, 92.), Sense::click());
    if !ui.is_rect_visible(r) {
        return false;
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, entry.formula.name.clone())
    });
    let paint = ui.painter().with_clip_rect(r);
    paint.rect_filled(r, 6., Color32::from_rgba_unmultiplied(15, 16, 16, 150));
    paint.rect_stroke(
        r,
        6.,
        Stroke::new(
            1.0_f32,
            if selected || response.hovered() || response.has_focus() {
                Color32::from_rgb(237, 179, 83)
            } else {
                BORDER
            },
        ),
    );
    let plot = Rect::from_min_max(r.min + Vec2::new(4., 4.), r.max - Vec2::new(4., 23.));
    draw_curve(
        &paint,
        plot,
        &entry.curve,
        View::Iso,
        Color32::from_rgb(215, 169, 99),
        false,
        4,
    );
    paint.text(
        r.center_bottom() - Vec2::new(0., 5.),
        egui::Align2::CENTER_BOTTOM,
        &entry.formula.name,
        egui::FontId::proportional(11.),
        TEXT,
    );
    response.on_hover_text(&entry.formula.name).clicked()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> App {
        let path = std::env::temp_dir().join(
            format!(
                "mathsaver-app-test-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            )
            .replace(['(', ')'], ""),
        );
        App::new(Some(path), false).unwrap()
    }
    #[test]
    fn focus_keeps_editor_draft_camera_and_palette() {
        let mut a = app();
        a.open_collection();
        a.draft.name = "Draft".into();
        a.palette = Palette::Garland;
        a.camera.cycle();
        a.shortcut(egui::Key::F);
        assert!(a.focus && a.editor);
        a.shortcut(egui::Key::F);
        assert!(!a.focus && a.editor);
        assert_eq!(a.draft.name, "Draft");
        assert_eq!(a.camera.follow, Follow::Center);
        assert_eq!(a.palette, Palette::Garland);
        a.typing = true;
        a.shortcut(egui::Key::F);
        a.shortcut(egui::Key::G);
        assert!(!a.focus);
        assert_eq!(a.camera.follow, Follow::Center);
    }
    fn frame(
        a: &mut App,
        ctx: &egui::Context,
        t: &mut f64,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        *t += 0.2;
        ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.))),
                time: Some(*t),
                events,
                ..Default::default()
            },
            |ctx| a.ui(ctx),
        )
    }
    fn click(a: &mut App, ctx: &egui::Context, t: &mut f64, pos: Pos2) -> egui::FullOutput {
        frame(
            a,
            ctx,
            t,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ],
        );
        frame(
            a,
            ctx,
            t,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        )
    }
    fn label_position(output: &egui::FullOutput, label: &str) -> Pos2 {
        output
            .shapes
            .iter()
            .rev()
            .find_map(|s| {
                if let egui::Shape::Text(text) = &s.shape {
                    if text.galley.text() == label {
                        Some(text.pos + text.galley.size() * 0.5)
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("Missing UI label {label}"))
    }
    #[test]
    fn actual_egui_pointer_and_text_workflow() {
        let mut a = app();
        let ctx = egui::Context::default();
        App::apply_style(&ctx);
        let mut time = 0.;
        let mut out = frame(&mut a, &ctx, &mut time, vec![]);
        for _ in 0..3 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        let xy = label_position(&out, "XY");
        click(&mut a, &ctx, &mut time, xy + Vec2::new(0., 60.));
        assert_eq!(a.camera.view, View::Xy);
        let gear = Pos2::new(66., 29.);
        click(&mut a, &ctx, &mut time, gear);
        assert!(a.editor);
        for _ in 0..3 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        let search = label_position(&out, "Search curves");
        click(&mut a, &ctx, &mut time, search);
        frame(
            &mut a,
            &ctx,
            &mut time,
            vec![egui::Event::Text("Wave".into())],
        );
        assert_eq!(a.search, "Wave");
        assert!(a.typing);
        a.shortcut(egui::Key::F);
        assert!(!a.focus);
        out = frame(&mut a, &ctx, &mut time, vec![]);
        let wave = label_position(&out, "Wave");
        click(&mut a, &ctx, &mut time, wave - Vec2::new(0., 25.));
        assert_eq!(a.current_formula.name, "Wave");
        frame(&mut a, &ctx, &mut time, vec![]);
        assert!(!a.typing);
        a.draft.name = "Test native save".into();
        a.preview();
        out = frame(&mut a, &ctx, &mut time, vec![]);
        let save = label_position(&out, "Save locally");
        click(&mut a, &ctx, &mut time, save);
        assert!(a.local.iter().any(|e| e.formula.name == "Test native save"));
        out = frame(&mut a, &ctx, &mut time, vec![]);
        let propose = label_position(&out, "Propose to collection");
        click(&mut a, &ctx, &mut time, propose);
        assert!(a
            .export_json
            .as_ref()
            .is_some_and(|s| s.contains("Test native save")));
        a.shortcut(egui::Key::F);
        let hidden = frame(&mut a, &ctx, &mut time, vec![]);
        assert!(hidden
            .shapes
            .iter()
            .all(|s| matches!(s.shape, egui::Shape::Noop)));
        a.shortcut(egui::Key::F);
        assert!(a.editor && a.export_json.is_some());
    }
    #[test]
    fn palette_click_survives_restart_and_preserves_selection() {
        let path =
            std::env::temp_dir().join(format!("mathsaver-palette-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let mut a = App::new(Some(path.clone()), true).unwrap();
        let tree = a
            .builtins
            .iter()
            .position(|e| e.formula.name == "Christmas tree")
            .unwrap();
        a.choose(Selection::Builtin(tree), true);
        a.draft.name = "My Christmas tree".into();
        a.save();
        let chosen = a.current_formula.clone();
        a.close_collection();
        let ctx = egui::Context::default();
        App::apply_style(&ctx);
        let mut time = 0.;
        let swatch_pos = |out: &egui::FullOutput, color: Palette| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Circle(c) if c.radius == 10. && c.fill == color.color() => {
                        Some(c.center)
                    }
                    _ => None,
                })
                .expect("Palette swatch")
        };
        a.palette = Palette::Gold;
        let mut out = frame(&mut a, &ctx, &mut time, vec![]);
        for _ in 0..3 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        click(&mut a, &ctx, &mut time, swatch_pos(&out, Palette::Gold));
        assert!(a.palette_open);
        out = frame(&mut a, &ctx, &mut time, vec![]);
        click(&mut a, &ctx, &mut time, swatch_pos(&out, Palette::Garland));
        assert_eq!(a.palette, Palette::Garland);
        drop(a);
        let reopened = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(reopened.palette, Palette::Garland);
        assert_eq!(reopened.current_formula, chosen);
        assert_eq!(reopened.local.len(), 1);
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn old_or_unknown_palette_defaults_to_gold_without_losing_formulas() {
        let path =
            std::env::temp_dir().join(format!("mathsaver-old-palette-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        let formula = builtin_formulas().unwrap().remove(0);
        for palette in [
            None,
            Some(serde_json::json!("unknown")),
            Some(serde_json::json!(123)),
        ] {
            let mut profile =
                serde_json::json!({"curves": [formula.clone()], "selected": formula.clone()});
            if let Some(value) = palette {
                profile["palette"] = value;
            }
            std::fs::write(
                path.join("curves.json"),
                serde_json::to_vec(&profile).unwrap(),
            )
            .unwrap();
            let reopened = App::new(Some(path.clone()), false).unwrap();
            assert_eq!(reopened.palette, Palette::Gold);
            assert_eq!(reopened.current_formula, formula);
            assert_eq!(reopened.local.len(), 1);
            assert!(reopened.persistence_ok);
        }
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn fresh_profile_starts_with_christmas_tree_and_garland() {
        let path =
            std::env::temp_dir().join(format!("mathsaver-fresh-christmas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let mut a = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(a.current_formula.name, "Christmas tree");
        assert_eq!(a.palette, Palette::Garland);
        a.open_collection();
        let ctx = egui::Context::default();
        App::apply_style(&ctx);
        let mut time = 0.;
        let mut out = frame(&mut a, &ctx, &mut time, vec![]);
        for _ in 0..3 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        assert!(!out.shapes.iter().any(
            |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "Donate via PayPal")
        ));
        a.close_collection();
        a.settings = true;
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        assert!(label_position(&out, "GitHub").y > label_position(&out, "Donate via PayPal").y);
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn speed_settings_and_diagnostics_are_local_and_bounded() {
        let path =
            std::env::temp_dir().join(format!("mathsaver-diagnostic-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let mut a = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(a.camera.speed(), DEFAULT_SPEED);
        a.camera.set_speed(1.25);
        a.remember_settings("speed");
        assert_eq!(
            App::new(Some(path.clone()), true).unwrap().camera.speed(),
            1.25
        );
        a.set_adapter("Intel(R) Graphics\n/private/path");
        a.record_present(2.);
        assert!(!path.join("diagnostics.log").exists());
        a.toggle_diagnostics(true);
        for i in 0..2000 {
            a.record_present(f64::from(i + 1) / 30.);
        }
        let log = std::fs::read_to_string(path.join("diagnostics.log")).unwrap();
        assert!(log.contains("30.0 FPS") && log.contains("speed 1.25x"));
        assert!(log.len() <= 8192 && log.lines().count() <= 20);
        assert!(
            !log.contains("Christmas tree")
                && !log.contains("https://")
                && !log.contains("private")
        );
        a.shortcut(egui::Key::F);
        let ctx = egui::Context::default();
        let hidden = frame(&mut a, &ctx, &mut 0., vec![]);
        assert!(hidden
            .shapes
            .iter()
            .all(|s| matches!(s.shape, egui::Shape::Noop)));
        a.toggle_diagnostics(false);
        for i in 0..200 {
            a.record_present(f64::from(i + 3000) / 30.);
        }
        assert_eq!(
            std::fs::read_to_string(path.join("diagnostics.log")).unwrap(),
            log
        );
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn settings_effect_choice_is_immediate_persistent_and_hidden_in_focus() {
        let path =
            std::env::temp_dir().join(format!("mathsaver-effect-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let mut a = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(a.point_effect, PointEffect::Comet);
        let ctx = egui::Context::default();
        App::apply_style(&ctx);
        let mut time = 0.;
        for _ in 0..4 {
            frame(&mut a, &ctx, &mut time, vec![]);
        }
        click(&mut a, &ctx, &mut time, Pos2::new(100., 29.));
        assert!(a.settings && !a.editor);
        let mut out = frame(&mut a, &ctx, &mut time, vec![]);
        for _ in 0..3 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        let star = label_position(&out, "Star");
        click(&mut a, &ctx, &mut time, star);
        assert_eq!(a.point_effect, PointEffect::Star);
        a.shortcut(egui::Key::F);
        let hidden = frame(&mut a, &ctx, &mut time, vec![]);
        assert!(hidden
            .shapes
            .iter()
            .all(|s| matches!(s.shape, egui::Shape::Noop)));
        a.shortcut(egui::Key::F);
        assert!(a.settings);
        a.open_collection();
        assert!(a.editor && !a.settings);
        assert_eq!(
            App::new(Some(path.clone()), true).unwrap().point_effect,
            PointEffect::Star
        );
        let mut data = a.data();
        data.point_effect = Some("unknown".into());
        a.store.save(&data).unwrap();
        assert_eq!(
            App::new(Some(path.clone()), false).unwrap().point_effect,
            PointEffect::Comet
        );
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn invalid_draft_retains_previous_valid_scene() {
        let mut a = app();
        let rev = a.revision;
        a.draft.x = "invalid()".into();
        a.preview();
        assert_eq!(a.revision, rev);
        assert!(!a.message.is_empty());
    }
}
