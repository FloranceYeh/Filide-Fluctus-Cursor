fn main() {
    println!("cargo:rerun-if-changed=native/overlay.m");
    println!("cargo:rerun-if-changed=native/status.m");
    println!("cargo:rerun-if-changed=native/http.m");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new()
            .file("native/overlay.m")
            .file("native/status.m")
            .file("native/http.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("ffc_macos_overlay");
        for framework in [
            "AppKit",
            "QuartzCore",
            "CoreGraphics",
            "Foundation",
            "Carbon",
        ] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
}
