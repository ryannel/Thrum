//! The ground walkers walk on: which of its tiles are made, what is made next, the crates that have
//! come to rest on it, and the ways over it.
//!
//! What the rules of a game must agree on is [`Memory`], which is part of the world. The tiles,
//! the polygons joined across them and the trees follow from it and from the level, so copies of a
//! world share them and a world read back makes them again.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

use thrum_core::{profile::Number, sim::Executor};
use thrum_nav::{
    Ground, MadeTile, NavAgent, NavGate, NavLevel, NavSolid, NavTile, PolyRef, Spot, TileBuilder,
    TileId, Tree,
};
use thrum_sim3d::Vector3;

use crate::{
    Angle, Data, Entity, Layer, Level3d, Num, Vec3,
    data::{DataReader, DataWriter, InvalidData},
    num,
    space::Filter,
    space3d::{from_point, point},
};

/// The layers a walker walks on, every one when none is named.
pub(super) type On = [Option<Layer>; 4];

/// The highest step a walker takes, as a move does unless told otherwise.
pub(super) const STEP: Num = num(0.3);
/// Work a tick spends on ground never made, and on ground that has changed, in the tile price.
const MAKES: u64 = 30_000;
const MENDS: u64 = 120_000;
/// Work spent on entering a scene.
const ENTERS: u64 = 4_000_000;
/// The most of it that one tick spends where a level file brings the place, which may be a whole
/// town: the pictures go on while its ground is laid, the nearest of it first.
const ARRIVES: u64 = 125_000;
/// The least a tile is priced at: its cells.
const LEAST: u64 = 6_084;
/// Ways a tick settles in all its trees.
const SETTLES: u32 = 10_000;
/// How many sets of doors that are walls to somebody have their ground kept.
const WALLED: usize = 16;
/// The most sorts of walker a scene has.
pub(super) const SORTS: usize = 4;
/// How far from the middle of the world ground is made, in tiles.
const FAR: i32 = 1_024;

/// The numbers of the doors that are walls to somebody, in ascending order. Most have none.
pub(super) type Barred = Vec<u16>;

/// Walkers of nearly one size on the same layers, who share their ground.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Sort {
    pub(super) radius: Num,
    pub(super) height: Num,
    pub(super) on: On,
    /// The same size as navigation takes it.
    agent: NavAgent,
    /// Tiles that are made, by z and then x.
    made: Arc<BTreeSet<[i32; 2]>>,
    /// The goals with a tree, each past the same doors, and how many ways each has settled.
    ways: BTreeMap<(Barred, PolyRef), u32>,
}

/// A tile whose ground is no longer what it was made of. It answers as it was until it is mended.
#[derive(Clone, Debug, PartialEq)]
struct Changed {
    sort: u8,
    tile: [i32; 2],
    id: TileId,
    was: Arc<NavTile>,
}

/// A box with a body, which is ground once it has lain still for a second.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Box3d {
    pub(super) entity: Entity,
    /// The tick it was last seen to move in.
    since: u64,
    rests: bool,
    solids: Vec<NavSolid>,
}

/// A door that a walker's way can lead through, whose ground is polygons of its own.
#[derive(Clone, Debug, PartialEq)]
struct Doorway {
    entity: Entity,
    number: u16,
    /// The lowest and highest corner of the ground's box.
    corners: [Vec3; 2],
}

/// What stands on the level without being part of it.
struct Stands {
    solids: Vec<NavSolid>,
    gates: Vec<NavGate>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Memory {
    sorts: Vec<Sort>,
    boxes: Vec<Box3d>,
    /// By entity.
    doors: Vec<Doorway>,
    /// Oldest first.
    changed: Vec<Changed>,
    /// Work saved up for tiles never made, and for changed ones.
    saved: [u64; 2],
    /// Work spent on entering the scene, until the first step has run.
    entered: Option<u64>,
    /// Where each player's character was, to know how fast it goes.
    players: Vec<(Entity, Vec3)>,
}

/// What follows from the memory and the level, for one sort.
#[derive(Clone)]
struct Derived {
    ground: Arc<Ground>,
    /// The same ground as those have it to whom some doors are walls.
    walled: BTreeMap<Barred, Arc<Ground>>,
    trees: BTreeMap<(Barred, PolyRef), Arc<Tree>>,
    /// The tiles ground is made for, and how many of them are not made.
    cover: Option<(Arc<Cover>, usize)>,
}

/// The ground under a scene's walkers: the step's own world state.
/// ```
/// fn kept(ground: &thrum::walkers3d::WalkersGround3d) -> bool {
///     *ground == thrum::walkers3d::WalkersGround3d::default()
/// }
/// ```
#[doc(hidden)]
#[derive(Clone, Default)]
pub struct WalkersGround3d {
    memory: Memory,
    derived: Vec<Option<Derived>>,
}

impl std::fmt::Debug for WalkersGround3d {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.memory.fmt(f)
    }
}

impl PartialEq for WalkersGround3d {
    fn eq(&self, other: &Self) -> bool {
        self.memory == other.memory
    }
}

impl crate::Resource for WalkersGround3d {}

/// The tiles that ground is made for: those a solid piece reaches, and round them on endless
/// ground.
struct Cover {
    low: [i32; 2],
    size: [i32; 2],
    bits: Vec<u64>,
    /// Whether the scene's own ground is walked on, which is made wherever somebody is.
    endless: bool,
}

impl Cover {
    fn new(level: &Level3d<'_>, agent: &NavAgent, on: &Filter) -> Self {
        let (endless, pieces) = level.stands(on);
        let rects: Vec<[[i32; 2]; 2]> = pieces
            .map(|[min, max]| {
                let margin = i32::from(endless);
                let near = |axis: i32| axis.clamp(-FAR, FAR);
                let low = agent.tile_of(min.x, min.z).map(|axis| near(axis - margin));
                let high = agent.tile_of(max.x, max.z).map(|axis| near(axis + margin));
                [low, high]
            })
            .collect();
        let mut cover = Self {
            low: [0; 2],
            size: [0; 2],
            bits: Vec::new(),
            endless,
        };
        let Some(&first) = rects.first() else {
            return cover;
        };
        let [low, high] = rects.iter().fold(first, |[low, high], [a, b]| {
            [
                [low[0].min(a[0]), low[1].min(a[1])],
                [high[0].max(b[0]), high[1].max(b[1])],
            ]
        });
        cover.low = low;
        cover.size = [0, 1].map(|axis| high[axis] - low[axis] + 1);
        let tiles = cover.size.map(i32::unsigned_abs);
        cover.bits = vec![0; (tiles[0] as usize * tiles[1] as usize).div_ceil(64)];
        for [low, high] in rects {
            for z in low[1]..=high[1] {
                for x in low[0]..=high[0] {
                    if let Some(index) = cover.index([x, z]) {
                        cover.bits[index / 64] |= 1 << (index % 64);
                    }
                }
            }
        }
        cover
    }

