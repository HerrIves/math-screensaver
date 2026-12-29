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

// A revision is evidence about the compiled source, not a release number or
// a runtime lookup. Cargo must rerun this when a reused checkout changes HEAD
// or a source edit is made/reverted, including a linked Git worktree.
fn build_revision(dir: &Path) -> Option<(String, String)> {
    let root = dir.join("../..").canonicalize().ok()?;
    let marker = root.join(".git");
    if !marker.exists() || marker.is_file() {
        println!("cargo:rerun-if-changed={}", marker.display());
    }
    let actual = PathBuf::from(git(dir, &["rev-parse", "--show-toplevel"])?);
    if actual.canonicalize().ok()? != root {
        return None;
    }
    for name in ["HEAD", "index", "refs", "packed-refs"] {
        let path = dir.join(git(dir, &["rev-parse", "--git-path", name])?);
        if path.exists() {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
    let revision = git(dir, &["rev-parse", "--verify", "HEAD"])?;
    if !matches!(revision.len(), 40 | 64) || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let status = git(
        dir,
        &[
            "status",
            "--porcelain",
            "--untracked-files=normal",
            "--",
            "src",
            "fonts",
            "collections",
            "Cargo.toml",
            "Cargo.lock",
            "build.rs",
            "../../collections",
        ],
    )?;
    let short = &revision[..8];
    if status.is_empty() {
        Some((short.to_owned(), revision))
    } else {
        Some((
            format!("{short}+local"),
            format!("{revision} (local source changes)"),
        ))
    }
}

fn stamp_build(dir: &Path) {
    for path in ["src", "fonts", "Cargo.toml", "Cargo.lock", "build.rs"] {
        println!("cargo:rerun-if-changed={}", dir.join(path).display());
    }
    let (short, full) =
        build_revision(dir).unwrap_or_else(|| ("unknown".into(), "Unknown source revision".into()));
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
