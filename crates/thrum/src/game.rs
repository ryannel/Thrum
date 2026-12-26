use std::{
    any::{Any, TypeId},
    num::NonZeroUsize,
    sync::{Arc, Mutex},
};

use thrum_core::{
    WorldEpoch,
    sim::{ExecutionMode, GameRuntime, HistoryError, HistoryGame, RuntimeHistory},
};

use crate::{
    Component, Data, Entities, Entity, Error, Event, Filter, PhaseType, ResMut, Resource, Result,
    Scene, SceneType, Seconds, Spawn,
    frame::events::{EventRing, Keep},
    names::type_name,
    player::{FIRST_SEATS, Roster, RosterChange, SEAT_COUNT, TickInputs},
    prefab::{Authored, Catalog, Fields},
    rule::{
        Invocation, ReadContextParts, RuleFunction, RuleNames, RuleOrigin, RuleShape,
        access::{self, Column},
        params::Context,
        query::matching,
    },
    runtime::{
        Authority, Candidate, EventBuffers, Operation, State, Transition, ValueRef,
        collect_entities, operation_result,
    },
    scene::{Definition, Names, Program, SceneDescription, SceneNames},
    settings::For,
};

const DEFAULT_HISTORY: NonZeroUsize = NonZeroUsize::new(512).expect("positive history");

mod assets;
pub(crate) mod figures;
#[doc(hidden)]
pub use assets::__verify_cooked_music;
mod bindings;
mod camera;
mod camera3d;
mod checked;
#[cfg(feature = "dev")]
pub(crate) mod dev;
#[cfg(all(feature = "dev", feature = "play"))]
pub(crate) use dev::stopped::refusal;
#[cfg(test)]
mod event_tests;
#[cfg(test)]
mod wheel_tests;
#[cfg(feature = "dev")]
pub(crate) use dev::{
    hands::{Hand, Hands},
    stopped::Stopped,
};
mod idle;
mod input;
mod labels;
mod leaving;
#[cfg(feature = "sound")]
mod listen;
mod models;
#[cfg(feature = "multiplayer")]
pub(crate) mod multiplayer;
#[cfg(feature = "multiplayer")]
pub use multiplayer::{
    HostPanel, Invite, Link, Lobby, MatchPose, Multiplayer, Pausing, Peer, Session, SessionState,
    StandardLobby, TestMatch, TestMatchSetup, TestService,
};
mod playtest;
pub use playtest::{Measured, Playtest, PlaytestNumber};
pub(crate) mod recording;
pub use recording::Recording;
#[cfg(feature = "play")]
mod play;
#[cfg(all(
    feature = "play",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
pub(crate) use play::hosted::drawn3d::{HOST_DRAWN3D, HostDrawn3d};
#[cfg(all(feature = "dev", feature = "play", target_arch = "wasm32"))]
pub(crate) use play::web::dev_string;
pub(crate) mod reload;
#[cfg(all(feature = "dev", feature = "play", target_os = "macos"))]
pub use play::{__dev_deliver_game, __dev_run_mac_host};
pub(crate) mod restart;
#[cfg(test)]
mod rope_tests;
mod rules_module;
pub(crate) mod save;
mod screen;
mod screen_events;
pub(crate) mod seating;
mod settings;
mod work;
pub use input::{Steering, TestPlayer};
pub use rules_module::RulesModule;
pub use screen::TestScreen;
pub use seating::{LocalPlayers, Split, TestPad};

macro_rules! example {
    ($description:literal; $fence:literal; $($code:expr),+ $(,)?) => {
        concat!($description, "\n\n```", $fence, "\n# use thrum::prelude::*;\n",
                $($code, "\n",)+ "```\n")
    };
    ($description:literal, $($code:expr),+ $(,)?) => {
        example!($description; ""; $($code),+)
    };
}

macro_rules! harness_example {
    ($description:literal, $($code:expr),+ $(,)?) => {
        example!($description,
            "# #[derive(Component)] struct Health(u32);",
            "# #[derive(Resource)] struct Score(u32);",
            "# #[derive(Event)] struct Point;",
            "# #[derive(Scene)] struct Finished(u32);",
            "# #[derive(Phase)] enum Stage { Play, Overtime }",
            "# fn play(scene: &mut Scene) {",
            "#     scene.phases(Stage::Play);",
            "#     scene.phase(Stage::Overtime);",
            "#     scene.rules(|mut emit: Emit<Point>| emit.send(Point));",
            "# }",
            "# let mut game = Game::new(\"Example\").tick_rate(1).resource(Score(0))",
            "#     .component::<Health>().scene(play).scene(|_: &mut Scene<Finished>| {})",
            "#     .test().unwrap();",
            $($code),+)
    };
}

struct Description {
    name: String,
    scenes: Vec<Result<(SceneNames, Definition)>>,
    columns: Vec<Column>,
    resources: Vec<ValueRef>,
    prefabs: Vec<Authored>,
    content: Vec<crate::content::Source>,
    fixtures: Vec<crate::content::Fixture>,
    #[cfg(feature = "dev")]
    active_content: Option<Arc<crate::content::Catalog>>,
    settings: Vec<Result>,
    local_settings: Vec<crate::settings::Local>,
    shared_settings: Vec<crate::settings::Shared>,
    capacity: u32,
    /// How a 3D game says its scenes are drawn, if it does.
    look: Option<crate::Look>,
    #[cfg(feature = "dev")]
    look_made: crate::made::Made,
    theme: crate::Theme,
    /// How many may play at one machine, if the game says.
    local_players: Option<LocalPlayers>,
    rate: u32,
    library_set: usize,
    rules_module: Option<RulesModule>,
    persisted: Vec<save::Persisted>,
    captures: Vec<save::Capture>,
    save_setup: save::Setup,
    #[cfg(feature = "multiplayer")]
    multiplayer: Option<Multiplayer>,
    #[cfg(feature = "multiplayer")]
    lobby_start: Option<ValueRef>,
    #[cfg(feature = "multiplayer")]
    lobby_checkpoint: Option<multiplayer::lobby::Continue>,
    #[cfg(feature = "multiplayer")]
    lobby_setup: Option<multiplayer::lobby::SetupWire>,
    #[cfg(feature = "multiplayer")]
    lobby_selector: Option<multiplayer::lobby::SetupSelector>,
    #[cfg(feature = "dev")]
    dev_key: Option<crate::Key>,
    #[cfg(feature = "dev")]
    playtests: Vec<playtest::Scenario>,
}

#[doc = example!("A game described in Rust, ready to start in a test.", "let game: Game = Game::new(\"Example\").scene(|_: &mut Scene| {});")]
#[must_use]
pub struct Game {
    description: Description,
    first: fn() -> ValueRef,
}

#[doc = example!("A game before its first scene is registered.", "let game: thrum::NewGame = Game::new(\"Example\");", "let _game = game.scene(|_: &mut Scene| {});")]
#[must_use]
pub struct NewGame(Description);

/// Keep the drawing of cooked models in this program. `__models!` calls it at startup.
///
/// ```
/// thrum::__derive::link_models();
/// ```
pub fn link_models() {
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    play::hosted::props::install();
}

/// Keep the walking of figures in this program. `__figures!` calls it at startup.
///
/// ```
/// thrum::__derive::link_figures();
/// ```
pub fn link_figures() {
    #[cfg(feature = "play")]
    figures::host::install();
}

/// Keep the swinging of cloths in this program. `__cloths!` calls it at startup.
///
/// ```
/// thrum::__derive::link_cloths();
/// ```
pub fn link_cloths() {
    #[cfg(feature = "play")]
    figures::cloths::install();
}

/// A rules-module declaration or function supplying part of a game description.
#[doc(hidden)]
///
/// ```
/// use thrum::{Game, Scene};
/// let _ = Game::new("Arena").scene(|_: &mut Scene| {}).add(|game: Game| game.tick_rate(30));
/// ```
pub trait GamePart<G> {
    /// Apply this part to the description.
    ///
    /// ```
    /// use thrum::__derive::GamePart;
    /// assert_eq!((|value: u32| value + 1).apply(2), 3);
    /// ```
    fn apply(self, game: G) -> G;
}

impl<G, F: FnOnce(G) -> G> GamePart<G> for F {
    fn apply(self, game: G) -> G {
        self(game)
    }
}

impl Game {
    /// Choose the key that opens the tools page in a game started by the tool.
    ///
    /// The default is F1. Choose `None` to leave the page accessible only through the tool.
    ///
    /// F2, or F1 when the tools are on F2, keeps what was just played and gives its marker. A game
    /// with an action on that key has it for itself, and `None` leaves both keys to the game.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let game = Game::new("Arena").scene(|_: &mut Scene| {}).dev_key(Some(Key::F2));
    /// let _game = game.dev_key(None);
    /// ```
    pub fn dev_key(mut self, key: Option<crate::Key>) -> Self {
        #[cfg(feature = "dev")]
        {
            self.description.dev_key = key;
        }
        #[cfg(not(feature = "dev"))]
        let _ = (&mut self, key);
        self
    }

    /// Capacity of a game that does not set `max_entities`.
    ///
    /// ```
    /// let _default_slots = thrum::Game::DEFAULT_MAX_ENTITIES;
    /// ```
    pub const DEFAULT_MAX_ENTITIES: u32 = 256;

    /// Say how many people may play at one machine. A game with `multiplayer` seats as many as its
    /// matches do unless it says otherwise, and any other game seats one.
    ///
    /// Somebody presses Start on a second pad and says yes to the card that asks. They are then one
    /// more player: the scene's `spawn` runs for them, and their pad drives its `control`.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _duel = Game::new("Duel").local_players(LocalPlayers::up_to(2)).scene(|_: &mut Scene| {});
    /// ```
    pub fn local_players(mut self, players: LocalPlayers) -> Self {
        self.description.local_players = Some(players);
        self
    }

