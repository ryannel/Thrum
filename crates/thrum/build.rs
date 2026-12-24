//! Select the native backend for the SDK's normal Mac build.

fn main() {
    if std::env::var_os("CARGO_FEATURE_MULTIPLAYER").is_some() {
        thrum_build_id::emit(
            &["src", "build.rs"],
            &["src/bin", "src/game/play", "src/game/play.rs"],
        );
    }
    println!("cargo:rustc-check-cfg=cfg(native_pinned_metal)");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos")
        && std::env::var_os("CARGO_FEATURE_PINNED_METAL").is_some()
    {
        println!("cargo:rustc-cfg=native_pinned_metal");
    }
}
