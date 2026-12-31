use crate::build_info::{BUILD_LABEL, BUILD_REVISION};
use crate::{
    camera::{Camera, Follow, View, DEFAULT_SPEED},
    curve::{builtin_formulas, compile, Curve, Formula, FractalKind},
    gpu::{Palette, PointEffect},
    holiday::{HolidayClock, LocalTime},
    host::{ExperimentFps, ScreenOption},
    load::{AdapterKey, Sampler},
    load_panel::{self, History, Reading},
    storage::{
        merge_curves, open_donation, open_project, CollectionProposal, LocalData, SaveFailure,
        Store, APPROVED_DONATION,
    },
    tour::{Targets, Tour},
    train_clock::TrainClock,
};
use egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::{collections::VecDeque, path::PathBuf, sync::Arc};
pub(crate) const TEXT: Color32 = Color32::from_rgb(219, 224, 230);
pub(crate) const PANEL: Color32 = Color32::from_rgba_premultiplied(27, 30, 34, 200);
pub(crate) const BORDER: Color32 = Color32::from_rgb(65, 73, 80);
const NEUTRAL_ACCENT: Color32 = Color32::from_rgb(203, 211, 219);
pub(crate) const CONTROL_BG: Color32 = Color32::from_rgb(34, 38, 43);
pub(crate) const INPUT_BG: Color32 = Color32::from_rgb(19, 22, 25);
pub(crate) const ON_ACCENT: Color32 = Color32::from_rgb(16, 20, 23);
const WARNING: Color32 = Color32::from_rgb(255, 190, 103);
const THUMBNAIL: Color32 = Color32::from_rgb(173, 183, 194);
/// Restrained palette accent for chrome, not the physical palette itself.
/// Only the relatively dark hues are lifted towards white to maintain
/// readable normal-sized text on the graphite selected fill.
fn theme_accent(palette: Palette) -> Color32 {
    let c = palette.color();
    let [r, g, b, _] = c.to_array().map(u16::from);
    if (r * 54 + g * 183 + b * 19) / 256 < 150 {
        let lift = |v| ((v * 3 + 255) / 4) as u8;
        Color32::from_rgb(lift(r), lift(g), lift(b))
    } else {
        c
    }
}
fn selected_fill(accent: Color32) -> Color32 {
    let [r, g, b, _] = accent.to_array().map(u16::from);
    // Keep the fill near neutral. The border/text carry the palette accent.
    let mix = |base: u16, c: u16| ((base * 15 + c) / 16) as u8;
    Color32::from_rgb(mix(34, r), mix(38, g), mix(43, b))
}
fn ui_accent(ui: &egui::Ui) -> Color32 {
    ui.visuals().selection.stroke.color
}

const SIMPLE_PALETTES: &[Palette] = &[
    Palette::Gold,
    Palette::Teal,
    Palette::Blue,
    Palette::Violet,
    Palette::Pink,
    Palette::Neon,
    Palette::Silver,
    Palette::Stardust,
];
const MATERIAL_PALETTES: &[Palette] = &[
    Palette::NeonTube,
    Palette::NeonArc,
    Palette::GoldSatin,
    Palette::GoldMirror,
    Palette::SilverMercury,
    Palette::SilverChrome,
    Palette::StardustNebula,
    Palette::StardustTrail,
    Palette::YellowArrow,
];
const ELEMENT_PALETTES: &[Palette] = &[
    Palette::FireEmber,
    Palette::FireMolten,
    Palette::WaterCaustic,
    Palette::WaterCurrent,
    Palette::WindZephyr,
    Palette::WindSirocco,
    Palette::ElectricLightning,
    Palette::ElectricCorona,
    Palette::Garland,
];

// Display names are separate from persisted identifiers and the renderer ABI.
fn palette_name(palette: Palette) -> &'static str {
    match palette {
        Palette::Gold => "Amber",
        Palette::Neon => "Lime",
        Palette::Silver => "Ice",
        Palette::Stardust => "Lavender",
        _ => palette.label(),
    }
}

fn palette_from_profile(name: Option<&str>) -> Option<Palette> {
    // Retired discharge names and their historical IDs remain readable.
    // Corona is the closest retained palette; the next normal save writes its name.
    if matches!(name, Some("Electric Fork" | "18" | "Electric Gap" | "19")) {
        return Some(Palette::ElectricCorona);
    }
    Palette::ALL
        .into_iter()
        .find(|p| Some(p.label()) == name || Some(palette_name(*p)) == name)
}
/// Size of the two top-left icons; their centers and 30-point click areas stay.
pub(crate) const MUTED: Color32 = Color32::from_rgb(163, 173, 183);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Selection {
    Builtin(usize),
    Local(usize),
}
#[derive(Clone)]
struct Entry {
    formula: Formula,
    curve: std::cell::OnceCell<Arc<Curve>>,
    fractal_thumbnail: Option<Box<std::cell::RefCell<FractalThumbnail>>>,
}
impl Entry {
    fn new(formula: Formula) -> Result<Self, String> {
        let curve = std::cell::OnceCell::from(Arc::new(compile(&formula)?));
        let fractal_thumbnail = (formula.trajectory_preset().is_some()
            || formula.is_changing_attractor()
            || formula.fractal.is_some()
            || formula
                .recurrence
                .as_ref()
                .is_some_and(|r| r.kind.spatial()))
        .then(|| Box::new(std::cell::RefCell::new(FractalThumbnail::default())));
        Ok(Self {
            formula,
            curve,
            fractal_thumbnail,
        })
    }
    fn builtin(formula: Formula) -> Result<Self, String> {
        if formula.trajectory_preset().is_some()
            || formula.is_changing_attractor()
            || formula.fractal.is_some()
            || formula
                .recurrence
                .as_ref()
                .is_some_and(|r| r.kind.spatial())
        {
            if formula.is_changing_attractor() {
                // The exact canonical old-readable map is already validated.
            } else if let Some(r) = formula.recurrence.as_ref() {
                r.validate_spatial()?;
            } else if formula.trajectory_preset().is_none() {
                formula.validate_fractal()?;
            }
            Ok(Self {
                formula,
                curve: std::cell::OnceCell::new(),
                fractal_thumbnail: Some(Box::new(std::cell::RefCell::new(
                    FractalThumbnail::default(),
                ))),
            })
        } else {
            Self::new(formula)
        }
    }
    fn curve(&self) -> &Arc<Curve> {
        self.curve
            .get_or_init(|| Arc::new(compile(&self.formula).expect("validated built-in fractal")))
    }
}
fn spatial_fractal_zoom(formula: &Formula) -> Option<f32> {
    if formula.is_changing_attractor() {
        return Some(1.65);
    }
    if let Some(preset) = formula.trajectory_preset() {
        return Some(preset.tracking_zoom());
    }
    if let Some(r) = &formula.recurrence {
        match r.kind {
            crate::curve::RecurrenceKind::RecursiveNebula => return Some(2.2),
            crate::curve::RecurrenceKind::ThomasFlow => return Some(2.5),
            crate::curve::RecurrenceKind::ThreeBodyOrbit => return Some(2.4),
            crate::curve::RecurrenceKind::SinCosMap => {}
        }
    }
    match formula.fractal.as_ref()?.kind {
        FractalKind::SpatialKoch => Some(1.),
        FractalKind::SpatialDragon => Some(3.7),
        _ => None,
    }
}
fn previous_fractal_builtin(old: &Formula, new: &Formula) -> bool {
    let (Some(a), Some(b)) = (&old.fractal, &new.fractal) else {
        return false;
    };
    let old_kind = match b.kind {
        FractalKind::SpatialKoch => FractalKind::KochSnowflake,
        FractalKind::SpatialDragon => FractalKind::HeighwayDragon,
        _ => return false,
    };
    old.name == new.name && a.kind == old_kind && a.depth == b.depth
}
fn gallery_entries<'a>(
    builtins: &'a [Entry],
    local: &'a [Entry],
    tree: Option<usize>,
) -> impl Iterator<Item = (Selection, &'a Entry)> {
    let map = builtins.iter().position(|e| {
        e.formula
            .recurrence
            .as_ref()
            .is_some_and(|r| r.kind == crate::curve::RecurrenceKind::SinCosMap)
            && !e.formula.is_changing_attractor()
    });
    tree.into_iter()
        .map(move |i| (Selection::Builtin(i), &builtins[i]))
        .chain(
            builtins
                .iter()
                .enumerate()
                .filter(move |(i, _)| Some(*i) != tree && Some(*i) != map)
                .map(|(i, e)| (Selection::Builtin(i), e)),
        )
        .chain(
            local
                .iter()
                .enumerate()
                .map(|(i, e)| (Selection::Local(i), e)),
        )
        .chain(
            map.into_iter()
                .map(move |i| (Selection::Builtin(i), &builtins[i])),
        )
}
#[derive(Default)]
struct Diagnostics {
    enabled: bool,
    adapter: String,
    adapter_key: AdapterKey,
    last_present: Option<f64>,
    last_sample: f64,
    intervals: u32,
    interval_sum: f64,
    interval_samples: Vec<f64>,
    latest: String,
    lines: VecDeque<String>,
    render_error: &'static str,
    disk_error: String,
    cache_samples: u64,
    cache_full: u32,
    cache_max_ms: f32,
    test_phases: Vec<[f64;4]>,
    test_gpu: Vec<f64>,
    test_context: String,
    history: History,
    /// Runs only while diagnostics is on.
    sampler: Option<Sampler>,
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
const TRACK_RING: f32 = 9.65;
const AUTO_FADE_DELAY: f64 = 3.;
const AUTO_FADE_DURATION: f64 = 0.25;
const PALETTE_RING: f32 = 12.5;
#[derive(Clone, Copy)]
struct BottomLayout {
    track: Rect,
    fade: Rect,
    #[cfg(test)]
    lower_anchor: Rect,
    diagnostics: Rect,
    /// Room for the graphs; otherwise the same readings are short text lines.
    graphs: bool,
    menu_bottom: f32,
}
fn diagnostic_width(screen: Rect, graphs: bool) -> f32 {
    let w = screen.width();
    let left = screen.left() + w * 0.04 + 27. + PALETTE_RING + 22.;
    let available = (screen.left() + w * 0.78).min(screen.right() - 8.) - left;
    if graphs {
        load_panel::preferred_width(available)
    } else {
        available.min(load_panel::GRAPH_WIDTH).max(1.)
    }
}
/// `wanted` is the height of the diagnostics graphs while diagnostics is on.
fn bottom_layout(screen: Rect, wanted: Option<f32>) -> BottomLayout {
    let h = screen.height();
    let w = screen.width();
    let x = screen.left() + w * 0.04 + 27.;
    let lower_y = (screen.top() + h * 0.95 + 13.).min(screen.bottom() - 15.);
    let track_y = (screen.top() + h * 0.87 + 15.)
        .min(lower_y - 60.)
        .max(screen.top() + 15.);
    let track = Rect::from_center_size(Pos2::new(x, track_y), Vec2::splat(30.));
    let lower_anchor = Rect::from_center_size(Pos2::new(x, lower_y), Vec2::splat(26.));
    let fade = Rect::from_center_size(
        track.center().lerp(lower_anchor.center(), 0.5),
        Vec2::splat(26.),
    );
    let left = x + PALETTE_RING + 22.;
    let right = left + diagnostic_width(screen, wanted.is_some());
    let mut diagnostics = Rect::from_min_max(
        Pos2::new(left, track.center().y - TRACK_RING),
        Pos2::new(right, lower_anchor.center().y + PALETTE_RING),
    );
    // The graphs grow upwards, but leave the upper half to the menus.
    let graphs_top = wanted
        .map(|height| diagnostics.bottom() - height)
        .filter(|top| diagnostics.width() >= 400. && *top >= screen.top() + h * 0.5);
    if let Some(top) = graphs_top {
        diagnostics.min.y = top;
    } else {
        // Not enough height for graphs: retain the existing scrollable text width.
        diagnostics.set_width(diagnostic_width(screen, false));
    }
    let controls_top = if graphs_top.is_some() {
        diagnostics.top().min(track.top())
    } else {
        track.top()
    };
    BottomLayout {
        track,
        fade,
        #[cfg(test)]
        lower_anchor,
        diagnostics,
        graphs: graphs_top.is_some(),
        menu_bottom: (controls_top - 8.).max(screen.top() + 48.),
    }
}
fn track_control_color(palette: Palette, follow: Follow, highlighted: bool) -> Color32 {
    let strength = match (follow == Follow::Orbit, highlighted) {
        (true, false) => 0.78,
        (true, true) | (false, false) => 1.,
        (false, true) => 1.18,
    };
    palette.color().gamma_multiply(strength)
}
// Egui 0.27's Response records whether a click happened, not how many.
// A slow render can queue multiple complete clicks before one UI frame.
// Count the additional valid primary pairs only when egui owns the click;
// never synthesize activation for a hidden, dragged or overlapping control.
fn track_activations(
    response: &egui::Response,
    previous_press: Option<Pos2>,
) -> (usize, Option<Pos2>) {
    const CLICK_DISTANCE: f32 = 6.; // Egui 0.27 MAX_CLICK_DIST
    let clicked = response.clicked();
    // Ordinary steady frames do not scan input or allocate anything.
    if !clicked && previous_press.is_none() && !response.is_pointer_button_down_on() {
        return (0, None);
    }
    let rect = response.interact_rect;
    let (completed, pending, button_down) = response.ctx.input(|input| {
        let mut pending = previous_press;
        let mut completed = 0;
        for event in &input.events {
            match event {
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    ..
                } => pending = rect.contains(*pos).then_some(*pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    ..
                } => {
                    if pending.take().is_some_and(|origin| {
                        rect.contains(*pos) && origin.distance(*pos) <= CLICK_DISTANCE
                    }) {
                        completed += 1;
                    }
                }
                egui::Event::PointerMoved(pos) => {
                    if pending.is_some_and(|origin| {
                        !rect.contains(*pos) || origin.distance(*pos) > CLICK_DISTANCE
                    }) {
                        pending = None;
                    }
                }
                egui::Event::PointerGone
                | egui::Event::WindowFocused(false)
                | egui::Event::PointerButton { pressed: true, .. } => pending = None,
                _ => {}
            }
        }
        (completed, pending, input.pointer.primary_down())
    });
    let keep_press = if button_down && response.is_pointer_button_down_on() {
        pending
    } else {
        None
    };
    let count = if response.clicked_by(egui::PointerButton::Primary) {
        completed.max(1)
    } else if clicked {
        // Keyboard/accessibility activation remains exactly one action.
        1
    } else {
        0
    };
    (count, keep_press)
}

fn overlay_tint(color: Color32, opacity: f32) -> Color32 {
    if opacity == 1. {
        color
    } else {
        color.gamma_multiply(opacity)
    }
}
fn paint_auto_badge(painter: &egui::Painter, center: Pos2, color: Color32) {
    painter.text(
        center + Vec2::new(9., -9.),
        egui::Align2::CENTER_CENTER,
        "A",
        egui::FontId::proportional(10.),
        color,
    );
}
fn fade_control_color(palette: Palette, hidden: bool, hovered: bool, focused: bool) -> Color32 {
    let strength = if hidden {
        if focused {
            0.78
        } else if hovered {
            0.55
        } else {
            0.40
        }
    } else if hovered || focused {
        1.
    } else {
        0.78
    };
    palette.color().gamma_multiply(strength)
}
#[path = "benchmark.rs"]
pub mod benchmark;

fn frame_rate_ui(ui: &mut egui::Ui, fps: &mut ExperimentFps, max_active: bool) {
    ui.add_space(6.);
    ui.label("Frame rate (test)");
    egui::ComboBox::from_id_source("experiment-frame-rate")
        .width(ui.available_width())
        .selected_text(fps.label())
        .show_ui(ui, |ui| {
            for mode in ExperimentFps::ALL {
                ui.selectable_value(fps, mode, mode.label());
            }
        });
    ui.label(
        RichText::new(if max_active {
            "Paused by Max FPS; resumes when unchecked"
        } else {
            "This session only"
        })
        .size(11.5)
        .color(MUTED),
    );
}

fn max_fps_ui(ui: &mut egui::Ui, benchmark: &mut benchmark::Benchmark, paused: bool, presentation_test: bool) {
    ui.add_enabled(
        benchmark.available && !paused && !presentation_test,
        egui::Checkbox::new(&mut benchmark.requested, "Max FPS"),
    );
    ui.label(
        RichText::new(if presentation_test {
            "Select a normal frame rate to use Max FPS."
        } else if paused {
            "Resume motion before benchmarking."
        } else if benchmark.available {
            "Attempt uncapped presentation. Uncheck or Esc to stop."
        } else {
            "Available in the standalone desktop renderer."
        })
        .size(11.5)
        .color(MUTED),
    );
    if !benchmark.result.is_empty() {
        let color = if benchmark.active() {
            ui_accent(ui)
        } else {
            MUTED
        };
        ui.label(RichText::new(&benchmark.result).color(color));
    }
}

#[derive(Clone, Copy)]
struct TrainCameraRestore {
    follow: Follow,
    zoom: f32,
    auto: bool,
}

pub struct App {
    builtins: Vec<Entry>,
    christmas_tree_index: Option<usize>,
    local: Vec<Entry>,
    selected: Selection,
    draft: Formula,
    pub current_formula: Formula,
    formula_layout: crate::math_layout::FormulaLayoutCache,
    projection_cache: [ProjectionCache; 3],
    pub curve: Arc<Curve>,
    pub revision: u64,
    pub camera: Camera,
    auto_interval_error: Option<String>,
    clock_preferences: crate::storage::ClockPreferences,
    clock_preference_error: Option<String>,
    pub palette: Palette,
    pub point_effect: PointEffect,
    // Kept only in old profile storage; never controls this app's rendering.
    legacy_match_particle_palette: bool,
    pub display: Option<String>,
    pub display_choices: Vec<ScreenOption>,
    pub settings: bool,
    /// The Collections draft stays live while Settings is selected in the same panel session.
    draft_session: bool,
    material_preview: Option<egui::TextureHandle>,
    pub tour: Option<Tour>,
    tour_seen: bool,
    /// The small system preview: too small for the tour, however it is asked for.
    pub preview: bool,
    pub focus: bool,
    pub paused: bool,
    pub holiday: HolidayClock,
    train: Option<Box<TrainClock>>,
    train_armed: bool,
    train_camera: Option<TrainCameraRestore>,
    fade_always: bool,
    last_ui_activity: Option<f64>,
    track_press: Option<Pos2>,
    pub editor: bool,
    pub typing: bool,
    message: String,
    export_json: Option<CollectionProposal>,
    diagnostics: Diagnostics,
    pub benchmark: benchmark::Benchmark,
    /// Interactive runs only: captures and tests must not depend on the computer's load.
    pub measure_load: bool,
    /// Refresh rate of the current display, for the FPS target.
    pub refresh_hz: f32,
    /// Nonpersistent pacing experiment, exposed only by the native test host.
    pub experiment_fps: ExperimentFps,
    pub experiment_fps_available: bool,
    save_error: String,
    pending_profile: Option<LocalData>,
    can_save_new: bool,
    retry_failed: bool,
    /// Whether the failed save was an explicit "Save to a new file".
    retry_new_file: bool,
    recovery_notice: bool,
    store: Store,
    persistence_ok: bool,
    overlay_focus: Option<egui::Id>,
}
impl App {
    /// The removed preference cannot disable palette matching in this app.
    /// Keep its original stored value for rollback, so ordinary compatible
    /// profiles do not need an extension journal just for this removed setting.
    pub fn particle_palette_matches(&self) -> bool {
        true
    }

    pub fn new(profile: Option<PathBuf>, configure: bool) -> Result<Self, String> {
        Self::new_with_defaults(profile, configure, false)
    }

    pub fn new_interactive(profile: Option<PathBuf>) -> Result<Self, String> {
        Self::new_with_defaults(profile, false, true)
    }

