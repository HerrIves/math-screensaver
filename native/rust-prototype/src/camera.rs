use crate::curve::Curve;
use glam::{Quat, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Iso = 0,
    Xy = 1,
    Xz = 2,
    Yz = 3,
}
impl View {
    pub const SIDES: [Self; 3] = [Self::Xy, Self::Xz, Self::Yz];
    pub fn label(self) -> &'static str {
        match self {
            Self::Iso => "Isometric",
            Self::Xy => "XY",
            Self::Xz => "XZ",
            Self::Yz => "YZ",
        }
    }
    pub fn project_for_curve(self, p: Vec3, curve: &Curve) -> Vec3 {
        if self == Self::Xy && curve.xy_upright {
            Vec3::new(p.x, -p.y, -p.z)
        } else {
            self.project(p)
        }
    }
    pub fn shader_index(self, curve: &Curve) -> u32 {
        if self == Self::Xy && curve.xy_upright {
            4
        } else {
            self as u32
        }
    }
    pub fn project(self, p: Vec3) -> Vec3 {
        let Vec3 { x, y, z } = p;
        match self {
            Self::Xy => Vec3::new(x, y, z),
            Self::Xz => Vec3::new(x, z, -y),
            Self::Yz => Vec3::new(y, z, x),
            Self::Iso => Vec3::new(
                (x - y) / 2_f32.sqrt(),
                (x + y - 2. * z) / 6_f32.sqrt(),
                (x + y + z) / 3_f32.sqrt(),
            ),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follow {
    Orbit = 0,
    Center = 1,
    Chase = 2,
}
#[derive(Clone, Copy, Debug)]
pub struct Basis {
    pub right: Vec3,
    pub vertical: Vec3,
    pub forward: Vec3,
    pub eye: Vec3,
}
// Filter camera pose, never the tracked geometry or phase.
#[derive(Clone, Copy, Debug)]
struct FractalPose {
    phase: f64,
    position: Vec3,
    velocity: Vec3,
    angular_velocity: Vec3,
}

#[derive(Debug)]
pub struct Camera {
    pub view: View,
    pub follow: Follow,
    pub zoom: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub phase: f64,
    orbit_zoom: f32,
    phase_rate: f32,
    speed: f32,
    chase: Option<(f64, Basis)>,
    auto_elapsed: Option<f64>,
    auto_zoom_target: Option<f32>,
    auto_center_weight: f32,
    tracking_zoom: Option<f32>,
    fractal_pose: Option<FractalPose>,
}
pub const MAX_ZOOM: f32 = 64.;
pub const MIN_SPEED: f32 = 0.1;
pub const MAX_SPEED: f32 = 2.;
pub const DEFAULT_SPEED: f32 = 0.6;
const AUTO_TRACK_SECONDS: f64 = 5.;
fn unit(v: Vec3, fallback: Vec3) -> Vec3 {
    if v.length_squared() > 1e-12 {
        v.normalize()
    } else {
        fallback
    }
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            view: View::Iso,
            follow: Follow::Orbit,
            zoom: 1.,
            yaw: 0.,
            pitch: 0.,
            phase: 165.,
            orbit_zoom: 1.,
            phase_rate: 36. * DEFAULT_SPEED,
            speed: DEFAULT_SPEED,
            chase: None,
            auto_elapsed: None,
            auto_zoom_target: None,
            auto_center_weight: 0.,
            tracking_zoom: None,
            fractal_pose: None,
        }
    }
}
impl Camera {
    pub fn set_follow(&mut self, mode: Follow) {
        self.auto_elapsed = None;
        self.auto_zoom_target = None;
        self.set_mode(mode);
    }
    fn set_mode(&mut self, mode: Follow) {
        if self.follow == Follow::Orbit && mode != Follow::Orbit {
            self.orbit_zoom = self.zoom;
        }
        self.follow = mode;
        self.zoom = match mode {
            Follow::Orbit => self.orbit_zoom,
            Follow::Center => self.tracking_zoom.unwrap_or(MAX_ZOOM),
            Follow::Chase => self.tracking_zoom.unwrap_or(3.),
        };
        // Mode switches already reframe the scene; start the tighter view at
        // its slower tracking speed rather than spending the first few frames
        // flying at the old orbit speed.
        self.phase_rate = 36. * self.effective_speed() / self.zoom.max(1.).sqrt();
        self.chase = None;
        if let Some(pose) = self.fractal_pose.as_mut() {
            pose.angular_velocity = Vec3::ZERO;
        }
        if mode == Follow::Orbit && !self.auto_tracking() {
            self.fractal_pose = None;
        }
        if mode == Follow::Chase {
            self.view = View::Iso;
        }
    }
    pub fn cycle(&mut self) {
        self.set_follow(match self.follow {
            Follow::Orbit => Follow::Center,
            Follow::Center => Follow::Chase,
            Follow::Chase => Follow::Orbit,
        });
    }
    pub fn set_tracking_zoom(&mut self, zoom: Option<f32>) {
        if self.tracking_zoom != zoom && self.auto_tracking() && self.follow != Follow::Orbit {
            self.auto_zoom_target = Some(zoom.unwrap_or(if self.follow == Follow::Center {
                MAX_ZOOM
            } else {
                3.
            }));
        }
        self.tracking_zoom = zoom;
    }
    pub fn auto_tracking(&self) -> bool {
        self.auto_elapsed.is_some()
    }
    pub fn enable_auto_tracking_from_current(&mut self) {
        self.auto_center_weight = if self.follow == Follow::Orbit { 0. } else { 1. };
        self.auto_elapsed = Some(0.);
    }
    pub fn enable_auto_tracking(&mut self) {
        self.enable_auto_tracking_from_current();
        self.auto_switch(Follow::Orbit);
    }
    // Preserve the manual three modes, then add a fourth control state that
    // rotates between them. The real mode remains available to the renderer.
    pub fn cycle_control(&mut self) {
        if self.auto_tracking() {
            self.set_follow(Follow::Orbit);
        } else if self.follow == Follow::Chase {
            self.enable_auto_tracking();
        } else {
            self.cycle();
        }
    }
    fn auto_switch(&mut self, mode: Follow) {
        let zoom = self.zoom;
        let rate = self.phase_rate;
        self.set_mode(mode);
        self.auto_zoom_target = Some(self.zoom);
        self.zoom = zoom;
        self.phase_rate = rate;
    }
    pub fn center_target(&self, head: Vec3) -> Vec3 {
        if self.auto_tracking() {
            if self.auto_center_weight == 1. {
                head
            } else {
                head * self.auto_center_weight
            }
        } else if self.follow == Follow::Center {
            head
        } else {
            Vec3::ZERO
        }
    }
    pub fn choose_projection(&mut self, side: View) {
        // An explicitly selected projection suspends automatic tracking.
        self.auto_elapsed = None;
        self.auto_zoom_target = None;
        if self.follow == Follow::Chase {
            self.set_follow(Follow::Orbit)
        }
        self.view = if self.view == side { View::Iso } else { side };
        self.yaw = 0.;
        self.pitch = 0.;
    }
    pub fn side_view(&self, side: View) -> View {
        if self.view == side {
            View::Iso
        } else {
            side
        }
    }
    pub fn reset(&mut self) {
        self.set_follow(Follow::Orbit);
        self.zoom = 1.;
        self.yaw = 0.;
        self.pitch = 0.
    }
    pub fn change_zoom(&mut self, factor: f32) {
        self.auto_zoom_target = None;
        self.zoom = (self.zoom * factor).clamp(0.25, MAX_ZOOM);
    }
    // Explicit offscreen Center16 retains the previous initial phase rate for
    // exact baseline comparison; actual runtime wheel still eases naturally.
    pub fn capture_zoom(&mut self, zoom: f32) {
        self.auto_zoom_target = None;
        self.zoom = zoom.clamp(0.25, MAX_ZOOM);
        if self.follow == Follow::Center {
            self.phase_rate = 36. * self.effective_speed() / self.zoom.max(1.).sqrt();
        }
    }
    pub fn drag(&mut self, dx: f32, dy: f32) {
        self.yaw += dx * 0.008;
        self.pitch += dy * 0.008;
    }
    pub fn curve_changed(&mut self) {
        self.chase = None;
        self.fractal_pose = None;
    }
    pub fn speed(&self) -> f32 {
        self.speed
    }
    // Ease only the low end of the user-facing range. At 0.10 the
    // physical rate is 0.05, and at 0.60 both value and slope join the
    // original mapping. Retain the selected value in the profile.
    pub fn effective_speed(&self) -> f32 {
        if self.speed < DEFAULT_SPEED {
            let t = (DEFAULT_SPEED - self.speed) / (DEFAULT_SPEED - MIN_SPEED);
            self.speed - 0.05 * t * t
        } else {
            self.speed
        }
    }
    pub fn set_speed(&mut self, speed: f32) {
        self.speed = if speed.is_finite() {
            speed.clamp(MIN_SPEED, MAX_SPEED)
        } else {
            DEFAULT_SPEED
        };
    }
    pub fn initialize_speed(&mut self, speed: f32) {
        self.set_speed(speed);
        self.phase_rate = 36. * self.effective_speed() / self.zoom.max(1.).sqrt();
    }
    pub fn advance(&mut self, dt: f32, can_orbit: bool) {
        let limit = if self.follow != Follow::Orbit || self.zoom >= 1.5 {
            0.050
        } else {
            0.1
        };
        let wall_dt = f64::from(dt.clamp(0., 0.5));
        let dt = dt.clamp(0., limit);
        if let Some(elapsed) = self.auto_elapsed {
            let elapsed = elapsed + wall_dt;
            if elapsed >= AUTO_TRACK_SECONDS - 1e-6 {
                self.auto_elapsed = Some((elapsed - AUTO_TRACK_SECONDS).max(0.));
                self.auto_switch(match self.follow {
                    Follow::Orbit => Follow::Center,
                    Follow::Center => Follow::Chase,
                    Follow::Chase => Follow::Orbit,
                });
            } else {
                self.auto_elapsed = Some(elapsed);
                // Approach the next magnification while the current mode is
                // still active, so the perspective switch does not start at
                // the extreme Center zoom.
                if elapsed >= AUTO_TRACK_SECONDS - 0.8 {
                    if self.follow == Follow::Center {
                        self.auto_zoom_target = Some(self.tracking_zoom.unwrap_or(3.));
                    } else if self.follow == Follow::Chase {
                        self.auto_zoom_target = Some(self.orbit_zoom);
                    }
                }
            }
            let target = if self.follow == Follow::Orbit { 0. } else { 1. };
            let k = 1. - (-dt / 0.10).exp();
            self.auto_center_weight += (target - self.auto_center_weight) * k;
            if (self.auto_center_weight - target).abs() < 0.001 {
                self.auto_center_weight = target;
            }
        }
        if let Some(target) = self.auto_zoom_target {
            // Ease in logarithmic zoom space: every interval changes
            // magnification proportionally, without a sudden 1x→64x jump.
            let k = 1. - (-dt / 0.24).exp();
            // Center first, then magnify; otherwise the head can leave the
            // screen during the transition as its residual offset magnifies.
            let k = if self.follow == Follow::Center && self.auto_center_weight < 0.95 {
                0.
            } else {
                k
            };
            self.zoom = (self.zoom.ln() + (target.ln() - self.zoom.ln()) * k).exp();
            if (self.zoom / target - 1.).abs() < 0.001 {
                self.zoom = target;
                self.auto_zoom_target = None;
            }
        }
        // At high magnification use a slower screen-space follow speed;
        // approach it continuously rather than jumping at a mode change.
        let rate = 36. * self.effective_speed() / self.zoom.max(1.).sqrt();
        let k = 1. - (-dt / 0.12).exp();
        let previous = self.phase_rate;
        self.phase_rate += (rate - self.phase_rate) * k;
        self.phase += f64::from(dt) * f64::from(previous + self.phase_rate) * 0.5;
        if self.view == View::Iso && self.follow == Follow::Orbit && can_orbit {
            self.yaw += dt * 0.12;
        }
    }
    // A compact symmetric kernel smooths the camera target in phase space
    // without changing the piecewise-linear fractal or the animated head.
    // The critically damped second-order response preserves camera velocity
    // across discrete corners. No geometry copies, allocations or GPU work.
    fn fractal_sample(&mut self, curve: &Curve, head: Vec3) -> (Vec3, Vec3, f32, f32) {
        let half = f64::from((self.phase_rate * 0.24).clamp(0.35, 18.));
        let a = curve.track(self.phase - half);
        let b = curve.track(self.phase - half * 0.5);
        let d = curve.track(self.phase + half * 0.5);
        let e = curve.track(self.phase + half);
        let target = (a + 4. * b + 6. * head + 4. * d + e) / 16.;
        // At slow user speeds, the camera should not turn harder just
        // because the position kernel covers fewer phase samples.
        let relative = (self.effective_speed() / DEFAULT_SPEED).min(1.);
        let orientation_half = half.max(f64::from(5. * (1. - relative)));
        let (orientation_a, orientation_e) =
            if orientation_half > half && self.follow == Follow::Chase {
                (
                    curve.track(self.phase - orientation_half),
                    curve.track(self.phase + orientation_half),
                )
            } else {
                (a, e)
            };
        let tangent = (orientation_e - orientation_a + 2. * (d - b)) / 3.;
        let span = orientation_a.distance(b)
            + b.distance(head)
            + head.distance(d)
            + d.distance(orientation_e);
        let confidence = (tangent.length() / span.max(1e-6)).clamp(0., 1.);
        let (mut pose, dt) = if let Some(prev) = self.fractal_pose {
            let elapsed = (self.phase - prev.phase) as f32 / self.phase_rate.max(0.01);
            if elapsed >= 0. && elapsed <= 0.25 {
                (prev, elapsed)
            } else {
                (
                    FractalPose {
                        phase: self.phase,
                        position: target,
                        velocity: Vec3::ZERO,
                        angular_velocity: Vec3::ZERO,
                    },
                    0.,
                )
            }
        } else {
            (
                FractalPose {
                    phase: self.phase,
                    position: target,
                    velocity: Vec3::ZERO,
                    angular_velocity: Vec3::ZERO,
                },
                0.,
            )
        };
        // Closed-form critical damping step for a constant target over dt.
        // This is stable at arbitrary display refresh and occasional stalls.
        if dt > 0. {
            let omega = 10.;
            let displacement = pose.position - target;
            let impulse = (pose.velocity + omega * displacement) * dt;
            let decay = (-omega * dt).exp();
            pose.position = target + (displacement + impulse) * decay;
            pose.velocity = (pose.velocity - omega * impulse) * decay;
        }
        pose.phase = self.phase;
        // A smooth radial soft limit keeps the real head visible even at
        // high zoom. In Chase its forward separation remains > 0.98.
        let radius = if self.follow == Follow::Chase {
            (0.90 / self.zoom).min(0.32)
        } else {
            0.90 / self.zoom
        };
        let offset = pose.position - head;
        let bounded = head + offset / (1. + offset.length_squared() / (radius * radius)).sqrt();
        self.fractal_pose = Some(pose);
        (bounded, tangent, confidence, dt)
    }

