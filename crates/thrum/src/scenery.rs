//! What the rules know of the game's model files: how solid each is, and what stands in each level.
//!
//! The asset catalog holds this in `src/art.world`, whose bytes the program carries. A development
//! run reads the file instead, so that a save in a modelling program reaches the running game with
//! no Rust to compile.
//!
//! One table serves the program. A model is asked for by its identity from places that hold no
//! game, such as [`Model::collider`](crate::Model::collider) and a component that is read from an
//! image, so the table is not a part of any world. Two worlds with the same rules and the same table
//! run alike: a match compares the table's `print` when a player joins.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, OnceLock, PoisonError, RwLock},
};

use thrum_scenery::{Level, Scenery, Solids};
use thrum_sim3d::{ConvexHull, Hulls, MeshShape, MeshSource, Vector3};

use crate::{Error, ModelAsset, Result, Vec3, data::schema_id, space3d::point, vec3};

/// Where the asset catalog writes it, from a game's folder.
pub(crate) const FILE: &str = "src/art.world";

/// How solid one model is.
pub(crate) struct Solid {
    pub(crate) from: Solids,
    surface: OnceLock<Option<Arc<MeshShape>>>,
    hulls: OnceLock<Vec<&'static ConvexHull>>,
}

impl Solid {
    fn new(from: Solids) -> Self {
        Self {
            from,
            surface: OnceLock::new(),
            hulls: OnceLock::new(),
        }
    }

    /// Whether its one hull is the box around the model.
    pub(crate) fn is_box(&self, asset: ModelAsset) -> bool {
        let [hull] = &self.from.hulls[..] else {
            return false;
        };
        let near = |at: crate::Num, end: crate::Num| (at - end).abs() < crate::num(0.001);
        hull.corners.len() == 8
            && hull.corners.iter().all(|&corner| {
                let (at, low, high) = (place(corner), asset.low, asset.high);
                [
                    (at.x, low.x, high.x),
                    (at.y, low.y, high.y),
                    (at.z, low.z, high.z),
                ]
                .iter()
                .all(|&(at, low, high)| near(at, low) || near(at, high))
            })
    }

    #[cfg(feature = "play")]
    fn is_ready(&self) -> bool {
        self.surface.get().is_some() && self.hulls.get().is_some()
    }

    /// The hulls of a copy that moves. None for a model of which nothing is solid.
    pub(crate) fn hulls(&self) -> &[&'static ConvexHull] {
        let build = || {
            let hulls = self.from.hulls.iter();
            hulls.filter_map(crate::space3d::HullPart::of).collect()
        };
        self.hulls.get_or_init(build)
    }

    /// The surface that a copy standing still takes, or none for a model of which nothing is solid.
    pub(crate) fn surface(&self) -> Option<&Arc<MeshShape>> {
        let build = || {
            let surface = self.from.surface.as_ref()?;
            let corners = surface.corners.iter().map(|&corner| point(place(corner)));
            let source = MeshSource::new(corners.collect(), surface.triangles.clone());
            match source {
                Ok(source) => Some(Arc::new(MeshShape::new(source))),
                Err(error) => {
                    log::warn!("the solid shape of {}: {error}", self.from.model);
                    None
                }
            }
        };
        self.surface.get_or_init(build).as_ref()
    }
}

/// Work out the shapes of these models before a scene stands on them: what was read of a file is
/// corners and faces, and what a step searches is a tree over them. Where there are threads one does it
/// all. A page has none for this and takes one model with each picture, so it keeps `left` for the next.
#[cfg(feature = "play")]
pub(crate) fn make_ready(left: &mut Vec<u128>) {
    #[cfg(target_arch = "wasm32")]
    let now = left.pop().into_iter();
    #[cfg(not(target_arch = "wasm32"))]
    let now = left.drain(..);
    let solids: Vec<&'static Solid> = {
        let ids: Vec<_> = now.collect();
        table(|table| {
            let known = ids.iter().filter_map(|id| table.solids.get(id).copied());
            known.filter(|solid| !solid.is_ready()).collect()
        })
    };
    if solids.is_empty() {
        return;
    }
    let make = move || {
        for solid in solids {
            solid.surface();
            solid.hulls();
        }
    };
    #[cfg(target_arch = "wasm32")]
    make();
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(error) = std::thread::Builder::new()
        .name("thrum solids".to_owned())
        .spawn(make)
    {
        log::warn!("the solid shapes are made as they are needed: {error}");
    }
}

