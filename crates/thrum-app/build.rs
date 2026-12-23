//! Compile the macOS qualification signpost bridge with the platform SDK macros.

fn main() {
    // Web's host-side rules probe runs validation, never the Metal renderer.
    println!("cargo:rustc-check-cfg=cfg(native_pinned_metal)");
    println!("cargo:rustc-check-cfg=cfg(live_shaders)");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos")
        && std::env::var_os("CARGO_FEATURE_LIVE_SHADERS").is_some()
    {
        println!("cargo:rustc-cfg=live_shaders");
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=THRUM_WEB_RULES_PROBE");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos")
        && std::env::var_os("CARGO_FEATURE_PINNED_METAL").is_some()
        && std::env::var_os("THRUM_WEB_RULES_PROBE").is_none()
    {
        println!("cargo:rustc-cfg=native_pinned_metal");
    }
    println!("cargo:rerun-if-env-changed=DOCS_RS");
    println!("cargo:rustc-check-cfg=cfg(native_qualification_signpost)");
    // docs.rs checks the Mac API from Linux without Apple SDK headers.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos")
        && std::env::var_os("DOCS_RS").is_none()
    {
        println!("cargo:rustc-cfg=native_qualification_signpost");
        println!("cargo:rerun-if-changed=src/app/qualification_signpost.c");
        cc::Build::new()
            .file("src/app/qualification_signpost.c")
            .warnings_into_errors(true)
            .compile("thrum_mac_qualification_signpost");
    }
}
