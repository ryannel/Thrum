use std::{any::TypeId, marker::PhantomData, sync::Arc};

use crate::{
    Error, PhaseType, Resource, Result, SceneType, Seconds,
    names::type_name,
    rule::{Invocation, ReadFunction, Rule, RuleShape, Rules, Scheduling},
    runtime::ValueRef,
};

pub(crate) mod authored;
pub(crate) mod check;
mod hit_stop;
mod phase;
mod players;
mod program;
pub use hit_stop::{HitStop, StillRequests};
pub use phase::{Phase, PhaseMut, PhaseRequests, SceneRequests, Scenes};
pub use players::{PlayerLine, PlayerSpawn, SpawnCallback};
#[cfg(feature = "multiplayer")]
pub(crate) use program::ControllerRules;
pub(crate) use program::Program;
#[cfg(feature = "dev")]
pub(crate) use program::trace::RuleTrace;

macro_rules! example {
    ($description:literal, $($code:literal),+ $(,)?) => {
        concat!($description, "\n\n```\n# use thrum::prelude::*;\n",
                $($code, "\n",)+ "```\n")
    };
}

macro_rules! scene_example {
    ($description:literal, $($code:literal),+ $(,)?) => {
        example!($description,
            "# #[derive(Phase)] enum Stage { Play, Overtime }",
            "# let mut scene = Scene::<()>::default();",
            $($code),+)
    };
}

#[derive(Default)]
pub(crate) struct Names(pub(crate) Vec<SceneNames>);

pub(crate) struct SceneNames {
    pub(crate) id: TypeId,
    pub(crate) phase_values: Vec<ValueRef>,
    pub(crate) authored: fn(&str) -> Result<ValueRef>,
    pub(crate) fields: fn() -> Vec<authored::AuthoredField>,
    pub(crate) schema: u128,
    #[cfg(feature = "dev")]
    pub(crate) shape: fn() -> crate::dev::FieldValue,
    pub(crate) saved: u128,
    pub(crate) portable: PortableScene,
    pub(crate) image: crate::runtime::image::ReadValue,
}

type PortableScene = fn(&[u8], &crate::content::Catalog) -> std::result::Result<ValueRef, String>;

impl Names {
    pub(crate) fn scene<S: SceneType>(&self) -> Option<usize> {
        self.0
            .iter()
            .position(|definition| definition.id == TypeId::of::<S>())
    }

    pub(crate) fn phase<P: PhaseType>(&self, scene: usize, value: &P) -> Option<usize> {
        self.0
            .get(scene)?
            .phase_values
            .iter()
            .position(|known| known.any().downcast_ref() == Some(value))
    }

    pub(crate) fn phase_value<P: PhaseType>(&self, scene: usize, phase: usize) -> Option<&P> {
        self.0
            .get(scene)?
            .phase_values
            .get(phase)?
            .any()
            .downcast_ref()
    }
}

#[derive(Default)]
pub(crate) struct Definition {
    #[cfg(feature = "dev")]
    written_rules: usize,
    pub(crate) label: &'static str,
    pub(crate) resources: Vec<ValueRef>,
    pub(crate) space_cell: Option<crate::CellSize>,
    pub(crate) tiles: Arc<crate::Tileset>,
    pub(crate) level_limit: Option<usize>,
    /// The level files it brings in.
    pub(crate) files: Vec<&'static crate::level3d::Plan>,
    pub(crate) phase_values: Vec<ValueRef>,
    pub(crate) first_phase: Option<usize>,
    pub(crate) known_phases: check::Phases,
    pub(crate) phases: Vec<PhaseDefinition>,
    pub(crate) main: Vec<(Option<usize>, Rule)>,
    pub(crate) enter: Vec<Rule>,
    pub(crate) exit: Vec<Rule>,
    pub(crate) invalid: Option<Error>,
    pub(crate) player_spawn: Option<(usize, Arc<SpawnCallback>)>,
    pub(crate) away: crate::Away,
    /// The scene says what its players are, so it is no menu.
    pub(crate) players: bool,
    /// How people at one machine share the picture, if the scene says.
    pub(crate) split: Option<crate::Split>,
    pub(crate) frames: Vec<crate::frame::FrameCallback>,
    pub(crate) accepts: std::collections::BTreeMap<TypeId, &'static str>,
    pub(crate) deals: Vec<crate::__derive::Deal>,
    pub(crate) shader: Option<ShaderAsset>,
    pub(crate) models: Vec<crate::ModelAsset>,
    pub(crate) camera: Option<crate::Camera2d>,
    pub(crate) camera3d: Option<crate::Camera3d>,
    pub(crate) sky: Option<crate::Sky>,
    #[cfg(feature = "dev")]
    pub(crate) lines: crate::game::dev::tuned::Lines,
    pub(crate) ground: Option<crate::Ground>,
    pub(crate) acoustics: Option<crate::Acoustics>,
    /// The lens the scene starts with, and the text the display draws it with.
    pub(crate) lens: Option<(crate::Lens, crate::frame::lens::Glass)>,
    pub(crate) music: Option<crate::MusicAsset>,
    pub(crate) background: Option<crate::Color>,
    pub(crate) lighting: Option<crate::Lighting2d>,
    pub(crate) max_particles: Option<usize>,
    pub(crate) context: Option<crate::InputContext>,
}