    /// Report the declaration on the returned game for the rules checker.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let game = Game::new("Sketch").scene(|_: &mut Scene| {});
    /// assert_eq!(game.__declared_rules_path(), None);
    /// ```
    #[doc(hidden)]
    pub fn __declared_rules_path(&self) -> Option<&'static str> {
        self.description.rules_module.map(RulesModule::path)
    }

    /// The game's name, the colours of its interface as a page writes them, and whether it has a 3D
    /// scene, in JSON.
    ///
    /// ```
    /// use thrum::{Color, Game, Scene, Theme};
    /// let game = Game::new("Sketch").theme(Theme::new().accent(Color::hex(0x12ab9f)));
    /// let face = game.scene(|_: &mut Scene| {}).__face();
    /// assert!(face.contains("\"Sketch\"") && face.contains("\"#12ab9f\""));
    /// assert!(face.contains("\"is_3d\":false"));
    /// ```
    #[doc(hidden)]
    pub fn __face(&self) -> String {
        let theme = &self.description.theme;
        serde_json::json!({
            "name": self.description.name,
            "panel": theme.panel.css(),
            "ink": theme.ink.css(),
            "accent": theme.accent.css(),
            "is_3d": self.description.scenes.iter().flatten().any(|(_, scene)| scene.is_3d()),
        })
        .to_string()
    }

    /// Return the portable rules digest captured when the game compiled.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let game = Game::new("Sketch").scene(|_: &mut Scene| {});
    /// assert_eq!(game.__rules_digest(), None);
    /// ```
    #[doc(hidden)]
    pub fn __rules_digest(&self) -> Option<&'static str> {
        self.description.rules_module.and_then(RulesModule::digest)
    }

    /// Describe a new game.
    /// ```
    /// use thrum::{Game, Scene};
    /// let _game = Game::new("Rockfall").scene(|_: &mut Scene| {});
    /// ```
    #[expect(
        clippy::new_ret_no_self,
        reason = "the first scene is statically required to have a default"
    )]
    pub fn new(name: impl Into<String>) -> NewGame {
        NewGame(Description {
            name: name.into(),
            scenes: Vec::new(),
            columns: Vec::new(),
            resources: Vec::new(),
            prefabs: Vec::new(),
            content: Vec::new(),
            fixtures: Vec::new(),
            #[cfg(feature = "dev")]
            active_content: None,
            settings: Vec::new(),
            local_settings: Vec::new(),
            shared_settings: Vec::new(),
            capacity: Self::DEFAULT_MAX_ENTITIES,
            look: None,
            #[cfg(feature = "dev")]
            look_made: crate::made::Made::default(),
            theme: crate::Theme::new(),
            local_players: None,
            rate: 60,
            library_set: crate::library::current(),
            rules_module: None,
            persisted: Vec::new(),
            captures: Vec::new(),
            save_setup: save::Setup::default(),
            #[cfg(feature = "multiplayer")]
            multiplayer: None,
            #[cfg(feature = "multiplayer")]
            lobby_start: None,
            #[cfg(feature = "multiplayer")]
            lobby_checkpoint: None,
            #[cfg(feature = "multiplayer")]
            lobby_setup: None,
            #[cfg(feature = "multiplayer")]
            lobby_selector: None,
            #[cfg(feature = "dev")]
            dev_key: Some(crate::Key::F1),
            #[cfg(feature = "dev")]
            playtests: Vec::new(),
        })
    }

    #[doc = example!("Append another scene description.", "# #[derive(Scene)] struct Finished;", "let _game = Game::new(\"Example\").scene(|_: &mut Scene| {})", "    .scene(|_: &mut Scene<Finished>| {});")]
    pub fn scene<S: SceneType, M>(mut self, description: impl SceneDescription<S, M>) -> Self {
        self.description.scene(description);
        self
    }

    #[doc = example!("Start a headless game in the first scene's default value.", "# #[derive(Scene, Default)] struct Play;", "let game = Game::new(\"Example\").scene(|_: &mut Scene<Play>| {}).test().unwrap();", "assert!(game.in_scene::<Play>());")]
    /// # Errors
    /// The description or its initial scene is invalid.
    pub fn test(self) -> Result<TestGame> {
        {
            let first = (self.first)();
            self.start(first, 0, DEFAULT_HISTORY)
        }
    }

    #[doc = example!("Start a headless game in a named scene and value.", "# #[derive(Scene)] struct Finished(u32);", "let game = Game::new(\"Example\").scene(|_: &mut Scene| {})", "    .scene(|_: &mut Scene<Finished>| {}).test_in(Finished(9)).unwrap();", "assert_eq!(game.scene::<Finished>().unwrap().0, 9);")]
    /// # Errors
    /// The requested scene or the game description is invalid.
    pub fn test_in(self, scene: impl SceneType) -> Result<TestGame> {
        self.start(Arc::new(scene), 0, DEFAULT_HISTORY)
    }

    #[doc = example!("Set the fixtures of a windowless test before starting it.", "let setup = Game::new(\"Example\").scene(|_: &mut Scene| {}).test_setup();", "let _game = setup.seed(17).start().unwrap();")]
    pub fn test_setup(self) -> TestSetup {
        TestSetup {
            game: self,
            seed: 0,
            history_ticks: DEFAULT_HISTORY,
            settings_path: None,
            effects_dir: None,
        }
    }

    fn start(self, value: ValueRef, seed: u64, history_ticks: NonZeroUsize) -> Result<TestGame> {
        self.start_with_entry(value, seed, history_ticks, &restart::Entry::Ordinary)
    }

    fn start_with_entry(
        self,
        value: ValueRef,
        seed: u64,
        history_ticks: NonZeroUsize,
        entry: &restart::Entry,
    ) -> Result<TestGame> {
        self.boot(value, seed, history_ticks, entry)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "ordered startup of the initial committed world and its screen"
    )]
    fn boot(
        self,
        mut value: ValueRef,
        seed: u64,
        history_ticks: NonZeroUsize,
        entry: &restart::Entry,
    ) -> Result<TestGame> {
        // The service and page addresses are refused at startup on every target.
        #[cfg(feature = "multiplayer")]
        if let Some(options) = &self.description.multiplayer {
            options.validate_addresses(&self.description)?;
        }
        #[cfg(feature = "multiplayer")]
        let match_declaration = self
            .description
            .multiplayer
            .as_ref()
            .map(|_| multiplayer::identity::describe(&self))
            .transpose()?;
        let Description {
            name,
            scenes,
            mut columns,
            resources,
            capacity,
            look,
            #[cfg(feature = "dev")]
            look_made,
            theme,
            local_players,
            rate,
            library_set,
            prefabs,
            rules_module,
            persisted,
            captures,
            save_setup,
            #[cfg(feature = "multiplayer")]
            multiplayer,
            #[cfg(feature = "multiplayer")]
            lobby_start,
            #[cfg(feature = "multiplayer")]
            mut lobby_checkpoint,
            #[cfg(feature = "multiplayer")]
            lobby_setup,
            #[cfg(feature = "multiplayer")]
            lobby_selector,
            content,
            fixtures,
            #[cfg(feature = "dev")]
            active_content,
            settings,
            local_settings,
            shared_settings,
            #[cfg(feature = "dev")]
            dev_key,
            #[cfg(feature = "dev")]
                playtests: _,
        } = self.description;
        if rate == 0 || rate > 1_000_000_000 {
            return Err(Error::refused(
                "T0200",
                name,
                "invalid tick rate",
                "Use a positive tick rate of at most one billion ticks per second.",
            ));
        }
        #[cfg(feature = "multiplayer")]
        if let Some(selector) = &lobby_selector {
            selector.check(rules_module)?;
            if lobby_setup.is_none_or(|wire| wire.kind != selector.setup.kind) {
                return Err(Error::invalid(
                    "Lobby",
                    "the Start selector and host panel use different setup types",
                ));
            }
        }
        let scenes = scenes.into_iter().collect::<Result<Vec<_>>>()?;
        settings.into_iter().collect::<Result<()>>()?;
        for (_, scene) in &scenes {
            scene.tiles.validate()?;
            if scene.camera.is_some_and(crate::Camera2d::follows_level) && !scene.has_level() {
                return Err(Error::refused(
                    "T0214",
                    scene.label,
                    "the camera says .inside_level() and the scene has no level",
                    "Give the scene a level with scene.tiles(..), or name the camera's rectangle with .inside(rect).",
                ));
            }
        }
        crate::scene::check::kind::scenes(&scenes, look.is_some())?;
        crate::scene::check::unread::accepted(&scenes)?;
        let characters = scenes
            .iter()
            .try_for_each(|(_, scene)| crate::scene::check::kind::characters(scene));
        let files = || scenes.iter().flat_map(|(_, scene)| &scene.files);
        let shaped = |prefab: u128| files().any(|file| file.shapes(prefab));
        let prefabs = Catalog::compile(prefabs, library_set, &shaped)?;
        files().try_for_each(|file| file.check(&prefabs))?;
        let initial_values = std::iter::once(value.as_ref()).chain(
            resources
                .iter()
                .chain(scenes.iter().flat_map(|(_, scene)| &scene.resources))
                .chain(scenes.iter().flat_map(|(scene, _)| &scene.phase_values))
                .map(Arc::as_ref),
        );
        let compile_content = || {
            let embedded = rules_module.and_then(RulesModule::content);
            #[cfg(all(feature = "dev", feature = "play", target_arch = "wasm32"))]
            let live_content = dev_string("thrumContent");
            #[cfg(all(feature = "dev", feature = "play", target_arch = "wasm32"))]
            let embedded = embedded.or(live_content.as_deref());
            let embedded = embedded
                .map(serde_json::from_str)
                .transpose()
                .map_err(|error| Error::invalid("embedded content", error.to_string()))?;
            crate::content::Catalog::compile(
                content,
                fixtures,
                embedded.as_ref(),
                initial_values,
                &prefabs,
                library_set,
                |glyph| scenes.iter().any(|(_, scene)| scene.tiles.names(glyph)),
            )
        };
        #[cfg(feature = "dev")]
        let content = match active_content {
            Some(content) => content,
            None => compile_content()?,
        };
        #[cfg(not(feature = "dev"))]
        let content = compile_content()?;
        let restart_warning = entry.select(&mut value, &scenes, &content)?;
        let (names, mut scenes): (Vec<_>, Vec<_>) = scenes.into_iter().unzip();
        let index = names
            .iter()
            .position(|known| known.id == value.id())
            .ok_or_else(|| {
                Error::refused(
                    "T0305",
                    value.name(),
                    "the requested initial scene was never registered",
                    "Add its description with Game::scene(..).",
                )
            })?;
        let mut state = State {
            seed,
            ..State::default()
        };
        entry.restore_counts(&mut state);
        for resource in &resources {
            crate::runtime::check_value(resource.as_ref())?;
            state.resources.install(resource.as_ref(), false);
        }
        let mut storage = save_setup.start(persisted, &shared_settings, &mut state, &content)?;
        let _ = &mut storage;
        #[cfg(feature = "multiplayer")]
        let profiles = storage.profiles();
        #[cfg(feature = "multiplayer")]
        if !profiles.is_empty() {
            state
                .resources
                .install(&save::profile::Intake::default(), false);
        }
        let mut decoders = save::check_captures(&captures, rules_module, &mut columns)?;
        let _ = &mut decoders;
        #[cfg(feature = "multiplayer")]
        if let Some(checkpoint) = &lobby_checkpoint {
            checkpoint.check(rules_module)?;
            checkpoint.register(&mut decoders, &mut columns);
        }
        let global = state.resources.types();
        let deep = scenes.iter().any(Definition::is_3d);
        let sky_alone = || crate::Camera3d::looking_at([0.0, 2.0, 0.0], [0.0, 8.0, -10.0]);
        let views: Vec<_> = scenes
            .iter()
            .map(|scene| screen::SceneView {
                shader: scene.shader,
                camera: scene.camera.unwrap_or_default(),
                // Every scene of a 3D game has a view, so one with only an interface shows it
                // over the sky, with no edge of the planet across it.
                camera3d: scene.camera3d.or_else(|| deep.then(sky_alone)),
                aimed: scene.camera3d.is_some()
                    || scene
                        .frames
                        .iter()
                        .any(|frame| frame.takes_screen(TypeId::of::<crate::Camera3d>())),
                sky: scene.sky.unwrap_or_default(),
                #[cfg(feature = "dev")]
                lines: scene.lines,
                #[cfg(feature = "dev")]
                setters: scene.setters(),
                ground: scene.ground.clone(),
                acoustics: scene.acoustics.clone().unwrap_or_default(),
                lens: scene.lens,
                music: scene.music,
                background: scene.background.unwrap_or(crate::Color::NIGHT),
                context: scene.context.unwrap_or_default(),
                lighting: scene.lighting,
                players: scene.players,
                max_particles: scene
                    .max_particles
                    .unwrap_or(crate::frame::particle::DEFAULT_MAX_PARTICLES),
                has_max_particles: scene.max_particles.is_some(),
                label: scene.label,
                models: scene.models.clone(),
                leads: names
                    .iter()
                    .enumerate()
                    .filter(|(_, known)| scene.accepts.contains_key(&known.id))
                    .map(|(index, _)| index)
                    .collect(),
            })
            .collect();
        let visible = scenes
            .iter()
            .any(|scene| scene.camera.is_some() || scene.is_3d() || !scene.frames.is_empty());
        if visible {
            let flat = [
                Column::of::<crate::Transform2d>(),
                Column::of::<crate::Shape2d>(),
                Column::of::<crate::Sprite>(),
                Column::of::<crate::Sound>(),
                Column::of::<crate::Light2d>(),
            ];
            for column in flat.into_iter().chain(model_columns(deep)) {
                if !columns
                    .iter()
                    .any(|registered| registered.key == column.key)
                {
                    columns.push(column);
                }
            }
        }
        let party = crate::scene::check::together::Party::of(&scenes, local_players)?;
        let mut frames: Vec<_> = scenes
            .iter_mut()
            .map(|scene| std::mem::take(&mut scene.frames))
            .collect();
        let assets = self
            .description
            .rules_module
            .and_then(|module| assets::Assets::load(module).ok())
            .unwrap_or_default();
        #[cfg_attr(
            target_arch = "wasm32",
            expect(unused_mut, reason = "native fallback loads from assets directory")
        )]
        let mut effects = assets.effects.clone();
        #[cfg(not(target_arch = "wasm32"))]
        if effects.is_empty()
            && let Ok(root) = std::env::current_dir()
        {
            let assets_dir = root.join("assets");
            if assets_dir.is_dir()
                && let Ok(loaded) = crate::frame::particle::load_effects_from_dir(&assets_dir)
            {
                effects = loaded;
            }
        }
        // The SDK registers the mix for every game with sound, and particle amount for games with effects.
        let mut local_settings = local_settings;
        let mix = crate::settings::Local::of::<crate::Mix>(For::Player);
        if frames
            .iter()
            .any(|frames| crate::frame::ScreenState::makes_sound(frames))
            && !local_settings.iter().any(|local| local.kind == mix.kind)
        {
            local_settings.push(mix);
        }
        let particles_setting =
            crate::settings::Local::of::<crate::frame::particle::Particles>(For::Player);
        if (!effects.is_empty() || views.iter().any(|view| view.has_max_particles))
            && !local_settings
                .iter()
                .any(|local| local.kind == particles_setting.kind)
        {
            local_settings.push(particles_setting);
        }
        if frames.iter().flatten().any(crate::frame::menu::is_used) {
            for own in crate::frame::menu::own_options() {
                if !local_settings.iter().any(|local| local.kind == own.kind) {
                    local_settings.push(own);
                }
            }
        }
        let frame_columns: Vec<_> = frames
            .iter()
            .flatten()
            .flat_map(|callback| callback.columns.iter().copied())
            .collect();
        for column in &frame_columns {
            if !columns.iter().any(|known| known.key == column.key) {
                columns.push(*column);
            }
        }
        let mut events = frames
            .iter()
            .flatten()
            // What draws in 3D can name an entity that went in this tick.
            .any(|callback| {
                callback.reads_events || callback.needs.iter().any(crate::frame::Need::draws3d)
            })
            .then(EventRing::default);
        let (mut program, mut registry, systems) = Program::compile(
            Names(names),
            scenes,
            columns,
            &global,
            rate,
            prefabs,
            content,
            capacity as usize,
            rules_module,
            library_set,
        )?;
        characters?;
        for (scene, frames) in frames.iter().enumerate() {
            crate::scene::check::frames(&program, scene, frames, &global)?;
        }
        #[cfg(feature = "multiplayer")]
        let match_seats = multiplayer.as_ref().map(Multiplayer::seat_limit);
        #[cfg(not(feature = "multiplayer"))]
        let match_seats = None;
        let local_players = party.seats(&program.input, match_seats)?;
        if local_players.most > 1 && visible {
            for frames in &mut frames {
                let card = crate::frame::seats::card;
                frames.push(crate::__derive::FrameFunction::<_>::compile(card));
            }
        }
        if visible {
            register_picture_columns(&mut registry, frame_columns, deep)?;
        }
        let mut runtime = GameRuntime::new_published_with_rule_boundaries(
            WorldEpoch(0),
            capacity as usize,
            registry,
            systems,
        )
        .map_err(|error| {
            Error::refused(
                "T0200",
                name.as_str(),
                error.to_string(),
                "Correct the game description and retry.",
            )
        })?;
        runtime.set_execution_mode(ExecutionMode::Rayon);
        program.bind(&runtime);
        program.save_decoders = decoders;
        #[cfg(feature = "multiplayer")]
        {
            program.lobby_setup = lobby_setup;
            program.profiles = profiles;
        }
        #[cfg(feature = "multiplayer")]
        {
            program.continue_scene = lobby_checkpoint
                .as_mut()
                .and_then(multiplayer::lobby::Continue::take_selector);
        }
        #[cfg(feature = "multiplayer")]
        let match_identity = match_declaration
            .map(|mut identity| {
                identity.action_wire(&program);
                identity.finish(&program.prefabs, &program.content)
            })
            .transpose()?;
        state.presentation = visible;
        state.random_runs = program.rule_names.run_counters();
        state.input.clone_from(&program.input);
        let global_resources = state.resources.clone();
        let mut authority = Authority {
            #[cfg(feature = "dev")]
            profile: None,
            state,
            events: EventBuffers::default(),
            operation: Mutex::new(Operation::Start(index, value)),
            program,
            inputs: TickInputs::default(),
        };
        let mut candidate = Candidate {
            #[cfg(feature = "multiplayer")]
            seat_limit: multiplayer.as_ref().map(Multiplayer::seat_limit),
            ..Candidate::default()
        };
        let mut initial_image: Option<reload::ReloadImage> = None;
        let mut reload_outcome: Option<reload::ReloadOutcome> = None;
        let mut installed_image = false;
        match entry {
            restart::Entry::ReplayImage(image) => {
                let new_shape = reload::WorldShape::from_parts(
                    capacity as usize,
                    &authority.program,
                    &global_resources,
                );
                if let Err(reason) = image.shape.compare(&new_shape) {
                    return Err(Error::invalid("recording", reason));
                }
                let restored = reload::restore_reload_image(
                    &mut runtime,
                    &authority,
                    capacity as usize,
                    image,
                )
                .map_err(|reason| Error::invalid("recording", reason))?;
                authority.state = restored;
                #[cfg(feature = "dev")]
                candidate.give_makers(&mut authority.state, &image.made);
                authority.state.presentation = visible;
                *authority.operation.get_mut().expect("operation") = Operation::Tick;
                runtime.publish_initial(&mut authority, &mut candidate);
                initial_image = Some(image.clone());
                installed_image = true;
            }
            restart::Entry::Reload(handoff) => {
                let new_shape = reload::WorldShape::from_parts(
                    capacity as usize,
                    &authority.program,
                    &global_resources,
                );
                let attempt = handoff.image.shape.compare(&new_shape).and_then(|()| {
                    reload::restore_reload_image(
                        &mut runtime,
                        &authority,
                        capacity as usize,
                        &handoff.image,
                    )
                });
                match attempt {
                    Ok(restored) => {
                        authority.state = restored;
                        #[cfg(feature = "dev")]
                        candidate.give_makers(&mut authority.state, &handoff.image.made);
                        authority.state.presentation = visible;
                        *authority.operation.get_mut().expect("operation") = Operation::Tick;
                        runtime.publish_initial(&mut authority, &mut candidate);
                        initial_image = Some(handoff.image.clone());
                        reload_outcome = Some(reload::ReloadOutcome {
                            kept_world: true,
                            diagnostic: None,
                            restart_warning: None,
                            setting_clamps: Vec::new(),
                        });
                        installed_image = true;
                    }
                    Err(reason) => {
                        if let Some(restart) = &handoff.restart {
                            restart.counts.restore(&mut authority.state);
                        } else {
                            authority.state.entry_counts = Some(restart::EntryCounts::default());
                        }
                        reload_outcome = Some(reload::ReloadOutcome {
                            kept_world: false,
                            diagnostic: Some(reason),
                            restart_warning: restart_warning.clone(),
                            setting_clamps: Vec::new(),
                        });
                    }
                }
            }
            _ => {}
        }
        if !installed_image {
            runtime.publish_initial(&mut authority, &mut candidate);
            runtime
                .edit_current(&mut authority, &mut candidate)
                .map_err(operation_result)?;
            #[cfg(feature = "multiplayer")]
            if entry.holds_lobby_checkpoint()
                && let Some(checkpoint) = &lobby_checkpoint
            {
                checkpoint.seed(
                    &mut authority,
                    &mut storage,
                    entry.reports_lobby_checkpoint(),
                );
            }
            assert!(runtime.publish_current_if_available(&mut authority, &mut candidate));
            if let Some(events) = &mut events {
                events.push(
                    runtime.tick(),
                    rate as usize,
                    &candidate.events,
                    &candidate.answered,
                    &candidate.departed,
                    Keep::After(&|_| 0),
                );
            }
            authority.events.collect(&mut candidate.events);
            *authority.operation.get_mut().expect("operation") = Operation::Tick;
        }
        let history = RuntimeHistory::new(&runtime, &authority, history_ticks);
        let mut sampler = input::Sampler::new(authority.program.input.clone());
        if installed_image {
            sampler.resume(&authority.state.input);
        }
        let mut game = TestGame {
            #[cfg(any(feature = "ui", feature = "multiplayer"))]
            name,
            restart_warning: if installed_image {
                None
            } else {
                restart_warning
            },
            #[cfg(feature = "dev")]
            trace_live: None,
            #[cfg(all(
                feature = "dev",
                feature = "ui",
                any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
            ))]
            trace_session: None,
            screen_events: Vec::new(),
            recording: None,
            #[cfg(feature = "dev")]
            edits: 0,
            #[cfg(any(
                all(feature = "play", target_os = "macos"),
                all(feature = "dev", not(target_arch = "wasm32"))
            ))]
            recorded_file: None,
            replay_finished: false,
            audience: recording::Audience::Maker,
            playback: None,
            #[cfg(feature = "dev")]
            carried: None,
            initial_digest: None,
            #[cfg(feature = "dev")]
            level_behind: None,
            #[cfg(feature = "dev")]
            held_before: Vec::new(),
            #[cfg(feature = "dev")]
            tuned: dev::tuned::Tuned::default(),
            #[cfg(feature = "dev")]
            look_made,
            rules_digest: rules_module.and_then(RulesModule::digest),
            #[cfg(feature = "sound")]
            rules_module,
            #[cfg(feature = "sound")]
            listening: false,
            initial_entry: if installed_image {
                None
            } else {
                rules_module.and_then(RulesModule::digest).and_then(|_| {
                    recording::Start::new(
                        seed,
                        &authority.state,
                        storage.starting.clone(),
                        entry.starts_without_player(),
                    )
                })
            },
            #[cfg(all(
                feature = "dev",
                feature = "play",
                any(target_os = "macos", target_arch = "wasm32")
            ))]
            dev_entry: rules_module.and_then(|m| m.entry),
            initial_image,
            reload_outcome,
            global_resources,
            capacity: capacity as usize,
            storage,
            captures,
            restore: None,
            pending_commands: Vec::new(),
            runtime,
            authority,
            candidate,
            history,
            manual_names: RuleNames::default(),
            inputs: TickInputs::default(),
            sampler,
            history_ticks,
            frames,
            views,
            look: look.unwrap_or_default(),
            theme,
            effects,
            idle: idle::Idle::default(),
            shown_scene: None,
            input_scene: None,
            test_picture_discarded: false,
            pretended: Vec::new(),
            pads_made: 0,
            frames_events: events,
            hosted: false,
            screen: crate::frame::ScreenState::default(),
            local_settings,
            shared_settings,
            settings_storage: crate::settings::Storage::default(),
            bindings_store: crate::save::file::KeptFile::default(),
            #[cfg(feature = "multiplayer")]
            multiplayer,
            #[cfg(feature = "multiplayer")]
            match_identity,
            #[cfg(feature = "multiplayer")]
            match_screen: None,
            #[cfg(feature = "multiplayer")]
            passed: None,
            #[cfg(feature = "multiplayer")]
            lobby_start,
            #[cfg(feature = "multiplayer")]
            lobby_selector,
            #[cfg(all(feature = "multiplayer", feature = "play", target_os = "macos"))]
            lobby_checkpoint,
            #[cfg(feature = "dev")]
            dev_link: None,
            #[cfg(all(feature = "dev", feature = "multiplayer"))]
            dev_access: dev::Access::Solo,
            #[cfg(all(feature = "dev", feature = "multiplayer"))]
            pending_match_settings: std::collections::VecDeque::new(),
            #[cfg(all(feature = "dev", feature = "multiplayer"))]
            in_flight_setting_replies: std::collections::VecDeque::new(),
            #[cfg(all(feature = "dev", feature = "multiplayer"))]
            pending_match_edits: std::collections::VecDeque::new(),
            #[cfg(all(feature = "dev", feature = "multiplayer"))]
            in_flight_edit_replies: std::collections::VecDeque::new(),
            #[cfg(all(feature = "dev", feature = "multiplayer"))]
            match_network: dev::MatchNetworkState::default(),
            #[cfg(feature = "dev")]
            dev_key,
        };
        game.screen.figures.know(&assets);
        game.screen.seats.seating = seating::Seating::new(local_players);
        #[cfg(feature = "multiplayer")]
        {
            game.screen.session.enabled = game.multiplayer.is_some();
            game.screen.session.service = game
                .multiplayer
                .as_ref()
                .and_then(Multiplayer::service_line)
                .zip(game.match_identity)
                .map(|(line, identity)| (line, multiplayer::service::rule_set_hex(identity)));
        }
        if installed_image {
            for setting in &game.local_settings {
                setting.install(&mut game.screen);
            }
            if matches!(entry, restart::Entry::Reload(_)) {
                let clamps = game.clamp_settings_after_reload()?;
                if let Some(outcome) = &mut game.reload_outcome {
                    outcome.setting_clamps = clamps;
                }
            } else {
                game.settings_panel_clamping(true).map(drop)?;
            }
        } else {
            game.initialize_settings()?;
        }
        game.record_pose_cuts();
        game.watch_actions();
        game.describe_window();
        game.sync_input_state();
        if game.rules_digest.is_some() {
            game.initial_digest = Some(game.digest());
        }
        Ok(game)
    }
}

