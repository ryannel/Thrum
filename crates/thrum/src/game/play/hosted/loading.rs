//! What a running game's pictures need of the cooked store: which models each scene shows, which
//! of them are held, and what the player and the tools are told while some are on their way.
//!
//! A scene begins with the models that stand in it and those it names. Until they are here a game
//! played alone waits, behind a cover with its name and how far the loading is. Then the models of
//! the scenes that may come next are fetched, and those that no scene near needs are given back.

use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use thrum_asset_gpu::{CookedStats, ModelInstances};

use super::Instant;
use crate::{
    Car, TestGame,
    data::Stored,
    frame::model::{Model, Solid},
    game::assets::{self, CatalogModel},
};

/// A cover this old says what it waits for. A shorter wait is one plain moment.
#[cfg(feature = "ui")]
const SAYS_SO: Duration = Duration::from_millis(250);

/// A game waits this long for its models, and then goes on without them and says so.
const PATIENCE: Duration = Duration::from_secs(20);

/// The models of a game, by their index in the catalog.
type Set = BTreeSet<usize>;

/// Which models each scene shows, as far as is known.
struct Plan {
    models: Vec<(u128, String)>,
    /// What each scene named, and has shown since the game started.
    shows: Vec<Set>,
    /// The scenes that may follow each.
    leads: Vec<BTreeSet<usize>>,
    /// The models of prefabs that no scene names, which any scene may spawn at any time.
    anywhere: Set,
}

impl Plan {
    fn new(game: &TestGame, models: &[CatalogModel]) -> Self {
        let index = |id: u128| models.iter().position(|model| model.id == id);
        let shows: Vec<Set> = game
            .views
            .iter()
            .map(|view| {
                view.models
                    .iter()
                    .filter_map(|m| index(m.name.id))
                    .collect()
            })
            .collect();
        let last = game.views.len().saturating_sub(1);
        let leads = game.views.iter().enumerate().map(|(scene, view)| {
            // The scene described next often follows, and costs little when it does not.
            let next = (scene < last).then_some(scene + 1);
            view.leads.iter().copied().chain(next).collect()
        });
        let mut anywhere = Set::new();
        for prefab in game.authority.program.prefabs.entries() {
            prefab.visit(&mut |prefab| {
                let model = prefab
                    .field(crate::__derive::Column::of::<Model>())
                    .and_then(|field| field.read().downcast_ref::<Model>().copied());
                for model in model.into_iter().chain(assets::wheel_of(prefab)) {
                    if let Solid::Asset(asset) = model.solid {
                        anywhere.extend(index(asset.name.id));
                    }
                }
            });
        }
        anywhere.retain(|model| !shows.iter().any(|named| named.contains(model)));
        Self {
            models: models
                .iter()
                .map(|model| (model.id, model.name.clone()))
                .collect(),
            leads: leads.collect(),
            shows,
            anywhere,
        }
    }

    /// What stands in the world now: entities and pieces of the level.
    fn standing(&self, game: &TestGame) -> Set {
        let mut standing = Set::new();
        let mut add = |model: &Model| {
            if let Solid::Asset(asset) = model.solid {
                let id = asset.name.id;
                standing.extend(self.models.iter().position(|(known, _)| *known == id));
            }
        };
        if let Some(page) = game.runtime.latest() {
            page.visit(|handle, _| {
                if let Some(model) = page.component::<Stored<Model>>(handle) {
                    add(&model.0);
                }
                let car = page.component::<Stored<Car>>(handle);
                if let Some(wheel) = car.and_then(|car| car.0.wheel_model()) {
                    add(&wheel);
                }
            });
        }
        for (_, drawn) in game.authority.state.level3d.drawn() {
            if let crate::level3d::Drawn::Model(model, _) = drawn {
                add(model);
            }
        }
        for (_, wood) in game.authority.state.level3d.woods() {
            add(wood.model());
        }
        standing
    }

    /// The models `scene` needs.
    fn needs(&self, scene: usize) -> Set {
        self.shows[scene].union(&self.anywhere).copied().collect()
    }

