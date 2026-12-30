use crate::holiday::{native_local_time, LocalTime};
use std::time::{Duration, Instant};

pub const LENGTH: f32 = 42.;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Run {
    Trip,
    Preview,
}

// Allocated only for an explicitly enabled, flat station view or preview.
#[derive(Default)]
pub struct TrainClock {
    sample: Option<LocalTime>,
    pub bounds: Option<(f32, f32, f32)>,
    pub artwork: crate::train_art::Artwork,
    next_sample: Option<Instant>,
    run: Option<(Run, f32)>,
    last_frame: Option<(f64, bool)>,
    pub capture: bool,
    capture_age: Option<f32>,
}

impl TrainClock {
    pub fn sample_live(&mut self, now: Instant) -> bool {
        if self.next_sample.is_some_and(|deadline| now < deadline) {
            return false;
        }
        let next = native_local_time();
        let changed = self.sample != next;
        self.sample = next;
        self.next_sample =
            Some(now + Duration::from_millis(next.map_or(1000, |time| time.ms_to_next_second())));
        changed
    }

    pub fn sample_capture(&mut self, local: LocalTime, age: Option<f32>) {
        self.capture = true;
        self.sample = Some(local);
        self.capture_age = age;
    }

    pub fn start(&mut self) {
        self.run = Some((Run::Trip, 0.));
        self.last_frame = None;
    }

    pub fn preview(&mut self) {
        if self.run.is_some_and(|(run, _)| run == Run::Trip) {
            return;
        }
        self.run = Some((Run::Preview, 0.));
        self.last_frame = None;
    }

    pub fn preview_active(&self) -> bool {
        self.run.is_some_and(|(run, _)| run == Run::Preview)
    }

    pub fn cancel_preview(&mut self) {
        if self.preview_active() {
            self.run = None;
        }
    }

    // One finite timeline driven by explicit input, never a civil-hour
    // boundary. Freeze motion across pause and skip a catch-up burst on
    // long delays/suspend. Returns true only on a real trip's completion.
    pub fn tick(&mut self, now: f64, paused: bool) -> bool {
        if self.capture_age.is_some() {
            return false;
        }
        let previous = self.last_frame.replace((now, paused));
        let dt = previous
            .filter(|(_, was_paused)| !was_paused && !paused)
            .map_or(0., |(at, _)| (now - at).clamp(0., 0.25) as f32);
        if let Some((run, age)) = self.run {
            if age + dt >= LENGTH {
                self.run = None;
                return run == Run::Trip;
            }
            self.run = Some((run, age + dt));
        }
        false
    }

    pub fn presented(&self) -> Option<((u8, u8, u8), Option<f32>)> {
        let local = self.sample?;
        if let Some(age) = self.capture_age {
            return (age < LENGTH).then_some((local.digits(), (age >= 0.).then_some(age)));
        }
        self.run.map(|(_, age)| (local.digits(), Some(age)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn local(value: &str) -> LocalTime {
        LocalTime::parse(value).unwrap()
    }
    #[test]
    fn one_shot_starts_on_input_completes_once_and_can_rearm() {
        let mut c = TrainClock::default();
        c.sample_capture(local("2026-12-30T15:23:00"), None);
        assert!(c.presented().is_none());
        c.start();
        assert_eq!(c.presented().unwrap().1, Some(0.));
        c.preview();
        assert!(!c.preview_active());
        assert!(!c.tick(0., false));
        for n in 1..168 {
            assert!(!c.tick(f64::from(n) * 0.25, false));
        }
        assert!(c.tick(42., false));
        assert!(c.presented().is_none());
        assert!(!c.tick(43., false));
        c.start();
        assert_eq!(c.presented().unwrap().1, Some(0.));
    }
    #[test]
    fn clock_changes_and_pause_never_retrigger_scene() {
        let mut c = TrainClock::default();
        c.sample_capture(local("2026-12-31T23:59:59"), None);
        c.start();
        c.tick(0., false);
        c.tick(0.25, false);
        c.sample_capture(local("2027-01-01T00:00:00"), None);
        c.tick(1.0, true);
        c.tick(100., false);
        assert_eq!(c.presented().unwrap(), ((0, 0, 0), Some(0.25)));
        c.tick(100.25, false);
        assert_eq!(c.presented().unwrap().1, Some(0.5));
        c.sample_capture(local("2026-12-31T23:59:59"), None);
        c.tick(100.5, false);
        assert_eq!(c.presented().unwrap().1, Some(0.75));
    }
    #[test]
    fn preview_does_not_consume_real_trip_and_capture_is_bounded() {
        let mut c = TrainClock::default();
        c.sample_capture(local("2026-12-30T10:20:30"), None);
        c.preview();
        assert!(c.preview_active());
        for n in 0..=169 {
            assert!(!c.tick(f64::from(n) * 0.25, false));
        }
        assert!(!c.preview_active() && c.presented().is_none());
        c.preview();
        c.cancel_preview();
        assert!(c.presented().is_none());
        c.sample_capture(local("2026-12-30T10:20:30"), Some(41.5));
        assert_eq!(c.presented().unwrap().1, Some(41.5));
        c.sample_capture(local("2026-12-30T10:20:30"), Some(LENGTH));
        assert!(c.presented().is_none());
    }
}