    pub fn scene_center_target(&mut self, curve: &Curve, head: Vec3) -> Vec3 {
        if curve.fractal && self.follow != Follow::Chase {
            if self.follow == Follow::Center
                || (self.auto_tracking() && self.auto_center_weight > 0.)
            {
                let (position, _, _, _) = self.fractal_sample(curve, head);
                return self.center_target(position);
            }
            self.fractal_pose = None;
        }
        self.center_target(head)
    }

    // At very low motion the existing Chase orientation is already gentle.
    // Blend in new steering over a continuous speed interval; the 0.1x user
    // setting must not select a gratuitously different expensive viewpoint.
    fn fractal_steering_weight(&self) -> f32 {
        let t = ((self.speed() - 0.15) / (DEFAULT_SPEED - 0.15)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }

    fn fractal_basis(&mut self, curve: &Curve) -> Basis {
        let head = curve.track(self.phase);
        let (position, tangent, confidence, dt) = self.fractal_sample(curve, head);
        let fallback = self.chase.map(|(_, b)| b.forward).unwrap_or(Vec3::Z);
        let target = unit(tangent, fallback);
        let weight = self.fractal_steering_weight();
        let original_target = if weight < 1. {
            unit(
                curve.track(self.phase + 5.) - curve.track(self.phase - 5.),
                fallback,
            )
        } else {
            target
        };
        if weight == 0. {
            if let Some((old_phase, mut prev)) = self.chase {
                if self.phase <= old_phase {
                    prev.eye = position - prev.forward * 1.3;
                    self.chase = Some((self.phase, prev));
                    return prev;
                }
            }
        }
        let mut b = if let Some((old_phase, prev)) = self.chase {
            let angle = prev.forward.dot(target).clamp(-1., 1.).acos();
            let axis = unit(prev.forward.cross(target), prev.vertical);
            // At a reversal or an almost closed local path, the tangent can
            // be ambiguous. Coast/decelerate instead of snapping to it.
            let relative = (self.effective_speed() / DEFAULT_SPEED).min(1.);
            let speed_weight = relative * relative.sqrt();
            let desired = axis * (angle / 0.40).min(0.90) * confidence * speed_weight;
            let pose = self.fractal_pose.as_mut().expect("fractal camera pose");
            let blend = 1. - (-dt / 0.18).exp();
            pose.angular_velocity = pose.angular_velocity.lerp(desired, blend);
            let magnitude = pose.angular_velocity.length();
            let axis = unit(pose.angular_velocity, prev.vertical);
            let steering = Quat::from_axis_angle(axis, magnitude * dt);
            let rotation = if weight < 1. {
                let delta = (self.phase - old_phase) as f32;
                let original = if delta > 0. {
                    let angle = prev.forward.dot(original_target).clamp(-1., 1.).acos();
                    let axis = unit(prev.forward.cross(original_target), prev.vertical);
                    let turn = (angle * (1. - (-delta / 4.).exp())).min(delta * 0.035);
                    Quat::from_axis_angle(axis, turn)
                } else {
                    Quat::IDENTITY
                };
                if weight == 0. {
                    original
                } else {
                    original.slerp(steering, weight)
                }
            } else {
                steering
            };
            let forward = unit(rotation * prev.forward, prev.forward);
            let vertical0 = rotation * prev.vertical;
            let right = unit(forward.cross(vertical0), prev.right);
            Basis {
                right,
                vertical: unit(right.cross(forward), prev.vertical),
                forward,
                eye: Vec3::ZERO,
            }
        } else {
            let initial = if weight == 0. {
                original_target
            } else if weight == 1. {
                target
            } else {
                unit(original_target.lerp(target, weight), original_target)
            };
            let reference = if initial.y.abs() > 0.94 {
                Vec3::Z
            } else {
                Vec3::Y
            };
            let right = unit(initial.cross(reference), Vec3::X);
            Basis {
                right,
                vertical: unit(right.cross(initial), Vec3::Y),
                forward: initial,
                eye: Vec3::ZERO,
            }
        };
        b.eye = position - b.forward * 1.3;
        self.chase = Some((self.phase, b));
        b
    }

    pub fn basis(&mut self, curve: &Curve) -> Basis {
        if curve.fractal {
            return self.fractal_basis(curve);
        }
        let target = unit(
            curve.track(self.phase + 5.) - curve.track(self.phase - 5.),
            self.chase.map(|(_, b)| b.forward).unwrap_or(Vec3::Z),
        );
        let mut b = if let Some((old_phase, prev)) = self.chase {
            let delta = (self.phase - old_phase) as f32;
            if delta > 0. {
                let angle = prev.forward.dot(target).clamp(-1., 1.).acos();
                let axis = unit(prev.forward.cross(target), prev.vertical);
                let turn = (angle * (1. - (-delta / 4.).exp())).min(delta * 0.035);
                let rotation = Quat::from_axis_angle(axis, turn);
                let forward = unit(rotation * prev.forward, prev.forward);
                let vertical0 = rotation * prev.vertical;
                let right = unit(forward.cross(vertical0), prev.right);
                Basis {
                    right,
                    vertical: unit(right.cross(forward), prev.vertical),
                    forward,
                    eye: Vec3::ZERO,
                }
            } else {
                prev
            }
        } else {
            let reference = if target.y.abs() > 0.94 {
                Vec3::Z
            } else {
                Vec3::Y
            };
            let right = unit(target.cross(reference), Vec3::X);
            Basis {
                right,
                vertical: unit(right.cross(target), Vec3::Y),
                forward: target,
                eye: Vec3::ZERO,
            }
        };
        // Follow behind the point with the already smoothed orientation.
        // A world-space vertical offset was magnified by the perspective zoom,
        // driving the head outside the viewport at 16x.
        b.eye = curve.track(self.phase) - b.forward * 1.3;
        self.chase = Some((self.phase, b));
        b
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::{builtin_formulas, compile};
    #[test]
    fn fractal_camera_pose_is_bounded_and_does_not_change_phase() {
        for formula in builtin_formulas()
            .unwrap()
            .into_iter()
            .filter(|f| f.fractal.is_some())
        {
            let curve = compile(&formula).unwrap();
            let mut reference = curve.clone();
            reference.fractal = false; // same geometry, original camera only
            for hz in [30., 60., 100.] {
                for (follow, zoom) in [
                    (Follow::Center, 1.),
                    (Follow::Center, 3.7),
                    (Follow::Chase, 1.),
                    (Follow::Chase, 3.7),
                    (Follow::Chase, MAX_ZOOM),
                ] {
                    let mut old = Camera::default();
                    let mut new = Camera::default();
                    for c in [&mut old, &mut new] {
                        c.set_follow(follow);
                        c.capture_zoom(zoom);
                        c.phase = 719.;
                    }
                    for _ in 0..(hz * 3.) as usize {
                        old.advance(1. / hz, true);
                        new.advance(1. / hz, true);
                        assert_eq!(old.phase, new.phase);
                        let head = curve.track(new.phase);
                        assert_eq!(head, reference.track(old.phase));
                        if follow == Follow::Center {
                            let position = new.scene_center_target(&curve, head);
                            assert!(position.is_finite());
                            assert!(position.distance(head) * zoom <= 0.90001);
                        } else {
                            let b = new.basis(&curve);
                            let delta = head - b.eye;
                            assert!(b.eye.is_finite() && b.forward.is_finite());
                            assert!(b.right.dot(b.forward).abs() < 1e-5);
                            assert!(delta.dot(b.forward) >= 0.98);
                            let screen = Vec3::new(delta.dot(b.right), delta.dot(b.vertical), 0.);
                            assert!(screen.length() / delta.dot(b.forward) * zoom / 7.3 <= 0.13);
                            let angular = new.fractal_pose.unwrap().angular_velocity.length();
                            assert!(angular <= 0.90001);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn slow_fractal_chase_keeps_original_orientation_and_blends_smoothly() {
        for formula in builtin_formulas()
            .unwrap()
            .into_iter()
            .filter(|f| f.fractal.is_some())
        {
            let curve = compile(&formula).unwrap();
            let mut reference = curve.clone();
            reference.fractal = false;
            let mut old = Camera::default();
            let mut new = Camera::default();
            for c in [&mut old, &mut new] {
                c.set_follow(Follow::Chase);
                c.initialize_speed(0.1);
                c.phase = 719.;
            }
            for _ in 0..180 {
                old.advance(1. / 60., false);
                new.advance(1. / 60., false);
                let a = old.basis(&reference);
                let b = new.basis(&curve);
                assert_eq!(a.forward, b.forward);
                assert_eq!(a.right, b.right);
                assert_eq!(a.vertical, b.vertical);
            }
        }
        let mut c = Camera::default();
        let mut previous = 0.;
        for i in 0..=50 {
            c.set_speed(0.1 + i as f32 / 100.);
            let weight = c.fractal_steering_weight();
            assert!(weight >= previous && weight - previous < 0.04);
            previous = weight;
        }
        assert_eq!(previous, 1.);
    }

    #[test]
    fn emit_fractal_camera_probe_when_requested() {
        let Some(path) = std::env::var_os("MATHSAVER_FRACTAL_CAMERA_PROBE") else {
            return;
        };
        use std::{
            fs::File,
            io::{BufWriter, Write},
        };
        let mut out = BufWriter::new(File::create(path).unwrap());
        writeln!(out, "variant,formula,mode,hz,start,speed,frame,follow,phase,zoom,hx,hy,hz0,cx,cy,cz,fx,fy,fz,offset,depth").unwrap();
        for formula in builtin_formulas()
            .unwrap()
            .into_iter()
            .filter(|f| f.fractal.is_some())
        {
            let original = compile(&formula).unwrap();
            let default_zoom = if formula.name.to_lowercase().contains("koch") {
                1.
            } else {
                3.7
            };
            for variant in ["before", "after"] {
                let mut curve = original.clone();
                curve.fractal = variant == "after";
                for hz in [30., 60., 100.] {
                    for start in [340., 719.] {
                        for speed in [0.1, 0.6, 2.] {
                            for (label, mode, auto) in [
                                ("orbit", Follow::Orbit, false),
                                ("center", Follow::Center, false),
                                ("chase", Follow::Chase, false),
                                ("auto", Follow::Orbit, true),
                            ] {
                                let mut c = Camera::default();
                                c.set_tracking_zoom(Some(default_zoom));
                                c.set_follow(mode);
                                c.initialize_speed(speed);
                                c.phase = start;
                                if auto {
                                    c.enable_auto_tracking_from_current();
                                }
                                for frame in 0..=((if auto { 16. } else { 3. }) * hz) as usize {
                                    if frame > 0 {
                                        c.advance(1. / hz, true);
                                    }
                                    let head = curve.track(c.phase);
                                    let (position, forward, offset, depth) =
                                        if c.follow == Follow::Chase {
                                            let b = c.basis(&curve);
                                            let delta = head - b.eye;
                                            let depth = delta.dot(b.forward);
                                            let offset = Vec3::new(
                                                delta.dot(b.right),
                                                delta.dot(b.vertical),
                                                0.,
                                            )
                                            .length()
                                                / depth
                                                * c.zoom
                                                / 7.3;
                                            (b.eye, b.forward, offset, depth)
                                        } else {
                                            let center = c.scene_center_target(&curve, head);
                                            let offset = (center - head).length() * c.zoom / 7.3;
                                            (center, Vec3::Z, offset, 1.)
                                        };
                                    writeln!(out, "{variant},{},{label},{hz},{start},{speed},{frame},{:?},{:.9},{:.6},{:.7},{:.7},{:.7},{:.7},{:.7},{:.7},{:.7},{:.7},{:.7},{:.7},{:.7}",
                                        formula.name, c.follow, c.phase, c.zoom, head.x, head.y, head.z,
                                        position.x,position.y,position.z, forward.x,forward.y,forward.z,offset,depth).unwrap();
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn emit_geometry_probe_receipts_when_requested() {
        let Some(path) = std::env::var_os("MATHSAVER_PROBE_OUT") else {
            return;
        };
        use std::{
            fs::File,
            io::{BufWriter, Write},
        };
        let mut out = BufWriter::new(File::create(path).unwrap());
        writeln!(out, "scenario,frame,id,q,x,y,nx,ny,z").unwrap();
        let formulas = builtin_formulas().unwrap();
        for (scenario, name, start, follow, zoom) in [
            ("trefoil_normal", "Trefoil", 220., Follow::Orbit, 1.),
            ("tree_chase1", "Christmas tree", 220., Follow::Chase, 1.),
            (
                "tree_chase16",
                "Christmas tree",
                348.421,
                Follow::Chase,
                16.,
            ),
            ("tree_center16", "Christmas tree", 220., Follow::Center, 16.),
            ("tree_turn16", "Christmas tree", 719.5, Follow::Center, 16.),
        ] {
            let curve = compile(formulas.iter().find(|f| f.name == name).unwrap()).unwrap();
            let mut camera = Camera::default();
            if follow != Follow::Orbit {
                camera.set_follow(follow);
            }
            camera.zoom = zoom;
            camera.phase = start;
            let mut visible_ids = Vec::new();
            for frame in 0..120 {
                if frame > 0 {
                    camera.advance(1. / 60., false);
                }
                let basis = if follow == Follow::Chase {
                    Some(camera.basis(&curve))
                } else {
                    None
                };
                let target = if follow == Follow::Center {
                    curve.track(camera.phase)
                } else {
                    Vec3::ZERO
                };
                let project = |world: Vec3| -> Option<(f32, f32, f32)> {
                    let v = if let Some(b) = basis {
                        let p = world - b.eye;
                        Vec3::new(p.dot(b.right), p.dot(b.vertical), p.dot(b.forward))
                    } else {
                        let p = world - target;
                        let a = camera.yaw;
                        let b = camera.pitch;
                        let x = a.cos() * p.x + a.sin() * p.z;
                        let z = -a.sin() * p.x + a.cos() * p.z;
                        Vec3::new(x, b.cos() * p.y - b.sin() * z, b.sin() * p.y + b.cos() * z)
                    };
                    if follow == Follow::Chase && v.z < 0.92 {
                        return None;
                    }
                    let scale = 360. * zoom / (2. * 3.65)
                        * if follow == Follow::Chase {
                            1. / v.z
                        } else {
                            1.
                        };
                    Some((320. + v.x * scale, 180. - v.y * scale, v.z))
                };
                let ids: Vec<usize> = if frame == 0 {
                    (0..4800).collect()
                } else {
                    visible_ids.clone()
                };
                for id in ids {
                    let q = start - 9900. + id as f64 * 2.;
                    let Some((x, y, z)) = project(curve.track(q)) else {
                        continue;
                    };
                    if !(8. ..632.).contains(&x) || !(8. ..352.).contains(&y) {
                        continue;
                    }
                    // Exclude the moving nucleus and the fade control's UI region.
                    if follow != Follow::Orbit && (x - 320.).hypot(y - 180.) < 65. {
                        continue;
                    }
                    if x < 65. && y > 310. {
                        continue;
                    }
                    let Some((ax, ay, _)) = project(curve.track(q - 0.03)) else {
                        continue;
                    };
                    let Some((bx, by, _)) = project(curve.track(q + 0.03)) else {
                        continue;
                    };
                    let dx = bx - ax;
                    let dy = by - ay;
                    let length = dx.hypot(dy);
                    if length < 0.002 {
                        continue;
                    }
                    if frame == 0 {
                        visible_ids.push(id);
                    }
                    writeln!(
                        out,
                        "{scenario},{frame},{id},{q:.6},{x:.5},{y:.5},{:.5},{:.5},{z:.5}",
                        -dy / length,
                        dx / length
                    )
                    .unwrap();
                }
            }
        }
    }
    #[test]
    fn christmas_xy_is_rotated_consistently_without_affecting_other_views() {
        let formulas = crate::curve::builtin_formulas().unwrap();
        let tree = crate::curve::compile(
            formulas
                .iter()
                .find(|f| f.name == "Christmas tree")
                .unwrap(),
        )
        .unwrap();
        let ordinary = crate::curve::compile(&formulas[0]).unwrap();
        let p = Vec3::new(1., -2., 3.);
        assert_eq!(View::Xy.project_for_curve(p, &tree), Vec3::new(1., 2., -3.));
        assert_eq!(View::Xy.shader_index(&tree), 4);
        assert_eq!(View::Xy.project_for_curve(p, &ordinary), p);
        assert_eq!(View::Xy.shader_index(&ordinary), View::Xy as u32);
        for view in [View::Iso, View::Xz, View::Yz] {
            assert_eq!(view.project_for_curve(p, &tree), view.project(p));
            assert_eq!(view.shader_index(&tree), view as u32);
        }
    }
    #[test]
    fn speed_is_clamped_and_wall_clock_based() {
        let mut a = Camera::default();
        let mut b = Camera::default();
        let start = a.phase;
        assert_eq!(a.speed(), DEFAULT_SPEED);
        for _ in 0..60 {
            a.advance(1. / 60., true);
        }
        for _ in 0..30 {
            b.advance(1. / 30., true);
        }
        assert!((a.phase - b.phase).abs() < 0.001);
        assert!((a.phase - start - 21.6).abs() < 0.001);
        a.set_speed(2.5);
        assert_eq!(a.speed(), 2.);
        let prev = a.phase;
        a.advance(1. / 60., true);
        assert!(a.phase - prev < 0.6); // smooth acceleration, no instantaneous jump
        a.set_speed(f32::NAN);
        assert_eq!(a.speed(), DEFAULT_SPEED);
        a.set_speed(0.1);
        assert_eq!(a.speed(), MIN_SPEED);
        a.set_follow(Follow::Center);
        assert!((a.phase_rate - 36. * 0.05 / MAX_ZOOM.sqrt()).abs() < 0.001);
    }
    #[test]
    fn minimum_speed_halves_elapsed_motion_without_changing_slider_value() {
        for follow in [Follow::Orbit, Follow::Center, Follow::Chase] {
            let mut camera = Camera::default();
            camera.initialize_speed(MIN_SPEED);
            camera.set_follow(follow);
            let start = camera.phase;
            for _ in 0..60 {
                camera.advance(1. / 60., false);
            }
            assert_eq!(camera.speed(), MIN_SPEED);
            assert!((camera.effective_speed() - 0.05).abs() < 1e-6);
            let expected = 36. * 0.05 / camera.zoom.max(1.).sqrt();
            assert!((camera.phase - start - f64::from(expected)).abs() < 0.001);
        }
        let mut camera = Camera::default();
        let mut previous = 0.;
        for i in 0..=190 {
            let speed = MIN_SPEED + i as f32 * 0.01;
            camera.set_speed(speed);
            let effective = camera.effective_speed();
            assert!(effective > previous);
            if speed >= DEFAULT_SPEED {
                assert_eq!(effective, camera.speed());
            }
            previous = effective;
        }
    }
    #[test]
    fn auto_tracking_is_a_fourth_control_state_and_rotates_every_five_seconds() {
        let mut c = Camera::default();
        c.cycle_control();
        assert_eq!(c.follow, Follow::Center);
        c.cycle_control();
        assert_eq!(c.follow, Follow::Chase);
        c.cycle_control();
        assert!(c.auto_tracking());
        assert_eq!(c.follow, Follow::Orbit);
        for expected in [Follow::Center, Follow::Chase, Follow::Orbit] {
            let previous = c.follow;
            for _ in 0..299 {
                c.advance(1. / 60., false);
                assert_eq!(c.follow, previous);
            }
            let zoom = c.zoom;
            let phase = c.phase;
            let head = Vec3::new(1., 2., 3.);
            let target = c.center_target(head);
            c.advance(1. / 60., false);
            assert_eq!(c.follow, expected);
            assert!(c.zoom / zoom < 1.4 && zoom / c.zoom < 1.4);
            assert!(c.phase >= phase && c.phase - phase < 1.);
            assert!(c.center_target(head).distance(target) < head.length() * 0.2);
        }
        c.cycle_control();
        assert!(!c.auto_tracking());
        assert_eq!(c.follow, Follow::Orbit);
        c.enable_auto_tracking();
        c.choose_projection(View::Xy);
        assert!(!c.auto_tracking());
    }
    #[test]
    fn camera_cycle_and_projection() {
        let mut c = Camera::default();
        c.zoom = 2.;
        c.yaw = 0.4;
        c.cycle();
        assert_eq!(c.follow, Follow::Center);
        assert_eq!(c.zoom, MAX_ZOOM);
        let y = c.yaw;
        c.advance(0.08, true);
        assert_eq!(c.yaw, y);
        c.choose_projection(View::Xy);
        assert_eq!(c.view, View::Xy);
        assert_eq!(c.follow, Follow::Center);
        c.cycle();
        assert_eq!(c.follow, Follow::Chase);
        assert_eq!(c.view, View::Iso);
        c.cycle();
        assert_eq!(c.zoom, 2.);
        assert_eq!(c.follow, Follow::Orbit);
        c.choose_projection(View::Yz);
        assert_eq!(c.side_view(View::Yz), View::Iso);
        c.choose_projection(View::Yz);
        assert_eq!(c.view, View::Iso);
    }
    #[test]
    fn zoom_limits_and_follow_restore_orbit_zoom() {
        let mut c = Camera::default();
        c.change_zoom(100.);
        assert_eq!(c.zoom, MAX_ZOOM);
        c.change_zoom(0.0001);
        assert_eq!(c.zoom, 0.25);
        c.change_zoom(8.);
        assert_eq!(c.zoom, 2.);
        c.set_follow(Follow::Center);
        assert_eq!(c.zoom, MAX_ZOOM);
        c.set_follow(Follow::Orbit);
        assert_eq!(c.zoom, 2.);
    }
    #[test]
    fn tracking_frames_keep_a_smooth_center_and_phase_through_open_and_closed_seams() {
        for formula in builtin_formulas().unwrap() {
            let curve = compile(&formula).unwrap();
            let mut c = Camera::default();
            c.set_follow(Follow::Center);
            c.phase = 719.;
            let mut previous = curve.track(c.phase);
            let mut last_delta = Vec3::ZERO;
            for i in 0..3000 {
                let phase = c.phase;
                c.advance(1. / 60., true);
                let current = curve.track(c.phase);
                let delta = current - previous;
                assert!(current.is_finite() && delta.is_finite());
                assert!(c.phase >= phase && c.phase - phase <= 0.61);
                if let Some(n) = curve.recurrence_steps {
                    // A discrete recurrence has genuine corners. Its display interpolates
                    // only between successive points, never splines through an iterate.
                    let max_edge = curve
                        .points
                        .windows(2)
                        .map(|p| p[0].distance(p[1]))
                        .fold(0., f32::max);
                    let bound = max_edge * (c.phase - phase) as f32 * n as f32 / 720.;
                    assert!(delta.length() <= bound + 0.001, "{}", formula.name);
                } else if i > 0 {
                    assert!((delta - last_delta).length() < 0.12, "{}", formula.name);
                }
                previous = current;
                last_delta = delta;
            }
        }
    }
    #[test]
    fn tracking_phase_keeps_subframe_precision_after_long_uptime() {
        let mut c = Camera::default();
        c.phase = 10_000_000.;
        c.set_follow(Follow::Center);
        let mut p = c.phase;
        for _ in 0..120 {
            c.advance(1. / 60., true);
            assert!(
                (c.phase - p - f64::from(36. * DEFAULT_SPEED / MAX_ZOOM.sqrt() / 60.)).abs()
                    < 0.001
            );
            p = c.phase;
        }
    }
    #[test]
    fn chase_head_has_constant_camera_coordinates_through_seams_and_stalls() {
        for formula in builtin_formulas().unwrap() {
            let curve = compile(&formula).unwrap();
            let mut c = Camera::default();
            c.set_follow(Follow::Chase);
            for start in [719., 1439., 10_000_000.] {
                c.phase = start;
                c.curve_changed();
                for i in 0..180 {
                    let before = c.phase;
                    c.advance(if i == 80 { 0.25 } else { 1. / 60. }, true);
                    assert!(c.phase - before < 0.75);
                    let b = c.basis(&curve);
                    let v = curve.track(c.phase) - b.eye;
                    if curve.fractal {
                        assert!(v.dot(b.right).abs() <= 0.32);
                        assert!(v.dot(b.vertical).abs() <= 0.32);
                        assert!((0.98..=1.62).contains(&v.dot(b.forward)));
                    } else {
                        assert!(v.dot(b.right).abs() < 2e-5);
                        assert!(v.dot(b.vertical).abs() < 2e-5);
                        assert!((v.dot(b.forward) - 1.3).abs() < 2e-5);
                    }
                }
            }
        }
    }
    #[test]
    fn tracking_head_stays_at_screen_center_for_all_curves_zooms_and_views() {
        for formula in builtin_formulas().unwrap() {
            let curve = compile(&formula).unwrap();
            let mut c = Camera::default();
            for mode in [Follow::Center, Follow::Chase] {
                c.set_follow(mode);
                for start in [0., 719., 1439., 10_000_000.] {
                    c.phase = start;
                    c.curve_changed();
                    for i in 0..112 {
                        c.change_zoom(if i % 2 == 0 { 1.15 } else { 1. / 1.15 });
                        if i % 16 == 0 {
                            c.zoom = [0.25, 1., 3., 8., 16., 32., MAX_ZOOM][i / 16];
                        }
                        c.advance(1. / 60., false);
                        let head = curve.track(c.phase);
                        let (x, y, z) = if mode == Follow::Chase {
                            let b = c.basis(&curve);
                            let delta = head - b.eye;
                            (
                                delta.dot(b.right),
                                delta.dot(b.vertical),
                                delta.dot(b.forward),
                            )
                        } else {
                            let view = View::SIDES[i % 3];
                            let target = c.scene_center_target(&curve, head);
                            let delta = view.project_for_curve(head - target, &curve);
                            (delta.x, delta.y, 1.)
                        };
                        for (w, h) in [(1280., 720.), (3440., 1440.), (720., 1280.)] {
                            let span = f32::min(w, h);
                            let px = w * 0.5 + x / z * span * c.zoom / 7.3;
                            let py = h * 0.5 - y / z * span * c.zoom / 7.3;
                            let margin = if curve.fractal { span * 0.13 } else { 0.05 };
                            assert!(
                                (px - w / 2.).abs() < margin && (py - h / 2.).abs() < margin,
                                "{} {:?} x{} at phase {}",
                                formula.name,
                                mode,
                                c.zoom,
                                c.phase
                            );
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn chase_is_finite_and_smooth() {
        let curve = compile(&builtin_formulas().unwrap()[0]).unwrap();
        let mut c = Camera::default();
        c.set_follow(Follow::Chase);
        let mut prev = c.basis(&curve);
        for _ in 0..1000 {
            c.advance(1. / 30., true);
            let b = c.basis(&curve);
            assert!(b.right.is_finite() && b.forward.is_finite() && b.eye.is_finite());
            assert!(prev.forward.dot(b.forward) > 0.99);
            assert!(b.right.dot(b.forward).abs() < 1e-5);
            let dir = curve.track(c.phase) - b.eye;
            assert!(dir.dot(b.forward) > 1.2);
            prev = b;
        }
    }
}
