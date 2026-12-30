use crate::holiday::{native_local_time, LocalTime};
use std::time::{Duration, Instant};

pub const LENGTH: f32 = 18.;
pub const PREFERENCE: &str = "Sin-Cos Map / station clock";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Run {
    Hour,
    Preview,
}

// Allocated only for an armed, flat station view or explicit preview.
#[derive(Default)]
pub struct TrainClock {
    sample: Option<LocalTime>,
    pub bounds: Option<(f32, f32, f32)>,
    pub artwork: crate::train_art::Artwork,
    next_sample: Option<Instant>,
    observed: Option<(LocalTime, f64)>,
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
        self.next_sample = Some(now + Duration::from_millis(
            next.map_or(1000, |time| time.ms_to_next_second()),
        ));
        changed
    }

    pub fn sample_capture(&mut self, local: LocalTime, age: Option<f32>) {
        self.capture = true;
        self.sample = Some(local);
        self.capture_age = age;
    }

    pub fn preview(&mut self) {
        self.run = Some((Run::Preview, 0.));
        self.last_frame = None;
        self.observed = None;
    }

    pub fn preview_active(&self) -> bool {
        self.run.is_some_and(|(run, _)| run == Run::Preview)
    }

    pub fn cancel_preview(&mut self) {
        if self.preview_active() {
            self.run = None;
            self.observed = None;
        }
    }

    // Only a continuously observed adjacent civil hour can start the event.
    // A restart, suspend, forward/backward clock change or DST jump does not.
    // Pausing suppresses a new event; an already running animation freezes.
    // Returns true when the real one-shot is consumed.
    pub fn tick(&mut self, now: f64, armed: bool, paused: bool) -> bool {
        if self.capture_age.is_some() {
            return false;
        }
        let previous = self.last_frame.replace((now, paused));
        let dt = previous
            .filter(|(_, was_paused)| !was_paused && !paused)
            .map_or(0., |(at, _)| (now - at).clamp(0., 0.25) as f32);
        let boundary = if let Some(local) = self.sample {
            if self.observed.is_none_or(|(last, _)| last != local) {
                let prior = self.observed.replace((local, now));
                prior.is_some_and(|(old, at)| {
                    (0. ..=3.5).contains(&(now - at))
                        && old.second_of_hour() >= 3597
                        && local.second_of_hour() <= 2
                        && old.hour_key() != local.hour_key()
                        && old.advance(3.).hour_key() == local.hour_key()
                })
            } else {
                false
            }
        } else {
            self.observed = None;
            false
        };
        if let Some((run, age)) = self.run {
            if run == Run::Hour && !armed {
                self.run = None;
            } else if age + dt >= LENGTH {
                self.run = None;
                return run == Run::Hour;
            } else {
                self.run = Some((run, age + dt));
            }
        } else if armed && !paused && boundary {
            self.run = Some((Run::Hour, 0.));
        }
        false
    }

    pub fn presented(&self, armed: bool) -> Option<((u8,u8,u8), Option<f32>)> {
        let local = self.sample?;
        if let Some(age) = self.capture_age {
            return (age < LENGTH).then_some((local.digits(), (age >= 0.).then_some(age)));
        }
        if let Some((_, age)) = self.run {
            return Some((local.digits(), Some(age)));
        }
        armed.then_some((local.digits(), None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn local(value: &str) -> LocalTime { LocalTime::parse(value).unwrap() }
    fn observe(c: &mut TrainClock, value: &str, now: f64, armed: bool, paused: bool) -> bool {
        c.sample_capture(local(value), None);
        c.tick(now, armed, paused)
    }
    #[test]
    fn one_shot_waits_for_observed_hour_and_completes_once() {
        let mut c = TrainClock::default();
        assert!(!observe(&mut c, "2026-12-30T15:00:00", 0., true, false));
        assert_eq!(c.presented(true).unwrap().1, None);
        assert!(!observe(&mut c, "2026-12-30T15:59:59", 3599., true, false));
        assert!(!observe(&mut c, "2026-12-30T16:00:00", 3600., true, false));
        assert_eq!(c.presented(true).unwrap().1, Some(0.));
        for n in 1..72 {
            assert!(!c.tick(3600. + f64::from(n) * 0.25, true, false));
        }
        assert!(c.tick(3618., true, false));
        assert!(c.presented(false).is_none());
        assert!(!c.tick(3619., false, false));
        assert!(!observe(&mut c, "2026-12-30T16:59:59", 7199., true, false));
        assert!(!observe(&mut c, "2026-12-30T17:00:00", 7200., true, false));
        assert_eq!(c.presented(true).unwrap().1, Some(0.));
    }
    #[test]
    fn clock_jumps_suspend_and_pause_do_not_fire() {
        for (old, next, dt, paused) in [
            ("2026-03-29T01:59:59", "2026-03-29T03:00:00", 1., false),
            ("2026-10-25T02:59:59", "2026-10-25T02:00:00", 1., false),
            ("2026-12-30T15:59:59", "2026-12-30T16:00:00", 60., false),
            ("2026-12-30T15:59:59", "2026-12-30T16:00:00", 1., true),
        ] {
            let mut c = TrainClock::default();
            observe(&mut c, old, 0., true, false);
            observe(&mut c, next, dt, true, paused);
            assert_eq!(c.presented(true).unwrap().1, None);
        }
        let mut c = TrainClock::default();
        observe(&mut c, "2026-12-31T23:59:59", 0., true, false);
        observe(&mut c, "2027-01-01T00:00:00", 1., true, false);
        assert_eq!(c.presented(true).unwrap().1, Some(0.));
        c.tick(1.25, true, false);
        c.tick(5., true, true);
        c.tick(10., true, false);
        assert_eq!(c.presented(true).unwrap().1, Some(0.25));
    }
    #[test]
    fn preview_does_not_consume_preference_and_capture_is_bounded() {
        let mut c = TrainClock::default();
        observe(&mut c, "2026-12-30T10:20:30", 0., false, false);
        c.preview();
        assert!(c.preview_active());
        for n in 0..=73 {
            assert!(!c.tick(f64::from(n) * 0.25, true, false));
        }
        assert!(!c.preview_active() && c.presented(true).unwrap().1.is_none());
        c.preview();
        c.cancel_preview();
        assert!(c.presented(false).is_none());
        c.sample_capture(local("2026-12-30T10:20:30"), Some(17.5));
        assert_eq!(c.presented(false).unwrap().1, Some(17.5));
        c.sample_capture(local("2026-12-30T10:20:30"), Some(LENGTH));
        assert!(c.presented(true).is_none());
    }
}
