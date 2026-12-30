"""Offline Cargo/Git fixture for build-label freshness and CI binary identity."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
CARGO = ["cargo", "+1.101.0"]
UNSTAMPED = "unstamped|Unstamped build (opt in with MATHSAVER_BUILD_STAMP=1)"
UNKNOWN = "unknown|Unknown source revision"


def main():
    with tempfile.TemporaryDirectory(prefix="mathsaver-stamp-test-") as tmp:
        fixture(Path(tmp))


def fixture(tmp):
    repo = tmp / "repo"
    manifest = repo / "native/rust-prototype"
    for subdir in (manifest / "src", manifest / "fonts", manifest / "collections", repo / "collections"):
        subdir.mkdir(parents=True, exist_ok=True)
    for path in (manifest / "fonts/keep", manifest / "collections/empty.json", repo / "collections/empty.json"):
        path.write_text("{}")
    shutil.copy(HERE / "build.rs", manifest / "build.rs")
    (manifest / "Cargo.toml").write_text('[package]\nname="stamp-test"\nversion="0.2.0"\nedition="2021"\n')
    src = manifest / "src/main.rs"
    src.write_text('fn main(){println!("{}|{}",env!("MATHSAVER_BUILD_SHORT"),env!("MATHSAVER_BUILD_REVISION"));}\n')
    (repo / "README.md").write_text("fixture")
    (repo / ".gitignore").write_text("ignored.rs\n")
    env = {**os.environ, "CARGO_TARGET_DIR": str(tmp / "target")}
    env.pop("MATHSAVER_BUILD_STAMP", None)

    def cmd(args, cwd=manifest, process_env=env):
        return subprocess.check_output(args, cwd=cwd, env=process_env, text=True, stderr=subprocess.STDOUT).strip()

    def git(*args, cwd=repo):
        return cmd(["git", *args], cwd)

    def buildrun(cwd=manifest, stamp=True):
        process_env = dict(env)
        if stamp:
            process_env["MATHSAVER_BUILD_STAMP"] = "1"
        output = cmd([*CARGO, "build", "--release", "--locked", "--quiet", "--offline", "--message-format=json"], cwd, process_env)
        artifact = next(item for item in map(json.loads, output.splitlines())
                        if item.get("reason") == "compiler-artifact" and item.get("executable"))
        exe = Path(artifact["executable"])
        return (cmd([str(exe)], cwd, process_env), artifact["fresh"], hashlib.sha256(exe.read_bytes()).hexdigest())

    def check(name, value, expected, fresh=None):
        print(name, value, "expected", expected, "fresh", fresh, flush=True)
        assert value[0] == expected and (fresh is None or value[1] == fresh)

    def clean(rev):
        return f"{rev[:8]}|{rev}"

    def dirty(rev):
        return f"{rev[:8]}+local|{rev} (local source changes)"

    git("init", "-q", "-b", "main")
    git("config", "user.name", "Local Lab")
    git("config", "user.email", "lab@example.invalid")
    cmd([*CARGO, "generate-lockfile", "--offline"])
    git("add", ".")
    git("commit", "-qm", "Initial")
    before = buildrun(stamp=False)
    check("default deterministic", before, UNSTAMPED, False)
    check("default no-op", buildrun(stamp=False), UNSTAMPED, True)
    (repo / "README.md").write_text("doc-only")
    git("add", "README.md")
    git("commit", "-qm", "docs")
    rev = git("rev-parse", "HEAD")
    after = buildrun(stamp=False)
    check("default docs-only no-op", after, UNSTAMPED, True)
    # Prove actual executable identity even after a forced clean rebuild, not
    # merely that Cargo reused the artifact. Use the existing gate predicate.
    cmd([*CARGO, "clean", "--release", "-p", "stamp-test"])
    rebuilt = buildrun(stamp=False)
    check("default docs-only clean rebuild", rebuilt, UNSTAMPED, False)
    spec = importlib.util.spec_from_file_location("trusted_perf_gate", HERE.parents[1] / "ci/perf_gate.py")
    gate = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(gate)
    scene = hashlib.sha256(b"unchanged fixture scene").hexdigest()
    def fingerprint(build):
        return {"app_sha256": build[2], "scene_sha256": scene}
    assert before[2] == after[2] == rebuilt[2]
    assert gate.identical_programs(fingerprint(before), fingerprint(rebuilt))
    print("actual docs-only fixture executable identity via CI predicate:", rebuilt[2], flush=True)

    check("opt-in same checkout", buildrun(), clean(rev), False)
    check("opt-in no-op", buildrun(), clean(rev), True)
    git("update-index", "--force-write-index")
    check("index rewrite no-op", buildrun(), clean(rev), True)
    remote = tmp / "remote"
    cmd(["git", "clone", "-q", str(repo), str(remote)])
    git("config", "user.name", "Remote Lab", cwd=remote)
    git("config", "user.email", "remote@example.invalid", cwd=remote)
    git("commit", "--allow-empty", "-qm", "remote-only", cwd=remote)
    git("remote", "add", "fixture", str(remote))
    git("fetch", "-q", "fixture")
    check("fetch unrelated ref no-op", buildrun(), clean(rev), True)
    git("commit", "--allow-empty", "-qm", "same tree")
    nextrev = git("rev-parse", "HEAD")
    check("same-tree branch advance", buildrun(), clean(nextrev), False)
    git("pack-refs", "--all")
    check("packed current ref", buildrun(), clean(nextrev))
    git("commit", "--allow-empty", "-qm", "packed-to-loose")
    nextrev = git("rev-parse", "HEAD")
    check("packed to loose advance", buildrun(), clean(nextrev), False)
    original = src.read_text()
    src.write_text(original + "// local change\n")
    check("dirty source", buildrun(), dirty(nextrev), False)
    path = "native/rust-prototype/src/main.rs"
    git("add", path)
    check("stage same dirty file no-op", buildrun(), dirty(nextrev), True)
    src.write_text(original)
    check("staged modification restored working source", buildrun(), clean(nextrev), False)
    git("reset", "-q", "HEAD", "--", path)
    check("index restore no-op", buildrun(), clean(nextrev), True)
    git("rm", "--cached", "-f", path)
    src.write_text(original + "// dirty\n")
    check("staged deletion with modified actual source", buildrun(), dirty(nextrev), False)
    src.write_text(original)
    check("staged deletion restored actual source", buildrun(), clean(nextrev), False)
    git("reset", "-q", "HEAD", "--", path)
    for name in ("untracked.rs", "ignored.rs"):
        extra = manifest / "src" / name
        extra.write_text("// untracked source\n")
        check(f"{name} relevant source", buildrun(), dirty(nextrev), False)
        extra.unlink()
        check(f"removed {name}", buildrun(), clean(nextrev), False)
    git("checkout", "-q", "--detach", rev)
    check("detached previous revision", buildrun(), clean(rev), False)
    wt = tmp / "worktree"
    git("worktree", "add", "-q", str(wt), "main")
    check("linked worktree", buildrun(wt / "native/rust-prototype"), clean(nextrev))
    check("linked worktree no-op", buildrun(wt / "native/rust-prototype"), clean(nextrev), True)
    archive = tmp / "archive"
    shutil.copytree(repo, archive, ignore=shutil.ignore_patterns(".git"))
    archive_manifest = archive / "native/rust-prototype"
    check("no git archive", buildrun(archive_manifest), UNKNOWN)
    check("archive opt-in no-op", buildrun(archive_manifest), UNKNOWN, True)
    check("archive default", buildrun(archive_manifest, False), UNSTAMPED)
    check("archive default no-op", buildrun(archive_manifest, False), UNSTAMPED, True)


if __name__ == "__main__":
    main()