    fn index(&self, tile: [i32; 2]) -> Option<usize> {
        let [x, z] = [0, 1].map(|axis| tile[axis] - self.low[axis]);
        let inside = (0..self.size[0]).contains(&x) && (0..self.size[1]).contains(&z);
        inside
            .then_some(z * self.size[0] + x)
            .and_then(|index| usize::try_from(index).ok())
    }

    fn has(&self, tile: [i32; 2]) -> bool {
        self.index(tile)
            .is_some_and(|index| self.bits[index / 64] & (1 << (index % 64)) != 0)
    }

    fn count(&self) -> usize {
        self.bits
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum()
    }

    /// The tiles still to be made that are nearest any of these, with how many tiles off they are.
    fn nearest(
        &self,
        seeds: &[[i32; 2]],
        made: &BTreeSet<[i32; 2]>,
        most: usize,
    ) -> Vec<(u32, [i32; 2])> {
        let mut found = Vec::new();
        if self.bits.is_empty() {
            return found;
        }
        let mut seen = vec![0_u64; self.bits.len()];
        let mut queue: Vec<(u32, [i32; 2])> = Vec::new();
        let mut visit = |queue: &mut Vec<(u32, [i32; 2])>, ring: u32, tile: [i32; 2]| {
            if let Some(index) = self.index(tile)
                && seen[index / 64] & (1 << (index % 64)) == 0
            {
                seen[index / 64] |= 1 << (index % 64);
                queue.push((ring, tile));
            }
        };
        let middle = [0, 1].map(|axis| self.low[axis] + self.size[axis] / 2);
        let middle = [middle];
        for &seed in if seeds.is_empty() { &middle } else { seeds } {
            let inside = [0, 1].map(|axis| {
                let last = self.low[axis] + self.size[axis] - 1;
                seed[axis].clamp(self.low[axis], last)
            });
            visit(&mut queue, 0, inside);
        }
        let mut next = 0;
        while let Some(&(ring, tile)) = queue.get(next) {
            next += 1;
            if self.has(tile) && !made.contains(&turned(tile)) {
                found.push((ring, tile));
                if found.len() == most {
                    break;
                }
            }
            for z in -1..=1 {
                for x in -1..=1 {
                    visit(&mut queue, ring + 1, [tile[0] + x, tile[1] + z]);
                }
            }
        }
        found
    }
}

/// A tile by z and then x, as made tiles are kept.
fn turned([x, z]: [i32; 2]) -> [i32; 2] {
    [z, x]
}

/// Somewhere ground is wanted: a tile and those round it, and all along a line to where a way ends.
#[derive(Clone, Copy)]
pub(super) struct Wanted {
    pub(super) sort: usize,
    pub(super) at: Vec3,
    pub(super) to: Option<Vec3>,
}

impl Wanted {
    /// The tiles to make for it where the scene's own ground goes on for ever, each with how far
    /// along it is wanted.
    fn tiles(&self, agent: &NavAgent) -> impl Iterator<Item = (u32, [i32; 2])> {
        let tile = |at: Vec3| {
            let tile = agent.tile_of(at.x.0, at.z.0);
            tile.map(|axis| axis.clamp(1 - FAR, FAR - 1))
        };
        let from = tile(self.at);
        let to = self.to.map_or(from, tile);
        let steps = (to[0] - from[0]).abs().max((to[1] - from[1]).abs());
        (0..=steps).flat_map(move |step| {
            let along = [0, 1].map(|axis| {
                let gone = (to[axis] - from[axis]) * step * 2 + steps;
                from[axis] + gone.div_euclid(steps.max(1) * 2)
            });
            (-1..=1).flat_map(move |z| {
                (-1..=1).map(move |x| {
                    let ring = u32::try_from(step.max(i32::abs(x)).max(i32::abs(z)));
                    (ring.unwrap_or(0), [along[0] + x, along[1] + z])
                })
            })
        })
    }
}

pub(super) fn filter(on: &On) -> Filter {
    let mut named = on.iter().flatten();
    let layers = named
        .next()
        .map(|&first| named.fold(crate::Layers::of(first), |layers, &next| layers.with(next)));
    Filter {
        layers,
        except: None,
    }
}

impl Sort {
    fn has(&self, tile: [i32; 2]) -> bool {
        self.made.contains(&turned(tile))
    }
}

pub(super) fn agent(radius: Num, height: Num) -> Option<NavAgent> {
    let slope = crate::space3d::walkable(Angle::degrees(45));
    NavAgent::new(radius.0, height.0, STEP.0, slope.0, u64::MAX).ok()
}

/// What a tile is made of: the level's pieces on a sort's layers, the crates at rest and the doors.
struct Land<'a> {
    level: NavLevel<'a>,
}

impl<'a> Land<'a> {
    fn new(level: &Level3d<'a>, on: &On, stands: &'a Stands) -> Self {
        let (fixed, mask) = level.fixed(&filter(on));
        let level = NavLevel::new(fixed).on(mask);
        Self {
            level: level.with_solids(&stands.solids).with_gates(&stands.gates),
        }
    }

    fn price(&self, agent: &NavAgent, tile: [i32; 2]) -> (u64, TileId) {
        let price = thrum_nav::tile_price(self.level, agent, tile);
        (price.cost, price.identity)
    }
}

/// Tiles made before, by what they are made of, for a scene entered again, a world read back and
/// code reloaded.
#[derive(Default)]
struct Kept {
    tiles: BTreeMap<TileId, (u64, MadeTile)>,
    /// Tiles handed over by other code of the same game, not yet read.
    stored: BTreeMap<TileId, Vec<u8>>,
    clock: u64,
    bytes: usize,
}

const KEEPS: usize = 16 << 20;

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

fn size(tile: &NavTile) -> usize {
    // The tile, its corners in the world, its polygons' bounds and its sides.
    256 + tile.vertices.len() * 24 + tile.polygons.len() * 96
}

impl Kept {
    fn get(&mut self, agent: &NavAgent, tile: [i32; 2], id: TileId) -> Option<MadeTile> {
        self.clock += 1;
        if let Some((used, made)) = self.tiles.get_mut(&id) {
            *used = self.clock;
            return Some(made.clone());
        }
        let stored = self.stored.remove(&id)?;
        let made = MadeTile::new(agent, NavTile::from_stored(agent, tile, id, &stored).ok()?);
        self.put(id, &made);
        Some(made)
    }

    fn put(&mut self, id: TileId, made: &MadeTile) {
        self.clock += 1;
        if self.tiles.insert(id, (self.clock, made.clone())).is_none() {
            self.bytes += size(made.tile());
        }
        if self.bytes > KEEPS {
            let mut used: Vec<u64> = self.tiles.values().map(|(used, _)| *used).collect();
            let half = used.len() / 2;
            let (_, &mut middle, _) = used.select_nth_unstable(half);
            self.tiles.retain(|_, (used, _)| *used >= middle);
            self.bytes = self.tiles.values().map(|(_, made)| size(made.tile())).sum();
        }
    }
}

