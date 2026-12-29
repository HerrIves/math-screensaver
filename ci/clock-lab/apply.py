# Read-only review of #156: adds temporary tests to a checkout, never merged.
import pathlib, sys
root = pathlib.Path(sys.argv[1]) / "native/rust-prototype/src"
new = sys.argv[2] == "head"
def add(name, text, last=True):
    p = root / name
    s = p.read_text(encoding="utf-8").replace("\r\n", "\n").rstrip()
    assert s.endswith("}")
    p.write_text(s[:-1] + text + "}\n", encoding="utf-8")
add("holiday_trajectory.rs", '''
    #[test]
    fn lab_geometry() {
        for (h, name) in [(720_f32, "720"), (1080., "1080"), (2160., "2160")] {
            let one = |text: &[u8], w: f32, g: f32, reveal| {
                Label::new(text, Pos2::new(600., 300.), w, g, Palette::Garland, reveal)
            };
            let clock: usize = b"20:38:58".iter().map(|c| one(&[*c], h * 0.05, h * 0.063, false).full.vertices.len()).sum();
            let greeting = one(b"HAPPY NEW YEAR", h * 0.66, h * 0.054, true).full.vertices.len();
            let t = std::time::Instant::now();
            for _ in 0..200 { std::hint::black_box(one(b"8", h * 0.05, h * 0.063, false)); }
            eprintln!("LAB geometry h={name} clock_vertices={clock} greeting_vertices={greeting} digit_us={:.1}", t.elapsed().as_secs_f64() * 5000.);
        }
    }
''')
tests = '''
    #[test]
    fn lab_ui_cost() {
        let mut a = app();
        a.choose_named("Christmas tree").unwrap();
        a.choose_palette(Palette::Garland);
        a.settings = false;
        let ctx = crate::fonts::context();
        App::apply_style(&ctx);
        let run = |a: &mut App, name: &str, day: &str| {
            let mut t = 100.;
            let mut best = f64::MAX;
            let (mut meshes, mut vertices) = (0, 0);
            for _ in 0..5 {
                let begin = std::time::Instant::now();
                for i in 0..120_u32 {
                    a.update_holiday_capture(LocalTime::parse(&format!("{day}T14:30:{:02}", i / 30)).unwrap(), false);
                    let out = frame(a, &ctx, &mut t, vec![]);
                    meshes = out.shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::Mesh(_))).count();
                    vertices = out.shapes.iter().map(|s| match &s.shape { egui::Shape::Mesh(m) => m.vertices.len(), _ => 0 }).sum();
                    std::hint::black_box(ctx.tessellate(out.shapes, 1.));
                }
                best = best.min(begin.elapsed().as_secs_f64() * 1e6 / 120.);
            }
            eprintln!("LAB ui {name}: {best:.1} us per frame, meshes {meshes}, mesh vertices {vertices}, active {}", a.holiday.active());
        };
        run(&mut a, "tree default", "2026-12-29");
        run(&mut a, "tree default Jan 1 greeting", "2027-01-01");
        OFF
        a.choose_named("Trefoil").unwrap();
        run(&mut a, "trefoil", "2026-12-29");
    }
'''
off = '''a.choose_clock(Palette::Garland, false);
        run(&mut a, "tree clock off", "2026-12-29");
        run(&mut a, "tree clock off Jan 1 greeting", "2027-01-01");'''
add("app.rs", tests.replace("OFF", off if new else ""))
if new:
    add("app.rs", '''
    #[test]
    fn lab_failed_choice_is_undone_by_the_next_successful_one() {
        let path = std::env::temp_dir().join(format!("mathsaver-lab-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let mut a = App::new(Some(path.clone()), false).unwrap();
        a.choose_named("Christmas tree").unwrap();
        a.choose_palette(Palette::Garland);
        let folder = a.store.profile_path().parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&folder).unwrap();
        let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true)
            .open(folder.join(".curves.lock")).unwrap();
        lock.lock().unwrap();
        a.choose_clock(Palette::Garland, false);
        eprintln!("LAB choice while another window saves: enabled={} error={:?}", a.clock_enabled(), a.clock_preference_error);
        lock.unlock().unwrap();
        a.choose_palette(Palette::NeonTube);
        a.choose_clock(Palette::NeonTube, true);
        eprintln!("LAB other material saved: error={:?}", a.clock_preference_error);
        a.choose_palette(Palette::Garland);
        eprintln!("LAB back on Garland: enabled={} (the user had switched it off)", a.clock_enabled());
    }
    #[test]
    fn lab_damaged_side_file() {
        let path = std::env::temp_dir().join(format!("mathsaver-lab2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let a = App::new(Some(path.clone()), false).unwrap();
        let folder = a.store.profile_path().parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&folder).unwrap();
        for (file, bad) in [("tree-clock-preferences.json", ""), ("auto-camera-interval.txt", "")] {
            std::fs::write(folder.join(file), bad).unwrap();
        }
        let mut a = App::new(Some(path.clone()), false).unwrap();
        eprintln!("LAB damaged: start clock={:?} interval={:?}", a.clock_preference_error, a.auto_interval_error);
        a.choose_named("Christmas tree").unwrap();
        a.choose_clock(Palette::Garland, false);
        eprintln!("LAB damaged: after choice clock={:?} interval={:?}", a.clock_preference_error, a.store.set_auto_interval(30));
        drop(a);
        let mut b = App::new(Some(path), false).unwrap();
        b.choose_named("Christmas tree").unwrap();
        b.choose_palette(Palette::Garland);
        eprintln!("LAB damaged: after restart enabled={} clock={:?} interval={:?}", b.clock_enabled(), b.clock_preference_error, b.auto_interval_error);
    }
''')
