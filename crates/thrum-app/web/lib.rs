//! An internal part of [Thrum](https://github.com/ryannel/Thrum), not a standalone API.
//!
//! The files of a [release page](https://github.com/ryannel/Thrum/blob/main/docs/plans/PLATFORM-RUNTIME-WEB/DESIGN.md#the-release-page-wp5),
//! as `thrum-cook release-folder` writes them. They live with `thrum-app`'s other page files, in a
//! package of their own so that the cooker carries them without the engine's renderer.

/// The page itself, with a `%NAME%` place for each value a folder fills in.
pub const INDEX_HTML: &str = include_str!("release/index.html");

/// The page's scripts by name. They sit in one folder with the scene's own scripts.
pub const SCRIPTS: [(&str, &str); 4] = [
    ("page.js", include_str!("release/page.js")),
    ("release.js", include_str!("release/release.js")),
    ("host-page.js", include_str!("host-page.js")),
    ("thrum-controls.js", thrum_controls::WEB_VIEW_JS),
];
