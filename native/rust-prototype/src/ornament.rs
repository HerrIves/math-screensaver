//! Bounded, exact self-similar spatial shell geometry for the canonical Silk Spiral.
use glam::Vec3;
use std::f32::consts::PI;

pub(crate) const MAX_VERTICES: usize = 16_000;
pub(crate) const MAX_INDICES: usize = 80_000;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Vertex {
    pub(crate) position: [f32; 3],
    pub(crate) normal: [f32; 3],
    pub(crate) uv: [f32; 3],
}
#[derive(Clone, Debug)]
pub(crate) struct Part {
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) min: Vec3,
    pub(crate) max: Vec3,
}
#[derive(Clone, Debug)]
pub(crate) struct Mesh {
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u16>,
    pub(crate) parts: Vec<Part>,
    pub(crate) center: Vec3,
    pub(crate) route: Vec<Vec3>,
    pub(crate) depth_scales: Vec<f32>,
    pub(crate) detail_scales: Vec<f32>,
}

#[derive(Clone, Copy)]
struct Frame {
    center: Vec3,
    u: Vec3,
    v: Vec3,
    w: Vec3,
    scale: f32,
    angle: f32,
}
impl Frame {
    fn radial(self, t: f32) -> Vec3 {
        let (s, c) = (t + self.angle).sin_cos();
        c * self.u + s * self.v
    }
    fn tangent(self, t: f32) -> Vec3 {
        let (s, c) = (t + self.angle).sin_cos();
        -s * self.u + c * self.v
    }
    fn radius(self, t: f32) -> f32 {
        self.scale * 0.865_f32.powf(t)
    }
    fn position(self, t: f32, u: f32) -> Vec3 {
        let r = self.radius(t);
        let cross = (1. - u * u).max(0.).sqrt();
        let ridge = 0.007 * (13. * t + u * 4.).cos();
        self.center
            + r * (1. + 0.48 * u) * self.radial(t)
            + (r * (0.26 * cross - 0.14 * u + ridge)
                + self.scale * (0.44 * (t * 0.38).sin() + 0.06 * t))
                * self.w
    }
    fn child(self, t: f32) -> Self {
        let radial = self.radial(t);
        let tangent = self.tangent(t);
        let tilt = 0.45 + 0.18 * (t * 1.1).sin();
        let (s, c) = tilt.sin_cos();
        let u = radial * c + self.w * s;
        let r = self.radius(t);
        Self {
            center: self.center
                + radial * (1.48 * r)
                + self.w * (0.36 * r + self.scale * (0.44 * (t * 0.38).sin() + 0.06 * t)),
            u,
            v: tangent,
            w: u.cross(tangent) * self.u.cross(self.v).dot(self.w).signum(),
            scale: 0.18 * r,
            angle: -1.,
        }
    }
}