/// What a 3D game's pictures read besides a 2D game's. A 2D game keeps none of them, so its saves
/// and recordings hold what they always have.
fn model_columns(deep: bool) -> impl Iterator<Item = Column> {
    deep.then(|| {
        [
            Column::of::<crate::Transform3d>(),
            Column::of::<crate::Model>(),
            Column::of::<crate::Light3d>(),
            Column::of::<crate::Figure>(),
            Column::of::<crate::Socket>(),
        ]
    })
    .into_iter()
    .flatten()
}

/// Publish what pictures read, in every world a game runs: its first and the one a match hands it.
fn register_picture_columns(
    registry: &mut thrum_core::sim::ComponentRegistry,
    frame_columns: impl IntoIterator<Item = Column>,
    deep: bool,
) -> Result {
    let pose = Column::of::<crate::Transform2d>();
    (pose.publish)(registry, true)?;
    let mut selected = vec![pose.key];
    let flat = [
        Column::of::<crate::Shape2d>(),
        Column::of::<crate::Sprite>(),
        Column::of::<crate::Sound>(),
        Column::of::<crate::Light2d>(),
    ];
    // Only a game that steps them has a place for cars, for doors, which are heard shut, and for walkers, who
    // carry lamps.
    let stepped = [
        Column::of::<crate::Car>(),
        Column::of::<crate::Door3d>(),
        Column::of::<crate::Walker3d>(),
    ];
    let stepped = stepped.map(|column| (deep && registry.holds(column.key)).then_some(column));
    let own = frame_columns
        .into_iter()
        .chain(model_columns(deep))
        .chain(stepped.into_iter().flatten());
    for column in own.chain(flat) {
        if !selected.contains(&column.key) {
            // A picture shows both between the last two ticks.
            let temporal = [
                Column::of::<crate::Transform3d>().key,
                Column::of::<crate::Car>().key,
            ]
            .contains(&column.key);
            (column.publish)(registry, temporal)?;
            selected.push(column.key);
        }
    }
    Ok(())
}

