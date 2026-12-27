fn main() {
    println!("cargo:rerun-if-changed=native/overlay.m");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new()
            .file("native/overlay.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("ffc_macos_overlay");
        for framework in ["AppKit", "QuartzCore", "CoreGraphics"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
}
