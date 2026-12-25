use std::{env, fs, path::Path};

/// Turns the evidence file names into the sorted list of verified feature slugs.
fn main() {
    let dir = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("manifest dir")).join("../../verification/evidence");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut slugs: Vec<String> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.expect("read evidence entry").file_name().into_string().ok())
        .filter_map(|name| name.strip_suffix(".json").map(str::to_owned))
        .collect();
    slugs.sort_unstable();
    let out = Path::new(&env::var("OUT_DIR").expect("out dir")).join("verified.rs");
    fs::write(out, format!("static VERIFIED: &[&str] = &{slugs:?};\n")).expect("write verified list");
}
