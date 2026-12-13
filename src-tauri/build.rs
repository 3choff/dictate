use std::{env, fs, path::Path, process::Command};

fn run(program: &str, arguments: &[&str]) {
    let status = Command::new(program).args(arguments).status()
        .unwrap_or_else(|error| panic!("Could not run {program}: {error}"));
    assert!(status.success(), "{program} failed while building Dictate Live");
}

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=macos-input-method");
        println!("cargo:rerun-if-changed=icons/icon.png");
        let root = env::var("CARGO_MANIFEST_DIR").unwrap();
        let bundle = Path::new(&root).join("target/input-method/Dictate Input.app");
        let contents = bundle.join("Contents");
        let executable = contents.join("MacOS/DictateInput");
        fs::create_dir_all(contents.join("MacOS")).unwrap();
        fs::create_dir_all(contents.join("Resources")).unwrap();
        fs::copy("macos-input-method/Info.plist", contents.join("Info.plist")).unwrap();
        fs::copy("icons/icon.png", contents.join("Resources/icon.png")).unwrap();
        let architecture = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
        let swift_target = match architecture.as_str() {
            "aarch64" => "arm64-apple-macos11.0",
            "x86_64" => "x86_64-apple-macos11.0",
            _ => panic!("Unsupported macOS input-method architecture: {architecture}"),
        };
        run("xcrun", &["swiftc", "-swift-version", "5", "-O", "-target", swift_target,
            "-framework", "AppKit", "-framework", "InputMethodKit",
            "macos-input-method/main.swift", "-o", executable.to_str().unwrap()]);
        run("codesign", &["--force", "--sign", "-", "--timestamp=none", bundle.to_str().unwrap()]);
        println!("cargo:rustc-env=DICTATE_INPUT_METHOD_BUNDLE={}", bundle.display());
    }
    tauri_build::build()
}
