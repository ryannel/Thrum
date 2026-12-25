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
use crate::{ClothLook, Component, Entity, Error, FigureLook, Model, frame::model::Solid};

#[cfg(feature = "play")]
pub(super) mod cloths;
#[cfg(feature = "play")]
pub(super) mod host;
#[cfg(feature = "play")]
mod stage;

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
        Self {
            known: known.collect(),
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

    /// Take a model's gaits and cloths from the renderer, which holds them already.
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(super) fn take_gaits(
        &mut self,
        model: u128,
        gaits: std::sync::Arc<thrum_animation::Locomotion>,
        garments: Vec<std::sync::Arc<thrum_animation::cloth::Garment>>,
    ) {
        if self.host.is_none() {
            self.host = host::make();
        }
        if let Some(host) = &mut self.host {
            host.gaits(model, host::Cooked { gaits, garments });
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
        self.tell_figures(&found);
        #[cfg(feature = "play")]
        {
            let solids = if found.is_empty() {
                Vec::new()
            } else {
                self.all_with::<crate::Collider3d>()
            };
            self.walk_figures(&found, &solids);
        }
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

    fn tell_figures(&mut self, found: &[(thrum_core::Handle, Entity, crate::Figure)]) {
        for &(handle, ..) in found {
            let model = self.committed().read::<Model>(handle);
            let Some(fault) = model.and_then(|model| self.screen.figures.fault(&model)) else {
                continue;
            };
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
