use super::Game;
use crate::{Error, Result};

impl Game {
    /// Start the game without a device for the startup checks in Cargo play.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let sketch = Game::new("Sketch").scene(|_: &mut Scene| {});
    /// assert!(sketch.__check_play().is_err());
    /// ```
    #[doc(hidden)]
    pub fn __check_play(self) -> Result {
        let mut game = self.checked_start()?;
        for line in game.idle_entities() {
            crate::notice::say(&format!("note: {line}"));
        }
        Ok(())
    }

    /// Start the game as `thrum check` does, and say what nothing in its description uses. The
    /// entities are left to the game that runs next, which says it of its own.
    pub(super) fn checked_start(self) -> Result<super::TestGame> {
        self.checked_digest()?;
        #[cfg(feature = "multiplayer")]
        self.check_multiplayer()?;
        let assets =
            super::assets::Assets::load(self.description.rules_module.expect("checked digest"))?;
        let unread = self.__unread();
        let game = self.test()?;
        assets.verify(&game)?;
        for line in unread {
            crate::notice::say(&format!("note: {line}"));
        }
        Ok(game)
    }

    /// What the game sends, keeps or describes that nothing in it reads, in a sentence each.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Resource)] struct Score(u32);
    /// let sketch = Game::new("Sketch").scene(|scene: &mut Scene| scene.resource(Score(0)));
    /// assert!(sketch.__unread()[0].starts_with("resource Score is provided"));
    /// ```
    #[doc(hidden)]
    #[must_use]
    pub fn __unread(&self) -> Vec<String> {
        let game = &self.description;
        let scenes = game.scenes.iter().filter_map(|scene| scene.as_ref().ok());
        crate::scene::check::unread::notes(
            &scenes.collect::<Vec<_>>(),
            &crate::scene::check::unread::Kept {
                resources: game
                    .resources
                    .iter()
                    .map(|value| (value.id(), value.name()))
                    .collect(),
                settings: game
                    .shared_settings
                    .iter()
                    .map(|setting| (setting.kind, setting.name))
                    .collect(),
                local_settings: game
                    .local_settings
                    .iter()
                    .map(|setting| (setting.kind, setting.name))
                    .collect(),
                captures: game
                    .captures
                    .iter()
                    .flat_map(super::save::Capture::signatures)
                    .collect(),
                saved: game
                    .persisted
                    .iter()
                    .map(super::save::Persisted::saves)
                    .collect(),
                #[cfg(feature = "multiplayer")]
                lobby: game.multiplayer.is_some(),
                #[cfg(not(feature = "multiplayer"))]
                lobby: false,
            },
        )
    }

