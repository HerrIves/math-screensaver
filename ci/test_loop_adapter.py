"""Text-only tests of the loop adapter. No Rust toolchain, GPU or window."""
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import loop_adapter as adapter  # noqa: E402
import loop_model as model  # noqa: E402

HARNESS = (HERE / "loop_harness.rs").read_text(encoding="utf-8")
SOURCE = """fn run() -> Result<(), Box<dyn std::error::Error>> {
    let options = host::parse_options(&args)?;
    let mut app = App::new()?;
    if let Some(path) = &options.capture {
    }
    let context = egui::Context::default();
    App::apply_style(&context);
    let start = Instant::now();
    let mut next = start;
    event_loop.run(move |event, target| {
        let now = Instant::now();
        app.record(start.elapsed());
    })?;
    Ok(())
}
fn main() {}
"""


class ExtractTests(unittest.TestCase):
    def test_product_text_is_unchanged(self):
        parts = adapter.extract(SOURCE)
        for name in ("boot", "state", "body"):
            self.assertIn(parts[name], SOURCE)
        self.assertEqual(parts["context"], "egui::Context::default()")
        self.assertNotIn("event_loop", parts["body"])

    def test_missing_or_repeated_anchor_fails_closed(self):
        for anchor in (adapter.CAPTURE, adapter.STATE, adapter.LOOP, "    let mut app = "):
            with self.assertRaises(ValueError):
                adapter.extract(SOURCE.replace(anchor, "    changed\n"))
            with self.assertRaises(ValueError):
                adapter.extract(SOURCE.replace(anchor, anchor + anchor))
        with self.assertRaises(ValueError):
            adapter.extract(SOURCE.replace("    })?;\n    Ok(())", "    })?;\n    done();\n    Ok(())"))

    def test_only_the_wall_clock_changes(self):
        body = adapter.extract(SOURCE)["body"]
        bound = adapter.virtual_clock(body)
        self.assertEqual(bound.replace("clock.now().duration_since(start)", "start.elapsed()")
                         .replace("clock.now()", "Instant::now()"), body)
        for text in ("last.elapsed()", "SystemTime::now()", "std::thread::sleep(d)"):
            with self.assertRaises(ValueError):
                adapter.virtual_clock(text)

    def test_missing_feature_is_visible(self):
        have = adapter.features(SOURCE, "", "")
        self.assertFalse(any(have.values()))
        text = adapter.render(HARNESS, adapter.extract(SOURCE), have)
        self.assertIn("const HAS_AUTO: bool = false;", text)
        self.assertIn("not_supported_on_target", text)
        with self.assertRaises(ValueError):
            adapter.render(HARNESS + "__NEW__", adapter.extract(SOURCE), have)

    def test_install_refuses_a_second_time(self):
        with tempfile.TemporaryDirectory() as tree:
            src = pathlib.Path(tree) / adapter.RUST / "src"
            src.mkdir(parents=True)
            for name, text in (("main.rs", SOURCE), ("app.rs", ""), ("host.rs", "")):
                (src / name).write_text(text, encoding="utf-8")
            adapter.install(tree, HARNESS)
            self.assertTrue((src / "main.rs").read_text(encoding="utf-8").startswith(SOURCE))
            with self.assertRaises(ValueError):
                adapter.install(tree, HARNESS)


class ModelTests(unittest.TestCase):
    """The Python model and the constants in the Rust harness must agree."""
    def test_expected_counts(self):
        for hz, display, auto in ((60, 3600, 3058), (120, 7200, 5563)):
            self.assertEqual(model.run(hz=hz), 1800)
            self.assertEqual(model.run(mode="C", hz=hz), display)
            self.assertEqual(model.run(auto=True, hz=hz, rate="30"), 1800)
            self.assertEqual(model.run(auto=True, hz=hz, rate="display"), display)
            self.assertEqual(model.run(auto=True, hz=hz), auto)
            self.assertIn(str(auto), HARNESS)
        self.assertEqual(model.run(moves=1000), 1800)
        self.assertEqual(model.run(late=2 * 10**6), 1800)

    def test_window_from_zero_counts_one_frame_too_many(self):
        self.assertEqual(model.run(w0=0), 1801)


if __name__ == "__main__":
    unittest.main()