fn with_kept<R>(run: impl FnOnce(&mut Kept) -> R) -> R {
    let mut kept = KEPT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let kept = kept.get_or_insert_default();
    let mut handed = HANDED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let named = handed.drain(..).filter_map(|tile| {
        // A stored tile names itself after its form and version.
        let half = |at: usize| Some(u64::from_le_bytes(tile.get(at..at + 8)?.try_into().ok()?));
        Some((TileId([half(8)?, half(16)?]), tile))
    });
    kept.stored.extend(named);
    drop(handed);
    run(kept)
}

/// Tiles that other code of the same game handed over, not yet looked at. A game without walkers holds
/// none and has no more of this than the lock.
static HANDED: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());

/// Have the tiles that other code of the same game handed over, for when the level asks for them.
pub(crate) fn take_over(tiles: Vec<Vec<u8>>) {
    *HANDED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = tiles;
}

/// Forget every tile that is kept.
pub(super) fn forget() {
    with_kept(|kept| *kept = Kept::default());
}

struct Job {
    tile: [i32; 2],
    id: TileId,
    made: Option<MadeTile>,
}

/// Take tiles from those made before, and make the others on every core there is.
fn make(
    land: &Land<'_>,
    agent: &NavAgent,
    tiles: impl IntoIterator<Item = ([i32; 2], TileId)>,
    executor: Option<Executor>,
) -> Vec<MadeTile> {
    thread_local! {
        static BUILDER: std::cell::RefCell<TileBuilder> = std::cell::RefCell::default();
    }
    let mut jobs: Vec<Job> = with_kept(|kept| {
        let job = |(tile, id)| Job {
            tile,
            id,
            made: kept.get(agent, tile, id),
        };
        tiles.into_iter().map(job).collect()
    });
    let run = |job: &mut Job| {
        if job.made.is_none() {
            let tile =
                BUILDER.with_borrow_mut(|builder| builder.build(land.level, agent, job.tile));
            job.made = Some(MadeTile::new(agent, tile));
        }
    };
    if let Some(executor) = executor {
        executor.for_each_mut(&mut jobs, run);
    } else {
        jobs.iter_mut().for_each(run);
    }
    with_kept(|kept| {
        jobs.into_iter()
            .filter_map(|job| {
                let made = job.made?;
                kept.put(job.id, &made);
                Some(made)
            })
            .collect()
    })
}

/// The tiles a box across the ground can change, for an agent.
fn reached(agent: &NavAgent, [min, max]: [Vector3; 2]) -> [[i32; 2]; 2] {
    let margin = agent.radius + agent.cell_size() * Number::from_i32(thrum_nav::BORDER_CELLS + 1);
    [
        agent.tile_of(min.x - margin, min.z - margin),
        agent.tile_of(max.x + margin, max.z + margin),
    ]
}

impl WalkersGround3d {
    fn stands(&self) -> Stands {
        let half = Number::literal(0.5);
        let gate = |door: &Doorway| {
            let [low, high] = door.corners.map(point);
            NavGate {
                id: door.number,
                center: (low + high) * half,
                size: high - low,
                kind: 0,
                lock: 0,
                open: true,
            }
        };
        Stands {
            solids: self.resting().copied().collect(),
            gates: self.memory.doors.iter().map(gate).collect(),
        }
    }

    /// The number a door's ground has, once the step has seen it.
    pub(super) fn door(&self, entity: Entity) -> Option<u16> {
        let doors = &self.memory.doors;
        let index = doors.binary_search_by_key(&entity, |door| door.entity);
        index.ok().map(|index| doors[index].number)
    }