    /// The models `scene` needs and those of the scenes that may follow it.
    fn needs_with_next(&self, scene: usize) -> Set {
        let mut set = self.needs(scene);
        for next in &self.leads[scene] {
            set.extend(&self.shows[*next]);
        }
        set
    }
}

/// What the renderer and the store say of the models now.
#[derive(Default)]
struct Seen {
    /// The models that the frames submitted now hold, or `None` before the first publication.
    held: Option<Arc<[usize]>>,
    /// Why what was asked for will not come.
    trouble: Option<String>,
}

/// The loading of one running game.
pub(in crate::game::play) struct Loading {
    list: Option<ModelInstances>,
    stats: Arc<Mutex<CookedStats>>,
    plan: Plan,
    /// The scene and the entry into it that `needed` is for.
    entry: (usize, u64),
    needed: Set,
    /// What the store was asked to hold.
    asked: Set,
    held: Option<Arc<[usize]>>,
    /// When something needed was first found missing.
    since: Option<Instant>,
    /// The scene has not been shown yet: the game waits behind a cover.
    opening: bool,
    /// The failures the store had told of when this wait began.
    failures: u64,
    told: Set,
    /// The models whose solid shapes are still to be made ready.
    solids: Vec<u128>,
}

impl Loading {
    /// Follow a game whose pictures `assets` loads for. `opening` says that its scene is yet to be
    /// shown, unlike one whose code was replaced as it ran.
    pub(in crate::game::play) fn new(
        game: &TestGame,
        models: &[CatalogModel],
        list: Option<ModelInstances>,
        stats: Arc<Mutex<CookedStats>>,
        opening: bool,
    ) -> Self {
        let state = &game.authority.state;
        let mut loading = Self {
            plan: Plan::new(game, if list.is_some() { models } else { &[] }),
            list,
            stats,
            entry: (state.scene, state.scene_entry),
            needed: Set::new(),
            asked: Set::new(),
            held: None,
            since: None,
            opening,
            failures: 0,
            told: Set::new(),
            solids: Vec::new(),
        };
        loading.enter(game);
        loading
    }

    fn enter(&mut self, game: &TestGame) {
        let state = &game.authority.state;
        let from = self.entry.0;
        self.entry = (state.scene, state.scene_entry);
        if from != state.scene {
            // The way a game went once, it may go again.
            self.plan.leads[from].insert(state.scene);
        }
        let standing = self.plan.standing(game);
        self.plan.shows[state.scene].extend(standing);
        self.need();
    }

    /// Wait for what the scene needs, unless it is all here.
    fn need(&mut self) {
        self.needed = self.plan.needs(self.entry.0);
        if self.here() {
            self.settled();
            return;
        }
        // A scene that is yet to begin has the store to itself. One that runs keeps the next ones'.
        self.ask(if self.opening {
            self.needed.clone()
        } else {
            self.plan.needs_with_next(self.entry.0)
        });
        let failures = self.stats().failures;
        self.failures = failures;
        self.since = Some(Instant::now());
    }

    /// The scene can be shown. What the next ones need comes behind it.
    fn settled(&mut self) {
        self.since = None;
        self.opening = false;
        self.ask(self.plan.needs_with_next(self.entry.0));
    }

    fn ask(&mut self, models: Set) {
        if let Some(list) = &self.list {
            list.keep(models.iter().copied());
        }
        let new = models.difference(&self.asked);
        self.solids
            .extend(new.map(|model| self.plan.models[*model].0));
        self.asked = models;
    }

    fn stats(&self) -> impl std::ops::Deref<Target = CookedStats> + '_ {
        self.stats.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn seen(&self) -> Seen {
        let stats = self.stats();
        let stuck = self.list.as_ref().is_some_and(ModelInstances::stuck);
        Seen {
            held: match &self.list {
                Some(list) => list.resident(),
                None => stats.drawn.map(|_| Arc::default()),
            },
            trouble: (stuck || stats.failures > self.failures)
                .then(|| stats.errors.last().cloned().unwrap_or_default()),
        }
    }

    fn holds(&self, model: usize) -> bool {
        self.held.as_ref().is_some_and(|held| held.contains(&model))
    }

    fn here(&self) -> bool {
        self.held.is_some() && self.needed.iter().all(|model| self.holds(*model))
    }