    fn new_with_defaults(
        profile: Option<PathBuf>,
        configure: bool,
        interactive: bool,
    ) -> Result<Self, String> {
        let store = Store::new(profile)?;
        let (data, message, persistence_ok) = match store.load() {
            Ok(d) => (d, String::new(), true),
            Err(e) => (LocalData::default(), e, false),
        };
        let fresh = data.selected.is_none()
            && data.palette.is_none()
            && data.curves.is_empty()
            && persistence_ok;
        let point_effect = if interactive && fresh && data.point_effect.is_none() {
            PointEffect::ChristmasStar
        } else {
            PointEffect::from_label(data.point_effect.as_deref())
        };
        let mut camera = Camera::default();
        if interactive {
            // Begin Auto in the normal upright Orbit view, not a close chase.
            camera.enable_auto_tracking_from_current();
        }
        camera.initialize_speed(data.speed.unwrap_or(DEFAULT_SPEED));
        let auto_interval_error = match store.auto_interval() {
            Ok(seconds) => {
                camera.set_auto_interval(seconds);
                None
            }
            Err(error) => Some(error),
        };
        let (clock_preferences, clock_preference_error) = match store.clock_preferences() {
            Ok(values) => (values, None),
            Err(error) => (Default::default(), Some(error)),
        };
        let palette = palette_from_profile(data.palette.as_deref()).unwrap_or(if fresh {
            Palette::Garland
        } else {
            Palette::Gold
        });
        let builtins = builtin_formulas()?
            .into_iter()
            .filter_map(|f| Entry::builtin(f).ok())
            .collect::<Vec<_>>();
        if builtins.is_empty() {
            return Err("Built-in collection missing".into());
        }
        // Keep canonical formula indices stable for the renderer and existing profile fallback.
        let christmas_tree_index = builtins
            .iter()
            .position(|e| e.formula.name == "Christmas tree");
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
                    .or_else(|| {
                        builtins
                            .iter()
                            .position(|e| previous_fractal_builtin(f, &e.formula))
                            .map(Selection::Builtin)
                    })
                    .or_else(|| {
                        if !f.is_retired_builtin() {
                            return None;
                        }
                        builtins
                            .iter()
                            .position(|e| e.formula.name == "Heighway dragon")
                            .map(Selection::Builtin)
                    })
            })
            .unwrap_or_else(|| {
                Selection::Builtin(if fresh {
                    christmas_tree_index.unwrap_or(0)
                } else {
                    0
                })
            });
        let entry = match selected {
            Selection::Builtin(i) => &builtins[i],
            Selection::Local(i) => &local[i],
        };
        if entry.formula.is_discrete() && spatial_fractal_zoom(&entry.formula).is_none() {
            camera.view = View::Xy;
        }
        camera.set_tracking_zoom(spatial_fractal_zoom(&entry.formula));
        if entry
            .formula
            .recurrence
            .as_ref()
            .is_some_and(|r| r.kind.spatial())
        {
            camera.phase = if entry
                .formula
                .recurrence
                .as_ref()
                .is_some_and(|r| r.kind == crate::curve::RecurrenceKind::RecursiveNebula)
            {
                4320.
            } else {
                2880.
            };
        }
        Ok(Self {
            current_formula: entry.formula.clone(),
            formula_layout: Default::default(),
            projection_cache: Default::default(),
            draft: entry.formula.clone(),
            curve: entry.curve().clone(),
            builtins,
            christmas_tree_index,
            local,
            selected,
            revision: 1,
            camera,
            auto_interval_error,
            clock_preferences,
            clock_preference_error,
            palette,
            point_effect,
            legacy_match_particle_palette: data.match_particle_palette,
            display: data.display,
            display_choices: Vec::new(),
            settings: false,
            draft_session: configure,
            material_preview: None,
            tour: None,
            tour_seen: store.tour_seen(),
            preview: false,
            focus: false,
            paused: false,
            holiday: HolidayClock::default(),
            train: None,
            train_armed: false,
            train_camera: None,
            fade_always: false,
            last_ui_activity: None,
            track_press: None,
            editor: configure,
            typing: false,
            message,
            export_json: None,
            diagnostics: Diagnostics::default(),
            benchmark: benchmark::Benchmark::default(),
            measure_load: false,
            refresh_hz: 60.,
            experiment_fps: ExperimentFps::Current,
            experiment_fps_available: false,
            save_error: String::new(),
            pending_profile: None,
            can_save_new: false,
            retry_failed: false,
            retry_new_file: false,
            recovery_notice: false,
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
    fn find_formula(&self, formula: &Formula) -> Option<Selection> {
        let at = |list: &[Entry]| list.iter().position(|e| &e.formula == formula);
        at(&self.builtins)
            .map(Selection::Builtin)
            .or_else(|| at(&self.local).map(Selection::Local))
    }
    /// Shows the saved list, which may contain formulas from another window.
    fn adopt_saved(&mut self, curves: Vec<Formula>) {
        if self.local.iter().map(|e| &e.formula).eq(&curves) {
            return;
        }
        let selected = self.entry(self.selected).formula.clone();
        let mut old = std::mem::take(&mut self.local);
        self.local = curves
            .into_iter()
            .filter_map(|f| match old.iter().position(|e| e.formula == f) {
                Some(i) => Some(old.swap_remove(i)),
                None => Entry::new(f).ok(), // already validated by the store
            })
            .collect();
        if let Selection::Local(_) = self.selected {
            self.selected = self
                .local
                .iter()
                .position(|e| e.formula == selected)
                .map(Selection::Local)
                .unwrap_or(Selection::Builtin(0));
        }
    }
    fn update_curve(&mut self, formula: Formula, curve: Arc<Curve>) {
        if self.train_camera.is_some() && formula != self.current_formula {
            // End the station before reframing for the newly selected curve.
            self.finish_train(true);
        }
        if formula.is_discrete()
            && (!self.current_formula.is_discrete()
                || spatial_fractal_zoom(&formula).is_some()
                    != spatial_fractal_zoom(&self.current_formula).is_some())
            && self.camera.follow != Follow::Chase
        {
            self.camera.view = if spatial_fractal_zoom(&formula).is_some() {
                View::Iso
            } else {
                View::Xy
            };
            self.camera.yaw = 0.;
            self.camera.pitch = 0.;
        }
        if formula
            .recurrence
            .as_ref()
            .is_some_and(|r| r.kind.spatial())
            && formula != self.current_formula
        {
            self.camera.phase = if formula
                .recurrence
                .as_ref()
                .is_some_and(|r| r.kind == crate::curve::RecurrenceKind::RecursiveNebula)
            {
                4320.
            } else {
                2880.
            };
        }
        self.curve = curve;
        self.current_formula = formula;
        self.revision = self.revision.wrapping_add(1);
        self.camera.curve_changed();
        self.apply_fractal_tracking_zoom();
    }
    fn apply_fractal_tracking_zoom(&mut self) {
        let tracking_zoom = spatial_fractal_zoom(&self.current_formula);
        self.camera.set_tracking_zoom(tracking_zoom);
        if let Some(zoom) = tracking_zoom {
            if self.camera.follow != Follow::Orbit && !self.camera.auto_tracking() {
                self.camera.capture_zoom(zoom);
            }
        }
    }
    fn cycle_tracking(&mut self) {
        if self.train_camera.is_some() {
            // An explicit camera choice interrupts the scene, never resumes
            // the suspended automatic mode behind the user's choice.
            self.finish_train(false);
        }
        self.camera.cycle_control();
        self.apply_fractal_tracking_zoom();
    }
    /// Double click. The scene must not later undo this explicit choice.
    pub fn reset_camera(&mut self) {
        if self.train_camera.is_some() {
            self.finish_train(false);
        }
        self.camera.reset();
    }
    fn data(&self) -> LocalData {
        LocalData {
            curves: self.local.iter().map(|e| e.formula.clone()).collect(),
            selected: Some(self.entry(self.selected).formula.clone()),
            palette: Some(self.palette.label().into()),
            point_effect: Some(self.point_effect.profile_label().into()),
            match_particle_palette: self.legacy_match_particle_palette,
            speed: Some(self.camera.speed()),
            display: self.display.clone(),
            old_tour_seen: Default::default(),
        }
    }
    fn choose(&mut self, id: Selection, persist: bool) {
        let e = self.entry(id);
        let curve = e.curve().clone();
        let formula = e.formula.clone();
        self.selected = id;
        self.draft = formula.clone();
        self.update_curve(formula, curve);
        self.export_json = None;
        if persist {
            self.remember_settings("choice");
        } else if self.persistence_ok {
            self.message.clear();
        }
    }
    /// First launches only; not repeated once "Don't show again" is ticked, nor
    /// when the profile is unreadable and that choice could not be remembered.
    pub fn start_tour(&mut self) {
        if !self.tour_seen && self.persistence_ok {
            self.tour = Some(Tour::new(true, false));
        }
    }
    fn tour_ui(&mut self, ctx: &egui::Context, targets: &Targets) {
        let Some(tour) = &mut self.tour else { return };
        let out = tour.show(ctx, targets, &self.curve, theme_accent(self.palette));
        if out.close {
            self.tour = None;
        }
        if let Some(seen) = out.remember {
            self.tour_seen = seen;
            if self.store.set_tour_seen(seen).is_err() {
                self.message = "Could not remember the tour choice.".into();
            }
        }
    }
    fn choose_display(&mut self, display: Option<String>) {
        if display != self.display {
            self.display = display;
            self.remember_settings("fullscreen screen");
        }
    }
    fn remember_settings(&mut self, label: &str) {
        if self.persistence_ok {
            let data = self.data();
            if let Some(pending) = &mut self.pending_profile {
                let pending_formula = pending.curves != data.curves;
                if pending_formula || self.retry_new_file {
                    // Retain a failed editor save and the explicitly chosen
                    // new-file recovery mode while other settings change.
                    pending.palette = data.palette.clone();
                    pending.point_effect = data.point_effect.clone();
                    pending.match_particle_palette = data.match_particle_palette;
                    pending.speed = data.speed;
                    pending.display = data.display.clone();
                    if label == "choice" {
                        pending.selected = data.selected.clone();
                    }
                    if !self.can_save_new && !self.retry_new_file {
                        // Not a blocked file (for example, the collection is full):
                        // still remember the settings, without the waiting formula.
                        match self.store.save(&data) {
                            Ok(saved) => {
                                // Keep the waiting edits in step with the new list.
                                pending.curves = merge_curves(
                                    &data.curves,
                                    &saved.curves,
                                    &pending.curves,
                                    pending.selected.as_ref(),
                                );
                                self.adopt_saved(saved.curves);
                            }
                            Err(e) => {
                                self.can_save_new = e.can_recover();
                                self.save_error = e.to_string();
                            }
                        }
                    }
                    self.message = if pending_formula {
                        "Your formula is not saved yet."
                    } else {
                        "Your settings are not saved yet."
                    }
                    .into();
                    return;
                }
            }
            self.message = match self.store.save(&data) {
                Ok(saved) => {
                    self.adopt_saved(saved.curves);
                    self.save_succeeded(false);
                    String::new()
                }
                Err(e) => {
                    self.save_failed(data, &e);
                    format!("Could not remember {label}: {e}")
                }
            };
        } else {
            self.pending_profile = None;
            self.save_error = "Profile could not be read; original file kept".into();
            self.message =
                "Local collection could not be read; original file was not changed.".into();
        }
    }
    fn save_succeeded(&mut self, new_file: bool) {
        self.save_error.clear();
        self.pending_profile = None;
        self.can_save_new = false;
        self.retry_failed = false;
        self.retry_new_file = false;
        self.recovery_notice = new_file;
    }
    /// A first failure of an ordinary save; repeats are handled by `retry_save`.
    fn save_failed(&mut self, data: LocalData, e: &SaveFailure) {
        self.save_error = e.to_string();
        self.pending_profile = Some(data);
        self.can_save_new = e.can_recover();
        self.retry_failed = false;
        self.retry_new_file = false;
    }
    /// Repeats a failed save: to the same file, or to a new one only when the
    /// user explicitly asks for it.
    fn retry_save(&mut self, new_file: bool) {
        let Some(data) = self.pending_profile.clone() else {
            return;
        };
        self.retry_new_file = new_file;
        // Validate the candidate before writing, without discarding the live
        // collection or the protected original if any later step fails.
        if data.curves.iter().any(|f| Entry::new(f.clone()).is_err()) {
            self.message = "Could not validate the settings; nothing was written.".into();
            self.retry_failed = true;
            return;
        }
        let result = if new_file {
            self.store.save_to_new_profile(&data)
        } else {
            self.store.save(&data)
        };
        match result {
            Ok(saved) => {
                self.adopt_saved(saved.curves);
                self.selected = data
                    .selected
                    .as_ref()
                    .and_then(|f| self.find_formula(f))
                    .unwrap_or(Selection::Builtin(0));
                let selection = self.selected;
                let entry = self.entry(selection);
                let formula = entry.formula.clone();
                let curve = entry.curve().clone();
                self.draft = formula.clone();
                if self.current_formula != formula {
                    self.update_curve(formula, curve);
                }
                self.export_json = None;
                if let Some(color) = palette_from_profile(data.palette.as_deref()) {
                    self.palette = color;
                }
                self.point_effect = PointEffect::from_label(data.point_effect.as_deref());
                self.legacy_match_particle_palette = data.match_particle_palette;
                self.camera.set_speed(data.speed.unwrap_or(DEFAULT_SPEED));
                self.display = data.display;
                self.save_succeeded(new_file);
                self.message = if new_file {
                    "Settings saved to a new file."
                } else {
                    "Settings saved."
                }
                .into();
            }
            Err(e) => {
                self.can_save_new = e.can_recover() || new_file;
                self.retry_failed = true;
                self.retry_new_file = new_file;
                self.save_error = e.to_string();
                self.message = format!("Still could not save: {e}");
            }
        }
    }
    pub fn set_adapter(&mut self, name: &str, key: AdapterKey) {
        self.diagnostics.adapter = safe_adapter(name);
        self.diagnostics.adapter_key = key;
    }
    pub fn surface_error(&mut self, label: &'static str) {
        if self.diagnostics.enabled {
            self.diagnostics.render_error = label;
        }
    }
    pub fn reset_present_clock(&mut self) {
        let d = &mut self.diagnostics;
        d.last_present = None;
        d.last_sample = 0.;
        d.intervals = 0;
        d.interval_sum = 0.;
        d.interval_samples.clear();
        d.test_phases.clear();
        d.test_gpu.clear();
        d.test_context.clear();
    }
    pub fn record_cache_update(&mut self, event: Option<(u32, f32, bool)>) {
        if self.diagnostics.enabled {
            if let Some((samples, ms, full)) = event {
                let d = &mut self.diagnostics;
                d.cache_samples += u64::from(samples);
                d.cache_full += u32::from(full);
                d.cache_max_ms = d.cache_max_ms.max(ms);
            }
        }
    }
    /// Close or tracking views present at the display's rate, the ordinary orbit at 30 Hz.
    pub fn full_rate(&self) -> bool {
        self.camera.zoom >= 1.5 || self.camera.follow != Follow::Orbit
    }
    pub fn diagnostics_enabled(&self) -> bool {
        self.diagnostics.enabled
    }
    pub fn record_test_phases(&mut self, prepare_ms: f64, phases: crate::gpu::FramePhases,
                              actual: wgpu::PresentMode, dim: [u32;2]) {
        let d = &mut self.diagnostics;
        if !d.enabled { return; }
        if d.test_phases.len() < 512 {
            d.test_phases.push([prepare_ms, phases.acquire_ms, phases.encode_ms, phases.present_ms]);
        }
        if let Some(gpu) = phases.gpu_scene_ms {
            if d.test_gpu.len() < 512 { d.test_gpu.push(gpu); }
        }
        d.test_context = format!("test={:?} actual={:?} refresh={:.1} size={}x{} blackout={}", self.experiment_fps, actual, self.refresh_hz, dim[0], dim[1], if cfg!(windows) { "native-gdi" } else { "gpu" });
    }
    pub fn record_present(&mut self, elapsed: f64) {
        let target = if self.paused || self.benchmark.active() {
            0.
        } else {
            self.experiment_fps
                .target(self.refresh_hz, self.full_rate())
        };
        let d = &mut self.diagnostics;
        if !d.enabled {
            return;
        }
        if let Some(previous) = d.last_present {
            let interval = elapsed - previous;
            if interval > 0. && interval.is_finite() {
                d.intervals += 1;
                d.interval_sum += interval;
                if d.interval_samples.len() < 512 {
                    d.interval_samples.push(interval);
                }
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
        d.interval_samples.sort_by(f64::total_cmp);
        let n = d.interval_samples.len();
        let p95 = d.interval_samples[(n - 1) * 95 / 100] * 1000.;
        let max = d.interval_samples[n - 1] * 1000.;
        let median = d.interval_samples[n / 2];
        let gaps = d
            .interval_samples
            .iter()
            .filter(|&&dt| dt > median * 1.5)
            .count();
        d.latest = format!(
            "{}{:.1} FPS / {:.1} ms · p95 {:.1} · max {:.1} ({} gaps) | {:?} | zoom {:.2}x | speed {:.2}x",
            if self.paused { "Paused · on-demand redraws · " } else { "" },
            1. / mean,
            mean * 1000.,
            p95,max,gaps,
            self.camera.follow,
            self.camera.zoom,
            self.camera.speed()
        );
        d.latest.push_str(&format!(
            " | cache {} pts, {:.1} ms max ({} full)",
            d.cache_samples, d.cache_max_ms, d.cache_full
        ));
        d.cache_samples = 0;
        d.cache_max_ms = 0.;
        d.cache_full = 0;
        let load = d
            .sampler
            .as_ref()
            .and_then(Sampler::latest)
            .unwrap_or_default();
        let readings = load.describe();
        if !readings.is_empty() {
            d.latest.push_str(" | ");
            d.latest.push_str(&readings);
        }
        d.history.push(Reading {
            fps: (1. / mean) as f32,
            target,
            p95_ms: p95 as f32,
            gaps,
            load,
        });
        // Log only a fixed metric schema, allowlisted adapter characters and safe save stages.
        let line = format!(
            "t={:.1}s {} | GPU {} | surface {} | save {}",
            elapsed,
            d.latest,
            d.adapter,
            d.render_error,
            if self.save_error.is_empty() {
                if self.recovery_notice {
                    "New profile saved by explicit user action; original kept"
                } else {
                    "OK"
                }
            } else {
                self.save_error.as_str()
            }
        );
        let mut line = line;
        if !d.test_phases.is_empty() {
            let mean = |i:usize| d.test_phases.iter().map(|x|x[i]).sum::<f64>() / d.test_phases.len() as f64;
            let p95 = |i:usize| {
                let mut x: Vec<_> = d.test_phases.iter().map(|x| x[i]).collect();
                x.sort_by(f64::total_cmp);
                x[(x.len()-1)*95/100]
            };
            let gpu = if d.test_gpu.is_empty() { "N/A".into() } else {
                format!("{:.2}ms/{}",d.test_gpu.iter().sum::<f64>()/d.test_gpu.len() as f64,d.test_gpu.len())
            };
            line.push_str(&format!(" | {} | phases mean/p95 ms prep {:.2}/{:.2} acquire {:.2}/{:.2} encode {:.2}/{:.2} present {:.2}/{:.2} GPU scene {}", d.test_context,mean(0),p95(0),mean(1),p95(1),mean(2),p95(2),mean(3),p95(3),gpu));
        }
        d.test_phases.clear();
        d.test_gpu.clear();
        d.lines.push_back(line);
        while d.lines.len() > 20 {
            d.lines.pop_front();
        }
        let mut log = d.lines.iter().cloned().collect::<Vec<_>>().join("\n");
        while log.len() > 8192 {
            d.lines.pop_front();
            log = d.lines.iter().cloned().collect::<Vec<_>>().join("\n");
        }
        // Do not retry a denied file every second from the render loop.
        // Toggling diagnostics off/on gives an explicit retry of the same path.
        if d.disk_error.is_empty() {
            if let Err(error) = self.store.write_diagnostics(&log) {
                d.disk_error =
                    format!("{error} — live metrics continue; toggle diagnostics to retry.");
            }
        }
        d.intervals = 0;
        d.interval_sum = 0.;
        d.interval_samples.clear();
        d.last_sample = elapsed;
    }
    pub(crate) fn toggle_diagnostics(&mut self, enabled: bool) {
        let d = &mut self.diagnostics;
        d.enabled = enabled;
        d.last_present = None;
        d.last_sample = 0.;
        d.intervals = 0;
        d.interval_sum = 0.;
        d.interval_samples.clear();
        d.test_phases.clear();
        d.test_gpu.clear();
        d.test_context.clear();
        d.latest.clear();
        d.lines.clear();
        d.render_error = "";
        d.disk_error.clear();
        d.cache_samples = 0;
        d.cache_max_ms = 0.;
        d.cache_full = 0;
        d.history = History::default();
        d.sampler = (enabled && self.measure_load)
            .then(|| Sampler::start(d.adapter_key))
            .flatten();
    }
    /// Problems that the panel must show.
    fn diagnostic_notes(&self) -> Vec<&str> {
        let d = &self.diagnostics;
        let recovered = if self.recovery_notice {
            "New profile saved; original kept."
        } else {
            ""
        };
        [d.render_error, &self.save_error, recovered, &d.disk_error]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect()
    }
    fn choose_palette(&mut self, color: Palette) {
        if self.palette != color {
            self.palette = color;
            self.remember_settings("palette");
        }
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
                self.update_curve(self.draft.clone(), Arc::new(c));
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
        let saved_count = data.curves.len();
        if let Some(pending) = &self.pending_profile {
            // Formulas whose save failed earlier go along with this one.
            data.curves = pending.curves.clone();
        }
        if let Selection::Local(i) = self.selected {
            data.curves[i] = f.clone();
        } else if !data.curves[saved_count..].contains(&f) {
            data.curves.push(f.clone());
        }
        data.selected = Some(f.clone());
        // An explicitly selected new-file recovery remains authoritative
        // until it succeeds, even when Save locally adds another formula.
        let new_file = self.retry_new_file;
        let result = if new_file {
            self.store.save_to_new_profile(&data)
        } else {
            self.store.save(&data)
        };
        let saved = match result {
            Ok(saved) => saved,
            Err(e) => {
                self.save_failed(data, &e);
                self.retry_new_file = new_file;
                self.can_save_new |= new_file;
                self.message = e.to_string();
                return;
            }
        };
        self.adopt_saved(saved.curves);
        self.save_succeeded(new_file);
        // Prefer the user's own copy over an equal built-in one.
        if let Some(i) = self.local.iter().rposition(|e| e.formula == f) {
            self.selected = Selection::Local(i);
        }
        let selected = self.entry(self.selected);
        let curve = if selected.formula == f {
            selected.curve().clone()
        } else {
            entry.curve().clone()
        };
        self.update_curve(entry.formula, curve);
        self.message = if new_file {
            "Saved to a new file on this device."
        } else {
            "Saved on this device."
        }
        .into();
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
        if !self.draft_session {
            self.choose(self.selected, false);
        }
        self.draft_session = true;
        self.editor = true;
        self.settings = false;
        self.typing = false;
    }
    fn open_settings_tab(&mut self) {
        self.editor = false;
        self.settings = true;
        self.typing = false;
    }
    fn close_collection(&mut self) {
        self.editor = false;
        self.settings = false;
        self.typing = false;
        self.draft_session = false;
        self.choose(self.selected, false);
    }
    fn close_menu(&mut self) {
        if self.editor || self.draft_session {
            self.close_collection();
        } else {
            self.settings = false;
            self.typing = false;
        }
    }
    fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        if self.paused {
            self.benchmark.stop("motion paused");
        }
        self.reset_present_clock();
    }

    /// The scene is static while paused. Only UI activity, the remaining Fade
    /// animation, or visible diagnostics need future presents.
    pub fn paused_redraw_delay(
        &self,
        ctx: &egui::Context,
        ui_delay: std::time::Duration,
        recent_input: bool,
    ) -> Option<std::time::Duration> {
        use std::time::Duration;
        let always =
            self.fade_always || self.focus || self.editor || self.settings || self.tour.is_some();
        let now = ctx.input(|i| i.time);
        let fade_at = self.last_ui_activity.map(|t| t + AUTO_FADE_DELAY);
        let visible = always || fade_at.is_none_or(|t| now < t + AUTO_FADE_DURATION);
        let fade = if always {
            None
        } else {
            fade_at.and_then(|t| {
                if now < t {
                    Some(Duration::from_secs_f64(t - now))
                } else if now < t + AUTO_FADE_DURATION {
                    Some(Duration::from_millis(16))
                } else {
                    None
                }
            })
        };
        let diagnostics =
            (self.diagnostics.enabled && visible && !self.focus).then_some(Duration::from_secs(1));
        // The only continuous UI animations while paused are actual panel
        // interaction (e.g. text cursor) and a short hover/tooltip window.
        // An idle egui repaint hint is not permission to redraw a static scene.
        let panel = self.editor || self.settings || self.tour.is_some();
        let requested = (visible && (recent_input || panel) && ui_delay != Duration::MAX)
            .then_some(ui_delay.max(Duration::from_millis(33)));
        let holiday = (self.curve.xy_upright && !self.focus)
            .then(|| self.holiday.paused_redraw_delay())
            .flatten();
        let train = (self.train.is_some() && !self.focus).then_some(Duration::from_secs(1));
        [fade, diagnostics, requested, holiday, train]
            .into_iter()
            .flatten()
            .min()
    }

    pub fn wake_ui(&mut self) {
        self.last_ui_activity = None;
    }
    pub fn shortcut(&mut self, key: egui::Key) {
        if self.typing {
            return;
        }
        match key {
            egui::Key::F => self.focus = !self.focus,
            egui::Key::G => self.cycle_tracking(),
            egui::Key::Space if !self.editor && !self.preview => self.toggle_pause(),
            _ => {}
        }
    }
    pub fn native_shortcut(&mut self, ctx: &egui::Context, key: egui::Key) {
        if self.typing {
            return;
        }
        if key == egui::Key::F {
            self.last_ui_activity = None;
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
        visual.widgets.inactive.bg_fill = CONTROL_BG;
        visual.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        visual.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        visual.widgets.hovered.bg_fill = Color32::from_rgb(45, 52, 59);
        visual.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, MUTED);
        visual.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
        visual.widgets.active.bg_fill = Color32::from_rgb(45, 52, 59);
        visual.widgets.active.bg_stroke = Stroke::new(1.0_f32, TEXT);
        visual.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
        visual.extreme_bg_color = INPUT_BG;
        visual.selection.bg_fill = selected_fill(NEUTRAL_ACCENT);
        visual.selection.stroke = Stroke::new(1.0_f32, NEUTRAL_ACCENT);
        visual.window_stroke = Stroke::new(1.0_f32, BORDER);
        ctx.set_visuals(visual);
    }
    fn overlay_opacity(&mut self, ctx: &egui::Context) -> f32 {
        if self.fade_always || self.focus || self.editor || self.settings || self.tour.is_some() {
            self.last_ui_activity = None;
            return 1.;
        }
        let (now, active) = ctx.input(|i| {
            (
                i.time,
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::PointerMoved(_)
                            | egui::Event::PointerButton { .. }
                            | egui::Event::Scroll(_)
                            | egui::Event::Zoom(_)
                            | egui::Event::Key { .. }
                    )
                }),
            )
        });
        let last = self.last_ui_activity.get_or_insert(now);
        if active || now < *last {
            *last = now;
        }
        let progress = ((now - *last - AUTO_FADE_DELAY) / AUTO_FADE_DURATION).clamp(0., 1.);
        (1. - progress) as f32
    }
    fn clock_enabled(&self) -> bool {
        self.curve.xy_upright
            && self
                .clock_preferences
                .get(self.palette.label())
                .or_else(|| {
                    // Preserve the retired Gap clock choice without rewriting it.
                    // An explicit Corona choice, including false, takes precedence.
                    if self.palette == Palette::ElectricCorona {
                        self.clock_preferences.get("Electric Gap")
                    } else {
                        None
                    }
                })
                .copied()
                .unwrap_or(self.palette == Palette::Garland)
    }
    fn choose_clock(&mut self, palette: Palette, visible: bool) {
        self.clock_preferences
            .insert(palette.label().into(), visible);
        self.clock_preference_error = if self.persistence_ok {
            match self.store.set_clock_preference(palette.label(), visible) {
                Ok(values) => {
                    self.clock_preferences = values;
                    None
                }
                Err(error) => Some(format!("Clock choice not saved: {error}")),
            }
        } else {
            Some("Clock choice not saved: profile unavailable; session only.".into())
        };
    }
    fn train_map(&self) -> bool {
        matches!(self.selected, Selection::Builtin(i)
            if self.builtins[i].formula.name == "Sin-Cos Map"
                && self.current_formula == self.builtins[i].formula)
    }
    fn train_pose(&self) -> bool {
        self.train_map() && self.camera.flat_yz()
    }
    fn train_armed(&self) -> bool {
        self.train_armed
    }
    fn choose_train_clock(&mut self, visible: bool) {
        if visible {
            self.train_armed = true;
            self.train = None;
        } else {
            self.finish_train(true);
        }
    }

    fn lock_train_camera(&mut self) {
        if self.train_camera.is_some() {
            return;
        }
        self.train_camera = Some(TrainCameraRestore {
            follow: self.camera.follow,
            zoom: self.camera.zoom,
            auto: self.camera.auto_tracking(),
        });
        // A flat YZ Center view follows the moving point and slides the
        // platform. Orbit has a fixed target; the flat view does not rotate.
        if self.camera.follow != Follow::Orbit {
            self.camera.set_follow(Follow::Orbit);
        } else if self.camera.auto_tracking() {
            self.camera.cancel_auto_pipeline();
        }
    }

    fn finish_train(&mut self, restore: bool) {
        self.train_armed = false;
        self.train = None;
        if let Some(previous) = self.train_camera.take() {
            if restore && self.camera.flat_yz() && self.camera.follow == Follow::Orbit {
                if previous.follow != Follow::Orbit {
                    self.camera.set_follow(previous.follow);
                    self.camera.capture_zoom(previous.zoom);
                }
                if previous.auto {
                    self.camera.enable_auto_tracking_from_current();
                }
            }
        }
    }

    // Session-local trigger, not a persistent true value. When enabled
    // before entering YZ, the one-shot starts on first eligible entry.
    // Leaving an already displayed station or the collection cancels it.
    fn maintain_train(&mut self) -> bool {
        if !self.train_armed && self.train.is_none() {
            return false;
        }
        if !self.train_map() {
            self.finish_train(true);
            return false;
        }
        if !self.camera.flat_yz()
            || (self.train_camera.is_some() && self.camera.follow != Follow::Orbit)
        {
            if self.train.is_some() || self.train_camera.is_some() {
                self.finish_train(false);
            }
            return false;
        }
        if self.train_armed && self.train.is_none() {
            let mut train = Box::<TrainClock>::default();
            train.start();
            self.train = Some(train);
        } else if !self.train_armed
            && self
                .train
                .as_ref()
                .is_some_and(|t| !t.preview_active() && !t.capture)
        {
            self.finish_train(true);
        }
        if self
            .train
            .as_ref()
            .is_some_and(|train| self.train_armed || train.preview_active())
        {
            self.lock_train_camera();
        }
        self.train.is_some()
    }

    pub fn update_train_capture(&mut self, time: LocalTime, age: Option<f32>) {
        if age.is_some() && self.train_pose() {
            self.train
                .get_or_insert_with(Box::default)
                .sample_capture(time, age);
        } else if self.maintain_train() {
            self.train.as_mut().unwrap().sample_capture(time, age);
        }
    }

    fn paint_train(&mut self, ctx: &egui::Context) {
        if !self.maintain_train() {
            return;
        }
        let train = self.train.as_mut().unwrap();
        if train.tick(ctx.input(|i| i.time), self.paused)
            || (!self.train_armed && !train.preview_active() && !train.capture)
        {
            self.finish_train(true);
            return;
        }
        if self.focus {
            return;
        }
        if let Some((time, age)) = train.presented() {
            // The canonical flat map lies in XY. Its YZ projection is a
            // horizontal world-space segment; use the exact camera scale
            // and current Center target, not a separately drawn platform.
            let (lo, hi, z) = *train.bounds.get_or_insert_with(|| {
                self.curve.points.iter().fold(
                    (f32::INFINITY, f32::NEG_INFINITY, self.curve.points[0].z),
                    |(lo, hi, z), p| (lo.min(p.y), hi.max(p.y), z),
                )
            });
            let screen = ctx.screen_rect();
            let scale = screen.width().min(screen.height()) * self.camera.zoom / (2. * 3.65);
            let target = self
                .camera
                .center_target(self.curve.track(self.camera.phase));
            let x = screen.center().x;
            let y = screen.center().y - (z - target.z) * scale;
            let platform = Rect::from_min_max(
                Pos2::new(x + (lo - target.y) * scale, y),
                Pos2::new(x + (hi - target.y) * scale, y),
            );
            train.artwork.paint(ctx, platform, time, age);
        }
    }
    pub fn holiday_eligible(&self) -> bool {
        self.curve.xy_upright && self.palette == Palette::Garland
    }
    pub fn update_holiday_live(&mut self, now: std::time::Instant) -> bool {
        let clock = self.clock_enabled();
        let watch = !self.focus && (clock || self.holiday_eligible());
        let holiday_changed = self.holiday.update_live(now, watch, clock && !self.focus);
        let train_changed = if self.maintain_train() {
            self.train.as_mut().unwrap().sample_live(now)
        } else {
            false
        };
        holiday_changed || train_changed
    }
    pub fn update_holiday_capture(&mut self, time: LocalTime, preview: bool) {
        self.holiday.update_capture(
            time,
            self.curve.xy_upright,
            preview && self.curve.xy_upright,
        );
    }
    pub fn ui(&mut self, ctx: &egui::Context) {
        self.ui_without_train(ctx);
        self.paint_train(ctx);
    }

    // Only the station scene needs to resolve a pending native shortcut
    // between UI input and its scene overlay. Ordinary UI ordering is intact.
    pub fn station_shortcut_context(&self) -> bool {
        self.train_map()
    }
    pub fn ui_with_station_shortcuts(
        &mut self,
        ctx: &egui::Context,
        shortcuts: &mut Vec<egui::Key>,
    ) {
        self.ui_without_train(ctx);
        for key in shortcuts.drain(..) {
            self.native_shortcut(ctx, key);
        }
        self.paint_train(ctx);
    }

    fn ui_without_train(&mut self, ctx: &egui::Context) {
        self.ui_controls(ctx);
        let show_clock = self.clock_enabled();
        self.holiday.update_presentation(
            ctx.input(|i| i.time),
            self.curve.xy_upright,
            self.holiday_eligible(),
            show_clock,
            !self.focus,
            self.paused,
        );
        if self.holiday.active() || self.holiday.greeting_age().is_some() {
            self.holiday.paint(ctx, self.palette);
        }
    }
    fn ui_controls(&mut self, ctx: &egui::Context) {
        self.typing = false;
        // If this frame does not draw the Track control, forget its old press.
        let previous_track_press = self.track_press.take();
        let opacity = self.overlay_opacity(ctx);
        // Auto at rest has no overlays, widgets or hit targets. Keep the
        // scene mode unchanged; real input wakes the UI before it is built.
        if opacity == 0. {
            return;
        }
        let screen = ctx.screen_rect();
        let width = screen.width();
        let height = screen.height();
        if self.focus {
            // The one dimmed, clickable Fade control always remains available.
            // Hidden diagnostics do not allocate/lay out their text or graphs.
            self.fade_control(ctx, bottom_layout(screen, None).fade, opacity);
            return;
        }
        let accent = theme_accent(self.palette);
        // Update style only when the visible palette changes. Hidden/idle
        // rendering and the GPU material never visit or depend on this style.
        if ctx.style().visuals.selection.stroke.color != accent {
            ctx.style_mut(|style| {
                style.visuals.selection.bg_fill = selected_fill(accent);
                style.visuals.selection.stroke = Stroke::new(1.0_f32, accent);
            });
        }
        let wanted = self.diagnostics.enabled.then(|| {
            self.diagnostics.history.height_for_width(
                self.diagnostic_notes().len(),
                diagnostic_width(screen, true),
            )
        });
        let bottom = bottom_layout(screen, wanted);
        if (self.settings || self.editor) && height < 360. {
            // Keep the short panel scrollable. When there is enough width,
            // panel_geometry leaves a separate left rail for the scene controls.
            if self.editor {
                self.collection_ui(ctx, screen, bottom.menu_bottom);
            } else {
                self.settings_ui(ctx, screen, bottom.menu_bottom);
            }
            if compact_control_rail(screen) {
                self.track_control(ctx, bottom.track, opacity, previous_track_press);
                self.fade_control(ctx, bottom.fade, opacity);
            }
            return;
        }
        // The same single button toggles the current tabbed panel.
        let overlay = self.palette.color();
        self.menu_control(ctx, screen, overlay, opacity);
        let formula_at = Pos2::new(width * 0.04, height.mul_add(0.06, 0.).max(42.));
        let mut formula_rect = Rect::from_min_size(formula_at, Vec2::ZERO);
        if self.editor {
            self.collection_ui(ctx, screen, bottom.menu_bottom);
        } else {
            // Formula and menu icons share the curve color; Garland uses the same
            // representative green as the projections.
            let overlay = self.palette.color();
            // The formula makes room for the menu, and for the tour card that
            // opens in the same place to introduce it.
            let tour_at_settings = self.tour.as_ref().is_some_and(|t| t.step == 3);
            if !self.settings && !tour_at_settings {
                let area = egui::Area::new(egui::Id::new("formula"))
                    .fixed_pos(formula_at)
                    .show(ctx, |ui| {
                        if opacity < 1. {
                            ui.set_opacity(opacity);
                        }
                        let max =
                            Vec2::new((width * 0.20).clamp(72., 290.), (height * 0.27).max(70.));
                        if self
                            .formula_layout
                            .widget(ui, &self.current_formula, max, overlay)
                            .clicked()
                        {
                            self.open_collection();
                        }
                    });
                formula_rect = area.response.rect;
            }
            if self.settings && !self.editor {
                self.settings_ui(ctx, screen, bottom.menu_bottom);
            }
        }
        // Track and Fade are shared scene controls, not children of the
        // Settings/Formula branch. Collections must not remove them.
        self.track_control(ctx, bottom.track, opacity, previous_track_press);
        self.fade_control(ctx, bottom.fade, opacity);
        if self.focus {
            return;
        }
        if self.tour.is_some() && !self.editor && !self.settings {
            let targets = Targets {
                formula: formula_rect,
                controls: bottom.track.union(bottom.fade),
                controls_top: bottom.track.top(),
                settings: Rect::from_min_size(
                    Pos2::new(width * 0.04, height * 0.02),
                    Vec2::splat(30.),
                ),
            };
            self.tour_ui(ctx, &targets);
        }
        let head = self.curve.preview_point(self.camera.phase);
        egui::Area::new(egui::Id::new("projections"))
            .fixed_pos(Pos2::new(width * 0.80, height * 0.04))
            .show(ctx, |ui| {
                if opacity < 1. {
                    ui.set_opacity(opacity);
                }
                let w = (width * 0.15).max(42.);
                let h = (height * 0.27).max(30.);
                for (i, side) in View::SIDES.into_iter().enumerate() {
                    let view = self.camera.side_view(side);
                    if projection(
                        ui,
                        &self.curve,
                        view,
                        w,
                        h,
                        self.palette.color(),
                        true,
                        &mut self.projection_cache[i],
                        self.revision,
                        head,
                    ) {
                        self.camera.choose_projection(side);
                    }
                }
            });
        if self.diagnostics.enabled && bottom.graphs {
            let rect = bottom.diagnostics;
            let size = screen.size() * ctx.pixels_per_point();
            let line = format!(
                "{:?} | zoom {:.2}x | speed {:.2}x | {} | {:.0}x{:.0}",
                self.camera.follow,
                self.camera.zoom,
                self.camera.speed(),
                self.diagnostics.adapter.replace("(R)", ""),
                size.x,
                size.y
            );
            egui::Area::new(egui::Id::new("diagnostics-overlay"))
                .fixed_pos(rect.min)
                .show(ctx, |ui| {
                    if opacity < 1. {
                        ui.set_opacity(opacity);
                    }
                    load_panel::draw(
                        ui,
                        rect,
                        &self.diagnostics.history,
                        self.palette.color(),
                        &line,
                        &self.diagnostic_notes(),
                        opacity == 1.,
                    );
                });
        } else if self.diagnostics.enabled {
            let d = &self.diagnostics;
            let rect = bottom.diagnostics;
            egui::Area::new(egui::Id::new("diagnostics-overlay"))
                .fixed_pos(rect.min)
                .show(ctx, |ui| {
                    if opacity < 1. {
                        ui.set_opacity(opacity);
                    }
                    let (r, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
                    ui.painter().rect_filled(r, 6., PANEL);
                    let inner = r.shrink(5.);
                    ui.allocate_ui_at_rect(inner, |ui| {
                        ui.set_clip_rect(inner);
                        ui.set_width(inner.width().max(1.));
                        egui::ScrollArea::vertical()
                            .id_source("diagnostics-scroll")
                            .max_height(inner.height().max(1.))
                            .show(ui, |ui| {
                                ui.set_max_width(inner.width().max(1.));
                                let label = |ui: &mut egui::Ui, text: &str| {
                                    ui.label(RichText::new(text).size(12.5));
                                };
                                label(
                                    ui,
                                    if d.latest.is_empty() {
                                        "Measuring frame intervals…"
                                    } else {
                                        &d.latest
                                    },
                                );
                                label(ui, &format!("GPU: {}", d.adapter));
                                for note in self.diagnostic_notes() {
                                    label(ui, note);
                                }
                            });
                    });
                });
        }
    }
    fn menu_control(&mut self, ctx: &egui::Context, screen: Rect, overlay: Color32, opacity: f32) {
        egui::Area::new(egui::Id::new("menu-toggle"))
            .fixed_pos(Pos2::new(screen.width() * 0.04, screen.height() * 0.02))
            .show(ctx, |ui| {
                let (r, response) = ui.allocate_exact_size(Vec2::splat(30.), Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::Button,
                        self.editor || self.settings,
                        "Menu",
                    )
                });
                let color = overlay_tint(
                    if self.editor || self.settings || response.hovered() || response.has_focus() {
                        TEXT
                    } else {
                        overlay
                    },
                    opacity,
                );
                let c = r.center();
                let stroke = Stroke::new(1.3_f32, color);
                for y in [-5., 0., 5.] {
                    ui.painter()
                        .line_segment([c + Vec2::new(-8., y), c + Vec2::new(8., y)], stroke);
                }
                if response.has_focus() {
                    ui.painter()
                        .rect_stroke(r.shrink(1.), 4., Stroke::new(0.9_f32, color));
                }
                if response.on_hover_text("Menu").clicked() {
                    if self.editor || self.settings {
                        self.close_menu();
                    } else {
                        self.open_collection();
                    }
                }
            });
    }
    fn track_control(
        &mut self,
        ctx: &egui::Context,
        rect: Rect,
        opacity: f32,
        previous_track_press: Option<Pos2>,
    ) {
        egui::Area::new(egui::Id::new("follow"))
            .fixed_pos(rect.min)
            .show(ctx, |ui| {
                let auto = self.camera.auto_tracking();
                let title = if auto {
                    "Auto track · return to orbit (G)"
                } else {
                    match self.camera.follow {
                        Follow::Orbit => "Track point (G)",
                        Follow::Center => "Chase point (G)",
                        Follow::Chase => "Auto track (G)",
                    }
                };
                let (r, response) = ui.allocate_exact_size(Vec2::splat(30.), Sense::click());
                let active = auto || self.camera.follow != Follow::Orbit;
                let highlighted = response.hovered() || response.has_focus();
                response.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::Button, active, title)
                });
                let color = overlay_tint(
                    track_control_color(self.palette, self.camera.follow, highlighted),
                    opacity,
                );
                let painter = ui.painter();
                let c = r.center();
                painter.circle_stroke(
                    c,
                    9.,
                    Stroke::new(if active { 2.0_f32 } else { 1.3 }, color),
                );
                // A tracked point has four reticle marks, not only a stronger color.
                // Hover/keyboard focus is an independent rounded-square outline.
                if active {
                    for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
                        painter
                            .line_segment([c + d * 9.5, c + d * 12.5], Stroke::new(1.5_f32, color));
                    }
                }
                if highlighted {
                    painter.rect_stroke(r.shrink(1.), 4., Stroke::new(0.9_f32, color));
                }
                ui.painter().circle_filled(r.center(), 3., color);
                if auto {
                    paint_auto_badge(painter, c, color);
                }
                let response = response.on_hover_text(title);
                let (count, pending) = track_activations(&response, previous_track_press);
                self.track_press = pending;
                for _ in 0..count {
                    self.cycle_tracking();
                }
            });
    }
    fn fade_control(&mut self, ctx: &egui::Context, rect: Rect, opacity: f32) {
        let hidden = self.focus;
        let mut clicked = false;
        egui::Area::new(egui::Id::new("fade-control"))
            .fixed_pos(rect.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (r, response) = ui.allocate_exact_size(rect.size(), Sense::click());
                let title = if hidden {
                    "Show interface always (F restores previous mode)"
                } else if self.fade_always {
                    "Interface Always — click for Auto"
                } else {
                    "Interface Auto — click to hide (F)"
                };
                response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, title));
                let color = overlay_tint(
                    fade_control_color(
                        self.palette,
                        hidden,
                        response.hovered(),
                        response.has_focus(),
                    ),
                    if hidden { 1. } else { opacity },
                );
                let c = r.center();
                let stroke = Stroke::new(1.1_f32, color);
                let paint = ui.painter();
                paint.circle_stroke(c, 9., stroke);
                paint.add(egui::Shape::line(
                    vec![
                        c + Vec2::new(-6., 0.),
                        c + Vec2::new(-3., -3.),
                        c + Vec2::new(0., -4.),
                        c + Vec2::new(3., -3.),
                        c + Vec2::new(6., 0.),
                        c + Vec2::new(3., 3.),
                        c + Vec2::new(0., 4.),
                        c + Vec2::new(-3., 3.),
                        c + Vec2::new(-6., 0.),
                    ],
                    stroke,
                ));
                paint.circle_filled(c, 1.8, color);
                if !hidden {
                    if self.fade_always {
                        paint.circle_filled(c + Vec2::new(8., -8.), 1.7, color);
                    } else {
                        paint_auto_badge(paint, c, color);
                    }
                }
                clicked = if hidden {
                    response.clicked()
                } else {
                    response.on_hover_text(title).clicked()
                };
            });
        if clicked {
            if hidden {
                self.native_shortcut(ctx, egui::Key::F);
                if !self.focus {
                    self.fade_always = true;
                }
            } else if self.fade_always {
                self.fade_always = false;
            } else {
                self.native_shortcut(ctx, egui::Key::F);
            }
            self.last_ui_activity = Some(ctx.input(|i| i.time));
        }
    }
    fn settings_ui(&mut self, ctx: &egui::Context, screen: Rect, menu_bottom: f32) {
        let (position, w, max_height) = panel_geometry(screen, menu_bottom);
        let texture = self
            .material_preview
            .get_or_insert_with(|| {
                ctx.load_texture(
                    "palette-material-preview",
                    material_atlas_image(),
                    egui::TextureOptions::LINEAR,
                )
            })
            .id();
        let mut action = None;
        let mut chosen = None;
        let mut chosen_palette = None;
        let mut speed = self.camera.speed();
        let mut speed_commit = false;
        let mut auto_interval = self.camera.auto_interval();
        let mut auto_interval_commit = false;
        let clock_palette = self.palette;
        let mut show_clock = self.clock_enabled();
        let mut clock_commit = false;
        let is_train_map = self.train_map();
        let mut train_clock = is_train_map && self.train_armed();
        let mut train_commit = false;
        let mut train_preview = false;
        let mut diagnostic_enabled = self.diagnostics.enabled;
        let mut experiment_fps = self.experiment_fps;
        let mut display = self.display.clone();
        let mut donate = false;
        let mut project = false;
        let mut tour = false;
        let mut new_year = false;
        let mut retry = None;
        let frame = egui::Frame::none()
            .fill(PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .rounding(12.)
            .inner_margin(16.);
        egui::Area::new(egui::Id::new("tabbed-menu-panel"))
            .order(egui::Order::Foreground)
            .fixed_pos(position)
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.set_width(w);
                    ui.spacing_mut().item_spacing = Vec2::new(8., 8.);
                    action = panel_tab_header(ui, w, true);
                    egui::ScrollArea::vertical()
                        .id_source("settings-scroll")
                        .auto_shrink([false, true])
                        .max_height((max_height - 52.).max(12.))
                        .show(ui, |ui| {
                            let w = ui.available_width().min(w);
                            ui.set_width(w);
                            if !self.persistence_ok || !self.save_error.is_empty() {
                                retry = self.save_problem_ui(ui);
                                ui.add_space(4.);
                            } else if !self.message.is_empty() {
                                ui.label(RichText::new(&self.message).color(ui_accent(ui)));
                            }
                            ui.add_space(4.);
                            ui.label(RichText::new("Point effect").size(15.).strong());
                            for row in PointEffect::ALL.chunks(2) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.;
                                    let size = Vec2::new((w - 8.) / 2., 40.);
                                    for effect in row.iter().copied() {
                                        if effect_segment(
                                            ui,
                                            effect,
                                            self.point_effect == effect,
                                            size,
                                        ) {
                                            chosen = Some(effect);
                                        }
                                    }
                                });
                            }
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Palette").size(15.).strong());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(palette_name(self.palette))
                                                .color(ui_accent(ui)),
                                        );
                                    },
                                );
                            });
                            ui.label(RichText::new("Base colors").color(MUTED));
                            let simple_columns = if w >= 390. {
                                8
                            } else if w >= 180. {
                                4
                            } else {
                                2
                            };
                            let simple_width =
                                (w - 4. * (simple_columns - 1) as f32) / simple_columns as f32;
                            for row in SIMPLE_PALETTES.chunks(simple_columns) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.;
                                    for &color in row {
                                        if swatch(
                                            ui,
                                            color,
                                            palette_name(color),
                                            self.palette == color,
                                            simple_width,
                                            None,
                                        ) {
                                            chosen_palette = Some(color);
                                        }
                                    }
                                });
                            }
                            let material_columns = if w >= 390. {
                                9
                            } else if w >= 180. {
                                4
                            } else {
                                2
                            };
                            let material_width =
                                (w - 4. * (material_columns - 1) as f32) / material_columns as f32;
                            // The atlas remains in its original material order;
                            // move only the two final swatches to a separate bottom row.
                            for (label, palettes, offset, special_row) in [
                                (
                                    "Materials",
                                    &MATERIAL_PALETTES[..MATERIAL_PALETTES.len() - 1],
                                    0,
                                    false,
                                ),
                                (
                                    "Elements & celebration",
                                    &ELEMENT_PALETTES[..ELEMENT_PALETTES.len() - 1],
                                    MATERIAL_PALETTES.len(),
                                    true,
                                ),
                            ] {
                                ui.scope(|ui| {
                                    ui.spacing_mut().item_spacing.y = 4.;
                                    ui.label(RichText::new(label).color(MUTED));
                                    // Keep the eight retained element swatches together.
                                    let columns = material_columns.min(8);
                                    for (row_index, row) in palettes.chunks(columns).enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.;
                                            for (i, &color) in row.iter().enumerate() {
                                                if swatch(
                                                    ui,
                                                    color,
                                                    swatch_label(color),
                                                    self.palette == color,
                                                    material_width,
                                                    Some((
                                                        texture,
                                                        offset
                                                            + row_index * material_columns
                                                            + i,
                                                    )),
                                                ) {
                                                    chosen_palette = Some(color);
                                                }
                                            }
                                        });
                                    }
                                    if special_row {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.;
                                            for (color, index) in [
                                                (Palette::YellowArrow, MATERIAL_PALETTES.len() - 1),
                                                (Palette::Garland, 17),
                                            ] {
                                                if swatch(
                                                    ui,
                                                    color,
                                                    swatch_label(color),
                                                    self.palette == color,
                                                    material_width,
                                                    Some((texture, index)),
                                                ) {
                                                    chosen_palette = Some(color);
                                                }
                                            }
                                        });
                                    }
                                });
                            }
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Movement speed").size(15.).strong());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| ui.label(format!("{speed:.2}×")),
                                );
                            });
                            ui.scope(|ui| {
                                ui.spacing_mut().slider_width = w;
                                ui.spacing_mut().item_spacing.y = 0.;
                                let accent = ui_accent(ui);
                                ui.visuals_mut().selection.bg_fill = accent;
                                let slider = ui.add(
                                    egui::Slider::new(
                                        &mut speed,
                                        crate::camera::MIN_SPEED..=crate::camera::MAX_SPEED,
                                    )
                                    .step_by(0.05)
                                    .show_value(false)
                                    .trailing_fill(true),
                                );
                                // The visible label is a separate widget, so name the slider.
                                slider.widget_info(|| {
                                    egui::WidgetInfo::slider(f64::from(speed), "Movement speed")
                                });
                                speed_commit = slider.drag_stopped()
                                    || (slider.changed() && !slider.dragged());
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Slower").size(11.5).color(MUTED));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| ui.label(RichText::new("Faster").size(11.5).color(MUTED)),
                                );
                            });
                            ui.add_space(6.);
                            ui.horizontal(|ui| {
                                ui.label("Auto camera interval");
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| ui.label(format!("{auto_interval} s")),
                                );
                            });
                            ui.scope(|ui| {
                                ui.spacing_mut().slider_width = w;
                                ui.spacing_mut().item_spacing.y = 0.;
                                let accent = ui_accent(ui);
                                ui.visuals_mut().selection.bg_fill = accent;
                                let slider = ui.add(
                                    egui::Slider::new(
                                        &mut auto_interval,
                                        crate::camera::MIN_AUTO_INTERVAL
                                            ..=crate::camera::MAX_AUTO_INTERVAL,
                                    )
                                    .step_by(5.)
                                    .show_value(false)
                                    .trailing_fill(true),
                                );
                                slider.widget_info(|| {
                                    egui::WidgetInfo::slider(
                                        f64::from(auto_interval),
                                        "Auto camera interval (seconds)",
                                    )
                                });
                                auto_interval_commit = slider.drag_stopped()
                                    || (slider.changed() && !slider.dragged());
                                #[cfg(test)]
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(
                                        egui::Id::new("test-auto-interval-rect"),
                                        slider.rect,
                                    );
                                    d.insert_temp(
                                        egui::Id::new("test-auto-interval-clip"),
                                        ui.clip_rect(),
                                    );
                                });
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("5 s").size(11.5).color(MUTED));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| ui.label(RichText::new("60 s").size(11.5).color(MUTED)),
                                );
                            });
                            if let Some(error) = &self.auto_interval_error {
                                ui.label(RichText::new(error).size(11.5).color(ui_accent(ui)));
                            }
                            if self.curve.xy_upright {
                                ui.separator();
                                ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0_f32, MUTED);
                                clock_commit = ui.checkbox(&mut show_clock, "Show clock").changed();
                                if let Some(error) = &self.clock_preference_error {
                                    ui.label(RichText::new(error).size(11.5).color(ui_accent(ui)));
                                }
                            }
                            if is_train_map {
                                ui.separator();
                                ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0_f32, MUTED);
                                train_commit = ui.checkbox(&mut train_clock, "Show clock").changed();
                                if !self.train_pose() {
                                    ui.label(RichText::new("Choose YZ for the station clock.").size(11.5).color(MUTED));
                                }
                            }
                            ui.separator();
                            egui::CollapsingHeader::new("Advanced")
                                .id_source("settings-advanced")
                                .default_open(diagnostic_enabled)
                                .show(ui, |ui| {
                                    ui.label("Show on");
                                    let selected = match display.as_deref() {
                                        None => "Largest screen (automatic)".to_owned(),
                                        Some(key) => self
                                            .display_choices
                                            .iter()
                                            .find(|d| d.key == key)
                                            .map(|d| d.label.clone())
                                            .unwrap_or_else(|| {
                                                "Not connected – using largest".into()
                                            }),
                                    };
                                    ui.spacing_mut().interact_size.y = 28.;
                                    egui::ComboBox::from_id_source("fullscreen-screen")
                                        .width(ui.available_width())
                                        .wrap(true)
                                        .selected_text(selected)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut display,
                                                None,
                                                "Largest screen (automatic)",
                                            );
                                            for option in &self.display_choices {
                                                ui.selectable_value(
                                                    &mut display,
                                                    Some(option.key.clone()),
                                                    &option.label,
                                                );
                                            }
                                        });
                                    ui.label(
                                        RichText::new(
                                            "Changes the next time the screensaver starts.",
                                        )
                                        .size(11.5)
                                        .color(MUTED),
                                    );
                                    ui.add_space(6.);
                                    // An unticked box needs a visible outline on the dark panel.
                                    ui.visuals_mut().widgets.inactive.bg_stroke =
                                        Stroke::new(1.0_f32, MUTED);
                                    ui.separator();
                                    if self.experiment_fps_available {
                                        frame_rate_ui(
                                            ui,
                                            &mut experiment_fps,
                                            self.benchmark.active(),
                                        );
                                    }
                                    max_fps_ui(ui, &mut self.benchmark, self.paused, experiment_fps.test_present_mode().is_some());
                                    if self.curve.xy_upright {
                                        let now = ui.input(|i| i.time);
                                        let label = if self.holiday.preview_active(now) {
                                            "Stop New Year preview"
                                        } else {
                                            "Preview New Year"
                                        };
                                        new_year = ui
                                            .button(label)
                                            .on_hover_text("Two-second countdown and one-minute celebration; system time is unchanged")
                                            .clicked();
                                    }
                                    if self.train_pose() {
                                        let label = if self.train.as_ref().is_some_and(|t| t.preview_active()) {
                                            "Stop train preview"
                                        } else {
                                            "Preview train"
                                        };
                                        train_preview = ui.add_enabled(!self.train_armed(), egui::Button::new(label))
                                            .on_hover_text("Preview the station scene without changing the clock switch.")
                                            .clicked();
                                    }
                                    ui.separator();
                                    ui.checkbox(&mut diagnostic_enabled, "Show diagnostics");
                                });
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.;
                                let group_width = if self.preview { 236. } else { 340. };
                                if w > group_width {
                                    ui.add_space((w - group_width) / 2.);
                                }
                                let accent = ui_accent(ui);
                                let link = |text: &str| {
                                    egui::Button::new(RichText::new(text).color(accent))
                                };
                                if !self.preview {
                                    tour = ui.add_sized([96., 30.], link("Show tour")).clicked();
                                }
                                project = ui
                                    .add_sized([82., 30.], link("GitHub"))
                                    .on_hover_text("Opens your browser")
                                    .clicked();
                                donate = ui
                                    .add_sized([146., 30.], link("Donate via PayPal"))
                                    .on_hover_text("Opens your browser")
                                    .clicked();
                            });
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new(BUILD_LABEL).size(12.).color(MUTED))
                                    .on_hover_text(BUILD_REVISION);
                            });
                        });
                });
            });
        if let Some(effect) = chosen {
            self.choose_point_effect(effect);
        }
        if let Some(color) = chosen_palette {
            self.choose_palette(color);
        }
        if self.camera.speed() != speed {
            self.camera.set_speed(speed);
        }
        if speed_commit {
            self.remember_settings("speed");
        }
        if self.camera.auto_interval() != auto_interval {
            self.camera.set_auto_interval(auto_interval);
        }
        if auto_interval_commit {
            self.auto_interval_error = if self.persistence_ok {
                self.store
                    .set_auto_interval(auto_interval)
                    .err()
                    .map(|e| format!("Auto camera interval not saved: {e}"))
            } else {
                Some("Auto camera interval not saved: profile unavailable; session only.".into())
            };
        }
        if clock_commit {
            self.choose_clock(clock_palette, show_clock);
        }
        if train_commit {
            self.choose_train_clock(train_clock);
            if train_clock && self.train_pose() {
                self.close_menu();
            }
        }
        if display != self.display {
            self.choose_display(display);
        }
        if self.experiment_fps != experiment_fps {
            self.experiment_fps = experiment_fps;
            self.reset_present_clock();
        }
        if diagnostic_enabled != self.diagnostics.enabled {
            self.toggle_diagnostics(diagnostic_enabled);
        }
        if let Some(new_file) = retry {
            self.retry_save(new_file);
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
        if tour {
            self.tour = Some(Tour::new(false, self.tour_seen));
        }
        if train_preview && self.train_pose() {
            let train = self.train.get_or_insert_with(Box::default);
            if train.preview_active() {
                train.cancel_preview();
                if !self.train_armed() {
                    self.finish_train(true);
                }
            } else {
                train.preview();
                self.close_menu();
            }
        } else if new_year && self.curve.xy_upright {
            if self.holiday.toggle_preview(ctx.input(|i| i.time)) {
                self.close_menu();
            }
        } else if tour {
            self.close_menu();
        } else {
            match action {
                Some(PanelAction::Collections) => self.open_collection(),
                Some(PanelAction::Close) => self.close_menu(),
                _ => {}
            }
        }
    }
    /// What failed, what it means and what to do. Returns whether to
    /// write a new file; Try again repeats whichever kind of save failed.
    fn save_problem_ui(&self, ui: &mut egui::Ui) -> Option<bool> {
        let mut action = None;
        egui::Frame::none()
            .fill(CONTROL_BG)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .rounding(8.)
            .inner_margin(10.)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let (title, text) = if !self.persistence_ok {
                    (
                        "Saved settings could not be read",
                        "The file was not changed. New changes will be lost when you close the screensaver.",
                    )
                } else if self
                    .pending_profile
                    .as_ref()
                    .is_some_and(|p| p.curves != self.data().curves)
                {
                    (
                        if self.retry_failed {
                            "Your formula is still not saved"
                        } else {
                            "Your formula is not saved"
                        },
                        if self.can_save_new {
"It and your latest changes will be lost when you close the screensaver."
} else {
"It will be lost when you close the screensaver."
},
                    )
                } else if self.retry_failed {
                    (
                        "Settings are still not saved",
                        "Your changes work now but will be lost when you close the screensaver.",
                    )
                } else {
                    (
                        "Settings are not being saved",
                        "Your changes work now but will be lost when you close the screensaver.",
                    )
                };
                ui.label(RichText::new(title).strong().color(WARNING));
                ui.label(text);
                if self.persistence_ok && self.pending_profile.is_some() {
                    let button = egui::Button::new(
                        RichText::new("Try again").color(ON_ACCENT),
                    )
                    .fill(ui_accent(ui));
                    if ui.add_sized([84., 28.], button).clicked() {
                        action = Some(self.retry_new_file);
                    }
                }
                egui::CollapsingHeader::new("Details")
                    .id_source("save-problem-details")
                    .show(ui, |ui| {
                        let reason = if self.save_error.is_empty() {
                            &self.message
                        } else {
                            &self.save_error
                        };
                        ui.label(RichText::new(reason).size(11.5));
                        ui.label(
                            RichText::new(self.store.profile_path().display().to_string()).size(11.5),
                        );
                        if self.pending_profile.is_some()
                            && self.can_save_new
                            && ui.button("Save to a new file").clicked()
                        {
                            action = Some(true);
                        }
                    });
            });
        action
    }
    fn reviewed_proposal(&self) -> Option<&CollectionProposal> {
        self.export_json
            .as_ref()
            .filter(|p| p.matches_formula(&self.draft))
    }
    fn open_reviewed_issue_with(
        &self,
        open: impl FnOnce(&CollectionProposal) -> Result<(), String>,
    ) -> Result<(), String> {
        open(
            self.reviewed_proposal()
                .ok_or("Review the current formula before opening GitHub.")?,
        )
    }
    fn collection_ui(&mut self, ctx: &egui::Context, screen: Rect, collection_bottom: f32) {
        let (position, width, max_height) = panel_geometry(screen, collection_bottom);
        let mut action = None;
        let mut selected = None;
        let mut changed = false;
        let mut save = false;
        let mut prepare = false;
        let mut export = false;
        let mut open_issue = false;
        let mut copy_body = false;
        let mut cancel_proposal = false;
        let mut recover = false;
        let frame = egui::Frame::none()
            .fill(PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .rounding(12.)
            .inner_margin(16.);
        egui::Area::new(egui::Id::new("tabbed-menu-panel")).order(egui::Order::Foreground).fixed_pos(position).show(ctx,|ui|{
            frame.show(ui,|ui|{
                ui.set_width(width);
                ui.spacing_mut().item_spacing=Vec2::new(8.,8.);
                action=panel_tab_header(ui,width,false);
                egui::ScrollArea::vertical().id_source("collection-scroll").auto_shrink([false,true]).max_height((max_height-52.).max(12.)).show(ui,|ui|{
                    let width=ui.available_width().min(width);
                    ui.set_width(width);
                    let card_w=((width-8.)/2.).max(28.);
                    let tree=self.christmas_tree_index;
                    let entries=gallery_entries(&self.builtins,&self.local,tree);
                    let mut visible=0;
                    egui::ScrollArea::vertical().id_source("cards").max_height((screen.height()*0.32).clamp(100.,310.)).auto_shrink([false,true]).show(ui,|ui|{
                        egui::Grid::new("gallery-grid").num_columns(2).spacing(Vec2::splat(8.)).show(ui,|ui|{
                            for (id,e) in entries {
                                if card(ui,e,card_w,id==self.selected){selected=Some(id)}
                                visible+=1;if visible%2==0{ui.end_row();}
                            }
                        });
                        if visible==0{ui.label("No curves");}
                    });
                    ui.separator();ui.label(RichText::new("My formula").size(17.));
                    if let Some(preset)=self.draft.trajectory_preset() {
                        ui.label(&self.draft.name);
                        ui.small(format!("{} · depth {} · {} exact line edges. Finite open trajectory, reverses at endpoints.",preset.rule(),preset.depth(),preset.count()));
                        ui.small("Fixed recursive preset. Older builds can read its root motif, not recursion.");
                    } else if let Some(fractal)=self.draft.fractal.as_mut() {
                        ui.label(fractal.kind.name());
                        ui.small(format!("Recursive depth 1–{}. Higher depth adds exact corners; finite approximation of an infinite mathematical curve.",fractal.kind.max_depth()));
                        egui::Grid::new("fractal-fields").num_columns(2).show(ui,|ui|{
                            for(label,field,limit) in [("Name",&mut self.draft.name,42),("Depth",&mut fractal.depth,2)] {
                                ui.allocate_ui_with_layout(Vec2::new(68.,28.),egui::Layout::left_to_right(egui::Align::Center),|ui|{ui.set_width(68.);ui.label(label);});
                                let r=ui.add(egui::TextEdit::singleline(field).char_limit(limit).desired_width((width-76.).max(28.)));
                                changed|=r.changed(); self.typing|=r.has_focus(); ui.end_row();
                            }
                        });
                    } else if self.draft.is_changing_attractor() {
                        ui.label("Changing Attractor");
                        ui.small("x[n+1] = sin(x[n]² − y[n]² + a)");
                        ui.small("y[n+1] = cos(2·x[n]·y[n] + b)");
                        ui.small("z[n] = x[n−1], a = 5.86 + .028 cos(t), b = 3.83 + .03 sin(t)");
                        ui.small("48,000 real samples; 8 s parameter cycle at 0.6×. Center/Chase follow the density, not discontinuous jumps.");
                        ui.small("Older profiles select the original Sin-Cos Map; this preset is restored in a newer app.");
                    } else if self.draft.recurrence.as_ref().is_some_and(|r| r.kind.spatial()) {
                        let r = self.draft.recurrence.as_ref().unwrap();
                        ui.label(r.kind.title());
                        ui.small(r.kind.mathematical_caption());
                        ui.small("Fixed numerical preset; 16,384 samples, rolling history. Playback reverses at the finite endpoints.");
                        ui.label("Name");
                        let field=ui.add(egui::TextEdit::singleline(&mut self.draft.name).char_limit(42));
                        changed|=field.changed(); self.typing|=field.has_focus();
                    } else {
                    formula_help(ui, self.draft.recurrence.is_some());
                    if self.draft.recurrence.is_some(){
                        ui.small("x[n+1] = sin(x[n]² − y[n]² + a)");
                        ui.small("y[n+1] = cos(2·x[n]·y[n] + b), z = 0");
                        ui.small("Both updates use the previous pair. Edit the parameters:");
                    }
                    let fields: [(&str,&mut String,usize);6] = if let Some(map)=self.draft.recurrence.as_mut(){
                        [("Name",&mut self.draft.name,42),("a",&mut map.a,24),("b",&mut map.b,24),
                         ("x₀",&mut map.x0,24),("y₀",&mut map.y0,24),("Iterations",&mut map.iterations,8)]
                    }else{
                        [("Name",&mut self.draft.name,42),("x(t)",&mut self.draft.x,120),("y(t)",&mut self.draft.y,120),
                        ("z(t)",&mut self.draft.z,120),("From",&mut self.draft.from,120),("To",&mut self.draft.to,120)]
                    };
                    egui::Grid::new("formula-fields").num_columns(2).show(ui,|ui|{
                        for(label,field,limit) in fields{
                            ui.allocate_ui_with_layout(Vec2::new(68.,28.),egui::Layout::left_to_right(egui::Align::Center),|ui|{ui.set_width(68.);ui.label(label);});
                            let r=ui.add(egui::TextEdit::singleline(field).char_limit(limit).desired_width((width-76.).max(28.)));
                            changed|=r.changed();self.typing|=r.has_focus();ui.end_row();
                        }
                    });
                    }
                    if !self.message.is_empty(){ui.label(RichText::new(&self.message).color(ui_accent(ui)));}
                    if self.pending_profile.is_some() && self.can_save_new {if ui.button("Save to a new file").clicked(){recover=true;}}
                    if ui.add_sized([ui.available_width(),30.],egui::Button::new(RichText::new("Save locally").color(ON_ACCENT)).fill(ui_accent(ui))).clicked(){save=true}
                    if ui.add_sized([ui.available_width(),28.],egui::Button::new("Propose to collection")).clicked(){prepare=true}
                    if let Some(proposal)=&self.export_json{
                        ui.separator();
                        ui.label("Review the public GitHub issue");
                        ui.label("HerrIves/math-screensaver");
                        ui.label(proposal.title());
                        ui.label(RichText::new(proposal.json()).monospace());
                        if proposal.can_prefill() {
                            ui.label("Only this formula goes to GitHub in the browser URL, which may remain in history. Sign in if needed; review and submit there. Nothing is posted automatically.");
                            if ui.add_sized([ui.available_width(),28.],egui::Button::new("Open filled issue form")).clicked(){open_issue=true}
                        } else {
                            ui.label("The full formula is too long for a filled URL. Only the title will be sent. Copy the issue body or export JSON, then paste or attach it in GitHub. Submit there.");
                            if ui.add_sized([ui.available_width(),28.],egui::Button::new("Open issue form (title only)")).clicked(){open_issue=true}
                        }
                        if ui.button("Copy issue body").clicked(){copy_body=true}
                        ui.horizontal(|ui|{
                            if ui.button("Export JSON").clicked(){export=true}
                            if ui.button("Cancel").clicked(){cancel_proposal=true}
                        });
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
            match CollectionProposal::from_formula(&self.draft) {
                Ok(proposal) => {
                    self.export_json = Some(proposal);
                    self.message.clear()
                }
                Err(e) => self.message = e,
            }
        }
        // Selection, draft edits and saves invalidate the review snapshot above.
        // Never open or export a freshly edited, unreviewed formula.
        if cancel_proposal || action == Some(PanelAction::Close) {
            self.export_json = None;
        }
        if !changed && selected.is_none() && !save && !prepare && action.is_none() {
            if open_issue {
                self.message = match self.open_reviewed_issue_with(CollectionProposal::open_form) {
                    Ok(()) => "Requested browser open. Review and submit on GitHub.".into(),
                    Err(e) => format!("{e} Copy the issue body or export JSON."),
                };
            }
            if copy_body || export {
                if let Some(proposal) = self.reviewed_proposal() {
                    if copy_body {
                        ctx.output_mut(|output| output.copied_text = proposal.body().to_owned());
                        self.message = "Issue body copied. Paste it into GitHub.".into();
                    }
                    if export {
                        match self.store.export(&self.draft) {
                            Ok(path) => self.message = format!("Exported: {}", path.display()),
                            Err(e) => self.message = e,
                        }
                    }
                }
            }
        }
        if recover {
            self.retry_save(true);
        }
        match action {
            Some(PanelAction::Settings) => self.open_settings_tab(),
            Some(PanelAction::Close) => self.close_menu(),
            _ => {}
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum PanelAction {
    Collections,
    Settings,
    Close,
}

// The compact panel reserves a separate rail at the established Track/Fade
// position rather than drawing clickable icons through the menu. On extremely
// tiny host previews keep content scrollable instead of overlapping controls.
fn compact_control_rail(screen: Rect) -> bool {
    screen.height() < 360. && screen.height() >= 200. && screen.width() >= 280.
}

// Both tabs share the rails and maximum height, but fit their own content.
fn panel_geometry(screen: Rect, menu_bottom: f32) -> (Pos2, f32, f32) {
    let short = screen.height() < 360.;
    let rail = compact_control_rail(screen);
    let x = if rail {
        bottom_layout(screen, None).track.right() + 8.
    } else {
        screen.left() + screen.width() * 0.02
    };
    let outer_width = if rail {
        460.0_f32.min((screen.right() - x - 6.).max(60.))
    } else {
        460.0_f32.min((screen.width() - 12.).max(60.))
    };
    let bottom = if short {
        screen.bottom() - 4.
    } else {
        menu_bottom
    };
    let y = if short {
        screen.top() + 4.
    } else {
        (screen.top() + screen.height() * 0.02 + 36.).min(bottom)
    };
    (
        Pos2::new(x, y),
        (outer_width - 32.).max(24.),
        (bottom - y - 32.).max(52.),
    )
}
fn panel_tab_header(ui: &mut egui::Ui, width: f32, settings: bool) -> Option<PanelAction> {
    let accent = ui_accent(ui);
    let mut action = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        let close_width = 32.;
        let tab_width = ((width - close_width - 16.) / 2.).max(24.);
        for (name, selected, target) in [
            ("Collections", !settings, PanelAction::Collections),
            ("Settings", settings, PanelAction::Settings),
        ] {
            let response = ui.add_sized(
                [tab_width, 36.],
                egui::Button::new(
                    RichText::new(name)
                        .color(if selected { accent } else { MUTED })
                        .strong(),
                )
                .fill(if selected {
                    selected_fill(accent)
                } else {
                    PANEL
                })
                .stroke(Stroke::new(1.0_f32, if selected { accent } else { BORDER })),
            );
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Button, selected, name)
            });
            if response.has_focus() {
                ui.painter()
                    .rect_stroke(response.rect.shrink(2.), 4., Stroke::new(1.0_f32, TEXT));
            }
            if response.clicked() && !selected {
                action = Some(target);
            }
        }
        if ui
            .add_sized([close_width, 36.], egui::Button::new("×"))
            .on_hover_text("Close menu")
            .clicked()
        {
            action = Some(PanelAction::Close);
        }
    });
    ui.separator();
    action
}

// Actual #119 native material strips, downsampled and alpha-masked once
// by ci/experiments/generate-material-circle-atlas.py. One smaller texture,
// decoded lazily; no per-frame masks, thumbnail draws or texture writes.
// The retired discharge cell is retained in the historical atlas but is never displayed.
const MATERIAL_CELL: usize = 28;
const MATERIAL_ATLAS_W: usize = MATERIAL_CELL * 3;
const MATERIAL_ATLAS_H: usize = MATERIAL_CELL * 7;
fn material_atlas_image() -> egui::ColorImage {
    let encoded = include_str!("material_preview.rgba.hex").trim().as_bytes();
    let digit = |b: u8| match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        _ => unreachable!("checked build-time material preview asset"),
    };
    let rgba: Vec<u8> = encoded
        .chunks_exact(2)
        .map(|p| digit(p[0]) * 16 + digit(p[1]))
        .collect();
    egui::ColorImage::from_rgba_unmultiplied([MATERIAL_ATLAS_W, MATERIAL_ATLAS_H], &rgba)
}
fn material_preview_uv(index: usize) -> Rect {
    let u = (index % 3) as f32 / 3.;
    let v = (index / 3) as f32 / 7.;
    // Half-texel inset keeps interpolation from adjacent cells.
    let dx = 0.5 / MATERIAL_ATLAS_W as f32;
    let dy = 0.5 / MATERIAL_ATLAS_H as f32;
    Rect::from_min_max(
        Pos2::new(u + dx, v + dy),
        Pos2::new(u + 1. / 3. - dx, v + 1. / 7. - dy),
    )
}
// The full readable name remains on the selection header, tooltip and
// accessible radio-button label. Two lines fit even the nine-column rows.
fn swatch_label(palette: Palette) -> &'static str {
    match palette {
        Palette::NeonTube => "Neon\nTube",
        Palette::NeonArc => "Neon\nArc",
        Palette::GoldSatin => "Gold\nSatin",
        Palette::GoldMirror => "Gold\nMirror",
        Palette::SilverMercury => "Silver\nMercury",
        Palette::SilverChrome => "Silver\nChrome",
        Palette::StardustNebula => "Stardust\nNebula",
        Palette::StardustTrail => "Stardust\nTrail",
        Palette::YellowArrow => "Yellow\nArrow",
        Palette::FireEmber => "Fire\nEmber",
        Palette::FireMolten => "Fire\nMolten",
        Palette::WaterCaustic => "Water\nCaustic",
        Palette::WaterCurrent => "Water\nCurrent",
        Palette::WindZephyr => "Wind\nZephyr",
        Palette::WindSirocco => "Wind\nSirocco",
        Palette::ElectricLightning => "Electric\nLightning",
        Palette::ElectricCorona => "Electric\nCorona",
        _ => palette_name(palette),
    }
}
const FORMULA_EXAMPLE: &str = "x(t): cos(t)\ny(t): sin(t)\nz(t): t/4\nFrom: 0\nTo: 4*pi";
fn formula_help(ui: &mut egui::Ui, recurrence: bool) {
    let response = egui::CollapsingHeader::new(if recurrence {
        "Parameter help"
    } else {
        "Formula syntax"
    })
    .id_source("formula-help")
    .default_open(false)
    .show_background(true)
    .show(ui, |ui| {
        if recurrence {
            ui.label("a and b: finite decimals from -100 to 100.");
            ui.label("Initial x and y: finite decimals from -10 to 10.");
            ui.label("Iterations: integers from 32 to 2048.");
            ui.label("This map accepts numbers, not expressions or integrals.");
        } else {
            ui.label("Use t in x(t), y(t), z(t). From and To are constants.");
            ui.label("Decimal numbers, pi (π), + - * / ^ and ( ). Write 2*t, not 2t.");
            ui.label("Functions: sin(t), cos(t), abs(t), sqrt(4). Angles are in radians.");
            ui.label("Helix example (enter only the expressions):");
            let body_size = egui::TextStyle::Body.resolve(ui.style()).size;
            ui.label(RichText::new(FORMULA_EXAMPLE).monospace().size(body_size));
            ui.label("Integrals and derivatives are not supported.");
        }
    });
    if response.header_response.clicked() {
        response.header_response.request_focus();
    }
}
fn effect_segment(ui: &mut egui::Ui, effect: PointEffect, checked: bool, size: Vec2) -> bool {
    let (r, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::RadioButton, checked, effect.label())
    });
    let active = checked || response.hovered() || response.has_focus();
    let accent = ui_accent(ui);
    let painter = ui.painter();
    let fill = if active { selected_fill(accent) } else { PANEL };
    painter.rect_filled(r, 6., fill);
    let border = if checked {
        accent
    } else if response.has_focus() {
        TEXT
    } else {
        BORDER
    };
    painter.rect_stroke(r, 6., Stroke::new(1.0_f32, border));
    let c = Pos2::new(
        r.left() + if r.width() < 150. { 18. } else { 28. },
        r.center().y,
    );
    let icon = match effect {
        PointEffect::Comet => accent,
        PointEffect::Star | PointEffect::SparkFlint => Color32::from_rgb(255, 172, 78),
        PointEffect::ChristmasStar => Color32::from_rgb(173, 211, 255),
    };
    painter.circle_filled(c, 3., Color32::from_rgb(244, 249, 255));
    match effect {
        PointEffect::Comet => {
            for i in 1..=4 {
                painter.circle_filled(
                    c - Vec2::new(i as f32 * 3.2, -(i as f32) * 0.45),
                    (5 - i) as f32 * 0.45,
                    icon.gamma_multiply(1.0 - i as f32 * 0.16),
                );
            }
        }
        PointEffect::Star => {
            for d in [
                Vec2::new(-11., -4.),
                Vec2::new(-13., 0.),
                Vec2::new(-10., 4.),
                Vec2::new(4., -2.),
            ] {
                painter.line_segment([c, c + d], Stroke::new(1.0_f32, icon));
            }
        }
        PointEffect::SparkFlint => {
            for (i, d) in [
                Vec2::new(-9., -5.),
                Vec2::new(-7., 4.),
                Vec2::new(5., -4.),
                Vec2::new(9., 5.),
                Vec2::new(0., -9.),
                Vec2::new(-2., 8.),
            ]
            .iter()
            .enumerate()
            {
                painter.line_segment(
                    [c + *d * 0.66, c + *d],
                    Stroke::new(
                        1.0_f32,
                        if i % 2 == 0 {
                            icon
                        } else {
                            Color32::from_rgb(234, 125, 59)
                        },
                    ),
                );
            }
        }
        PointEffect::ChristmasStar => {
            for d in [Vec2::new(11., 0.), Vec2::new(0., 11.)] {
                painter.line_segment(
                    [c - d, c + d],
                    Stroke::new(1.0_f32, Color32::from_rgb(245, 248, 255)),
                );
            }
            for d in [Vec2::new(5., 5.), Vec2::new(5., -5.)] {
                painter.line_segment(
                    [c - d, c + d],
                    Stroke::new(0.7_f32, Color32::from_rgb(151, 192, 255)),
                );
            }
        }
    }
    painter.text(
        Pos2::new(
            r.left() + if r.width() < 150. { 32. } else { 48. },
            r.center().y,
        ),
        egui::Align2::LEFT_CENTER,
        effect.label(),
        egui::FontId::proportional(14.),
        if checked { accent } else { TEXT },
    );
    if response.clicked() {
        response.request_focus();
        true
    } else {
        false
    }
}
fn swatch(
    ui: &mut egui::Ui,
    palette: Palette,
    label: &str,
    selected: bool,
    width: f32,
    preview: Option<(egui::TextureId, usize)>,
) -> bool {
    let (r, response) = ui.allocate_exact_size(
        Vec2::new(width, if preview.is_some() { 48. } else { 42. }),
        Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::RadioButton,
            selected,
            palette_name(palette),
        )
    });
    let c = Pos2::new(r.center().x, r.top() + 11.);
    if ui.is_rect_visible(r) {
        if let Some((texture, index)) = preview {
            ui.painter().image(
                texture,
                Rect::from_center_size(c, Vec2::splat(20.)),
                material_preview_uv(index),
                Color32::WHITE,
            );
            ui.painter()
                .circle_stroke(c, 10., Stroke::new(0.5_f32, BORDER));
        } else {
            ui.painter().circle_filled(c, 10., palette.color());
        }
        let text_ui = ui.painter().with_clip_rect(r);
        text_ui.text(
            Pos2::new(
                r.center().x,
                r.bottom() - if preview.is_some() { 13. } else { 8. },
            ),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(if preview.is_some() { 10.5 } else { 11. }),
            if selected {
                theme_accent(palette)
            } else {
                TEXT
            },
        );
        if selected {
            ui.painter()
                .circle_stroke(c, 12., Stroke::new(1.0_f32, theme_accent(palette)));
        }
        if response.hovered() || response.has_focus() {
            ui.painter()
                .rect_stroke(r.shrink(0.5), 3., Stroke::new(1.0_f32, Color32::WHITE));
        }
    }
    if response
        .clone()
        .on_hover_text(palette_name(palette))
        .clicked()
    {
        response.request_focus();
        true
    } else {
        false
    }
}
fn draw_axes(painter: &egui::Painter, r: Rect, view: View, axes: bool) {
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
}
fn projected_curve_shape(
    r: Rect,
    curve: &Curve,
    view: View,
    color: Color32,
    step: usize,
) -> egui::Shape {
    let c = r.center();
    let scale = r.width().min(r.height()) / 7.6;
    let pts = curve
        .points
        .iter()
        .step_by(if curve.recurrence_steps.is_some() {
            1
        } else {
            step
        })
        .map(|p| {
            let v = view.project_for_curve(*p, curve);
            c + Vec2::new(v.x, -v.y) * scale
        })
        .collect();
    egui::Shape::line(pts, Stroke::new(1.0_f32, color))
}
// Only static miniature paths use this screen-error-bounded LOD; the main
// scene keeps every recursive vertex and its precise segment interpolation.
fn simplify_fractal_preview(points: &[Pos2], tolerance: f32) -> Vec<Pos2> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    let last = points.len() - 1;
    keep[0] = true;
    keep[last] = true;
    let mut ranges = vec![(0, last)];
    let threshold = tolerance * tolerance;
    while let Some((a, b)) = ranges.pop() {
        let start = points[a];
        let span = points[b] - start;
        let len = span.length_sq();
        let mut worst = threshold;
        let mut split = None;
        for i in a + 1..b {
            let offset = points[i] - start;
            let u = if len > 0. {
                (offset.dot(span) / len).clamp(0., 1.)
            } else {
                0.
            };
            let error = (offset - span * u).length_sq();
            if error > worst {
                worst = error;
                split = Some(i);
            }
        }
        if let Some(i) = split {
            keep[i] = true;
            ranges.push((a, i));
            ranges.push((i, b));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(p, keep)| keep.then_some(*p))
        .collect()
}
fn attractor_points_shape(
    r: Rect,
    curve: &Curve,
    view: View,
    color: Color32,
    points: &[glam::Vec3],
) -> egui::Shape {
    let mut mesh = egui::Mesh::default();
    let scale = r.width().min(r.height()) / 7.6;
    for p in points.iter().step_by((points.len() / 384).max(1)) {
        let v = view.project_for_curve(*p, curve);
        let q = r.center() + Vec2::new(v.x, -v.y) * scale;
        mesh.add_colored_rect(Rect::from_center_size(q, Vec2::splat(1.0)), color);
    }
    egui::Shape::mesh(mesh)
}
fn miniature_curve_shape(
    r: Rect,
    curve: &Curve,
    view: View,
    color: Color32,
    step: usize,
    dpi: f32,
) -> egui::Shape {
    if curve.is_changing_attractor() {
        return attractor_points_shape(r, curve, view, color, &curve.points);
    }
    if !curve.spatial_discrete() {
        return projected_curve_shape(r, curve, view, color, step);
    }
    let center = r.center();
    let scale = r.width().min(r.height()) / 7.6;
    let points: Vec<_> = curve
        .points
        .iter()
        .map(|p| {
            let v = view.project_for_curve(*p, curve);
            center + Vec2::new(v.x, -v.y) * scale
        })
        .collect();
    // At most a quarter of a physical pixel deviation on the miniature path.
    // Endpoints and every resolvable corner remain in the original order.
    egui::Shape::line(
        simplify_fractal_preview(&points, 0.25 / dpi.max(0.01)),
        Stroke::new(1.0_f32, color),
    )
}
#[derive(Clone, Copy, PartialEq)]
struct FractalThumbnailKey {
    size: Vec2,
    dpi: f32,
    options: egui::epaint::TessellationOptions,
}
#[derive(Clone, Default)]
struct FractalThumbnail(Option<(FractalThumbnailKey, egui::Mesh)>);
impl FractalThumbnail {
    fn paint(&mut self, painter: &egui::Painter, r: Rect, curve: &Curve) {
        let key = FractalThumbnailKey {
            size: r.size(),
            dpi: painter.ctx().pixels_per_point(),
            options: painter.ctx().tessellation_options(|o| *o),
        };
        let color = THUMBNAIL;
        if key.options.debug_paint_clip_rects || key.options.debug_ignore_clip_rects {
            painter.add(miniature_curve_shape(r, curve, View::Xy, color, 4, key.dpi));
            return;
        }
        if !self.0.as_ref().is_some_and(|(cached, _)| *cached == key) {
            let local = Rect::from_min_size(Pos2::ZERO, key.size);
            let shape = miniature_curve_shape(local, curve, View::Xy, color, 4, key.dpi);
            let mut tessellator = egui::epaint::tessellator::Tessellator::new(
                key.dpi,
                key.options,
                [1, 1],
                Vec::new(),
            );
            let mut output = Vec::new();
            tessellator.tessellate_clipped_shape(
                egui::epaint::ClippedShape {
                    clip_rect: local,
                    shape,
                },
                &mut output,
            );
            let mesh = match output.pop().map(|p| p.primitive) {
                Some(egui::epaint::Primitive::Mesh(mesh)) => mesh,
                _ => egui::Mesh::default(),
            };
            self.0 = Some((key, mesh));
        }
        // Local coordinates, independent of gallery scrolling and current scissor.
        let mut mesh = self.0.as_ref().unwrap().1.clone();
        mesh.translate(r.min.to_vec2());
        painter.add(egui::Shape::mesh(mesh));
    }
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
    draw_axes(painter, r, view, axes);
    painter.add(projected_curve_shape(r, curve, view, color, step));
}
#[derive(Clone, Copy, PartialEq)]
struct ProjectionKey {
    revision: u64,
    view: View,
    rect: Rect,
    clip: Rect,
    color: Color32,
    dpi: f32,
    options: egui::epaint::TessellationOptions,
}
#[derive(Default, Clone)]
struct ProjectionCache(Option<(ProjectionKey, egui::Mesh)>);
impl ProjectionCache {
    fn paint(
        &mut self,
        ui: &egui::Ui,
        r: Rect,
        curve: &Curve,
        view: View,
        color: Color32,
        axes: bool,
        revision: u64,
    ) {
        let painter = ui.painter();
        if let Some(preview) = &curve.attractor_preview {
            draw_axes(painter, r, view, axes);
            let preview = preview.lock().unwrap();
            let key = ProjectionKey {
                revision: revision
                    .wrapping_mul(1_000_003)
                    .wrapping_add(preview.generation),
                view,
                rect: r,
                clip: painter.clip_rect(),
                color,
                dpi: ui.ctx().pixels_per_point(),
                options: ui.ctx().tessellation_options(|o| *o),
            };
            if !self.0.as_ref().is_some_and(|(cached, _)| *cached == key) {
                let points = if preview.samples.is_empty() {
                    &curve.points
                } else {
                    &preview.samples
                };
                let mesh = match attractor_points_shape(r, curve, view, color, points) {
                    egui::Shape::Mesh(mesh) => mesh,
                    _ => unreachable!(),
                };
                self.0 = Some((key, mesh));
            }
            painter.add(egui::Shape::mesh(self.0.as_ref().unwrap().1.clone()));
            return;
        }
        // Area setup can temporarily hide/disable the Painter; keep the exact
        // original path for these cases, debug clipping, or larger recurrence maps.
        let options = ui.ctx().tessellation_options(|o| *o);
        if !ui.is_visible()
            || !ui.is_enabled()
            || (curve.recurrence_steps.is_some() && !curve.spatial_discrete())
            || options.debug_paint_clip_rects
            || options.debug_ignore_clip_rects
        {
            self.0 = None;
            if curve.spatial_discrete() {
                draw_axes(painter, r, view, axes);
                painter.add(miniature_curve_shape(
                    r,
                    curve,
                    view,
                    color,
                    2,
                    ui.ctx().pixels_per_point(),
                ));
            } else {
                draw_curve(painter, r, curve, view, color, axes, 2);
            }
            return;
        }
        draw_axes(painter, r, view, axes);
        let key = ProjectionKey {
            revision,
            view,
            rect: r,
            clip: painter.clip_rect(),
            color,
            dpi: ui.ctx().pixels_per_point(),
            options,
        };
        if !self.0.as_ref().is_some_and(|(cached, _)| *cached == key) {
            // Same egui tessellator, stroke, positions, clip, AA options and order;
            // path uses only WHITE_UV, not font atlas dimensions or prepared discs.
            let shape = miniature_curve_shape(r, curve, view, color, 2, key.dpi);
            let mut tessellator =
                egui::epaint::tessellator::Tessellator::new(key.dpi, options, [1, 1], Vec::new());
            let mut output = Vec::new();
            tessellator.tessellate_clipped_shape(
                egui::epaint::ClippedShape {
                    clip_rect: key.clip,
                    shape,
                },
                &mut output,
            );
            let mesh = match output.pop().map(|p| p.primitive) {
                Some(egui::epaint::Primitive::Mesh(mesh)) => mesh,
                _ => egui::Mesh::default(),
            };
            self.0 = Some((key, mesh));
        }
        painter.add(egui::Shape::mesh(self.0.as_ref().unwrap().1.clone()));
    }
}
fn projection_dot(r: Rect, curve: &Curve, view: View, head: glam::Vec3) -> Pos2 {
    let v = view.project_for_curve(head, curve);
    r.center() + Vec2::new(v.x, -v.y) * (r.width().min(r.height()) / 7.6)
}
fn projection(
    ui: &mut egui::Ui,
    curve: &Curve,
    view: View,
    w: f32,
    h: f32,
    color: Color32,
    axes: bool,
    cache: &mut ProjectionCache,
    revision: u64,
    head: glam::Vec3,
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
        cache.paint(
            ui,
            r,
            curve,
            view,
            if curve.context_stride == crate::curve::TRAJECTORY_CONTEXT {
                color.gamma_multiply(0.42)
            } else {
                color
            },
            axes,
            revision,
        );
        p.with_clip_rect(r).circle_filled(
            projection_dot(r, curve, view, head),
            2.2,
            Color32::WHITE,
        );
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
    paint.rect_filled(r, 6., CONTROL_BG);
    paint.rect_stroke(
        r,
        6.,
        Stroke::new(
            1.0_f32,
            if selected || response.hovered() || response.has_focus() {
                ui_accent(ui)
            } else {
                BORDER
            },
        ),
    );
    let plot = Rect::from_min_max(r.min + Vec2::new(4., 4.), r.max - Vec2::new(4., 23.));
    if let Some(cache) = &entry.fractal_thumbnail {
        if ui.is_enabled() {
            cache.borrow_mut().paint(&paint, plot, entry.curve());
        } else {
            paint.add(miniature_curve_shape(
                plot,
                entry.curve(),
                View::Xy,
                THUMBNAIL,
                4,
                ui.ctx().pixels_per_point(),
            ));
        }
    } else {
        draw_curve(&paint, plot, entry.curve(), View::Iso, THUMBNAIL, false, 4);
    }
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

    fn interrupted_auto_orbit() -> App {
        let mut a = app();
        a.choose_named("Trefoil").unwrap();
        a.camera.set_auto_interval(10);
        for _ in 0..3 {
            a.shortcut(egui::Key::G);
        }
        assert!(a.camera.auto_tracking());
        assert_eq!(a.camera.follow, Follow::Chase);
        assert_eq!(a.camera.zoom, 3.);
        for _ in 0..600 {
            a.camera.advance(1. / 60., false);
        }
        assert_eq!(a.camera.follow, Follow::Orbit);
        for _ in 0..44 {
            a.camera.advance(1. / 60., false);
        }
        assert!((a.camera.zoom - 3_f32.sqrt()).abs() < 0.001);
        a
    }

    #[test]
    fn auto_orbit_projection_interrupt_restores_committed_zoom_and_rate() {
        let mut a = interrupted_auto_orbit();
        let phase = a.camera.phase;
        a.camera.choose_projection(View::Xy);
        assert_eq!(a.camera.phase, phase);
        assert!(!a.camera.auto_tracking());
        assert_eq!(a.camera.view, View::Xy);
        assert_eq!(a.camera.zoom, 1.);
        assert!(!a.full_rate());
        for _ in 0..600 {
            a.camera.advance(1. / 60., false);
        }
        assert_eq!(a.camera.zoom, 1.);
        assert!(!a.full_rate());
    }

    #[test]
    fn auto_orbit_curve_interrupt_does_not_save_midpoint_as_orbit_zoom() {
        let mut a = interrupted_auto_orbit();
        let phase = a.camera.phase;
        a.choose_named("Christmas tree").unwrap();
        assert_eq!(a.camera.phase, phase);
        assert!(a.camera.auto_tracking());
        assert_eq!(a.camera.zoom, 1.);
        assert!(!a.full_rate());
        for _ in 0..600 {
            a.camera.advance(1. / 60., false);
            if a.camera.follow == Follow::Center {
                break;
            }
        }
        assert_eq!(a.camera.follow, Follow::Center);
        a.shortcut(egui::Key::G);
        assert!(!a.camera.auto_tracking());
        assert_eq!(a.camera.follow, Follow::Orbit);
        assert_eq!(a.camera.zoom, 1.);
        assert!(!a.full_rate());
    }

    #[test]
    fn auto_orbit_user_zoom_survives_g_stop_and_midtransition_wheel() {
        let mut a = interrupted_auto_orbit();
        let phase = a.camera.phase;
        a.camera.change_zoom(2.);
        assert_eq!(a.camera.phase, phase);
        assert!((a.camera.zoom - 2. * 3_f32.sqrt()).abs() < 0.001);
        for _ in 0..46 {
            a.camera.advance(1. / 60., false);
        }
        assert_eq!(a.camera.zoom, 2.);
        a.camera.change_zoom(1.5);
        assert_eq!(a.camera.zoom, 3.);
        a.shortcut(egui::Key::G);
        assert!(!a.camera.auto_tracking());
        assert_eq!(a.camera.follow, Follow::Orbit);
        assert_eq!(a.camera.zoom, 3.);
    }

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
    fn tree_show_clock_checkbox_persists_per_material_and_never_reserves_other_scenes() {
        let path = std::env::temp_dir().join(
            format!(
                "mathsaver-clock-settings-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            )
            .replace(['(', ')'], ""),
        );
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.choose_named("Christmas tree").unwrap();
        a.choose_palette(Palette::Garland);
        a.settings = true;
        let local = LocalTime::parse("2026-12-29T14:30:07").unwrap();
        a.update_holiday_capture(local, false);
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        settle(&mut a, &ctx, &mut t);
        assert!(a.clock_enabled() && a.holiday.active());
        reveal_label(&mut a, &ctx, &mut t, "Advanced");
        let first = settle(&mut a, &ctx, &mut t);
        assert!(
            label_position(&first, "Auto camera interval").y
                < label_position(&first, "Show clock").y
        );
        assert!(label_position(&first, "Show clock").y < label_position(&first, "Advanced").y);
        let compatible_before = std::fs::read(a.store.profile_path()).ok();
        click_label(&mut a, &ctx, &mut t, "Show clock");
        assert!(!a.clock_enabled() && !a.holiday.active());
        assert_eq!(
            std::fs::read(a.store.profile_path()).ok(),
            compatible_before
        );
        assert!(!a.holiday.greeting_age().is_some());
        a.choose_palette(Palette::NeonTube);
        assert!(!a.clock_enabled());
        settle(&mut a, &ctx, &mut t);
        click_label(&mut a, &ctx, &mut t, "Show clock");
        assert!(a.clock_enabled() && a.holiday.active());
        a.choose_palette(Palette::Garland);
        assert!(!a.clock_enabled());
        a.choose_palette(Palette::NeonTube);
        assert!(a.clock_enabled());
        a.choose_named("Trefoil").unwrap();
        let other = settle(&mut a, &ctx, &mut t);
        assert!(visible_label(&other, "Show clock").is_none());
        assert!(!a.holiday.active());
        drop(a);
        let mut reopened = App::new(Some(path), false).unwrap();
        reopened.choose_named("Christmas tree").unwrap();
        reopened.choose_palette(Palette::Garland);
        assert!(!reopened.clock_enabled());
        reopened.choose_palette(Palette::NeonTube);
        assert!(reopened.clock_enabled());
        reopened.choose_palette(Palette::WindZephyr);
        assert!(!reopened.clock_enabled());
    }
    #[test]
    fn train_clock_checkbox_is_available_only_on_builtin_map() {
        let mut a = app();
        a.choose_named("Sin-Cos Map").unwrap();
        a.choose_palette(Palette::YellowArrow);
        a.camera.choose_projection(View::Yz);
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        reveal_label(&mut a, &ctx, &mut time, "Show clock");
        a.camera.choose_projection(View::Yz);
        reveal_label(&mut a, &ctx, &mut time, "Show clock");
        a.camera.choose_projection(View::Yz);
        a.choose_palette(Palette::Gold);
        reveal_label(&mut a, &ctx, &mut time, "Show clock");
        a.choose_named("Trefoil").unwrap();
        let other = settle(&mut a, &ctx, &mut time);
        assert!(visible_label(&other, "Show clock").is_none());
    }
    #[test]
    fn train_clock_real_controls_start_now_and_reset_without_profile_changes() {
        let path = std::env::temp_dir().join(
            format!(
                "mathsaver-station-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            )
            .replace(['(', ')'], ""),
        );
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.choose_named("Sin-Cos Map").unwrap();
        a.choose_palette(Palette::Gold);
        a.camera.choose_projection(View::Yz);
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        settle(&mut a, &ctx, &mut time);
        assert!(!a.train_armed() && a.train.is_none());
        let before = std::fs::read(a.store.profile_path()).ok();
        let clock_before = a.store.clock_preferences().unwrap();
        click_label(&mut a, &ctx, &mut time, "Show clock");
        assert!(a.train_armed());
        assert_eq!(a.store.clock_preferences().unwrap(), clock_before);
        assert_eq!(std::fs::read(a.store.profile_path()).ok(), before);
        a.update_train_capture(LocalTime::parse("2026-12-30T14:32:45").unwrap(), None);
        let mut art = frame(&mut a, &ctx, &mut time, vec![]);
        assert!(a.train.as_ref().unwrap().presented().unwrap().1.unwrap() < 2.);
        assert!(visible_label(&art, "Damn it. This stupid train is late again.").is_none());
        for _ in 0..24 {
            time += 0.25;
            art = frame(&mut a, &ctx, &mut time, vec![]);
        }
        assert!(visible_label(&art, "Damn it. This stupid train is late again.").is_some());
        for _ in 0..180 {
            time += 0.25;
            frame(&mut a, &ctx, &mut time, vec![]);
        }
        assert!(!a.train_armed() && a.train.is_none());
        assert_eq!(a.store.clock_preferences().unwrap(), clock_before);
        assert_eq!(std::fs::read(a.store.profile_path()).ok(), before);
        a.settings = true;
        click_label(&mut a, &ctx, &mut time, "Advanced");
        click_label(&mut a, &ctx, &mut time, "Preview train");
        assert!(!a.settings && a.train.as_ref().unwrap().preview_active() && !a.train_armed());
        a.update_train_capture(LocalTime::parse("2026-12-30T14:32:45").unwrap(), None);
        a.train.as_mut().unwrap().capture = false;
        for _ in 0..180 {
            time += 0.25;
            frame(&mut a, &ctx, &mut time, vec![]);
        }
        assert!(!a.train_armed() && a.train.is_none());
        a.settings = true;
        click_label(&mut a, &ctx, &mut time, "Show clock");
        assert!(a.train_armed());
        a.camera.choose_projection(View::Yz);
        settle(&mut a, &ctx, &mut time);
        assert!(!a.train_armed() && a.train.is_none());
        a.settings = true;
        click_label(&mut a, &ctx, &mut time, "Show clock");
        assert!(a.train_armed() && a.train.is_none());
        a.camera.choose_projection(View::Yz);
        settle(&mut a, &ctx, &mut time);
        assert!(a.train_armed() && a.train.is_some());
        a.choose_named("Christmas tree").unwrap();
        a.choose_palette(Palette::Garland);
        settle(&mut a, &ctx, &mut time);
        assert!(a.clock_enabled() && !a.train_armed() && a.train.is_none());
        drop(a);
        let mut reopened = App::new(Some(path), false).unwrap();
        reopened.choose_named("Sin-Cos Map").unwrap();
        assert!(!reopened.train_armed());
    }

    #[test]
    fn train_camera_locks_flat_station_and_restores_prior_tracking_at_finish() {
        for auto in [false, true] {
            let mut a = app();
            a.choose_named("Sin-Cos Map").unwrap();
            a.camera.set_follow(Follow::Center);
            a.camera.choose_projection(View::Yz);
            a.camera.capture_zoom(3.);
            if auto {
                a.camera.enable_auto_tracking_from_current();
            }
            assert!(a.camera.flat_yz());
            assert_eq!(a.camera.follow, Follow::Center);
            a.choose_train_clock(true);
            a.update_train_capture(LocalTime::parse("2026-12-30T14:30:07").unwrap(), None);
            assert!(a.train_armed() && a.train.is_some());
            assert!(a.camera.flat_yz());
            assert_eq!(a.camera.follow, Follow::Orbit);
            assert!(!a.camera.auto_tracking());
            let zoom = a.camera.zoom;
            let ctx = crate::fonts::context();
            App::apply_style(&ctx);
            let input = |time| egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.))),
                time: Some(time),
                ..Default::default()
            };
            let mut time = 0.;
            for n in 0..=170 {
                if n == 20 {
                    a.paused = true;
                    let age = a.train.as_ref().unwrap().presented().unwrap().1;
                    time += 5.;
                    let _ = ctx.run(input(time), |ctx| a.paint_train(ctx));
                    assert_eq!(a.train.as_ref().unwrap().presented().unwrap().1, age);
                    assert!(!a.camera.auto_tracking());
                    a.paused = false;
                }
                a.camera.advance(0.25, true);
                let _ = ctx.run(input(time), |ctx| a.paint_train(ctx));
                time += 0.25;
                if !a.train_armed() {
                    break;
                }
                assert!(a.camera.flat_yz());
                assert_eq!(a.camera.follow, Follow::Orbit);
                assert_eq!(a.camera.zoom, zoom);
                assert_eq!(
                    a.camera.center_target(a.curve.track(a.camera.phase)),
                    glam::Vec3::ZERO
                );
                assert!(!a.camera.auto_tracking());
            }
            assert!(!a.train_armed() && a.train.is_none());
            assert_eq!(a.camera.follow, Follow::Center);
            assert_eq!(a.camera.zoom, 3.);
            assert_eq!(a.camera.auto_tracking(), auto);
        }
    }

    #[test]
    fn train_camera_explicit_camera_control_cancels_without_resuming_auto() {
        let mut a = app();
        a.choose_named("Sin-Cos Map").unwrap();
        a.camera.choose_projection(View::Yz);
        a.camera.enable_auto_tracking_from_current();
        a.choose_train_clock(true);
        assert!(a.maintain_train());
        assert!(!a.camera.auto_tracking());
        a.shortcut(egui::Key::G);
        assert!(!a.train_armed() && a.train.is_none());
        assert!(!a.camera.auto_tracking());
        assert_eq!(a.camera.follow, Follow::Center);

        a.camera.set_follow(Follow::Orbit);
        a.camera.enable_auto_tracking_from_current();
        a.choose_train_clock(true);
        assert!(a.maintain_train());
        a.camera.choose_projection(View::Xy);
        assert!(!a.maintain_train());
        assert!(!a.train_armed() && a.train.is_none());
        assert!(!a.camera.auto_tracking());
        assert_eq!(a.camera.view, View::Xy);
    }

    #[test]
    fn train_camera_double_click_reset_cancels_without_restoring_tracking() {
        for preview in [false, true] {
            let mut a = app();
            a.choose_named("Sin-Cos Map").unwrap();
            a.camera.set_follow(Follow::Center);
            a.camera.choose_projection(View::Yz);
            if preview {
                a.train.get_or_insert_with(Box::default).preview();
            } else {
                a.choose_train_clock(true);
            }
            assert!(a.maintain_train());
            assert_eq!(a.camera.follow, Follow::Orbit);
            a.reset_camera();
            assert!(!a.train_armed() && a.train.is_none());
            assert!(!a.maintain_train());
            assert_eq!(a.camera.follow, Follow::Orbit);
            assert_eq!(a.camera.zoom, 1.);
            assert!(!a.camera.auto_tracking());
        }
    }

    #[test]
    fn train_camera_checkbox_and_preview_cancel_restore_preexisting_auto() {
        let mut a = app();
        a.choose_named("Sin-Cos Map").unwrap();
        a.camera.choose_projection(View::Yz);
        a.camera.enable_auto_tracking_from_current();
        a.choose_train_clock(true);
        assert!(a.maintain_train());
        assert!(!a.camera.auto_tracking());
        a.choose_train_clock(false);
        assert!(!a.train_armed() && a.train.is_none());
        assert!(a.camera.auto_tracking());

        a.train.get_or_insert_with(Box::default).preview();
        assert!(a.maintain_train());
        assert!(!a.camera.auto_tracking());
        a.train.as_mut().unwrap().cancel_preview();
        assert!(!a.maintain_train());
        assert!(a.camera.auto_tracking());

        a.camera.set_follow(Follow::Orbit);
        a.choose_train_clock(true);
        assert!(a.maintain_train());
        a.choose_train_clock(false);
        assert!(!a.camera.auto_tracking());
    }

    #[test]
    fn train_capture_never_changes_preference_or_other_scenes() {
        let mut a = app();
        let local = LocalTime::parse("2026-12-30T14:30:07").unwrap();
        a.choose_named("Trefoil").unwrap();
        a.camera.choose_projection(View::Yz);
        a.update_train_capture(local, Some(5.));
        assert!(a.train.is_none());
        a.choose_named("Sin-Cos Map").unwrap();
        a.camera.view = View::Xy;
        a.update_train_capture(local, Some(5.));
        assert!(a.train.is_none());
        a.camera.choose_projection(View::Yz);
        let before = a.store.clock_preferences().unwrap();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        a.update_train_capture(local, Some(16.));
        let out = settle(&mut a, &ctx, &mut time);
        assert!(a.train.as_ref().unwrap().presented().is_some());
        assert_eq!(a.store.clock_preferences().unwrap(), before);
        assert!(visible_label(&out, "And of course, not a single bench.").is_some());
        a.update_train_capture(local, Some(42.));
        settle(&mut a, &ctx, &mut time);
        assert!(a.train.as_ref().unwrap().presented().is_none());
        assert_eq!(a.store.clock_preferences().unwrap(), before);
        a.choose_named("Trefoil").unwrap();
        settle(&mut a, &ctx, &mut time);
        assert!(a.train.is_none());
    }
    #[test]
    fn train_native_shortcuts_hide_or_cancel_before_painting() {
        let mut a = app();
        a.choose_named("Sin-Cos Map").unwrap();
        a.camera.choose_projection(View::Yz);
        a.choose_train_clock(true);
        let local = LocalTime::parse("2026-12-30T14:30:07").unwrap();
        a.update_train_capture(local, None);
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let input = |time| egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.))),
            time: Some(time),
            ..Default::default()
        };
        for n in 0..=24 {
            let _ = ctx.run(input(f64::from(n) * 0.25), |ctx| a.ui(ctx));
        }
        let mut keys = vec![egui::Key::F];
        let hidden = ctx.run(input(6.25), |ctx| {
            a.ui_with_station_shortcuts(ctx, &mut keys)
        });
        assert!(a.focus && a.train_armed() && keys.is_empty());
        assert!(visible_label(&hidden, "Damn it. This stupid train is late again.").is_none());
        let mut keys = vec![egui::Key::F];
        let shown = ctx.run(input(6.5), |ctx| {
            a.ui_with_station_shortcuts(ctx, &mut keys)
        });
        assert!(!a.focus && a.train_armed());
        assert!(visible_label(&shown, "Damn it. This stupid train is late again.").is_some());
        let mut keys = vec![egui::Key::G, egui::Key::G];
        let changed = ctx.run(input(6.75), |ctx| {
            a.ui_with_station_shortcuts(ctx, &mut keys)
        });
        assert_eq!(a.camera.follow, Follow::Chase);
        assert!(!a.train_armed() && a.train.is_none());
        assert!(visible_label(&changed, "Damn it. This stupid train is late again.").is_none());
    }
    #[test]
    fn permanent_tree_clock_and_advanced_preview_real_button() {
        let mut a = app();
        a.choose_named("Christmas tree").unwrap();
        a.palette = Palette::NeonTube;
        a.settings = true;
        a.update_holiday_capture(LocalTime::parse("2026-12-29T14:30:07").unwrap(), false);
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let first = settle(&mut a, &ctx, &mut time);
        assert!(!a.holiday.active());
        assert!(a.holiday.greeting_age().is_none());
        assert!(
            visible_label(&first, "14:30:07").is_none(),
            "math mesh, not a font label"
        );
        click_label(&mut a, &ctx, &mut time, "Advanced");
        click_label(&mut a, &ctx, &mut time, "Preview New Year");
        assert!(!a.settings);
        assert!(a.holiday.preview_active(time));
        time += 4.;
        let out = settle(&mut a, &ctx, &mut time);
        assert!(a.holiday.age().is_some());
        assert!(visible_label(&out, "Happy New Year").is_none());
        assert!(out
            .shapes
            .iter()
            .any(|s| matches!(&s.shape,egui::Shape::Mesh(mesh) if mesh.vertices.len()>250)));
        a.last_ui_activity = Some(0.);
        time += AUTO_FADE_DELAY + AUTO_FADE_DURATION + 1.;
        frame(&mut a, &ctx, &mut time, vec![]);
        assert!(a.holiday.active() && a.holiday.age().is_some());
        a.focus = true;
        frame(&mut a, &ctx, &mut time, vec![]);
        assert!(!a.holiday.active() && a.holiday.age().is_none());
        a.focus = false;
        a.settings = true;
        click_label(&mut a, &ctx, &mut time, "Stop New Year preview");
        assert!(!a.holiday.preview_active(time));
        settle(&mut a, &ctx, &mut time);
        assert!(!a.holiday.active() && a.holiday.greeting_age().is_none());
        a.palette = Palette::Garland;
        a.settings = false;
        a.update_holiday_capture(LocalTime::parse("2027-01-01T00:01:00").unwrap(), false);
        settle(&mut a, &ctx, &mut time);
        assert!(
            a.holiday.active() && a.holiday.age().is_none() && a.holiday.greeting_age().is_some()
        );
        a.update_holiday_capture(LocalTime::parse("2027-01-02T00:00:00").unwrap(), false);
        settle(&mut a, &ctx, &mut time);
        assert!(a.holiday.active() && a.holiday.greeting_age().is_none());
        a.choose_named("Trefoil").unwrap();
        a.update_holiday_capture(LocalTime::parse("2027-01-01T00:00:15").unwrap(), false);
        settle(&mut a, &ctx, &mut time);
        assert!(!a.holiday.active());
    }
    #[test]
    fn retired_builtins_fall_back_without_rewriting_profile_until_save_and_keep_custom_copies() {
        let retired = crate::curve::retired_formula_fixtures();
        for (i, formula) in retired.into_iter().enumerate() {
            for saved_copy in [false, true] {
                let path = blocked_test_path(&format!("retired-{i}-{saved_copy}"));
                let mut unrelated = builtin_formulas().unwrap()[0].clone();
                unrelated.name = "My retained formula".into();
                let mut curves = vec![unrelated];
                if saved_copy {
                    // A stored exact copy explicitly belongs to the user's collection.
                    curves.push(formula.clone());
                }
                let mut edited = crate::curve::retired_formula_fixtures()[1].clone();
                edited.name = "My edited Koch".into();
                edited.fractal.as_mut().unwrap().depth = "4".into();
                curves.push(edited);
                let data = LocalData {
                    curves: curves.clone(),
                    selected: Some(formula.clone()),
                    palette: Some("Teal".into()),
                    speed: Some(0.8),
                    ..Default::default()
                };
                let store = Store::new(Some(path.clone())).unwrap();
                store.save(&data).unwrap();
                let active_path = store.profile_path();
                let bytes = std::fs::read(&active_path).unwrap();
                let journal_path = path.join("curves-extensions-v1.json");
                let journal = std::fs::read(&journal_path).unwrap();
                let mut a = App::new(Some(path.clone()), false).unwrap();
                assert!(a.persistence_ok);
                assert_eq!(
                    a.current_formula.name,
                    if saved_copy {
                        formula.name.as_str()
                    } else {
                        "Heighway dragon"
                    }
                );
                assert_eq!(
                    a.local
                        .iter()
                        .map(|e| e.formula.clone())
                        .collect::<Vec<_>>(),
                    curves
                );
                assert_eq!(a.palette, Palette::Teal);
                assert_eq!(a.camera.speed(), 0.8);
                assert_eq!(std::fs::read(&active_path).unwrap(), bytes);
                assert_eq!(std::fs::read(&journal_path).unwrap(), journal);
                assert!(a
                    .builtins
                    .iter()
                    .all(|e| !["Koch snowflake", "Spatial Levy C"]
                        .contains(&e.formula.name.as_str())));
                a.choose_palette(Palette::Blue);
                let b = App::new(Some(path.clone()), false).unwrap();
                assert_eq!(b.current_formula, a.current_formula);
                assert_eq!(
                    b.local
                        .iter()
                        .map(|e| e.formula.clone())
                        .collect::<Vec<_>>(),
                    curves
                );
                assert_eq!(b.palette, Palette::Blue);
                std::fs::remove_dir_all(path).unwrap();
            }
        }
    }

    #[test]
    fn retired_builtins_in_old_strict_json_are_read_without_data_loss() {
        for (i, formula) in crate::curve::retired_formula_fixtures()
            .into_iter()
            .enumerate()
            .filter(|(i, _)| *i != 1)
        {
            let path = blocked_test_path(&format!("retired-strict-{i}"));
            std::fs::create_dir_all(&path).unwrap();
            let mut custom = builtin_formulas().unwrap()[0].clone();
            custom.name = "Keep this user formula".into();
            let profile = LocalData {
                selected: Some(formula),
                curves: vec![custom.clone()],
                palette: Some("Teal".into()),
                ..Default::default()
            };
            let old = serde_json::to_vec_pretty(&profile).unwrap();
            let original = path.join("curves.json");
            std::fs::write(&original, &old).unwrap();
            let mut a = App::new(Some(path.clone()), false).unwrap();
            assert!(a.persistence_ok);
            assert_eq!(a.current_formula.name, "Heighway dragon");
            assert_eq!(a.local[0].formula, custom);
            assert_eq!(std::fs::read(&original).unwrap(), old);
            a.choose_palette(Palette::Blue);
            let b = App::new(Some(path.clone()), false).unwrap();
            assert_eq!(b.current_formula.name, "Heighway dragon");
            assert_eq!(b.local[0].formula, custom);
            assert_eq!(b.palette, Palette::Blue);
            std::fs::remove_dir_all(path).unwrap();
        }
    }

    #[test]
    fn retired_presets_are_absent_in_real_gallery_and_retained_click_survives_restart() {
        let path = blocked_test_path("retired-gallery");
        let mut a = App::new(Some(path.clone()), false).unwrap();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        settle(&mut a, &ctx, &mut t);
        click(&mut a, &ctx, &mut t, Pos2::new(66., 29.));
        let out = settle(&mut a, &ctx, &mut t);
        assert!(a.editor && has_label(&out, "Collections"));
        assert!(!has_label(&out, "Koch snowflake") && !has_label(&out, "Spatial Levy C"));
        let tree = first_label_position(&out, "Christmas tree");
        let trefoil = first_label_position(&out, "Trefoil");
        assert!(tree.x < trefoil.x && (tree.y - trefoil.y).abs() < 1.);
        assert!(a.choose_named("Koch snowflake").is_err());
        assert!(a.choose_named("Spatial Levy C").is_err());
        // Retained gallery card is a real interactive selection, not just a parser test.
        click(&mut a, &ctx, &mut t, trefoil);
        assert_eq!(a.current_formula.name, "Trefoil");
        assert_eq!(
            App::new(Some(path.clone()), false)
                .unwrap()
                .current_formula
                .name,
            "Trefoil"
        );
        std::fs::remove_dir_all(path).unwrap();
    }
    #[test]
    fn fractal_miniature_lod_is_bounded_and_keeps_resolvable_corners() {
        let forms = crate::curve::builtin_formulas().unwrap();
        for f in forms.iter().filter(|f| f.fractal.is_some()) {
            let mut f = f.clone();
            let fractal = f.fractal.as_mut().unwrap();
            fractal.depth = fractal.kind.max_depth().to_string();
            let c = crate::curve::compile(&f).unwrap();
            for size in [70., 260.] {
                for dpi in [1., 2.] {
                    for view in [View::Xy, View::Xz, View::Yz, View::Iso] {
                        let points: Vec<_> = c
                            .points
                            .iter()
                            .map(|p| {
                                let v = view.project_for_curve(*p, &c);
                                Pos2::new(v.x, -v.y) * (size / 7.6)
                            })
                            .collect();
                        let simplified = simplify_fractal_preview(&points, 0.25 / dpi);
                        assert_eq!(simplified.first(), points.first());
                        assert_eq!(simplified.last(), points.last());
                        for p in &points {
                            let closest = simplified
                                .windows(2)
                                .map(|pair| {
                                    let span = pair[1] - pair[0];
                                    let len = span.length_sq();
                                    let d = *p - pair[0];
                                    let u = if len > 0. {
                                        (d.dot(span) / len).clamp(0., 1.)
                                    } else {
                                        0.
                                    };
                                    (d - span * u).length_sq()
                                })
                                .fold(f32::INFINITY, f32::min);
                            assert!(closest.sqrt() <= 0.251 / dpi);
                        }
                    }
                }
            }
        }
        let corner = [Pos2::new(0., 0.), Pos2::new(1., 1.), Pos2::new(2., 0.)];
        assert_eq!(simplify_fractal_preview(&corner, 0.25), corner);
    }
    #[test]
    fn changing_attractor_catalog_lazy_and_distinct_from_easter_egg_map() {
        let mut a = app();
        let i = a
            .builtins
            .iter()
            .position(|e| e.formula.is_changing_attractor())
            .unwrap();
        assert!(a.builtins[i].curve.get().is_none());
        a.choose_named("Changing Attractor").unwrap();
        assert!(a.curve.is_changing_attractor());
        assert!(a.data().selected.unwrap().is_changing_attractor());
        a.cycle_tracking();
        assert_eq!(a.camera.zoom, 1.65);
        a.choose_named("Sin-Cos Map").unwrap();
        assert!(!a.curve.is_changing_attractor());
    }
    #[test]
    fn active_curve_shares_catalog_geometry_and_preview_is_independent() {
        let mut a = app();
        assert!(Arc::ptr_eq(&a.curve, a.entry(a.selected).curve()));
        a.choose_named("Christmas tree").unwrap();
        assert!(Arc::ptr_eq(&a.curve, a.entry(a.selected).curve()));
        let original = Arc::downgrade(&a.curve);
        let phase = a.curve.preview_point(123.25);
        a.draft.name = "Memory-test custom tree".into();
        a.preview();
        assert!(!Arc::ptr_eq(&a.curve, a.entry(a.selected).curve()));
        assert_eq!(a.curve.preview_point(123.25), phase);
        let preview = Arc::downgrade(&a.curve);
        a.save();
        assert!(preview.upgrade().is_none());
        assert!(Arc::ptr_eq(&a.curve, a.entry(a.selected).curve()));
        assert_eq!(a.curve.preview_point(123.25), phase);
        a.choose_named("Christmas tree").unwrap();
        assert!(Arc::ptr_eq(&a.curve, &original.upgrade().unwrap()));
        assert!(Arc::ptr_eq(&a.curve, a.entry(a.selected).curve()));
        a.choose_named("Sin-Cos Map").unwrap();
        assert!(Arc::ptr_eq(&a.curve, a.entry(a.selected).curve()));
        assert!(a.curve.recurrence_steps.is_some());
    }
    #[test]
    fn static_projection_cache_is_exact_and_invalidates() {
        let forms = crate::curve::builtin_formulas().unwrap();
        let curve =
            crate::curve::compile(&forms.iter().find(|f| f.name == "Christmas tree").unwrap())
                .unwrap();
        let map = crate::curve::compile(&forms.iter().find(|f| f.name == "Sin-Cos Map").unwrap())
            .unwrap();
        let ctx = crate::fonts::context();
        let mut cache = ProjectionCache::default();
        let r = Rect::from_min_size(Pos2::new(30., 40.), Vec2::new(135., 98.));
        let mut dpi = 1.;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                cache.paint(ui, r, &curve, View::Xy, Color32::GREEN, true, 1);
                let (key, mesh) = cache.0.as_ref().unwrap();
                let vertices = mesh.vertices.as_ptr();
                dpi = key.dpi;
                let actual = ctx.tessellate(
                    vec![egui::epaint::ClippedShape {
                        clip_rect: key.clip,
                        shape: projected_curve_shape(r, &curve, View::Xy, Color32::GREEN, 2),
                    }],
                    key.dpi,
                );
                let egui::epaint::Primitive::Mesh(expected) = &actual[0].primitive else {
                    panic!("expected a mesh")
                };
                assert_eq!(expected, mesh);
                cache.paint(ui, r, &curve, View::Xy, Color32::GREEN, true, 1);
                assert_eq!(cache.0.as_ref().unwrap().1.vertices.as_ptr(), vertices);
                cache.paint(ui, r, &curve, View::Xz, Color32::GOLD, true, 2);
                let key = cache.0.as_ref().unwrap().0;
                assert_eq!(key.revision, 2);
                assert_eq!(key.view, View::Xz);
                assert_eq!(key.color, Color32::GOLD);
                cache.paint(
                    ui,
                    r.translate(Vec2::new(5., 0.)),
                    &curve,
                    View::Xz,
                    Color32::GOLD,
                    true,
                    2,
                );
                assert_ne!(cache.0.as_ref().unwrap().0.rect, key.rect);
            });
        });
        ctx.set_pixels_per_point(dpi * 1.5);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                cache.paint(ui, r, &curve, View::Xy, Color32::GREEN, true, 1);
                assert_ne!(cache.0.as_ref().unwrap().0.dpi, dpi);
                cache.paint(ui, r, &map, View::Xy, Color32::GREEN, true, 3);
                assert!(cache.0.is_none());
            });
        });
    }
    #[test]
    fn projection_dots_use_static_nominal_phase_and_do_not_rebuild_cached_paths() {
        let mut a = app();
        a.fade_always = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.));
        for name in [
            "Trefoil",
            "Lissajous",
            "Orbit",
            "Rose",
            "Star knot",
            "Wave",
            "Christmas tree",
            "Sin-Cos Map",
        ] {
            a.choose_named(name).unwrap();
            a.camera.view = View::Iso;
            a.camera.phase = 123.25;
            let out = settle(&mut a, &ctx, &mut t);
            let first = a.curve.preview_point(123.25);
            let dots = |output: &egui::FullOutput| {
                output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Circle(c)
                            if c.radius == 2.2
                                && c.fill == Color32::WHITE
                                && c.center.x > screen.width() * 0.8 =>
                        {
                            Some(c.center)
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            let shown = dots(&out);
            assert_eq!(shown.len(), 3, "{name}");
            let mesh_ptrs = a
                .projection_cache
                .each_ref()
                .map(|cache| cache.0.as_ref().map(|(_, mesh)| mesh.vertices.as_ptr()));
            for (i, view) in View::SIDES.into_iter().enumerate() {
                let w = screen.width() * 0.15;
                let h = screen.height() * 0.27;
                // The exact plot rect is derived from the cached path for continuous shapes.
                if let Some((key, _)) = a.projection_cache[i].0.as_ref() {
                    let projected = view.project_for_curve(first, &a.curve);
                    let expected = key.rect.center()
                        + Vec2::new(projected.x, -projected.y)
                            * (key.rect.width().min(key.rect.height()) / 7.6);
                    assert!(shown[i].distance(expected) < 0.001, "{name} {view:?}");
                } else {
                    let text = out
                        .shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t) if t.galley.text() == view.label() => Some(t),
                            _ => None,
                        })
                        .unwrap();
                    let top = text.pos.y;
                    let cx = text.pos.x + text.galley.size().x * 0.5;
                    let font = (w * 0.11).clamp(11., 23.);
                    let rect = Rect::from_min_max(
                        Pos2::new(cx - w * 0.5, top + font * 1.5),
                        Pos2::new(cx + w * 0.5, top + h),
                    );
                    assert!(
                        shown[i].distance(projection_dot(rect, &a.curve, view, first)) < 0.001,
                        "{name} {view:?}"
                    );
                }
            }
            a.camera.phase = 672.75;
            let second = settle(&mut a, &ctx, &mut t);
            assert_ne!(first, a.curve.preview_point(672.75));
            assert_ne!(shown, dots(&second), "{name}");
            assert_eq!(
                mesh_ptrs,
                a.projection_cache
                    .each_ref()
                    .map(|cache| cache.0.as_ref().map(|(_, mesh)| mesh.vertices.as_ptr())),
                "cache rebuilt {name}"
            );
        }
    }
    #[test]
    fn spatial_fractal_tracking_starts_at_a_readable_zoom() {
        let mut a = app();
        a.local
            .push(Entry::new(crate::curve::retired_formula_fixtures()[1].clone()).unwrap());
        a.choose_named("Koch snowflake").unwrap();
        assert_eq!(a.camera.view, View::Iso);
        a.cycle_tracking();
        assert_eq!(a.camera.follow, Follow::Center);
        assert_eq!(a.camera.zoom, 1.);
        a.cycle_tracking();
        assert_eq!(a.camera.follow, Follow::Chase);
        assert_eq!(a.camera.zoom, 1.);
        a.cycle_tracking();
        assert!(a.camera.auto_tracking());
        a.cycle_tracking();
        a.choose_named("Heighway dragon").unwrap();
        a.cycle_tracking();
        assert_eq!(a.camera.zoom, 3.7);
    }
    #[test]
    fn fractals_are_lazy_until_selected_and_save_depth_without_change_to_defaults() {
        let mut a = app();
        for e in &a.builtins {
            if e.formula.fractal.is_some() {
                assert!(
                    e.curve.get().is_none(),
                    "fractals must not allocate startup geometry"
                );
            }
        }
        let name = a.current_formula.name.clone();
        let palette = a.palette;
        assert_ne!(name, "Koch snowflake");
        a.local
            .push(Entry::new(crate::curve::retired_formula_fixtures()[1].clone()).unwrap());
        a.choose_named("Koch snowflake").unwrap();
        assert!(a.curve.fractal);
        assert_eq!(a.palette, palette);
        assert!(Arc::ptr_eq(&a.curve, a.entry(a.selected).curve()));
        assert_eq!(a.curve.points.len(), 3073);
        a.draft.fractal.as_mut().unwrap().depth = "6".into();
        a.preview();
        assert_eq!(a.curve.points.len(), 12289);
        a.save();
        assert!(a
            .local
            .iter()
            .any(|e| e.formula.fractal.as_ref().is_some_and(|f| f.depth == "6")));
        a.choose_named("Heighway dragon").unwrap();
        assert_eq!(a.curve.points.len(), 2049);
        let previous = a.curve.clone();
        a.draft.fractal.as_mut().unwrap().depth = "99".into();
        a.preview();
        assert!(
            Arc::ptr_eq(&previous, &a.curve),
            "invalid depth retains previous graph"
        );
        a.choose_named(&name).unwrap();
        assert!(!a.curve.fractal);
    }
    #[test]
    fn recurrence_selection_edit_and_save_reload_preserves_type() {
        let path =
            std::env::temp_dir().join(format!("mathsaver-recurrence-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.choose_named("Sin-Cos Map").unwrap();
        assert_eq!(a.camera.view, View::Xy);
        assert!(a.curve.recurrence_steps.is_some());
        a.open_collection();
        let before = a.current_formula.clone();
        a.draft.recurrence.as_mut().unwrap().a = "NaN".into();
        a.preview();
        assert_eq!(a.current_formula, before);
        a.draft.recurrence.as_mut().unwrap().a = "0.5".into();
        a.draft.name = "My Sin-Cos".into();
        a.preview();
        a.save();
        let actual = a.current_formula.clone();
        let reopened = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(reopened.current_formula, actual);
        assert_eq!(reopened.current_formula.recurrence.unwrap().a, "0.5");
        let _ = std::fs::remove_dir_all(path);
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
    #[test]
    fn benchmark_checkbox_is_explicit_and_never_saved() {
        let mut a = app();
        assert!(!a.benchmark.requested && !a.benchmark.active());
        a.benchmark.available = true;
        a.experiment_fps_available = true;
        a.experiment_fps = ExperimentFps::Thirty;
        a.settings = true;
        a.editor = false;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let mut out = egui::FullOutput::default();
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        assert!(!has_label(&out, "Max FPS"));
        assert!(!has_label(&out, "Frame rate (test)"));
        click_label(&mut a, &ctx, &mut time, "Advanced");
        let _ = reveal_label(&mut a, &ctx, &mut time, "Frame rate (test)");
        let _ = reveal_label(&mut a, &ctx, &mut time, "30 FPS");
        let label = "Max FPS";
        let pos = reveal_label(&mut a, &ctx, &mut time, label);
        let profile_before = serde_json::to_value(a.data()).unwrap();
        click(&mut a, &ctx, &mut time, pos);
        assert!(a.benchmark.requested && !a.benchmark.active());
        assert_eq!(profile_before, serde_json::to_value(a.data()).unwrap());
        a.benchmark.start(Some("Immediate"));
        assert!(a.benchmark.active());
        let out = frame(&mut a, &ctx, &mut time, vec![]);
        let pos = reveal_label(&mut a, &ctx, &mut time, label);
        click(&mut a, &ctx, &mut time, pos);
        if !a.benchmark.requested {
            a.benchmark.stop("unchecked");
        }
        assert!(!a.benchmark.active() && !a.benchmark.requested);
    }
    #[test]
    fn compact_max_fps_is_reachable_in_advanced_settings() {
        let mut a = app();
        a.benchmark.available = true;
        a.experiment_fps_available = true;
        a.settings = true;
        a.editor = false;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(320., 240.));
        let mut frame = |events: Vec<egui::Event>| {
            time += 0.2;
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| a.ui(ctx),
            )
        };
        for label in ["Advanced", "Frame rate (test)", "Max FPS"] {
            let mut found = false;
            for step in 0..100 {
                let events = if step == 0 {
                    vec![]
                } else {
                    vec![
                        egui::Event::PointerMoved(Pos2::new(130., 180.)),
                        egui::Event::Scroll(Vec2::new(0., -40.)),
                    ]
                };
                frame(events);
                let mut out = egui::FullOutput::default();
                for _ in 0..4 {
                    out = frame(vec![]);
                }
                let pos = out.shapes.iter().find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        let p = t.pos + t.galley.size() * 0.5;
                        (screen.contains(p) && s.clip_rect.contains(p)).then_some(p)
                    }
                    _ => None,
                });
                if let Some(pos) = pos {
                    if label != "Frame rate (test)" {
                        for pressed in [true, false] {
                            frame(vec![
                                egui::Event::PointerMoved(pos),
                                egui::Event::PointerButton {
                                    pos,
                                    button: egui::PointerButton::Primary,
                                    pressed,
                                    modifiers: Default::default(),
                                },
                            ]);
                        }
                    }
                    found = true;
                    break;
                }
            }
            assert!(found, "compact settings must reach {label}");
        }
        drop(frame);
        assert!(a.benchmark.requested);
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
    fn visible_label(output: &egui::FullOutput, label: &str) -> Option<Pos2> {
        output.shapes.iter().rev().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.size() * 0.5;
                s.clip_rect.contains(p).then_some(p)
            }
            _ => None,
        })
    }
    fn reveal_label(a: &mut App, ctx: &egui::Context, t: &mut f64, label: &str) -> Pos2 {
        let out = settle(a, ctx, t);
        if let Some(p) = visible_label(&out, label) {
            return p;
        }
        for direction in [-1., 1.] {
            for _ in 0..40 {
                frame(
                    a,
                    ctx,
                    t,
                    vec![
                        egui::Event::PointerMoved(Pos2::new(430., 500.)),
                        egui::Event::Scroll(Vec2::new(0., direction * 60.)),
                    ],
                );
                let out = settle(a, ctx, t);
                if let Some(p) = visible_label(&out, label) {
                    return p;
                }
            }
        }
        panic!("Cannot reach UI label {label}")
    }
    fn click_label(a: &mut App, ctx: &egui::Context, t: &mut f64, label: &str) -> egui::FullOutput {
        let pos = reveal_label(a, ctx, t, label);
        click(a, ctx, t, pos)
    }
    // Collection card labels precede the matching value in the editor's Name field.
    fn first_label_position(output: &egui::FullOutput, label: &str) -> Pos2 {
        output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap_or_else(|| panic!("Missing UI label {label}"))
    }
    fn has_label(output: &egui::FullOutput, label: &str) -> bool {
        output
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Text(text) if text.galley.text() == label))
    }
    fn auto_badge(output: &egui::FullOutput, at: Rect) -> Option<(Vec2, egui::FontId, Color32)> {
        let center = output.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Circle(c) if c.radius == 9. && at.contains(c.center) => Some(c.center),
            _ => None,
        })?;
        output.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "A" => {
                let pos = t.pos + t.galley.size() * 0.5;
                if !at.contains(pos) || !s.clip_rect.contains(pos) {
                    return None;
                }
                let format = &t.galley.job.sections[0].format;
                let color = t.override_text_color.unwrap_or(format.color);
                Some((
                    pos - center,
                    format.font_id.clone(),
                    if color == Color32::PLACEHOLDER {
                        t.fallback_color
                    } else {
                        color
                    },
                ))
            }
            _ => None,
        })
    }
    /// Height of the complete panel, with both power readings.
    const WANTED: Option<f32> = Some(256.);
    fn assert_only_fade(output: &egui::FullOutput) {
        let b = bottom_layout(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.)),
            WANTED,
        );
        let mut visible = 0;
        for shape in &output.shapes {
            if matches!(shape.shape, egui::Shape::Noop) {
                continue;
            }
            let bounds = shape.shape.visual_bounding_rect();
            assert!(
                b.fade.expand(2.).contains_rect(bounds),
                "unexpected visible shape {bounds:?}"
            );
            visible += 1;
        }
        assert!(visible > 0, "Fade must always remain available");
    }
    #[test]
    fn actual_auto_interval_slider_persists_and_advanced_order_matches_owner() {
        let path = std::env::temp_dir().join(
            format!(
                "mathsaver-r107-slider-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            )
            .replace(['(', ')'], ""),
        );
        let _ = std::fs::remove_dir_all(&path);
        let mut a = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(a.camera.auto_interval(), 10);
        a.settings = true;
        a.experiment_fps_available = true;
        a.benchmark.available = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 1600.));
        let mut time = 0.;
        let mut frame = |a: &mut App, events: Vec<egui::Event>| {
            time += 0.1;
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| a.ui(ctx),
            )
        };
        let mut out = egui::FullOutput::default();
        for _ in 0..4 {
            out = frame(&mut a, vec![]);
        }
        assert!(
            label_position(&out, "Movement speed").y
                < label_position(&out, "Auto camera interval").y
        );
        let rect = ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::new("test-auto-interval-rect")))
            .unwrap();
        assert!(screen.contains_rect(rect));
        let pos = Pos2::new(rect.right() - 3., rect.center().y);
        frame(
            &mut a,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        out = frame(
            &mut a,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(a.camera.auto_interval(), 60);
        assert_eq!(
            App::new(Some(path.clone()), false)
                .unwrap()
                .camera
                .auto_interval(),
            60
        );
        let advanced = label_position(&out, "Advanced");
        frame(
            &mut a,
            vec![
                egui::Event::PointerMoved(advanced),
                egui::Event::PointerButton {
                    pos: advanced,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        frame(
            &mut a,
            vec![egui::Event::PointerButton {
                pos: advanced,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        for _ in 0..6 {
            out = frame(&mut a, vec![]);
        }
        assert!(label_position(&out, "Show on").y < label_position(&out, "Frame rate (test)").y);
        assert!(label_position(&out, "Frame rate (test)").y < label_position(&out, "Max FPS").y);
        assert!(label_position(&out, "Max FPS").y < label_position(&out, "Show diagnostics").y);
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn auto_interval_slider_is_reachable_and_clickable_after_scroll() {
        for dimensions in [Vec2::new(1280., 720.), Vec2::new(320., 240.)] {
            let path = blocked_test_path(&format!("r114-interval-scroll-{}", dimensions.x));
            let mut a = App::new(Some(path.clone()), false).unwrap();
            assert_eq!(a.camera.auto_interval(), 10);
            a.settings = true;
            let ctx = crate::fonts::context();
            App::apply_style(&ctx);
            let screen = Rect::from_min_size(Pos2::ZERO, dimensions);
            let pointer = if dimensions.x < 400. {
                Pos2::new(130., 180.)
            } else {
                Pos2::new(430., 500.)
            };
            let mut t = 0.;
            let mut frame = |a: &mut App, events: Vec<egui::Event>| {
                t += 0.2;
                ctx.run(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        time: Some(t),
                        events,
                        ..Default::default()
                    },
                    |ctx| a.ui(ctx),
                )
            };
            let mut clicked = false;
            for step in 0..120 {
                let events = if step == 0 {
                    vec![]
                } else {
                    vec![
                        egui::Event::PointerMoved(pointer),
                        egui::Event::Scroll(Vec2::new(0., -18.)),
                    ]
                };
                frame(&mut a, events);
                let mut out = egui::FullOutput::default();
                for _ in 0..4 {
                    out = frame(&mut a, vec![]);
                }
                if visible_label(&out, "Auto camera interval").is_none()
                    || visible_label(&out, "60 s").is_none()
                {
                    continue;
                }
                let rect = ctx
                    .data(|d| d.get_temp::<Rect>(egui::Id::new("test-auto-interval-rect")))
                    .unwrap();
                let clip = ctx
                    .data(|d| d.get_temp::<Rect>(egui::Id::new("test-auto-interval-clip")))
                    .unwrap();
                assert!(
                    screen.contains_rect(rect) && clip.contains_rect(rect),
                    "slider {rect:?}, screen {screen:?}, clip {clip:?}"
                );
                let pos = Pos2::new(rect.right() - 3., rect.center().y);
                for pressed in [true, false] {
                    frame(
                        &mut a,
                        vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: Default::default(),
                            },
                        ],
                    );
                }
                clicked = true;
                break;
            }
            assert!(
                clicked,
                "interval slider is not reachable at {dimensions:?}"
            );
            assert_eq!(a.camera.auto_interval(), 60, "{dimensions:?}");
            assert_eq!(
                App::new(Some(path.clone()), false)
                    .unwrap()
                    .camera
                    .auto_interval(),
                60
            );
            std::fs::remove_dir_all(path).unwrap();
        }
    }

    #[test]
    fn paused_idle_only_schedules_visible_diagnostics_or_real_ui_activity() {
        use std::time::Duration;
        let mut a = app();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        a.fade_always = true;
        a.shortcut(egui::Key::Space);
        frame(&mut a, &ctx, &mut time, vec![]);
        assert_eq!(a.paused_redraw_delay(&ctx, Duration::ZERO, false), None);
        a.toggle_diagnostics(true);
        assert_eq!(
            a.paused_redraw_delay(&ctx, Duration::ZERO, false),
            Some(Duration::from_secs(1))
        );
        assert_eq!(
            a.paused_redraw_delay(&ctx, Duration::ZERO, true),
            Some(Duration::from_millis(33))
        );
        a.fade_always = false;
        a.last_ui_activity = Some(-100.);
        frame(&mut a, &ctx, &mut time, vec![]);
        assert_eq!(a.paused_redraw_delay(&ctx, Duration::ZERO, false), None);
    }

    #[test]
    fn space_pause_preserves_fade_editor_and_profile_without_new_controls() {
        let mut a = app();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let data = a.data();
        for _ in 0..4 {
            frame(&mut a, &ctx, &mut time, vec![]);
        }
        let phase = a.camera.phase;
        a.native_shortcut(&ctx, egui::Key::Space);
        assert!(a.paused);
        assert_eq!(a.camera.phase, phase);
        a.native_shortcut(&ctx, egui::Key::Space);
        assert!(!a.paused);
        a.typing = true;
        a.native_shortcut(&ctx, egui::Key::Space);
        assert!(!a.paused);
        a.typing = false;
        a.editor = true;
        a.native_shortcut(&ctx, egui::Key::Space);
        assert!(!a.paused);
        a.editor = false;
        a.shortcut(egui::Key::Space);
        a.shortcut(egui::Key::F);
        let hidden = frame(&mut a, &ctx, &mut time, vec![]);
        assert_only_fade(&hidden);
        assert!(a.paused);
        a.native_shortcut(&ctx, egui::Key::Space);
        assert!(!a.paused);
        assert_eq!(a.data(), data, "session pause must not persist to profile");
    }

    #[test]
    fn fade_control_click_and_f_restore_only_dimmed_control() {
        let mut a = app();
        a.toggle_diagnostics(true);
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let b = bottom_layout(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.)),
            WANTED,
        );
        for _ in 0..4 {
            frame(&mut a, &ctx, &mut time, vec![]);
        }
        let zoom = a.camera.zoom;
        let palette = a.palette;
        click(&mut a, &ctx, &mut time, b.fade.center());
        assert!(a.focus);
        let hidden = frame(
            &mut a,
            &ctx,
            &mut time,
            vec![egui::Event::PointerMoved(Pos2::new(700., 350.))],
        );
        assert_only_fade(&hidden);
        assert!(hidden.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Circle(c) if c.radius==9. && c.stroke.color==a.palette.color().gamma_multiply(0.40))));
        click(&mut a, &ctx, &mut time, b.fade.center());
        assert!(!a.focus);
        assert_eq!(a.camera.zoom, zoom);
        assert_eq!(a.palette, palette);
        a.native_shortcut(&ctx, egui::Key::F);
        assert!(a.focus);
        let hidden = frame(
            &mut a,
            &ctx,
            &mut time,
            vec![egui::Event::PointerMoved(Pos2::new(700., 350.))],
        );
        assert_only_fade(&hidden);
        a.native_shortcut(&ctx, egui::Key::F);
        assert!(!a.focus);
    }
    #[test]
    fn auto_fade_idle_click_cycle_and_f_restore_previous_visible_mode() {
        let mut a = app();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let fade = bottom_layout(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.)),
            None,
        )
        .fade;
        let ring = |out: &egui::FullOutput| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Circle(c) if c.radius == 9. && fade.contains(c.center) => {
                        Some(c.stroke.color)
                    }
                    _ => None,
                })
                .unwrap()
        };
        let full = settle(&mut a, &ctx, &mut time);
        assert!(!a.fade_always && !a.focus);
        // Keep the pointer over the existing control while becoming idle.
        frame(
            &mut a,
            &ctx,
            &mut time,
            vec![egui::Event::PointerMoved(fade.center())],
        );
        let cached = a
            .projection_cache
            .each_ref()
            .map(|cache| cache.0.as_ref().unwrap().1.vertices.as_ptr());
        time += AUTO_FADE_DELAY + AUTO_FADE_DURATION + 1.;
        let idle = frame(&mut a, &ctx, &mut time, vec![]);
        assert!(idle
            .shapes
            .iter()
            .all(|s| matches!(s.shape, egui::Shape::Noop)));
        assert!(!a.focus && !a.fade_always);
        let next = frame(&mut a, &ctx, &mut time, vec![]);
        assert!(next
            .shapes
            .iter()
            .all(|s| matches!(s.shape, egui::Shape::Noop)));
        assert!(
            !ctx.is_pointer_over_area(),
            "fully hidden Auto has no hit targets"
        );
        assert_eq!(
            cached,
            a.projection_cache.each_ref().map(|cache| cache
                .0
                .as_ref()
                .unwrap()
                .1
                .vertices
                .as_ptr())
        );
        let mode_mark = |out: &egui::FullOutput| {
            out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Circle(c) if c.radius == 1.7 && fade.expand(2.).contains(c.center) => {
                    Some(c.fill)
                }
                _ => None,
            })
        };
        assert_eq!(mode_mark(&full), None);
        assert_eq!(
            auto_badge(&full, fade).map(|(_, font, color)| (font, color)),
            Some((egui::FontId::proportional(10.), ring(&full)))
        );

        let awake = frame(
            &mut a,
            &ctx,
            &mut time,
            vec![egui::Event::PointerMoved(Pos2::new(700., 350.))],
        );
        assert_eq!(ring(&awake), ring(&full));
        assert_eq!(auto_badge(&awake, fade), auto_badge(&full, fade));
        click(&mut a, &ctx, &mut time, fade.center());
        assert!(a.focus && !a.fade_always);
        let hidden = frame(&mut a, &ctx, &mut time, vec![]);
        assert_only_fade(&hidden);
        assert_eq!(auto_badge(&hidden, fade), None);
        assert_eq!(mode_mark(&hidden), None);
        click(&mut a, &ctx, &mut time, fade.center());
        assert!(!a.focus && a.fade_always);
        frame(
            &mut a,
            &ctx,
            &mut time,
            vec![egui::Event::PointerMoved(Pos2::new(700., 350.))],
        );
        time += 10.;
        let always = frame(&mut a, &ctx, &mut time, vec![]);
        assert_eq!(ring(&always), ring(&full));
        assert_eq!(mode_mark(&always), Some(ring(&always)));
        assert_eq!(auto_badge(&always, fade), None);
        a.native_shortcut(&ctx, egui::Key::F);
        assert!(a.focus && a.fade_always);
        a.native_shortcut(&ctx, egui::Key::F);
        assert!(!a.focus && a.fade_always);
        click(&mut a, &ctx, &mut time, fade.center());
        assert!(!a.focus && !a.fade_always);
        frame(
            &mut a,
            &ctx,
            &mut time,
            vec![egui::Event::PointerMoved(Pos2::new(700., 350.))],
        );
        time += 9.;
        let hidden_again = frame(&mut a, &ctx, &mut time, vec![]);
        assert!(hidden_again
            .shapes
            .iter()
            .all(|s| matches!(s.shape, egui::Shape::Noop)));
        a.settings = true;
        let menu = settle(&mut a, &ctx, &mut time);
        assert!(has_label(&menu, "Settings"));
        assert_eq!(ring(&menu), ring(&full));
        assert_eq!(auto_badge(&menu, fade), auto_badge(&full, fade));
        a.settings = false;
        a.native_shortcut(&ctx, egui::Key::F);
        assert!(a.focus && !a.fade_always);
        a.native_shortcut(&ctx, egui::Key::F);
        assert!(!a.focus && !a.fade_always);
        // Mode is session-only: no profile field or settings write.
        assert!(!app().fade_always);
    }
    #[test]
    fn auto_fade_transitions_to_zero_and_wakes_diagnostics_at_narrow_size() {
        let mut a = app();
        a.toggle_diagnostics(true);
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(320., 240.));
        let sample = |a: &mut App, time: f64, events: Vec<egui::Event>| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| a.ui(ctx),
            )
        };
        for time in [0., 0.1, 0.2] {
            sample(&mut a, time, vec![]);
        }
        let full = sample(&mut a, 0.3, vec![]);
        let fade = bottom_layout(screen, WANTED).fade;
        let alpha = |out: &egui::FullOutput| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Circle(c) if c.radius == 9. && fade.contains(c.center) => {
                        Some(c.stroke.color.a())
                    }
                    _ => None,
                })
                .unwrap()
        };
        let intermediate = sample(&mut a, AUTO_FADE_DELAY + AUTO_FADE_DURATION / 2., vec![]);
        assert!((i32::from(alpha(&intermediate)) * 2 - i32::from(alpha(&full))).abs() <= 2);
        assert_eq!(auto_badge(&full, fade).unwrap().2.a(), alpha(&full));
        assert_eq!(
            auto_badge(&intermediate, fade).unwrap().2.a(),
            alpha(&intermediate)
        );
        let hidden = sample(&mut a, 5., vec![]);
        assert!(hidden
            .shapes
            .iter()
            .all(|s| matches!(s.shape, egui::Shape::Noop)));
        assert!(a.diagnostics.enabled && !a.focus);
        // A direct press/release at the old invisible eye wakes, but must
        // not activate the unseen control on that first click.
        for (now, pressed) in [(5.05, true), (5.06, false)] {
            sample(
                &mut a,
                now,
                vec![egui::Event::PointerButton {
                    pos: fade.center(),
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
        assert!(!a.focus && !a.fade_always);
        let awake = sample(
            &mut a,
            5.1,
            vec![egui::Event::PointerMoved(Pos2::new(160., 120.))],
        );
        assert!(awake
            .shapes
            .iter()
            .any(|s| !matches!(s.shape, egui::Shape::Noop)));
        // F is explicitly manual Hide; it retains the eye and resets Auto on return.
        a.native_shortcut(&ctx, egui::Key::F);
        let manual = sample(&mut a, 20., vec![]);
        assert!(
            a.focus
                && manual
                    .shapes
                    .iter()
                    .any(|s| !matches!(s.shape, egui::Shape::Noop))
        );
        a.native_shortcut(&ctx, egui::Key::F);
        let visible = sample(&mut a, 20.1, vec![]);
        assert!(
            !a.focus
                && visible
                    .shapes
                    .iter()
                    .any(|s| !matches!(s.shape, egui::Shape::Noop))
        );
        a.settings = true;
        // Egui sizes a newly opened Area on its first frame.
        for time in [50., 50.1, 50.2] {
            sample(&mut a, time, vec![]);
        }
        let settings = sample(&mut a, 50.3, vec![]);
        assert!(has_label(&settings, "Settings"));
    }
    #[test]
    fn actual_track_button_cycles_coalesced_native_clicks_and_rendered_control() {
        let mut a = app();
        a.choose_named("Trefoil").unwrap();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.));
        let track = bottom_layout(screen, None).track;
        let pos = track.center();
        a.fade_always = true;
        for _ in 0..4 {
            frame(&mut a, &ctx, &mut time, vec![]);
        }
        let native_click = |a: &mut App, t: &mut f64| {
            frame(
                a,
                &ctx,
                t,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    },
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: Default::default(),
                    },
                ],
            )
        };
        for (follow, auto, zoom) in [
            (Follow::Center, false, crate::camera::MAX_ZOOM),
            (Follow::Chase, false, 3.),
            (Follow::Chase, true, 3.),
            (Follow::Orbit, false, 1.),
        ] {
            native_click(&mut a, &mut time);
            eprintln!(
                "R95_CLICK follow={:?} auto={} zoom={}",
                a.camera.follow,
                a.camera.auto_tracking(),
                a.camera.zoom
            );
            assert_eq!(a.camera.follow, follow);
            assert_eq!(a.camera.auto_tracking(), auto);
            assert_eq!(a.camera.zoom, zoom);
            let output = frame(&mut a, &ctx, &mut time, vec![]);
            assert!(output.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Circle(c) if c.radius==9. && track.contains(c.center) && c.stroke.width==if follow==Follow::Orbit {1.3} else {2.})));
            assert_eq!(auto_badge(&output, track).is_some(), auto);
        }
        a.fade_always = false;
        frame(
            &mut a,
            &ctx,
            &mut time,
            vec![egui::Event::PointerMoved(pos)],
        );
        time += AUTO_FADE_DELAY + AUTO_FADE_DURATION + 1.;
        let hidden = frame(&mut a, &ctx, &mut time, vec![]);
        assert!(hidden
            .shapes
            .iter()
            .all(|s| matches!(s.shape, egui::Shape::Noop)));
        // No invisible target: pointer movement wakes the UI before clicking.
        frame(
            &mut a,
            &ctx,
            &mut time,
            vec![egui::Event::PointerMoved(pos + Vec2::new(1., 0.))],
        );
        native_click(&mut a, &mut time);
        assert_eq!(a.camera.follow, Follow::Center);
    }
    #[test]
    fn both_auto_controls_use_matching_badges_after_real_clicks() {
        let mut a = app();
        a.choose_named("Trefoil").unwrap();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let b = bottom_layout(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.)),
            None,
        );
        let initial = settle(&mut a, &ctx, &mut time);
        assert_eq!(auto_badge(&initial, b.track), None);
        assert!(auto_badge(&initial, b.fade).is_some());
        for _ in 0..3 {
            click(&mut a, &ctx, &mut time, b.track.center());
        }
        assert!(a.camera.auto_tracking());
        frame(
            &mut a,
            &ctx,
            &mut time,
            vec![egui::Event::PointerMoved(Pos2::new(700., 350.))],
        );
        let out = settle(&mut a, &ctx, &mut time);
        let (track_offset, track_font, track_color) = auto_badge(&out, b.track).unwrap();
        let (fade_offset, fade_font, fade_color) = auto_badge(&out, b.fade).unwrap();
        assert!((track_offset - fade_offset).length() <= 1.);
        assert!((track_offset - Vec2::new(9., -9.)).length() <= 1.);
        assert_eq!(track_font, fade_font);
        assert_eq!(track_font, egui::FontId::proportional(10.));
        // Each badge retains the palette tint and opacity of its own contour.
        for (target, badge_color) in [(b.track, track_color), (b.fade, fade_color)] {
            assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.radius == 9. && target.contains(c.center) && c.stroke.color == badge_color)));
        }
        // Opening Settings through the real menu retains both Auto indicators.
        click(&mut a, &ctx, &mut time, Pos2::new(66.2, 29.4));
        let menu = settle(&mut a, &ctx, &mut time);
        assert!(a.editor && has_label(&menu, "Collections"));
        click_label(&mut a, &ctx, &mut time, "Settings");
        assert!(a.settings);
        let settings = settle(&mut a, &ctx, &mut time);
        assert!(has_label(&settings, "Settings"));
        assert!(auto_badge(&settings, b.track).is_some());
        assert!(auto_badge(&settings, b.fade).is_some());
    }
    #[test]
    fn track_button_preserves_two_clicks_in_one_delayed_input_frame() {
        let mut a = app();
        a.choose_named("Trefoil").unwrap();
        a.fade_always = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let pos = bottom_layout(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.)),
            None,
        )
        .track
        .center();
        for _ in 0..4 {
            frame(&mut a, &ctx, &mut time, vec![]);
        }
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(
            &mut a,
            &ctx,
            &mut time,
            vec![
                egui::Event::PointerMoved(pos),
                press(true),
                press(false),
                press(true),
                press(false),
            ],
        );
        eprintln!(
            "R95_DOUBLE follow={:?} auto={} zoom={}",
            a.camera.follow,
            a.camera.auto_tracking(),
            a.camera.zoom
        );
        assert_eq!(a.camera.follow,Follow::Chase,"two completed intentional clicks must not collapse even if the previous expensive render delayed the event loop");
        assert_eq!(a.camera.zoom, 3.);
        let out = frame(&mut a, &ctx, &mut time, vec![]);
        assert!(out.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Circle(c) if c.radius==9. && c.center.distance(pos)<1. && c.stroke.width==2.)));
        // A release from a press owned in the previous frame and one full
        // new click must also be retained. Here Chase -> Auto -> Orbit.
        frame(&mut a, &ctx, &mut time, vec![press(true)]);
        frame(
            &mut a,
            &ctx,
            &mut time,
            vec![press(false), press(true), press(false)],
        );
        assert_eq!(a.camera.follow, Follow::Orbit);
        assert!(!a.camera.auto_tracking());
        // Unrelated outside pairs and a dragged press must not add activations.
        let outside = Pos2::new(700., 350.);
        let outside_event = |pressed| egui::Event::PointerButton {
            pos: outside,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(
            &mut a,
            &ctx,
            &mut time,
            vec![
                egui::Event::PointerMoved(outside),
                outside_event(true),
                outside_event(false),
                egui::Event::PointerMoved(pos),
                press(true),
                egui::Event::PointerMoved(outside),
                outside_event(false),
                egui::Event::PointerMoved(pos),
                press(true),
                press(false),
            ],
        );
        assert_eq!(a.camera.follow, Follow::Center);
        assert!(!a.camera.auto_tracking());
    }
    #[test]
    fn actual_egui_pointer_and_text_workflow() {
        let mut a = app();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let mut out = frame(&mut a, &ctx, &mut time, vec![]);
        for _ in 0..3 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        let xy = label_position(&out, "XY");
        click(&mut a, &ctx, &mut time, xy + Vec2::new(0., 60.));
        assert_eq!(a.camera.view, View::Xy);
        click(&mut a, &ctx, &mut time, Pos2::new(66., 29.));
        assert!(a.editor && !a.settings);
        let menu = settle(&mut a, &ctx, &mut time);
        assert!(has_label(&menu, "Collections") && !has_label(&menu, "Search curves"));
        for _ in 0..3 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        let trefoil = first_label_position(&out, "Trefoil");
        click(&mut a, &ctx, &mut time, trefoil - Vec2::new(0., 25.));
        assert_eq!(a.current_formula.name, "Trefoil");
        let name = reveal_label(&mut a, &ctx, &mut time, "Name");
        click(&mut a, &ctx, &mut time, name + Vec2::new(110., 0.));
        frame(&mut a, &ctx, &mut time, vec![egui::Event::Text("x".into())]);
        assert!(a.typing);
        a.shortcut(egui::Key::F);
        assert!(!a.focus);
        // Keep the draft and complete the existing save/proposal workflow.
        a.draft.name = "Test native save".into();
        a.preview();
        out = frame(&mut a, &ctx, &mut time, vec![]);
        let save = reveal_label(&mut a, &ctx, &mut time, "Save locally");
        click(&mut a, &ctx, &mut time, save);
        assert!(a.local.iter().any(|e| e.formula.name == "Test native save"));
        out = frame(&mut a, &ctx, &mut time, vec![]);
        let propose = reveal_label(&mut a, &ctx, &mut time, "Propose to collection");
        click(&mut a, &ctx, &mut time, propose);
        assert!(a
            .export_json
            .as_ref()
            .is_some_and(|s| s.json().contains("Test native save")));
        a.shortcut(egui::Key::F);
        let hidden = frame(&mut a, &ctx, &mut time, vec![]);
        assert_only_fade(&hidden);
        a.shortcut(egui::Key::F);
        assert!(a.editor && a.export_json.is_some());
    }
    #[test]
    fn proposal_review_is_explicit_and_edit_invalidates_snapshot() {
        let mut a = app();
        a.open_collection();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        let mut out = frame(&mut a, &ctx, &mut t, vec![]);
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut t, vec![]);
        }
        assert!(!has_label(&out, "Open filled issue form"));
        assert!(a
            .open_reviewed_issue_with(|_| panic!("No reviewed proposal"))
            .is_err());
        let pos = reveal_label(&mut a, &ctx, &mut t, "Propose to collection");
        click(&mut a, &ctx, &mut t, pos);
        let _ = reveal_label(&mut a, &ctx, &mut t, "Review the public GitHub issue");
        let _ = reveal_label(&mut a, &ctx, &mut t, "HerrIves/math-screensaver");
        // The FHD panel fits the proposal; shorter viewports must scroll to
        // reach all the actions instead of clipping the confirmation.
        for _ in 0..5 {
            out = frame(
                &mut a,
                &ctx,
                &mut t,
                vec![
                    egui::Event::PointerMoved(Pos2::new(430., 500.)),
                    egui::Event::Scroll(Vec2::new(0., -330.)),
                ],
            );
        }
        let _ = reveal_label(&mut a, &ctx, &mut t, "Open filled issue form");
        let _ = reveal_label(&mut a, &ctx, &mut t, "Export JSON");
        let _ = reveal_label(&mut a, &ctx, &mut t, "Copy issue body");
        assert!(a.export_json.is_some());
        let mut launches = 0;
        a.open_reviewed_issue_with(|p| {
            assert_eq!(serde_json::from_str::<Formula>(p.json()).unwrap(), a.draft);
            launches += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(launches, 1);
        // Even a direct stale/invalid draft mutation cannot get past the guard.
        a.draft.name = "Changed formula".into();
        assert!(a
            .open_reviewed_issue_with(|_| panic!("Stale proposal"))
            .is_err());
        let old_x = a.draft.x.clone();
        a.draft.x = "unsupported()".into();
        assert!(a
            .open_reviewed_issue_with(|_| panic!("Invalid formula"))
            .is_err());
        a.draft.x = old_x;
        // A normal edit also clears the prior review.
        a.preview();
        assert!(a.export_json.is_none());
        out = frame(&mut a, &ctx, &mut t, vec![]);
        assert!(!has_label(&out, "Open filled issue form"));
        let pos = reveal_label(&mut a, &ctx, &mut t, "Propose to collection");
        click(&mut a, &ctx, &mut t, pos);
        assert!(a
            .export_json
            .as_ref()
            .is_some_and(|p| p.json().contains("Changed formula")));
        a.close_collection();
        assert!(a.export_json.is_none());
    }
    #[test]
    fn particle_palette_is_always_matched_and_preserves_old_profiles() {
        let path =
            std::env::temp_dir().join(format!("mathsaver-particle-palette-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        for (i, flag) in [
            "",
            ",\"match_particle_palette\":false",
            ",\"match_particle_palette\":true",
        ]
        .into_iter()
        .enumerate()
        {
            let profile = path.join(i.to_string());
            std::fs::create_dir_all(&profile).unwrap();
            let raw = format!(
                r#"{{"curves":[],"point_effect":"Spark Flint","palette":"Neon Arc","speed":0.55{flag}}}"#
            );
            std::fs::write(profile.join("curves.json"), &raw).unwrap();
            let mut a = App::new(Some(profile.clone()), false).unwrap();
            assert!(a.particle_palette_matches());
            assert_eq!(a.data().match_particle_palette, i == 2);
            assert_eq!(
                std::fs::read_to_string(profile.join("curves.json")).unwrap(),
                raw
            );
            let formula = a.current_formula.clone();
            assert_eq!(a.palette, Palette::NeonArc);
            assert_eq!(a.point_effect, PointEffect::SparkFlint);
            assert_eq!(a.camera.speed(), 0.55);
            a.settings = true;
            let ctx = crate::fonts::context();
            App::apply_style(&ctx);
            let mut time = 0.;
            let out = settle(&mut a, &ctx, &mut time);
            assert!(!has_label(&out, "Match particles to palette"));
            a.choose_palette(Palette::Pink);
            let reopened = App::new(Some(profile.clone()), false).unwrap();
            assert!(reopened.particle_palette_matches());
            assert_eq!(reopened.data().match_particle_palette, i == 2);
            assert_eq!(
                reopened.store.load().unwrap().match_particle_palette,
                i == 2
            );
            assert_eq!(reopened.palette, Palette::Pink);
            assert_eq!(reopened.point_effect, PointEffect::SparkFlint);
            assert_eq!(reopened.camera.speed(), 0.55);
            assert_eq!(reopened.current_formula, formula);
            // The older strict schema's primary projection still cannot contain
            // this newer field; the full extension keeps the effective setting.
            assert_eq!(
                std::fs::read_to_string(profile.join("curves.json")).unwrap(),
                raw
            );
            let generation = std::fs::read_dir(&profile)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| {
                    path.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("curves-v1-")
                })
                .expect("older-compatible generation");
            let projected = std::fs::read_to_string(generation).unwrap();
            assert!(!projected.contains("match_particle_palette"));
        }
        let compatible = path.join("compatible");
        std::fs::create_dir_all(&compatible).unwrap();
        std::fs::write(
            compatible.join("curves.json"),
            r#"{"curves":[],"point_effect":"Comet","palette":"Gold","speed":0.55}"#,
        )
        .unwrap();
        let mut a = App::new(Some(compatible.clone()), false).unwrap();
        assert!(a.particle_palette_matches());
        a.choose_palette(Palette::Pink);
        let saved = std::fs::read_to_string(compatible.join("curves.json")).unwrap();
        assert!(saved.contains("Pink"));
        assert!(!saved.contains("match_particle_palette"));
        assert!(!std::fs::read_dir(&compatible).unwrap().any(|entry| {
            let name = entry.unwrap().file_name();
            let name = name.to_string_lossy();
            name.contains("extension") || name.starts_with("curves-v1-")
        }));
        let _ = std::fs::remove_dir_all(path);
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
        let ctx = crate::fonts::context();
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
        assert!(!out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.radius == 10. && c.fill == Palette::Gold.color())));
        click(&mut a, &ctx, &mut time, Pos2::new(66., 29.));
        let menu = settle(&mut a, &ctx, &mut time);
        click(&mut a, &ctx, &mut time, label_position(&menu, "Settings"));
        assert!(a.settings);
        out = settle(&mut a, &ctx, &mut time);
        assert!(label_position(&out, "Point effect").y < label_position(&out, "Palette").y);
        assert!(has_label(&out, "Base colors"));
        click(&mut a, &ctx, &mut time, swatch_pos(&out, Palette::Pink));
        assert_eq!(a.palette, Palette::Pink);
        let key = |key, pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Default::default(),
        };
        frame(
            &mut a,
            &ctx,
            &mut time,
            vec![egui::Event::PointerMoved(Pos2::new(700., 350.))],
        );
        frame(&mut a, &ctx, &mut time, vec![key(egui::Key::Tab, true)]);
        let focused = frame(&mut a, &ctx, &mut time, vec![key(egui::Key::Tab, false)]);
        assert_eq!(
            ctx.style().visuals.selection.stroke.color,
            theme_accent(Palette::Pink)
        );
        let selected = swatch_pos(&focused, Palette::Pink);
        let next = swatch_pos(&focused, Palette::Neon);
        assert!(focused.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.radius==12. && c.center==selected && c.stroke.color==theme_accent(Palette::Pink))));
        assert!(focused.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect.contains(next) && r.rect.width()>25. && r.stroke.color==Color32::WHITE)));
        assert!(!focused.shapes.iter().any(
            |s| matches!(&s.shape, egui::Shape::Circle(c) if c.radius==12. && c.center==next)
        ));
        frame(&mut a, &ctx, &mut time, vec![key(egui::Key::Space, true)]);
        assert_eq!(a.palette, Palette::Neon);
        drop(a);
        let reopened = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(reopened.palette, Palette::Neon);
        assert_eq!(reopened.current_formula, chosen);
        assert_eq!(reopened.local.len(), 1);
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn graphite_accents_are_readable_for_every_material() {
        fn luminance(c: Color32) -> f64 {
            let channel = |v: u8| {
                let v = f64::from(v) / 255.;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
        }
        let contrast = |a, b| {
            let a = luminance(a);
            let b = luminance(b);
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        assert!(contrast(TEXT, CONTROL_BG) >= 4.5);
        assert!(contrast(MUTED, CONTROL_BG) >= 4.5);
        for palette in Palette::ALL {
            let accent = theme_accent(palette);
            assert!(
                contrast(accent, selected_fill(accent)) >= 4.5,
                "{palette:?}: unreadable selected accent"
            );
            assert!(contrast(ON_ACCENT, accent) >= 4.5, "{palette:?}");
        }
        assert_eq!(theme_accent(Palette::Blue), Palette::Blue.color());
        assert_eq!(theme_accent(Palette::Garland), Palette::Garland.color());
        assert_eq!(
            theme_accent(Palette::SilverChrome),
            Palette::SilverChrome.color()
        );
    }
    #[test]
    fn palette_display_aliases_preserve_storage_and_cover_both_rows() {
        let expected = [
            (Palette::Gold, "Gold", "Amber"),
            (Palette::Neon, "Neon", "Lime"),
            (Palette::Silver, "Silver", "Ice"),
            (Palette::Stardust, "Stardust", "Lavender"),
        ];
        for (palette, stored, shown) in expected {
            assert_eq!(palette_name(palette), shown);
            assert_eq!(palette.label(), stored);
            assert_eq!(palette_from_profile(Some(stored)), Some(palette));
            assert_eq!(palette_from_profile(Some(shown)), Some(palette));
        }
        let rows: Vec<_> = SIMPLE_PALETTES
            .iter()
            .chain(MATERIAL_PALETTES)
            .chain(ELEMENT_PALETTES)
            .copied()
            .collect();
        assert_eq!(rows.len(), Palette::ALL.len());
        for palette in Palette::ALL {
            assert_eq!(rows.iter().filter(|p| **p == palette).count(), 1);
        }
        assert_eq!(ELEMENT_PALETTES.last(), Some(&Palette::Garland));
    }

    #[test]
    fn retired_electric_profiles_load_as_corona_and_keep_user_data_on_save() {
        for (i, alias) in ["Electric Fork", "18", "Electric Gap", "19"]
            .into_iter()
            .enumerate()
        {
            let path = std::env::temp_dir().join(format!(
                "mathsaver-retired-electric-{}-{i}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            let mut a = App::new(Some(path.clone()), false).unwrap();
            let original = a.current_formula.clone();
            let mut old = a.data();
            old.palette = Some(alias.into());
            old.speed = Some(0.37);
            old.curves.push(original.clone());
            a.store.save(&old).unwrap();
            drop(a);
            let mut reopened = App::new(Some(path.clone()), false).unwrap();
            assert_eq!(reopened.palette, Palette::ElectricCorona, "{alias}");
            assert_eq!(reopened.current_formula, original);
            assert_eq!(reopened.store.load().unwrap(), old);
            assert_eq!(
                palette_from_profile(Some(alias)),
                Some(Palette::ElectricCorona)
            );
            reopened.remember_settings("palette migration");
            let saved = reopened.store.load().unwrap();
            assert_eq!(saved.palette.as_deref(), Some("Electric Corona"));
            assert_eq!(saved.curves, old.curves);
            assert_eq!(saved.selected, old.selected);
            assert_eq!(saved.speed, old.speed);
            assert_eq!(saved.point_effect, old.point_effect);
            assert_eq!(saved.match_particle_palette, old.match_particle_palette);
            assert_eq!(saved.display, old.display);
            let _ = std::fs::remove_dir_all(path);
        }
    }

    #[test]
    fn retired_electric_clock_preference_is_read_only_fallback_to_corona() {
        for (i, (alias, gap, corona, expected)) in [
            ("Electric Gap", true, None, true),
            ("19", false, None, false),
            ("Electric Gap", true, Some(false), false),
            ("19", false, Some(true), true),
        ]
        .into_iter()
        .enumerate()
        {
            let path = std::env::temp_dir().join(format!(
                "mathsaver-retired-electric-clock-{}-{i}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            let mut a = App::new(Some(path.clone()), false).unwrap();
            a.choose_named("Christmas tree").unwrap();
            let mut old = a.data();
            old.palette = Some(alias.into());
            a.store.save(&old).unwrap();
            a.store.set_clock_preference("Electric Gap", gap).unwrap();
            a.store.set_clock_preference("Garland", false).unwrap();
            if let Some(value) = corona {
                a.store
                    .set_clock_preference("Electric Corona", value)
                    .unwrap();
            }
            let clock_path = path.join("tree-clock-preferences.json");
            let before = std::fs::read(&clock_path).unwrap();
            drop(a);
            let mut reopened = App::new(Some(path.clone()), false).unwrap();
            assert_eq!(reopened.palette, Palette::ElectricCorona);
            assert_eq!(reopened.clock_enabled(), expected);
            assert_eq!(reopened.store.load().unwrap(), old);
            assert_eq!(std::fs::read(&clock_path).unwrap(), before);
            reopened.remember_settings("palette migration");
            assert_eq!(
                reopened.store.load().unwrap().palette.as_deref(),
                Some("Electric Corona")
            );
            assert_eq!(std::fs::read(&clock_path).unwrap(), before);
            drop(reopened);
            let mut reopened = App::new(Some(path.clone()), false).unwrap();
            assert_eq!(reopened.clock_enabled(), expected);
            reopened.settings = true;
            let ctx = crate::fonts::context();
            App::apply_style(&ctx);
            let mut time = 0.;
            click_label(&mut reopened, &ctx, &mut time, "Show clock");
            assert_eq!(reopened.clock_enabled(), !expected);
            let saved = reopened.store.clock_preferences().unwrap();
            assert_eq!(saved.get("Electric Corona"), Some(&!expected));
            assert_eq!(saved.get("Electric Gap"), Some(&gap));
            assert_eq!(saved.get("Garland"), Some(&false));
            drop(reopened);
            let _ = std::fs::remove_dir_all(path);
        }
    }

    #[test]
    fn diagnostics_settings_omit_retired_electric_row() {
        let mut a = app();
        a.settings = true;
        a.toggle_diagnostics(true);
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut out = egui::FullOutput::default();
        for i in 0..5 {
            out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1920., 1200.))),
                    time: Some(i as f64 * 0.2),
                    ..Default::default()
                },
                |ctx| a.ui(ctx),
            );
        }
        let pos = |p: Palette| visible_label(&out, swatch_label(p)).expect("visible palette");
        let lightning = pos(Palette::ElectricLightning);
        let corona = pos(Palette::ElectricCorona);
        let arrow = pos(Palette::YellowArrow);
        let garland = pos(Palette::Garland);
        assert!(lightning.x < corona.x && (lightning.y - corona.y).abs() < 7.);
        assert!(
            visible_label(&out, "Electric\nGap").is_none(),
            "retired Gap still visible"
        );
        assert!(visible_label(&out, "Electric\nFork").is_none());
        assert!(arrow.y > corona.y && arrow.y - corona.y < 75.);
        assert!((arrow.y - garland.y).abs() < 7.);
    }

    #[test]
    fn native_material_atlas_has_nineteen_distinct_cells_and_a_retired_slot() {
        let image = material_atlas_image();
        assert_eq!(image.size, [MATERIAL_ATLAS_W, MATERIAL_ATLAS_H]);
        let mut cells = Vec::new();
        for index in 0..20 {
            let x = (index % 3) * MATERIAL_CELL;
            let y = (index / 3) * MATERIAL_CELL;
            let cell: Vec<_> = (y..y + MATERIAL_CELL)
                .flat_map(|row| {
                    image.pixels
                        [row * MATERIAL_ATLAS_W + x..row * MATERIAL_ATLAS_W + x + MATERIAL_CELL]
                        .iter()
                        .copied()
                })
                .collect();
            if index == 18 {
                assert!(cell.iter().all(|c| *c == Color32::TRANSPARENT));
                continue;
            }
            assert_eq!(cell[0].a(), 0);
            assert_eq!(cell[MATERIAL_CELL - 1].a(), 0);
            assert_eq!(cell[(MATERIAL_CELL - 1) * MATERIAL_CELL].a(), 0);
            assert_eq!(cell[MATERIAL_CELL * MATERIAL_CELL - 1].a(), 0);
            assert!(cell.iter().any(|c| c.a() == 255 && *c != Color32::BLACK));
            assert!(!cells.contains(&cell));
            cells.push(cell);
        }
    }
    #[test]
    fn actual_material_previews_have_same_twenty_point_diameter_as_base_swatch() {
        let mut a = app();
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut output = egui::FullOutput::default();
        for i in 0..5 {
            output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1920., 1200.))),
                    time: Some(i as f64 * 0.2),
                    ..Default::default()
                },
                |ctx| a.ui(ctx),
            );
        }
        let texture = a.material_preview.as_ref().unwrap().id();
        let previews = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == texture => Some(mesh.calc_bounds()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(previews.len(), 18);
        for rect in previews {
            assert_eq!(
                rect.size(),
                Vec2::splat(20.),
                "material preview is not a circle-sized swatch"
            );
        }
        let base = output.shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.radius == 10. && SIMPLE_PALETTES.iter().any(|p| p.color() == c.fill))).count();
        assert_eq!(base, 8);
    }

    #[test]
    fn yellow_arrow_and_garland_share_their_own_final_palette_row() {
        let mut a = app();
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut out = egui::FullOutput::default();
        for i in 0..5 {
            out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1920., 1080.))),
                    time: Some(i as f64 * 0.2),
                    ..Default::default()
                },
                |ctx| a.ui(ctx),
            );
        }
        let pos = |p: Palette| visible_label(&out, swatch_label(p)).expect("visible palette");
        let arrow = pos(Palette::YellowArrow);
        let garland = pos(Palette::Garland);
        assert!(
            (arrow.y - garland.y).abs() < 7.,
            "special palettes must share one row"
        );
        assert!(arrow.x < garland.x);
        assert!(arrow.y > pos(Palette::ElectricCorona).y + 28.);
        for palette in Palette::ALL {
            if !matches!(palette, Palette::YellowArrow | Palette::Garland) {
                assert!(pos(palette).y < arrow.y - 20.);
            }
        }
    }

    #[test]
    fn settings_places_labeled_palettes_on_aligned_rows() {
        let mut a = app();
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut out = egui::FullOutput::default();
        for i in 0..5 {
            out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1920., 1200.))),
                    time: Some(i as f64 * 0.2),
                    ..Default::default()
                },
                |ctx| a.ui(ctx),
            );
        }
        let position = |palette: Palette| {
            visible_label(&out, swatch_label(palette)).expect("visible palette label")
        };
        for (group, columns) in [
            (SIMPLE_PALETTES, 8),
            (&MATERIAL_PALETTES[..MATERIAL_PALETTES.len() - 1], 8),
            (&ELEMENT_PALETTES[..ELEMENT_PALETTES.len() - 1], 8),
        ] {
            for row in group.chunks(columns) {
                for pair in row.windows(2) {
                    let left = position(pair[0]);
                    let right = position(pair[1]);
                    assert!(left.x < right.x && (left.y - right.y).abs() < 1.);
                }
            }
        }
        assert!(position(SIMPLE_PALETTES[0]).y < position(MATERIAL_PALETTES[0]).y);
        assert!(position(MATERIAL_PALETTES[0]).y < position(ELEMENT_PALETTES[0]).y);
        assert!(a.material_preview.is_some());
    }

    #[test]
    fn new_palettes_select_in_settings_and_survive_restart() {
        let path =
            std::env::temp_dir().join(format!("mathsaver-new-palettes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let mut a = App::new(Some(path.clone()), false).unwrap();
        let initial_formula = a.current_formula.clone();
        let initial_effect = a.point_effect;
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        assert_eq!(Palette::ALL.len(), 26);
        assert_eq!(a.palette, Palette::Garland);
        for palette in Palette::ALL {
            let center = reveal_label(&mut a, &ctx, &mut time, swatch_label(palette));
            click(&mut a, &ctx, &mut time, center);
            assert_eq!(a.palette, palette);
            let reopened = App::new(Some(path.clone()), false).unwrap();
            assert_eq!(reopened.palette, palette);
            assert_eq!(reopened.current_formula, initial_formula);
            assert_eq!(reopened.point_effect, initial_effect);
        }
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn gold_material_swatches_select_and_persist_without_changing_curve_or_point() {
        let path =
            std::env::temp_dir().join(format!("mathsaver-gold-material-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let mut a = App::new(Some(path.clone()), false).unwrap();
        let formula = a.current_formula.clone();
        let effect = a.point_effect;
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        for palette in [Palette::GoldSatin, Palette::GoldMirror, Palette::Gold] {
            let center = reveal_label(&mut a, &ctx, &mut time, swatch_label(palette));
            click(&mut a, &ctx, &mut time, center);
            assert_eq!(a.palette, palette);
            let reopened = App::new(Some(path.clone()), false).unwrap();
            assert_eq!(reopened.palette, palette);
            assert_eq!(reopened.current_formula, formula);
            assert_eq!(reopened.point_effect, effect);
        }
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn narrow_settings_scroll_reaches_every_palette_swatch() {
        let mut a = app();
        a.benchmark.available = true;
        a.settings = true;
        a.palette = Palette::Gold;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(320., 240.));
        let mut frame = |events: Vec<egui::Event>| {
            time += 0.2;
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| a.ui(ctx),
            )
        };
        let mut found = [false; Palette::ALL.len()];
        let last = *ELEMENT_PALETTES.last().unwrap();
        let swatch_pos = |out: &egui::FullOutput, palette: Palette| {
            visible_label(out, swatch_label(palette)).filter(|p| screen.contains(*p))
        };
        let tile = |out: &egui::FullOutput, palette: Palette| {
            let at = swatch_pos(out, palette)?;
            let pos = at - Vec2::new(0., 24.);
            out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Circle(c)
                    if c.radius == 10.
                        && c.center.distance(pos) < 1.
                        && s.clip_rect.contains_rect(c.visual_bounding_rect()) =>
                {
                    Some(c.center)
                }
                _ => None,
            })
        };
        let mut clicked = false;
        let mut selected_border = false;
        for i in 0..100 {
            let events = if i < 4 {
                vec![]
            } else {
                vec![
                    egui::Event::PointerMoved(Pos2::new(130., 180.)),
                    egui::Event::Scroll(Vec2::new(0., -24.)),
                ]
            };
            frame(events);
            let mut output = egui::FullOutput::default();
            for _ in 0..4 {
                output = frame(vec![]);
            }
            for (j, palette) in Palette::ALL.iter().enumerate() {
                found[j] |= swatch_pos(&output, *palette).is_some();
            }
            if !clicked {
                if let Some(pos) = tile(&output, last) {
                    for pressed in [true, false] {
                        frame(vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: Default::default(),
                            },
                        ]);
                    }
                    for _ in 0..4 {
                        output = frame(vec![]);
                    }
                    clicked = true;
                }
            }
            if clicked {
                selected_border |= tile(&output, last).is_some_and(|pos| {
                    output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.radius == 12. && c.center == pos && c.stroke.color == theme_accent(last)))
                });
            }
            if clicked && selected_border && found.iter().all(|visible| *visible) {
                break;
            }
        }
        assert!(
            found.into_iter().all(|visible| visible),
            "not every palette reachable: {found:?}"
        );
        drop(frame);
        assert!(
            clicked,
            "last material must be reachable for a pointer click"
        );
        assert_eq!(a.palette, last);
        assert!(
            selected_border,
            "last material must show its selected radio ring"
        );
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
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let mut out = frame(&mut a, &ctx, &mut time, vec![]);
        for _ in 0..3 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        let tree = first_label_position(&out, "Christmas tree");
        let trefoil = first_label_position(&out, "Trefoil");
        assert!(
            tree.x < trefoil.x && (tree.y - trefoil.y).abs() < 1.,
            "Tree card {tree:?} must precede Trefoil card {trefoil:?}"
        );
        assert!(!out.shapes.iter().any(
            |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "Donate via PayPal")
        ));
        a.close_collection();
        a.settings = true;
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        // The owner wants Donate last; both links share the bottom row.
        let donate = reveal_label(&mut a, &ctx, &mut time, "Donate via PayPal");
        let out = settle(&mut a, &ctx, &mut time);
        let project = label_position(&out, "GitHub");
        assert!(donate.x > project.x && (donate.y - project.y).abs() < 1.);
        assert!(project.y > label_position(&out, "Advanced").y);
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn built_in_map_is_last_without_changing_canonical_ids() {
        let path = blocked_test_path("map-last-gallery");
        let a = App::new(Some(path.clone()), false).unwrap();
        let map = a
            .builtins
            .iter()
            .position(|e| e.formula.recurrence.is_some())
            .unwrap();
        let local = [a.builtins[0].clone()];
        let order: Vec<_> = gallery_entries(&a.builtins, &local, a.christmas_tree_index)
            .map(|(id, _)| id)
            .collect();
        assert_eq!(
            order[0],
            Selection::Builtin(a.christmas_tree_index.unwrap())
        );
        assert_eq!(order[order.len() - 2], Selection::Local(0));
        assert_eq!(*order.last().unwrap(), Selection::Builtin(map));
        assert_eq!(order.len(), a.builtins.len() + 1);
        for i in 0..a.builtins.len() {
            assert_eq!(
                order
                    .iter()
                    .filter(|id| **id == Selection::Builtin(i))
                    .count(),
                1
            );
        }
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn christmas_first_gallery_does_not_reset_saved_curve_or_palette() {
        let path = blocked_test_path("christmas-gallery-saved");
        let mut a = App::new(Some(path.clone()), false).unwrap();
        let trefoil = a
            .builtins
            .iter()
            .position(|e| e.formula.name == "Trefoil")
            .unwrap();
        a.choose(Selection::Builtin(trefoil), true);
        a.choose_palette(Palette::Blue);
        let saved_formula = a.current_formula.clone();
        let saved_bytes = std::fs::read(path.join("curves.json")).unwrap();
        drop(a);

        let mut a = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(a.current_formula, saved_formula);
        assert_eq!(a.palette, Palette::Blue);
        assert_eq!(
            std::fs::read(path.join("curves.json")).unwrap(),
            saved_bytes
        );
        a.open_collection();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let out = settle(&mut a, &ctx, &mut time);
        let tree = first_label_position(&out, "Christmas tree");
        let trefoil = first_label_position(&out, "Trefoil");
        assert!(
            tree.x < trefoil.x && (tree.y - trefoil.y).abs() < 1.,
            "Tree card {tree:?} must precede Trefoil card {trefoil:?}"
        );
        assert_eq!(a.current_formula, saved_formula);
        assert_eq!(a.palette, Palette::Blue);

        // The promoted card occurs once in the unfiltered gallery.
        assert_eq!(out.shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text()=="Christmas tree")).count(),1);
        assert!(!has_label(&out, "Search curves"));
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn diagnostic_layout_aligns_with_control_rings_at_small_sizes() {
        for (w, h) in [(1280., 720.), (640., 360.), (320., 240.)] {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h));
            let b = bottom_layout(screen, WANTED);
            assert_eq!(
                b.fade.center(),
                b.track.center().lerp(b.lower_anchor.center(), 0.5)
            );
            assert!(!b.track.intersects(b.fade) && !b.fade.intersects(b.lower_anchor));
            // The graphs need height; the short text stays between the anchors.
            let top = if h > 700. {
                b.diagnostics.bottom() - 256.
            } else {
                b.track.center().y - TRACK_RING
            };
            assert_eq!(b.graphs, h > 700.);
            assert!((b.diagnostics.top() - top).abs() < 0.001);
            assert!(b.menu_bottom < b.diagnostics.top());
            assert!(
                (b.diagnostics.bottom() - (b.lower_anchor.center().y + PALETTE_RING)).abs() < 0.001
            );
            assert!(b.diagnostics.left() > b.track.center().x + PALETTE_RING);
            assert!(screen.contains_rect(b.diagnostics));
            assert!(b.menu_bottom < b.track.top());
        }
        let mut a = app();
        a.toggle_diagnostics(true);
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let mut out = frame(&mut a, &ctx, &mut time, vec![]);
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        let label = label_position(&out, "Measuring frame intervals…");
        let b = bottom_layout(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.)),
            WANTED,
        );
        assert!(b.diagnostics.contains(label));
        assert!(label_position(&out, "Settings").y < label.y);
        // Open settings and its Advanced part end above the graphs.
        let shown = bottom_layout(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.)),
            Some(a.diagnostics.history.height(0)),
        );
        assert!(shown.graphs && shown.menu_bottom < shown.diagnostics.top());
        assert!(has_label(&out, "GPU") && has_label(&out, "CPU") && has_label(&out, "FPS"));
        a.shortcut(egui::Key::F);
        let hidden = frame(&mut a, &ctx, &mut time, vec![]);
        assert_only_fade(&hidden);
    }
    #[test]
    fn diagnostic_graphs_respect_auto_idle_and_wake_with_history() {
        let mut a = app();
        a.toggle_diagnostics(true);
        assert!(
            a.diagnostics.sampler.is_none(),
            "test/capture never samples hardware"
        );
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let empty = settle(&mut a, &ctx, &mut time);
        assert!(has_label(&empty, "GPU") && has_label(&empty, "n/a"));

        // An explicitly synthetic fixture, not a measured power or GPU reading.
        a.diagnostics.history.push(Reading {
            fps: 30.,
            target: 30.,
            p95_ms: 33.3,
            gaps: 0,
            load: crate::load::Load {
                gpu: Some(crate::load::GpuLoad {
                    total: 25.,
                    saver: 13.,
                    windows: 5.,
                    saver_peak: 13.,
                    ..Default::default()
                }),
                cpu: Some(2.),
                memory_mb: Some(180.),
                gpu_watts: Some(5.2),
                chip_watts: Some(12.),
                ..Default::default()
            },
        });
        let visible = settle(&mut a, &ctx, &mut time);
        assert!(has_label(&visible, "GPU") && has_label(&visible, "power"));
        assert!(has_label(&visible, "5.2 W") && has_label(&visible, "FPS"));
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.));
        let b = bottom_layout(screen, Some(a.diagnostics.history.height(0)));
        assert!(b.graphs);
        frame(
            &mut a,
            &ctx,
            &mut time,
            vec![egui::Event::PointerMoved(
                b.diagnostics.left_top() + Vec2::new(100., 40.),
            )],
        );
        time += AUTO_FADE_DELAY + AUTO_FADE_DURATION + 1.;
        for _ in 0..2 {
            let hidden = frame(&mut a, &ctx, &mut time, vec![]);
            assert!(hidden
                .shapes
                .iter()
                .all(|s| matches!(s.shape, egui::Shape::Noop)));
        }
        assert!(
            !ctx.is_pointer_over_area(),
            "Auto idle leaves no graph hit target"
        );
        assert!(a.diagnostics.enabled && !a.focus);
        assert!(
            a.diagnostics.history.latest().is_some(),
            "hiding keeps diagnostic history"
        );
        let awake = frame(
            &mut a,
            &ctx,
            &mut time,
            vec![egui::Event::PointerMoved(Pos2::new(600., 300.))],
        );
        assert!(has_label(&awake, "5.2 W") && has_label(&awake, "FPS"));
        a.shortcut(egui::Key::F);
        let manual = frame(&mut a, &ctx, &mut time, vec![]);
        assert_only_fade(&manual);
    }
    #[test]
    fn settings_palette_and_diagnostics_do_not_overlap_on_small_viewport() {
        for dimensions in [Vec2::new(640., 360.), Vec2::new(320., 240.)] {
            let mut a = app();
            a.toggle_diagnostics(true);
            a.settings = true;
            let ctx = crate::fonts::context();
            App::apply_style(&ctx);
            let screen = Rect::from_min_size(Pos2::ZERO, dimensions);
            let b = bottom_layout(screen, WANTED);
            let mut t = 0.;
            let mut draw = |events: Vec<egui::Event>| {
                t += 0.2;
                ctx.run(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        time: Some(t),
                        events,
                        ..Default::default()
                    },
                    |ctx| a.ui(ctx),
                )
            };
            let mut out = egui::FullOutput::default();
            for _ in 0..4 {
                out = draw(vec![]);
            }
            let visible = |o: &egui::FullOutput| {
                o.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Circle(c) if c.radius==10. && s.clip_rect.contains(c.center)))
            };
            for direction in [-1., 1.] {
                for _ in 0..50 {
                    if visible(&out) {
                        break;
                    }
                    draw(vec![
                        egui::Event::PointerMoved(Pos2::new(130., 180.)),
                        egui::Event::Scroll(Vec2::new(0., direction * 40.)),
                    ]);
                    for _ in 0..4 {
                        out = draw(vec![]);
                    }
                }
                if visible(&out) {
                    break;
                }
            }
            let circles: Vec<_> = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Circle(c) if c.radius == 10. => {
                        let painted = Rect::from_center_size(c.center, Vec2::splat(22.))
                            .intersect(s.clip_rect);
                        painted.is_positive().then_some(painted)
                    }
                    _ => None,
                })
                .collect();
            assert!(
                !circles.is_empty(),
                "at least one palette is reachable at {dimensions:?}"
            );
            assert!(circles.iter().all(|r| screen.contains_rect(*r)));
            if dimensions.y >= 360. {
                assert!(
                    circles.iter().all(|r| !b.diagnostics.intersects(*r)),
                    "painted swatch {circles:?} overlaps diagnostics {:?}",
                    b.diagnostics
                );
            }
        }
    }
    #[test]
    fn explicit_recovery_button_preserves_original_and_pending_settings() {
        let path =
            std::env::temp_dir().join(format!("mathsaver-recovery-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.store.save(&a.data()).unwrap();
        let original = std::fs::read(path.join("curves.json")).unwrap();
        a.palette = Palette::Blue;
        a.point_effect = PointEffect::Star;
        a.camera.set_speed(0.9);
        a.pending_profile = Some(a.data());
        a.can_save_new = true;
        a.save_error = "Replace profile: PermissionDenied, OS error 5".into();
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        let mut out = frame(&mut a, &ctx, &mut t, vec![]);
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut t, vec![]);
        }
        label_position(&out, "Settings are not being saved");
        assert!(!has_label(&out, "Save to a new file"));
        let details = label_position(&out, "Details");
        click(&mut a, &ctx, &mut t, details);
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut t, vec![]);
        }
        let button = label_position(&out, "Save to a new file");
        assert_eq!(std::fs::read(path.join("curves.json")).unwrap(), original);
        click(&mut a, &ctx, &mut t, button);
        assert!(a.pending_profile.is_none() && a.recovery_notice);
        let reopened = App::new(Some(path.clone()), true).unwrap();
        assert_eq!(reopened.palette, Palette::Blue);
        assert_eq!(reopened.point_effect, PointEffect::Star);
        assert_eq!(reopened.camera.speed(), 0.9);
        assert_eq!(std::fs::read(path.join("curves.json")).unwrap(), original);
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn diagnostics_failure_is_local_and_retry_is_explicit() {
        let path = std::env::temp_dir().join(format!(
            "mathsaver-diagnostic-denied-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("diagnostics.log")).unwrap();
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.toggle_diagnostics(true);
        for n in 0..90 {
            a.record_present(n as f64 / 60.);
        }
        assert!(!a.diagnostics.disk_error.is_empty());
        assert!(!a.diagnostics.latest.is_empty());
        std::fs::remove_dir(path.join("diagnostics.log")).unwrap();
        for n in 90..180 {
            a.record_present(n as f64 / 60.);
        }
        assert!(!path.join("diagnostics.log").exists());
        a.toggle_diagnostics(false);
        a.toggle_diagnostics(true);
        for n in 180..270 {
            a.record_present(n as f64 / 60.);
        }
        assert!(path.join("diagnostics.log").is_file());
        assert!(a.diagnostics.disk_error.is_empty());
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn diagnostic_width_is_one_and_half_times_prior_width_when_room_exists() {
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.));
        let b = bottom_layout(bounds, WANTED);
        assert!((load_panel::graph_width(b.diagnostics.width()) - 547.5).abs() < 0.01);
        assert!(
            b.diagnostics.width() > 547.5,
            "reserve a separate text column"
        );
        let small = Rect::from_min_size(Pos2::ZERO, Vec2::new(320., 240.));
        let b = bottom_layout(small, WANTED);
        assert!(small.contains_rect(b.diagnostics));
        assert!(b.diagnostics.width() < 547.5);
    }
    #[test]
    fn controls_shift_down_and_right_and_increase_log_gap() {
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.));
        let b = bottom_layout(bounds, WANTED);
        assert!(b.track.center().x > 66.);
        assert!(b.lower_anchor.center().y > 654.);
        assert!(b.diagnostics.left() - b.lower_anchor.center().x - PALETTE_RING >= 22.);
        assert!(bounds.contains_rect(b.diagnostics));
    }
    #[test]
    fn every_problem_is_visible_on_the_graph_panel() {
        let mut a = app();
        a.toggle_diagnostics(true);
        a.surface_error("Surface timeout");
        a.save_error = "Replace profile: PermissionDenied, OS error 5".into();
        a.diagnostics.disk_error = "Create diagnostics folder: denied".into();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let mut out = egui::FullOutput::default();
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        for problem in [
            "Surface timeout",
            "Replace profile: PermissionDenied, OS error 5",
            "Create diagnostics folder: denied",
        ] {
            assert!(has_label(&out, problem), "{problem}");
        }
    }
    #[test]
    fn experimental_frame_rate_is_nonpersistent_and_reported_in_diagnostics() {
        let mut a = app();
        assert_eq!(a.experiment_fps, ExperimentFps::Current);
        assert!(!a.experiment_fps_available);
        let before = serde_json::to_vec(&a.data()).unwrap();
        a.experiment_fps = ExperimentFps::Thirty;
        a.experiment_fps_available = true;
        a.refresh_hz = 100.;
        a.camera.set_follow(Follow::Chase);
        a.toggle_diagnostics(true);
        for i in 0..40 {
            a.record_present(1. + f64::from(i) / 30.);
        }
        assert_eq!(a.diagnostics.history.latest().unwrap().target, 30.);
        a.benchmark.available = true;
        a.benchmark.requested = true;
        a.benchmark.start(Some("Immediate"));
        a.reset_present_clock();
        for i in 0..140 {
            a.record_present(3. + f64::from(i) / 100.);
        }
        assert_eq!(a.diagnostics.history.latest().unwrap().target, 0.);
        a.benchmark.stop("unchecked");
        a.reset_present_clock();
        for i in 0..40 {
            a.record_present(5. + f64::from(i) / 30.);
        }
        assert_eq!(a.diagnostics.history.latest().unwrap().target, 30.);
        assert_eq!(serde_json::to_vec(&a.data()).unwrap(), before);
        // Visible placement and selection are exercised separately in the
        // desktop and compact Advanced-settings interaction tests above.
        assert_eq!(app().experiment_fps, ExperimentFps::Current);
    }
    #[test]
    fn fps_target_follows_the_presentation_rate() {
        let mut a = app();
        a.refresh_hz = 144.;
        a.toggle_diagnostics(true);
        let run = |a: &mut App, start: f64| {
            a.reset_present_clock();
            for i in 0..80 {
                a.record_present(start + f64::from(i) / 60.);
            }
            a.diagnostics.history.latest().unwrap().target
        };
        assert_eq!(run(&mut a, 1.), 30.);
        a.camera.set_follow(Follow::Chase);
        assert_eq!(run(&mut a, 10.), 144.);
        a.toggle_diagnostics(false);
        a.toggle_diagnostics(true);
        assert!(a.diagnostics.history.latest().is_none());
        assert!(
            a.diagnostics.sampler.is_none(),
            "tests and captures do not measure"
        );
    }
    #[test]
    fn diagnostic_interval_percentile_and_gap_are_observed_not_display_fps() {
        let mut a = app();
        a.toggle_diagnostics(true);
        let mut now = 1.;
        a.record_present(now);
        for i in 0..65 {
            now += if i == 20 { 0.060 } else { 1. / 60. };
            a.record_present(now);
        }
        assert!(a.diagnostics.latest.contains("p95"));
        assert!(a.diagnostics.latest.contains("max 60.0"));
        assert!(a.diagnostics.latest.contains("1 gaps"));
        a.reset_present_clock();
        assert!(a.diagnostics.interval_samples.is_empty());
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
        a.set_adapter("Intel(R) Graphics\n/private/path", AdapterKey::default());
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
        let ctx = crate::fonts::context();
        let mut time = 0.;
        frame(&mut a, &ctx, &mut time, vec![]);
        let hidden = frame(&mut a, &ctx, &mut time, vec![]);
        assert_only_fade(&hidden);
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
    fn settings_try_again_repeats_the_failed_save_and_reports_both_outcomes() {
        let path = std::env::temp_dir().join(format!("mathsaver-retry-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let _ = std::fs::remove_file(&path);
        let mut a = App::new(Some(path.clone()), false).unwrap();
        // A real failure: a plain file stands where the profile folder must be.
        std::fs::write(&path, b"blocked").unwrap();
        a.choose_point_effect(PointEffect::Star);
        assert!(!a.save_error.is_empty() && a.pending_profile.is_some());
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        let mut out = frame(&mut a, &ctx, &mut t, vec![]);
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut t, vec![]);
        }
        label_position(&out, "Settings are not being saved");
        click(&mut a, &ctx, &mut t, label_position(&out, "Try again"));
        out = frame(&mut a, &ctx, &mut t, vec![]);
        label_position(&out, "Settings are still not saved");
        std::fs::remove_file(&path).unwrap();
        click(&mut a, &ctx, &mut t, label_position(&out, "Try again"));
        out = frame(&mut a, &ctx, &mut t, vec![]);
        assert!(a.save_error.is_empty() && a.pending_profile.is_none());
        label_position(&out, "Settings saved.");
        assert!(!has_label(&out, "Try again"));
        assert_eq!(
            App::new(Some(path.clone()), true).unwrap().point_effect,
            PointEffect::Star
        );
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn formula_and_menu_icons_follow_the_curve_color() {
        let mut a = app();
        a.fade_always = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        for palette in Palette::ALL {
            a.palette = palette;
            let out = settle(&mut a, &ctx, &mut t);
            let color = palette.color();
            let (mut texts, mut icons) = (0, 0);
            for s in &out.shapes {
                let r = s.shape.visual_bounding_rect();
                if !r.is_positive() || r.right() > 330. || r.top() > 300. {
                    continue;
                }
                match &s.shape {
                    egui::Shape::Text(text) => {
                        texts += 1;
                        let own = text.galley.job.sections.iter().map(|s| s.format.color);
                        for c in own {
                            let c = text.override_text_color.unwrap_or(c);
                            let c = if c == Color32::PLACEHOLDER {
                                text.fallback_color
                            } else {
                                c
                            };
                            assert_eq!(c, color, "{palette:?}: {}", text.galley.text());
                        }
                    }
                    egui::Shape::LineSegment { points, stroke }
                        if points.iter().all(|p| {
                            Rect::from_min_size(Pos2::new(51.2, 14.4), Vec2::splat(30.))
                                .contains(*p)
                        }) =>
                    {
                        icons += 1;
                        assert_eq!(stroke.color, color, "{palette:?}: menu");
                    }
                    _ => {}
                }
            }
            assert!(texts > 3 && icons == 3, "{texts} texts, {icons} icon parts");
        }
    }
    #[test]
    fn track_and_fade_follow_all_palette_colors_and_keep_state_cues() {
        let mut a = app();
        a.fade_always = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        let b = bottom_layout(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.)),
            None,
        );
        let ring_color = |output: &egui::FullOutput, at: Rect| {
            output
                .shapes
                .iter()
                .find_map(|s| {
                    if let egui::Shape::Circle(c) = &s.shape {
                        if c.radius == 9. && at.expand(2.).contains(c.center) {
                            return Some(c.stroke.color);
                        }
                    }
                    None
                })
                .expect("control ring")
        };
        let reticle = |out: &egui::FullOutput| {
            out.shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::LineSegment { points, .. } if b.track.contains(points[0]) && b.track.contains(points[1]))).count()
        };
        let highlight = |out: &egui::FullOutput| {
            out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if b.track.expand(1.).contains_rect(r.rect) && (r.rect.width()-28.).abs()<1. && r.stroke.width > 0.))
        };
        for palette in Palette::ALL {
            a.palette = palette;
            a.camera.set_follow(Follow::Orbit);
            a.focus = false;
            let out = settle(&mut a, &ctx, &mut t);
            assert_eq!(
                ring_color(&out, b.track),
                palette.color().gamma_multiply(0.78)
            );
            assert_eq!(
                ring_color(&out, b.fade),
                palette.color().gamma_multiply(0.78)
            );
            assert_eq!(reticle(&out), 0);
            let hover_off = frame(
                &mut a,
                &ctx,
                &mut t,
                vec![egui::Event::PointerMoved(b.track.center())],
            );
            assert_eq!(reticle(&hover_off), 0);
            assert!(highlight(&hover_off));
            frame(
                &mut a,
                &ctx,
                &mut t,
                vec![egui::Event::PointerMoved(Pos2::new(700., 350.))],
            );
            a.camera.set_follow(Follow::Center);
            let out = settle(&mut a, &ctx, &mut t);
            assert_eq!(ring_color(&out, b.track), palette.color());
            assert_eq!(reticle(&out), 4);
            assert!(!highlight(&out));
            let hover_on = frame(
                &mut a,
                &ctx,
                &mut t,
                vec![egui::Event::PointerMoved(b.track.center())],
            );
            assert_eq!(reticle(&hover_on), 4);
            assert!(highlight(&hover_on));
            let hovered = frame(
                &mut a,
                &ctx,
                &mut t,
                vec![egui::Event::PointerMoved(b.fade.center())],
            );
            assert_eq!(ring_color(&hovered, b.fade), palette.color());
            a.focus = true;
            let hidden = frame(
                &mut a,
                &ctx,
                &mut t,
                vec![egui::Event::PointerMoved(Pos2::new(700., 350.))],
            );
            assert_only_fade(&hidden);
            assert_eq!(
                ring_color(&hidden, b.fade),
                palette.color().gamma_multiply(0.40)
            );
        }
    }
    #[test]
    fn track_point_middle_is_a_filled_dot_in_both_states() {
        let mut a = app();
        a.fade_always = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        let track = bottom_layout(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.)),
            None,
        )
        .track;
        for follow in [Follow::Orbit, Follow::Center, Follow::Chase] {
            a.camera.set_follow(follow);
            let out = settle(&mut a, &ctx, &mut t);
            let middle = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Circle(c) if c.radius == 3. && track.contains(c.center) => Some(c),
                    _ => None,
                })
                .expect("Track Point center");
            assert_eq!(middle.fill, track_control_color(a.palette, follow, false));
            assert_eq!(middle.stroke.width, 0.);
        }
    }
    #[test]
    fn settings_opens_below_its_button_and_keeps_diagnostics_under_advanced() {
        let mut a = app();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        a.settings = true;
        let mut out = frame(&mut a, &ctx, &mut t, vec![]);
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut t, vec![]);
        }
        let title = label_position(&out, "Settings");
        assert!((44. ..110.).contains(&title.y), "menu at {title:?}");
        assert!(!has_label(&out, "Show diagnostics"));
        let last = reveal_label(&mut a, &ctx, &mut t, "GitHub");
        assert!(last.y < 720., "links reachable by scroll: {last:?}");
        click_label(&mut a, &ctx, &mut t, "Advanced");
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut t, vec![]);
        }
        click_label(&mut a, &ctx, &mut t, "Show diagnostics");
        assert!(a.diagnostics.enabled);
        let out = settle(&mut a, &ctx, &mut t);
        let graph = label_position(&out, "GPU");
        let text = label_position(&out, "Measuring frame intervals…");
        let fps = label_position(&out, "FPS");
        assert!(text.x > graph.x + 150. && text.y >= graph.y && text.y <= fps.y);
        click_label(&mut a, &ctx, &mut t, "Show diagnostics");
        let out = settle(&mut a, &ctx, &mut t);
        assert!(!a.diagnostics.enabled);
        assert!(a.diagnostics.sampler.is_none());
        assert!(!has_label(&out, "Measuring frame intervals…"));
    }
    #[test]
    fn tabbed_menu_fits_content_instead_of_blank_bottom_on_desktop() {
        let mut a = app();
        a.choose_named("Trefoil").unwrap();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920., 1080.));
        let b = bottom_layout(screen, None);
        let mut time = 0.;
        let mut draw = |a: &mut App| {
            time += 0.2;
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| a.ui(ctx),
            )
        };
        // Same area ID must resize when changing tabs, not keep a previous
        // tab's height and not fill the maximum-height viewport.
        for settings in [true, false, true] {
            let last = if settings {
                a.open_settings_tab();
                BUILD_LABEL
            } else {
                a.open_collection();
                "Propose to collection"
            };
            let mut out = egui::FullOutput::default();
            for _ in 0..6 {
                out = draw(&mut a);
            }
            let panel = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Rect(r)
                        if r.fill == PANEL && r.stroke.color == BORDER && r.rect.width() > 400. =>
                    {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .max_by(|a, b| a.area().total_cmp(&b.area()))
                .expect("menu panel");
            let last_y = visible_label(&out, last).expect("last button is visible").y;
            let bottom_gap = panel.bottom() - last_y;
            assert!(
                (20. ..42.).contains(&bottom_gap),
                "blank panel bottom after {last}: {bottom_gap}"
            );
            assert!(panel.bottom() <= b.menu_bottom + 0.5);
            assert!(!panel.intersects(b.track) && !panel.intersects(b.fade));
        }
    }

    #[test]
    fn build_version_is_reachable_in_settings_tab_and_absent_in_collection() {
        let mut a = app();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        assert!(BUILD_LABEL.starts_with(concat!("v", env!("CARGO_PKG_VERSION"), " · Build ")));
        let short = env!("MATHSAVER_BUILD_SHORT");
        if short == "unknown" {
            assert_eq!(BUILD_REVISION, "Source revision: Unknown source revision.");
        } else if short == "unstamped" {
            assert_eq!(
                BUILD_REVISION,
                "Source revision: Unstamped build (opt in with MATHSAVER_BUILD_STAMP=1)."
            );
        } else {
            assert_eq!(
                short.split('+').next(),
                env!("MATHSAVER_BUILD_REVISION").get(..8)
            );
        }
        a.open_collection();
        assert!(!has_label(&settle(&mut a, &ctx, &mut t), BUILD_LABEL));
        click_label(&mut a, &ctx, &mut t, "Settings");
        let version = reveal_label(&mut a, &ctx, &mut t, BUILD_LABEL);
        let out = settle(&mut a, &ctx, &mut t);
        assert!(version.y > label_position(&out, "Donate via PayPal").y);
        assert!(version.y < 720.);
        click_label(&mut a, &ctx, &mut t, "Collections");
        assert!(!has_label(&settle(&mut a, &ctx, &mut t), BUILD_LABEL));
    }

    #[test]
    fn settings_small_viewport_scroll_reaches_last_link_without_overflow() {
        let mut a = app();
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(320., 240.));
        let mut out = egui::FullOutput::default();
        for i in 0..15 {
            let events = if i >= 4 {
                vec![
                    egui::Event::PointerMoved(Pos2::new(100., 110.)),
                    egui::Event::Scroll(Vec2::new(0., -160.)),
                ]
            } else {
                vec![]
            };
            out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(i as f64 * 0.2),
                    events,
                    ..Default::default()
                },
                |ctx| a.ui(ctx),
            );
        }
        let visible = |label: &str| {
            out.shapes.iter().any(|s| {
                if let egui::Shape::Text(t) = &s.shape {
                    let center = t.pos + t.galley.size() * 0.5;
                    t.galley.text() == label
                        && screen.contains(center)
                        && s.clip_rect.contains(center)
                } else {
                    false
                }
            })
        };
        assert!(visible("GitHub") && visible("Donate via PayPal") && visible(BUILD_LABEL));
    }
    /// Makes every write to the profile fail for real: a plain file takes the
    /// folder's place until `unblock` puts the folder back.
    fn block(path: &std::path::Path) {
        if path.exists() {
            std::fs::rename(path, path.with_extension("aside")).unwrap();
        }
        std::fs::write(path, b"blocked").unwrap();
    }
    fn unblock(path: &std::path::Path) {
        std::fs::remove_file(path).unwrap();
        let aside = path.with_extension("aside");
        if aside.exists() {
            std::fs::rename(aside, path).unwrap();
        }
    }
    fn blocked_test_path(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("mathsaver-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let _ = std::fs::remove_file(&path);
        path
    }
    fn local_names(app: &App) -> Vec<&str> {
        app.local.iter().map(|e| e.formula.name.as_str()).collect()
    }
    fn settle(a: &mut App, ctx: &egui::Context, t: &mut f64) -> egui::FullOutput {
        for _ in 0..4 {
            frame(a, ctx, t, vec![]);
        }
        frame(a, ctx, t, vec![])
    }
    #[test]
    fn second_window_keeps_formulas_saved_by_the_first() {
        let path = blocked_test_path("two-windows");
        let open = || App::new(Some(path.clone()), false).unwrap();
        let add = |a: &mut App, name: &str| {
            a.choose(Selection::Builtin(0), false);
            a.draft.name = name.into();
            a.save();
            assert!(a.save_error.is_empty(), "{}", a.save_error);
        };
        let mut first = open();
        add(&mut first, "Old");
        let (mut first, mut second) = (open(), open());
        add(&mut first, "From first");
        // The second window still has the old list in memory.
        second.palette = Palette::Pink;
        second.remember_settings("color");
        assert_eq!(local_names(&second), ["Old", "From first"]);
        assert_eq!(second.entry(second.selected).formula.name, "Old");
        add(&mut second, "From second");
        // The first one edits its own formula without losing the new one.
        first.draft.name = "From first, edited".into();
        first.save();
        let expected = ["Old", "From first, edited", "From second"];
        assert_eq!(local_names(&first), expected);
        assert_eq!(first.entry(first.selected).formula.name, expected[1]);
        assert_eq!(local_names(&open()), expected);
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn saving_another_formula_keeps_the_one_that_failed() {
        let path = blocked_test_path("two-formulas");
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.open_collection();
        block(&path);
        a.draft.name = "A".into();
        a.save();
        a.save(); // pressed again: still one A
        a.draft.name = "B".into();
        a.save();
        unblock(&path);
        a.draft.name = "C".into();
        a.save();
        assert!(a.pending_profile.is_none() && a.save_error.is_empty());
        assert_eq!(local_names(&a), ["A", "B", "C"]);
        assert_eq!(a.entry(a.selected).formula.name, "C");
        let a = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(local_names(&a), ["A", "B", "C"]);
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn unsaved_formula_survives_later_setting_changes_until_retry() {
        let path = blocked_test_path("pending-formula");
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.open_collection();
        a.draft.name = "My curve".into();
        block(&path);
        a.save();
        assert!(!a.can_save_new, "an error without the new-file option");
        a.close_collection();
        a.choose_palette(Palette::Blue);
        unblock(&path);
        // This write works, but the formula is still waiting for its own save.
        a.choose_point_effect(PointEffect::Star);
        assert!(!a.save_error.is_empty());
        assert_eq!(a.pending_profile.as_ref().unwrap().curves.len(), 1);
        let reopened = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(reopened.point_effect, PointEffect::Star);
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        let out = settle(&mut a, &ctx, &mut t);
        label_position(&out, "Your formula is not saved");
        click(&mut a, &ctx, &mut t, label_position(&out, "Try again"));
        assert_eq!(local_names(&a), ["My curve"]);
        let reopened = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(local_names(&reopened), ["My curve"]);
        assert_eq!(reopened.palette, Palette::Blue);
        assert_eq!(reopened.point_effect, PointEffect::Star);
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn settings_change_after_failed_new_file_keeps_original_and_retry_target() {
        let path = blocked_test_path("retry-new-file-change");
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.store.save(&a.data()).unwrap();
        let original = std::fs::read(path.join("curves.json")).unwrap();
        a.point_effect = PointEffect::Star;
        a.pending_profile = Some(a.data());
        a.can_save_new = true;
        a.save_error = "Replace profile: PermissionDenied, OS error 5".into();
        block(&path);
        a.retry_save(true);
        unblock(&path);
        assert!(a.retry_failed && a.retry_new_file);
        // Access is back but changing a setting is not permission to replace
        // the protected original after the explicit new-file recovery choice.
        a.choose_palette(Palette::Blue);
        assert_eq!(std::fs::read(path.join("curves.json")).unwrap(), original);
        assert!(a.retry_failed && a.retry_new_file);
        assert_eq!(
            a.pending_profile.as_ref().unwrap().palette.as_deref(),
            Some("Blue")
        );
        a.retry_save(a.retry_new_file);
        assert!(a.save_error.is_empty());
        assert_eq!(std::fs::read(path.join("curves.json")).unwrap(), original);
        let reopened = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(reopened.palette, Palette::Blue);
        assert_eq!(reopened.point_effect, PointEffect::Star);
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn save_locally_after_failed_new_file_does_not_replace_protected_original() {
        let path = blocked_test_path("save-editor-after-new-file-failure");
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.store.save(&a.data()).unwrap();
        let original = std::fs::read(path.join("curves.json")).unwrap();
        let mut pending = a.data();
        let mut first = a.draft.clone();
        first.name = "Pending formula".into();
        pending.curves.push(first);
        a.pending_profile = Some(pending);
        a.can_save_new = true;
        block(&path);
        a.retry_save(true);
        assert!(a.retry_failed && a.retry_new_file);
        unblock(&path);
        a.open_collection();
        a.draft.name = "Another formula".into();
        a.save();
        assert!(a.recovery_notice && a.save_error.is_empty());
        assert_eq!(std::fs::read(path.join("curves.json")).unwrap(), original);
        let reopened = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(
            local_names(&reopened),
            ["Pending formula", "Another formula"]
        );
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn validation_failure_remembers_explicit_new_file_retry_target() {
        let path = blocked_test_path("retry-new-file-validation");
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.store.save(&a.data()).unwrap();
        let original = std::fs::read(path.join("curves.json")).unwrap();
        let mut data = a.data();
        let mut invalid = a.draft.clone();
        invalid.name.clear();
        data.curves.push(invalid);
        a.pending_profile = Some(data);
        a.can_save_new = true;
        a.save_error = "Replace profile: PermissionDenied, OS error 5".into();
        a.retry_save(true);
        assert!(a.retry_failed && a.retry_new_file);
        assert!(a.message.contains("nothing was written"));
        assert_eq!(std::fs::read(path.join("curves.json")).unwrap(), original);
        assert!(a.pending_profile.is_some());
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn try_again_after_a_failed_new_file_never_replaces_the_original() {
        let path = blocked_test_path("retry-new-file");
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.store.save(&a.data()).unwrap();
        let original = std::fs::read(path.join("curves.json")).unwrap();
        a.point_effect = PointEffect::Star;
        a.pending_profile = Some(a.data());
        a.can_save_new = true;
        a.save_error = "Replace profile: PermissionDenied, OS error 5".into();
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        let out = settle(&mut a, &ctx, &mut t);
        click(&mut a, &ctx, &mut t, label_position(&out, "Details"));
        let out = settle(&mut a, &ctx, &mut t);
        block(&path);
        click(
            &mut a,
            &ctx,
            &mut t,
            label_position(&out, "Save to a new file"),
        );
        unblock(&path);
        let out = settle(&mut a, &ctx, &mut t);
        label_position(&out, "Settings are still not saved");
        click(&mut a, &ctx, &mut t, label_position(&out, "Try again"));
        assert!(a.save_error.is_empty());
        assert_eq!(std::fs::read(path.join("curves.json")).unwrap(), original);
        assert_eq!(
            App::new(Some(path.clone()), false).unwrap().point_effect,
            PointEffect::Star
        );
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn a_new_failure_after_an_editor_save_is_not_called_a_repeat() {
        let path = blocked_test_path("stale-retry");
        let mut a = App::new(Some(path.clone()), false).unwrap();
        block(&path);
        a.choose_point_effect(PointEffect::Star);
        a.retry_save(false);
        assert!(a.retry_failed);
        unblock(&path);
        a.save();
        assert!(a.save_error.is_empty());
        block(&path);
        a.choose_point_effect(PointEffect::Comet);
        assert!(!a.save_error.is_empty() && !a.retry_failed);
        unblock(&path);
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn tour_repeats_until_ticked_and_can_be_shown_again_from_settings() {
        let path = blocked_test_path("tour");
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.start_tour();
        for (i, (title, _)) in crate::tour::STEPS.iter().enumerate() {
            let out = settle(&mut a, &ctx, &mut t);
            label_position(&out, title);
            let last = i + 1 == crate::tour::STEPS.len();
            let next = label_position(&out, if last { "Done" } else { "Next" });
            click(&mut a, &ctx, &mut t, next);
        }
        assert!(a.tour.is_none());
        // Finished but not ticked: the next launch shows it again.
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.start_tour();
        let out = settle(&mut a, &ctx, &mut t);
        click(
            &mut a,
            &ctx,
            &mut t,
            label_position(&out, "Don't show again"),
        );
        // Remembered at once: Esc may end the program right here.
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.start_tour();
        assert!(a.tour.is_none());
        a.settings = true;
        let out = settle(&mut a, &ctx, &mut t);
        click_label(&mut a, &ctx, &mut t, "Show tour");
        assert!(!a.settings);
        let out = settle(&mut a, &ctx, &mut t);
        label_position(&out, crate::tour::STEPS[0].0);
        click(&mut a, &ctx, &mut t, label_position(&out, "Skip"));
        assert!(a.tour.is_none());
        let mut a = App::new(Some(path.clone()), false).unwrap();
        assert!(a.tour_seen);
        // The tiny system preview does not offer it at all.
        a.preview = true;
        a.settings = true;
        assert!(!has_label(&settle(&mut a, &ctx, &mut t), "Show tour"));
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn tour_hides_with_the_interface_and_leaves_an_unattended_screen() {
        let mut a = app();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        a.tour_seen = false;
        a.start_tour();
        settle(&mut a, &ctx, &mut t);
        a.shortcut(egui::Key::F);
        settle(&mut a, &ctx, &mut t);
        let hidden = frame(&mut a, &ctx, &mut t, vec![]);
        assert_only_fade(&hidden);
        a.shortcut(egui::Key::F);
        let title = crate::tour::STEPS[0].0;
        assert!(has_label(&settle(&mut a, &ctx, &mut t), title));
        t += 60.;
        frame(&mut a, &ctx, &mut t, vec![]);
        assert!(a.tour.is_none() && !a.tour_seen);
        // Asked for from Settings, it waits as long as needed.
        a.tour = Some(Tour::new(false, false));
        settle(&mut a, &ctx, &mut t);
        t += 60.;
        assert!(has_label(&settle(&mut a, &ctx, &mut t), title));
    }
    #[test]
    fn screen_choice_persists_and_auto_resets() {
        let path =
            std::env::temp_dir().join(format!("mathsaver-display-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let mut a = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(a.display, None);
        a.choose_display(Some("id:monitor-b".into()));
        let mut reopened = App::new(Some(path.clone()), true).unwrap();
        assert_eq!(reopened.display.as_deref(), Some("id:monitor-b"));
        reopened.choose_display(None);
        assert_eq!(App::new(Some(path.clone()), false).unwrap().display, None);
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn screen_dropdown_uses_two_simulated_displays_and_auto() {
        let path =
            std::env::temp_dir().join(format!("mathsaver-display-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.display_choices = vec![
            ScreenOption {
                key: "id:monitor-a".into(),
                label: "Screen 1 · Primary".into(),
            },
            ScreenOption {
                key: "id:monitor-b".into(),
                label: "Screen 2".into(),
            },
        ];
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let mut out = frame(&mut a, &ctx, &mut time, vec![]);
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        assert!(!has_label(&out, "Show on"));
        click_label(&mut a, &ctx, &mut time, "Advanced");
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        let auto = reveal_label(&mut a, &ctx, &mut time, "Largest screen (automatic)");
        click(&mut a, &ctx, &mut time, auto);
        out = frame(&mut a, &ctx, &mut time, vec![]);
        let second = label_position(&out, "Screen 2");
        click(&mut a, &ctx, &mut time, second);
        assert_eq!(a.display.as_deref(), Some("id:monitor-b"));
        assert_eq!(
            App::new(Some(path.clone()), false)
                .unwrap()
                .display
                .as_deref(),
            Some("id:monitor-b")
        );
        let _ = std::fs::remove_dir_all(path);
    }
    #[test]
    fn unified_menu_tabs_preserve_draft_and_visibility_modes() {
        let mut a = app();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut t = 0.;
        let menu_pos = Pos2::new(66., 29.);
        let _ = settle(&mut a, &ctx, &mut t);
        assert!(a.material_preview.is_none());
        click(&mut a, &ctx, &mut t, menu_pos);
        let gallery = settle(&mut a, &ctx, &mut t);
        assert!(a.editor && !a.settings);
        assert!(has_label(&gallery, "Collections") && has_label(&gallery, "Settings"));
        assert!(!has_label(&gallery, "Search curves") && !has_label(&gallery, "‹ Menu"));
        assert!(a.material_preview.is_none());
        a.draft.name = "Unsaved draft".into();
        a.preview();
        let draft = a.draft.clone();
        let reviewed = CollectionProposal::from_formula(&draft).unwrap();
        a.export_json = Some(reviewed);
        t += 60.;
        let gallery = frame(&mut a, &ctx, &mut t, vec![]);
        assert!(has_label(&gallery, "Collections"));
        click(&mut a, &ctx, &mut t, label_position(&gallery, "Settings"));
        let settings = settle(&mut a, &ctx, &mut t);
        assert!(a.settings && !a.editor);
        let texture_id = a.material_preview.as_ref().unwrap().id();
        assert_eq!(a.draft, draft);
        assert!(a.export_json.is_some());
        assert!(!has_label(&settings, "Match particles to palette"));
        // Clicking an overlapping in-panel tile must not change the graph.
        let view = a.camera.view;
        click(&mut a, &ctx, &mut t, label_position(&settings, "Comet"));
        assert_eq!(a.camera.view, view);
        let settings = settle(&mut a, &ctx, &mut t);
        click(
            &mut a,
            &ctx,
            &mut t,
            label_position(&settings, "Collections"),
        );
        let gallery = settle(&mut a, &ctx, &mut t);
        assert!(a.editor && !a.settings);
        assert_eq!(a.draft, draft);
        assert!(a.export_json.is_some());
        a.native_shortcut(&ctx, egui::Key::F);
        let hidden = settle(&mut a, &ctx, &mut t);
        assert_only_fade(&hidden);
        a.native_shortcut(&ctx, egui::Key::F);
        let gallery = settle(&mut a, &ctx, &mut t);
        assert!(a.editor && has_label(&gallery, "Collections"));
        click(&mut a, &ctx, &mut t, label_position(&gallery, "Settings"));
        let settings = settle(&mut a, &ctx, &mut t);
        click(&mut a, &ctx, &mut t, label_position(&settings, "×"));
        assert!(!a.editor && !a.settings && !a.draft_session);
        assert!(a.export_json.is_none());
        let closed = settle(&mut a, &ctx, &mut t);
        assert!(closed
            .textures_delta
            .set
            .iter()
            .all(|(id, _)| *id != texture_id));
        assert_eq!(a.material_preview.as_ref().unwrap().id(), texture_id);
        a.fade_always = true;
        click(&mut a, &ctx, &mut t, menu_pos);
        assert!(a.editor && !a.settings);
        click(&mut a, &ctx, &mut t, menu_pos);
        assert!(!a.editor && !a.settings);
        a.fade_always = false;
        frame(&mut a, &ctx, &mut t, vec![]);
        t += 60.;
        let auto = frame(&mut a, &ctx, &mut t, vec![]);
        assert!(auto
            .shapes
            .iter()
            .all(|s| matches!(s.shape, egui::Shape::Noop)));
    }
    #[test]
    fn collection_track_and_fade_remain_visible_clickable_and_preserve_draft() {
        for size in [Vec2::new(1280., 720.), Vec2::new(320., 240.)] {
            let mut a = app();
            a.choose_named("Trefoil").unwrap();
            let ctx = crate::fonts::context();
            App::apply_style(&ctx);
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            let b = bottom_layout(screen, None);
            let mut t = 0.;
            let mut draw = |a: &mut App, events: Vec<egui::Event>| {
                t += 0.2;
                ctx.run(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        time: Some(t),
                        events,
                        ..Default::default()
                    },
                    |ctx| a.ui(ctx),
                )
            };
            let click_events = |pos, pressed| {
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ]
            };
            let menu = Pos2::new(size.x * 0.04 + 15., size.y * 0.02 + 15.);
            for _ in 0..4 {
                draw(&mut a, vec![]);
            }
            for pressed in [true, false] {
                draw(&mut a, click_events(menu, pressed));
            }
            assert!(a.editor && !a.settings);
            a.draft.name = "Unsaved collection draft".into();
            let draft = a.draft.clone();
            let mut out = egui::FullOutput::default();
            for _ in 0..4 {
                out = draw(&mut a, vec![]);
            }
            let has_ring = |out: &egui::FullOutput, target: Rect| {
                out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.radius == 9. && target.contains(c.center) && s.clip_rect.contains(c.center)))
            };
            assert!(
                has_ring(&out, b.track),
                "Track disappeared with Collections at {size:?}"
            );
            assert!(
                has_ring(&out, b.fade),
                "Fade disappeared with Collections at {size:?}"
            );
            for pressed in [true, false] {
                draw(&mut a, click_events(b.track.center(), pressed));
            }
            assert_eq!(a.camera.follow, Follow::Center);
            for pressed in [true, false] {
                draw(&mut a, click_events(b.track.center(), pressed));
            }
            assert_eq!(a.camera.follow, Follow::Chase);
            assert!(a.editor && !a.settings);
            assert_eq!(a.draft, draft);
            for pressed in [true, false] {
                draw(&mut a, click_events(b.fade.center(), pressed));
            }
            assert!(a.focus && a.editor);
            for _ in 0..4 {
                out = draw(&mut a, vec![]);
            }
            assert!(!has_ring(&out, b.track));
            assert!(has_ring(&out, b.fade));
            for pressed in [true, false] {
                draw(&mut a, click_events(b.fade.center(), pressed));
            }
            assert!(!a.focus && a.editor);
            assert!(a.fade_always);
            assert_eq!(a.draft, draft);
            for _ in 0..4 {
                out = draw(&mut a, vec![]);
            }
            assert!(has_ring(&out, b.track) && has_ring(&out, b.fade));
            assert!(has_label(&out, "Collections"));
        }
    }

    #[test]
    fn unified_menu_small_viewport_tabs_remain_reachable() {
        let mut a = app();
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(320., 240.));
        let mut t = 0.;
        let mut draw = |a: &mut App, events: Vec<egui::Event>| {
            t += 0.2;
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(t),
                    events,
                    ..Default::default()
                },
                |ctx| a.ui(ctx),
            )
        };
        let pointer = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        for _ in 0..4 {
            draw(&mut a, vec![]);
        }
        let menu = Pos2::new(27.8, 19.8);
        draw(
            &mut a,
            vec![egui::Event::PointerMoved(menu), pointer(menu, true)],
        );
        draw(&mut a, vec![pointer(menu, false)]);
        let mut out = egui::FullOutput::default();
        for _ in 0..4 {
            out = draw(&mut a, vec![]);
        }
        assert!(a.editor && !a.settings);
        for label in ["Collections", "Settings", "×"] {
            let at = visible_label(&out, label).expect("reachable tab");
            assert!(screen.contains(at), "{label}");
        }
        let at = label_position(&out, "Settings");
        draw(
            &mut a,
            vec![egui::Event::PointerMoved(at), pointer(at, true)],
        );
        draw(&mut a, vec![pointer(at, false)]);
        for _ in 0..4 {
            out = draw(&mut a, vec![]);
        }
        assert!(a.settings && !a.editor);
        let collection = visible_label(&out, "Collections").unwrap();
        draw(
            &mut a,
            vec![
                egui::Event::PointerMoved(collection),
                pointer(collection, true),
            ],
        );
        draw(&mut a, vec![pointer(collection, false)]);
        assert!(a.editor && !a.settings);
    }
    #[test]
    fn settings_effect_choice_is_immediate_persistent_and_hidden_in_focus() {
        let path =
            std::env::temp_dir().join(format!("mathsaver-effect-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let mut a = App::new(Some(path.clone()), false).unwrap();
        assert_eq!(a.point_effect, PointEffect::Comet);
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        for _ in 0..4 {
            frame(&mut a, &ctx, &mut time, vec![]);
        }
        click(&mut a, &ctx, &mut time, Pos2::new(66., 29.));
        let menu = settle(&mut a, &ctx, &mut time);
        click(&mut a, &ctx, &mut time, label_position(&menu, "Settings"));
        assert!(a.settings && !a.editor);
        let mut out = frame(&mut a, &ctx, &mut time, vec![]);
        for _ in 0..3 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        let star = label_position(&out, "Spark Needle");
        click(&mut a, &ctx, &mut time, star);
        assert_eq!(a.point_effect, PointEffect::Star);
        assert_eq!(
            App::new(Some(path.clone()), true).unwrap().point_effect,
            PointEffect::Star
        );
        let out = frame(&mut a, &ctx, &mut time, vec![]);
        let flint = label_position(&out, "Spark Flint");
        click(&mut a, &ctx, &mut time, flint);
        assert_eq!(a.point_effect, PointEffect::SparkFlint);
        assert_eq!(
            App::new(Some(path.clone()), true).unwrap().point_effect,
            PointEffect::SparkFlint
        );
        let out = frame(&mut a, &ctx, &mut time, vec![]);
        let christmas = label_position(&out, "Christmas Star");
        assert!(christmas.x > 0. && christmas.y > 0.);
        click(&mut a, &ctx, &mut time, christmas);
        assert_eq!(a.point_effect, PointEffect::ChristmasStar);
        a.shortcut(egui::Key::F);
        let hidden = frame(&mut a, &ctx, &mut time, vec![]);
        assert_only_fade(&hidden);
        a.shortcut(egui::Key::F);
        assert!(a.settings);
        a.open_collection();
        assert!(a.editor && !a.settings);
        assert_eq!(
            App::new(Some(path.clone()), true).unwrap().point_effect,
            PointEffect::ChristmasStar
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
    fn christmas_star_compact_settings_keyboard() {
        let mut a = app();
        a.settings = true;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let mut draw = |a: &mut App, events: Vec<egui::Event>| {
            time += 0.2;
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(320., 240.))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| a.ui(ctx),
            )
        };
        let mut output = draw(&mut a, vec![]);
        for _ in 0..3 {
            output = draw(&mut a, vec![]);
        }
        for label in ["Comet", "Spark Needle", "Spark Flint", "Christmas Star"] {
            let at = label_position(&output, label);
            assert!(
                at.x >= 0. && at.x <= 320. && at.y >= 0. && at.y <= 240.,
                "{label}: {at:?}"
            );
            let visible = output.shapes.iter().any(|s| {
                matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == label)
                    && s.clip_rect.contains(at)
            });
            assert!(visible, "{label} is clipped");
        }
        let star = label_position(&output, "Spark Needle");
        draw(
            &mut a,
            vec![
                egui::Event::PointerMoved(star),
                egui::Event::PointerButton {
                    pos: star,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ],
        );
        draw(
            &mut a,
            vec![egui::Event::PointerButton {
                pos: star,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        );
        assert_eq!(a.point_effect, PointEffect::Star);
        let key = |key, pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Default::default(),
        };
        draw(&mut a, vec![key(egui::Key::Tab, true)]);
        draw(&mut a, vec![key(egui::Key::Tab, false)]);
        draw(&mut a, vec![key(egui::Key::Space, true)]);
        assert_eq!(a.point_effect, PointEffect::SparkFlint);
        draw(&mut a, vec![key(egui::Key::Space, false)]);
        draw(&mut a, vec![key(egui::Key::Tab, true)]);
        draw(&mut a, vec![key(egui::Key::Tab, false)]);
        draw(&mut a, vec![key(egui::Key::Space, true)]);
        assert_eq!(a.point_effect, PointEffect::ChristmasStar);
    }
    #[test]
    fn formula_help_examples_match_parser() {
        let [x, y, z, from, to]: [&str; 5] = FORMULA_EXAMPLE
            .lines()
            .map(|line| line.split_once(": ").unwrap().1)
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let example = Formula {
            name: "Help example".into(),
            x: x.into(),
            y: y.into(),
            z: z.into(),
            from: from.into(),
            to: to.into(),
            recurrence: None,
            fractal: None,
        };
        assert!(compile(&example).is_ok());
        for expr in [
            "t", "pi", "π", "2*t", "1.5", "(t+1)^2", "abs(t)", "sqrt(4)", "sin(t)", "cos(t)",
        ] {
            assert!(crate::curve::expression(expr, true).is_ok(), "{expr}");
        }
        assert!(crate::curve::expression("t", false).is_err());
        assert!(crate::curve::expression("4*pi", false).is_ok());
        for expr in ["2t", "integral(sin(t))", "derivative(t^2)"] {
            assert!(crate::curve::expression(expr, true).is_err(), "{expr}");
        }
    }
    #[test]
    fn formula_help_is_collapsed_and_keyboard_accessible_without_changing_draft() {
        let mut a = app();
        a.open_collection();
        let initial = a.draft.clone();
        let revision = a.revision;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let mut time = 0.;
        let mut out = frame(&mut a, &ctx, &mut time, vec![]);
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        let unsupported = "Integrals and derivatives are not supported.";
        assert!(!has_label(&out, unsupported));
        let syntax = label_position(&out, "Formula syntax");
        click(&mut a, &ctx, &mut time, syntax);
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        assert!(has_label(&out, unsupported));
        assert!(has_label(
            &out,
            "Helix example (enter only the expressions):"
        ));
        assert_eq!(a.draft, initial);
        assert_eq!(a.revision, revision);
        frame(
            &mut a,
            &ctx,
            &mut time,
            vec![egui::Event::Key {
                key: egui::Key::Space,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        assert!(!has_label(&out, unsupported));
        assert_eq!(a.draft, initial);
        assert_eq!(a.revision, revision);

        a.choose_named("Sin-Cos Map").unwrap();
        out = frame(&mut a, &ctx, &mut time, vec![]);
        let parameter_help = label_position(&out, "Parameter help");
        click(&mut a, &ctx, &mut time, parameter_help);
        for _ in 0..4 {
            out = frame(&mut a, &ctx, &mut time, vec![]);
        }
        assert!(has_label(&out, "Iterations: integers from 32 to 2048."));
        assert!(!has_label(&out, unsupported));
    }
    #[test]
    fn formula_help_matches_body_text_and_scrolls_on_narrow_screen() {
        let mut a = app();
        a.open_collection();
        let initial = a.draft.clone();
        let revision = a.revision;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let body_size = ctx.style().text_styles[&egui::TextStyle::Body].size;
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(320., 480.));
        let mut time = 0.;
        let mut draw = |events: Vec<egui::Event>| {
            time += 0.2;
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| a.ui(ctx),
            )
        };
        let mut out = draw(vec![]);
        for _ in 0..4 {
            out = draw(vec![]);
        }
        let visible = |out: &egui::FullOutput, label: &str| {
            out.shapes.iter().any(|s| {
                if let egui::Shape::Text(t) = &s.shape {
                    let center = t.pos + t.galley.size() * 0.5;
                    t.galley.text() == label
                        && screen.contains(center)
                        && s.clip_rect.contains(center)
                } else {
                    false
                }
            })
        };
        assert!(visible(&out, "Formula syntax"));
        let pos = label_position(&out, "Formula syntax");
        draw(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ]);
        draw(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }]);
        for _ in 0..4 {
            out = draw(vec![]);
        }
        let labels = [
            "Use t in x(t), y(t), z(t). From and To are constants.",
            "Decimal numbers, pi (π), + - * / ^ and ( ). Write 2*t, not 2t.",
            "Functions: sin(t), cos(t), abs(t), sqrt(4). Angles are in radians.",
            "Helix example (enter only the expressions):",
            FORMULA_EXAMPLE,
            "Integrals and derivatives are not supported.",
        ];
        let mut inspected = std::collections::HashSet::new();
        let scroll = |amount| {
            vec![
                egui::Event::PointerMoved(Pos2::new(pos.x, pos.y + 35.)),
                egui::Event::Scroll(Vec2::new(0., amount)),
            ]
        };
        for _ in 0..10 {
            for s in &out.shapes {
                let egui::Shape::Text(t) = &s.shape else {
                    continue;
                };
                let label = t.galley.text();
                if let Some(expected) = labels.iter().find(|&&text| text == label) {
                    if !s
                        .clip_rect
                        .intersects(Rect::from_min_size(t.pos, t.galley.size()))
                    {
                        continue;
                    }
                    inspected.insert(*expected);
                    assert!(
                        t.galley
                            .job
                            .sections
                            .iter()
                            .all(|section| { section.format.font_id.size >= body_size }),
                        "help uses text smaller than Body: {label}"
                    );
                    assert!(
                        t.pos.x >= screen.left()
                            && t.pos.x + t.galley.size().x <= s.clip_rect.right() + 1.,
                        "help does not wrap: {label}"
                    );
                }
            }
            if inspected.len() == labels.len()
                && visible(&out, "Save locally")
                && visible(&out, "Propose to collection")
            {
                break;
            }
            out = draw(scroll(-100.));
        }
        assert_eq!(
            inspected.len(),
            labels.len(),
            "all help text must be reachable"
        );
        assert!(visible(&out, "Save locally"));
        assert!(visible(&out, "Propose to collection"));
        drop(draw);
        assert_eq!(a.draft, initial);
        assert_eq!(a.revision, revision);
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
