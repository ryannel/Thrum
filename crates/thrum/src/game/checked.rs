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

    /// Keep what the game is at in this file, where the tool that started the program reads it.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let file = std::env::temp_dir().join(format!("thrum-pulse-{}", std::process::id()));
    /// let sketch = Game::new("Sketch").scene(|_: &mut Scene| {}).__watched_in(&file);
    /// sketch.test()?;
    /// // Only a `dev` build writes one.
    /// std::fs::remove_file(&file).ok();
    /// # thrum::Result::Ok(())
    /// ```
    #[doc(hidden)]
    pub fn __watched_in(self, file: &std::path::Path) -> Self {
        #[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
        crate::fault::beat(file);
        let _ = file;
        self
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
        let game = crate::fault::quietly(|| self.test())?;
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
        let scenes = scenes.collect::<Vec<_>>();
        let files = scenes.iter().flat_map(|(_, scene)| &scene.files);
        let mut notes: Vec<_> = files.flat_map(|file| file.unread()).collect();
        notes.extend(crate::scene::check::unread::notes(
            &scenes,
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
                content: game
                    .content
                    .iter()
                    .map(crate::content::Source::records)
                    .collect(),
                unlisted: crate::content::unlisted(
                    std::path::Path::new("assets/content"),
                    &game.content,
                ),
                #[cfg(feature = "multiplayer")]
                lobby: game.multiplayer.is_some(),
                #[cfg(not(feature = "multiplayer"))]
                lobby: false,
            },
        ));
        notes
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
                // A bracket with no name before it is shown as it was typed.
                let asked = if label.is_empty() { text } else { label };
                crate::error::unknown_name("scene", asked, known)
            })?;
        if index == 0 && !text.contains('(') {
            Ok((self.first)())
        } else {
            (names.authored)(text).map_err(|why| {
                crate::scene::authored::refused(label, text, &(names.fields)(), &why)
            })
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

#[cfg(test)]
mod tests {
    use crate::{Game, Id, Num, Scene, num, seconds};

    #[derive(crate::Scene, Default)]
    struct First;

    #[derive(crate::Content, crate::Data)]
    enum Ending {
        Fell { depth: u32 },
        Won,
    }

    #[derive(crate::Content)]
    struct Crew;

    #[derive(crate::Scene)]
    struct Ended {
        score: u32,
        height: Num,
        ending: Ending,
    }

    #[derive(crate::Scene)]
    struct Ashore(Id<Crew>, bool);

    impl Ashore {
        fn read(&self) -> (Id<Crew>, bool) {
            (self.0, self.1)
        }
    }

    #[derive(crate::Data)]
    enum Tide {
        Low,
    }

    #[derive(crate::Scene)]
    struct Sailed {
        after: crate::Seconds,
        tide: Tide,
    }

    #[derive(crate::Content, crate::Data)]
    enum Catch {
        Fish { r#type: u32 },
    }

    #[derive(crate::Scene)]
    struct Landed {
        r#type: u32,
        catch: Catch,
    }

    #[derive(crate::Scene)]
    struct Paired(u32, u32);

    /// A scene whose own default is not what its fields' types say, in a type that no text writes.
    #[derive(crate::Scene)]
    struct Meadow {
        above: u32,
        seed: u32,
        tide: Tide,
    }

    impl Default for Meadow {
        fn default() -> Self {
            Self {
                above: 5,
                seed: 7,
                tide: Tide::Low,
            }
        }
    }

    #[derive(crate::Scene)]
    struct Pair(u32, u32);

    impl Default for Pair {
        fn default() -> Self {
            Self(1, 2)
        }
    }

    fn refusal(text: &str) -> String {
        described()
            .authored_value(text)
            .err()
            .unwrap_or_else(|| panic!("{text} was accepted"))
            .to_string()
    }

    fn described() -> Game {
        Game::new("Authored scenes")
            .scene(|_: &mut Scene<First>| {})
            .scene(|_: &mut Scene<Ended>| {})
            .scene(|_: &mut Scene<Ashore>| {})
            .scene(|_: &mut Scene<Sailed>| {})
            .scene(|_: &mut Scene<Landed>| {})
            .scene(|_: &mut Scene<Paired>| {})
            .scene(|_: &mut Scene<Meadow>| {})
            .scene(|_: &mut Scene<Pair>| {})
    }

    #[test]
    fn a_field_left_out_is_what_the_scenes_own_default_says() {
        let meadow = |text| {
            let value = described().authored_value(text).expect(text);
            let meadow = value.any().downcast_ref::<Meadow>().expect("Meadow");
            assert_eq!(meadow.tide, Tide::Low);
            (meadow.above, meadow.seed)
        };
        assert_eq!(meadow("Meadow(above: 20)"), (20, 7));
        assert_eq!(meadow("Meadow()"), (5, 7));
        assert_eq!(meadow("Meadow"), (5, 7));
        let said = refusal("Meadow(abov: 20)");
        assert!(said.contains("left out takes its default"), "{said}");
        let value = described().authored_value("Pair").expect("its default");
        let pair = value.any().downcast_ref::<Pair>().expect("Pair");
        assert_eq!((pair.0, pair.1), (1, 2));
    }

    #[test]
    fn a_scene_named_without_its_values_names_them_with_an_example_that_works() {
        let example = "Ended(score: 3, height: 1.5, ending: Fell(depth: 3))";
        let wants = "score: u32, height: Num, ending: Ending";
        for text in ["Ended", "Ended(3, 4)", "Ended(score: \"three\")", "Ended("] {
            let said = refusal(text);
            assert!(said.starts_with("T0601: scene Ended:"), "{said}");
            for part in [wants, example, "that has a default may be left out"] {
                assert!(said.contains(part), "{part:?} is not in: {said}");
            }
            assert!(!said.contains("Expected opening"), "{said}");
        }
        let nameless = refusal("(3)");
        assert!(
            nameless.contains("(3): no scene by that name"),
            "{nameless}"
        );
        assert!(refusal("Ended").contains("none were given"));
        assert!(refusal("Ended(score: \"three\")").contains("field score"));
        let value = described().authored_value(example).expect("the example");
        let ended = value.any().downcast_ref::<Ended>().expect("Ended");
        assert_eq!((ended.score, ended.height), (3, num(1.5)));
        assert_eq!(ended.ending, Ending::Fell { depth: 3 });
        assert_ne!(ended.ending, Ending::Won);
        described()
            .authored_value("Ended(ending: Won)")
            .expect("a field with a default may be left out");
    }

    #[test]
    fn a_field_named_by_a_word_of_rust_is_written_plainly_and_the_example_works() {
        let example = "Landed(type: 3, catch: Fish(type: 3))";
        let said = refusal("Landed");
        assert!(said.contains(&format!("'{example}'")), "{said}");
        for text in [example, "Landed(r#type: 3, catch: Fish(r#type: 3))"] {
            let value = described().authored_value(text).expect(text);
            let landed = value.any().downcast_ref::<Landed>().expect("Landed");
            let Catch::Fish { r#type } = &landed.catch;
            assert_eq!((landed.r#type, *r#type), (3, 3));
        }
    }

    #[test]
    fn a_scene_given_too_few_values_says_so_plainly() {
        let said = refusal("Paired(3)");
        assert!(
            said.starts_with("T0601: scene Paired: expected 2 positional fields. Its fields are"),
            "{said}"
        );
        let paired = described().authored_value("Paired(3, 4)").expect("two");
        let paired = paired.any().downcast_ref::<Paired>().expect("Paired");
        assert_eq!((paired.0, paired.1), (3, 4));
    }

    #[test]
    fn a_misspelt_field_of_a_scene_is_not_left_at_its_default() {
        let said = refusal("Ended(scor: 3, ending: Won)");
        assert!(
            said.contains("scor") && said.contains("\"score\""),
            "{said}"
        );
    }

    #[test]
    fn a_scene_whose_values_only_the_game_knows_has_no_example() {
        let said = refusal("Ashore");
        for part in [
            "Id<Crew>, bool",
            "Give them in the parentheses of Ashore(..).",
        ] {
            assert!(said.contains(part), "{part:?} is not in: {said}");
        }
        let said = refusal("Sailed(after: 2.5)");
        assert!(said.contains("tide: Tide"), "{said}");
        assert!(refusal("First(3)").contains("write First alone"));
        // The fields are read by nothing else here.
        let sailed = Sailed {
            after: seconds(2.5),
            tide: Tide::Low,
        };
        assert_eq!((sailed.after, sailed.tide), (seconds(2.5), Tide::Low));
        let ashore = described().authored_value("Ashore(\"mate\", true)");
        let ashore = ashore.expect("a written scene");
        assert!(ashore.any().downcast_ref::<Ashore>().unwrap().read().1);
    }
}