    /// Follow the game into the scene it is in, and see what has arrived.
    pub(super) fn follow(&mut self, game: &TestGame) {
        self.see(game, self.seen());
        crate::scenery::make_ready(&mut self.solids);
    }

    fn see(&mut self, game: &TestGame, seen: Seen) {
        self.held = seen.held;
        let state = &game.authority.state;
        if self.entry != (state.scene, state.scene_entry) {
            self.opening = true;
            self.enter(game);
            return;
        }
        let Some(since) = self.since else { return };
        if self.here() {
            self.settled();
        } else if seen.trouble.is_some() || since.elapsed() > PATIENCE {
            let why = seen
                .trouble
                .unwrap_or_else(|| format!("nothing came for {} s", PATIENCE.as_secs()));
            crate::notice::say(&format!(
                "thrum: the game goes on without {}: {why}",
                self.missing().join(", ")
            ));
            // What does arrive later is shown then.
            self.since = None;
            self.opening = false;
        }
    }

    /// Hold a model that a picture was the first to show.
    pub(super) fn shown(&mut self, models: &Set) {
        if models.is_subset(&self.needed) {
            return;
        }
        for model in models - &self.needed {
            if !self.holds(model) && self.told.insert(model) {
                let name = &self.plan.models[model].1;
                crate::notice::say(&format!(
                    "thrum: assets/{name} was first shown while its scene ran, so it is missing \
                     until it has loaded. Name it where the scene is described, with \
                     scene.models([..]), and the scene has it from its start."
                ));
            }
            self.plan.shows[self.entry.0].insert(model);
        }
        self.need();
    }

    /// Whether a picture taken now would lack something that it should show.
    #[cfg(any(test, feature = "dev", target_os = "macos"))]
    pub(super) fn waits(&self) -> bool {
        self.since.is_some()
    }

    /// Whether the scene has yet to begin.
    pub(super) fn opens(&self) -> bool {
        self.opening && self.since.is_some()
    }

    /// The files a picture taken now lacks, or what stands for them all.
    pub(super) fn missing(&self) -> Vec<String> {
        let missing: Vec<_> = self
            .needed
            .iter()
            .filter(|model| !self.holds(**model))
            .map(|model| format!("assets/{}", self.plan.models[*model].1))
            .collect();
        if missing.is_empty() {
            return vec!["the game's assets".into()];
        }
        missing
    }

    /// What covers a scene that has yet to begin: the game's name and a bar, once the wait is long
    /// enough to be read.
    #[cfg(feature = "ui")]
    pub(super) fn cover(&self, name: &str) -> Option<crate::frame::ui::Group> {
        use crate::frame::ui::{Bar, Element, Group, Place, Rank};
        let since = self.since.filter(|_| self.opening)?;
        let elements = if since.elapsed() < SAYS_SO {
            Vec::new()
        } else {
            vec![
                Element::Text(name.into(), Rank::Poster, None),
                Element::Bar(Bar::new(self.stats().arriving.unwrap_or(0.0))),
            ]
        };
        let mut cover = Group::new(Place::Cover);
        cover.elements = elements;
        Some(cover)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{__derive::Declaration, prelude::*};

    const CART: ModelAsset = ModelAsset::new("cart", [0.0; 3], [1.0; 3]);
    const TREE: ModelAsset = ModelAsset::new("tree", [0.0; 3], [1.0; 3]);
    const SHOT: ModelAsset = ModelAsset::new("shot", [0.0; 3], [1.0; 3]);
    const BOSS: ModelAsset = ModelAsset::new("boss", [0.0; 3], [1.0; 3]);
    static BULLET: Declaration = Declaration::new("bullet", "", "BULLET", <()>::SCHEMA_ID);
    static BOULDER: Declaration = Declaration::new("boulder", "", "BOULDER", <()>::SCHEMA_ID);

    #[derive(Scene, Default)]
    struct Yard;
    #[derive(Scene)]
    struct Wood;
    #[derive(Scene)]
    struct Cave;

    /// A yard with a cart in it, then a wood that names its tree, and a cave last.
    fn game() -> Result<TestGame> {
        static DECLARED: std::sync::Once = std::sync::Once::new();
        DECLARED.call_once(|| {
            BULLET.__register();
            BOULDER.__register();
        });
        let place = Transform3d::at(0, 0, 0);
        let [bullet, boulder] = [&BULLET, &BOULDER].map(Prefab::<()>::__declared);
        Game::new("Three places")
            .prefab(bullet, (Model::new(SHOT), place))
            .prefab(boulder, (Model::new(TREE), place))
            .scene(move |scene: &mut Scene<Yard>| {
                scene.camera(Camera3d::default());
                scene.on_enter(move |mut entities: Entities<'_>| {
                    entities.spawn((Model::new(CART), place));
                });
            })
            .scene(|scene: &mut Scene<Wood>| scene.models([TREE]))
            .scene(|scene: &mut Scene<Cave>| scene.models([BOSS]))
            .test()
    }

