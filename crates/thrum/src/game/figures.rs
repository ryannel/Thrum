//! The figures of a 3D scene: what each did at each tick, and its body on this screen.
//!
//! A [`Figure`](crate::Figure) is world state, and its body belongs to the screen that draws it. At
//! each commit [`TestGame::sample_figures`] notes where every figure went and what is under it. At
//! each picture the host walks each body through the ticks up to the picture's own, so a body
//! depends on the ticks and not on how many pictures were drawn, and poses it between the last
//! two. A body that goes undrawn for more ticks than the host keeps, 16, starts again where it is.
//! The rows of the picture and a test's readings then share that one pose.
//!
//! The host is code that a game without figures does not carry: the generated asset catalog names
//! [`host::install`] when it has a model with gaits, and everything else goes through the `Host` trait.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

use super::{TestGame, TestScreen, assets::Assets};
use crate::{
    ClothLook, Component, Entity, Error, FigureLook, Model,
    frame::model::{Name, Solid},
};

#[cfg(feature = "play")]
mod acting;
#[cfg(feature = "play")]
pub(super) mod cloths;
#[cfg(feature = "play")]
mod falling;
#[cfg(feature = "play")]
mod hands;
#[cfg(feature = "play")]
pub(super) mod host;
#[cfg(all(feature = "play", feature = "dev"))]
mod lately;
#[cfg(feature = "play")]
mod stage;
#[cfg(feature = "play")]
mod tread;

/// The figures of one screen.
#[derive(Default)]
pub(crate) struct Figures {
    #[cfg(feature = "play")]
    host: Option<Box<dyn host::Host>>,
    models: Models,
    /// The tick last noted.
    sampled: Option<u64>,
    /// The models already said to have no gaits.
    told: BTreeSet<u128>,
}

/// What the asset catalog says of its models as figures.
#[derive(Default)]
struct Models {
    /// Each model by its identity: its name, or why it cannot walk.
    known: BTreeMap<u128, Result<String, String>>,
    /// The cloths of those that have some.
    cloths: BTreeMap<u128, Vec<String>>,
    /// The clips of those that walk, by their names and identities.
    clips: BTreeMap<u128, Vec<(String, u128)>>,
    /// The identities of those clips, and of the stances and the places on the body.
    own: BTreeMap<u128, BTreeSet<u128>>,
    store: Option<PathBuf>,
}

impl Models {
    fn new(assets: &Assets) -> Self {
        let known = assets.models.iter().map(|model| {
            let walks = match &model.no_figure {
                None => Ok(model.name.clone()),
                Some(why) => Err(why.clone()),
            };
            (model.id, walks)
        });
        let cloths = assets
            .models
            .iter()
            .filter(|model| !model.cloths.is_empty());
        let walks = assets.models.iter().filter(|own| own.no_figure.is_none());
        let clips = walks.map(|model| {
            let clips = model.clips.iter();
            let clips = clips.map(|clip| (clip.name.clone(), clip.id));
            (model.id, clips.collect())
        });
        let walks = assets.models.iter().filter(|own| own.no_figure.is_none());
        let own = walks.map(|model| {
            let all = model.clips.iter().chain(&model.parts);
            (model.id, all.map(|own| own.id).collect())
        });
        Self {
            known: known.collect(),
            clips: clips.collect(),
            own: own.collect(),
            cloths: cloths
                .map(|model| (model.id, model.cloths.clone()))
                .collect(),
            store: assets.store.clone(),
        }
    }
}

impl Figures {
    /// Take the models of a game's catalog.
    pub(super) fn know(&mut self, assets: &Assets) {
        self.models = Models::new(assets);
    }

