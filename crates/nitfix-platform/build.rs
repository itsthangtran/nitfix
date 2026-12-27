use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Compiles the window in `apple/UI` into a static library. A dynamic one would need the app to
/// give up library validation, because its signature carries no team.
fn main() {
    let sources = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("manifest dir")).join("../../apple/UI");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", sources.display());
    for name in ["DEVELOPER_DIR", "MACOSX_DEPLOYMENT_TARGET"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    let mut files: Vec<PathBuf> = fs::read_dir(&sources)
        .expect("read apple/UI")
        .map(|entry| entry.expect("read apple/UI").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "swift"))
        .collect();
    files.sort_unstable();

    let out = PathBuf::from(env::var("OUT_DIR").expect("out dir"));
    let sdk = xcrun(&["--sdk", "macosx", "--show-sdk-path"]);
    let release = env::var("PROFILE").is_ok_and(|profile| profile == "release");
    let target = format!("arm64-apple-macosx{}", env::var("MACOSX_DEPLOYMENT_TARGET").expect("deployment target"));
    let status = Command::new("xcrun")
        .args(["swiftc", "-emit-library", "-static", "-parse-as-library", "-module-name", "NitfixUI"])
        .args(["-swift-version", "6", "-warnings-as-errors", "-whole-module-optimization"])
        .arg(if release { "-O" } else { "-Onone" })
        .args(["-target", &target, "-sdk", &sdk, "-o"])
        .arg(out.join("libNitfixUI.a"))
        .args(&files)
        .status()
        .expect("run swiftc");
    assert!(status.success(), "swiftc failed");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=NitfixUI");
    // The object file names the frameworks and Swift libraries it needs; the linker finds them here.
    println!("cargo:rustc-link-search=native={sdk}/usr/lib/swift");
    // Optimized Swift calls the version check of clang's runtime, which rustc leaves out.
    println!("cargo:rustc-link-search=native={}", xcrun(&["clang", "--print-runtime-dir"]));
    println!("cargo:rustc-link-lib=static:-bundle=clang_rt.osx");
}

fn xcrun(arguments: &[&str]) -> String {
    let done = Command::new("xcrun").args(arguments).output().expect("run xcrun");
    assert!(done.status.success(), "xcrun {arguments:?} failed");
    String::from_utf8(done.stdout).expect("xcrun prints text").trim().to_owned()
}
