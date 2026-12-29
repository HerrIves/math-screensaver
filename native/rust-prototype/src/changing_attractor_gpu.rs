use super::{Palette, Viewport, DEPTH};
use crate::{
    camera::{Camera, Follow, View},
    curve::{
        changing_attractor::{History, COUNT},
        Curve,
    },
};
use glam::{Mat3, Quat, Vec3};
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Parameters {
    right: [f32; 4],
    up: [f32; 4],
    back: [f32; 4],
    focus: [f32; 4],
    viewport: [f32; 4],
    tint: [f32; 4],
    head: [f32; 4],
}
#[derive(Clone, Copy)]
struct Pose {
    orientation: Quat,
    focus: Vec3,
    zoom: f32,
}
fn pose(camera: &Camera, history: &History) -> Pose {
    let orbit =
        (0.95 + history.serial as f64 / 36_000. * 0.05625).rem_euclid(std::f64::consts::TAU);
    let (a, b) = (
        orbit as f32
            + camera.yaw
            + if camera.follow == Follow::Chase {
                0.32
            } else {
                0.
            },
        0.58 + camera.pitch
            + if camera.follow == Follow::Chase {
                0.12
            } else {
                0.
            },
    );
    let (r, u, back) = match camera.view {
        View::Xy => (Vec3::X, Vec3::Y, Vec3::Z),
        View::Xz => (Vec3::X, Vec3::Z, -Vec3::Y),
        View::Yz => (Vec3::Y, Vec3::Z, Vec3::X),
        View::Iso => {
            let back = Vec3::new(a.cos() * b.cos(), a.sin() * b.cos(), b.sin());
            let right = Vec3::new(-a.sin(), a.cos(), 0.);
            (right, back.cross(right), back)
        }
    };
    Pose {
        orientation: Quat::from_mat3(&Mat3::from_cols(r, u, back)).normalize(),
        focus: if camera.follow == Follow::Orbit {
            Vec3::ZERO
        } else {
            history.center
        },
        zoom: camera.zoom,
    }
}
fn smooth_pose(old: Pose, new: Pose, dt: f32) -> Pose {
    let k = 1. - (-dt / 0.32).exp();
    Pose {
        orientation: old.orientation.slerp(new.orientation, k).normalize(),
        focus: old.focus.lerp(new.focus, k),
        zoom: (old.zoom.ln() + (new.zoom.ln() - old.zoom.ln()) * k).exp(),
    }
}
pub(super) struct AttractorGpu {
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    history: Option<History>,
    revision: Option<u64>,
    pose: Option<Pose>,
    previous_target: Option<Pose>,
    pending_dt: f32,
}
impl AttractorGpu {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, storage: &wgpu::Buffer) -> Self {
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Precise discrete point-cloud camera"),
            size: std::mem::size_of::<Parameters>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Changing attractor cached world points"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("48k real discrete points (reuse scene ring)"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: storage.as_entire_binding(),
                },
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("No chord point cloud"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Real recurrence sample density"),
            source: wgpu::ShaderSource::Wgsl(include_str!("changing_attractor.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("One point per mathematical iterate"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs",
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs",
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent::REPLACE,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::PointList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
        });
        Self {
            pipeline,
            bind,
            uniform,
            history: None,
            revision: None,
            pose: None,
            previous_target: None,
            pending_dt: 0.,
        }
    }
    pub fn advance_history(
        &mut self,
        queue: &wgpu::Queue,
        storage: &wgpu::Buffer,
        curve: &Curve,
        revision: u64,
        speed: f32,
        elapsed: f32,
    ) {
        let reset = self.revision != Some(revision);
        if reset {
            let history = History::new(elapsed);
            queue.write_buffer(storage, 0, bytemuck::cast_slice(&history.points));
            self.history = Some(history);
            self.revision = Some(revision);
            self.pose = None;
            self.previous_target = None;
            self.pending_dt = 0.;
        }
        let history = self.history.as_mut().expect("prepared attractor history");
        let (start, n, dt) = history.advance(elapsed, speed);
        self.pending_dt += dt;
        if n > 0 {
            let first = n.min(COUNT - start);
            queue.write_buffer(
                storage,
                (start * 16) as u64,
                bytemuck::cast_slice(&history.points[start..start + first]),
            );
            if n > first {
                queue.write_buffer(
                    storage,
                    0,
                    bytemuck::cast_slice(&history.points[..n - first]),
                );
            }
        }
        if reset || n > 0 {
            if let Some(preview) = &curve.attractor_preview {
                history.refresh_preview(&mut preview.lock().unwrap());
            }
        }
    }
    pub fn prepare(
        &mut self,
        queue: &wgpu::Queue,
        storage: &wgpu::Buffer,
        curve: &Curve,
        revision: u64,
        camera: &Camera,
        palette: Palette,
        vp: Viewport,
        elapsed: f32,
    ) {
        self.advance_history(queue, storage, curve, revision, camera.speed(), elapsed);
        let history = self.history.as_ref().expect("prepared attractor history");
        let dt = std::mem::take(&mut self.pending_dt);
        let target = pose(camera, history);
        let pose = if dt > 0. {
            self.pose.map_or(target, |old| smooth_pose(old, target, dt))
        } else if self.previous_target.is_some_and(|old| {
            old.orientation.dot(target.orientation).abs() > 0.99999
                && (old.zoom - target.zoom).abs() < 0.0001
                && old.focus.distance(target.focus) < 0.0001
        }) {
            // A paused mid-transition pose is frozen; only explicit manual
            // camera input changes a paused frame.
            self.pose.unwrap_or(target)
        } else {
            target
        };
        self.previous_target = Some(target);
        self.pose = Some(pose);
        let span = vp.w.min(vp.h) * pose.zoom / 3.3;
        let tint = (Vec3::new(0.38, 0.19, 0.72) * 0.88 + Vec3::new(1.0, 0.89, 0.53) * 0.12) * 0.85;
        let [r, g, b, _] = palette.rgb();
        let tint = (tint + Vec3::new(r, g, b) * 0.15) * 0.42;
        let params = Parameters {
            right: (pose.orientation * Vec3::X).extend(span / vp.w).to_array(),
            up: (pose.orientation * Vec3::Y).extend(span / vp.h).to_array(),
            back: (pose.orientation * Vec3::Z).extend(0.).to_array(),
            focus: pose.focus.extend(0.).to_array(),
            viewport: [vp.w, vp.h, pose.zoom, 0.],
            tint: tint.extend(1.).to_array(),
            head: history.head().extend(1.).to_array(),
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&params));
    }
    pub fn paint<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        if self.history.is_some() {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.draw(0..COUNT as u32 + 9, 0..1);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_camera_jump_when_chaotic_point_moves() {
        let mut h = History::new(0.);
        let mut c = Camera::default();
        c.set_tracking_zoom(Some(1.65));
        c.set_follow(Follow::Center);
        let mut p = pose(&c, &h);
        for i in 1..=240 {
            h.advance(i as f32 / 30., 0.6);
            if i == 60 {
                c.set_follow(Follow::Chase);
            }
            if i == 180 {
                c.set_follow(Follow::Orbit);
            }
            let next = smooth_pose(p, pose(&c, &h), 1. / 30.);
            assert!(next.focus.distance(p.focus) < 0.3);
            assert!(next.orientation.dot(p.orientation).abs() > 0.995);
            assert!((next.zoom.ln() - p.zoom.ln()).abs() < 0.08);
            p = next;
        }
    }
}