impl Definition {
    /// Bring in a level file before any rule of the scene, as it is entered and whenever the world
    /// holds something else than the file does.
    fn bring_in(
        &mut self,
        level: crate::LevelAsset,
        layer: crate::SolidLayer,
        made: crate::made::Made,
    ) -> crate::LevelFile<'_> {
        use crate::{
            Collider3d, Entities, Entity, Level3d, LevelMut3d, Light3d, Model, Query, level3d,
        };
        // A rule is copied, and a scene is made again only when its maker saves.
        let plan: &'static level3d::Plan =
            Box::leak(Box::new(level3d::Plan::new(level, layer, made)));
        self.models.extend(plan.models());
        let at = self.files.len();
        let bring = move |mut level: LevelMut3d<'_>,
                          mut entities: Entities<'_>,
                          standing: Query<'_, (Entity, &level3d::Standing)>,
                          // What a file may give, for a game that names none of it.
                          _: Query<'_, (&Model, &Light3d, &Collider3d)>| {
            level3d::bring_in(plan, &mut level, &mut entities, &standing);
        };
        let changed = move |level: Level3d<'_>| !level3d::stands(plan, &level);
        let mut entering = self.authored_rules(bring);
        let mut keeping = self.authored_rules(bring.when(changed));
        for rule in entering.iter_mut().chain(&mut keeping) {
            rule.invoke
                .is_own::<level3d::Plan>(crate::physics::BRING_NAME);
            for condition in &mut rule.conditions {
                if let Some(condition) = Arc::get_mut(condition) {
                    condition.is_own::<level3d::Plan>(crate::physics::BRING_NAME);
                }
            }
        }
        self.enter.insert(at, entering.remove(0));
        self.main.insert(at, (None, keeping.remove(0)));
        self.files.push(plan);
        crate::LevelFile {
            plan,
            scene: PhantomData,
        }
    }

    /// Whether the scene says it has a level: tiles, or a count of level shapes.
    pub(crate) fn has_level(&self) -> bool {
        !self.tiles.is_empty() || self.level_limit.is_some()
    }

    /// Whether the scene says it shows a 3D world: a `Camera3d`, a sky, a ground, acoustics or
    /// a lens.
    pub(crate) fn is_3d(&self) -> bool {
        self.camera3d.is_some()
            || self.sky.is_some()
            || self.ground.is_some()
            || self.acoustics.is_some()
            || self.lens.is_some()
    }

    pub(crate) fn level_limit(&self) -> usize {
        // A level file has places of its own, whatever a maker puts in it.
        let files = self.files.iter().map(|file| file.places());
        self.level_limit.unwrap_or(256) + files.sum::<usize>()
    }

    /// The frame functions that take a value of the screen, by its type.
    #[cfg(feature = "dev")]
    pub(crate) fn setters(&self) -> Vec<(TypeId, &'static str)> {
        let each = |frame: &crate::frame::FrameCallback| {
            let name = frame.name;
            frame
                .screen_types()
                .map(move |kind| (kind, name))
                .collect::<Vec<_>>()
        };
        self.frames.iter().flat_map(each).collect()
    }

    #[cfg(feature = "dev")]
    fn remember_rule_order(&mut self, rule: &mut Rule) {
        rule.written_order = self.written_rules;
        self.written_rules += 1;
    }

    #[cfg_attr(
        not(feature = "dev"),
        expect(
            clippy::unused_self,
            reason = "only dev builds retain authored rule order"
        )
    )]
    fn authored_rules<M>(&mut self, authored: impl Rules<M>) -> Vec<Rule> {
        let mut rules = Vec::new();
        authored.into_rules(&mut rules);
        #[cfg(feature = "dev")]
        for rule in &mut rules {
            self.remember_rule_order(rule);
        }
        rules
    }

    pub(crate) fn callback_names(&self, names: &mut Vec<&'static str>) {
        fn list_rules<'a>(
            rules: impl IntoIterator<Item = &'a Rule>,
            names: &mut Vec<&'static str>,
        ) {
            for rule in rules {
                names.push(rule.invoke.name);
                names.extend(rule.conditions.iter().map(|condition| condition.name));
            }
        }
        list_rules(
            self.main
                .iter()
                .map(|(_, rule)| rule)
                .chain(&self.enter)
                .chain(&self.exit),
            names,
        );
        for phase in &self.phases {
            list_rules(phase.enter.iter().chain(&phase.exit), names);
            if let Some(Duration::Read(read)) = &phase.duration {
                names.push(read.name);
            }
            if let Some(Expiry::Run(rules)) = &phase.expiry {
                list_rules(rules, names);
            }
        }
        self.auxiliary_callback_names(names);
    }

    pub(crate) fn auxiliary_callback_names(&self, names: &mut Vec<&'static str>) {
        if let Some((_, spawn)) = &self.player_spawn {
            names.push(spawn.name);
        }
        names.extend(self.deals.iter().map(|deal| deal.0.name));
        names.extend(
            self.tiles
                .callbacks()
                .map(|callback| callback.invoke.lock().expect("glyph callback").name),
        );
    }

    #[cfg(feature = "multiplayer")]
    pub(crate) fn match_player_spawn(&self) -> Option<(usize, &'static str, Option<u128>)> {
        self.player_spawn
            .as_ref()
            .map(|(position, spawn)| (*position, spawn.name, spawn.prefab))
    }
}

