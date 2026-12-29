use std::{env, fs, path::PathBuf};
fn main() {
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
                Some("r128-levy-c") => 2,
                Some("r128-gosper") => 3,
                Some("r128-changing-attractor") => 4,
                Some("r102-recursive-nebula" | "r102-thomas-flow" | "r102-three-body-orbit") => 1,
                _ => 0,
            },
            p.file_stem().and_then(|s| s.to_str()) != Some("trefoil"),
            matches!(
                p.file_stem().and_then(|s| s.to_str()),
                Some("koch-snowflake" | "heighway-dragon")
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
