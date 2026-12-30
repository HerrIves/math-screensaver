use std::time::{Duration, Instant};

/// A local civil time. The OS is the authority for timezone transitions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LocalTime {
    year: u16,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
    millisecond: u16,
}
impl LocalTime {
    pub fn parse(text: &str) -> Option<Self> {
        let (date, time) = text.split_once('T')?;
        let mut date = date.split('-');
        let mut time = time.split(':');
        let value = Self {
            year: date.next()?.parse().ok()?,
            month: date.next()?.parse().ok()?,
            day: date.next()?.parse().ok()?,
            hour: time.next()?.parse().ok()?,
            minute: time.next()?.parse().ok()?,
            second: time.next()?.parse().ok()?,
            millisecond: 0,
        };
        (date.next().is_none()
            && time.next().is_none()
            && (1..=9999).contains(&value.year)
            && (1..=12).contains(&value.month)
            && (1..=value.days_in_month()).contains(&value.day)
            && value.hour < 24
            && value.minute < 60
            && value.second < 60)
            .then_some(value)
    }

    fn days_in_month(self) -> u8 {
        match self.month {
            4 | 6 | 9 | 11 => 30,
            2 if self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0) => 29,
            2 => 28,
            _ => 31,
        }
    }

    /// Virtual time for captures only; live time is refreshed from the OS.
    pub fn advance(self, seconds: f64) -> Self {
        let mut out = self;
        let mut millis = ((self.hour as u64 * 3600 + self.minute as u64 * 60 + self.second as u64)
            * 1000
            + self.millisecond as u64)
            + (seconds.clamp(0., 86_400.) * 1000.).floor() as u64;
        if millis >= 86_400_000 {
            millis -= 86_400_000;
            if out.day < out.days_in_month() {
                out.day += 1;
            } else if out.month < 12 {
                out.day = 1;
                out.month += 1;
            } else {
                out.day = 1;
                out.month = 1;
                out.year = out.year.saturating_add(1);
            }
        }
        out.hour = (millis / 3_600_000) as u8;
        out.minute = (millis / 60_000 % 60) as u8;
        out.second = (millis / 1000 % 60) as u8;
        out.millisecond = (millis % 1000) as u16;
        out
    }

    pub(crate) fn hour_key(self) -> (u16, u8, u8, u8) {
        (self.year, self.month, self.day, self.hour)
    }
    pub(crate) fn second_of_hour(self) -> u16 {
        u16::from(self.minute) * 60 + u16::from(self.second)
    }
    pub(crate) fn ms_to_next_second(self) -> u64 {
        1000 - u64::from(self.millisecond)
    }

    fn event_age(self) -> Option<f32> {
        (self.month == 1 && self.day == 1).then_some(
            f32::from(self.hour) * 3600.
                + f32::from(self.minute) * 60.
                + f32::from(self.second)
                + f32::from(self.millisecond) / 1000.,
        )
    }

    pub(crate) fn digits(self) -> (u8, u8, u8) {
        (self.hour, self.minute, self.second)
    }
}

#[cfg(windows)]
pub(crate) fn native_local_time() -> Option<LocalTime> {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    // GetLocalTime fills the returned SYSTEMTIME with local civil time.
    let time = unsafe { GetLocalTime() };
    Some(LocalTime {
        year: time.wYear,
        month: time.wMonth as u8,
        day: time.wDay as u8,
        hour: time.wHour as u8,
        minute: time.wMinute as u8,
        second: time.wSecond as u8,
        millisecond: time.wMilliseconds,
    })
}

#[cfg(unix)]
pub(crate) fn native_local_time() -> Option<LocalTime> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    let timestamp = libc::time_t::try_from(now.as_secs()).ok()?;
    let mut civil = std::mem::MaybeUninit::<libc::tm>::uninit();
    // localtime_r writes into caller-owned storage, never the static C tm.
    let converted = unsafe { libc::localtime_r(&timestamp, civil.as_mut_ptr()) };
    if converted.is_null() {
        return None;
    }
    let time = unsafe { civil.assume_init() };
    Some(LocalTime {
        year: (time.tm_year + 1900).try_into().ok()?,
        month: (time.tm_mon + 1).try_into().ok()?,
        day: time.tm_mday.try_into().ok()?,
        hour: time.tm_hour.try_into().ok()?,
        minute: time.tm_min.try_into().ok()?,
        second: time.tm_sec.clamp(0, 59).try_into().ok()?,
        millisecond: now.subsec_millis() as u16,
    })
}

#[path = "holiday_trajectory.rs"]
mod trajectory;
use crate::gpu::Palette;