#[derive(Default)]
pub(crate) struct PhaseDefinition {
    pub(crate) enter: Vec<Rule>,
    pub(crate) exit: Vec<Rule>,
    pub(crate) duration: Option<Duration>,
    pub(crate) expiry: Option<Expiry>,
}

impl PhaseDefinition {
    /// Every rule the phase runs of its own: on entry, on exit and when its length is over.
    fn rules(&self) -> impl Iterator<Item = &Rule> {
        let expiry: &[Rule] = match &self.expiry {
            Some(Expiry::Run(rules)) => rules,
            _ => &[],
        };
        self.enter.iter().chain(&self.exit).chain(expiry)
    }
}

#[doc = example!("Prepared phase duration.", "use thrum::__derive::Duration;", "let _ = Duration::Fixed(seconds(2));")]
#[doc(hidden)]
pub enum Duration {
    /// A fixed phase duration.
    /// ```
    /// let _ = thrum::__derive::Duration::Fixed(thrum::seconds(2));
    /// ```
    Fixed(
        /// The fixed interval.
        /// ```
        /// let _ = thrum::__derive::Duration::Fixed(thrum::seconds(2));
        /// ```
        Seconds,
    ),
    /// A duration calculated from the world on phase entry.
    /// ```
    /// use thrum::{__derive::{Duration, RuleFunction}, seconds};
    /// let _ = Duration::Read((|| seconds(2)).compile());
    /// ```
    Read(
        /// The function prepared for entry.
        /// ```
        /// use thrum::{__derive::{Duration, RuleFunction}, seconds};
        /// let _ = Duration::Read((|| seconds(2)).compile());
        /// ```
        Invocation<Seconds>,
    ),
}

pub(crate) enum Expiry {
    Phase(usize),
    Run(Vec<Rule>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Landing {
    Rules,
    LeavingScene,
    LeavingPhase,
    EnteringScene,
    EnteringPhase,
}

/// A named 2D fragment hook in the game's asset catalog.
///
/// ```
/// const TINT: thrum::ShaderAsset = thrum::ShaderAsset::new("tint");
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShaderAsset(pub(crate) &'static str);

impl ShaderAsset {
    /// Resolve a path under `assets` without its `.wgsl` extension.
    ///
    /// ```
    /// let tint = thrum::ShaderAsset::new("effects/tint");
    /// ```
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }
}

/// The camera `Scene::camera` takes: a `Camera2d` for a 2D scene or a `Camera3d` for a 3D one.
///
/// ```
/// use thrum::prelude::*;
/// fn stage(scene: &mut Scene, camera: impl Into<thrum::SceneCamera>) { scene.camera(camera); }
/// fn table(scene: &mut Scene) { stage(scene, Camera2d::fit_height(14.0)); }
/// fn valley(scene: &mut Scene) { stage(scene, Camera3d::orbiting_my_character()); }
/// ```
#[derive(Clone, Copy)]
#[expect(
    clippy::large_enum_variant,
    reason = "a scene makes one, once, and a 3D camera holds its kicks"
)]
pub enum SceneCamera {
    /// A camera on the 2D world.
    ///
    /// ```
    /// let _: thrum::SceneCamera = thrum::Camera2d::fit_height(14.0).into();
    /// ```
    Flat(crate::Camera2d),
    /// A camera in the 3D world.
    ///
    /// ```
    /// let _: thrum::SceneCamera = thrum::Camera3d::default().into();
    /// ```
    Deep(crate::Camera3d),
}

impl From<crate::Camera2d> for SceneCamera {
    fn from(camera: crate::Camera2d) -> Self {
        Self::Flat(camera)
    }
}