    /// The ground with all its doors open and with those walled up that are shut, by which it is known
    /// who is shut off from whom. Nothing when no door is.
    pub(super) fn rooms(&mut self, shut: &Barred) -> Option<Rooms<'_>> {
        if shut.is_empty() || self.memory.sorts.is_empty() {
            return None;
        }
        self.walled(0, shut);
        let derived = self.derived(0);
        Some(Rooms {
            joined: &derived.ground,
            parted: derived.walled.get(shut)?,
            shut: shut.clone(),
        })
    }

    /// The numbers of these doors, in ascending order.
    #[cfg(all(feature = "dev", feature = "play"))]
    pub(super) fn numbers(&self, doors: &[Entity]) -> Barred {
        let mut numbers: Barred = doors.iter().filter_map(|&door| self.door(door)).collect();
        numbers.sort_unstable();
        numbers
    }

    /// Give the ground of each doorway polygons of its own. `doors` are the boxes across them, by entity.
    pub(super) fn settle_doors(&mut self, level: &Level3d<'_>, doors: &[(Entity, [Vec3; 2])]) {
        let known = &self.memory.doors;
        let same = known.len() == doors.len()
            && known
                .iter()
                .zip(doors)
                .all(|(door, new)| (door.entity, door.corners) == *new);
        if same {
            return;
        }
        let before = self.stands();
        let old = std::mem::take(&mut self.memory.doors);
        let mut places = Vec::new();
        let mut free: Vec<u16> = Vec::new();
        for &(entity, corners) in doors {
            let was = old.iter().find(|door| door.entity == entity);
            if was.is_none_or(|was| was.corners != corners) {
                places.push(corners.map(point));
                places.extend(was.map(|was| was.corners.map(point)));
            }
            // The lowest number that nobody has or had, so that the order they come in does not matter.
            let number = was.map_or_else(
                || {
                    let taken = |number: &u16| {
                        old.iter().any(|door| door.number == *number) || free.contains(number)
                    };
                    let number = (1..u16::MAX).find(|number| !taken(number)).unwrap_or(1);
                    free.push(number);
                    number
                },
                |was| was.number,
            );
            self.memory.doors.push(Doorway {
                entity,
                number,
                corners,
            });
        }
        let gone = old.iter().filter(|door| self.door(door.entity).is_none());
        places.extend(gone.map(|door| door.corners.map(point)));
        let after = self.stands();
        self.note((level, &before), (level, &after), &places);
    }

    /// Whether a box has lain still long enough to be ground.
    pub(super) fn rests(&self, entity: Entity) -> bool {
        self.memory
            .boxes
            .binary_search_by_key(&entity, |crated| crated.entity)
            .is_ok_and(|index| self.memory.boxes[index].rests)
    }

    /// The solids of the boxes at rest.
    pub(super) fn resting(&self) -> impl Iterator<Item = &NavSolid> {
        let resting = self.memory.boxes.iter().filter(|crated| crated.rests);
        resting.flat_map(|crated| &crated.solids)
    }

    pub(super) fn sort(&self, index: usize) -> &Sort {
        &self.memory.sorts[index]
    }

    pub(super) fn sorts(&self) -> usize {
        self.memory.sorts.len()
    }

    /// The sort of walkers of nearly this size on these layers.
    pub(super) fn known(&self, radius: Num, height: Num, on: &On) -> Option<usize> {
        let near = |a: Num, b: Num| (a - b).abs() <= a.max(b) / 10;
        self.memory.sorts.iter().position(|sort| {
            near(sort.radius, radius) && near(sort.height, height) && sort.on == *on
        })
    }

    /// The sort of walkers of a size and layers: one within a tenth, or a new one. None when the
    /// scene has as many as it can.
    pub(super) fn sort_of(&mut self, radius: Num, height: Num, on: &On) -> Option<usize> {
        if let Some(index) = self.known(radius, height, on) {
            return Some(index);
        }
        if self.memory.sorts.len() == SORTS {
            return None;
        }
        self.memory.sorts.push(Sort {
            radius,
            height,
            on: *on,
            agent: agent(radius, height)?,
            made: Arc::default(),
            ways: BTreeMap::new(),
        });
        self.derived.push(None);
        Some(self.memory.sorts.len() - 1)
    }

    /// Have every made tile, as a world read back has not until somebody asks.
    pub(super) fn ready(&mut self, level: &Level3d<'_>, executor: Option<Executor>) {
        self.derived.resize_with(self.memory.sorts.len(), || None);
        if self.derived.iter().all(Option::is_some) {
            return;
        }
        let stands = self.stands();
        for index in 0..self.memory.sorts.len() {
            if self.derived[index].is_some() {
                continue;
            }
            let sort = &self.memory.sorts[index];
            let agent = sort.agent;
            let land = Land::new(level, &sort.on, &stands);
            let was = |tile: [i32; 2]| {
                let mut changed = self.memory.changed.iter();
                changed.find(|it| usize::from(it.sort) == index && it.tile == tile)
            };
            let tiles = sort.made.iter().copied().map(turned);
            let mut made = make(
                &land,
                &agent,
                tiles
                    .filter(|&tile| was(tile).is_none())
                    .map(|tile| (tile, land.price(&agent, tile).1)),
                executor,
            );
            made.extend(
                (self.memory.changed.iter())
                    .filter(|it| usize::from(it.sort) == index)
                    .map(|it| MadeTile::new(&agent, NavTile::clone(&it.was))),
            );
            let mut ground = Ground::new(agent);
            ground.put(&made);
            let mut trees: Vec<_> = sort.ways.keys().map(|way| (way.clone(), None)).collect();
            let barred = sort.ways.keys().filter(|(barred, _)| !barred.is_empty());
            let walled: BTreeMap<Barred, Arc<Ground>> = barred
                .map(|(barred, _)| (barred.clone(), Arc::new(wall(&ground, barred))))
                .collect();
            let regrow = |(way, tree): &mut ((Barred, PolyRef), Option<Arc<Tree>>)| {
                let ground = walled.get(&way.0).map_or(&ground, |walled| &**walled);
                *tree = Some(Arc::new(regrown(ground, way.1, sort.ways.get(way))));
            };
            if let Some(executor) = executor {
                executor.for_each_mut(&mut trees, regrow);
            }
            let trees = trees
                .into_iter()
                .filter_map(|(goal, tree)| Some((goal, tree?)));
            let trees = trees.collect();
            self.derived[index] = Some(Derived {
                ground: Arc::new(ground),
                walled,
                trees,
                cover: None,
            });
        }
    }

    /// The ground of a sort, once [`Self::ready`] has run.
    pub(super) fn ground(&self, sort: usize) -> &Ground {
        &self.derived(sort).ground
    }

    /// The ground of a sort for those to whom some doors are walls.
    pub(super) fn walled(&mut self, sort: usize, barred: &Barred) -> &Ground {
        let derived = self.derived_mut(sort);
        if barred.is_empty() {
            return &derived.ground;
        }
        // Doors come and go, and what is made anew costs less than keeping it all.
        if derived.walled.len() >= WALLED && !derived.walled.contains_key(barred) {
            derived.walled.clear();
        }
        let ground = &derived.ground;
        derived
            .walled
            .entry(barred.clone())
            .or_insert_with(|| Arc::new(wall(ground, barred)))
    }

    /// The made ground of every sort, for a picture. A sort's ground lies over that of the one before.
    #[cfg(all(feature = "dev", feature = "play"))]
    pub(crate) fn shown(&self) -> thrum_nav::OverlayGeometry {
        let mut all = thrum_nav::OverlayGeometry::default();
        for (sort, derived) in self.memory.sorts.iter().zip(&self.derived) {
            let Some(derived) = derived else { continue };
            let one = derived
                .ground
                .overlay(sort.made.iter().copied().map(turned));
            all.polygons.extend(one.polygons);
            all.portals.extend(one.portals);
        }
        all
    }

    /// The way somebody has in mind, from where he stands on, for a picture.
    #[cfg(all(feature = "dev", feature = "play"))]
    pub(crate) fn way_from(
        &self,
        (radius, height): (Num, Num),
        on: &On,
        at: Vec3,
        goal: Vec3,
        barred: &Barred,
    ) -> Option<Vec<Vector3>> {
        let sort = self.known(radius, height, on)?;
        let derived = self.derived[sort].as_ref()?;
        let near = [radius.0, (STEP + num(0.1)).0];
        let ground = derived.walled.get(barred).unwrap_or(&derived.ground);
        let from = ground.nearest(point(at), near, |_| true)?;
        let island = ground.island(from.poly);
        let goal = ground.toward(point(goal), |run| Some(run) == island)?;
        let tree = derived.trees.get(&(barred.clone(), goal.poly))?;
        tree.corners(ground, from, goal.at)
    }

    /// The way from a spot to a goal as it would be if every door stood open, where there is one then.
    pub(super) fn way_if_open(&self, sort: usize, from: Spot, goal: Vec3) -> Option<Vec<Vector3>> {
        let ground = self.ground(sort);
        let to = ground.toward(point(goal), |_| true)?;
        let near = from_point(to.at).distance(goal) <= 2;
        if !near || ground.island(to.poly) != ground.island(from.poly) {
            return None;
        }
        let mut tree = Tree::new(ground, to.poly);
        while !tree.has(from.poly) && tree.grow(ground) {}
        tree.corners(ground, from, to.at)
    }

    fn derived(&self, sort: usize) -> &Derived {
        self.derived[sort].as_ref().expect("the ground is ready")
    }

    fn derived_mut(&mut self, sort: usize) -> &mut Derived {
        self.derived[sort].as_mut().expect("the ground is ready")
    }

    fn cover(&mut self, sort: usize, level: &Level3d<'_>) -> Arc<Cover> {
        if let Some((cover, _)) = &self.derived(sort).cover {
            return Arc::clone(cover);
        }
        let which = &self.memory.sorts[sort];
        let cover = Arc::new(Cover::new(level, &which.agent, &filter(&which.on)));
        let made = which.made.iter().filter(|&&tile| cover.has(turned(tile)));
        let left = cover.count() - made.count();
        self.derived_mut(sort).cover = Some((Arc::clone(&cover), left));
        cover
    }

    /// How many of the tiles that level pieces reach are still to be made.
    fn left(&mut self, sort: usize, level: &Level3d<'_>) -> usize {
        self.cover(sort, level);
        self.derived(sort)
            .cover
            .as_ref()
            .map_or(0, |(_, left)| *left)
    }

    /// Whether ground is still to be made at a place, or anywhere that a level piece reaches when
    /// there is none.
    pub(super) fn awaited(&mut self, sort: usize, level: &Level3d<'_>, at: Option<Vec3>) -> bool {
        let Some(at) = at else {
            return self.left(sort, level) > 0;
        };
        let cover = self.cover(sort, level);
        let which = &self.memory.sorts[sort];
        let tile = which.agent.tile_of(at.x.0, at.z.0);
        let near = tile.iter().all(|axis| axis.abs() < FAR);
        !which.has(tile) && (cover.endless && near || cover.has(tile))
    }

    /// Whether a place is near enough to the middle of the world for ground to be made on the way there.
    pub(super) fn in_reach(&self, sort: usize, at: Vec3) -> bool {
        let tile = self.memory.sorts[sort].agent.tile_of(at.x.0, at.z.0);
        tile.iter().all(|axis| axis.abs() < FAR)
    }

    /// Whether the ground under a place is made.
    pub(super) fn made_at(&self, sort: usize, at: Vec3) -> bool {
        let agent = &self.memory.sorts[sort].agent;
        let tile = agent.tile_of(at.x.0, at.z.0);
        self.derived(sort).ground.tile(tile).is_some()
    }

    /// Whether some of the ground somebody wants on his way is still to be made.
    pub(super) fn lacks(&self, want: &Wanted) -> bool {
        let agent = &self.memory.sorts[want.sort].agent;
        let Derived { ground, cover, .. } = self.derived(want.sort);
        cover.as_ref().is_some_and(|(cover, _)| cover.endless)
            && (want.tiles(agent)).any(|(_, tile)| ground.tile(tile).is_none())
    }

    /// Note what an edit of the level, or a crate that moved, does to the made tiles.
    fn note(
        &mut self,
        before: (&Level3d<'_>, &Stands),
        after: (&Level3d<'_>, &Stands),
        places: &[[Vector3; 2]],
    ) {
        if places.is_empty() {
            return;
        }
        self.ready(before.0, None);
        let Self { memory, derived } = self;
        for (index, sort) in memory.sorts.iter().enumerate() {
            let derived = derived[index].as_ref().expect("the ground is ready");
            let agent = sort.agent;
            let [was, is] =
                [before, after].map(|(level, stands)| Land::new(level, &sort.on, stands));
            let mut tiles = BTreeSet::new();
            for &place in places {
                let [low, high] = reached(&agent, place);
                for &[z, x] in sort.made.range([low[1], i32::MIN]..=[high[1], i32::MAX]) {
                    if (low[0]..=high[0]).contains(&x) {
                        tiles.insert([x, z]);
                    }
                }
            }
            for tile in tiles {
                let id = is.price(&agent, tile).1;
                let known = memory
                    .changed
                    .iter()
                    .position(|it| usize::from(it.sort) == index && it.tile == tile);
                if let Some(known) = known {
                    if memory.changed[known].id == id {
                        memory.changed.remove(known);
                    }
                    continue;
                }
                let before = was.price(&agent, tile).1;
                if before != id
                    && let Some(was) = derived.ground.tile(tile)
                {
                    memory.changed.push(Changed {
                        sort: u8::try_from(index).unwrap_or(0),
                        tile,
                        id: before,
                        was: Arc::new(was.clone()),
                    });
                }
            }
        }
    }

    /// Take in an edit of the level the moment it stands, so that the tiles that wait are known
    /// in a world image taken before the next step.
    pub(super) fn level_changed(&mut self, before: &Level3d<'_>, after: &Level3d<'_>) {
        let places = before.changed_places(after);
        if places.is_empty() {
            return;
        }
        let stands = self.stands();
        self.note((before, &stands), (after, &stands), &places);
        for derived in self.derived.iter_mut().flatten() {
            derived.cover = None;
        }
    }

    /// See which boxes lie still. `boxes` are those with a body, by entity.
    pub(super) fn settle_boxes(
        &mut self,
        level: &Level3d<'_>,
        tick: crate::Tick,
        boxes: Vec<(Entity, Vec<NavSolid>)>,
    ) {
        let rests_after = crate::seconds(1).ticks(tick.rate);
        let now = tick.number().0;
        let before = self.stands();
        let mut places = Vec::new();
        let mut old = std::mem::take(&mut self.memory.boxes)
            .into_iter()
            .peekable();
        let mut leave = |crated: Box3d| {
            if crated.rests {
                places.extend(crated.solids.iter().map(NavSolid::bounds));
            }
        };
        let mut arrived = Vec::new();
        for (entity, solids) in boxes {
            while let Some(gone) = old.next_if(|crated| crated.entity < entity) {
                leave(gone);
            }
            let known = old.next_if(|crated| crated.entity == entity);
            let mut crated = match known {
                Some(crated) if still(&crated.solids, &solids) => crated,
                known => {
                    if let Some(moved) = known {
                        leave(moved);
                    }
                    Box3d {
                        entity,
                        since: now,
                        rests: false,
                        solids,
                    }
                }
            };
            if !crated.rests && now >= crated.since + rests_after {
                crated.rests = true;
                arrived.extend(crated.solids.iter().map(NavSolid::bounds));
            }
            self.memory.boxes.push(crated);
        }
        old.for_each(&mut leave);
        places.extend(arrived);
        if !places.is_empty() {
            let after = self.stands();
            self.note((level, &before), (level, &after), &places);
        }
    }

    /// Mend what has changed and make more ground, nearest those who want it, for the work a tick
    /// may spend. Returns whether some was wanted that was not made yet.
    pub(super) fn advance(
        &mut self,
        level: &Level3d<'_>,
        wanted: &[Wanted],
        executor: Executor,
    ) -> bool {
        self.ready(level, Some(executor));
        let stands = self.stands();
        self.mend(level, &stands, executor);
        let entering = self.memory.entered.is_none_or(|spent| spent != u64::MAX);
        let mut entered = false;
        if entering {
            let spent = self.memory.entered.unwrap_or(0);
            let left = ENTERS.saturating_sub(spent);
            let now = if level.has_file() { ARRIVES } else { ENTERS };
            entered = now >= left;
            self.memory.entered = Some(if entered { u64::MAX } else { spent + now });
            self.memory.saved[0] += left.min(now);
        }
        let marks: Vec<Vec3> = if entering {
            level.all_marks()
        } else {
            Vec::new()
        };
        let mut open = Vec::new();
        for sort in 0..self.memory.sorts.len() {
            open.extend(self.open(level, sort, wanted, &marks, self.memory.saved[0] + MAKES));
        }
        if open.is_empty() {
            self.memory.saved[0] = 0;
            return false;
        }
        if !entering {
            self.memory.saved[0] += MAKES;
        }
        open.sort_by_key(|&(ring, sort, _)| (ring, sort));
        self.pay(level, &stands, open, Some(executor));
        if entered {
            self.memory.saved[0] = 0;
        }
        true
    }

    /// Tiles of a sort still to be made, the nearest first.
    fn open(
        &mut self,
        level: &Level3d<'_>,
        sort: usize,
        wanted: &[Wanted],
        marks: &[Vec3],
        budget: u64,
    ) -> Vec<(u32, usize, [i32; 2])> {
        let left = self.left(sort, level);
        let cover = self.cover(sort, level);
        let which = &self.memory.sorts[sort];
        let agent = which.agent;
        let ground = &self.derived(sort).ground;
        let tile = |at: Vec3| agent.tile_of(at.x.0, at.z.0);
        let mut found: Vec<(u32, [i32; 2])> = Vec::new();
        if cover.endless {
            for want in wanted.iter().filter(|want| want.sort == sort) {
                found.extend((want.tiles(&agent)).filter(|&(_, tile)| ground.tile(tile).is_none()));
            }
            found.sort_unstable();
            let mut seen = BTreeSet::new();
            found.retain(|&(_, tile)| seen.insert(tile));
        }
        if left > 0 {
            let mut seeds: Vec<[i32; 2]> = wanted
                .iter()
                .filter(|want| want.sort == sort)
                .flat_map(|want| [Some(want.at), want.to])
                .flatten()
                .chain(marks.iter().copied())
                .map(tile)
                .collect();
            seeds.sort_unstable();
            seeds.dedup();
            let most = usize::try_from(budget / LEAST + 1).unwrap_or(1);
            let near = cover.nearest(&seeds, &which.made, most);
            let known: BTreeSet<[i32; 2]> = found.iter().map(|&(_, tile)| tile).collect();
            found.extend(near.into_iter().filter(|(_, tile)| !known.contains(tile)));
        }
        found
            .into_iter()
            .map(|(ring, tile)| (ring, sort, tile))
            .collect()
    }

    /// Make tiles in the order given for as long as the work saved up lasts.
    fn pay(
        &mut self,
        level: &Level3d<'_>,
        stands: &Stands,
        open: Vec<(u32, usize, [i32; 2])>,
        executor: Option<Executor>,
    ) {
        let agents: Vec<NavAgent> = self.memory.sorts.iter().map(|sort| sort.agent).collect();
        let mut paid = vec![Vec::new(); agents.len()];
        for (_, sort, tile) in open {
            let land = Land::new(level, &self.memory.sorts[sort].on, stands);
            let (cost, id) = land.price(&agents[sort], tile);
            if cost > self.memory.saved[0] {
                break;
            }
            self.memory.saved[0] -= cost;
            paid[sort].push((tile, id));
        }
        for (sort, tiles) in paid.into_iter().enumerate() {
            self.lay(level, stands, sort, &tiles, executor);
        }
    }

    fn mend(&mut self, level: &Level3d<'_>, stands: &Stands, executor: Executor) {
        if self.memory.changed.is_empty() {
            self.memory.saved[1] = 0;
            return;
        }
        self.memory.saved[1] += MENDS;
        let mut paid = vec![Vec::new(); self.memory.sorts.len()];
        let mut count = 0;
        for changed in &self.memory.changed {
            let sort = usize::from(changed.sort);
            let which = &self.memory.sorts[sort];
            let land = Land::new(level, &which.on, stands);
            let (cost, id) = land.price(&which.agent, changed.tile);
            if cost > self.memory.saved[1] {
                break;
            }
            self.memory.saved[1] -= cost;
            paid[sort].push((changed.tile, id));
            count += 1;
        }
        self.memory.changed.drain(..count);
        for (sort, tiles) in paid.into_iter().enumerate() {
            self.lay(level, stands, sort, &tiles, Some(executor));
        }
    }

    /// Make tiles and put them in, and forget the ways they could change.
    fn lay(
        &mut self,
        level: &Level3d<'_>,
        stands: &Stands,
        sort: usize,
        tiles: &[([i32; 2], TileId)],
        executor: Option<Executor>,
    ) {
        if tiles.is_empty() {
            return;
        }
        let which = &self.memory.sorts[sort];
        let land = Land::new(level, &which.on, stands);
        let made = make(&land, &which.agent, tiles.iter().copied(), executor);
        let mut touched: Vec<[i32; 2]> = tiles
            .iter()
            .flat_map(|&([x, z], _)| [[x, z], [x - 1, z], [x + 1, z], [x, z - 1], [x, z + 1]])
            .collect();
        touched.sort_unstable();
        touched.dedup();
        for way in which.ways.keys().cloned().collect::<Vec<_>>() {
            if self.tree(sort, &way.0, way.1).touches(&touched) {
                self.memory.sorts[sort].ways.remove(&way);
                self.derived_mut(sort).trees.remove(&way);
            }
        }
        let derived = self.derived[sort].as_mut().expect("the ground is ready");
        derived.walled.clear();
        Arc::make_mut(&mut derived.ground).put(&made);
        let held = Arc::make_mut(&mut self.memory.sorts[sort].made);
        for &(tile, _) in tiles {
            if held.insert(turned(tile))
                && let Some((cover, left)) = &mut derived.cover
                && cover.has(tile)
            {
                *left -= 1;
            }
        }
    }

    /// Make the ground round a place before the first step, out of what entering may spend.
    pub(super) fn ask(
        &mut self,
        level: &Level3d<'_>,
        executor: Executor,
        sort: usize,
        at: Vec3,
        within: Num,
    ) {
        self.ready(level, Some(executor));
        if self.memory.entered == Some(u64::MAX) {
            return;
        }
        let spent = self.memory.entered.unwrap_or(0);
        let stands = self.stands();
        let cover = self.cover(sort, level);
        let which = &self.memory.sorts[sort];
        let agent = which.agent;
        let middle = agent.tile_of(at.x.0, at.z.0);
        let low = agent.tile_of((at.x - within).0, (at.z - within).0);
        let high = agent.tile_of((at.x + within).0, (at.z + within).0);
        let mut open = Vec::new();
        for z in low[1].max(-FAR)..=high[1].min(FAR) {
            for x in low[0].max(-FAR)..=high[0].min(FAR) {
                let tile = [x, z];
                if !which.has(tile) && (cover.endless || cover.has(tile)) {
                    let ring = x.abs_diff(middle[0]).max(z.abs_diff(middle[1]));
                    open.push((ring, sort, tile));
                }
            }
        }
        open.sort_unstable();
        self.memory.saved[0] = ENTERS.saturating_sub(spent);
        self.pay(level, &stands, open, Some(executor));
        self.memory.entered = Some(ENTERS - self.memory.saved[0]);
        self.memory.saved[0] = 0;
    }

    /// The tree of a goal with as many ways settled as the world remembers.
    fn tree(&mut self, sort: usize, barred: &Barred, goal: PolyRef) -> &Arc<Tree> {
        self.walled(sort, barred);
        let way = (barred.clone(), goal);
        let settled = self.memory.sorts[sort].ways.get(&way).copied();
        let derived = self.derived[sort].as_mut().expect("the ground is ready");
        let ground = derived.walled.get(barred).unwrap_or(&derived.ground);
        let trees = &mut derived.trees;
        trees
            .entry(way)
            .or_insert_with(|| Arc::new(regrown(ground, goal, settled.as_ref())))
    }

    /// The ground that a goal's ways lead over, once somebody has asked for its tree.
    pub(super) fn under(&self, goal: &Leads) -> &Ground {
        let derived = self.derived(goal.sort);
        let walled = derived.walled.get(&goal.barred);
        walled.unwrap_or(&derived.ground)
    }

    /// Find ways for whoever wants one, those first who have waited longest. Gives the tree of each goal
    /// and whether each one's way is known. Goals nobody asks for are forgotten.
    pub(super) fn find(&mut self, goals: &[Leads], asks: &[Ask]) -> (Vec<Arc<Tree>>, Vec<bool>) {
        let mut trees: Vec<Arc<Tree>> = goals
            .iter()
            .map(|goal| Arc::clone(self.tree(goal.sort, &goal.barred, goal.poly)))
            .collect();
        for (sort, derived) in self.memory.sorts.iter_mut().zip(&mut self.derived) {
            sort.ways.clear();
            if let Some(derived) = derived {
                derived.trees.clear();
            }
        }
        let mut left = SETTLES;
        let mut grown = BTreeMap::new();
        let known = asks
            .iter()
            .map(|ask| {
                let tree = &mut trees[ask.goal];
                if tree.has(ask.from) || left == 0 {
                    return tree.has(ask.from);
                }
                let tree = Arc::make_mut(tree);
                grown.entry(ask.goal).or_insert_with(|| tree.settled());
                tree.grow_to(self.under(&goals[ask.goal]), ask.from, &mut left)
            })
            .collect();
        // A tree that somebody finds too small is made twice as large, as growing it copies it when a
        // rewind holds it too.
        for (goal, before) in grown {
            let tree = Arc::make_mut(&mut trees[goal]);
            let ground = self.under(&goals[goal]);
            while left > 0 && tree.settled() < before * 2 && tree.grow(ground) {
                left -= 1;
            }
        }
        for (goal, tree) in goals.iter().zip(&trees) {
            let way = (goal.barred.clone(), goal.poly);
            let ways = &mut self.memory.sorts[goal.sort].ways;
            ways.insert(way.clone(), tree.settled());
            let trees = &mut self.derived_mut(goal.sort).trees;
            trees.insert(way, Arc::clone(tree));
        }
        (trees, known)
    }

    /// How fast each player's character has gone since the last step, as its place is noted.
    pub(super) fn follow_players(
        &mut self,
        now: impl Iterator<Item = (Entity, Vec3)>,
        dt: Num,
    ) -> Vec<(Entity, Vec3, Vec3)> {
        let before = std::mem::take(&mut self.memory.players);
        now.map(|(entity, at)| {
            self.memory.players.push((entity, at));
            let was = before.iter().find(|(who, _)| *who == entity);
            let step = was.map_or(Vec3::ZERO, |(_, was)| at - *was);
            // One who was put somewhere else has not run there.
            let step = if step.length() > 1 { Vec3::ZERO } else { step };
            (entity, at, step / dt)
        })
        .collect()
    }
}

/// Somebody who wants to know his way.
pub(super) struct Ask {
    pub(super) from: PolyRef,
    /// Which of the goals he has.
    pub(super) goal: usize,
}

/// The rooms of a level, as its doors stand.
pub(super) struct Rooms<'a> {
    joined: &'a Ground,
    parted: &'a Ground,
    shut: Barred,
}