#[doc = example!("A scene whose type can supply the game's starting value.", "# use thrum::__derive::FirstScene;", "# #[derive(Scene, Default)] struct Play;", "let _: Play = Play::first_value();")]
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "T0103: first scene `{Self}` cannot supply a default value",
    label = "the first scene needs a default value",
    note = "derive or implement Default on this scene, or register a defaultable scene first"
)]
pub trait FirstScene: SceneType {
    #[doc = example!("Get the starting value for the first scene.", "# use thrum::__derive::FirstScene;", "# #[derive(Scene, Default)] struct Play(u32);", "assert_eq!(Play::first_value().0, 0);")]
    fn first_value() -> Self;
}

impl<S: SceneType + Default> FirstScene for S {
    fn first_value() -> Self {
        Self::default()
    }
}

impl NewGame {
    /// Say how many people may play at one machine, as [`Game::local_players`] does.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _duel = Game::new("Duel").local_players(LocalPlayers::up_to(2)).scene(|_: &mut Scene| {});
    /// ```
    pub fn local_players(mut self, players: LocalPlayers) -> Self {
        self.0.local_players = Some(players);
        self
    }

    /// Register the first scene, whose type supplies the starting value.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// #[derive(Scene, Default)] struct Play;
    /// let _game = Game::new("Rockfall").scene(|_: &mut Scene<Play>| {});
    /// ```
    pub fn scene<S: FirstScene, M>(mut self, description: impl SceneDescription<S, M>) -> Game {
        self.0.scene(description);
        Game {
            description: self.0,
            first: || Arc::new(S::first_value()),
        }
    }
}

impl Description {
    fn scene<S: SceneType, M>(&mut self, description: impl SceneDescription<S, M>) {
        let mut scene = Scene::default();
        description.describe(&mut scene);
        self.scenes.push(scene.build());
    }
}

macro_rules! settings {
    ($game:ident, $description:tt, $builder:literal) => {
        impl $game {
            // `crate::rules` needs the example's own crate root.
            #[doc = example!("Declare the checked game's rules module."; "standalone_crate"; "# mod rules {}", "# fn main() {", concat!("# let builder = ", $builder, ";"), "let _builder = builder.add(rules_module!(crate::rules));", "# }")]
            #[expect(clippy::should_implement_trait, reason = "add composes the SDK game description")]
            pub fn add(self, part: impl GamePart<Self>) -> Self {
                part.apply(self)
            }

            #[doc = example!("Register world values you tune in the tools, a resource at its defaults. A player never sees them: the ones a player chooses are `options`.", "# #[derive(Settings)] struct Feel { #[toggle] ready: bool }", concat!("# let builder = ", $builder, ";"), "let _builder = builder.settings::<Feel>();")]
            pub fn settings<T: crate::Settings>(self) -> Self {
                self.shared_setting::<T>(For::Maker)
            }

            #[doc = example!("Register values of one screen you tune in the tools. A player never sees them: the ones a player chooses are `local_options`.", "# #[derive(Settings)] struct Sun { #[slider(0.0..=90.0, default = 25.0)] angle: f32 }", concat!("# let builder = ", $builder, ";"), "let _builder = builder.local_settings::<Sun>();")]
            pub fn local_settings<T: crate::settings::SettingFields>(self) -> Self {
                self.local_setting::<T>(For::Maker)
            }

            #[doc = example!("Register options of the world a player chooses, such as its difficulty. The options menu offers them, their machine keeps them, and rules read them as a resource from the first tick.", "# #[derive(Settings)] struct Rules { #[toggle] assist: bool }", concat!("# let builder = ", $builder, ";"), "let _builder = builder.options::<Rules>();")]
            pub fn options<T: crate::Settings>(self) -> Self {
                self.shared_setting::<T>(For::Player)
            }

            #[doc = example!("Register options of one player's own screen, such as subtitles. The options menu offers them and their machine keeps them.", "# #[derive(Settings)] struct View { #[toggle(default = true)] subtitles: bool }", concat!("# let builder = ", $builder, ";"), "let _builder = builder.local_options::<View>();")]
            pub fn local_options<T: crate::settings::SettingFields>(self) -> Self {
                self.local_setting::<T>(For::Player)
            }

            fn shared_setting<T: crate::Settings>(mut self, whose: For) -> Self {
                let defaults = T::default();
                self.$description.settings.push(defaults.validate());
                self.$description.shared_settings.push(crate::settings::Shared::of::<T>(whose));
                self.resource(defaults)
            }

            fn local_setting<T: crate::settings::SettingFields>(mut self, whose: For) -> Self {
                self.$description.settings.push(T::default().validate_fields());
                self.$description.local_settings.push(crate::settings::Local::of::<T>(whose));
                self
            }

            #[doc = example!("Read RON records of this type from assets/content.", "# #[derive(Content)] struct Enemy;", concat!("# let builder = ", $builder, ";"), r#"let _builder = builder.content::<Enemy>("enemies");"#)]
            pub fn content<T: crate::ContentType>(mut self, folder: impl AsRef<std::path::Path>) -> Self {
                self.$description.content.push(crate::content::Source::of::<T>(folder));
                self
            }

            #[doc = example!("Provide a game resource that persists across scenes.", "# #[derive(Resource)] struct Score(u32);", concat!("# let builder = ", $builder, ";"), "let _builder = builder.resource(Score(0));")]
            pub fn resource(mut self, value: impl Resource) -> Self {
                self.$description.resources.push(Arc::new(value));
                self
            }

            #[doc = example!("Define one name from a prefab declaration.", "# fn describe(bird: Prefab) {", concat!("let _game = ", $builder, ".prefab(bird, ());"), "# }")]
            #[expect(private_bounds, reason = "only SDK component bundles are valid prefab requirements")]
            pub fn prefab<N: Fields>(mut self, name: crate::Prefab<N>, definition: impl Into<crate::PrefabDef>) -> Self {
                self.$description.prefabs.push(Authored::new(name, definition.into()));
                self
            }

            #[doc = example!("Register a component absent from all rule signatures.", "# #[derive(Component)] struct Rock;", concat!("# let builder = ", $builder, ";"), "let _builder = builder.component::<Rock>();")]
            pub fn component<T: Component>(mut self) -> Self {
                let column = Column::of::<T>();
                if !self
                    .$description
                    .columns
                    .iter()
                    .any(|known| known.key == column.key)
                {
                    self.$description.columns.push(column);
                }
                self
            }

            #[doc = example!("Set the maximum number of live entities.", concat!("# let builder = ", $builder, ";"), "let _builder = builder.max_entities(64);")]
            pub fn max_entities(mut self, capacity: u32) -> Self {
                self.$description.capacity = capacity;
                self
            }

            #[doc = example!("Choose how a 3D game's scenes are drawn. It has `Look::standard()` unless set, and a 2D game that sets one is refused.", concat!("# let builder = ", $builder, ";"), "let _builder = builder.look(Look::standard().reflections(false));")]
            #[cfg_attr(feature = "dev", track_caller)]
            pub fn look(mut self, look: crate::Look) -> Self {
                self.$description.look = Some(look);
                #[cfg(feature = "dev")]
                {
                    self.$description.look_made = crate::made::Made::here();
                }
                self
            }

            #[doc = example!("Choose how the interface looks: every panel, button, prompt, bar and line of text. It has `Theme::new()` unless set.", concat!("# let builder = ", $builder, ";"), "let _builder = builder.theme(Theme::new().corner(4.0));")]
            pub fn theme(mut self, theme: crate::Theme) -> Self {
                self.$description.theme = theme;
                self
            }

            #[doc = example!("Set the number of ticks per simulated second.", concat!("# let builder = ", $builder, ";"), "let _builder = builder.tick_rate(30);")]
            pub fn tick_rate(mut self, hz: u32) -> Self {
                self.$description.rate = hz;
                self
            }
        }

        impl GamePart<$game> for RulesModule {
            fn apply(self, mut game: $game) -> $game {
                game.$description.rules_module = Some(self);
                game
            }
        }
    };
}

settings!(NewGame, 0, "Game::new(\"Example\")");
settings!(
    Game,
    description,
    "Game::new(\"Example\").scene(|_: &mut Scene| {})"
);

