fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS");
    // screencapturekit links a Swift bridge; binaries must find the Swift runtime at load time.
    // Link args set by a dependency's build script don't propagate, so we add the rpath here.
    if target_os.as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg-bins=-Wl,-rpath,/usr/lib/swift");
        println!("cargo:rustc-link-arg-examples=-Wl,-rpath,/usr/lib/swift");
    }
    // Windows: declare per-monitor DPI awareness, Windows 10+ and modern common controls.
    if target_os.as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/windows/mirilla.manifest");
        println!("cargo:rerun-if-changed={}", manifest.display());
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest.display()
        );
    }
}
