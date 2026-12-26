use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

pub const STEPS: usize = 720;
// The phase remains 720 units; render and tracking share a denser arc lookup.
pub const ARC_STEPS: usize = STEPS * 8;
pub const RADIUS: f64 = 2.86;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Formula {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub x: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub y: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub z: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurrence: Option<Recurrence>,
}
/// Only the explicitly supported iterative map; no evaluated user expressions.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Recurrence {
    pub kind: RecurrenceKind,
    pub a: String,
    pub b: String,
    pub x0: String,
    pub y0: String,
    pub iterations: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum RecurrenceKind {
    #[serde(rename = "sin-cos-map")]
    SinCosMap,
}
pub(crate) struct MapParameters {
    pub a: f64,
    pub b: f64,
    pub x0: f64,
    pub y0: f64,
    pub iterations: usize,
}
impl Recurrence {
    pub(crate) fn parameters(&self) -> Result<MapParameters, String> {
        fn number(s: &str, max: f64, name: &str) -> Result<f64, String> {
            let v = s.trim();
            if v.len() > 24 {
                return Err(format!("{name}: use a finite decimal value."));
            }
            let n = v
                .parse::<f64>()
                .map_err(|_| format!("{name}: use a finite decimal value."))?;
            if !n.is_finite() || n.abs() > max {
                return Err(format!("{name}: use a value between {} and {max}.", -max));
            }
            Ok(n)
        }
        let iterations = self
            .iterations
            .trim()
            .parse::<usize>()
            .map_err(|_| "Iterations: enter an integer from 32 to 2048.")?;
        if !(32..=2048).contains(&iterations) || self.iterations.len() > 8 {
            return Err("Iterations: enter an integer from 32 to 2048.".into());
        }
        Ok(MapParameters {
            a: number(&self.a, 100., "a")?,
            b: number(&self.b, 100., "b")?,
            x0: number(&self.x0, 10., "x0")?,
            y0: number(&self.y0, 10., "y0")?,
            iterations,
        })
    }
}
fn map_step(x: f64, y: f64, a: f64, b: f64) -> (f64, f64) {
    // Both right-hand sides use the same old pair (x_n,y_n).
    ((x * x - y * y + a).sin(), (2. * x * y + b).cos())
}
fn map_points(p: &MapParameters) -> Vec<[f64; 3]> {
    let mut result = Vec::with_capacity(p.iterations + 1);
    let mut x = p.x0;
    let mut y = p.y0;
    result.push([x, y, 0.]);
    for _ in 0..p.iterations {
        (x, y) = map_step(x, y, p.a, p.b);
        result.push([x, y, 0.]);
    }
    result
}
fn compile_recurrence(r: &Recurrence) -> Result<Curve, String> {
    let p = r.parameters()?;
    let raw = map_points(&p);
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for point in &raw {
        for k in 0..2 {
            lo[k] = lo[k].min(point[k]);
            hi[k] = hi[k].max(point[k]);
        }
    }
    let center = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
    let radius = raw
        .iter()
        .map(|p| (p[0] - center[0]).hypot(p[1] - center[1]))
        .fold(0., f64::max);
    if radius < 1e-8 {
        return Err("The iteration does not move; choose different parameters.".into());
    }
    let points: Vec<Vec3> = raw
        .iter()
        .map(|p| {
            Vec3::new(
                ((p[0] - center[0]) * RADIUS / radius) as f32,
                ((p[1] - center[1]) * RADIUS / radius) as f32,
                0.,
            )
        })
        .collect();
    // Exact ordered samples. Only the displayed traversal interpolates linearly
    // between adjacent samples, then retraces at the endpoint without an invented closing edge.
    Ok(Curve {
        arc: points.clone(),
        points,
        open: true,
        xy_upright: false,
        recurrence_steps: Some(p.iterations),
    })
}
#[derive(Clone, Debug)]
pub struct Curve {
    pub points: Vec<Vec3>,
    pub arc: Vec<Vec3>,
    pub open: bool,
    pub xy_upright: bool,
    pub recurrence_steps: Option<usize>,
}
impl Curve {
    pub fn base_point(&self, phase: f32) -> Vec3 {
        if self.recurrence_steps.is_some() {
            return self.map_display_point(f64::from(phase));
        }
        let u = phase.rem_euclid(1440.);
        let mut m = if self.open {
            u.min(1440. - u)
        } else {
            u % 720.
        };
        if self.open {
            let ease = |v: f32| v * v * (2. - v / 8.) / 8.;
            if m < 8. {
                m = ease(m)
            } else if m > 712. {
                m = 720. - ease(720. - m)
            }
        }
        let sample = m * ARC_STEPS as f32 / STEPS as f32;
        let i = (sample.floor() as usize).min(ARC_STEPS - 1);
        let t = sample - i as f32;
        let lookup = |j: isize| {
            let k = if self.open {
                j.clamp(0, ARC_STEPS as isize)
            } else {
                j.rem_euclid(ARC_STEPS as isize)
            };
            self.arc[k as usize]
        };
        let a = lookup(i as isize - 1);
        let b = lookup(i as isize);
        let c = lookup(i as isize + 1);
        let d = lookup(i as isize + 2);
        // Catmull-Rom: shared C1 interpolation, including the closed seam.
        let v = (c - a) * 0.5;
        let w = (d - b) * 0.5;
        b + t * (v + t * (3. * (c - b) - 2. * v - w + t * (2. * (b - c) + v + w)))
    }
    fn map_display_point(&self, phase: f64) -> Vec3 {
        let n = self.recurrence_steps.expect("recurrence point");
        let u = phase.rem_euclid(1440.);
        let index = u.min(1440. - u) * n as f64 / 720.;
        let i = (index.floor() as usize).min(n - 1);
        self.points[i].lerp(self.points[i + 1], (index - i as f64) as f32)
    }
    pub fn track(&self, phase: impl Into<f64>) -> Vec3 {
        let q = phase.into();
        if self.recurrence_steps.is_some() {
            return self.map_display_point(q);
        }
        let t = q * std::f64::consts::PI / 360.;
        let a = t * 2_f64.sqrt() / 5.;
        let b = t * 3_f64.sqrt() / 7.;
        let r = (1. + 0.065 * a.cos()) as f32;
        // Reduce the repeating phase in f64 before converting lookup
        // coordinates; do not quantize animation after hours of uptime.
        let p = self.base_point(q.rem_euclid(1440.) as f32);
        Vec3::new(
            r * p.x + (0.105 * b.sin()) as f32,
            r * p.y + (0.105 * b.cos()) as f32,
            p.z + (0.21 * a.sin()) as f32,
        )
    }
}
#[derive(Clone, Debug, PartialEq)]
enum Token {
    Num(f64),
    Word(String),
    Char(char),
}
#[derive(Clone, Debug)]
pub(crate) enum Expr {
    Number(f64),
    Pi,
    T,
    Neg(Box<Expr>),
    Function(String, Box<Expr>),
    Binary(char, Box<Expr>, Box<Expr>),
}
impl Expr {
    fn eval(&self, t: f64) -> f64 {
        match self {
            Self::Number(n) => *n,
            Self::Pi => PI,
            Self::T => t,
            Self::Neg(a) => -a.eval(t),
            Self::Function(f, a) => {
                let v = a.eval(t);
                match f.as_str() {
                    "sin" => v.sin(),
                    "cos" => v.cos(),
                    "abs" => v.abs(),
                    "sqrt" => v.sqrt(),
                    _ => f64::NAN,
                }
            }
            Self::Binary(op, a, b) => {
                let x = a.eval(t);
                let y = b.eval(t);
                match op {
                    '+' => x + y,
                    '-' => x - y,
                    '*' => x * y,
                    '/' => x / y,
                    '^' => x.powf(y),
                    _ => f64::NAN,
                }
            }
        }
    }
}
struct Parser {
    tokens: Vec<Token>,
    i: usize,
    variable: bool,
}
impl Parser {
    fn take(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.i)?.clone();
        self.i += 1;
        Some(t)
    }
    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.take() == Some(Token::Char(c)) {
            Ok(())
        } else {
            Err(format!("Expected {c}"))
        }
    }
    fn read(&mut self, min: i32) -> Result<Expr, String> {
        let mut a = match self.take() {
            Some(Token::Num(n)) => Expr::Number(n),
            Some(Token::Word(w)) if w == "t" && self.variable => Expr::T,
            Some(Token::Word(w)) if w == "pi" => Expr::Pi,
            Some(Token::Char('-')) => Expr::Neg(Box::new(self.read(3)?)),
            Some(Token::Char('(')) => {
                let v = self.read(0)?;
                self.expect(')')?;
                v
            }
            Some(Token::Word(w)) if ["sin", "cos", "abs", "sqrt"].contains(&w.as_str()) => {
                self.expect('(')?;
                let v = self.read(0)?;
                self.expect(')')?;
                Expr::Function(w, Box::new(v))
            }
            _ => return Err("Use t, pi, sin, cos, abs, sqrt and arithmetic.".into()),
        };
        loop {
            let (op, precedence) = match self.tokens.get(self.i) {
                Some(Token::Char(c @ ('+' | '-'))) => (*c, 1),
                Some(Token::Char(c @ ('*' | '/'))) => (*c, 2),
                Some(Token::Char('^')) => ('^', 3),
                _ => break,
            };
            if precedence < min {
                break;
            }
            self.i += 1;
            let b = self.read(precedence + if precedence == 3 { 0 } else { 1 })?;
            a = Expr::Binary(op, Box::new(a), Box::new(b));
        }
        Ok(a)
    }
}
pub(crate) fn expression(s: &str, variable: bool) -> Result<Expr, String> {
    if s.chars().count() > 120 {
        return Err("Use up to 120 characters.".into());
    }
    let normalized = s.to_lowercase().replace('π', "pi").replace('−', "-");
    let v: Vec<char> = normalized.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let c = v[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < v.len() && v[i].is_ascii_digit() {
                i += 1
            }
            if i + 1 < v.len() && v[i] == '.' && v[i + 1].is_ascii_digit() {
                i += 1;
                while i < v.len() && v[i].is_ascii_digit() {
                    i += 1
                }
            }
            let n = v[start..i]
                .iter()
                .collect::<String>()
                .parse::<f64>()
                .map_err(|_| "Invalid number")?;
            tokens.push(Token::Num(n));
        } else if c.is_ascii_lowercase() {
            let start = i;
            i += 1;
            while i < v.len() && v[i].is_ascii_lowercase() {
                i += 1
            }
            tokens.push(Token::Word(v[start..i].iter().collect()));
        } else {
            tokens.push(Token::Char(c));
            i += 1
        }
    }
    let mut parser = Parser {
        tokens,
        i: 0,
        variable,
    };
    let expr = parser.read(0)?;
    if parser.i != parser.tokens.len() {
        return Err("Check operators. Use * for multiplication.".into());
    }
    Ok(expr)
}
pub fn compile(formula: &Formula) -> Result<Curve, String> {
    if formula.name.trim().is_empty() || formula.name.chars().count() > 42 {
        return Err("Enter a name (1–42 characters).".into());
    }
    if let Some(recurrence) = &formula.recurrence {
        if [
            &formula.x,
            &formula.y,
            &formula.z,
            &formula.from,
            &formula.to,
        ]
        .iter()
        .any(|s| !s.is_empty())
        {
            return Err("Choose either a parametric formula or a recurrence, not both.".into());
        }
        return compile_recurrence(recurrence);
    }
    let from = expression(&formula.from, false)?.eval(0.);
    let to = expression(&formula.to, false)?.eval(0.);
    if !(to > from && from >= -10_000. && to <= 10_000.) {
        return Err("Check the parameter range.".into());
    }
    let expr = [
        expression(&formula.x, true)?,
        expression(&formula.y, true)?,
        expression(&formula.z, true)?,
    ];
    let mut pts = Vec::with_capacity(ARC_STEPS + 1);
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for i in 0..=ARC_STEPS {
        let t = from + (to - from) * i as f64 / ARC_STEPS as f64;
        let p = expr.each_ref().map(|e| e.eval(t));
        for k in 0..3 {
            if !p[k].is_finite() || p[k].abs() >= 1e6 {
                return Err("Invalid value on this interval.".into());
            }
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
        pts.push(p);
    }
    let mid = std::array::from_fn::<_, 3, _>(|k| (min[k] + max[k]) / 2.);
    let norm = |p: [f64; 3]| {
        ((p[0] - mid[0]).powi(2) + (p[1] - mid[1]).powi(2) + (p[2] - mid[2]).powi(2)).sqrt()
    };
    let radius = pts.iter().copied().map(norm).fold(0., f64::max);
    if radius < 1e-8 {
        return Err("The curve must move.".into());
    }
    let dense: Vec<Vec3> = pts
        .into_iter()
        .map(|p| {
            Vec3::from_array(std::array::from_fn(|k| {
                ((p[k] - mid[k]) * RADIUS / radius) as f32
            }))
        })
        .collect();
    let open = dense[0].distance(dense[ARC_STEPS]) > 0.001;
    let mut lengths = Vec::with_capacity(ARC_STEPS + 1);
    lengths.push(0.);
    for pair in dense.windows(2) {
        lengths.push(lengths.last().unwrap() + pair[0].distance(pair[1]));
    }
    let length = *lengths.last().unwrap();
    if length <= 1e-6 {
        return Err("The curve must move.".into());
    }
    let mut index = 0;
    let mut arc = Vec::with_capacity(ARC_STEPS + 1);
    for i in 0..=ARC_STEPS {
        let d = length * i as f32 / ARC_STEPS as f32;
        while index + 1 < ARC_STEPS && lengths[index + 1] < d {
            index += 1
        }
        let span = lengths[index + 1] - lengths[index];
        let f = if span > 0. {
            ((d - lengths[index]) / span).clamp(0., 1.)
        } else {
            0.
        };
        arc.push(dense[index].lerp(dense[index + 1], f));
    }
    arc[0] = dense[0];
    arc[ARC_STEPS] = if open { dense[ARC_STEPS] } else { dense[0] };
    let points = dense.into_iter().step_by(ARC_STEPS / STEPS).collect();
    // Match the canonical tree, not an arbitrary custom curve named Christmas tree.
    let xy_upright = formula.name == "Christmas tree"
        && BUILTIN_JSON.iter().any(|json| {
            serde_json::from_str::<Formula>(json).is_ok_and(|builtin| &builtin == formula)
        });
    Ok(Curve {
        points,
        arc,
        open,
        xy_upright,
        recurrence_steps: None,
    })
}
include!(concat!(env!("OUT_DIR"), "/builtins.rs"));
pub fn builtin_formulas() -> Result<Vec<Formula>, String> {
    BUILTIN_JSON
        .iter()
        .map(|s| serde_json::from_str::<Formula>(s).map_err(|e| e.to_string()))
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_simultaneous_map_and_bounded_recurrence() {
        let map = builtin_formulas()
            .unwrap()
            .into_iter()
            .find(|f| f.recurrence.is_some())
            .unwrap();
        let r = map.recurrence.as_ref().unwrap();
        let p = r.parameters().unwrap();
        let raw = map_points(&p);
        assert_eq!(raw[0], [0.11, 0.13, 0.]);
        for (i, (x, y)) in [
            (0.6405390374627725, -0.0006036731684382785),
            (0.8958275527884566, -0.02997253619786729),
            (0.9976074874158826, -0.08280918538346393),
        ]
        .into_iter()
        .enumerate()
        {
            assert!((raw[i + 1][0] - x).abs() < 1e-13 && (raw[i + 1][1] - y).abs() < 1e-13);
        }
        assert_eq!(raw.len(), 385);
        assert_eq!(raw, map_points(&p));
        assert!(raw
            .iter()
            .skip(1)
            .all(|p| p[0].abs() <= 1. && p[1].abs() <= 1. && p[2] == 0.));
        let c = compile(&map).unwrap();
        assert_eq!(c.recurrence_steps, Some(384));
        assert!(c.open);
        for n in 0..=384 {
            let phase = n as f64 * 720. / 384.;
            assert!(c.track(phase).distance(c.points[n]) < 1e-5);
            assert!(c.track(1440. - phase).distance(c.points[n]) < 1e-5);
        }
        let midpoint = 360.5 * 720. / 384.;
        assert!(
            c.track(midpoint)
                .distance(c.points[360].lerp(c.points[361], 0.5))
                < 1e-5
        );
        assert!(c.points.iter().all(|v| v.z == 0.));
        for bad in ["NaN", "inf", "101", "2+3", ""] {
            let mut r = r.clone();
            r.a = bad.into();
            assert!(r.parameters().is_err());
        }
        let mut bad = r.clone();
        bad.iterations = "2049".into();
        assert!(bad.parameters().is_err());
        let serialized = serde_json::to_value(&map).unwrap();
        assert!(serialized.get("x").is_none());
        assert_eq!(serde_json::from_value::<Formula>(serialized).unwrap(), map);
        let mut ambiguous = map.clone();
        ambiguous.x = "0".into();
        assert!(compile(&ambiguous).is_err());
    }
    #[test]
    fn builtins_compile() {
        let all = builtin_formulas().unwrap();
        assert_eq!(all.len(), 8);
        assert_eq!(all[0].name, "Trefoil");
        assert!(all.iter().any(|f| f.name == "Christmas tree"));
        for f in all {
            assert_eq!(
                compile(&f).unwrap().points.len(),
                f.recurrence
                    .as_ref()
                    .map(|m| m.parameters().unwrap().iterations + 1)
                    .unwrap_or(721)
            )
        }
    }
    #[test]
    fn only_canonical_tree_requests_upright_xy() {
        for f in builtin_formulas().unwrap() {
            assert_eq!(compile(&f).unwrap().xy_upright, f.name == "Christmas tree");
        }
        let mut f = builtin_formulas().unwrap().remove(0);
        f.name = "Christmas tree".into();
        assert!(!compile(&f).unwrap().xy_upright);
    }
    #[test]
    fn grammar_precedence_and_safety() {
        assert_eq!(expression("-2^2", true).unwrap().eval(0.), -4.);
        assert_eq!(expression("2^3^2", true).unwrap().eval(0.), 512.);
        assert!((expression("sin(π/2) + abs(−2)", true).unwrap().eval(0.) - 3.).abs() < 1e-9);
        for bad in [
            "eval(2)",
            "window",
            "x=1",
            "sin(t);foo",
            "2t",
            "1e5",
            "'hello'",
        ] {
            assert!(expression(bad, true).is_err(), "{bad}")
        }
        assert!(expression("t", false).is_err());
    }
    #[test]
    fn invalid_formula_does_not_compile() {
        let mut f = builtin_formulas().unwrap().remove(0);
        f.x = "1/0".into();
        assert!(compile(&f).is_err());
        f.x = "0".into();
        f.y = "0".into();
        f.z = "0".into();
        assert!(compile(&f).is_err());
    }
    #[test]
    fn dense_curve_has_continuous_tangent_across_knots_and_seams() {
        for formula in builtin_formulas().unwrap() {
            let c = compile(&formula).unwrap();
            if c.recurrence_steps.is_some() {
                continue;
            }
            assert_eq!(c.arc.len(), ARC_STEPS + 1);
            let eps = 0.001;
            // Relative angular change at exact dense atlas knots and wrap/reflection seams.
            for q in (0..=1440 * 8).step_by(17).map(|i| i as f32 / 8.) {
                let left = c.base_point(q) - c.base_point(q - eps);
                let right = c.base_point(q + eps) - c.base_point(q);
                assert!(left.is_finite() && right.is_finite());
                if !c.open || (q.rem_euclid(720.) > 0.05 && q.rem_euclid(720.) < 719.95) {
                    assert!((left - right).length() < 0.002, "{} at {q}", formula.name);
                }
            }
            // Fine tessellation must greatly reduce maximum chord error around the Christmas star.
            if formula.name == "Christmas tree" {
                let error = |step: f32| {
                    (0..(1440. / step) as u32)
                        .map(|i| {
                            let a = i as f32 * step;
                            c.track(a + step * 0.5)
                                .distance((c.track(a) + c.track(a + step)) * 0.5)
                        })
                        .fold(0.0, f32::max)
                };
                assert!(error(10080. / 32768.) < error(10080. / 4096.) * 0.25);
            }
        }
    }
    #[test]
    fn arc_length_and_end_easing() {
        let f = Formula {
            name: "Open".into(),
            x: "t^2".into(),
            y: "0".into(),
            z: "0".into(),
            from: "0".into(),
            to: "3".into(),
            recurrence: None,
        };
        let c = compile(&f).unwrap();
        assert!(c.open);
        assert!(
            (c.base_point(100.).distance(c.base_point(101.))
                - c.base_point(400.).distance(c.base_point(401.)))
            .abs()
                < 0.0001
        );
        assert!(
            c.base_point(0.).distance(c.base_point(1.))
                < c.base_point(100.).distance(c.base_point(101.))
        );
        assert!(c.base_point(720. - 2.).distance(c.base_point(720. + 2.)) < 1e-5);
    }
}