impl Rooms<'_> {
    /// Whether only shut doors lead from one place to another. A doorway is part of the rooms on both of
    /// its sides, so what is done to a leaf is heard in either.
    pub(super) fn part(&self, one: Vec3, other: Vec3) -> bool {
        let spot = |at| {
            let near = [num(1.0).0, num(2.5).0];
            self.joined.nearest(point(at), near, |_| true)
        };
        let Some((one, other)) = spot(one).zip(spot(other)) else {
            return false;
        };
        if self.joined.island(one.poly) != self.joined.island(other.poly) {
            return false;
        }
        let rooms = |spot: Spot| self.parted.islands_at(self.joined, spot.poly, &self.shut);
        let others = rooms(other);
        !rooms(one).iter().any(|room| others.contains(room))
    }
}

/// A goal's polygon, for walkers of one sort to whom the same doors are walls.
#[derive(Clone, PartialEq)]
pub(super) struct Leads {
    pub(super) sort: usize,
    pub(super) barred: Barred,
    pub(super) poly: PolyRef,
}

fn wall(ground: &Ground, barred: &Barred) -> Ground {
    ground.walled(barred).unwrap_or_else(|| ground.clone())
}

/// The tree of a goal with as many ways settled as it had, if it had any.
fn regrown(ground: &Ground, goal: PolyRef, settled: Option<&u32>) -> Tree {
    let mut tree = Tree::new(ground, goal);
    while settled.is_some_and(|&settled| tree.settled() < settled) && tree.grow(ground) {}
    tree
}