// No clock or celebration geometry exists outside the canonical Christmas
// tree. On the tree only the clock persists; the two holiday layers expire.
#[derive(Default)]
pub struct HolidayClock {
    sample: Option<(LocalTime, Instant)>,
    sample_deadline: Option<Instant>,
    local: Option<LocalTime>,
    preview_at: Option<f64>,
    capture_preview: bool,
    visual: Option<(bool, f32)>,
    clock_visible: bool,
    clock_motion: f32,
    digits: Option<(u8, u8, u8)>,
    artwork: Option<Box<trajectory::Artwork>>,
}
impl HolidayClock {
    // Clock samples the native civil clock only once per second while Tree
    // is visible. Non-tree scenes never sample or allocate seasonal state.
    pub fn update_live(&mut self, now: Instant, watch: bool, show_clock: bool) -> bool {
        let old = self.local.map(LocalTime::digits);
        let stage =
            |local: Option<LocalTime>| local.and_then(LocalTime::event_age).map(|age| age < 60.);
        let old_stage = stage(self.local);
        if !watch {
            self.sample = None;
            self.sample_deadline = None;
            self.local = None;
            return old.is_some();
        }
        if self.sample_deadline.is_none_or(|deadline| now >= deadline) {
            self.sample = native_local_time().map(|time| (time, now));
            self.sample_deadline = Some(
                now + Duration::from_millis(
                    self.sample
                        .map_or(1000, |(time, _)| 1000 - u64::from(time.millisecond)),
                ),
            );
        }
        self.local = self
            .sample
            .map(|(time, at)| time.advance(now.saturating_duration_since(at).as_secs_f64()));
        (show_clock && old != self.local.map(LocalTime::digits)) || old_stage != stage(self.local)
    }
    pub fn update_capture(&mut self, local: LocalTime, tree: bool, preview: bool) {
        self.capture_preview = preview;
        self.local = tree.then_some(local);
    }

    pub fn preview_active(&self, now: f64) -> bool {
        self.preview_at
            .is_some_and(|start| (0. ..62.).contains(&(now - start)))
    }

    pub fn toggle_preview(&mut self, now: f64) -> bool {
        if self.preview_active(now) {
            self.preview_at = None;
            false
        } else {
            self.preview_at = Some(now);
            self.artwork = None;
            true
        }
    }

