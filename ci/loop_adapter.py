"""Bind ci/loop_harness.rs to the real event loop of one source tree.

Works only on an ephemeral tree copy. The product text is copied unchanged;
only its wall clock is replaced. Every anchor must match exactly once.

    python ci/loop_adapter.py TREE_COPY
    cd TREE_COPY/native/rust-prototype
    cargo test --locked loop_gate -- --nocapture --test-threads=1
"""
import hashlib
import json
import pathlib
import re
import sys

RUST = pathlib.Path("native/rust-prototype")
RUN = "fn run() -> Result<(), Box<dyn std::error::Error>> {\n"
CAPTURE = "    if let Some(path) = &options.capture {\n"
STATE = "    let start = Instant::now();\n"
LOOP = "    event_loop.run(move |event, target| {\n"
END = "    })?;\n    Ok(())\n}\n"
CONTEXT = re.compile(r"^    let context = (.+);\n    App::apply_style\(&context\);\n", re.M)
WALL_CLOCK = re.compile(r"Instant::now|SystemTime|\.elapsed\(\)|thread::sleep")


def once(text, anchor):
    if text.count(anchor) != 1:
        raise ValueError(f"expected exactly one {anchor.strip()!r}, found {text.count(anchor)}: "
                         "update the reviewed loop adapter")
    return text.index(anchor)


def virtual_clock(text):
    text = text.replace("Instant::now()", "clock.now()")
    text = text.replace("start.elapsed()", "clock.now().duration_since(start)")
    left = WALL_CLOCK.search(text)
    if left:
        raise ValueError(f"wall clock left in product text: {left.group()}")
    return text


def extract(source):
    """The start-up, state and body text of `run()`, exactly as written."""
    source = source[once(source, RUN) + len(RUN):]
    source = source[:source.index("\n}\n") + 3]
    begin = once(source, "    let mut app = ")
    capture, state, loop = (once(source, a) for a in (CAPTURE, STATE, LOOP))
    end = once(source, END)
    if not begin < capture < state < loop < end or end + len(END) != len(source):
        raise ValueError("unexpected order in run(): update the reviewed loop adapter")
    contexts = CONTEXT.findall(source[capture:state])
    if len(contexts) != 1:
        raise ValueError("unexpected egui context setup: update the reviewed loop adapter")
    return {"boot": source[begin:capture], "context": contexts[0],
            "state": source[state:loop], "body": source[loop + len(LOOP):end]}


def features(main, app, host):
    """What this tree offers. A missing feature is reported, never skipped silently."""
    return {"auto": '"--auto-track"' in host, "fps": '"--experiment-fps"' in host,
            "pause": "pub paused: bool" in app and "KeyCode::Space" in main,
            "station": "fn choose_train_clock(" in app}


def render(harness, parts, have):
    values = {f"HAS_{k.upper()}": str(v).lower() for k, v in have.items()}
    values.update(
        BOOT=parts["boot"].rstrip("\n"), CONTEXT=parts["context"],
        STATE=virtual_clock(parts["state"]).rstrip("\n"),
        BODY=virtual_clock(parts["body"]).rstrip("\n"),
        PAUSED="app.paused" if have["pause"] else "false",
        MODE=('if app.camera.auto_tracking() { return "Auto".into(); }\n    ' if have["auto"] else "")
        + 'format!("{:?}", app.camera.follow)',
        ARM_STATION="app.loop_gate_arm_station()" if have["station"]
        else 'panic!("no station on this tree")')
    names = re.findall(r"__([A-Z_]+?)__", harness)
    if sorted(names) != sorted(values):
        raise ValueError(f"harness placeholders differ: {sorted(set(names) ^ set(values))}")
    # One pass, so that product text is never searched for placeholders.
    return re.sub(r"__([A-Z_]+?)__", lambda m: values[m.group(1)], harness)


def install(tree, harness):
    src = pathlib.Path(tree) / RUST / "src"
    read = lambda name: (src / name).read_text(encoding="utf-8").replace("\r\n", "\n")
    main, app, host = read("main.rs"), read("app.rs"), read("host.rs")
    if "loop_gate" in main + app or (src / "loop_gate.rs").exists():
        raise ValueError("unexpected checked-in loop gate module")
    parts, have = extract(main), features(main, app, host)
    (src / "loop_gate.rs").write_text(render(harness, parts, have), encoding="utf-8", newline="\n")
    (src / "main.rs").write_text(main + "\n#[cfg(test)]\nmod loop_gate;\n",
                                 encoding="utf-8", newline="\n")
    if have["station"]:
        # Set-up only: the checkbox handler is private. The tested route is the mouse.
        (src / "app.rs").write_text(
            app + "\n#[cfg(test)]\nimpl App {\n    pub(crate) fn loop_gate_arm_station(&mut self) {\n"
            "        self.choose_train_clock(true);\n    }\n}\n", encoding="utf-8", newline="\n")
    return {"features": have,
            "sha256": {k: hashlib.sha256(v.encode()).hexdigest() for k, v in parts.items()}}


if __name__ == "__main__":
    here = pathlib.Path(__file__).resolve().parent
    print(json.dumps(install(sys.argv[1], (here / "loop_harness.rs").read_text(encoding="utf-8")),
                     indent=1))
