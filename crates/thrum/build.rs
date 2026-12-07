//! Select the native backend for the SDK's normal Mac build.

fn main() {
    if std::env::var_os("CARGO_FEATURE_MULTIPLAYER").is_some() {
        thrum_build_id::emit(
            &["src", "build.rs"],
            &["src/bin", "src/game/play", "src/game/play.rs"],
        );
    }
    // Web's host-side rules probe runs validation, never the Metal renderer.
    println!("cargo:rustc-check-cfg=cfg(native_pinned_metal)");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=THRUM_WEB_RULES_PROBE");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos")
        && std::env::var_os("CARGO_FEATURE_PINNED_METAL").is_some()
        && std::env::var_os("THRUM_WEB_RULES_PROBE").is_none()
    {
        println!("cargo:rustc-cfg=native_pinned_metal");
    }
}