#[doc = example!("Fixtures for a headless game test.", "let setup: thrum::TestSetup = Game::new(\"Example\").scene(|_: &mut Scene| {}).test_setup();", "let _game = setup.seed(17).start().unwrap();")]
#[must_use]
pub struct TestSetup {
    settings_path: Option<std::path::PathBuf>,
    effects_dir: Option<std::path::PathBuf>,
    game: Game,
    seed: u64,
    history_ticks: NonZeroUsize,
}

impl TestSetup {
    /// Add an authored record in memory for a windowless test.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Content)] struct Enemy { speed: Num }
    /// let game = Game::new("Arena").scene(|_: &mut Scene| {}).test_setup()
    ///     .with_content("bat", Enemy { speed: num(4.0) }).start().unwrap();
    /// assert_eq!(game.content(test_id::<Enemy>("bat")).unwrap().speed, 4);
    /// ```
    pub fn with_content<T: crate::ContentType>(
        mut self,
        name: impl Into<String>,
        value: T,
    ) -> Self {
        self.game
            .description
            .fixtures
            .push(crate::content::Fixture::of(name.into(), value));
        self
    }

    /// Retain this many ticks for rewinding and replay in the test.
    ///
    /// ```
    /// use std::num::NonZeroUsize;
    /// use thrum::{Game, Scene};
    /// let setup = Game::new("Arena").scene(|_: &mut Scene| {}).test_setup();
    /// let _game = setup.history_ticks(NonZeroUsize::new(8).unwrap()).start().unwrap();
    /// ```
    pub fn history_ticks(mut self, count: NonZeroUsize) -> Self {
        self.history_ticks = count;
        self
    }

    #[doc = example!("Choose the seed used by Random in this test.", "let _game = Game::new(\"Example\").scene(|_: &mut Scene| {})", "    .test_setup().seed(17).start().unwrap();")]
    pub fn seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    #[doc = example!("Use an isolated machine settings file for the windowless game.", "let setup = Game::new(\"Arena\").scene(|_: &mut Scene| {}).test_setup();", "let _setup = setup.settings_file(\"settings.json\");")]
    pub fn settings_file(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.settings_path = Some(path.into());
        self
    }

    /// Load `*.effect.ron` files from `path` for a windowless test.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _setup = Game::new("Room")
    ///     .scene(|_: &mut Scene| {})
    ///     .test_setup()
    ///     .__effects_dir(std::env::temp_dir());
    /// ```
    #[doc(hidden)]
    pub fn __effects_dir(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.effects_dir = Some(path.into());
        self
    }

    #[doc = example!("Start this test with the configured fixtures.", "let setup = Game::new(\"Example\").scene(|_: &mut Scene| {}).test_setup();", "let _game = setup.start().unwrap();")]
    /// # Errors
    /// The description or its initial scene is invalid.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(unused_mut, reason = "only a native test has a settings file")
    )]
    pub fn start(mut self) -> Result<TestGame> {
        let first = (self.game.first)();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = &self.settings_path {
            self.game
                .begin_with(&crate::save::file::KeptFile::at(path.clone()));
        }
        #[cfg_attr(
            target_arch = "wasm32",
            expect(unused_mut, reason = "only a native test has a settings file")
        )]
        let mut game = self.game.start(first, self.seed, self.history_ticks)?;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = self.effects_dir {
            let loaded = crate::frame::particle::load_effects_from_dir(&dir)?;
            game.install_effects(loaded);
        }
        if let Some(path) = self.settings_path {
            // A player's bindings and look settings are kept beside the machine's settings.
            #[cfg(not(target_arch = "wasm32"))]
            {
                use crate::save::file::KeptFile;
                let bindings = path.with_extension("bindings.json");
                game.use_bindings(KeptFile::at(bindings).in_a_test());
                game.use_settings(KeptFile::at(path).in_a_test())?;
            }
            #[cfg(target_arch = "wasm32")]
            drop(path);
        }
        Ok(game)
    }
}

#[doc = harness_example!("The headless game harness, stepped by a test without a window.", "let _: &mut thrum::TestGame = &mut game;", "game.step().unwrap();")]
#[cfg_attr(
    feature = "sound",
    expect(
        clippy::struct_excessive_bools,
        reason = "facts that do not depend on each other"
    )
)]
pub struct TestGame {
    /// What a loading screen and a match's messages call the game.
    #[cfg(any(feature = "ui", feature = "multiplayer"))]
    name: String,
    pub(crate) restart_warning: Option<String>,
    #[cfg(feature = "dev")]
    trace_live: Option<Box<recording::live::Live>>,
    #[cfg(all(
        feature = "dev",
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    trace_session: Option<recording::trace::Session>,
    screen_events: Vec<screen_events::Observation>,
    recording: Option<Recording>,
    /// Changes made to the world between ticks, which are no input of a recording.
    #[cfg(feature = "dev")]
    edits: u64,
    #[cfg(any(
        all(feature = "play", target_os = "macos"),
        all(feature = "dev", not(target_arch = "wasm32"))
    ))]
    recorded_file: Option<recording::Stream>,
    replay_finished: bool,
    /// Who a recorded play is shown to.
    audience: recording::Audience,
    playback: Option<recording::Playback>,
    #[cfg(feature = "dev")]
    carried: Option<recording::carried::Carried>,
    initial_digest: Option<u64>,
    /// The scene entry whose standing 3D level this code's own was refused in place of, and the
    /// level the standing one was last brought up to.
    #[cfg(feature = "dev")]
    level_behind: Option<(u64, Vec<u8>)>,
    /// What a tool held in the game before this one, until its link attaches here.
    #[cfg(feature = "dev")]
    held_before: Vec<dev::holds::Held>,
    /// What a person or an agent set of the scenes' sky, camera and look.
    #[cfg(feature = "dev")]
    tuned: dev::tuned::Tuned,
    /// The line that names the game's look.
    #[cfg(feature = "dev")]
    look_made: crate::made::Made,
    rules_digest: Option<&'static str>,
    /// Where the game's cooked sounds are found, for a test that listens.
    #[cfg(feature = "sound")]
    rules_module: Option<RulesModule>,
    /// A picture follows each tick, so that its sounds are heard.
    #[cfg(feature = "sound")]
    listening: bool,
    initial_entry: Option<recording::Start>,
    #[cfg(all(
        feature = "dev",
        feature = "play",
        any(target_os = "macos", target_arch = "wasm32")
    ))]
    dev_entry: Option<fn() -> Game>,
    initial_image: Option<reload::ReloadImage>,
    pub(crate) reload_outcome: Option<reload::ReloadOutcome>,
    global_resources: crate::runtime::Resources,
    capacity: usize,
    pending_commands: Vec<crate::input::command::Message>,
    storage: save::Storage,
    captures: Vec<save::Capture>,
    restore: Option<save::Transfer>,
    runtime: GameRuntime<Authority>,
    pub(crate) authority: Authority,
    candidate: Candidate,
    history: RuntimeHistory<State, TickInputs>,
    manual_names: RuleNames,
    inputs: TickInputs,
    sampler: input::Sampler,
    history_ticks: NonZeroUsize,
    frames: Vec<Vec<crate::frame::FrameCallback>>,
    views: Vec<screen::SceneView>,
    /// How a 3D game's pictures are drawn. A 2D game's are not.
    look: crate::Look,
    /// How the interface looks.
    pub(crate) theme: crate::Theme,
    pub(super) effects: std::collections::BTreeMap<u128, crate::frame::particle::EffectSpec>,
    /// What the maker was told that nothing shows.
    idle: idle::Idle,
    shown_scene: Option<u64>,
    input_scene: Option<u64>,
    test_picture_discarded: bool,
    /// The pads a test or a tool plugged in, beside those of the machine.
    pretended: Vec<(crate::PadId, crate::__derive::PadReading)>,
    pads_made: u64,
    frames_events: Option<EventRing>,
    hosted: bool,
    screen: crate::frame::ScreenState,
    local_settings: Vec<crate::settings::Local>,
    shared_settings: Vec<crate::settings::Shared>,
    settings_storage: crate::settings::Storage,
    bindings_store: crate::save::file::KeptFile,
    #[cfg(feature = "multiplayer")]
    multiplayer: Option<Multiplayer>,
    #[cfg(feature = "multiplayer")]
    match_identity: Option<thrum_core::sim::RuleSetIdentity>,
    #[cfg(feature = "multiplayer")]
    match_screen: Option<multiplayer::MatchScreen>,
    /// Where everything stood a tick before the one a world played ahead is on its way back to.
    #[cfg(feature = "multiplayer")]
    passed: Option<multiplayer::ahead::Places>,
    #[cfg(feature = "multiplayer")]
    lobby_start: Option<ValueRef>,
    #[cfg(feature = "multiplayer")]
    lobby_selector: Option<multiplayer::lobby::SetupSelector>,
    #[cfg(all(feature = "multiplayer", feature = "play", target_os = "macos"))]
    lobby_checkpoint: Option<multiplayer::lobby::Continue>,
    #[cfg(feature = "dev")]
    dev_link: Option<Box<crate::dev::Connection>>,
    #[cfg(all(feature = "dev", feature = "multiplayer"))]
    dev_access: dev::Access,
    #[cfg(all(feature = "dev", feature = "multiplayer"))]
    pending_match_settings: std::collections::VecDeque<(ValueRef, u64)>,
    #[cfg(all(feature = "dev", feature = "multiplayer"))]
    in_flight_setting_replies: std::collections::VecDeque<Option<u64>>,
    #[cfg(all(feature = "dev", feature = "multiplayer"))]
    pending_match_edits: std::collections::VecDeque<(recording::DevEdit, u64)>,
    #[cfg(all(feature = "dev", feature = "multiplayer"))]
    in_flight_edit_replies: std::collections::VecDeque<u64>,
    #[cfg(all(feature = "dev", feature = "multiplayer"))]
    match_network: dev::MatchNetworkState,
    #[cfg(feature = "dev")]
    dev_key: Option<crate::Key>,
}

impl TestGame {
    pub(super) fn install_effects(
        &mut self,
        effects: std::collections::BTreeMap<u128, crate::frame::particle::EffectSpec>,
    ) {
        if effects.is_empty() {
            return;
        }
        self.effects = effects;
        let particles_setting =
            crate::settings::Local::of::<crate::frame::particle::Particles>(For::Player);
        if !self
            .local_settings
            .iter()
            .any(|local| local.kind == particles_setting.kind)
        {
            self.local_settings.push(particles_setting);
            particles_setting.install(&mut self.screen);
        }
    }

    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(super) fn max_particle_capacity(&self) -> u32 {
        if self.effects.is_empty() && !self.views.iter().any(|v| v.has_max_particles) {
            return 0;
        }
        let max = self
            .views
            .iter()
            .map(|v| v.max_particles)
            .max()
            .unwrap_or(crate::frame::particle::DEFAULT_MAX_PARTICLES);
        u32::try_from(max).unwrap_or(u32::MAX)
    }