pub(crate) fn place([x, y, z]: [f32; 3]) -> Vec3 {
    vec3(x, y, z)
}

#[derive(Default)]
struct Table {
    /// How many files the program's libraries had registered when it was last filled.
    read: usize,
    solids: HashMap<u128, &'static Solid>,
    levels: HashMap<u128, Arc<Level>>,
    /// One number for the file that was read last.
    print: Option<u64>,
}

static TABLE: LazyLock<RwLock<Table>> = LazyLock::new(RwLock::default);
static CARRIED: RwLock<Vec<&'static [u8]>> = RwLock::new(Vec::new());

/// Carry the bytes of `src/art.world` in the program. The generated asset catalog says this.
///
/// ```standalone_crate
/// thrum::__scenery!(&thrum::__derive::NO_SCENERY);
/// ```
#[doc(hidden)]
#[macro_export]
macro_rules! __scenery {
    ($bytes:expr) => {
        const _: () = {
            #[cfg_attr(
                                target_family = "wasm",
                                unsafe(export_name = concat!("thrum scenery of ", module_path!()))
                            )]
            extern "C" fn register() {
                static BYTES: &[u8] = $bytes;
                $crate::__derive::carry_scenery(BYTES);
            }
            $crate::__at_startup!(register);
        };
    };
}

/// A file of no models, for an example.
///
/// ```
/// assert!(!thrum::__derive::NO_SCENERY.is_empty());
/// ```
#[doc(hidden)]
pub static NO_SCENERY: [u8; 16] = *b"THRW\x01\0\0\0\0\0\0\0\0\0\0\0";

/// Take the bytes of a program's scenery before its `main`.
///
/// ```
/// thrum::__derive::carry_scenery(&thrum::__derive::NO_SCENERY);
/// ```
#[doc(hidden)]
pub fn carry_scenery(bytes: &'static [u8]) {
    // A page runs what comes before `main` again each time it calls the program, also while
    // the table is asked.
    let known = |carried: &Vec<&[u8]>| carried.iter().any(|held| std::ptr::eq(*held, bytes));
    if known(&CARRIED.read().unwrap_or_else(PoisonError::into_inner)) {
        return;
    }
    let mut carried = CARRIED.write().unwrap_or_else(PoisonError::into_inner);
    carried.push(bytes);
}

impl Table {
    fn take(&mut self, bytes: &[u8]) -> Result {
        let mut print = thrum_core::profile::Digest::default();
        print.bytes(bytes);
        let Scenery { models, levels } = Scenery::from_bytes(bytes).map_err(|error| {
            Error::refused(
                "T0612",
                FILE,
                error.to_string(),
                "Run thrum check --cook to cook assets/ again, which writes the file.",
            )
        })?;
        for model in models {
            let id = schema_id(&model.model, &[]);
            // What did not change keeps its shape, and with it the tree that searches it.
            if self.solids.get(&id).is_none_or(|held| held.from != model) {
                self.solids
                    .insert(id, Box::leak(Box::new(Solid::new(model))));
            }
        }
        for level in levels {
            let id = schema_id(&level.name, &[]);
            if self.levels.get(&id).is_none_or(|held| **held != level) {
                self.levels.insert(id, Arc::new(level));
            }
        }
        self.print = Some(print.finish());
        Ok(())
    }
}

/// The table with everything in it that the program carries.
fn table<R>(ask: impl FnOnce(&Table) -> R) -> R {
    let carried = CARRIED.read().unwrap_or_else(PoisonError::into_inner);
    let table = TABLE.read().unwrap_or_else(PoisonError::into_inner);
    if table.read == carried.len() {
        return ask(&table);
    }
    drop(table);
    let mut table = TABLE.write().unwrap_or_else(PoisonError::into_inner);
    for bytes in &carried[table.read..] {
        if let Err(error) = table.take(bytes) {
            log::warn!("{error}");
        }
    }
    table.read = carried.len();
    #[cfg(feature = "dev")]
    if let Some(error) = saved().and_then(|bytes| table.take(&bytes).err()) {
        log::warn!("{error}");
    }
    ask(&table)
}