impl From<crate::Camera3d> for SceneCamera {
    fn from(camera: crate::Camera3d) -> Self {
        Self::Deep(camera)
    }
}

#[doc = example!("Describe a scene with its own rules and phase blocks.", "fn play(scene: &mut Scene) { scene.rules(|| {}); }", "let _game = Game::new(\"Example\").scene(play);")]
pub struct Scene<S: SceneType = ()> {
    definition: Definition,
    marker: PhantomData<S>,
}

impl<S: SceneType> Default for Scene<S> {
    fn default() -> Self {
        Self {
            definition: Definition {
                label: type_name::<S>(),
                ..Definition::default()
            },
            marker: PhantomData,
        }
    }
}

impl<S: SceneType> Scene<S> {
    /// Run a function, or a tuple of them in the written order, once for each picture of this
    /// scene.
    ///
    /// ```
    /// use thrum::{Frame, Scene};
    /// fn draw(_: Frame) {}
    /// Scene::<()>::default().each_frame(draw);
    /// Scene::<()>::default().each_frame((draw, |_: Frame| {}));
    /// ```
    ///
    /// ```compile_fail
    /// use thrum::{PlayersMut, Scene};
    /// fn change(_: PlayersMut) {}
    /// Scene::<()>::default().each_frame(change);
    /// ```
    pub fn each_frame<M>(
        &mut self,
        functions: impl crate::frame::FrameShape<M> + crate::frame::FrameFunctions<M>,
    ) {
        functions.compile_into(&mut self.definition.frames);
    }

    /// Give this scene the menu its players expect: Escape, the pad's menu button or a button on a
    /// phone holds the game and offers their options.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn play(scene: &mut Scene) { scene.pause_menu(PauseMenu::new()); }
    /// ```
    pub fn pause_menu(&mut self, menu: crate::PauseMenu) {
        self.definition.frames.push(menu.compile());
    }

    /// Allow this scene's local screen to request entry to `T`.
    ///
    /// ```
    /// use thrum::Scene;
    /// #[derive(Scene)] struct Results;
    /// Scene::<()>::default().accepts::<Results>();
    /// ```
    pub fn accepts<T: SceneType>(&mut self) {
        self.accepts_kind(TypeId::of::<T>(), type_name::<T>());
    }

    pub(crate) fn accepts_kind(&mut self, kind: TypeId, name: &'static str) {
        self.definition.accepts.insert(kind, name);
    }

    /// Name models that this scene shows after it has begun, such as what a rule spawns. The models
    /// that stand in a scene as it begins need no naming, and neither do those of a prefab. The
    /// scene waits for the models it names, and they are fetched while the scene before it runs.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const CRATE: ModelAsset = ModelAsset::new("props/crate", [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]);
    /// Scene::<()>::default().models([CRATE]);
    /// ```
    pub fn models(&mut self, models: impl IntoIterator<Item = crate::ModelAsset>) {
        self.definition.models.extend(models);
    }

    /// Register the named functions that deal this scene's offers.
    ///
    /// ```
    /// fn cards() -> [u32; 2] { [1, 2] }
    /// thrum::Scene::<()>::default().deals(cards);
    /// ```
    pub fn deals<M>(&mut self, deals: impl crate::__derive::Deals<M>) {
        deals.collect(&mut self.definition.deals);
    }

    /// Shade world sprites with the asset's `shade_sprite` fragment function.
    /// The hook returns premultiplied linear colour. UI paint is unaffected.
    ///
    /// ```
    /// let mut scene = thrum::Scene::<()>::default();
    /// scene.shader(thrum::ShaderAsset::new("tint"));
    /// ```
    pub fn shader(&mut self, shader: ShaderAsset) {
        self.definition.shader = Some(shader);
    }

    /// Choose the camera this scene starts with. A `Camera2d` makes it a 2D scene and a
    /// `Camera3d` a 3D one, and a game is one or the other in every scene that shows a world. A
    /// scene with only an interface needs no camera.
    ///
    /// ```
    /// let mut scene = thrum::Scene::<()>::default();
    /// scene.camera(thrum::Camera2d::fit_height(14.0));
    /// let mut valley = thrum::Scene::<()>::default();
    /// valley.camera(thrum::Camera3d::following_my_character());
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn camera(&mut self, camera: impl Into<SceneCamera>) {
        #[cfg(feature = "dev")]
        {
            self.definition.lines.camera = crate::made::Made::here();
        }
        match camera.into() {
            SceneCamera::Flat(camera) => self.definition.camera = Some(camera),
            SceneCamera::Deep(camera) => self.definition.camera3d = Some(camera),
        }
    }

    /// Choose the Sun and air this 3D scene starts with. The screen's `Screen<Sky>` changes them
    /// while it runs.
    ///
    /// ```
    /// let mut scene = thrum::Scene::<()>::default();
    /// scene.sky(thrum::Sky::clear().sun(22.0, 235.0));
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn sky(&mut self, sky: crate::Sky) {
        self.definition.sky = Some(sky);
        #[cfg(feature = "dev")]
        {
            self.definition.lines.sky = crate::made::Made::here();
        }
    }

