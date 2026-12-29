fn main() {
    println!("cargo:rerun-if-changed=native/macos.m");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos")
        || std::env::var_os("CARGO_FEATURE_DESKTOP").is_none()
    {
        return;
    }
    cc::Build::new()
        .file("native/macos.m")
        .flag("-fobjc-arc")
        .flag("-fblocks")
        .compile("rune_macos");
    for framework in [
        "AVKit",
        "AVFoundation",
        "CoreMedia",
        "CoreGraphics",
        "UserNotifications",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