pub(crate) fn build(mid: Vec3, normalization: f32) -> Mesh {
    const END: f32 = 5.2 * PI;
    fn append(mesh: &mut Mesh, frame: Frame, level: usize, on_route: bool, mid: Vec3, norm: f32) {
        const END: f32 = 5.2 * PI;
        let (n, m, children) = match (level, on_route) {
            (0, _) => (128, 14, 24),
            (1, true) => (120, 14, 3),
            (2, true) => (120, 12, 0),
            (1, false) => (30, 6, 3),
            _ => (12, 4, 0),
        };
        let start = mesh.vertices.len() as u16;
        // Sample the rolled strip with an eased transverse parameter. Exact
        // mathematical cross section remains curved, with higher resolution at
        // the exposed outer lip rather than a rectangular card.
        for i in 0..=n {
            let t = END * i as f32 / n as f32;
            for j in 0..=m {
                let a = PI * j as f32 / m as f32;
                let u = -0.999 * a.cos();
                let p = frame.position(t, u);
                let dt = frame.position(t + 0.001, u) - frame.position(t - 0.001, u);
                let du = frame.position(t, (u + 0.001).min(1.))
                    - frame.position(t, (u - 0.001).max(-1.));
                let normal = du.cross(dt).normalize_or_zero();
                mesh.vertices.push(Vertex {
                    position: ((p - mid) * norm).to_array(),
                    normal: normal.to_array(),
                    uv: [t, u, frame.scale],
                });
            }
        }
        let stride = (m + 1) as u16;
        // Spatially coherent strips permit conservative exact frustum culling
        // at close magnification; no regenerated geometry or per-frame upload.
        for first in (0..n as u16).step_by(16) {
            let end = (first + 16).min(n as u16);
            let index_start = mesh.indices.len() as u32;
            for i in first..end {
                for j in 0..m as u16 {
                    let v = start + i * stride + j;
                    mesh.indices
                        .extend([v, v + stride, v + stride + 1, v, v + stride + 1, v + 1]);
                }
            }
            let begin = start as usize + first as usize * stride as usize;
            let finish = start as usize + (end as usize + 1) * stride as usize;
            let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for v in &mesh.vertices[begin..finish] {
                let p = Vec3::from_array(v.position);
                min = min.min(p);
                max = max.max(p);
            }
            mesh.parts.push(Part {
                start: index_start,
                end: mesh.indices.len() as u32,
                min,
                max,
            });
        }
        for k in 0..children {
            let t = 0.2 + (END - 1.2) * k as f32 / children as f32;
            append(
                mesh,
                frame.child(t),
                level + 1,
                on_route && ((level == 0 && k == 4) || (level == 1 && k == 1)),
                mid,
                norm,
            );
        }
    }
    let mut mesh = Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        parts: Vec::new(),
        center: -mid * normalization,
        route: Vec::new(),
        depth_scales: Vec::new(),
        detail_scales: Vec::new(),
    };
    let root = Frame {
        center: Vec3::ZERO,
        u: Vec3::X,
        v: Vec3::Y,
        w: -Vec3::Z,
        scale: 1.,
        angle: 0.,
    };
    append(&mut mesh, root, 0, true, mid, normalization);
    // Route enters a real child and grandchild already present in the mesh.
    // Exactly the same affine transformations and rolled-strip parameter
    // are used for their geometry and moving point. No jump or synthetic
    // image zoom: each connector has a continuous cubic tangent and a
    // smoothly varying logarithmic local scale.
    let t0 = 0.2 + (END - 1.2) * 4. / 24.;
    let child = root.child(t0);
    let t1 = 0.2 + (END - 1.2) / 3.;
    let grandchild = child.child(t1);
    let push = |mesh: &mut Mesh, p: Vec3, r: f32, detail: f32| {
        mesh.route.push((p - mid) * normalization);
        mesh.depth_scales.push(r.max(1e-5));
        mesh.detail_scales.push(detail);
    };
    let path = |mesh: &mut Mesh, frame: Frame, limit: f32, n: usize, skip_first: bool| {
        for i in usize::from(skip_first)..=n {
            let t = limit * i as f32 / n as f32;
            push(mesh, frame.position(t, 0.92), frame.radius(t), frame.scale);
        }
    };
    let join = |mesh: &mut Mesh, from: Frame, t: f32, to: Frame, n: usize| {
        let a = from.position(t, 0.92);
        let b = to.position(0., 0.92);
        let length = a.distance(b);
        let ta =
            (from.position(t + 0.001, 0.92) - from.position(t - 0.001, 0.92)).normalize_or_zero();
        let tb = (to.position(0.001, 0.92) - to.position(-0.001, 0.92)).normalize_or_zero();
        let c = a + ta * length * 0.34;
        let d = b - tb * length * 0.34;
        let sa = from.radius(t);
        let sb = to.radius(0.);
        for i in 1..=n {
            let u = i as f32 / n as f32;
            let v = 1. - u;
            let p = a * v * v * v + c * 3. * v * v * u + d * 3. * v * u * u + b * u * u * u;
            let ease = u * u * (3. - 2. * u);
            let scale = sa * (sb / sa).powf(ease);
            push(
                mesh,
                p,
                scale,
                from.scale * (to.scale / from.scale).powf(ease),
            );
        }
    };
    path(&mut mesh, root, t0, 704, false);
    join(&mut mesh, root, t0, child, 128);
    path(&mut mesh, child, t1, 544, true);
    join(&mut mesh, child, t1, grandchild, 128);
    path(&mut mesh, grandchild, END, 544, true);
    assert_eq!(mesh.route.len(), 2049);
    // Ease reversal at the two finite endpoints, retaining exact route and
    // scale correspondence by interpolating adjacent samples on the path.
    for i in (1..48).rev() {
        let x = i as f32 / 48.;
        let q = x * x * (2. - x) * 48.;
        let j = q.floor() as usize;
        mesh.route[i] = mesh.route[j].lerp(mesh.route[j + 1], q - j as f32);
        mesh.depth_scales[i] = mesh.depth_scales[j] * (1. - (q - j as f32))
            + mesh.depth_scales[j + 1] * (q - j as f32);
    }
    for i in (1..48).rev() {
        let x = i as f32 / 48.;
        let q = 2048. - x * x * (2. - x) * 48.;
        let j = q.floor() as usize;
        let index = 2048 - i;
        mesh.route[index] = mesh.route[j].lerp(mesh.route[j + 1], q - j as f32);
        mesh.depth_scales[index] = mesh.depth_scales[j] * (1. - (q - j as f32))
            + mesh.depth_scales[j + 1] * (q - j as f32);
    }
    debug_assert!(END > 0.);
    assert!(mesh.vertices.len() <= MAX_VERTICES);
    assert!(mesh.indices.len() <= MAX_INDICES);
    mesh
}