    /// Lay the ground a 3D scene stands on: level to the horizon, or a [`Terrain`](crate::Terrain).
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const GROUND: Layer = Layer::new("ground");
    /// const LAND: Noise = Noise::new(3);
    /// fn height(x: Num, z: Num) -> Num { LAND.hills(x, z, 200) * 20 }
    /// let mut yard = thrum::Scene::<()>::default();
    /// yard.ground(Ground::flat().material(Color::GREEN).on(GROUND));
    /// let mut valley = thrum::Scene::<()>::default();
    /// valley.ground(Terrain::shaped(1_024, 1, height).material(SoilAsset::GRASS).on(GROUND));
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn ground(&mut self, ground: impl Into<crate::Ground>) {
        self.definition.ground = Some(crate::Ground {
            made: crate::made::Made::here(),
            ..ground.into()
        });
    }

    /// Say what the place of this 3D scene does to its sounds. The screen's `Screen<Acoustics>`
    /// changes it while the scene runs.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const ROCK: Layer = Layer::new("rock");
    /// let mut scene = Scene::<()>::default();
    /// scene.acoustics(Acoustics::open().walls(ROCK));
    /// ```
    pub fn acoustics(&mut self, acoustics: crate::Acoustics) {
        self.definition.acoustics = Some(acoustics);
    }

    /// See this 3D scene through a lens: a vignette, film grain, colour fringes, bent lines and the
    /// exposure. The screen's `Screen<Lens>` changes it while the scene runs. Put `Lens::clean()` in
    /// a scene where only something that happens changes it.
    ///
    /// ```
    /// let mut scene = thrum::Scene::<()>::default();
    /// scene.lens(thrum::Lens::clean().vignette(0.4).grain(0.4));
    /// ```
    pub fn lens(&mut self, lens: crate::Lens) {
        self.definition.lens = Some((lens, crate::frame::lens::glass()));
    }

    /// Choose the music this scene starts: on entry the screen's `Screen<Music>` says it.
    ///
    /// ```
    /// let mut scene = thrum::Scene::<()>::default();
    /// scene.music(thrum::MusicAsset::new("music/dusk", &[]));
    /// ```
    pub fn music(&mut self, track: crate::MusicAsset) {
        self.definition.music = Some(track);
    }

    /// Choose the scene's background colour.
    ///
    /// ```
    /// let mut scene = thrum::Scene::<()>::default();
    /// scene.background(thrum::Color::NIGHT);
    /// ```
    pub fn background(&mut self, color: crate::Color) {
        self.definition.background = Some(color);
    }

    /// Make the scene lit, darkened to an ambient colour that each [`Light2d`](crate::Light2d)
    /// adds to: the whole picture, the background included, is multiplied by the light that
    /// falls on it. A sprite marked [`unlit`](crate::Sprite::unlit) keeps its own colours. A
    /// scene that does not call this draws as it always has, and its lights draw nothing.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut scene = Scene::<()>::default();
    /// scene.lighting(Lighting2d::ambient(Color::NIGHT));
    /// ```
    pub fn lighting(&mut self, lighting: crate::Lighting2d) {
        self.definition.lighting = Some(lighting);
    }

    /// Set the maximum number of live particles this scene holds at once (4,096 by default).
    /// Births past this limit are skipped and counted; no live particle is removed.
    ///
    /// ```
    /// fn arena(scene: &mut thrum::Scene) {
    ///     scene.max_particles(1_000);
    /// }
    /// ```
    pub fn max_particles(&mut self, max: usize) {
        self.definition.max_particles = Some(max);
    }

    /// Choose the input context at the first picture of this scene.
    ///
    /// ```
    /// let mut scene = thrum::Scene::<()>::default();
    /// scene.input_context(thrum::InputContext::PLAY);
    /// ```
    pub fn input_context(&mut self, context: crate::InputContext) {
        self.definition.context = Some(context);
    }