    fn loading(game: &TestGame) -> Loading {
        let models: Vec<_> = ["cart", "tree", "shot", "boss"]
            .map(|name| CatalogModel::new(name.into(), [0.0; 3], [1.0; 3], Vec::new()))
            .into();
        let list = ModelInstances::new(Vec::new());
        Loading::new(game, &models, Some(list), Arc::default(), true)
    }

    fn held(models: &[usize]) -> Seen {
        Seen {
            held: Some(models.into()),
            trouble: None,
        }
    }

    #[test]
    fn a_scene_waits_for_its_own_models_and_has_the_next_ones_fetched() -> Result {
        let mut game = game()?;
        let mut loading = loading(&game);
        // The cart stands in the yard, and any scene may spawn the bullet. The wood names the
        // boulder's model, so that one is its own.
        assert_eq!(loading.asked, Set::from([0, 2]));
        assert!(loading.opens() && loading.waits());
        loading.see(&game, held(&[2]));
        assert!(loading.opens());
        assert_eq!(loading.missing(), ["assets/cart"]);
        loading.see(&game, held(&[0, 2]));
        assert!(!loading.opens() && !loading.waits());
        assert_eq!(loading.asked, Set::from([0, 1, 2]), "the wood is next");

        // The wood's models are here already, and the yard's are given back.
        game.go_to(Wood)?;
        game.step()?;
        loading.see(&game, held(&[0, 1, 2]));
        assert!(!loading.waits());
        assert_eq!(loading.asked, Set::from([1, 2, 3]));

        // Nobody knew that the cave leads to the yard, until the game went there once.
        game.go_to(Cave)?;
        game.step()?;
        loading.see(&game, held(&[1, 2, 3]));
        assert_eq!(loading.asked, Set::from([2, 3]));
        game.go_to(Yard)?;
        game.step()?;
        loading.see(&game, held(&[2, 3]));
        assert!(loading.opens(), "the cart was given back");
        loading.see(&game, held(&[0, 2]));
        game.go_to(Cave)?;
        game.step()?;
        loading.see(&game, held(&[0, 2, 3]));
        assert_eq!(loading.asked, Set::from([0, 2, 3]));
        Ok(())
    }

    #[test]
    fn a_model_that_nobody_named_loads_behind_the_running_scene() -> Result {
        let game = game()?;
        let mut loading = loading(&game);
        loading.see(&game, held(&[0, 2]));
        loading.shown(&Set::from([0]));
        assert!(!loading.waits());
        loading.shown(&Set::from([0, 3]));
        assert!(loading.waits() && !loading.opens(), "the game runs on");
        assert_eq!(loading.asked, Set::from([0, 1, 2, 3]), "the wood stays");
        loading.see(&game, held(&[0, 2, 3]));
        assert!(!loading.waits());
        Ok(())
    }

    #[test]
    fn a_game_goes_on_without_what_will_not_come() -> Result {
        let game = game()?;
        let mut loading = loading(&game);
        #[cfg(feature = "ui")]
        assert!(loading.cover("Three places").is_some());
        let trouble = Some("assets/cart is damaged".into());
        loading.see(
            &game,
            Seen {
                held: None,
                trouble,
            },
        );
        assert!(!loading.opens() && !loading.waits());
        #[cfg(feature = "ui")]
        assert_eq!(loading.cover("Three places"), None);
        Ok(())
    }
}
