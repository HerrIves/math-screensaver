"""Laboratory: mark every picture of a flight and say what is old: the texture or the read-back copy."""
import sys
from pathlib import Path
p = Path(sys.argv[1]); t = p.read_text(encoding="utf-8")


def swap(old, new):
    global t
    assert t.count(old) == 1, (t.count(old), old)
    t = t.replace(old, new)


# The clear colour stays black; only its alpha carries the number of the picture.
swap("load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),",
     "load: wgpu::LoadOp::Clear(wgpu::Color { r: 0., g: 0., b: 0., a: match MARK.load(Relaxed) { 0 => 1., n => f64::from(n) / 255. } }),")
swap("struct Lab {", '''use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
static MARK: AtomicU32 = AtomicU32::new(0);
fn mark_of(bytes: &[u8]) -> usize {
    let mut n = [0usize; 256];
    bytes.chunks_exact(4).for_each(|p| n[usize::from(p[3])] += 1);
    (0..256).max_by_key(|i| n[*i]).unwrap()
}
struct Lab {''')
swap("        self.read(&buffer)\n    }\n", '''        let first = self.read(&buffer);
        let want = MARK.load(Relaxed) as usize;
        if want > 0 {
            let got = mark_of(&first);
            if got != want {
                // Nothing is drawn below: the same buffer again, then a new copy of the same texture.
                let again = mark_of(&self.read(&buffer));
                let fresh = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: None, size: buffer.size(), usage: buffer.usage(), mapped_at_creation: false,
                });
                let mut enc = self.device.create_command_encoder(&Default::default());
                enc.copy_texture_to_buffer(
                    self.color.as_image_copy(),
                    wgpu::ImageCopyBuffer { buffer: &fresh, layout: wgpu::ImageDataLayout {
                        offset: 0, bytes_per_row: Some(row), rows_per_image: None } },
                    self.color.size(),
                );
                let n = self.queue.submit(Some(enc.finish()));
                self.device.poll(wgpu::Maintain::WaitForSubmissionIndex(n));
                eprintln!("WARPLAB OLD picture want={want} first_read={got} same_buffer_again={again} new_copy_of_texture={}", mark_of(&self.read(&fresh)));
            }
        }
        first
    }
''')
swap('''                let special = lab.image(&scene);
                scene.specialized_enabled = false;
                assert!(special == lab.image(&scene), "frame {frame} of a flight");
''', '''                let id = frame as u32 / 2 * 2 + 20;
                MARK.store(id, Relaxed);
                let special = lab.image(&scene);
                scene.specialized_enabled = false;
                MARK.store(id + 1, Relaxed);
                let shared = lab.image(&scene);
                MARK.store(0, Relaxed);
                let other = special.chunks_exact(4).zip(shared.chunks_exact(4)).filter(|(a, b)| a[..3] != b[..3]).count();
                eprintln!("WARPLAB frame={frame} ids={id},{} marks={},{} different_rgb_points={other}", id + 1, mark_of(&special), mark_of(&shared));
''')
p.write_text(t, encoding="utf-8", newline="\n")