    /// Describe how this scene provides and controls player characters.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut scene = Scene::<()>::default();
    /// scene.players().spawn(|| (Transform2d::at(0, 0),));
    /// ```
    pub fn players(&mut self) -> PlayerLine<'_> {
        self.definition.players = true;
        PlayerLine {
            scene: &mut self.definition,
            control: None,
        }
    }

    /// Choose how people at one machine share this scene's picture.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn arena(scene: &mut Scene) {
    ///     scene.camera(Camera2d::fit(24.0, 14.0).keeping_us_in_view(40.0));
    ///     scene.split(Split::shared());
    /// }
    /// ```
    pub fn split(&mut self, split: crate::Split) {
        self.definition.split = Some(split);
    }

    /// Set the scene's spatial grid cell size.
    /// ```
    /// use thrum::{Scene, Space2d};
    /// Scene::<()>::default().space2d(Space2d::cells(4.0));
    /// ```
    pub fn space2d(&mut self, cell_size: crate::CellSize) {
        self.definition.space_cell = Some(cell_size);
    }

    /// Set what the rigid-body step steps with: gravity, the report threshold and the
    /// sub-steps. A scene that names `physics::step` and sets nothing gets gravity of 9.81
    /// downward, four sub-steps and no threshold.
    /// ```
    /// use thrum::prelude::*;
    /// Scene::<()>::default().physics2d(Physics2d::gravity(vec2(0, -2)).report_above(6));
    /// ```
    pub fn physics2d(&mut self, physics: crate::Physics2d) {
        let physics: ValueRef = Arc::new(physics);
        self.definition
            .resources
            .retain(|known| known.any().downcast_ref::<crate::Physics2d>().is_none());
        self.definition.resources.push(physics);
    }

    /// Set what the 3D rigid-body step steps with: gravity, the report threshold and the
    /// sub-steps. A scene that names `physics3d::step` and sets nothing gets gravity of 9.81
    /// downward, four sub-steps and no threshold.
    /// ```
    /// use thrum::prelude::*;
    /// Scene::<()>::default().physics3d(Physics3d::gravity(vec3(0, -2, 0)).report_above(6));
    /// ```
    pub fn physics3d(&mut self, physics: crate::Physics3d) {
        let physics: ValueRef = Arc::new(physics);
        self.definition
            .resources
            .retain(|known| known.any().downcast_ref::<crate::Physics3d>().is_none());
        self.definition.resources.push(physics);
    }

    /// Give this scene weather: the clouds, the wind and the rain that it opens under.
    ///
    /// Rules read it as `Res<Weather>` and change it as `ResMut<Weather>`.
    /// ```
    /// use thrum::prelude::*;
    /// Scene::<()>::default().weather(Weather::fair().wind(vec3(0, 0, 8)));
    /// ```
    pub fn weather(&mut self, weather: crate::Weather) {
        self.definition
            .resources
            .retain(|known| known.any().downcast_ref::<crate::Weather>().is_none());
        self.definition.resources.push(Arc::new(weather));
    }

    /// Set how the scene's walkers are worked out: how many of them steer every tick. A scene that
    /// names `walkers3d::step` and sets nothing steers the 400 nearest a player every tick.
    /// ```
    /// use thrum::prelude::*;
    /// Scene::<()>::default().walkers3d(Walkers3d::default().in_full(800));
    /// ```
    pub fn walkers3d(&mut self, walkers: crate::walkers3d::Walkers3d) {
        let walkers: ValueRef = Arc::new(walkers);
        self.definition.resources.retain(|known| {
            known
                .any()
                .downcast_ref::<crate::walkers3d::Walkers3d>()
                .is_none()
        });
        self.definition.resources.push(walkers);
    }

    /// Describe the glyphs of maps loaded in this scene.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut scene = Scene::<()>::default();
    /// scene.tiles(Tileset::new("dungeon").solid('#', Layer::new("stone")));
    /// ```
    pub fn tiles(&mut self, tiles: crate::Tileset) {
        self.definition.tiles = Arc::new(tiles);
        self.definition.space_cell.get_or_insert_default();
    }

    /// Bring in a level that a modelling program saved: its models, solid on this layer, its lamps
    /// and its empties as marks. It is there before the scene's first rule runs. Say of the objects
    /// that are something else what they are, by their names in the program.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const VILLAGE: LevelAsset = LevelAsset::new("village");
    /// const WALLS: Layer = Layer::new("walls");
    /// const GROUND: Layer = Layer::new("ground");
    /// fn village(scene: &mut Scene) {
    ///     scene.level(VILLAGE, WALLS).layer("Street*", GROUND).look_only("Ivy*");
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn level(
        &mut self,
        level: crate::LevelAsset,
        layer: impl Into<crate::SolidLayer>,
    ) -> crate::LevelFile<'_> {
        let made = crate::made::Made::here();
        self.definition.bring_in(level, layer.into(), made)
    }

    /// Set the number of map and shape pieces the scene can hold. The default is 256.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// Scene::<()>::default().level_shapes(64);
    /// ```
    pub const fn level_shapes(&mut self, count: usize) {
        self.definition.level_limit = Some(count);
    }

    #[doc = scene_example!("Provide a resource when this scene is entered.", "#[derive(Resource)] struct Score(u32);", "scene.resource(Score(0));")]
    pub fn resource(&mut self, value: impl Resource) {
        self.definition.resources.push(Arc::new(value));
    }

    #[doc = scene_example!("Append rules that run as the scene is entered.", "scene.on_enter(|tick: Tick| { let _ = tick.number(); });")]
    pub fn on_enter<M>(&mut self, rules: impl Scheduling<M> + Rules<M>) {
        let rules = self.definition.authored_rules(rules);
        self.definition.enter.extend(rules);
    }

    #[doc = scene_example!("Append rules that run before this scene is left.", "scene.on_exit(|| {});")]
    pub fn on_exit<M>(&mut self, rules: impl Scheduling<M> + Rules<M>) {
        let rules = self.definition.authored_rules(rules);
        self.definition.exit.extend(rules);
    }

    #[doc = scene_example!("Append rules in written order.", "fn advance(_: Tick) {}", "scene.rules(advance);")]
    ///
    /// Rules keep mutable gameplay state in resources or components so it can be rewound.
    /// ```compile_fail,E0525
    /// use thrum::Scene;
    /// let mut scene = Scene::<()>::default();
    /// let mut score = 0;
    /// scene.rules(move || { score += 1; });
    /// ```
    pub fn rules<M>(&mut self, rules: impl Scheduling<M> + Rules<M>) {
        let list = self.definition.authored_rules(rules);
        self.definition
            .main
            .extend(list.into_iter().map(|rule| (None, rule)));
    }

    #[doc = scene_example!("Append a description of part of this scene.", "fn enemies(scene: &mut Scene) { scene.rules(|| {}); }", "scene.add(enemies);")]
    pub fn add(&mut self, part: impl FnOnce(&mut Self)) {
        part(self);
    }

    #[doc = scene_example!("Declare the first phase of this scene.", "scene.phases(Stage::Play);")]
    pub fn phases<P: PhaseType>(&mut self, first: P) {
        if self.definition.first_phase.is_some() {
            self.definition.invalid = Some(Error::refused(
                "T0205",
                self.definition.label,
                "scene.phases(..) was called twice",
                "Declare the starting phase once.",
            ));
        } else {
            self.definition.known_phases = check::Phases {
                kind: Some(TypeId::of::<P>()),
                plain: P::__plain()
                    .into_iter()
                    .map(|phase| -> ValueRef { Arc::new(phase) })
                    .collect(),
            };
            self.definition.first_phase = Some(phase_index(&mut self.definition, first));
        }
    }

    #[doc = scene_example!("Describe a phase block in this position in the scene.", "scene.phase(Stage::Play).lasts(seconds(4));")]
    pub fn phase<P: PhaseType>(&mut self, phase: P) -> PhaseBlock<'_, P> {
        let index = phase_index(&mut self.definition, phase);
        PhaseBlock {
            definition: &mut self.definition,
            index,
            marker: PhantomData,
        }
    }

    pub(crate) fn build(mut self) -> Result<(SceneNames, Definition)> {
        if let Some(error) = self.definition.invalid.take() {
            return Err(error);
        }
        check::phases(&mut self.definition)?;
        crate::physics::complete_scene(&mut self.definition)?;
        let names = SceneNames {
            id: TypeId::of::<S>(),
            schema: S::SCHEMA_ID,
            #[cfg(feature = "dev")]
            shape: S::dev_shape,
            saved: S::SAVED_ID,
            portable: crate::game::restart::decode::<S>,
            image: crate::runtime::image::read_value::<S>,
            phase_values: std::mem::take(&mut self.definition.phase_values),
            authored: |text| S::__authored(text).map(|value| -> ValueRef { Arc::new(value) }),
            fields: S::__fields,
        };
        Ok((names, self.definition))
    }
}

