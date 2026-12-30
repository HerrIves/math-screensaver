
// ---- laboratory only: the same frames drawn by two builds of the renderer ----
/// The first build writes every frame, any other build compares with that file.
struct BeforeAfter {
    raw: std::fs::File,
    names: Vec<String>,
    write: bool,
    n: usize,
    /// [pictures, byte-identical, over the limits of the picture check]
    table: std::collections::BTreeMap<String, [usize; 3]>,
    films: std::collections::BTreeMap<String, Film>,
    worst: Option<(Still, String)>,
    failed: Vec<String>,
    dark: std::collections::BTreeMap<String, [usize; 3]>,
}
impl BeforeAfter {
    fn new() -> Self {
        let dir = std::path::PathBuf::from(std::env::var_os("BA_DIR").unwrap());
        let write = std::env::var_os("BA_WRITE").is_some();
        let raw = dir.join("frames.raw");
        let names = dir.join("names.txt");
        Self {
            raw: if write {
                std::fs::File::create(raw).unwrap()
            } else {
                std::fs::File::open(raw).unwrap()
            },
            names: if write {
                Vec::new()
            } else {
                std::fs::read_to_string(names).unwrap().lines().map(String::from).collect()
            },
            write,
            n: 0,
            table: Default::default(),
            films: Default::default(),
            worst: None,
            failed: Vec::new(),
            dark: Default::default(),
        }
    }
    fn put(&mut self, group: &str, path: Option<&str>, program: &str, name: &str, bgra: Vec<u8>) {
        use std::io::{Read, Write};
        let path = path.unwrap_or("none");
        let line = format!("{group}|{path}|{program}|{name}");
        let row = self.table.entry(format!("{group} {path} {program}")).or_default();
        row[0] += 1;
        if self.write {
            self.raw.write_all(&bgra).unwrap();
            self.names.push(line);
            self.n += 1;
            return;
        }
        assert_eq!(self.names[self.n], line, "another scene, path or program");
        self.n += 1;
        let mut old = vec![0; bgra.len()];
        self.raw.read_exact(&mut old).unwrap();
        let same = old == bgra;
        row[1] += usize::from(same);
        let picture = |bgra| Picture { width: 1280, bgra };
        let film = self.films.entry(program.to_string()).or_default();
        let still = film.add(&picture(old), &picture(bgra));
        if !same {
            if still.too_much() {
                row[2] += 1;
                self.failed.push(line.clone());
            }
            if self.worst.as_ref().map_or(true, |w| still.rank() >= w.0.rank()) {
                self.worst = Some((still, line));
            }
        }
    }
    fn cut(&mut self, name: &str) {
        for (program, film) in std::mem::take(&mut self.films) {
            if film.too_much() {
                self.failed.push(format!("motion {program} {name} {:?}", film.motion()));
            }
        }
    }
    fn finish(mut self, lab: &Lab) {
        use std::io::Write;
        self.cut("end");
        let mut out = format!("\nBA adapter {}\n", lab.adapter);
        let mut sum = [0; 3];
        for (key, row) in &self.table {
            out += &format!("BA {key}: pictures {} identical {} over the limits {}\n", row[0], row[1], row[2]);
            for (s, r) in sum.iter_mut().zip(row) {
                *s += r;
            }
        }
        for (path, [scenes, shared, special]) in &self.dark {
            out += &format!("BA black shared program, {path}: scenes {scenes}, lit points shared {shared}, specialized {special}\n");
        }
        if self.write {
            let dir = std::path::PathBuf::from(std::env::var_os("BA_DIR").unwrap());
            std::fs::write(dir.join("names.txt"), self.names.join("\n")).unwrap();
            out += &format!("BA WRITTEN pictures {}\n", sum[0]);
        } else {
            assert_eq!(self.n, self.names.len(), "missing frames");
            out += &format!("BA worst {:?}\nBA failed {} {:?}\n", self.worst, self.failed.len(), self.failed.iter().take(3).collect::<Vec<_>>());
            out += &format!("BA COMPARED pictures {} identical {} over the limits {}\n", sum[0], sum[1], sum[2]);
        }
        std::io::stderr().write_all(out.as_bytes()).unwrap();
    }
    /// The prepared frame with the shared and with the specialized program.
    fn both(&mut self, lab: &Lab, scene: &mut SceneGpu, group: &str, name: &str) {
        let path = draw_path(scene);
        scene.specialized_enabled = false;
        assert!(scene.specialized_ribbon().is_none());
        self.put(group, path, "shared", name, lab.image(scene));
        lab.specialize(scene);
        if scene.specialized_ribbon().is_some() {
            let name = format!("{name} {:?}", scene.specialized_key().unwrap());
            self.put(group, path, "specialized", &name, lab.image(scene));
        }
    }
    /// Proof that the specialized program draws the ribbon: the shared one paints black.
    fn black(&mut self, lab: &Lab, scene: &mut SceneGpu, black: &mut [wgpu::RenderPipeline; 2]) {
        lab.specialize(scene);
        let Some(path) = draw_path(scene).filter(|_| scene.specialized_ribbon().is_some()) else {
            return;
        };
        let lit = |bgra: Vec<u8>| bgra.chunks(4).filter(|p| p[..3] != [0; 3]).count();
        std::mem::swap(&mut scene.core, &mut black[0]);
        std::mem::swap(&mut scene.compact_core, &mut black[1]); // BEFORE
        let special = lit(lab.image(scene));
        scene.specialized_enabled = false;
        let shared = lit(lab.image(scene));
        std::mem::swap(&mut scene.core, &mut black[0]);
        std::mem::swap(&mut scene.compact_core, &mut black[1]); // BEFORE
        let row = self.dark.entry(path.into()).or_default();
        row[0] += 1;
        row[1] += shared;
        row[2] += special;
    }
}
#[test]
#[ignore = "laboratory: needs BA_DIR"]
fn before_after() {
    let lab = Lab::new([1280, 720]).expect("a graphics adapter");
    let mut ba = BeforeAfter::new();
    let mut scene = SceneGpu::new(&lab.device, FORMAT);
    let module = |text: &str| {
        lab.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(text.to_string().into()),
        })
    };
    let vertices = module(include_str!("trefoil.wgsl"));
    // The same program, but the picture width is never negative: always black.
    let entry = "fn fs(v:VertexOut)->@location(0) vec4<f32>{\n";
    let text = include_str!("trefoil.wgsl");
    assert_eq!(text.matches(entry).count(), 1);
    let fragment = module(&text.replace(entry, &format!("{entry}    if p.scene.y>=0.0 {{return vec4<f32>(0.0);}}\n")));
    let mut black = ["vs", "compact_vs"].map(|vertex| {
        ribbon_pipeline(&lab.device, &scene.pipeline_layout, [&vertices, &fragment], FORMAT, "Black", vertex)
    });
    let formulas = crate::curve::builtin_formulas().unwrap();
    let mut paths = std::collections::BTreeSet::new();

    let curves = [curve("Trefoil"), curve("Rose")];
    for palette in Palette::ALL {
        for (follow, zoom) in VIEWS {
            for (c, curve) in curves.iter().enumerate() {
                let effect = [PointEffect::Comet, PointEffect::Star][c];
                lab.prepare(&mut scene, curve, c as u64 + 1, follow, zoom, palette, effect);
                let name = format!("{palette:?} {follow:?} {zoom}x curve={c}");
                ba.both(&lab, &mut scene, "materials", &name);
                ba.cut(&name);
                if palette == Palette::Gold {
                    ba.black(&lab, &mut scene, &mut black);
                }
            }
        }
    }
    for (follow, zoom) in [(Follow::Orbit, 1.), (Follow::Center, 32.), (Follow::Chase, 64.)] {
        for palette in [Palette::FireMolten, Palette::Garland] {
            for (c, formula) in formulas.iter().enumerate() {
                let curve = crate::curve::compile(formula).unwrap();
                let mut camera = Camera::default();
                camera.set_follow(follow);
                camera.capture_zoom(zoom);
                camera.phase = 320.;
                for frame in 1..=2 {
                    camera.advance(1. / 60., true);
                    let time = frame as f32 / 60.;
                    lab.prepare_camera(&mut scene, &curve, c as u64 + 100, &mut camera, palette, PointEffect::Comet, time);
                    paths.extend(draw_path(&scene));
                    let name = format!("{} {palette:?} {follow:?} {zoom}x frame={frame}", formula.name);
                    ba.both(&lab, &mut scene, "formulas", &name);
                }
                ba.cut(&formula.name);
                ba.black(&lab, &mut scene, &mut black);
            }
        }
    }
    assert_eq!(paths.into_iter().collect::<Vec<_>>(), ["direct", "indexed", "packed"]);
    for (name, palette, follow, zoom, phase) in [
        ("Heighway dragon", Palette::FireMolten, Follow::Center, 32., 320.),
        ("Trefoil", Palette::FireMolten, Follow::Chase, 64., 320.),
        ("Rose", Palette::FireMolten, Follow::Orbit, 1., 20333.7),
        ("Trefoil", Palette::ElectricLightning, Follow::Center, 6., 20333.7),
    ] {
        let mut scene = SceneGpu::new(&lab.device, FORMAT);
        let curve = curve(name);
        let mut camera = Camera::default();
        camera.set_follow(follow);
        camera.capture_zoom(zoom);
        camera.phase = phase;
        for frame in 1..=60 {
            camera.advance(1. / 60., true);
            lab.prepare_camera(&mut scene, &curve, 1, &mut camera, palette, PointEffect::Comet, frame as f32 / 60.);
            ba.both(&lab, &mut scene, "films", &format!("{name} {palette:?} {follow:?} frame={frame}"));
        }
        ba.cut(name);
    }
    for (name, palette) in [
        ("Christmas tree", Palette::FireMolten),
        ("Trefoil", Palette::Gold),
        ("Heighway dragon", Palette::Garland),
    ] {
        let mut scene = SceneGpu::new(&lab.device, FORMAT);
        scene.prepare_auto_capture(&lab.device);
        let curve = curve(name);
        let mut camera = Camera::default();
        camera.set_auto_interval(5);
        camera.enable_auto_tracking();
        let (mut flights, mut flying) = (0, false);
        for frame in 1..=170 {
            camera.advance(0.1, true);
            lab.prepare_camera(&mut scene, &curve, 1, &mut camera, palette, PointEffect::Comet, frame as f32 / 10.);
            let name = format!("{name} {palette:?} {:?} frame={frame}", camera.follow);
            if scene.transition_active {
                flights += usize::from(!flying);
                scene.specialized_enabled = true;
                assert!(scene.specialized_ribbon().is_none());
                ba.put("auto", draw_path(&scene), "transition", &name, lab.image(&scene));
            } else if flying || frame % 5 == 1 {
                ba.both(&lab, &mut scene, "auto", &name);
            }
            flying = scene.transition_active;
        }
        assert_eq!(flights, 3, "{name}");
        ba.cut(name);
    }
    ba.finish(&lab);
}