    /// The canonical receipt checked by the installed command.
    ///
    /// ```
    /// assert_eq!(thrum::Game::new("Sketch").scene(|_: &mut thrum::Scene| {}).__rules_pass_digest(),None);
    /// ```
    #[doc(hidden)]
    pub fn __rules_pass_digest(&self) -> Option<&'static str> {
        self.description
            .rules_module
            .and_then(super::RulesModule::pass_digest)
    }

    /// Verify that the running program was built from rules that passed the profile.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let sketch = Game::new("Sketch").scene(|_: &mut Scene| {});
    /// assert!(sketch.__require_rules_pass().is_err());
    /// ```
    #[doc(hidden)]
    pub fn __require_rules_pass(&self) -> Result {
        #[cfg(all(feature = "dev", feature = "play", target_arch = "wasm32"))]
        if let Some(raw) = super::play::web::dev_string("thrumRulesPass") {
            let pass =
                serde_json::from_str(&raw).map_err(|_| missing_pass(&self.description.name))?;
            return self.verify_dev_rules(&pass);
        }
        let (digest, packaged_pass) = self.checked_digest()?;
        // Older checkout receipts are pinned to exact D1 bytes.
        let passed = |key| packaged_pass == Some(key) || has_local_pass(key);
        if passed(digest) || self.__rules_digest().is_some_and(passed) {
            return Ok(());
        }
        Err(missing_pass(&self.description.name))
    }

    #[cfg(feature = "dev")]
    #[cfg_attr(
        all(target_arch = "wasm32", not(feature = "play")),
        expect(dead_code, reason = "a page without a picture checks no candidate")
    )]
    pub(crate) fn verify_dev_rules(&self, pass: &serde_json::Value) -> Result {
        let module = self.require_rules_module()?;
        let expected = pass["module"]
            .as_str()
            .ok_or_else(|| missing_pass(&self.description.name))?;
        let digest = pass["digest"]
            .as_str()
            .ok_or_else(|| missing_pass(&self.description.name))?;
        if module.path().split_whitespace().collect::<String>() != expected
            || module.pass_digest() != Some(digest)
        {
            return Err(Error::refused(
                "T0211",
                &self.description.name,
                format!("the candidate does not match the checked rules module {expected}"),
                "Check rules_module! and save again.",
            ));
        }
        // A receipt key is a digest on both targets, never a path to open.
        let proof = pass["proof"]
            .as_str()
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| missing_pass(&self.description.name))?;
        #[cfg(target_arch = "wasm32")]
        let _ = proof;
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !std::env::current_exe().is_ok_and(|exe| {
                exe.ancestors().any(|dir| {
                    std::fs::read_to_string(dir.join("checked-rules/isolated").join(proof))
                        .is_ok_and(|text| text == digest)
                })
            }) {
                return Err(missing_pass(&self.description.name));
            }
        }
        Ok(())
    }

    pub(super) fn authored_value(&self, text: &str) -> Result<crate::runtime::ValueRef> {
        let label = text.split_once('(').map_or(text, |(label, _)| label).trim();
        let (index, names) = self
            .description
            .scenes
            .iter()
            .enumerate()
            .find_map(|(index, scene)| {
                let (names, scene) = scene.as_ref().ok()?;
                let name = scene.label.rsplit("::").next()?;
                (name == label).then_some((index, names))
            })
            .ok_or_else(|| {
                let scenes = self.description.scenes.iter();
                let known = scenes.filter_map(|scene| {
                    let (_, scene) = scene.as_ref().ok()?;
                    scene.label.rsplit("::").next()
                });
                crate::error::unknown_name("scene", label, known)
            })?;
        if index == 0 && !text.contains('(') {
            Ok((self.first)())
        } else {
            (names.authored)(text)
        }
    }

    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(super) fn start_authored(self, text: &str) -> Result<super::TestGame> {
        let value = self.authored_value(text)?;
        self.start(value, 0, super::DEFAULT_HISTORY)
    }

    fn checked_digest(&self) -> Result<(&'static str, Option<&'static str>)> {
        let module = self.require_rules_module()?;
        let digest = module
            .pass_digest()
            .ok_or_else(|| missing_pass(&self.description.name))?;
        Ok((digest, module.packaged_pass()))
    }

    pub(super) fn require_rules_module(&self) -> Result<crate::RulesModule> {
        self.description.rules_module.ok_or_else(|| {
            let mut callbacks = Vec::new();
            for (_, scene) in self
                .description
                .scenes
                .iter()
                .filter_map(|scene| scene.as_ref().ok())
            {
                scene.callback_names(&mut callbacks);
            }
            callbacks.sort_unstable();
            callbacks.dedup();
            Error::refused(
                "T0209",
                &self.description.name,
                format!(
                    "world-changing functions need a checked rules module ({})",
                    callbacks.join(", ")
                ),
                "Put them in mod rules { .. } and add .add(rules_module!(crate::rules)).",
            )
        })
    }
}

fn missing_pass(game: &str) -> Error {
    Error::refused(
        "T0211",
        game,
        "there is no passing rules check for the rules compiled into this program",
        "Run thrum check, or launch with thrum run.",
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn has_local_pass(digest: &str) -> bool {
    std::env::current_exe().is_ok_and(|executable| {
        executable.ancestors().any(|directory| {
            std::fs::read_to_string(directory.join("checked-rules").join(digest))
                .is_ok_and(|receipt| receipt.trim_end() == digest)
        })
    })
}

#[cfg(target_arch = "wasm32")]
fn has_local_pass(_: &str) -> bool {
    false
}