fn phase_index<P: PhaseType>(definition: &mut Definition, phase: P) -> usize {
    if let Some(index) = definition
        .phase_values
        .iter()
        .position(|known| known.any().downcast_ref() == Some(&phase))
    {
        return index;
    }
    let index = definition.phase_values.len();
    definition.phase_values.push(Arc::new(phase));
    definition.phases.push(PhaseDefinition::default());
    index
}

#[doc = scene_example!("Describe the rules, entry, exit and length of one phase.", "let block = scene.phase(Stage::Play);", "block.lasts(seconds(4)).then(Stage::Overtime);")]
pub struct PhaseBlock<'a, P> {
    definition: &'a mut Definition,
    index: usize,
    marker: PhantomData<P>,
}

impl<P: PhaseType> PhaseBlock<'_, P> {
    #[doc = scene_example!("Append rules that run as this phase is entered.", "scene.phase(Stage::Play).on_enter(|tick: Tick| { let _ = tick.number(); });")]
    #[expect(
        clippy::return_self_not_must_use,
        reason = "each phase declaration takes effect even when it ends a chain"
    )]
    pub fn on_enter<M>(self, rules: impl Scheduling<M> + Rules<M>) -> Self {
        let rules = self.definition.authored_rules(rules);
        self.definition.phases[self.index].enter.extend(rules);
        self
    }

    #[doc = scene_example!("Append rules that run as this phase is left.", "scene.phase(Stage::Play).on_exit(|| {});")]
    #[expect(
        clippy::return_self_not_must_use,
        reason = "each phase declaration takes effect even when it ends a chain"
    )]
    pub fn on_exit<M>(self, rules: impl Scheduling<M> + Rules<M>) -> Self {
        let rules = self.definition.authored_rules(rules);
        self.definition.phases[self.index].exit.extend(rules);
        self
    }

    #[doc = scene_example!("Append rules in the phase block's written position.", "fn advance(_: Tick) {}", "scene.phase(Stage::Play).rules(advance);")]
    #[expect(
        clippy::return_self_not_must_use,
        reason = "each phase declaration takes effect even when it ends a chain"
    )]
    pub fn rules<M>(self, rules: impl Scheduling<M> + Rules<M>) -> Self {
        let list = self.definition.authored_rules(rules);
        self.definition
            .main
            .extend(list.into_iter().map(|rule| (Some(self.index), rule)));
        self
    }

    #[doc = scene_example!("Set this phase's length to a duration or a read-only function.", "scene.phase(Stage::Play).lasts(seconds(4));")]
    #[expect(
        clippy::return_self_not_must_use,
        reason = "each phase declaration takes effect even when it ends a chain"
    )]
    pub fn lasts<M>(self, length: impl PhaseDuration<M>) -> Self {
        self.definition.phases[self.index].duration = Some(length.duration());
        self
    }

    #[doc = scene_example!("Request another phase when this phase reaches its deadline.", "scene.phase(Stage::Play).lasts(seconds(4)).then(Stage::Overtime);")]
    #[expect(
        clippy::return_self_not_must_use,
        reason = "the expiry is registered even when it ends a chain"
    )]
    pub fn then(self, phase: P) -> Self {
        let next = phase_index(self.definition, phase);
        self.definition.phases[self.index].expiry = Some(Expiry::Phase(next));
        self
    }

    #[doc = scene_example!("Run a rule once after the deadline tick's other rules.", "fn finish(_: Tick) {}", "scene.phase(Stage::Play).lasts(seconds(4)).then_run(finish);")]
    pub fn then_run<M>(self, rule: impl Scheduling<M> + Rules<M>) {
        let list = self.definition.authored_rules(rule);
        self.definition.phases[self.index].expiry = Some(Expiry::Run(list));
    }
}

