//! Opt-in, bounded presentation comparison for a fixed scene snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Normal,
    Capacity,
}
const NORMAL_SECONDS: f64 = 5.;
const CAPACITY_SECONDS: f64 = 15.;
const WARMUP_SECONDS: f64 = 1.;
#[derive(Default)]
struct Sample {
    first: Option<f64>,
    last: Option<f64>,
    intervals: u64,
    gpu_ms: f64,
    gpu_count: u32,
}
impl Sample {
    fn present(&mut self, now: f64) {
        if let Some(last) = self.last {
            if now > last {
                self.intervals += 1;
            }
        } else {
            self.first = Some(now);
        }
        self.last = Some(now);
    }
    fn fps(&self) -> Option<f64> {
        let span = self.last? - self.first?;
        (self.intervals >= 2 && span >= 1.).then_some(self.intervals as f64 / span)
    }
    fn describe(&self) -> String {
        match self.fps() {
            Some(fps) => {
                let gpu = if self.gpu_count == 0 {
                    "GPU scene time N/A".to_owned()
                } else {
                    format!("GPU scene {:.2} ms", self.gpu_ms / f64::from(self.gpu_count))
                };
                format!("{fps:.1} FPS / {:.2} ms, {gpu}", 1000. / fps)
            }
            None => "insufficient samples".into(),
        }
    }
}
#[derive(Default)]
pub struct Benchmark {
    pub available: bool,
    pub requested: bool,
    stage: Option<Stage>,
    started: f64,
    stage_started: f64,
    normal: Sample,
    capacity: Sample,
    mode: Option<&'static str>,
    pub result: String,
}
impl Benchmark {
    pub fn stage(&self) -> Option<Stage> {
        self.stage
    }
    pub fn active(&self) -> bool {
        self.stage.is_some()
    }
    pub fn snapshot_time(&self) -> Option<f32> {
        self.active().then_some(self.started as f32)
    }
    pub fn start(&mut self, now: f64, mode: Option<&'static str>) {
        if !self.available || !self.requested || self.active() {
            return;
        }
        self.normal = Sample::default();
        self.capacity = Sample::default();
        self.mode = mode;
        self.started = now;
        self.stage_started = now;
        self.stage = Some(Stage::Normal);
        self.result.clear();
    }
    pub fn stop(&mut self, reason: &str) {
        if self.active() || self.requested {
            self.result = format!("Benchmark stopped: {reason}. No comparable result.");
        }
        self.requested = false;
        self.stage = None;
    }
    pub fn tick(&mut self, now: f64) {
        if !self.requested {
            self.stop("unchecked");
            return;
        }
        match self.stage {
            Some(Stage::Normal) if now - self.stage_started >= NORMAL_SECONDS => {
                if self.mode.is_none() {
                    self.result = format!(
                        "Normal: {}. Capped/inconclusive: no non-FIFO mode supported.",
                        self.normal.describe()
                    );
                    self.stage = None;
                    self.requested = false;
                } else {
                    self.stage = Some(Stage::Capacity);
                    self.stage_started = now;
                }
            }
            Some(Stage::Capacity)
                if now - self.stage_started >= CAPACITY_SECONDS
                    || now - self.started >= NORMAL_SECONDS + CAPACITY_SECONDS =>
            {
                let headroom = match (self.normal.fps(), self.capacity.fps()) {
                    (Some(normal), Some(capacity)) if capacity > normal * 1.05 => format!(
                        "{:.1}× measured throughput; not GPU utilization.",
                        capacity / normal
                    ),
                    _ => "Capped/inconclusive throughput; no reliable headroom.".to_owned(),
                };
                self.result = format!(
                    "Normal: {}. Capacity attempt ({}): {}. {}",
                    self.normal.describe(),
                    self.mode.unwrap_or("FIFO"),
                    self.capacity.describe(),
                    headroom,
                );
                self.stage = None;
                self.requested = false;
            }
            _ => {}
        }
    }
    pub fn present(&mut self, now: f64, gpu_scene_ms: Option<f64>) {
        if now - self.stage_started < WARMUP_SECONDS {
            return;
        }
        let sample = match self.stage {
            Some(Stage::Normal) => &mut self.normal,
            Some(Stage::Capacity) => &mut self.capacity,
            None => return,
        };
        sample.present(now);
        if let Some(ms) = gpu_scene_ms.filter(|ms| ms.is_finite() && *ms > 0.) {
            sample.gpu_ms += ms;
            sample.gpu_count += 1;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn benchmark_is_opt_in_bounded_and_reports_measured_ratio() {
        let mut b = Benchmark {
            available: true,
            ..Default::default()
        };
        b.start(0., Some("Immediate"));
        assert!(!b.active());
        b.requested = true;
        b.start(0., Some("Immediate"));
        for i in 0..150 {
            b.present(f64::from(i) / 30., Some(2.));
        }
        b.tick(5.);
        assert_eq!(b.stage(), Some(Stage::Capacity));
        for i in 0..1800 {
            b.present(5. + f64::from(i) / 120., Some(2.));
        }
        b.tick(20.);
        assert!(!b.active() && !b.requested);
        assert!(b.result.contains("4.0×"));
        assert!(b.result.contains("not GPU utilization"));
    }
    #[test]
    fn unsupported_mode_and_abort_do_not_report_capacity() {
        let mut b = Benchmark {
            available: true,
            requested: true,
            ..Default::default()
        };
        b.start(0., None);
        b.tick(5.);
        assert!(!b.active() && b.result.contains("Capped/inconclusive"));
        b.requested = true;
        b.start(10., Some("Mailbox"));
        b.stop("focus lost");
        assert!(!b.active() && !b.requested);
        assert!(b.result.contains("No comparable result"));
    }
}
