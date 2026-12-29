use glam::Vec3;
pub const COUNT: usize = 48_000;
pub const WARMUP: usize = 1_200;
pub const RATE: f64 = 36_000.;
pub const LOOP_STEPS: u64 = 288_000;
pub const PREVIEW_COUNT: usize = 384;
pub const SCALE: f32 = 2.45;

fn step(x: f64, y: f64, a: f64, b: f64) -> (f64, f64) {
    ((x * x - y * y + a).sin(), (2. * x * y + b).cos())
}
pub fn parameters(index: u64) -> (f64, f64) {
    let t = (index % LOOP_STEPS) as f64 * std::f64::consts::TAU / LOOP_STEPS as f64;
    (5.86 + 0.028 * t.cos(), 3.83 + 0.03 * t.sin())
}
fn vertex(x: f64, y: f64, old: f64) -> [f32; 4] {
    [x as f32 * SCALE, y as f32 * SCALE, old as f32 * SCALE, 1.]
}
fn vector(v: [f32; 4]) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}
#[derive(Clone, Debug)]
pub struct Preview {
    pub samples: Vec<Vec3>,
    pub head: Vec3,
    pub generation: u64,
}
impl Default for Preview {
    fn default() -> Self {
        Self {
            samples: Vec::new(),
            head: Vec3::ZERO,
            generation: 0,
        }
    }
}
pub fn initial_preview() -> Vec<Vec3> {
    let (mut x, mut y) = (0.127, 0.218);
    let mut result = Vec::with_capacity(2049);
    for i in 0..(WARMUP + 2049) {
        let old = x;
        (x, y) = step(x, y, 5.888, 3.83);
        if i >= WARMUP {
            result.push(vector(vertex(x, y, old)));
        }
    }
    result
}
pub struct History {
    pub points: Vec<[f32; 4]>,
    pub cursor: usize,
    pub serial: u64,
    pub center: Vec3,
    x: f64,
    y: f64,
    last_time: f32,
    fractional: f64,
    preview_serial: u64,
}
impl History {
    pub fn new(elapsed: f32) -> Self {
        let (mut x, mut y) = (0.127, 0.218);
        let mut points = Vec::with_capacity(COUNT);
        let mut center = Vec3::ZERO;
        for i in 0..(COUNT + WARMUP) {
            let old = x;
            (x, y) = step(x, y, 5.888, 3.83);
            if i >= WARMUP {
                let p = vertex(x, y, old);
                points.push(p);
                center += vector(p);
            }
        }
        Self {
            points,
            cursor: 0,
            serial: 0,
            center: center / COUNT as f32,
            x,
            y,
            last_time: elapsed,
            fractional: 0.,
            preview_serial: u64::MAX,
        }
    }
    pub fn head(&self) -> Vec3 {
        vector(self.points[(self.cursor + COUNT - 1) % COUNT])
    }
    /// Exact time-integrated sample budget, independent of present rate, bounded
    /// after a scheduling stall. No regenerated full buffer or synthetic chords.
    pub fn advance(&mut self, elapsed: f32, speed: f32) -> (usize, usize, f32) {
        let dt = (elapsed - self.last_time).clamp(0., 0.2);
        self.last_time = elapsed;
        let desired = f64::from(dt) * RATE * f64::from(speed / 0.6) + self.fractional;
        let n = desired.floor() as usize;
        self.fractional = desired - n as f64;
        let n = n.min(24_000);
        let start = self.cursor;
        let mut sum = Vec3::ZERO;
        for _ in 0..n {
            let (a, b) = parameters(self.serial);
            let old = self.x;
            (self.x, self.y) = step(self.x, self.y, a, b);
            let p = vertex(self.x, self.y, old);
            self.points[self.cursor] = p;
            sum += vector(p);
            self.cursor = (self.cursor + 1) % COUNT;
            self.serial = self.serial.wrapping_add(1);
        }
        if n > 0 {
            self.center = self.center.lerp(sum / n as f32, 1. - (-dt / 0.6).exp());
        }
        (start, n, dt)
    }
    pub fn refresh_preview(&mut self, preview: &mut Preview) {
        preview.head = self.head();
        if self.preview_serial == u64::MAX
            || self.serial.saturating_sub(self.preview_serial) >= 9_000
        {
            self.preview_serial = self.serial;
            preview.generation = preview.generation.wrapping_add(1);
            preview.samples.clear();
            preview.samples.extend(
                (0..PREVIEW_COUNT).map(|i| {
                    vector(self.points[(self.cursor + i * COUNT / PREVIEW_COUNT) % COUNT])
                }),
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_update_delay_and_period() {
        let mut h = History::new(0.);
        let (x, y) = (h.x, h.y);
        let (a, b) = parameters(0);
        let v = vertex((x * x - y * y + a).sin(), (2. * x * y + b).cos(), x);
        let (_, n, _) = h.advance(1.1 / RATE as f32, 0.6);
        assert_eq!(n, 1);
        assert_eq!(h.points[0], v);
        assert_eq!(h.head(), vector(v));
        assert_eq!(parameters(0), parameters(LOOP_STEPS));
        assert!((parameters(0).0 - 5.888).abs() < 1e-12);
    }
    #[test]
    fn rolling_buffer_bounded_and_pause_exact() {
        let mut h = History::new(2.);
        let cap = h.points.capacity();
        assert_eq!(h.advance(2., 0.6).1, 0);
        let before = h.head();
        assert_eq!(h.advance(2., 0.6).1, 0);
        assert_eq!(h.head(), before);
        for i in 1..=240 {
            h.advance(2. + i as f32 / 30., 0.6);
        }
        assert_eq!(h.points.len(), COUNT);
        assert_eq!(h.points.capacity(), cap);
        assert!(h.serial.abs_diff(288_000) <= 1);
        assert!(h
            .points
            .iter()
            .all(|p| p[..3].iter().all(|v| v.is_finite() && v.abs() <= SCALE)));
        let mut p = Preview::default();
        h.refresh_preview(&mut p);
        assert_eq!(p.samples.len(), PREVIEW_COUNT);
        assert_eq!(p.head, h.head());
        let generation = p.generation;
        h.refresh_preview(&mut p);
        assert_eq!(p.generation, generation);
    }
}
