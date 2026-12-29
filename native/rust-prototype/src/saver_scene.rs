//! OS-hosted, interaction-free rendering. Keeps only the selected scene;
//! Apple's host owns user input/locking, while the standalone app owns settings.
use crate::{
    app::App,
    camera::Camera,
    curve::Curve,
    gpu::{Palette, PointEffect, SceneGpu, Viewport},
};
use std::path::PathBuf;
pub(crate) struct SaverScene {
    curve: Curve,
    camera: Camera,
    palette: Palette,
    effect: PointEffect,
}
impl SaverScene {
    pub(crate) fn load(profile: Option<PathBuf>) -> Result<Self, String> {
        // Same read-only initialization/validation and defaults as the actual app.
        // No setting save, tour acknowledgement, diagnostics or URL action.
        let app = App::new(profile, false)?;
        Ok(Self {
            curve: app.curve,
            camera: app.camera,
            palette: app.palette,
            effect: app.point_effect,
        })
    }
    pub(crate) fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &mut SceneGpu,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        dimensions: [u32; 2],
        dt: f32,
        elapsed: f32,
    ) {
        self.camera.advance(dt, true);
        let vp = Viewport::for_scene(dimensions[0], dimensions[1], false, false, 1.);
        scene.prepare(
            queue,
            &self.curve,
            1,
            &mut self.camera,
            self.palette,
            self.effect,
            vp,
            elapsed,
        );
        // Exactly the same scene pass as gpu::encode_frame; no UI layer in the
        // system host and no CPU pixel readback, extra renderer or FPS cap.
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("MathSaver system scene"),
        });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            scene.paint(&mut pass, vp);
        }
        queue.submit(Some(enc.finish()));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn profile() -> PathBuf {
        let p = std::env::temp_dir().join(
            format!(
                "mathsaver-host-scene-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            )
            .replace(['(', ')'], ""),
        );
        std::fs::create_dir_all(&p).unwrap();
        p
    }
    #[test]
    fn system_scene_reads_shared_selection_without_writing() {
        let p = profile();
        let formulas = crate::curve::builtin_formulas().unwrap();
        let selected = formulas.iter().find(|f| f.name == "Sin-Cos Map").unwrap();
        let bytes = serde_json::to_vec(&serde_json::json!({"curves":[], "selected":selected, "palette":"Blue", "point_effect":"Christmas Star", "speed":0.1})).unwrap();
        std::fs::write(p.join("curves.json"), &bytes).unwrap();
        let app = App::new(Some(p.clone()), false).unwrap();
        let saver = SaverScene::load(Some(p.clone())).unwrap();
        assert_eq!(saver.palette, app.palette);
        assert_eq!(saver.effect, PointEffect::ChristmasStar);
        assert_eq!(saver.camera.view, app.camera.view);
        assert_eq!(saver.camera.speed(), app.camera.speed());
        assert_eq!(saver.curve.points, app.curve.points);
        assert_eq!(std::fs::read(p.join("curves.json")).unwrap(), bytes);
        assert_eq!(std::fs::read_dir(&p).unwrap().count(), 1);
        std::fs::remove_dir_all(p).unwrap();
    }
    fn texture(device: &wgpu::Device) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 256,
                height: 144,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }
    fn read(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> Vec<u8> {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 256 * 144 * 4,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &buffer,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(1024),
                    rows_per_image: Some(144),
                },
            },
            wgpu::Extent3d {
                width: 256,
                height: 144,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(wgpu::Maintain::Wait);
        rx.recv().unwrap().unwrap();
        let result = buffer.slice(..).get_mapped_range().to_vec();
        buffer.unmap();
        result
    }
    #[test]
    fn system_scene_is_pixel_exact_to_shared_renderer_without_ui() {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: None,
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
        }))
        .expect("native graphics adapter required");
        let (device, queue) = pollster::block_on(crate::gpu::request_device(&adapter)).unwrap();
        let p = profile();
        let mut saver = SaverScene::load(Some(p.clone())).unwrap();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let a = texture(&device);
        let b = texture(&device);
        let av = a.create_view(&Default::default());
        let bv = b.create_view(&Default::default());
        let depth = crate::gpu::depth_texture(&device, 256, 144);
        let mut scene = SceneGpu::new(&device, format);
        let mut ui = egui_wgpu::Renderer::new(&device, format, None, 1);
        let context = egui::Context::default();
        let vp = Viewport::for_scene(256, 144, false, false, 1.);
        for i in 0..3 {
            saver.draw(
                &device,
                &queue,
                &mut scene,
                &av,
                &depth,
                [256, 144],
                1. / 60.,
                i as f32 / 60.,
            );
            let empty = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::Vec2::new(256., 144.),
                    )),
                    time: Some(i as f64 / 60.),
                    ..Default::default()
                },
                |_| {},
            );
            crate::gpu::encode_frame(
                &device,
                &queue,
                &scene,
                &mut ui,
                &bv,
                &depth,
                vp,
                &context,
                empty,
                [256, 144],
            );
            let first = read(&device, &queue, &a);
            let second = read(&device, &queue, &b);
            assert_eq!(first, second, "system scene differs from shared renderer");
            assert!(
                first
                    .chunks_exact(4)
                    .filter(|p| p[..3].iter().any(|&v| v > 8))
                    .count()
                    > 100
            );
        }
        assert_eq!(std::fs::read_dir(&p).unwrap().count(), 0);
        std::fs::remove_dir_all(p).unwrap();
    }
}
