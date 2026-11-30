// platform-only tests: the allocation comparison submits frames on Metal.
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
mod hosted;
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
mod hosted_assets;
#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_arch = "wasm32")]
mod web;

use super::Game;
use crate::Result;

impl Game {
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
    pub fn run(self) -> Result {
        self.__require_rules_pass()?;
        #[cfg(target_os = "macos")]
        return mac::launch(self);
        #[cfg(target_arch = "wasm32")]
        return web::launch(self);
        #[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
        Err(crate::Error::invalid(
            self.description.name,
            "this build has no game window on the current platform",
        ))
    }
}