/// Whether a box lies where it lay, to a centimetre.
fn still(was: &[NavSolid], is: &[NavSolid]) -> bool {
    let close = |a: Vector3, b: Vector3| {
        let apart = from_point(a - b);
        apart.dot(apart) < 0.000_1
    };
    was.len() == is.len()
        && was.iter().zip(is).all(|(was, is)| {
            close(was.center, is.center)
                && (0..3).all(|edge| close(was.half_edges[edge], is.half_edges[edge]))
        })
}

impl Memory {
    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        let count = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
        count(self.sorts.len()).write(writer);
        for sort in &self.sorts {
            sort.radius.write(writer);
            sort.height.write(writer);
            sort.on.write(writer);
            let runs = runs(&sort.made);
            count(runs.len()).write(writer);
            for run in runs {
                run.write(writer);
            }
            count(sort.ways.len()).write(writer);
            for ((barred, goal), settled) in &sort.ways {
                count(barred.len()).write(writer);
                for door in barred {
                    door.write(writer);
                }
                goal.tile.write(writer);
                goal.poly.write(writer);
                settled.write(writer);
            }
        }
        count(self.boxes.len()).write(writer);
        for crated in &self.boxes {
            crated.entity.write(writer);
            crated.since.write(writer);
            crated.rests.write(writer);
            count(crated.solids.len()).write(writer);
            for solid in &crated.solids {
                from_point(solid.center).write(writer);
                solid.half_edges.map(from_point).write(writer);
            }
        }
        count(self.doors.len()).write(writer);
        for door in &self.doors {
            door.entity.write(writer);
            door.number.write(writer);
            door.corners.write(writer);
        }
        count(self.changed.len()).write(writer);
        for changed in &self.changed {
            changed.sort.write(writer);
            changed.tile.write(writer);
            changed.id.0.write(writer);
            let bytes = changed.was.to_bytes();
            count(bytes.len()).write(writer);
            writer.digest.bytes(&bytes);
        }
        self.saved.write(writer);
        self.entered.write(writer);
        count(self.players.len()).write(writer);
        for player in &self.players {
            player.write(writer);
        }
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        fn many<T>(
            reader: &mut DataReader<'_, '_>,
            mut read: impl FnMut(&mut DataReader<'_, '_>) -> Result<T, InvalidData>,
        ) -> Result<Vec<T>, InvalidData> {
            let count = u32::read(reader)?;
            (0..count).map(|_| read(reader)).collect()
        }
        let sorts = many(reader, |reader| {
            let (radius, height) = (Num::read(reader)?, Num::read(reader)?);
            let agent = agent(radius, height).ok_or(InvalidData)?;
            let on = On::read(reader)?;
            let mut made = BTreeSet::new();
            for [z, x, length] in many(reader, <[i32; 3]>::read)? {
                let fits = |axis: i32| (-(1 << 20)..=1 << 20).contains(&axis);
                if ![z, x, length].into_iter().all(fits) {
                    return Err(InvalidData);
                }
                made.extend((x..x + length).map(|x| [z, x]));
            }
            let ways = many(reader, |reader| {
                let barred = many(reader, u16::read)?;
                let tile = <[i32; 2]>::read(reader)?;
                let poly = u16::read(reader)?;
                Ok(((barred, PolyRef { tile, poly }), u32::read(reader)?))
            })?;
            Ok(Sort {
                radius,
                height,
                on,
                agent,
                made: Arc::new(made),
                ways: ways.into_iter().collect(),
            })
        })?;
        if sorts.len() > SORTS {
            return Err(InvalidData);
        }
        let boxes = many(reader, |reader| {
            Ok(Box3d {
                entity: Entity::read(reader)?,
                since: u64::read(reader)?,
                rests: bool::read(reader)?,
                solids: many(reader, |reader| {
                    Ok(NavSolid {
                        center: point(Vec3::read(reader)?),
                        half_edges: <[Vec3; 3]>::read(reader)?.map(point),
                    })
                })?,
            })
        })?;
        let doors = many(reader, |reader| {
            Ok(Doorway {
                entity: Entity::read(reader)?,
                number: u16::read(reader)?,
                corners: <[Vec3; 2]>::read(reader)?,
            })
        })?;
        let changed = many(reader, |reader| {
            let sort = u8::read(reader)?;
            let tile = <[i32; 2]>::read(reader)?;
            let id = TileId(<[u64; 2]>::read(reader)?);
            let bytes = many(reader, u8::read)?;
            let was = NavTile::from_bytes(tile, &bytes).map_err(|_| InvalidData)?;
            if usize::from(sort) >= sorts.len() {
                return Err(InvalidData);
            }
            Ok(Changed {
                sort,
                tile,
                id,
                was: Arc::new(was),
            })
        })?;
        Ok(Self {
            sorts,
            boxes,
            doors,
            changed,
            saved: <[u64; 2]>::read(reader)?,
            entered: Option::read(reader)?,
            players: many(reader, <(Entity, Vec3)>::read)?,
        })
    }
}

