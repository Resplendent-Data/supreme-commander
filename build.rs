fn main() {
    println!("cargo:rustc-check-cfg=cfg(sparkle)");
    println!("cargo:rerun-if-env-changed=SPARKLE_DIR");
    println!("cargo:rerun-if-changed=src/sparkle.m");

    // Only app bundles ship the framework. Keep cargo run/test standalone.
    let Ok(dir) = std::env::var("SPARKLE_DIR") else {
        return;
    };
    cc::Build::new()
        .file("src/sparkle.m")
        .flag("-fobjc-arc")
        .flag("-fblocks")
        .flag(format!("-F{dir}"))
        .compile("sc_updater");
    println!("cargo:rustc-cfg=sparkle");
    println!("cargo:rustc-link-search=framework={dir}");
    println!("cargo:rustc-link-lib=framework=Sparkle");
    println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks");
}