/// Take what `src/art.world` says now, in a development run that goes on through a save.
#[cfg(feature = "dev")]
pub(crate) fn refresh() -> Result {
    table(|_| ());
    let mut table = TABLE.write().unwrap_or_else(PoisonError::into_inner);
    saved().map_or(Ok(()), |bytes| table.take(&bytes))
}

/// The bytes of `src/art.world` in a development run, which may be newer than the program. A page
/// of a browser has them beside the game's content.
#[cfg(feature = "dev")]
fn saved() -> Option<Vec<u8>> {
    #[cfg(target_arch = "wasm32")]
    let bytes = {
        #[cfg(feature = "play")]
        let files = crate::game::dev_string("thrumContent");
        #[cfg(not(feature = "play"))]
        let files = None::<String>;
        let files = files.and_then(|text| {
            serde_json::from_str::<std::collections::BTreeMap<String, String>>(&text).ok()
        });
        files.and_then(|files| unpacked(files.get(FILE)?))
    };
    #[cfg(not(target_arch = "wasm32"))]
    let bytes = std::fs::read(FILE).ok();
    bytes
}

/// What the table holds, to be put back when a game that read a newer file is refused.
#[cfg(feature = "dev")]
pub(crate) struct Held(
    HashMap<u128, &'static Solid>,
    HashMap<u128, Arc<Level>>,
    Option<u64>,
);

#[cfg(feature = "dev")]
impl Held {
    pub(crate) fn now() -> Self {
        table(|table| Self(table.solids.clone(), table.levels.clone(), table.print))
    }

    pub(crate) fn put_back(self) {
        let mut table = TABLE.write().unwrap_or_else(PoisonError::into_inner);
        (table.solids, table.levels, table.print) = (self.0, self.1, self.2);
    }
}

/// The bytes that hexadecimal digits write.
#[cfg(all(feature = "dev", target_arch = "wasm32"))]
fn unpacked(text: &str) -> Option<Vec<u8>> {
    let pairs = text.as_bytes().as_chunks::<2>().0.iter();
    pairs
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

/// How solid a model is, if the catalog says.
pub(crate) fn solid(asset: ModelAsset) -> Option<&'static Solid> {
    let id = asset.name.id;
    table(|table| table.solids.get(&id).copied())
}

/// Every hull that was made of a model, in this run of the program or before a reload.
static HULLS: LazyLock<RwLock<Arc<Hulls>>> = LazyLock::new(RwLock::default);

/// The hull of these corners and faces, or none for one that no body can be made of.
pub(crate) fn keep_hull(corners: &[Vector3], faces: &[Vec<u8>]) -> Option<&'static ConvexHull> {
    let mut hulls = HULLS.write().unwrap_or_else(PoisonError::into_inner);
    Arc::make_mut(&mut hulls).keep(corners, faces).ok()
}

/// The hulls of all the game's models, which a kept world names by their numbers.
pub(crate) fn hulls() -> Arc<Hulls> {
    table(|table| {
        for solid in table.solids.values() {
            solid.hulls();
        }
    });
    made()
}

fn made() -> Arc<Hulls> {
    Arc::clone(&HULLS.read().unwrap_or_else(PoisonError::into_inner))
}

/// A hull of one of the game's models, by its number.
pub(crate) fn hull(id: u64) -> Option<&'static ConvexHull> {
    // Nothing may have asked for the hulls of that model yet.
    made().find(id).or_else(|| hulls().find(id))
}

/// What stands in a level.
pub(crate) fn level(id: u128) -> Option<Arc<Level>> {
    table(|table| table.levels.get(&id).cloned())
}

/// One number for everything in the table, which two copies of a game compare before they play
/// together. None for a game without models.
#[cfg(feature = "multiplayer")]
pub(crate) fn print() -> Option<u64> {
    table(|table| table.print)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_that_runs_its_startup_again_while_the_table_is_asked_carries_a_file_once() {
        static FILE: [u8; 16] = NO_SCENERY;
        carry_scenery(&FILE);
        table(|_| carry_scenery(&FILE));
        let carried = CARRIED.read().unwrap_or_else(PoisonError::into_inner);
        let file: &[u8] = &FILE;
        let same = carried.iter().filter(|held| std::ptr::eq(**held, file));
        assert_eq!(same.count(), 1);
    }
}