/// Made tiles as runs along x: the row, where a run begins and how long it is.
fn runs(made: &BTreeSet<[i32; 2]>) -> Vec<[i32; 3]> {
    let mut runs: Vec<[i32; 3]> = Vec::new();
    for &[z, x] in made {
        match runs.last_mut() {
            Some([row, first, length]) if *row == z && *first + *length == x => *length += 1,
            _ => runs.push([z, x, 1]),
        }
    }
    runs
}

impl Data for WalkersGround3d {
    fn provided() -> Option<Self> {
        Some(Self::default())
    }

    const SCHEMA: &'static str =
        "thrum::walkers3d::WalkersGround3d(sorts, boxes, doors, changed, saved, entered, players)";

    fn same_encoding(&self, other: &Self) -> bool {
        self.memory == other.memory
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.memory.write(writer);
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        Ok(Self {
            memory: Memory::read(reader)?,
            derived: Vec::new(),
        })
    }

    /// The made tiles as other code of the same game reads them with `take_over`.
    fn hand_over(&self, level: &Level3d<'_>) -> Vec<Vec<u8>> {
        let stands = self.stands();
        let mut tiles = Vec::new();
        for (sort, derived) in self.memory.sorts.iter().zip(&self.derived) {
            let Some(derived) = derived else { continue };
            let agent = sort.agent;
            let land = Land::new(level, &sort.on, &stands);
            tiles.extend(sort.made.iter().filter_map(|&made| {
                let tile = turned(made);
                let id = land.price(&agent, tile).1;
                Some(derived.ground.tile(tile)?.to_stored(id))
            }));
        }
        tiles
    }

    fn level3d_changed(&mut self, before: &Level3d<'_>, after: &Level3d<'_>) {
        self.level_changed(before, after);
    }

    /// How much ground is made and what waits, for each sort of walker.
    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        let sorts: Vec<_> = self
            .memory
            .sorts
            .iter()
            .enumerate()
            .map(|(index, sort)| {
                let changed = self.memory.changed.iter();
                serde_json::json!({
                    "radius": sort.radius.dev_read(), "height": sort.height.dev_read(),
                    "tiles": sort.made.len(), "goals": sort.ways.len(),
                    "polygons_settled": sort.ways.values().sum::<u32>(),
                    "tiles_changed": changed.filter(|it| usize::from(it.sort) == index).count(),
                })
            })
            .collect();
        serde_json::json!({
            "sorts": sorts,
            "crates_at_rest": self.memory.boxes.iter().filter(|crated| crated.rests).count(),
        })
    }
}
