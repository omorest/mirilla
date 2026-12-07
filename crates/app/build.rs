// screencapturekit links a Swift bridge; binaries must find the Swift runtime at load time.
// Link args set by a dependency's build script don't propagate, so we add the rpath here.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg-bins=-Wl,-rpath,/usr/lib/swift");
        println!("cargo:rustc-link-arg-examples=-Wl,-rpath,/usr/lib/swift");
    }
}