    /// Read the fixed collision and marks of the committed scene.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert_eq!(game.level2d().piece_count(), 0);
    /// ```
    pub fn level2d(&self) -> crate::Level2d<'_> {
        let state = &self.authority.state;
        crate::Level2d::view(
            &state.level_built.0,
            &[],
            state.level.count(),
            None,
            crate::Num::ratio(1, u64::from(self.authority.program.rate())),
        )
    }

    /// Read the fixed 3D collision and marks of the committed scene.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const GROUND: Layer = Layer::new("ground");
    /// let game = Game::new("Field")
    ///     .scene(|scene: &mut Scene| { scene.ground(Ground::flat().on(GROUND)); })
    ///     .test().unwrap();
    /// assert_eq!(game.level3d().ground_height(3, 4), Some(Num::ZERO));
    /// ```
    pub fn level3d(&self) -> crate::Level3d<'_> {
        let state = &self.authority.state;
        state.level3d.view(
            None,
            crate::Num::ratio(1, u64::from(self.authority.program.rate())),
        )
    }

    /// Count the fixed collision builds during this test run.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert_eq!(game.level_builds(), 0);
    /// ```
    pub fn level_builds(&self) -> u64 {
        self.candidate.level_cache.builds() + self.candidate.level3d_cache.builds()
    }

    /// Read a record from the same immutable content a rule sees.
    ///
    /// # Errors
    /// The ID does not resolve in the game's content or the test fixtures.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Content)] struct Enemy;
    /// fn enemy(game: &thrum::TestGame, id: Id<Enemy>) -> Result<&Enemy> { game.content(id) }
    /// ```
    pub fn content<T: crate::ContentType>(&self, id: crate::Id<T>) -> Result<&T> {
        self.authority
            .program
            .content
            .read()
            .by_id(id)
            .ok_or_else(|| {
                Error::refused(
                    "T0602",
                    type_name::<T>(),
                    format!("no record for {id:?}"),
                    "Use a declared ID or add the fixture with TestSetup::with_content.",
                )
            })
    }

    /// Change shared settings between ticks in this test.
    ///
    /// # Errors
    /// The setting is unregistered or has an invalid value.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Settings)] struct Feel { #[toggle] assist: bool }
    /// let mut game = Game::new("Room").settings::<Feel>().scene(|_: &mut Scene| {}).test().unwrap();
    /// game.set_settings(Feel { assist: true }).unwrap();
    /// ```
    pub fn set_settings<T: crate::Settings>(&mut self, value: T) -> Result {
        value.validate()?;
        self.set_resource(value)
    }

    /// Turn the pause switch on at the next step.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.pause();
    /// game.step().unwrap();
    /// ```
    pub fn pause(&mut self) {
        self.request_pause(crate::runtime::PauseAsk::Switch(true));
    }

    /// Turn the pause switch off at the next step. The game's clock resumes
    /// unless a pausing modal is still open.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.pause();
    /// game.step().unwrap();
    /// game.unpause();
    /// game.step().unwrap();
    /// ```
    pub fn unpause(&mut self) {
        self.request_pause(crate::runtime::PauseAsk::Switch(false));
    }

    /// Queue a local pause request. Alone it is that of the player whose window this is; in a match
    /// the host admits it for the seat it came from.
    pub(crate) fn request_pause(&mut self, ask: crate::runtime::PauseAsk) {
        self.inputs.pause.push(crate::runtime::PauseRequest {
            player: self.first_here(),
            ask,
        });
    }

    #[doc = harness_example!("Advance the game by one tick.", "game.step().unwrap();", "assert_eq!(game.events::<Point>(), [Point]);")]
    /// # Errors
    /// A rule or transition refused the tick.
    pub fn step(&mut self) -> Result {
        // The picture may have asked too, since the last tick.
        if let Some(fault) = self.authority.state.level3d.fault() {
            return Err(fault);
        }
        #[cfg(all(feature = "dev", feature = "play"))]
        self.finish_unseen_tick()?;
        self.candidate
            .discard_levels_before(self.history.oldest_tick());
        #[cfg(all(feature = "dev", feature = "play"))]
        let tool_stepped = self.inputs.time_step;
        #[cfg(feature = "dev")]
        let carried = self.admit_carried()?;
        #[cfg(feature = "dev")]
        let samples_dev_actions =
            self.inputs.time_step || !self.authority.state.paused_after(&self.inputs.pause);
        let played = self.screen.input.anybody_played();
        let poll = played && !self.authority.state.paused_after(&self.inputs.pause);
        #[cfg(feature = "dev")]
        let poll = !carried && (poll || (played && self.inputs.time_step));
        #[cfg(not(feature = "dev"))]
        if poll {
            self.poll_devices();
        }
        #[cfg(feature = "dev")]
        self.sample_dev_actions(poll)?;
        *self.inputs.frames = self.sampler.frames(&self.input_roster());
        let screen_command = self
            .screen
            .outbox
            .get_mut()
            .front()
            .filter(|message| self.inputs.frames[message.player.seat()].fresh())
            .cloned();
        self.inputs.commands.clear();
        self.inputs
            .commands
            .extend(self.pending_commands.iter().cloned());
        self.inputs.commands.extend(screen_command.iter().cloned());
        self.inputs
            .replies
            .clone_from(self.screen.replies.get_mut());
        #[cfg(feature = "multiplayer")]
        self.admit_solo_lobby_setup();
        self.admit_save_input();
        let recording = self.recording.is_some();
        let recorded_attempt = if recording {
            Some(recording::Input::capture(&self.inputs)?)
        } else {
            None
        };
        let mut stepped = self.history.step(
            &mut self.runtime,
            &mut self.authority,
            &mut self.candidate,
            &self.inputs,
        );
        let mut recorded = recorded_attempt;
        if stepped.is_err()
            && let Some(piece) = self.inputs.restore.take()
        {
            if let Err(error) = stepped {
                self.storage
                    .fail(&piece.slot, history_error(error).to_string());
            }
            self.restore = None;
            self.inputs.scene = None;
            self.inputs.cancel_restore = true;
            if recording {
                recorded = Some(recording::Input::capture(&self.inputs)?);
            }
            stepped = self.history.step(
                &mut self.runtime,
                &mut self.authority,
                &mut self.candidate,
                &self.inputs,
            );
        }
        self.candidate.end_motion();
        let saves = std::mem::take(&mut self.candidate.save_requests);
        self.inputs.cancel_restore = false;
        self.inputs.restore = None;
        // History has its own copy when a request commits. Do not retry a refusal.
        self.inputs.scene = None;
        self.inputs.settings.clear();
        #[cfg(feature = "dev")]
        {
            self.inputs.edit = None;
            self.inputs.recorded_edit = None;
            self.inputs.time_step = false;
        }
        stepped.map_err(history_error)?;
        #[cfg(feature = "dev")]
        self.worked();
        #[cfg(feature = "dev")]
        if samples_dev_actions {
            self.count_dev_action_tick();
            #[cfg(feature = "play")]
            if let Some(link) = &mut self.dev_link
                && (link.has_no_display() || self.screen.tool_hold.is_some() && tool_stepped)
            {
                link.pending_screen_dt =
                    crate::Num::ratio(1, u64::from(self.authority.program.rate())).float();
            }
        }
        self.inputs.commands.clear();
        self.pending_commands.clear();
        if screen_command.is_some() {
            self.screen.outbox.get_mut().pop_front();
        }
        self.screen.replies.get_mut().clear();
        self.inputs.replies.clear();
        self.collect_step_events();
        self.inputs.roster.clear();
        self.inputs.pause.clear();
        self.inputs.scene = None;
        self.sampler.finish();
        self.settle_seats();
        self.sync_input_state();
        if poll {
            self.screen.input.finish_tick();
        }
        #[cfg(feature = "dev")]
        {
            self.follow_carried();
            self.publish_dev_tick();
        }
        self.settle_saves(saves);
        self.report_notices();
        if let Some(input) = recorded {
            self.record_commit(input);
        }
        #[cfg(feature = "sound")]
        self.hear_tick()?;
        Ok(())
    }

    /// The oldest unanswered offer of this type for a player.
    ///
    /// ```
    /// let game = thrum::Game::new("Trades").scene(|_: &mut thrum::Scene| {}).test()?;
    /// assert!(game.offer::<u32>(thrum::Player::FIRST).is_none());
    /// # Ok::<(), thrum::Error>(())
    /// ```
    pub fn offer<T: Data>(&self, player: crate::Player) -> Option<crate::Pending<T>> {
        self.authority.state.offers.pending(player)
    }

    /// Read the current players.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Arena").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert_eq!(game.players().host(), Player::FIRST);
    /// ```
    pub fn players(&self) -> crate::Players<'_> {
        crate::Players(&self.authority.state.roster)
    }

    /// Admit a person in the next tick and return the reserved identity.
    ///
    /// # Errors
    /// All seats are occupied by people.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Arena").scene(|_: &mut Scene| {}).test().unwrap();
    /// let player = game.join().unwrap();
    /// game.step().unwrap();
    /// assert_eq!(game.players().status(player), PlayerStatus::Here);
    /// ```
    pub fn join(&mut self) -> Result<crate::Player> {
        self.reserve_player(false)
    }

    /// Admit a bot in the next tick and return the reserved identity.
    ///
    /// # Errors
    /// All seats are occupied.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Arena").scene(|_: &mut Scene| {}).test().unwrap();
    /// let bot = game.add_bot().unwrap();
    /// game.step().unwrap();
    /// assert_eq!(game.players().status(bot), PlayerStatus::Bot);
    /// ```
    pub fn add_bot(&mut self) -> Result<crate::Player> {
        self.reserve_player(true)
    }

    fn reserve_player(&mut self, bot: bool) -> Result<crate::Player> {
        let mut roster = self.input_roster();
        let limit = self.candidate.seat_limit.unwrap_or(FIRST_SEATS);
        let seat = if bot {
            roster.bot_seat([false; SEAT_COUNT], limit)
        } else {
            roster.person_seat(limit)
        }
        .ok_or_else(|| {
            Error::refused(
                "T0506",
                "player roster",
                "the game is full",
                "Wait for a seat to become free.",
            )
        })?;
        self.inputs.roster.push(RosterChange::Join { seat, bot });
        Ok(roster.enter(seat, bot))
    }

    fn input_roster(&self) -> Roster {
        let mut roster = self.authority.state.roster.clone();
        for change in &self.inputs.roster {
            change.preview(&mut roster);
        }
        roster
    }

    /// Have this player leave in the next tick.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Arena").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.leave(Player::FIRST);
    /// game.step().unwrap();
    /// assert_eq!(game.players().status(Player::FIRST), PlayerStatus::Gone);
    /// ```
    pub fn leave(&mut self, player: crate::Player) {
        self.inputs.roster.push(RosterChange::Leave(player));
    }

    /// Have this player go away in the next tick, retaining their seat.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Arena").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.away(Player::FIRST);
    /// game.step().unwrap();
    /// assert!(matches!(game.players().status(Player::FIRST), PlayerStatus::Away { .. }));
    /// ```
    pub fn away(&mut self, player: crate::Player) {
        self.inputs.roster.push(RosterChange::Away(player));
    }

    /// Have this player return to their seat in the next tick.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Arena").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.away(Player::FIRST);
    /// game.step().unwrap();
    /// game.back(Player::FIRST);
    /// game.step().unwrap();
    /// assert_eq!(game.players().status(Player::FIRST), PlayerStatus::Here);
    /// ```
    pub fn back(&mut self, player: crate::Player) {
        self.inputs.roster.push(RosterChange::Back(player));
    }

    /// Read this player's current character.
    ///
    /// # Errors
    /// The player is still joining, has no character, or has left.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Arena").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert!(game.character(Player::FIRST).is_err());
    /// ```
    pub fn character(&self, player: crate::Player) -> Result<Entity> {
        self.players().character(player).ok_or_else(|| {
            let cause = if self.players().status(player) != crate::PlayerStatus::Gone {
                "the player has no character"
            } else if self.inputs.roster.iter().any(|change| {
                matches!(change,
                RosterChange::Join { seat, .. } if *seat == player.seat())
            }) {
                "the player is still joining"
            } else {
                "no such player is here"
            };
            Error::refused(
                "T0507",
                format!("{player:?}"),
                cause,
                "Use a current player with a spawned character.",
            )
        })
    }

    /// Re-admit one retained tick after rewinding.
    ///
    /// # Errors
    /// A retained input or rule refused the replayed tick.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Arena").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.step().unwrap();
    /// let before = game.digest();
    /// game.rewind(1).unwrap();
    /// assert!(game.replay_next().unwrap());
    /// assert_eq!(game.digest(), before);
    /// ```
    pub fn replay_next(&mut self) -> Result<bool> {
        self.candidate
            .discard_levels_before(self.history.oldest_tick());
        let stepped =
            self.history
                .replay_next(&mut self.runtime, &mut self.authority, &mut self.candidate);
        self.candidate.end_motion();
        let stepped = stepped.map_err(history_error)?;
        if stepped {
            self.collect_step_events();
            self.sampler.resume(&self.authority.state.input);
            self.sync_input_state();
            #[cfg(feature = "dev")]
            self.publish_dev_tick();
        }
        Ok(stepped)
    }

    // A replay, like a replica, steps the input it was given. It must not
    // sample the screen, read the local save slot, or re-admit commands.
    fn step_admitted(&mut self, input: &TickInputs) -> Result {
        // Several ticks of a world played ahead go by for each picture of it.
        #[cfg(feature = "multiplayer")]
        if self.screen.prediction.whole.on() {
            self.step_unpublished(input)?;
            self.collect_step_events();
            self.sync_input_state();
            return Ok(());
        }
        self.candidate
            .discard_levels_before(self.history.oldest_tick());
        let result = self.history.step(
            &mut self.runtime,
            &mut self.authority,
            &mut self.candidate,
            input,
        );
        self.candidate.end_motion();
        result.map_err(history_error)?;
        self.collect_step_events();
        self.sync_input_state();
        Ok(())
    }

    fn collect_step_events(&mut self) {
        self.record_offer_notices();
        #[cfg(feature = "multiplayer")]
        let ahead = self.screen.prediction.whole.on();
        #[cfg(not(feature = "multiplayer"))]
        let ahead = false;
        if ahead {
            #[cfg(feature = "multiplayer")]
            self.show_confirmed_tick();
        } else {
            self.record_pose_cuts();
            self.sample_figures();
            self.tell_the_scene_that_was_left();
            self.collect_frame_events();
        }
        // The entry already published these. They return at the head of the
        // first running tick's events so the scene's rules can read them.
        self.candidate
            .events
            .discard_prefix::<crate::CharacterSpawned>(self.candidate.carried_arrivals);
        if self.hosted {
            self.candidate.events.clear();
        } else {
            self.authority.events.collect(&mut self.candidate.events);
        }
    }

    fn record_pose_cuts(&mut self) {
        let cuts = &self.authority.state.cuts;
        if !cuts.is_empty() {
            let pending = &mut self.screen.pending_pose_cuts;
            // If no picture runs for a long time, retired entities must not
            // accumulate in the screen's pending set.
            pending.retain(|entity| self.runtime.handle(entity.stable()).is_some());
            pending.extend(
                cuts.iter()
                    .copied()
                    .filter(|entity| self.runtime.handle(entity.stable()).is_some()),
            );
        }
    }

    fn collect_frame_events(&mut self) {
        let Some(events) = &mut self.frames_events else {
            return;
        };
        let tick = self.runtime.tick();
        let entering = matches!(self.candidate.transition, Some(Transition::Scene(..)));
        if entering {
            #[cfg(feature = "multiplayer")]
            self.screen.predicted_events.reset();
            let before = events.counts_through(tick.checked_sub(1));
            for callback in &mut self.frames[self.authority.state.scene] {
                callback.enter_scene(tick, &before);
            }
        }
        let skip = self.candidate.unseen_from();
        let capacity = self.authority.program.rate() as usize;
        let sent = &self.candidate;
        #[cfg(feature = "multiplayer")]
        if let Some(ranges) = &sent.control_emissions {
            let ahead = &self.screen.predicted_events;
            let news =
                |kind, index| index >= skip(kind) && ahead.is_news(tick, ranges, kind, index);
            events.push(
                tick,
                capacity,
                &sent.events,
                &sent.answered,
                &sent.departed,
                Keep::News(&news),
            );
            let screen = &mut self.screen.predicted_events;
            screen.confirm(tick);
            if screen.early {
                screen.certain(&sent.events, skip);
            }
            return;
        }
        events.push(
            tick,
            capacity,
            &sent.events,
            &sent.answered,
            &sent.departed,
            Keep::After(&skip),
        );
    }

    #[doc = harness_example!("Advance the game by the requested number of ticks.", "game.step_ticks(3).unwrap();", "assert_eq!(game.events::<Point>().len(), 3);")]
    /// # Errors
    /// A rule or transition refused one of the ticks.
    pub fn step_ticks(&mut self, count: u64) -> Result {
        for _ in 0..count {
            self.step()?;
        }
        Ok(())
    }

    #[doc = harness_example!("Advance through the requested time without waiting on a clock.", "game.step_for(seconds(2)).unwrap();", "assert_eq!(game.events::<Point>().len(), 2);")]
    /// # Errors
    /// A rule or transition refused one of the ticks.
    pub fn step_for(&mut self, time: Seconds) -> Result {
        self.step_ticks(time.ticks(self.authority.program.rate()))
    }

    #[doc = harness_example!("Advance to the first state accepted by the predicate, within the time limit.", "let start = game.digest();", "game.step_until(seconds(2), |game| Ok(game.digest() != start)).unwrap();")]
    /// # Errors
    /// The predicate was unsatisfied before the limit, or a rule or the predicate refused.
    pub fn step_until(
        &mut self,
        limit: Seconds,
        mut condition: impl FnMut(&Self) -> Result<bool>,
    ) -> Result {
        if condition(self)? {
            return Ok(());
        }
        for _ in 0..limit.ticks(self.authority.program.rate()) {
            self.step()?;
            if condition(self)? {
                return Ok(());
            }
        }
        Err(Error::refused(
            "T0501",
            format!("tick {}", self.runtime.tick()),
            "the step_until predicate was false at the time limit",
            "Check the predicate or allow more simulated time.",
        ))
    }

    #[doc = harness_example!("Return to an earlier tick in the test's retained history.", "let start = game.digest();", "game.step().unwrap();", "game.rewind(1).unwrap();", "assert_eq!(game.digest(), start);")]
    /// # Errors
    /// The requested tick is outside the retained history.
    pub fn rewind(&mut self, ticks: usize) -> Result {
        self.storage.check_rewind()?;
        #[cfg(any(
            all(feature = "play", target_os = "macos"),
            all(feature = "dev", not(target_arch = "wasm32"))
        ))]
        if self.recorded_file.is_some() {
            return Err(Error::invalid(
                "recording",
                "cannot rewind a live recording",
            ));
        }
        let back = || (self.history).rewind(&mut self.runtime, &mut self.authority, ticks);
        crate::fault::quietly(back).map_err(history_error)?;
        let tick = self.runtime.tick();
        if let Some(recording) = &mut self.recording {
            if recording.first_tick() > tick {
                self.restart_recording_after_change()?;
            } else {
                recording.truncate(tick);
            }
        }
        self.pending_commands.clear();
        self.storage.rewind(&self.authority.state, tick)?;
        self.restore = None;
        self.screen.requested_restore.get_mut().take();
        self.screen.reset_pose_cuts();
        self.screen.speaker.get_mut().drop_travelling();
        self.screen.drop_kicks();
        self.record_pose_cuts();
        self.authority.events.clear();
        if let Some(events) = &mut self.frames_events {
            let tick = self.runtime.tick();
            let lost_counts = events.truncate(tick);
            let restored = events.counts_through(Some(tick));
            for callback in self.frames.iter_mut().flatten() {
                callback.rewind(tick, &restored, lost_counts);
            }
        }
        self.inputs.roster.clear();
        self.inputs.pause.clear();
        self.inputs.scene = None;
        *self.screen.requested_scene.get_mut() = None;
        self.sampler.resume(&self.authority.state.input);
        self.settle_seats();
        self.sync_input_state();
        Ok(())
    }

    #[doc = harness_example!("Count layer index builds during this test.", "assert_eq!(game.space_index_builds(), 0);")]
    /// # Panics
    /// Only if an internal space update panicked while holding its lock.
    pub fn space_index_builds(&self) -> u64 {
        self.candidate.space.lock().expect("test space").builds()
            + self.candidate.space3d.lock().expect("test space").builds()
    }

    #[doc(hidden)]
    /// Count the places worked out for things on or under a parent, by every game of this thread.
    /// A chain costs a few for each of its links in a tick or a picture, however long it is.
    ///
    /// ```
    /// use thrum::{TestGame, prelude::*};
    /// let mut game = Game::new("Loose").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.spawn((Transform2d::ORIGIN,)).unwrap();
    /// let before = TestGame::attached_places();
    /// game.step().unwrap();
    /// assert_eq!(TestGame::attached_places(), before);
    /// ```
    pub fn attached_places() -> usize {
        crate::entity::family::places_worked()
    }

    /// Count builds of one layer's spatial grid during this test.
    ///
    /// # Panics
    /// Only if an internal space update panicked while holding its lock.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Arena").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert_eq!(game.space_layer_builds(Layer::new("walls")), 0);
    /// ```
    pub fn space_layer_builds(&self, layer: crate::Layer) -> u64 {
        self.candidate
            .space
            .lock()
            .expect("test space")
            .layer_builds(layer)
            + self
                .candidate
                .space3d
                .lock()
                .expect("test space")
                .layer_builds(layer)
    }

    #[doc = harness_example!("Digest the committed world and its resources.", "let start = game.digest();", "game.set_resource(Score(2)).unwrap();", "assert_ne!(game.digest(), start);")]
    /// # Panics
    /// Only if an engine registration invariant is broken.
    pub fn digest(&self) -> u64 {
        self.runtime
            .world_digest(&self.authority.state, |_, _| {})
            .expect("all SDK columns have canonical encoding")
    }

    #[doc = harness_example!("Spawn a tuple of components at the current tick.", "let entity = game.spawn((Health(3),)).unwrap();", "assert!(game.alive(entity));")]
    /// # Errors
    /// The bundle is invalid or the world is full.
    /// # Panics
    /// Only if an internal harness rule is invoked more than once.
    pub fn spawn(&mut self, bundle: impl Spawn) -> Result<Entity> {
        let mut bundle = Some(bundle);
        self.run(move |mut entities: Entities<'_>| {
            entities.spawn(bundle.take().expect("rule runs once"))
        })
    }

    #[doc = harness_example!("Despawn this entity at the current tick.", "let entity = game.spawn((Health(3),)).unwrap();", "assert!(game.despawn(entity).unwrap());", "assert!(!game.alive(entity));")]
    /// # Errors
    /// The edit was refused.
    pub fn despawn(&mut self, entity: Entity) -> Result<bool> {
        self.run(move |mut entities: Entities<'_>| entities.despawn(entity))
    }

    #[doc = harness_example!("Set a component at the current tick.", "let entity = game.spawn((Health(3),)).unwrap();", "game.set(entity, Health(5)).unwrap();", "assert_eq!(game.get::<Health>(entity).unwrap().0, 5);")]
    /// # Errors
    /// The entity is gone or the component value was refused.
    /// # Panics
    /// Only if an internal harness rule is invoked more than once.
    pub fn set<T: crate::data::WritableComponent>(&mut self, entity: Entity, value: T) -> Result {
        self.get::<T>(entity)?;
        let mut value = Some(value);
        self.run(move |mut entities: Entities<'_>| {
            entities.insert(entity, value.take().expect("rule runs once"));
        })
    }

    #[doc = harness_example!("Read a copy of this entity's component.", "let entity = game.spawn((Health(3),)).unwrap();", "assert_eq!(game.get::<Health>(entity).unwrap().0, 3);")]
    /// # Errors
    /// The entity is gone or the component is absent.
    pub fn get<T: Component>(&self, entity: Entity) -> Result<T> {
        let world = self.runtime.read();
        let column = Column::of::<T>();
        if let Some(handle) = world.handle(entity.stable())
            && world.has_component(handle, column.key)
        {
            return world
                .with(
                    self.authority.program.bindings().read::<T>(),
                    handle,
                    |stored| stored.0,
                )
                .map_err(|error| Error::invalid(format!("entity {entity}"), error.to_string()));
        }
        if self.is_unread(column) {
            let subject = format!("{entity:?} and {}", crate::scene::check::short(column.name));
            return Err(access::never_kept("T0502", subject, column));
        }
        Err(Error::refused(
            "T0502",
            format!("entity {entity} and {}", type_name::<T>()),
            "entity is gone or lacks the component",
            "Use a live entity that holds the requested component.",
        ))
    }

    #[doc = harness_example!("Read a copy of a resource in the current world.", "assert_eq!(game.resource::<Score>().unwrap().0, 0);")]
    /// # Errors
    /// The resource is absent.
    pub fn resource<T: Data>(&self) -> Result<T> {
        self.authority
            .state
            .resource::<T>()
            .cloned()
            .ok_or_else(|| {
                Error::refused(
                    "T0201",
                    type_name::<T>(),
                    "this world does not provide the resource",
                    "Register the value with Game::resource or scene.resource.",
                )
            })
    }

    #[doc = harness_example!("Change a registered resource at the current tick.", "game.set_resource(Score(2)).unwrap();", "assert_eq!(game.resource::<Score>().unwrap().0, 2);")]
    /// # Errors
    /// The resource is missing or the value is invalid.
    pub fn set_resource<T: Resource>(&mut self, value: T) -> Result {
        let mut value = Some(value);
        self.run(move |mut resource: ResMut<'_, T>| {
            if let Some(value) = value.take() {
                *resource = value;
            }
        })
    }

    #[doc = harness_example!("Whether this entity is still alive.", "let entity = game.spawn((Health(3),)).unwrap();", "assert!(game.alive(entity));")]
    pub fn alive(&self, entity: Entity) -> bool {
        self.runtime.handle(entity.stable()).is_some()
    }

    #[doc = harness_example!("Find all matching live entities in spawn order.", "let a = game.spawn((Health(3),)).unwrap();", "let b = game.spawn((Health(5),)).unwrap();", "assert_eq!(game.find::<With<Health>>(), [a, b]);")]
    pub fn find<F: Filter>(&self) -> Vec<Entity> {
        let world = self.runtime.read();
        let mut entities = Vec::new();
        collect_entities(&world, &mut entities);
        matching::<F>(&world, &entities, &self.authority.state.tree)
    }

    #[doc = harness_example!("Count live entities that match a filter.", "game.spawn((Health(3),)).unwrap();", "assert_eq!(game.count::<With<Health>>(), 1);")]
    pub fn count<F: Filter>(&self) -> u32 {
        u32::try_from(self.find::<F>().len()).unwrap_or(u32::MAX)
    }

    /// Whether nothing in the game reads a component, so that the world leaves it out.
    fn is_unread(&self, column: Column) -> bool {
        let known = &self.authority.program.columns;
        !known.iter().any(|known| known.key == column.key)
    }

    #[doc = harness_example!("Find the sole entity that matches a filter.", "let entity = game.spawn((Health(3),)).unwrap();", "assert_eq!(game.single::<With<Health>>().unwrap(), entity);")]
    /// # Errors
    /// The filter matches zero entities or more than one.
    pub fn single<F: Filter>(&self) -> Result<Entity> {
        let entities = self.find::<F>();
        if let [entity] = entities.as_slice() {
            return Ok(*entity);
        }
        let mut asked = access::Projection::default();
        F::describe(&mut asked);
        if let Some(column) = asked.present.iter().find(|column| self.is_unread(**column)) {
            return Err(access::never_kept(
                "T0304",
                type_name::<F>().to_owned(),
                *column,
            ));
        }
        Err(Error::refused(
            "T0304",
            type_name::<F>(),
            format!("Single matched {} entities", entities.len()),
            "Ensure that exactly one entity matches, or use find.",
        ))
    }

    #[doc = harness_example!("Read the current phase's typed value.", "assert_eq!(game.phase::<Stage>().unwrap(), Stage::Play);")]
    /// # Errors
    /// The running scene has no phase of this type.
    pub fn phase<P: PhaseType>(&self) -> Result<P> {
        let state = &self.authority.state;
        state
            .phase
            .and_then(|phase| {
                self.authority
                    .program
                    .names()
                    .phase_value(state.scene, phase)
            })
            .cloned()
            .ok_or_else(|| {
                Error::refused(
                    "T0503",
                    type_name::<P>(),
                    "no phase of that type is running",
                    "Enter a scene with the requested phase type.",
                )
            })
    }

    #[doc = harness_example!("Read the value with which the running scene was entered.", "game.go_to(Finished(8)).unwrap();", "assert_eq!(game.scene::<Finished>().unwrap().0, 8);")]
    /// # Errors
    /// The requested scene is not the running scene.
    pub fn scene<S: SceneType>(&self) -> Result<S> {
        self.authority
            .state
            .scene_value
            .as_ref()
            .and_then(|value| value.0.any().downcast_ref::<S>())
            .cloned()
            .ok_or_else(|| {
                Error::refused(
                    "T0503",
                    type_name::<S>(),
                    "this scene is not running",
                    "Check in_scene or enter the requested scene.",
                )
            })
    }

    #[doc = harness_example!("Whether a scene of this type is running.", "assert!(game.in_scene::<()>());", "assert!(!game.in_scene::<Finished>());")]
    pub fn in_scene<S: SceneType>(&self) -> bool {
        self.authority.program.names().scene::<S>() == Some(self.authority.state.scene)
    }

    #[doc = harness_example!("Enter the named scene immediately, without advancing a tick.", "game.go_to(Finished(8)).unwrap();", "assert_eq!(game.scene::<Finished>().unwrap().0, 8);")]
    /// # Errors
    /// The scene is not registered or its transition was refused.
    pub fn go_to<S: SceneType>(&mut self, value: S) -> Result {
        let index = self.authority.program.names().scene::<S>().ok_or_else(|| {
            Error::refused(
                "T0305",
                type_name::<S>(),
                "the requested scene was never registered",
                "Add its description with Game::scene(..).",
            )
        })?;
        self.edit(Operation::Transition(Transition::Scene(
            index,
            Arc::new(value),
        )))
    }

    #[doc = harness_example!("Enter another phase of the running scene without advancing a tick.", "game.go_to_phase(Stage::Overtime).unwrap();", "assert_eq!(game.phase::<Stage>().unwrap(), Stage::Overtime);")]
    /// # Errors
    /// The phase does not belong to the running scene or the transition was refused.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "phase requests take a phase value like scene requests"
    )]
    pub fn go_to_phase<P: PhaseType>(&mut self, phase: P) -> Result {
        let index = self
            .authority
            .program
            .names()
            .phase(self.authority.state.scene, &phase)
            .ok_or_else(|| {
                Error::refused(
                    "T0503",
                    type_name::<P>(),
                    "the running scene has no such phase",
                    "Add a phase block to the scene description.",
                )
            })?;
        self.edit(Operation::Transition(Transition::Phase(index)))
    }

    #[doc = harness_example!("Read events of this type since the preceding read.", "game.step().unwrap();", "assert_eq!(game.events::<Point>(), [Point]);", "assert!(game.events::<Point>().is_empty());")]
    pub fn events<E: Event>(&mut self) -> Vec<E> {
        self.authority.events.take::<E>()
    }

    #[doc = harness_example!("Run one rule or closure immediately at the current tick.", "game.run(|mut score: ResMut<Score>| score.0 += 1).unwrap();", "assert_eq!(game.resource::<Score>().unwrap().0, 1);")]
    /// # Errors
    /// The rule cannot acquire its parameters, returns an error as a rule
    /// result, or proposes an invalid edit.
    ///
    /// For a rule that takes [`crate::Random`], pass the named function
    /// directly. Each call draws as that function's first run at this tick.
    ///
    /// # Panics
    /// Only if an internal harness invariant is broken.
    pub fn run<M, O: Send + 'static>(
        &mut self,
        function: impl RuleShape<M, O> + RuleFunction<M, O>,
    ) -> Result<O> {
        self.run_invocation(function.compile())
    }

    fn run_invocation<O: Send + 'static>(&mut self, mut invocation: Invocation<O>) -> Result<O> {
        let random_identity = invocation.random_identity()?;
        if let Some(identity) = random_identity {
            self.authority.program.rule_names.check(
                invocation.name,
                identity,
                RuleOrigin::Manual,
            )?;
            self.manual_names
                .check(invocation.name, identity, RuleOrigin::Manual)?;
        }
        self.authority
            .program
            .prepare_manual(&invocation, &self.authority.state)?;
        let output = Arc::new(Mutex::new(None));
        let result = Arc::clone(&output);
        let name = invocation.name;
        let signature = invocation.signature.clone();
        let identity = invocation.identity;
        let stream = invocation.stream;
        let invoke = move |context: &mut Context<'_, '_>, parts: &ReadContextParts<'_>| {
            let mut value = invocation.call(context, parts)?;
            let outcome: &mut dyn Any = &mut value;
            if let Some(outcome) = outcome.downcast_mut::<Result>() {
                std::mem::replace(outcome, Ok(()))?;
            }
            *result.lock().expect("manual result") = Some(value);
            Ok(())
        };
        self.edit(Operation::Manual(Invocation {
            name,
            signature,
            stream,
            identity,
            invoke: Box::new(invoke),
        }))?;
        if let Some(identity) = random_identity {
            self.manual_names
                .remember(name, identity, RuleOrigin::Manual);
        }
        Ok(output
            .lock()
            .expect("manual result")
            .take()
            .expect("manual rule ran"))
    }

    fn edit(&mut self, operation: Operation) -> Result {
        // Between-tick rules can see only the committed roster, but they
        // cannot take a seat already promised for the next tick.
        for change in &self.inputs.roster {
            if let RosterChange::Join { seat, .. } = *change {
                self.candidate.reserved_seats[seat] = true;
            }
        }
        *self.authority.operation.get_mut().expect("operation") = operation;
        let result = self.runtime.edit_current_if_changed(
            &mut self.authority,
            &mut self.candidate,
            |authority, candidate| authority.state != candidate.state,
        );
        *self.authority.operation.get_mut().expect("operation") = Operation::Tick;
        self.candidate.reserved_seats.fill(false);
        let changed = result.map_err(operation_result)?;
        self.record_offer_notices();
        if matches!(self.candidate.transition, Some(Transition::Scene(..))) {
            *self.screen.requested_scene.get_mut() = None;
            self.screen.requested_pause.set(None);
            self.inputs.pause.clear();
            self.tell_the_scene_that_was_left();
            self.collect_frame_events();
        }
        self.authority.events.collect(&mut self.candidate.events);
        if changed {
            self.record_pose_cuts();
            self.history = RuntimeHistory::new(&self.runtime, &self.authority, self.history_ticks);
            self.sync_input_state();
            self.restart_recording_after_change()?;
        }
        Ok(())
    }
}

fn history_error(error: HistoryError<Error>) -> Error {
    match error {
        HistoryError::Tick(error) => operation_result(error),
        error => Error::refused(
            "T0505",
            "test history",
            error.to_string(),
            "Rewind within the retained interval of the current run.",
        ),
    }
}

impl HistoryGame for Authority {
    type HistoryState = State;
    type HistoryRecord = TickInputs;
    type TickRequest = TickInputs;
    fn history_revision(&self) -> u64 {
        0
    }
    fn history_state(&self) -> &State {
        &self.state
    }
    fn restore_history_state(&mut self, state: &State) {
        self.state.clone_from(state);
    }
    fn new_history_record(&self) -> TickInputs {
        TickInputs::default()
    }
    fn record_history_tick(&self, request: &TickInputs, record: &mut TickInputs) {
        record.clone_from(request);
    }
    fn prepare_history_tick(
        &mut self,
        _: &GameRuntime<Self>,
        _: u64,
        record: &TickInputs,
    ) -> Result {
        self.inputs.clone_from(record);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    impl super::TestGame {
        pub(crate) fn stored_paths(&self) -> usize {
            self.candidate
                .space
                .lock()
                .expect("motion scratch")
                .path_count()
        }
    }
}