#[doc = example!("A duration expression or read-only function used by lasts.", "use thrum::__derive::{Duration, PhaseDuration};", "assert!(matches!(seconds(2).duration(), Duration::Fixed(_)));")]
#[doc(hidden)]
pub trait PhaseDuration<M> {
    #[doc = example!("Prepare the duration for phase entry.", "use thrum::__derive::{Duration, PhaseDuration};", "assert!(matches!(seconds(2).duration(), Duration::Fixed(_)));")]
    fn duration(self) -> Duration;
}

impl PhaseDuration<()> for Seconds {
    fn duration(self) -> Duration {
        Duration::Fixed(self)
    }
}

impl<M, F: RuleShape<M, Seconds> + ReadFunction<M, Seconds>> PhaseDuration<crate::rule::Function<M>>
    for F
{
    fn duration(self) -> Duration {
        Duration::Read(self.compile())
    }
}

#[doc = example!("One scene description function or a tuple of functions in written order.", "use thrum::__derive::SceneDescription;", "let mut scene = Scene::<()>::default();", "(|scene: &mut Scene| scene.rules(|| {})).describe(&mut scene);")]
#[doc(hidden)]
pub trait SceneDescription<S: SceneType, M> {
    #[doc = example!("Write the entries of this scene.", "use thrum::__derive::SceneDescription;", "let mut scene = Scene::<()>::default();", "(|scene: &mut Scene| scene.rules(|| {})).describe(&mut scene);")]
    fn describe(self, scene: &mut Scene<S>);
}

impl<S: SceneType, F: FnOnce(&mut Scene<S>)> SceneDescription<S, ()> for F {
    fn describe(self, scene: &mut Scene<S>) {
        self(scene);
    }
}

macro_rules! descriptions {
    ($(($($ty:ident $marker:ident $index:tt),+)),+ $(,)?) => {$(
        impl<S: SceneType, $($ty: SceneDescription<S, $marker>, $marker),+> SceneDescription<S, crate::rule::Group<($($marker,)+)>> for ($($ty,)+) {
            fn describe(self, scene: &mut Scene<S>) { $(self.$index.describe(scene);)+ }
        }
    )+};
}

descriptions!((A MA 0, B MB 1), (A MA 0, B MB 1, C MC 2), (A MA 0, B MB 1, C MC 2, D MD 3));
