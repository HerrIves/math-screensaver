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

    fn new_year_age(self) -> Option<f32> {
        (self.month == 1 && self.day == 1 && self.hour == 0 && self.minute == 0)
            .then_some(self.second as f32 + self.millisecond as f32 / 1000.)
    }

    fn digits(self) -> (u8, u8, u8) {
        (self.hour, self.minute, self.second)
    }
}

#[cfg(windows)]
fn native_local_time() -> Option<LocalTime> {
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
fn native_local_time() -> Option<LocalTime> {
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

#[derive(Default)]
pub struct HolidayClock {
    enabled: bool,
    sample: Option<(LocalTime, Instant)>,
    sample_deadline: Option<Instant>,
    local: Option<LocalTime>,
    preview_at: Option<f64>,
    // Event identity distinguishes midnight from the explicit test button.
    visual: Option<(bool, f32)>,
    digits: Option<(u8, u8, u8)>,
    clock_text: String,
}
impl HolidayClock {
    pub fn update_live(&mut self, now: Instant, eligible: bool) {
        if !eligible {
            self.clear();
            return;
        }
        self.enabled = true;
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
    }

    pub fn update_capture(&mut self, local: LocalTime, eligible: bool) {
        if !eligible {
            self.clear();
            return;
        }
        self.enabled = true;
        self.local = Some(local);
    }

    fn clear(&mut self) {
        self.enabled = false;
        self.sample = None;
        self.sample_deadline = None;
        self.local = None;
        self.preview_at = None;
        self.visual = None;
    }

    pub fn preview_active(&self, now: f64) -> bool {
        self.preview_at
            .is_some_and(|start| (0. ..60.).contains(&(now - start)))
    }

    pub fn toggle_preview(&mut self, now: f64) -> bool {
        if self.preview_active(now) {
            self.preview_at = None;
            false
        } else {
            self.preview_at = Some(now);
            true
        }
    }

    pub fn paused_redraw_delay(&self) -> Option<Duration> {
        self.enabled.then(|| {
            self.sample_deadline
                .map_or(Duration::from_secs(1), |deadline| {
                    deadline.saturating_duration_since(Instant::now())
                })
        })
    }

    pub fn update_presentation(&mut self, now: f64, eligible: bool, visible: bool, paused: bool) {
        if !eligible {
            self.clear();
            return;
        }
        if !self.enabled {
            return;
        }
        let preview = self.preview_at.and_then(|start| {
            let age = now - start;
            (0. ..60.).contains(&age).then_some(age as f32)
        });
        if preview.is_none() {
            self.preview_at = None;
        }
        let event = preview.map(|age| (true, age)).or_else(|| {
            self.local
                .and_then(LocalTime::new_year_age)
                .map(|age| (false, age))
        });
        self.visual = if visible {
            event.map(|(preview, age)| {
                if paused {
                    if let Some((was_preview, frozen)) = self.visual {
                        if was_preview == preview {
                            return (preview, frozen);
                        }
                    }
                }
                (preview, age)
            })
        } else {
            None
        };
        let digits = preview
            .map(|age| (0, 0, age.floor() as u8))
            .or_else(|| self.local.map(LocalTime::digits));
        if self.digits != digits || self.clock_text.is_empty() {
            self.digits = digits;
            self.clock_text = digits.map_or_else(
                || "--:--:--".into(),
                |(hour, minute, second)| format!("{hour:02}:{minute:02}:{second:02}"),
            );
        }
    }

    pub fn age(&self) -> Option<f32> {
        self.visual.map(|(_, age)| age)
    }

    pub fn paint(&self, ctx: &egui::Context) {
        if !self.enabled {
            return;
        }
        let rect = ctx.screen_rect();
        let size = (rect.height() * 0.066)
            .min(rect.width() * 0.10)
            .clamp(12., 120.);
        let painter = ctx.layer_painter(egui::LayerId::background());
        painter.text(
            egui::pos2(rect.center().x, rect.top() + rect.height() * 0.87),
            egui::Align2::CENTER_CENTER,
            &self.clock_text,
            egui::FontId::monospace(size),
            egui::Color32::from_rgba_unmultiplied(237, 232, 214, 235),
        );
        if self.visual.is_some() {
            let greeting_size = (rect.height() * 0.05)
                .min(rect.width() * 0.072)
                .clamp(10., 96.);
            painter.text(
                egui::pos2(rect.center().x, rect.top() + rect.height() * 0.085),
                egui::Align2::CENTER_CENTER,
                "Happy New Year",
                egui::FontId::proportional(greeting_size),
                egui::Color32::from_rgb(255, 229, 163),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_first_minute_of_new_year() {
        let eve = LocalTime::parse("2026-12-31T23:59:59").unwrap();
        assert_eq!(eve.new_year_age(), None);
        assert_eq!(eve.advance(0.999).new_year_age(), None);
        assert_eq!(eve.advance(1.).new_year_age(), Some(0.));
        assert_eq!(eve.advance(60.999).new_year_age(), Some(59.999));
        assert_eq!(eve.advance(61.).new_year_age(), None);
        for date in [
            "2027-01-02T00:00:00",
            "2026-12-31T00:00:00",
            "2027-01-01T00:01:00",
        ] {
            assert_eq!(LocalTime::parse(date).unwrap().new_year_age(), None);
        }
        assert!(LocalTime::parse("2027-02-29T00:00:00").is_none());
        assert_eq!(
            LocalTime::parse("2028-02-29T23:59:59")
                .unwrap()
                .advance(1.)
                .month,
            3,
        );
    }

    #[test]
    fn preview_uses_same_age_but_never_changes_local_time_and_expires() {
        let local = LocalTime::parse("2026-12-29T14:30:07").unwrap();
        let mut clock = HolidayClock::default();
        clock.update_capture(local, true);
        assert!(clock.toggle_preview(10.));
        clock.update_presentation(10., true, true, false);
        assert_eq!(clock.age(), Some(0.));
        assert_eq!(clock.clock_text, "00:00:00");
        clock.update_presentation(25.25, true, true, false);
        assert_eq!(clock.age(), Some(15.25));
        assert_eq!(clock.clock_text, "00:00:15");
        clock.update_presentation(30., true, true, true);
        assert_eq!(clock.age(), Some(15.25));
        clock.update_presentation(69.999, true, true, false);
        assert!(clock.age().is_some());
        clock.update_presentation(70., true, true, false);
        assert_eq!(clock.age(), None);
        assert_eq!(clock.clock_text, "14:30:07");
        assert_eq!(clock.local, Some(local));
        assert!(clock.toggle_preview(80.));
        assert!(!clock.toggle_preview(81.));
        clock.update_presentation(81., true, true, false);
        assert_eq!(clock.age(), None);
        assert!(clock.toggle_preview(82.));
        clock.update_presentation(83., false, true, false);
        assert!(!clock.preview_active(83.));
    }
}
