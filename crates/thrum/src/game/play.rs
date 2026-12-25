// platform-only tests: the allocation comparison submits frames on Metal.
#[cfg(any(target_os = "macos", target_os = "ios", target_arch = "wasm32"))]
pub(super) mod hosted;
#[cfg(any(target_os = "macos", target_os = "ios", target_arch = "wasm32"))]
mod hosted_assets;
#[cfg(target_os = "ios")]
mod ios;
// platform-only tests: the loader's place libraries in macOS's own format.
#[cfg(target_os = "macos")]
mod mac;
#[cfg(any(target_os = "macos", target_os = "ios", target_arch = "wasm32"))]
mod scene_entry;

// The cost record's row, shared by the Mac host and the web page.
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
mod costs;

#[cfg(target_arch = "wasm32")]
pub(super) mod web;
// platform-only tests: the shell whose window it speaks to is linked nowhere else.
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
mod window;

use super::Game;
use crate::Result;

/// Make a [`Game`] with the function of a dynamically loaded macOS development library, and deliver it.
///
/// ```
/// # #[cfg(all(feature = "dev", feature = "play", target_os = "macos"))]
/// fn deliver(game: fn() -> thrum::Game) {
///     thrum::__dev_deliver_game(game);
/// }
/// ```
#[cfg(all(feature = "dev", target_os = "macos"))]
#[doc(hidden)]
pub fn __dev_deliver_game(game: fn() -> Game) {
    mac::host_dylib::deliver_game(crate::fault::made(game));
}

/// Entry point for the persistent macOS two-part development host.
///
/// ```
/// # #[cfg(all(feature = "dev", feature = "play", target_os = "macos"))]
/// fn run_host() -> thrum::Result {
///     thrum::__dev_run_mac_host(std::path::Path::new("game.dylib"))
/// }
/// ```
///
/// # Errors
/// The initial game library could not be loaded or the host shell failed.
#[cfg(all(feature = "dev", target_os = "macos"))]
#[doc(hidden)]
pub fn __dev_run_mac_host(library: &std::path::Path) -> Result {
    mac::host_dylib::run_mac_host(library)
}

impl Game {
    /// Drive a warmed offscreen interval for the SDK allocation fixture.
    ///
    /// ```
    /// # #[cfg(target_os = "macos")]
    /// fn measure(game: thrum::Game) -> thrum::Result {
    ///     game.__measure_offscreen(60, 120, |_| None, |_, submit| submit())
    /// }
    /// ```
    ///
    /// # Errors
    /// Device startup or a frame submission failed.
    #[cfg(target_os = "macos")]
    #[doc(hidden)]
    pub fn __measure_offscreen(
        self,
        warmup: u32,
        pictures: u32,
        keys: impl Fn(u32) -> Option<(crate::Key, crate::Key)>,
        measure: impl FnOnce(&str, &mut dyn FnMut() -> Result) -> Result,
    ) -> Result {
        mac::measure(self, warmup, pictures, keys, measure)
    }

    /// Play the game through the platform's normal shell.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let sketch = Game::new("Rockfall").scene(|_: &mut Scene| {});
    /// assert!(sketch.run().is_err());
    /// ```
    ///
    /// # Errors
    /// The compiled rules have no passing check or the game cannot start on the current platform.
    #[cfg_attr(docsrs, doc(cfg(feature = "play")))]
    pub fn run(self) -> Result {
        #[cfg(all(feature = "dev", target_arch = "wasm32"))]
        if web::checking() {
            return web::validate(self);
        }
        #[cfg(all(feature = "multiplayer", target_os = "macos"))]
        if std::env::args_os().any(|argument| argument == "--thrum-serve") {
            return self.serve();
        }
        // A Mac program reads what it was started with first, and then asks for the pass.
        #[cfg(target_os = "macos")]
        return mac::launch(self);
        #[cfg(not(target_os = "macos"))]
        self.__require_rules_pass()?;
        #[cfg(target_os = "ios")]
        return ios::launch(self);
        #[cfg(target_arch = "wasm32")]
        return web::launch(self);
        #[cfg(not(any(target_os = "macos", target_os = "ios", target_arch = "wasm32")))]
        Err(crate::Error::invalid(
            self.description.name,
            "this build has no game window on the current platform",
        ))
    }
}
