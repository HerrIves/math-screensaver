//! Decides whether a person can see the difference between two pictures or two
//! films of the same scene. Test code only.
//!
//! The renderer writes display values without a further conversion, so they are
//! read as sRGB. Colours are compared as CIEDE2000, where about 1 is the smallest
//! difference a person can see. The limits come from uncompressed frames of the
//! four Metal films that the owner accepted (run 52612373005) and from artificial
//! defects. "Accepted" below is the largest value in those 1200 frames and in the
//! 352 frames of the picture tests on the same card.
use std::collections::{HashMap, HashSet, VecDeque};

/// A colour difference that a person can just see.
const SEEN: f64 = 1.;
/// A colour difference that is clear at a single point.
const CLEAR: f64 = 2.3;
/// Touching points that differ by more than `SEEN`. Accepted 5, a lost line 80,
/// a lost 4x4 marker 16.
const MAX_GROUP: usize = 15;
/// Points that differ by more than `CLEAR` and have no more than three points
/// between them: a line with gaps. Accepted 4, a lost line of 80 points of which
/// only every third is lit 27, every fourth 20. The same limit for jumps in a
/// film; accepted 2.
const MAX_CHAIN: usize = 8;
/// How far the points of such a chain may be apart.
const REACH: usize = 4;
/// Difference of the mean light in 16x16 points. Accepted 5.1, a lost line of
/// which only every third point is lit 14.5.
const MAX_TILE: f64 = 9.;
/// Lit points per point that differs by more than `CLEAR`: 0.5%. Accepted 0.22%.
const LIT_PER_CLEAR: usize = 200;
/// Frames in a row with a clear difference at the same place. Accepted 3.
const MAX_ROW: usize = 9;
/// Frames of any 60 with a clear difference at exactly the same point. Accepted 3.
const MAX_REPEAT: usize = 9;
/// Points per frame that jump only in the new film, less those that jump only in
/// the old one. Accepted 1.4 in any second, ten additional blinking points 20.
const MAX_ADDED_JUMPS: f64 = 3.;
/// One second. In a shorter film chance decides that number: three frames of an
/// accepted film reach 7.
const MIN_FILM: usize = 60;

type Colour = [f64; 3];

fn linear(value: u8) -> f64 {
    static TABLE: std::sync::OnceLock<Vec<f64>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        (0..=255)
            .map(|v| f64::from(v) / 255.)
            .map(|v| {
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            })
            .collect()
    })[usize::from(value)]
}

