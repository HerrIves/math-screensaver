use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .current_dir(dir)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(args)
        .output()
        .ok()?;
    output.status.success().then_some(())?;
    String::from_utf8(output.stdout)
        .ok()
        .map(|s| s.trim().to_owned())
}

const SOURCE_PATHS: &[&str] = &[
    "native/rust-prototype/src",
    "native/rust-prototype/fonts",
    "native/rust-prototype/collections",
    "native/rust-prototype/Cargo.toml",
    "native/rust-prototype/Cargo.lock",
    "native/rust-prototype/build.rs",
    "collections",
];

fn watch_existing(path: &Path) {
    if path.exists() {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}

// Only the actual build inputs matter. Verify changed/untracked paths against
// HEAD itself: staging, unstaging, and a restored working file are not edits
// to the compiled source. Include ignored untracked files within source paths.
fn local_source_changes(root: &Path) -> Option<bool> {
    let mut diff_args = vec!["diff", "--name-only", "--no-ext-diff", "-z", "HEAD", "--"];
    diff_args.extend(SOURCE_PATHS);
    let mut other_args = vec!["ls-files", "--others", "-z", "--"];
    other_args.extend(SOURCE_PATHS);
    let changed = git(root, &diff_args)?;
    let others = git(root, &other_args)?;
    for path in changed
        .split('\0')
        .chain(others.split('\0'))
        .filter(|p| !p.is_empty())
    {
        if !root.join(path).is_file() {
            return Some(true);
        }
        let Some(expected) = git(root, &["rev-parse", "--verify", &format!("HEAD:{path}")]) else {
            return Some(true);
        };
        let actual = git(
            root,
            &["hash-object", &format!("--path={path}"), "--", path],
        )?;
        if actual != expected {
            return Some(true);
        }
    }
    Some(false)
}

fn build_revision(dir: &Path) -> Option<(String, String)> {
    let root = dir.join("../..").canonicalize().ok()?;
    let marker = root.join(".git");
    if marker.is_file() {
        watch_existing(&marker);
    }
    let actual = PathBuf::from(git(dir, &["rev-parse", "--show-toplevel"])?);
    if actual.canonicalize().ok()? != root {
        return None;
    }
    let git_path = |name| git(dir, &["rev-parse", "--git-path", name]).map(|p| dir.join(p));
    watch_existing(&git_path("HEAD")?);
    if let Some(reference) = git(dir, &["symbolic-ref", "--quiet", "HEAD"]) {
        let path = git_path(&reference)?;
        if path.exists() {
            watch_existing(&path);
        } else {
            // A packed current branch can acquire a loose ref on its next
            // commit. Watch its nearest existing parent only in that case.
            watch_existing(&git_path("packed-refs")?);
            if let Some(parent) = path.ancestors().skip(1).find(|p| p.exists()) {
                watch_existing(parent);
            }
        }
    }
    let revision = git(dir, &["rev-parse", "--verify", "HEAD"])?;
    if !matches!(revision.len(), 40 | 64) || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let short = &revision[..8];
    if local_source_changes(&root)? {
        Some((
            format!("{short}+local"),
            format!("{revision} (local source changes)"),
        ))
    } else {
        Some((short.to_owned(), revision))
    }
}

fn stamp_build(dir: &Path) {
    // The resource gate compares the actual executables, not source hashes.
    // Keep ordinary builds independent of Git metadata. Exact release/test
    // packages opt in explicitly, and local developers can do the same.
    println!("cargo:rerun-if-env-changed=MATHSAVER_BUILD_STAMP");
    let (short, full) = if env::var_os("MATHSAVER_BUILD_STAMP").is_some_and(|v| v == "1") {
        let root = dir.join("../..");
        for path in SOURCE_PATHS {
            watch_existing(&root.join(path));
        }
        build_revision(dir).unwrap_or_else(|| ("unknown".into(), "Unknown source revision".into()))
    } else {
        (
            "unstamped".into(),
            "Unstamped build (opt in with MATHSAVER_BUILD_STAMP=1)".into(),
        )
    };
    println!("cargo:rustc-env=MATHSAVER_BUILD_SHORT={short}");
    println!("cargo:rustc-env=MATHSAVER_BUILD_REVISION={full}");
}

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    stamp_build(&manifest);
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../collections");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files: Vec<_> = fs::read_dir(&root)
        .expect("collections directory must exist")
        .map(|r| r.unwrap().path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
        .collect();
    // Rust-only recurrence entries do not change the Legacy parametric JSON schema.
    let rust_root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("collections");
    println!("cargo:rerun-if-changed={}", rust_root.display());
    files.extend(
        fs::read_dir(&rust_root)
            .expect("Rust collections directory must exist")
            .map(|r| r.unwrap().path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json")),
    );
    files.sort_by_key(|p| {
        (
            match p.file_stem().and_then(|s| s.to_str()) {
                Some("r128-gosper") => 3,
                Some("r128-changing-attractor") => 4,
                Some("r102-recursive-nebula" | "r102-thomas-flow" | "r102-three-body-orbit") => 1,
                _ => 0,
            },
            p.file_stem().and_then(|s| s.to_str()) != Some("trefoil"),
            matches!(
                p.file_stem().and_then(|s| s.to_str()),
                Some("heighway-dragon")
            ),
            p.clone(),
        )
    });
    let mut source = String::from("const BUILTIN_JSON: &[&str] = &[\n");
    for p in files {
        let path = p.canonicalize().expect("collection path");
        println!("cargo:rerun-if-changed={}", path.display());
        source.push_str(&format!(
            "    include_str!({:?}),\n",
            path.to_string_lossy()
        ));
    }
    source.push_str("];\n");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("builtins.rs"),
        source,
    )
    .unwrap();
}
