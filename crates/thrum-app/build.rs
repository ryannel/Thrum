//! Compile the macOS qualification signpost bridge with the platform SDK macros.

fn main() {
    println!("cargo:rerun-if-env-changed=DOCS_RS");
    println!("cargo:rustc-check-cfg=cfg(native_qualification_signpost)");
    // docs.rs checks the Mac API from Linux without Apple SDK headers.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos")
        && std::env::var_os("DOCS_RS").is_none()
    {
        println!("cargo:rustc-cfg=native_qualification_signpost");
        cc::Build::new()
            .file("src/app/qualification_signpost.c")
            .warnings_into_errors(true)
            .compile("thrum_mac_qualification_signpost");
    }
}