/// CIE L*a*b* (D65) of linear red, green and blue.
fn lab([r, g, b]: Colour) -> Colour {
    let f = |t: f64| {
        if t > 216. / 24389. {
            t.cbrt()
        } else {
            (24389. / 27. * t + 16.) / 116.
        }
    };
    let x = f((0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047);
    let y = f(0.2126729 * r + 0.7151522 * g + 0.0721750 * b);
    let z = f((0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883);
    [116. * y - 16., 500. * (x - y), 200. * (y - z)]
}

/// CIEDE2000 colour difference.
fn delta_e([l1, a1, b1]: Colour, [l2, a2, b2]: Colour) -> f64 {
    let pow7 = |c: f64| (c.powi(7) / (c.powi(7) + 25f64.powi(7))).sqrt();
    let stretch = 1.5 - 0.5 * pow7((a1.hypot(b1) + a2.hypot(b2)) / 2.);
    let (a1, a2) = (a1 * stretch, a2 * stretch);
    let (c1, c2) = (a1.hypot(b1), a2.hypot(b2));
    let (h1, h2) = (
        b1.atan2(a1).to_degrees().rem_euclid(360.),
        b2.atan2(a2).to_degrees().rem_euclid(360.),
    );
    let (turn, hue) = if c1 * c2 == 0. {
        (0., h1 + h2)
    } else if (h1 - h2).abs() <= 180. {
        (h2 - h1, (h1 + h2) / 2.)
    } else {
        let far = if h1 + h2 < 360. { 360. } else { -360. };
        (h2 - h1 - 360. * (h2 - h1).signum(), (h1 + h2 + far) / 2.)
    };
    let (light, chroma) = ((l1 + l2) / 2. - 50., (c1 + c2) / 2.);
    let cos = |degrees: f64| degrees.to_radians().cos();
    let t = 1. - 0.17 * cos(hue - 30.) + 0.24 * cos(2. * hue) + 0.32 * cos(3. * hue + 6.)
        - 0.2 * cos(4. * hue - 63.);
    let dl = (l2 - l1) / (1. + 0.015 * light.powi(2) / (20. + light.powi(2)).sqrt());
    let dc = (c2 - c1) / (1. + 0.045 * chroma);
    let dh = 2. * (c1 * c2).sqrt() * (turn / 2.).to_radians().sin() / (1. + 0.015 * chroma * t);
    let rotation = 60. * (-((hue - 275.) / 25.).powi(2)).exp();
    let rt = -2. * pow7(chroma) * rotation.to_radians().sin();
    (dl * dl + dc * dc + dh * dh + rt * dc * dh).max(0.).sqrt()
}

/// One uncompressed picture: rows of blue, green, red and alpha.
#[derive(Clone)]
pub(super) struct Picture {
    pub width: usize,
    pub bgra: Vec<u8>,
}
impl Picture {
    fn light(&self, point: usize) -> Colour {
        let p = &self.bgra[point * 4..];
        [linear(p[2]), linear(p[1]), linear(p[0])]
    }
    fn between(&self, other: &Self, point: usize) -> f64 {
        delta_e(lab(self.light(point)), lab(other.light(point)))
    }
    /// The largest group of points that are at most `reach` apart, and its first
    /// point. A reach of 1 means that they touch.
    fn group(&self, points: &[usize], reach: usize) -> (usize, usize) {
        let mut left: HashSet<usize> = points.iter().copied().collect();
        let mut largest = (0, 0);
        for first in points {
            if !left.remove(first) {
                continue;
            }
            let (mut open, mut size, mut top) = (vec![*first], 0, *first);
            while let Some(point) = open.pop() {
                size += 1;
                top = top.min(point);
                open.extend(self.around(point, reach).filter(|near| left.remove(near)));
            }
            largest = largest.max((size, top));
        }
        largest
    }
    /// The point itself and those at most `reach` away.
    fn around(&self, point: usize, reach: usize) -> impl Iterator<Item = usize> {
        let (width, height) = (self.width, self.bgra.len() / 4 / self.width);
        let (x, y) = (point % width, point / width);
        (y.saturating_sub(reach)..(y + reach + 1).min(height)).flat_map(move |y| {
            (x.saturating_sub(reach)..(x + reach + 1).min(width)).map(move |x| y * width + x)
        })
    }
    /// The colour difference of the mean light in 16x16 points: what is left when
    /// single points melt together. Black beyond the edge.
    fn tile(&self, other: &Self, [left, top]: [usize; 2]) -> f64 {
        let height = self.bgra.len() / 4 / self.width;
        let mut sum = [[0.; 3]; 2];
        for y in top..(top + 16).min(height) {
            for x in left..(left + 16).min(self.width) {
                for (sum, picture) in sum.iter_mut().zip([self, other]) {
                    let light = picture.light(y * self.width + x);
                    (0..3).for_each(|c| sum[c] += light[c] / 256.);
                }
            }
        }
        delta_e(lab(sum[0]), lab(sum[1]))
    }
}

/// The difference between two pictures.
#[derive(Clone, Debug, Default)]
pub(super) struct Still {
    /// Points that are not black in one of the pictures.
    pub lit: usize,
    /// Largest colour difference of a point.
    pub delta_e: f64,
    /// Points that differ by more than `CLEAR`.
    pub clear: usize,
    /// Size of the largest group of touching points that differ by more than `SEEN`.
    pub group: usize,
    /// Where that group is.
    pub place: [usize; 2],
    /// Size of the largest chain of points that differ by more than `CLEAR`.
    pub chain: usize,
    /// Where that chain is.
    pub chain_place: [usize; 2],
    pub tile: f64,
    /// Points with another alpha value.
    pub alpha: usize,
    /// For diagnosis only: the red, green and blue values that differ, those that
    /// differ by more than 8 of 255, and the largest difference.
    pub rgb: [usize; 3],
}
impl Still {
    pub fn too_much(&self) -> bool {
        self.group > MAX_GROUP
            || self.chain > MAX_CHAIN
            || self.tile > MAX_TILE
            || self.clear > (self.lit / LIT_PER_CLEAR).max(MAX_GROUP)
            || self.alpha > 0
    }
    /// Worth a report, although it cannot be seen: more than 0.1% of the lit
    /// values differ, or any by more than 1 of 255.
    pub fn notable(&self) -> bool {
        self.rgb[2] > 1 || self.rgb[0] * 1000 > self.lit * 3
    }
    /// How close to a limit, to find the worst picture.
    pub fn rank(&self) -> f64 {
        let clear = self.clear as f64 / (self.lit / LIT_PER_CLEAR).max(MAX_GROUP) as f64;
        (self.group as f64 / MAX_GROUP as f64)
            .max(self.chain as f64 / MAX_CHAIN as f64)
            .max(self.tile / MAX_TILE)
            .max(clear)
            .max(self.alpha as f64 * 2.)
            // Among pictures without a visible point.
            .max(self.delta_e * 1e-6)
    }
}

/// The difference between two films of the same scene. Feed it every frame.
#[derive(Default)]
pub(super) struct Film {
    last: Option<(Picture, Picture, Vec<usize>)>,
    rows: HashMap<usize, usize>,
    /// The points with a clear difference in the last frames, and how often.
    recent: VecDeque<Vec<usize>>,
    repeats: HashMap<usize, usize>,
    pub frames: usize,
    /// Largest group of touching points that jump by more than `SEEN` in the new
    /// film than in the old one.
    pub jump_group: usize,
    /// Largest chain of points that jump by more than `CLEAR` in the new film than
    /// in the old one.
    pub jump_chain: usize,
    /// Most frames in a row with a clear difference at the same place.
    pub row: usize,
    /// Most frames of any 60 with a clear difference at exactly the same point.
    pub repeat: usize,
    /// Points that jump only in the new film, and only in the old one.
    pub jumps: [usize; 2],
}
impl Film {
    pub fn added_jumps(&self) -> f64 {
        (self.jumps[0] as f64 - self.jumps[1] as f64) / self.frames.max(2) as f64
    }
    /// The numbers of the four limits that hold for a film of any length.
    pub fn motion(&self) -> [usize; 4] {
        [self.jump_group, self.jump_chain, self.row, self.repeat]
    }
    pub fn too_much(&self) -> bool {
        self.jump_group > MAX_GROUP
            || self.jump_chain > MAX_CHAIN
            || self.row > MAX_ROW
            || self.repeat > MAX_REPEAT
            || self.frames >= MIN_FILM && self.added_jumps() > MAX_ADDED_JUMPS
    }
    pub fn add(&mut self, before: &Picture, after: &Picture) -> Still {
        assert_eq!(before.width, after.width);
        assert_eq!(before.bgra.len(), after.bgra.len());
        assert_eq!(before.bgra.len() % (before.width * 4), 0);
        let mut still = Still::default();
        let mut changed = Vec::new();
        let (mut seen, mut clear) = (Vec::new(), Vec::new());
        let points = before.bgra.chunks_exact(4).zip(after.bgra.chunks_exact(4));
        for (point, (a, b)) in points.enumerate() {
            still.lit += usize::from(a[..3] != [0; 3] || b[..3] != [0; 3]);
            if a == b {
                continue;
            }
            still.alpha += usize::from(a[3] != b[3]);
            for (a, b) in a[..3].iter().zip(b) {
                let d = usize::from(a.abs_diff(*b));
                still.rgb[0] += usize::from(d > 0);
                still.rgb[1] += usize::from(d > 8);
                still.rgb[2] = still.rgb[2].max(d);
            }
            let delta_e = before.between(after, point);
            still.delta_e = still.delta_e.max(delta_e);
            changed.push(point);
            if delta_e > SEEN {
                seen.push(point);
            }
            if delta_e > CLEAR {
                clear.push(point);
            }
        }
        still.clear = clear.len();
        let place = |point: usize| [point % before.width, point / before.width];
        let (group, first) = before.group(&seen, 1);
        (still.group, still.place) = (group, place(first));
        let (chain, first) = before.group(&clear, REACH);
        (still.chain, still.chain_place) = (chain, place(first));
        // Tiles overlap by half, so that no place is only cut by their edges.
        let corners: HashSet<[usize; 2]> = seen
            .iter()
            .flat_map(|point| {
                let (x, y) = (point % before.width / 8, point / before.width / 8);
                [x, x.saturating_sub(1)]
                    .into_iter()
                    .flat_map(move |x| [[x * 8, y * 8], [x * 8, y.saturating_sub(1) * 8]])
            })
            .collect();
        still.tile = corners
            .into_iter()
            .map(|corner| before.tile(after, corner))
            .fold(0., f64::max);

        self.frames += 1;
        self.rows = clear
            .iter()
            .map(|point| {
                let row = before
                    .around(*point, 1)
                    .filter_map(|near| self.rows.get(&near))
                    .max();
                (*point, row.map_or(1, |row| row + 1))
            })
            .collect();
        self.row = self.row.max(self.rows.values().copied().max().unwrap_or(0));
        for point in &clear {
            let count = self.repeats.entry(*point).or_default();
            *count += 1;
            self.repeat = self.repeat.max(*count);
        }
        self.recent.push_back(clear);
        if self.recent.len() == MIN_FILM {
            for point in self.recent.pop_front().unwrap_or_default() {
                *self.repeats.get_mut(&point).unwrap() -= 1;
            }
        }
        if let Some((old_before, old_after, old_changed)) = &self.last {
            let (mut jumped, mut leapt) = (Vec::new(), Vec::new());
            // Everywhere else both films change alike.
            for point in changed.iter().chain(old_changed).collect::<HashSet<_>>() {
                let added = old_after.between(after, *point) - old_before.between(before, *point);
                if added > SEEN {
                    jumped.push(*point);
                }
                if added > CLEAR {
                    leapt.push(*point);
                    self.jumps[0] += 1;
                }
                self.jumps[1] += usize::from(added < -CLEAR);
            }
            self.jump_group = self.jump_group.max(before.group(&jumped, 1).0);
            self.jump_chain = self.jump_chain.max(before.group(&leapt, REACH).0);
        }
        self.last = Some((before.clone(), after.clone(), changed));
        still
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: usize = 320;
    /// Black, with a glowing area of 100x100 points.
    fn scene() -> Picture {
        let mut picture = Picture {
            width: WIDTH,
            bgra: [0, 0, 0, 255].repeat(WIDTH * 240),
        };
        for y in 100..200 {
            for x in 200..300 {
                paint(&mut picture, [x, y], [180, 90, 30]);
            }
        }
        picture
    }
    fn paint(picture: &mut Picture, [x, y]: [usize; 2], [r, g, b]: [u8; 3]) {
        let at = (y * picture.width + x) * 4;
        picture.bgra[at..at + 3].copy_from_slice(&[b, g, r]);
    }
    fn with(points: impl IntoIterator<Item = [usize; 2]>, colour: [u8; 3]) -> Picture {
        let mut picture = scene();
        for point in points {
            paint(&mut picture, point, colour);
        }
        picture
    }
    fn still(before: &Picture, after: &Picture) -> Still {
        Film::default().add(before, after)
    }
    /// Points that never touch, others for every `seed`.
    fn sparks(count: usize, seed: usize) -> Vec<[usize; 2]> {
        (0..count)
            .map(|i| (i * 7 + seed * 31) % 700)
            .map(|cell| [cell % 35 * 9 + seed % 5, cell / 35 * 5])
            .collect()
    }

    #[test]
    fn colour_difference_matches_the_published_reference_pairs() {
        // Sharma, Wu, Dalal: The CIEDE2000 Color-Difference Formula, table 1.
        for (a, b, expected) in [
            ([50., 2.6772, -79.7751], [50., 0., -82.7485], 2.0425),
            ([50., 3.1571, -77.2803], [50., 0., -82.7485], 2.8615),
            ([50., 0., 0.], [50., -1., 2.], 2.3669),
            ([50., 2.49, -0.001], [50., -2.49, 0.0009], 7.1792),
            ([50., 2.49, -0.001], [50., -2.49, 0.0011], 7.2195),
            ([50., -0.001, 2.49], [50., 0.0009, -2.49], 4.8045),
            ([50., 2.5, 0.], [73., 25., -18.], 27.1492),
            ([50., 2.5, 0.], [61., -5., 29.], 22.8977),
            ([50., 2.5, 0.], [56., -27., -3.], 31.9030),
            ([50., 2.5, 0.], [58., 24., 15.], 19.4535),
            (
                [60.2574, -34.0099, 36.2677],
                [60.4626, -34.1751, 39.4387],
                1.2644,
            ),
            (
                [6.7747, -0.2908, -2.4247],
                [5.8714, -0.0985, -2.2286],
                0.6377,
            ),
            ([2.0776, 0.0795, -1.135], [0.9033, -0.0636, -0.5514], 0.9082),
        ] {
            assert!((delta_e(a, b) - expected).abs() < 1e-4, "{a:?} {b:?}");
            assert!((delta_e(b, a) - expected).abs() < 1e-4, "{b:?} {a:?}");
        }
        let white = lab([1.; 3]);
        assert!((white[0] - 100.).abs() < 1e-3 && white[1].abs() < 1e-3);
    }

    #[test]
    fn single_sparks_and_tiny_shifts_pass() {
        assert!(!still(&scene(), &scene()).notable());
        let spark = still(&scene(), &with(sparks(15, 0), [255, 200, 90]));
        assert!(
            spark.group == 1 && spark.notable() && !spark.too_much(),
            "{spark:?}"
        );
        let mut shifted = scene();
        for value in shifted.bgra.chunks_mut(4).filter(|p| p[2] > 0) {
            value[2] += 1;
        }
        let shift = still(&scene(), &shifted);
        assert!(shift.notable() && !shift.too_much(), "{shift:?}");
    }

    #[test]
    fn lost_lines_and_markers_fail() {
        for colour in [[255, 255, 255], [238, 112, 37], [60, 30, 15]] {
            let line = still(&with((20..100).map(|x| [x, 50]), colour), &scene());
            assert!(line.group == 80 && line.place == [20, 50] && line.too_much());
            let slanted = (20..100).map(|x| [x, 40 + x / 8]);
            assert!(still(&with(slanted, colour), &scene()).too_much());
            let marker = (0..100).map(|i| [20 + i % 10, 50 + i / 10]);
            assert!(still(&with(marker, colour), &scene()).too_much());
        }
        // No points touch here: the mean light shows it.
        let dashed = still(
            &with((20..100).step_by(3).map(|x| [x, 50]), [238, 112, 37]),
            &scene(),
        );
        assert!(dashed.group == 1 && dashed.tile > MAX_TILE, "{dashed:?}");
        // Too many single sparks.
        assert!(still(&scene(), &with(sparks(100, 0), [60, 30, 15])).too_much());
    }

    /// A line of 80 points of which only some are lit.
    fn dashed(step: usize, value: u8) -> Picture {
        with((20..=100).step_by(step).map(|x| [x, 50]), [value; 3])
    }

    #[test]
    fn lost_lines_with_gaps_fail() {
        for (step, points) in [(2, 41), (3, 27), (4, 21)] {
            for value in [255, 128, 60] {
                let lost = still(&dashed(step, value), &scene());
                assert!(lost.chain == points && lost.too_much(), "{lost:?}");
                assert_eq!((lost.group, lost.chain_place), (1, [20, 50]));
            }
        }
        // Slanted, with irregular gaps.
        let points = [0, 2, 6, 9, 13, 15, 19, 22, 26, 28].map(|x| [40 + x, 40 + x / 3]);
        assert!(still(&with(points, [128; 3]), &scene()).too_much());
        // Four sparks close together were accepted.
        let four = still(
            &scene(),
            &with([0, 3, 7, 11].map(|x| [40 + x, 50]), [128; 3]),
        );
        assert!(four.chain == 4 && !four.too_much(), "{four:?}");
    }

    #[test]
    fn another_colour_or_alpha_of_an_area_fails() {
        let mut tinted = scene();
        let mut dimmed = scene();
        for y in 110..174 {
            for x in 210..274 {
                paint(&mut tinted, [x, y], [180, 86, 30]);
                paint(&mut dimmed, [x, y], [171, 86, 29]);
            }
        }
        for area in [still(&scene(), &tinted), still(&scene(), &dimmed)] {
            assert!(area.group == 64 * 64 && area.too_much(), "{area:?}");
        }
        let mut clear = scene();
        clear.bgra[3] = 254;
        let alpha = still(&scene(), &clear);
        assert!(alpha.alpha == 1 && alpha.rgb == [0; 3] && alpha.too_much());
    }

    /// One second; both films show the scene, the new one with a change.
    fn film(change: impl Fn(usize) -> Picture) -> (Film, bool) {
        let mut film = Film::default();
        let mut visible = false;
        for frame in 0..MIN_FILM {
            visible |= film.add(&scene(), &change(frame)).too_much();
        }
        (film, visible)
    }

    #[test]
    fn additional_flicker_fails_even_if_every_frame_passes() {
        let area = |frame: usize| {
            let mut picture = scene();
            let red = if frame % 2 == 0 { 177 } else { 183 };
            for y in 110..150 {
                for x in 210..250 {
                    paint(&mut picture, [x, y], [red, 90, 30]);
                }
            }
            picture
        };
        let (blinking, visible) = film(area);
        assert!(!visible && blinking.jump_group == 1600 && blinking.too_much());
        let (stuck, visible) = film(|_| with([[50, 50]], [90, 90, 90]));
        assert!(!visible && stuck.row == MIN_FILM && stuck.too_much());
        let (sparkling, visible) = film(|frame| with(sparks(10, frame), [255, 200, 90]));
        assert!(!visible && sparkling.jump_group < 3 && sparkling.added_jumps() > 10.);
        assert!(sparkling.too_much());
    }

    #[test]
    fn short_flashes_fail() {
        // A line with gaps that is missing in three frames of a second.
        let (mut missing, mut failed) = (Film::default(), Vec::new());
        for frame in 0..MIN_FILM {
            let lost = [10, 30, 50].contains(&frame);
            let after = if lost { scene() } else { dashed(3, 128) };
            if missing.add(&dashed(3, 128), &after).too_much() {
                failed.push(frame);
            }
        }
        assert_eq!(failed, [10, 30, 50]);
        assert!(missing.jump_chain == 27 && missing.too_much());
        // It becomes a little brighter and darker: every single frame passes.
        let mut unsteady = Film::default();
        for frame in 0..4 {
            let after = dashed(3, if frame % 2 == 0 { 124 } else { 132 });
            assert!(!unsteady.add(&dashed(3, 128), &after).too_much());
        }
        assert!(unsteady.jump_chain == 27 && unsteady.too_much());
        // A single point that blinks at the same place.
        let (blinking, visible) = film(|frame| with([[50, 50]], [(frame % 2) as u8 * 90; 3]));
        assert!(!visible && blinking.row == 1 && blinking.repeat == MIN_FILM / 2);
        assert!(blinking.too_much());
    }

    #[test]
    fn sparks_at_other_places_are_no_additional_flicker() {
        let mut film = Film::default();
        for frame in 0..MIN_FILM {
            let before = with(sparks(10, frame), [255, 200, 90]);
            let after = with(sparks(10, frame + 7), [255, 200, 90]);
            assert!(!film.add(&before, &after).too_much());
        }
        assert!(!film.too_much(), "{:?} {}", film.jumps, film.row);
    }
}