    #[cfg(feature = "multiplayer")]
    #[cfg_attr(
        not(feature = "play"),
        expect(
            unused_variables,
            clippy::unused_self,
            reason = "only a drawn game has bodies"
        )
    )]
    pub(crate) fn renumber(
        &mut self,
        renumbered: &crate::game::multiplayer::prediction::births::Renumbered,
    ) {
        #[cfg(feature = "play")]
        if let Some(host) = &mut self.host {
            host.renumber(renumbered);
        }
    }

    /// Ticks were played again, and `rows` says where each entity's values are now.
    #[cfg(all(feature = "multiplayer", feature = "play"))]
    pub(crate) fn find(&mut self, rows: &dyn Fn(Entity) -> Option<thrum_core::Handle>) {
        if let Some(host) = &mut self.host {
            host.find(rows);
        }
    }

    /// Take a model's gaits, cloths and clips from the renderer, which holds them already.
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(super) fn take_gaits(
        &mut self,
        model: u128,
        gaits: std::sync::Arc<thrum_animation::Locomotion>,
        garments: Vec<std::sync::Arc<thrum_animation::cloth::Garment>>,
        clips: &[std::sync::Arc<thrum_asset::animation::Clip>],
    ) {
        if self.host.is_none() {
            self.host = host::make();
        }
        if let Some(host) = &mut self.host {
            let names = self.models.clips.get(&model).map_or(&[][..], Vec::as_slice);
            let able = acting::Able::new(model, &gaits, names, clips);
            let cooked = host::Cooked {
                gaits,
                garments,
                able: std::sync::Arc::new(able),
            };
            host.gaits(model, cooked);
        }
    }

    /// How the last picture has a figure's body.
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(super) fn drawn(&self, entity: Entity) -> Option<host::Drawn<'_>> {
        self.host.as_ref()?.drawn(entity)
    }

    /// Whether a figure's gaits have yet to load. Until then it is not drawn, as its model was not
    /// before it loaded: at rest it would face the way its file does.
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(super) fn waits(&self, entity: Entity) -> bool {
        let model = self.host.as_ref().and_then(|host| host.waits(entity));
        model.is_some_and(|model| self.models.known.get(&model).is_some_and(Result::is_ok))
    }

    /// How the last picture had a figure.
    #[cfg(feature = "dev")]
    pub(super) fn look(&self, entity: Entity) -> Option<FigureLook> {
        #[cfg(feature = "play")]
        return self.host.as_ref()?.look(entity);
        #[cfg(not(feature = "play"))]
        {
            let _ = (self, entity);
            None
        }
    }

    /// The worst steps of the last seconds, of one figure or of all.
    #[cfg(all(feature = "dev", feature = "play"))]
    pub(super) fn worst(&self, who: Option<Entity>, most: usize) -> Vec<lately::Step> {
        let host = self.host.as_ref();
        host.map_or_else(Vec::new, |host| host.worst(who, most))
    }

    /// T0626: something that a figure is told to do or to hold with that is another model's, each
    /// once.
    fn stray(&mut self, model: &Model, named: &[(&'static str, Name)]) -> Option<Error> {
        let Solid::Asset(asset) = model.solid else {
            return None;
        };
        let id = asset.name.id;
        let own = self.models.own.get(&id)?;
        let mut strays = named.iter().filter(|(_, name)| !own.contains(&{ name.id }));
        let &(kind, name) = strays.next()?;
        self.told.insert(id ^ name.id).then(|| {
            Error::refused(
                "T0626",
                format!("a Figure with model {:?}", asset.name),
                format!("the {kind} {name:?} is of another model"),
                "Use the constants in its own model's module of the generated asset catalog. Until then the figure does without.",
            )
        })
    }

    /// T0626: a `Ragdoll` with nobody to fall, each model once.
    fn nobody(&mut self, limbs: Name) -> Option<Error> {
        self.told.insert(limbs.id).then(|| {
            Error::refused(
                "T0626",
                format!("a Ragdoll of model {limbs:?}"),
                "its entity has no Figure, so its limbs fall and nothing is drawn of them",
                "Put a Figure beside the Ragdoll and the Model it is of.",
            )
        })
    }

    /// T0624: a figure whose model cannot walk, each model once.
    fn fault(&mut self, model: &Model) -> Option<Error> {
        let (id, object, why) = match model.solid {
            Solid::Asset(asset) => {
                let id = asset.name.id;
                let why = self.models.known.get(&id)?.as_ref().err()?.clone();
                (id, format!("model {:?}", asset.name), why)
            }
            _ => (
                0,
                "a built-in shape".to_owned(),
                "it has no legs".to_owned(),
            ),
        };
        self.told.insert(id).then(|| {
            Error::refused(
                "T0624",
                object,
                format!("a Figure cannot walk it: {why}"),
                "Give the entity a rigged glTF with legs, a clip named Idle and one named Walk or Run. Until then it stands still.",
            )
        })
    }
}

/// The bodies of a screen's figures at one tick, to go back to. A tool asks for them, and so do
/// tests. An exported game holds none of this.
#[cfg(any(feature = "dev", debug_assertions))]
#[cfg_attr(not(feature = "play"), derive(Default))]
pub(super) struct Bodies(#[cfg(feature = "play")] Option<Box<dyn host::Host>>);

impl TestGame {
    /// A copy of the figures' bodies.
    #[cfg(any(feature = "dev", debug_assertions))]
    pub(super) fn copy_bodies(&self) -> Bodies {
        #[cfg(feature = "play")]
        return Bodies(self.screen.figures.host.as_ref().map(|host| host.copy()));
        #[cfg(not(feature = "play"))]
        Bodies::default()
    }

    /// Give the figures bodies that were copied at the tick this world stands at, so that each goes
    /// on in the same stride and what it wears in the same folds.
    #[cfg(any(feature = "dev", debug_assertions))]
    pub(super) fn take_bodies(&mut self, bodies: &Bodies) {
        #[cfg(feature = "play")]
        {
            self.screen.figures.host = bodies.0.as_ref().map(|host| host.copy());
        }
        #[cfg(not(feature = "play"))]
        let _ = bodies;
        self.sample_figures();
    }

    /// Go on with the bodies of the game that runs, whose world this build of it has taken over.
    /// Its window calls this at a save.
    ///
    /// ```
    /// let room = || thrum::Game::new("Room").scene(|_: &mut thrum::Scene| {});
    /// let running = room().test().unwrap();
    /// let handoff = running.__take_reload_handoff().unwrap();
    /// let (mut next, ..) = room().__start_for_reload(&handoff).unwrap();
    /// next.__walk_on_from(&running);
    /// ```
    #[doc(hidden)]
    #[cfg(any(feature = "dev", debug_assertions))]
    pub fn __walk_on_from(&mut self, running: &Self) {
        let taken = self.initial_image.is_some() && self.runtime.tick() == running.runtime.tick();
        if taken && self.authority.program.rate() == running.authority.program.rate() {
            self.take_bodies(&running.copy_bodies());
        }
    }

    /// A turn starts here that will be compared with the same one after a save. In a browser new
    /// code comes with a new page, where every body begins anew, so there each begins anew now too.
    #[cfg(feature = "dev")]
    pub(super) fn start_bodies(&mut self) {
        if cfg!(target_arch = "wasm32") {
            self.sample_figures();
        }
    }

    /// Note what every figure did at the tick just committed.
    pub(super) fn sample_figures(&mut self) {
        self.screen.figures.sampled = Some(self.runtime.tick());
        let mut found = self.all_with::<crate::Figure>();
        found.sort_unstable_by_key(|row| row.1);
        let sockets = if found.is_empty() {
            Vec::new()
        } else {
            self.all_with::<crate::Socket>()
        };
        self.tell_figures(&found, &sockets);
        #[cfg(feature = "play")]
        {
            let solids = if found.is_empty() {
                Vec::new()
            } else {
                self.all_with::<crate::Collider3d>()
            };
            let fallen = if found.is_empty() {
                Vec::new()
            } else {
                self.fallen()
            };
            self.walk_figures(&found, &solids, &sockets, &fallen);
        }
    }

    /// Everybody who is down or gets up again, in entity order.
    #[cfg(feature = "play")]
    fn fallen(&self) -> Vec<(Entity, crate::physics3d::Shown)> {
        let world = self.runtime.read();
        let bindings = self.authority.program.bindings();
        let column = bindings.try_read::<crate::Ragdoll>();
        let Some(Ok(column)) = column.map(|permit| world.column(permit)) else {
            return Vec::new();
        };
        let slots = 0..u32::try_from(world.capacity()).unwrap_or(u32::MAX);
        let row = |slot| {
            let shown = column.at_slot(slot)?.0.shown();
            let live = world.live_at_slot(slot)?;
            let down = shown != crate::physics3d::Shown::Up;
            down.then(|| (Entity(live.stable_id().0), shown))
        };
        let mut fallen: Vec<_> = slots.filter_map(row).collect();
        fallen.sort_unstable_by_key(|row| row.0);
        fallen
    }

    /// Every entity with a component as the last commit left it.
    fn all_with<C: Component>(&self) -> Vec<(thrum_core::Handle, Entity, C)> {
        let world = self.runtime.read();
        let bindings = self.authority.program.bindings();
        let column = bindings.try_read::<C>();
        let Some(Ok(column)) = column.map(|permit| world.column(permit)) else {
            return Vec::new();
        };
        let slots = 0..u32::try_from(world.capacity()).unwrap_or(u32::MAX);
        let row = |slot| {
            let value = column.at_slot(slot)?.0;
            let live = world.live_at_slot(slot)?;
            Some((live.handle(), Entity(live.stable_id().0), value))
        };
        slots.filter_map(row).collect()
    }

    fn tell_figures(
        &mut self,
        found: &[(thrum_core::Handle, Entity, crate::Figure)],
        sockets: &[(thrum_core::Handle, Entity, crate::Socket)],
    ) {
        let mut faults = Vec::new();
        for (handle, _, figure) in found {
            let Some(model) = self.committed().read::<Model>(*handle) else {
                continue;
            };
            faults.extend(self.screen.figures.fault(&model));
            let named = figure.does().named();
            if !named.is_empty() {
                faults.extend(self.screen.figures.stray(&model, &named));
            }
        }
        for (handle, entity, ragdoll) in self.all_with::<crate::Ragdoll>() {
            let limbs = ragdoll.name();
            if found.binary_search_by_key(&entity, |row| row.1).is_err() {
                faults.extend(self.screen.figures.nobody(limbs));
            } else if let Some(model) = self.committed().read::<Model>(handle) {
                let named = [("LIMBS of a Ragdoll", limbs)];
                faults.extend(self.screen.figures.stray(&model, &named));
            }
        }
        for (_, entity, socket) in sockets {
            let standing = self.committed();
            let figure = standing.parent(*entity);
            let handle = figure.and_then(|figure| standing.handle(figure));
            if let Some(model) = handle.and_then(|handle| standing.read::<Model>(handle)) {
                let named = [("socket", socket.name)];
                faults.extend(self.screen.figures.stray(&model, &named));
            }
        }
        for fault in faults {
            let line = fault.to_string();
            if self.hosted {
                crate::notice::say(&line);
            }
            self.screen.diagnostics.push(line);
        }
    }
}

impl TestScreen<'_> {
    /// Read how a [`Figure`](crate::Figure) stood in the last picture: its clip, its speed and each
    /// foot. `None` before a picture, or for an entity whose model does not walk.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn never_skates(game: &mut thrum::TestGame, hero: Entity) -> Result {
    ///     for _ in 0..120 {
    ///         game.step()?;
    ///         game.screen().picture(true)?;
    ///         let look = game.screen().figure(hero).expect("the hero walks");
    ///         assert!(look.planted().all(|foot| foot.slide < 0.01), "{look:?}");
    ///     }
    ///     Ok(())
    /// }
    /// ```
    pub fn figure(&self, entity: Entity) -> Option<FigureLook> {
        #[cfg(feature = "play")]
        return self.0.screen.figures.host.as_ref()?.look(entity);
        #[cfg(not(feature = "play"))]
        {
            let _ = (self, entity);
            None
        }
    }

    /// Read how a cloth of an entity's [`Model`] hung in the last picture. `None`
    /// before a picture, and for one that follows the bones: far from the camera, or while a clip
    /// has the whole body.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const CLOAK: thrum::ClothPart = thrum::ClothPart::new("person", "Cloak");
    /// fn stays_out_of_the_legs(game: &mut thrum::TestGame, hero: Entity) -> Result {
    ///     for _ in 0..240 {
    ///         game.step()?;
    ///         game.screen().picture(true)?;
    ///         let cloak = game.screen().cloth(hero, CLOAK).expect("the hero wears it");
    ///         assert!(cloak.inside < 0.01, "{cloak:?}");
    ///     }
    ///     Ok(())
    /// }
    /// ```
    pub fn cloth(&mut self, entity: Entity, part: crate::ClothPart) -> Option<ClothLook> {
        #[cfg(feature = "play")]
        return self.0.screen.figures.host.as_mut()?.cloth(entity, part);
        #[cfg(not(feature = "play"))]
        {
            let _ = (self, entity, part);
            None
        }
    }
}