    // Paused Tree needs the next clock digit, never ordinary non-tree redraws.
    pub fn paused_redraw_delay(&self) -> Option<Duration> {
        (self.clock_visible || self.preview_at.is_some()).then_some(Duration::from_secs(1))
    }
    pub fn update_presentation(
        &mut self,
        now: f64,
        tree: bool,
        automatic: bool,
        show_clock: bool,
        visible: bool,
        paused: bool,
    ) {
        if !tree {
            *self = Self::default();
            return;
        }
        let preview = self.preview_at.and_then(|start| {
            let elapsed = now - start;
            (0. ..62.).contains(&elapsed).then_some(elapsed as f32 - 2.)
        });
        if preview.is_none() {
            self.preview_at = None;
        }
        let event = preview.map(|age| (true, age)).or_else(|| {
            if automatic || self.capture_preview {
                self.local
                    .and_then(LocalTime::event_age)
                    .map(|age| (self.capture_preview, age))
            } else {
                None
            }
        });
        let phase = |age: f32| {
            if age < 0. {
                0
            } else if age < 60. {
                1
            } else {
                2
            }
        };
        self.visual = if visible {
            event.map(|(preview, age)| {
                if paused {
                    if let Some((was_preview, frozen)) = self.visual {
                        if was_preview == preview && phase(frozen) == phase(age) {
                            return (preview, frozen);
                        }
                    }
                }
                (preview, age)
            })
        } else {
            None
        };
        self.digits = preview
            .map(|age| {
                if age < 0. {
                    (23, 59, (60. + age).floor() as u8)
                } else {
                    (0, 0, age.floor().min(59.) as u8)
                }
            })
            .or_else(|| self.local.map(LocalTime::digits));
        self.clock_visible = visible
            && (show_clock || preview.is_some() || self.capture_preview)
            && self.digits.is_some();
        if !paused {
            self.clock_motion = (now % 600.) as f32;
        }
        if !self.clock_visible && self.greeting_age().is_none() {
            self.artwork = None;
        }
    }
    pub fn active(&self) -> bool {
        self.clock_visible
    }
    pub fn age(&self) -> Option<f32> {
        self.visual
            .and_then(|(_, age)| (0. ..60.).contains(&age).then_some(age))
    }
    pub fn greeting_age(&self) -> Option<f32> {
        self.visual.and_then(|(_, age)| (age >= 0.).then_some(age))
    }
    pub fn paint(&mut self, ctx: &egui::Context, palette: Palette) {
        let greeting = self.greeting_age();
        let digits = if self.clock_visible {
            self.digits
        } else {
            None
        };
        if digits.is_some() || greeting.is_some() {
            self.artwork
                .get_or_insert_with(|| Box::new(trajectory::Artwork::default()))
                .paint(ctx, palette, digits, self.clock_motion, greeting);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn local(v: &str) -> LocalTime {
        LocalTime::parse(v).unwrap()
    }
    #[test]
    fn hidden_clock_does_not_hide_automatic_event_and_preview_restores_preference() {
        let mut c = HolidayClock::default();
        for (value, fire, greeting) in [
            ("2026-12-31T23:59:59", false, false),
            ("2027-01-01T00:00:00", true, true),
            ("2027-01-01T00:00:59", true, true),
            ("2027-01-01T00:01:00", false, true),
            ("2027-01-01T23:59:59", false, true),
            ("2027-01-02T00:00:00", false, false),
        ] {
            c.update_capture(local(value), true, false);
            c.update_presentation(0., true, true, false, true, false);
            assert!(!c.active());
            assert_eq!(c.age().is_some(), fire);
            assert_eq!(c.greeting_age().is_some(), greeting);
            if !greeting {
                assert!(c.artwork.is_none());
            }
        }
        c.update_capture(local("2026-12-29T14:30:07"), true, false);
        assert!(c.toggle_preview(10.));
        c.update_presentation(10., true, false, false, true, false);
        assert!(c.active() && c.digits == Some((23, 59, 58)));
        c.update_presentation(12., true, false, false, true, false);
        assert!(c.active() && c.age().is_some());
        c.update_presentation(72., true, false, false, true, false);
        assert!(!c.active() && c.greeting_age().is_none());
    }
    #[test]
    fn exact_real_event_windows() {
        let mut c = HolidayClock::default();
        let cases = [
            ("2026-12-31T23:59:59", false, false),
            ("2027-01-01T00:00:00", true, true),
            ("2027-01-01T00:00:59", true, true),
            ("2027-01-01T00:01:00", false, true),
            ("2027-01-01T23:59:59", false, true),
            ("2027-01-02T00:00:00", false, false),
        ];
        for (v, fire, greeting) in cases {
            c.update_capture(local(v), true, false);
            c.update_presentation(0., true, true, true, true, false);
            assert!(c.active(), "clock {v}");
            assert_eq!(c.age().is_some(), fire, "fire {v}");
            assert_eq!(c.greeting_age().is_some(), greeting, "greeting {v}");
        }
        assert!(local("2026-12-31T23:59:59")
            .advance(1.)
            .event_age()
            .is_some());
        assert!(LocalTime::parse("2027-02-29T00:00:00").is_none());
    }
    #[test]
    fn preview_countdown_one_minute_cancel_pause_and_release_non_tree() {
        let mut c = HolidayClock::default();
        c.update_capture(local("2026-12-29T14:30:07"), true, false);
        c.update_presentation(0., true, false, true, true, false);
        assert!(
            c.active() && c.age().is_none() && c.greeting_age().is_none() && c.artwork.is_none()
        );
        assert!(c.toggle_preview(10.));
        c.update_presentation(10., true, false, true, true, false);
        assert_eq!(c.digits, Some((23, 59, 58)));
        assert_eq!(c.age(), None);
        c.update_presentation(12., true, false, true, true, false);
        assert_eq!(c.age(), Some(0.));
        assert_eq!(c.digits, Some((0, 0, 0)));
        c.update_presentation(27.25, true, false, true, true, false);
        c.update_presentation(30., true, false, true, true, true);
        assert_eq!(c.age(), Some(15.25));
        c.update_presentation(72., true, false, true, true, true);
        assert!(
            c.active() && c.age().is_none() && c.greeting_age().is_none() && !c.preview_active(72.)
        );
        assert_eq!(c.digits, Some((14, 30, 7)));
        assert!(c.toggle_preview(80.));
        assert!(!c.toggle_preview(81.));
        c.update_presentation(81., true, false, true, true, false);
        assert!(c.active() && c.greeting_age().is_none());
        c.update_presentation(82., false, false, true, true, false);
        assert!(!c.active() && c.artwork.is_none() && c.paused_redraw_delay().is_none());
    }
    #[test]
    fn real_celebration_only_garland_but_tree_clock_current_material() {
        let mut c = HolidayClock::default();
        let midnight = local("2027-01-01T00:00:15");
        c.update_capture(midnight, true, false);
        c.update_presentation(0., true, false, true, true, false);
        assert!(c.active() && c.age().is_none());
        c.update_presentation(0., true, true, true, true, false);
        assert_eq!(c.age(), Some(15.));
        c.update_capture(midnight, true, true);
        c.update_presentation(0., true, false, true, true, false);
        assert_eq!(c.age(), Some(15.));
        c.update_presentation(0., true, false, true, false, false);
        assert!(!c.active() && c.artwork.is_none());
    }
}
