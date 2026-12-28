//! Opt-in presentation comparison. No changes to camera time or normal pacing.
const WINDOW_SECONDS: f64 = 3.;
#[derive(Default)]
struct Sample {
    first: Option<f64>,
    last: Option<f64>,
    intervals: u64,
    gpu_ms: f64,
    gpu_count: u32,
}
impl Sample {
    fn present(&mut self, now: f64, gpu_scene_ms: Option<f64>) {
        if let Some(last) = self.last {
            if now > last {
                self.intervals += 1;
            }
        } else {
            self.first = Some(now);
        }
        self.last = Some(now);
        if let Some(ms) = gpu_scene_ms.filter(|ms| ms.is_finite() && *ms > 0.) {
            self.gpu_ms += ms;
            self.gpu_count += 1;
        }
    }
    fn span(&self) -> f64 {
        self.last.unwrap_or(0.) - self.first.unwrap_or(0.)
    }
    fn fps(&self) -> Option<f64> {
        let span = self.span();
        (self.intervals >= 2 && span >= 1.).then_some(self.intervals as f64 / span)
    }
}
#[derive(Default)]
pub struct Benchmark {
    pub available: bool,
    pub requested: bool,
    active: bool,
    normal: Sample,
    normal_latest: Option<f64>,
    capacity: Sample,
    mode: Option<&'static str>,
    pub result: String,
}
impl Benchmark {
    pub fn active(&self) -> bool {
        self.active
    }
    pub fn start(&mut self, mode: Option<&'static str>) {
        if !self.available || !self.requested || self.active {
            return;
        }
        if mode.is_none() {
            self.requested = false;
            self.result = "Capped/unavailable: surface supports no non-FIFO mode.".into();
            eprintln!("{}", self.result);
            return;
        }
        self.normal_latest = self.normal.fps().or(self.normal_latest);
        self.capacity = Sample::default();
        self.mode = mode;
        self.active = true;
        self.result = "Max FPS active. Collecting a 3 s presentation sample…".into();
        eprintln!("{} ({})", self.result, mode.unwrap());
    }
    pub fn stop(&mut self, reason: &str) {
        if self.active || self.requested {
            self.result = format!("{} · Stopped: {reason}.", self.result);
            eprintln!("Max FPS stopped: {reason}");
        }
        self.requested = false;
        self.active = false;
        self.normal = Sample::default();
        self.normal_latest = None;
    }
    pub fn reset_comparison(&mut self) {
        self.normal = Sample::default();
        self.normal_latest = None;
        // Keep live FPS through moving/zooming scenes; invalidate only the
        // earlier normal comparison when its workload is no longer comparable.
    }
    /// Observes successful presentations only; never changes the render schedule.
    /// Baseline is sampled only while Settings is open. No idle benchmark work.
    pub fn present(&mut self, now: f64, settings_open: bool, gpu_scene_ms: Option<f64>) {
        if !self.active {
            if settings_open && self.available {
                self.normal.present(now, None);
                if self.normal.span() >= WINDOW_SECONDS {
                    self.normal_latest = self.normal.fps();
                    self.normal = Sample::default();
                }
            } else {
                self.normal = Sample::default();
                self.normal_latest = None;
            }
            return;
        }
        self.capacity.present(now, gpu_scene_ms);
        if self.capacity.span() < WINDOW_SECONDS {
            return;
        }
        if let Some(fps) = self.capacity.fps() {
            let gpu = if self.capacity.gpu_count == 0 {
                "GPU scene time N/A".to_owned()
            } else {
                format!(
                    "GPU scene {:.2} ms",
                    self.capacity.gpu_ms / f64::from(self.capacity.gpu_count)
                )
            };
            let comparison = match self.normal_latest {
                Some(normal) if fps > normal * 1.05 => format!(
                    "Normal sample {normal:.1} submitted FPS / {:.2} ms; {:.1}× observed throughput.",
                    1000. / normal,
                    fps / normal
                ),
                Some(normal) => format!(
                    "Normal sample {normal:.1} submitted FPS; no reliable headroom (possibly capped)."
                ),
                None => "No comparable normal sample; headroom inconclusive.".into(),
            };
            self.result = format!(
                "Max FPS ({}) {fps:.1} submitted FPS / {:.2} ms; {gpu}. {comparison} Not displayed FPS or GPU utilization.",
                self.mode.unwrap_or("FIFO"),
                1000. / fps,
            );
            eprintln!("{}", self.result);
        }
        self.capacity = Sample::default();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn max_fps_is_opt_in_continuous_and_reports_measured_ratio() {
        let mut b = Benchmark {
            available: true,
            ..Default::default()
        };
        b.start(Some("Immediate"));
        assert!(!b.active());
        for i in 0..150 {
            b.present(f64::from(i) / 30., true, None);
        }
        b.requested = true;
        b.start(Some("Immediate"));
        for i in 0..3600 {
            b.present(5. + f64::from(i) / 120., true, Some(2.));
        }
        assert!(b.active() && b.requested, "must not stop automatically");
        assert!(b.result.contains("4.0×"));
        assert!(b.result.contains("Not displayed FPS or GPU utilization"));
        b.stop("unchecked");
        assert!(!b.active() && !b.requested);
    }
    #[test]
    fn unsupported_mode_and_missing_baseline_are_inconclusive() {
        let mut b = Benchmark {
            available: true,
            requested: true,
            ..Default::default()
        };
        b.start(None);
        assert!(!b.active() && b.result.contains("Capped/unavailable"));
        b.requested = true;
        b.start(Some("Mailbox"));
        for i in 0..400 {
            b.present(f64::from(i) / 60., true, Some(2.));
        }
        assert!(b.result.contains("headroom inconclusive"));
        b.stop("focus lost");
        assert!(!b.active() && !b.requested);
    }
}
