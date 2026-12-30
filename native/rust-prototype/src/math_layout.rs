//! Native math layout for the already validated formula AST. Editor text and evaluation
//! remain unchanged. No external markup, script engine, or downloaded font.
use crate::curve::{expression, Expr, Formula};
use egui::{Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::sync::{Arc, Weak};

enum Mark {
    Glyph(Vec2, Arc<egui::Galley>),
    Line(Vec2, Vec2, f32),
}
struct MathBox {
    width: f32,
    above: f32,
    below: f32,
    marks: Vec<Mark>,
}
impl MathBox {
    fn height(&self) -> f32 {
        self.above + self.below
    }
    fn new(width: f32, above: f32, below: f32) -> Self {
        Self {
            width,
            above,
            below,
            marks: Vec::new(),
        }
    }
    fn place(&mut self, mut other: Self, x: f32, y: f32) {
        let d = Vec2::new(x, y);
        for mark in &mut other.marks {
            match mark {
                Mark::Glyph(p, _) => *p += d,
                Mark::Line(a, b, _) => {
                    *a += d;
                    *b += d;
                }
            }
        }
        self.marks.append(&mut other.marks);
    }
    fn paint(&self, painter: &Painter, baseline: Pos2, color: Color32) {
        for mark in &self.marks {
            match mark {
                Mark::Glyph(p, galley) => {
                    painter.galley(baseline + *p, galley.clone(), color);
                }
                Mark::Line(a, b, w) => {
                    painter.line_segment([baseline + *a, baseline + *b], Stroke::new(*w, color));
                }
            };
        }
    }
}
struct Layout<'a> {
    painter: &'a Painter,
    color: Color32,
}
impl Layout<'_> {
    fn text(&self, value: impl Into<String>, size: f32) -> MathBox {
        let galley =
            self.painter
                .layout_no_wrap(value.into(), FontId::proportional(size), self.color);
        let dim = galley.size();
        let above = dim.y * 0.79;
        let mut b = MathBox::new(dim.x, above, dim.y - above);
        b.marks.push(Mark::Glyph(Vec2::new(0., -above), galley));
        b
    }
    fn horizontal(&self, parts: Vec<MathBox>, gap: f32) -> MathBox {
        let above = parts.iter().map(|b| b.above).fold(0., f32::max);
        let below = parts.iter().map(|b| b.below).fold(0., f32::max);
        let width =
            parts.iter().map(|b| b.width).sum::<f32>() + gap * parts.len().saturating_sub(1) as f32;
        let mut out = MathBox::new(width, above, below);
        let mut x = 0.;
        for b in parts {
            let w = b.width;
            out.place(b, x, 0.);
            x += w + gap;
        }
        out
    }
    fn surround(&self, child: MathBox, left: &str, right: &str, size: f32) -> MathBox {
        // Scale the delimiter to the body; balance it around the mathematical axis.
        let delimiter_size = size.max(child.height() * 0.72);
        let axis = -size * 0.25;
        let l = self.text(left, delimiter_size);
        let r = self.text(right, delimiter_size);
        let ly = axis + (l.above - l.below) * 0.5;
        let ry = axis + (r.above - r.below) * 0.5;
        let mut out = MathBox::new(
            l.width + child.width + r.width,
            child.above.max(l.above - ly).max(r.above - ry),
            child.below.max(l.below + ly).max(r.below + ry),
        );
        let lx = l.width;
        let cx = child.width;
        out.place(l, 0., ly);
        out.place(child, lx, 0.);
        out.place(r, lx + cx, ry);
        out
    }
    fn frac(&self, a: MathBox, b: MathBox, size: f32) -> MathBox {
        let pad = size * 0.21;
        let axis = -size * 0.24;
        let gap = size * 0.17;
        let w = a.width.max(b.width) + 2. * pad;
        let na = axis - gap - a.below;
        let db = axis + gap + b.above;
        let mut out = MathBox::new(w, a.above - na, b.below + db);
        let ax = (w - a.width) * 0.5;
        let bx = (w - b.width) * 0.5;
        out.place(a, ax, na);
        out.place(b, bx, db);
        out.marks.push(Mark::Line(
            Vec2::new(0., axis),
            Vec2::new(w, axis),
            (size * 0.065).max(0.5),
        ));
        out
    }
    fn power(&self, base: MathBox, exp: MathBox, size: f32) -> MathBox {
        let ex_y = -base.above * 0.84 - exp.below - size * 0.035;
        let x = base.width + size * 0.07;
        let mut out = MathBox::new(
            x + exp.width,
            base.above.max(exp.above - ex_y),
            base.below.max(ex_y + exp.below),
        );
        out.place(base, 0., 0.);
        out.place(exp, x, ex_y);
        out
    }
    fn radical(&self, arg: MathBox, size: f32) -> MathBox {
        let sign = self.text("√", size.max(arg.height() * 0.74));
        let x = sign.width;
        let roof = -arg.above - size * 0.13;
        let mut out = MathBox::new(
            x + arg.width,
            sign.above.max(-roof),
            sign.below.max(arg.below),
        );
        out.marks.push(Mark::Line(
            Vec2::new(x * 0.8, roof),
            Vec2::new(out.width, roof),
            (size * 0.065).max(0.5),
        ));
        out.place(sign, 0., 0.);
        out.place(arg, x, 0.);
        out
    }
    fn expr(&self, e: &Expr, size: f32, minimum: u8) -> MathBox {
        let (b, prec) = match e {
            Expr::Number(n) => (self.text(n.to_string(), size), 4),
            Expr::Pi => (self.text("π", size), 4),
            Expr::T => (self.text("t", size), 4),
            Expr::Neg(a) => (
                self.horizontal(vec![self.text("−", size), self.expr(a, size, 3)], 0.),
                3,
            ),
            Expr::Function(f, a) => {
                let arg = self.expr(a, size, 0);
                let b = match f.as_str() {
                    "abs" => self.surround(arg, "|", "|", size),
                    "sqrt" => self.radical(arg, size),
                    _ => self.horizontal(
                        vec![self.text(f, size), self.surround(arg, "(", ")", size)],
                        size * 0.06,
                    ),
                };
                (b, 4)
            }
            Expr::Binary('/', a, b) => (
                self.frac(
                    self.expr(a, size * 0.87, 0),
                    self.expr(b, size * 0.87, 0),
                    size,
                ),
                4,
            ),
            Expr::Binary('^', a, b) => (
                self.power(self.expr(a, size, 4), self.expr(b, size * 0.68, 0), size),
                3,
            ),
            Expr::Binary(op, a, b) => {
                let (p, label) = match op {
                    '+' => (1, "+"),
                    '-' => (1, "−"),
                    '*' => (2, "·"),
                    _ => (1, "?"),
                };
                (
                    self.horizontal(
                        vec![
                            self.expr(a, size, p),
                            self.text(label, size),
                            self.expr(b, size, p + 1),
                        ],
                        size * 0.15,
                    ),
                    p,
                )
            }
        };
        if prec < minimum {
            self.surround(b, "(", ")", size)
        } else {
            b
        }
    }

    /// One mathematical equation as a visual group. Labels and equals signs use
    /// fixed columns; every continuation starts underneath the right-hand side.
    fn coordinate(
        &self,
        label: &str,
        source: &str,
        size: f32,
        limit: f32,
        label_width: f32,
    ) -> MathBox {
        let label_box = self.text(label, size);
        let equals = self.text("=", size);
        let equals_x = label_width + size * 0.30;
        let rhs_x = equals_x + equals.width + size * 0.38;
        let rhs_limit = (limit - rhs_x).max(size);
        let mut lines = Vec::new();
        if let Ok(expr) = expression(source, true) {
            let full = self.expr(&expr, size, 0);
            if full.width <= rhs_limit {
                lines.push(full);
            } else {
                // Break only top-level left-associated plus/minus terms.
                fn terms<'a>(e: &'a Expr, out: &mut Vec<(Option<char>, &'a Expr)>) {
                    if let Expr::Binary(op @ ('+' | '-'), a, b) = e {
                        terms(a, out);
                        out.push((Some(*op), b));
                    } else {
                        out.push((None, e));
                    }
                }
                let mut nodes = Vec::new();
                terms(&expr, &mut nodes);
                let mut current = Vec::new();
                let mut used = 0.;
                let gap = size * 0.24;
                for (sign, node) in nodes {
                    let term = self.expr(node, size, if sign.is_some() { 2 } else { 0 });
                    let term = if let Some(sign) = sign {
                        self.horizontal(
                            vec![self.text(if sign == '-' { "−" } else { "+" }, size), term],
                            size * 0.17,
                        )
                    } else {
                        term
                    };
                    if !current.is_empty() && used + gap + term.width > rhs_limit {
                        lines.push(self.horizontal(current, gap));
                        current = Vec::new();
                        used = 0.;
                    }
                    used += if current.is_empty() {
                        term.width
                    } else {
                        gap + term.width
                    };
                    current.push(term);
                }
                if !current.is_empty() {
                    lines.push(self.horizontal(current, gap));
                }
            }
        } else {
            lines.push(self.text(source, size));
        }
        let first = &lines[0];
        let first_above = first.above.max(label_box.above).max(equals.above);
        let first_below = first.below.max(label_box.below).max(equals.below);
        let width = rhs_x + lines.iter().map(|b| b.width).fold(0., f32::max);
        let continuation_gap = size * 0.32;
        let below = first_below
            + lines
                .iter()
                .skip(1)
                .map(|row| row.height() + continuation_gap)
                .sum::<f32>();
        let mut out = MathBox::new(width, first_above, below);
        let label_x = label_width - label_box.width;
        out.place(label_box, label_x, 0.);
        out.place(equals, equals_x, 0.);
        let mut y = 0.;
        let mut previous_below = first_below;
        for (i, line) in lines.into_iter().enumerate() {
            if i > 0 {
                y += previous_below + continuation_gap + line.above;
            }
            previous_below = if i == 0 { first_below } else { line.below };
            out.place(line, rhs_x, y);
        }
        out
    }
    fn indexed(&self, name: &str, index: &str, size: f32) -> MathBox {
        let base = self.text(name, size);
        let sub = self.text(index, size * 0.68);
        let x = base.width + size * 0.035;
        let y = base.below + sub.above * 0.34;
        let mut out = MathBox::new(
            x + sub.width,
            base.above.max(sub.above - y),
            base.below.max(y + sub.below),
        );
        out.place(base, 0., 0.);
        out.place(sub, x, y);
        out
    }
    fn map_equation(&self, label: MathBox, rhs: MathBox, label_width: f32, size: f32) -> MathBox {
        let eq = self.text("=", size);
        let eq_x = label_width + size * 0.3;
        let rhs_x = eq_x + eq.width + size * 0.38;
        let mut out = MathBox::new(
            rhs_x + rhs.width,
            label.above.max(eq.above).max(rhs.above),
            label.below.max(eq.below).max(rhs.below),
        );
        let lx = label_width - label.width;
        out.place(label, lx, 0.);
        out.place(eq, eq_x, 0.);
        out.place(rhs, rhs_x, 0.);
        out
    }
    fn map_rows(&self, map: &crate::curve::Recurrence, size: f32) -> Vec<MathBox> {
        if map.kind.spatial() {
            return vec![
                self.text(map.kind.title(), size),
                self.text(map.kind.mathematical_caption(), size * 0.78),
                self.text("3D · bounded numerical path", size * 0.74),
            ];
        }
        let x = self.indexed("x", "n+1", size);
        let y = self.indexed("y", "n+1", size);
        let width = x.width.max(y.width);
        let x2 = self.power(
            self.indexed("x", "n", size),
            self.text("2", size * 0.68),
            size,
        );
        let y2 = self.power(
            self.indexed("y", "n", size),
            self.text("2", size * 0.68),
            size,
        );
        let a = self.horizontal(
            vec![
                x2,
                self.text("−", size),
                y2,
                self.text("+", size),
                self.text("a", size),
            ],
            size * 0.15,
        );
        let b = self.horizontal(
            vec![
                self.text("2", size),
                self.indexed("x", "n", size),
                self.indexed("y", "n", size),
                self.text("+", size),
                self.text("b", size),
            ],
            size * 0.15,
        );
        let sin = self.horizontal(
            vec![self.text("sin", size), self.surround(a, "(", ")", size)],
            size * 0.06,
        );
        let cos = self.horizontal(
            vec![self.text("cos", size), self.surround(b, "(", ")", size)],
            size * 0.06,
        );
        let mut rows = vec![
            self.map_equation(x, sin, width, size),
            self.map_equation(y, cos, width, size),
        ];
        if let Ok(p) = map.parameters() {
            let small = size * 0.85;
            rows.push(self.text(format!("a = {},  b = {}", p.a, p.b), small));
            rows.push(self.horizontal(
                vec![
                    self.indexed("x", "0", small),
                    self.text(format!("= {},", p.x0), small),
                    self.indexed("y", "0", small),
                    self.text(format!("= {}", p.y0), small),
                ],
                small * 0.12,
            ));
            rows.push(self.text(format!("n = 0 … {},  z = 0", p.iterations), small));
        }
        rows
    }
    fn rows(&self, f: &Formula, size: f32, max_width: f32) -> Vec<MathBox> {
        if let Some(preset) = f.trajectory_preset() {
            return vec![
                self.text(&f.name, size),
                self.text(preset.rule(), size * 0.9),
                self.text(
                    format!("n = {}, N = {}, 3D", preset.depth(), preset.count()),
                    size * 0.8,
                ),
            ];
        }
        if let Some(fractal) = &f.fractal {
            let small = size * 0.9;
            let (prefix, base, note) = match fractal.kind {
                crate::curve::FractalKind::KochSnowflake => ("N = 3 ·", "4", ", 60° peaks"),
                crate::curve::FractalKind::HeighwayDragon => ("N =", "2", ", turns ±90°"),
                crate::curve::FractalKind::SpatialKoch => ("N = 3 ·", "4", ", spatial peaks"),
                crate::curve::FractalKind::SpatialDragon => ("N =", "2", ", spatial folds"),
            };
            // The installed font does not guarantee a Unicode superscript n.
            // Use the native math layout's actual raised exponent instead.
            let rule = self.horizontal(
                vec![
                    self.text(prefix, small),
                    self.power(self.text(base, small), self.text("n", small * 0.68), small),
                    self.text(note, small),
                ],
                small * 0.13,
            );
            return vec![
                self.text(fractal.kind.name(), size),
                rule,
                self.text(
                    format!(
                        "n = {} (max {}), {}",
                        fractal.depth,
                        fractal.kind.max_depth(),
                        match fractal.kind {
                            crate::curve::FractalKind::SpatialKoch
                            | crate::curve::FractalKind::SpatialDragon => "3D",
                            _ => "z = 0",
                        }
                    ),
                    size * 0.8,
                ),
            ];
        }
        if let Some(map) = &f.recurrence {
            if f.is_changing_attractor() {
                let mut rows = self.map_rows(map, size);
                rows.truncate(2);
                rows.push(self.text("z[n] = x[n−1]", size * 0.85));
                rows.push(self.text("a = 5.86 + .028 cos(t)", size * 0.8));
                rows.push(self.text("b = 3.83 + .03 sin(t)", size * 0.8));
                rows.push(self.text("48,000 actual samples", size * 0.72));
                return rows;
            }
            return self.map_rows(map, size);
        }
        let mut out = Vec::new();
        let label_width = ["x(t)", "y(t)", "z(t)"]
            .iter()
            .map(|name| self.text(*name, size).width)
            .fold(0., f32::max);
        for (name, expr) in [("x(t)", &f.x), ("y(t)", &f.y), ("z(t)", &f.z)] {
            out.push(self.coordinate(name, expr, size, max_width, label_width));
        }
        let range = match (expression(&f.from, false), expression(&f.to, false)) {
            (Ok(a), Ok(b)) => self.horizontal(
                vec![
                    self.expr(&a, size, 0),
                    self.text("≤ t ≤", size),
                    self.expr(&b, size, 0),
                ],
                size * 0.22,
            ),
            _ => self.text(format!("{} ≤ t ≤ {}", f.from, f.to), size),
        };
        out.push(range);
        out
    }
}
fn dimensions(rows: &[MathBox], gap: f32) -> Vec2 {
    Vec2::new(
        rows.iter().map(|b| b.width).fold(0., f32::max),
        rows.iter().map(MathBox::height).sum::<f32>() + gap * rows.len().saturating_sub(1) as f32,
    )
}
fn fit(layout: &Layout<'_>, formula: &Formula, size: f32, max: Vec2) -> (Vec<MathBox>, f32, Vec2) {
    let mut font = size;
    for _ in 0..18 {
        let rows = layout.rows(formula, font, max.x);
        let gap = font * 0.68;
        let dim = dimensions(&rows, gap);
        if dim.x <= max.x && dim.y <= max.y {
            return (rows, gap, dim);
        }
        font *= 0.91;
    }
    let rows = layout.rows(formula, font, max.x);
    let gap = font * 0.68;
    let dim = dimensions(&rows, gap);
    (rows, gap, dim)
}
type Atlas = egui::epaint::mutex::Mutex<egui::epaint::TextureAtlas>;
struct CachedLayout {
    formula: Formula,
    max: Vec2,
    color: Color32,
    atlas: Weak<Atlas>,
    rows: Vec<MathBox>,
    gap: f32,
    dim: Vec2,
}
/// One bounded layout for the currently visible formula. Galleys are reused
/// only while their original font atlas is alive; egui replaces that atlas on
/// DPI, font or texture-limit changes. No stored absolute screen coordinates.
#[derive(Default)]
pub(crate) struct FormulaLayoutCache(Option<CachedLayout>);
impl FormulaLayoutCache {
    fn layout(&mut self, ui: &Ui, formula: &Formula, max: Vec2, color: Color32) -> &CachedLayout {
        let atlas = ui.fonts(|f| f.texture_atlas());
        let atlas = Arc::downgrade(&atlas);
        if !self.0.as_ref().is_some_and(|c| {
            c.formula == *formula && c.max == max && c.color == color && c.atlas.ptr_eq(&atlas)
        }) {
            let layout = Layout {
                painter: ui.painter(),
                color,
            };
            let size = (max.x * 0.052).clamp(10., 17.);
            let (rows, gap, dim) = fit(&layout, formula, size, max);
            self.0 = Some(CachedLayout {
                formula: formula.clone(),
                max,
                color,
                atlas,
                rows,
                gap,
                dim,
            });
        }
        self.0.as_ref().unwrap()
    }
    pub(crate) fn widget(
        &mut self,
        ui: &mut Ui,
        formula: &Formula,
        max: Vec2,
        color: Color32,
    ) -> egui::Response {
        let layout = self.layout(ui, formula, max, color);
        let (rect, response) = ui.allocate_exact_size(layout.dim, Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                "Open collection — mathematical formula",
            )
        });
        let p = ui
            .painter()
            .with_clip_rect(Rect::from_min_size(rect.min, max));
        let mut y = rect.top();
        for row in &layout.rows {
            row.paint(&p, Pos2::new(rect.left(), y + row.above), color);
            y += row.height() + layout.gap;
        }
        response.on_hover_text("Open collection")
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formula_layout_cache_reuses_only_exact_layout_and_live_atlas() {
        let forms = crate::curve::builtin_formulas().unwrap();
        let ctx = crate::fonts::context();
        let mut cache = FormulaLayoutCache::default();
        let max = Vec2::new(248., 194.);
        let mut previous_atlas: Option<Weak<Atlas>> = None;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let a = cache.layout(ui, &forms[0], max, Color32::WHITE);
                let rows = a.rows.as_ptr();
                let dim = a.dim;
                previous_atlas = Some(a.atlas.clone());
                assert_eq!(
                    cache
                        .layout(ui, &forms[0], max, Color32::WHITE)
                        .rows
                        .as_ptr(),
                    rows
                );
                assert_eq!(cache.layout(ui, &forms[0], max, Color32::WHITE).dim, dim);
                assert_eq!(
                    cache.layout(ui, &forms[0], max, Color32::GREEN).color,
                    Color32::GREEN
                );
                let small = Vec2::new(130., 112.);
                assert_eq!(
                    cache.layout(ui, &forms[0], small, Color32::GREEN).max,
                    small
                );
                let next = cache.layout(ui, &forms[1], max, Color32::WHITE);
                assert_eq!(next.formula, forms[1]);
            });
        });
        let new_ctx = crate::fonts::context();
        let _ = new_ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let next = cache.layout(ui, &forms[1], max, Color32::WHITE);
                assert!(!next.atlas.ptr_eq(previous_atlas.as_ref().unwrap()));
                assert!(next
                    .atlas
                    .ptr_eq(&Arc::downgrade(&ui.fonts(|f| f.texture_atlas()))));
            });
        });
    }
    #[test]
    fn equation_columns_and_continuations_are_aligned() {
        let ctx = crate::fonts::context();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let l = Layout {
                    painter: ui.painter(),
                    color: Color32::WHITE,
                };
                let size = 13.;
                let label_width = ["x(t)", "y(t)", "z(t)"]
                    .iter()
                    .map(|n| l.text(*n, size).width)
                    .fold(0., f32::max);
                let a = l.coordinate(
                    "x(t)",
                    "sin(t)+cos(t)+sin(t)+cos(t)",
                    size,
                    110.,
                    label_width,
                );
                let b = l.coordinate("y(t)", "t", size, 110., label_width);
                let position = |row: &MathBox, label: &str| {
                    row.marks
                        .iter()
                        .find_map(|m| match m {
                            Mark::Glyph(p, g) if g.job.text == label => Some(*p),
                            _ => None,
                        })
                        .unwrap()
                };
                let eq_a = position(&a, "=");
                let eq_b = position(&b, "=");
                assert!((eq_a.x - eq_b.x).abs() < 0.01);
                let rhs_x = eq_a.x + l.text("=", size).width + size * 0.38;
                let pluses: Vec<_> = a
                    .marks
                    .iter()
                    .filter_map(|m| match m {
                        Mark::Glyph(p, g) if g.job.text == "+" => Some(*p),
                        _ => None,
                    })
                    .collect();
                assert!(!pluses.is_empty());
                assert!(pluses
                    .iter()
                    .any(|p| (p.x - rhs_x).abs() < 0.01 && p.y > eq_a.y));
                assert!(pluses.iter().all(|p| p.x >= rhs_x - 0.01));
                assert!(a.below > b.below);
                let tree = crate::curve::builtin_formulas()
                    .unwrap()
                    .into_iter()
                    .find(|f| f.name == "Christmas tree")
                    .unwrap();
                let (groups, gap, dim) = fit(&l, &tree, size, Vec2::new(248., 194.));
                assert_eq!(groups.len(), 4); // x, y, z, and domain, never crowded into a shared line
                assert!(gap >= 4. && dim.x <= 248.1 && dim.y <= 194.1);
                assert!(groups
                    .iter()
                    .all(|group| group.width.is_finite() && group.height() > 0.));
            });
        });
    }
    #[test]
    fn actual_math_box_contains_fraction_line_and_pi_and_fits_builtins() {
        let ctx = crate::fonts::context();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let l = Layout {
                    painter: ui.painter(),
                    color: Color32::WHITE,
                };
                let expr = expression("abs(t^2)/(sqrt(pi)+1)", true).unwrap();
                let b = l.expr(&expr, 14., 0);
                assert!(
                    b.marks
                        .iter()
                        .filter(|m| matches!(m, Mark::Line(..)))
                        .count()
                        >= 2
                );
                assert!(b
                    .marks
                    .iter()
                    .any(|m| matches!(m,Mark::Glyph(_,g) if g.job.text=="π")));
                for formula in crate::curve::builtin_formulas().unwrap() {
                    if formula.fractal.is_some() {
                        let rows = l.rows(&formula, 13., 248.);
                        let raised = rows[1]
                            .marks
                            .iter()
                            .find_map(|m| match m {
                                Mark::Glyph(p, g) if g.job.text == "n" => Some(p.y),
                                _ => None,
                            })
                            .expect("actual raised exponent glyph");
                        let base = rows[1]
                            .marks
                            .iter()
                            .find_map(|m| match m {
                                Mark::Glyph(p, g) if g.job.text == "4" || g.job.text == "2" => {
                                    Some(p.y)
                                }
                                _ => None,
                            })
                            .unwrap();
                        assert!(raised < base, "exponent must be raised");
                    }
                    for max in [Vec2::new(248., 170.), Vec2::new(130., 112.)] {
                        let (_, _, d) = fit(&l, &formula, 13., max);
                        assert!(
                            d.x <= max.x + 0.1 && d.y <= max.y + 0.1,
                            "{}: {d:?} / {max:?}",
                            formula.name
                        );
                    }
                }
            });
        });
    }
}
