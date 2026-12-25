//! Finding out what there is to play with: the controls, and what of the world they move.

use std::collections::{BTreeMap, BTreeSet};

use thrum_playtest::explore::{Dice, Set, Stretch, Temper};

use super::{
    hands::{self, Habits},
    player::{Known, LOOK, Player},
    sight::{Body, Kind, Reading, is_kept},
};
use crate::{Entity, Result, game::TestGame, runtime::State};

/// Ticks an action is held to see what it moves.
const HELD: u32 = 40;
/// Ticks nothing is done for, to see what changes by itself.
const WATCHED: u32 = 600;
/// Attempts to get past a title or a menu to where there is somebody to play.
const TRIES: u64 = 40;

impl Player {
    /// Meet the game: learn its controls, which thing they move and how large that is.
    pub(super) fn meet(&mut self, seed: u64) -> Result<Known> {
        let (mut world, look) = self.start(seed)?;
        let mut known = Known {
            controls: self.game_at(&world)?.controls(),
            ..Known::default()
        };
        known.screen = self.reads_pointer(&world)?;
        self.known = std::sync::Arc::new(known.clone());
        let mut there = look.at.is_some();
        // A game that opens on a title has nobody to play yet.
        for number in 0..TRIES {
            if there {
                break;
            }
            if let Some(body) = self.moved_by_hand(&world)? {
                known.body = body;
                break;
            }
            let mut dice = Dice::of(&[seed, number, 7]);
            let way = self.press_around(&mut dice);
            let mut found = None;
            self.try_out(&world, &way, |_, game| {
                if found.is_none() && game.players().character(crate::Player::FIRST).is_some() {
                    found = Some(game.keep_world());
                }
            })?;
            if let Some(found) = found {
                (world, there) = (found, true);
            }
        }
        self.known = std::sync::Arc::new(known.clone());
        let rest = [resting(WATCHED)];
        let mut last: Option<Reading> = None;
        let mut changed: BTreeMap<u64, u32> = BTreeMap::new();
        self.try_out(&world, &rest, |player, game| {
            if !game.committed_tick().is_multiple_of(LOOK) {
                return;
            }
            let reading = player.read(game);
            let changes = last.iter().flat_map(|last| reading.changed(last));
            for (word, _) in changes.filter(|(word, _)| !is_kept(&word.path)) {
                *changed.entry(word.name).or_default() += 1;
            }
            last = Some(reading);
        })?;
        // A word that changes with nobody there is a clock.
        let idle = changed.into_iter().filter(|(_, times)| *times >= 4);
        known.idle = idle.map(|(name, _)| name).collect::<BTreeSet<_>>();
        known.things = self.few_that_stay(&world, &rest)?;
        let game = self.game_at(&world)?;
        let extent = game.how_far();
        let player = game.first_like(&known);
        let named = game.first_named(&known);
        let [across, up] = player.map_or([1.0; 2], |player| game.size_of(player));
        known.player = match (&known.body, named) {
            (Body::Character, Some(_)) => Some("the player's character".to_owned()),
            (Body::Like(_), Some(name)) => Some(format!("{name}, which the controls move")),
            (_, None) => None,
        };
        known.height = up;
        // Not so many cells that a search has no time to see most of them.
        known.cell = across.max(up / 2.0).max(extent / 200.0);
        Ok(known)
    }

    /// Hold each control alone, and find the kind of thing that then goes where it did not go by
    /// itself.
    fn moved_by_hand(&mut self, world: &super::world::World) -> Result<Option<Body>> {
        let places = |player: &mut Self, sets: Vec<Set>| -> Result<_> {
            let mut held = resting(HELD);
            held.sets = sets;
            let mut at = BTreeMap::<Entity, (Kind, [f32; 3])>::new();
            let last = world.tick() + u64::from(HELD);
            player.try_out(world, &[held], |player, game| {
                if game.committed_tick() == last {
                    let _reading = player.read(game);
                    let placed = game.placed(&player.eyes).into_iter();
                    at = placed
                        .map(|(entity, kind, at)| (entity, (kind, at)))
                        .collect();
                }
            })?;
            Ok(at)
        };
        let alone = places(self, Vec::new())?;
        let controls = self.known.controls.clone();
        let mut moved: BTreeMap<Entity, (u32, Kind)> = BTreeMap::new();
        for sets in hands::each_alone(&controls) {
            for (entity, (kind, at)) in places(self, sets)? {
                let went = alone
                    .get(&entity)
                    .is_some_and(|(_, was)| (0..3).any(|axis| (was[axis] - at[axis]).abs() > 1e-3));
                if went {
                    moved.entry(entity).or_insert((0, kind)).0 += 1;
                }
            }
        }
        // What most of the controls move is the player. What it pushes moves with fewer of them.
        let most = moved.into_iter().rev().max_by_key(|(_, (times, _))| *times);
        Ok(most.map(|(_, (_, kind))| Body::Like(kind)))
    }

    /// The kinds of thing there are a few of that stay where they are when nothing is done, the
    /// fewest first. Every one of them doubles the states a game has, so there cannot be many.
    fn few_that_stay(
        &mut self,
        world: &super::world::World,
        rest: &[Stretch],
    ) -> Result<Vec<(Kind, Vec<[f32; 3]>)>> {
        const MOST: usize = 8;
        let known = std::sync::Arc::clone(&self.known);
        let game = self.game_at(world)?;
        let player = game.first_like(&known);
        let mut eyes = super::sight::Eyes::default();
        let _reading = eyes.read(game, &known);
        let mut kinds: BTreeMap<Kind, Vec<(Entity, [f32; 3])>> = BTreeMap::new();
        for (entity, kind, at) in game.placed(&eyes) {
            if Some(entity) != player && game.telling_name(kind, &eyes).is_some() {
                kinds.entry(kind).or_default().push((entity, at));
            }
        }
        self.try_out(world, rest, |_, game| {
            kinds.retain(|_, members| {
                let stays = |(entity, at): &(Entity, [f32; 3])| {
                    let now = game.stands_at(*entity);
                    now.is_some_and(|now| (0..3).all(|axis| (now[axis] - at[axis]).abs() < 0.01))
                };
                members.iter().all(stays)
            });
        })?;
        let mut kinds: Vec<_> = kinds.into_iter().collect();
        kinds.sort_by_key(|(kind, members)| (members.len(), *kind));
        let mut room = MOST;
        kinds.retain(|(_, members)| {
            let fits = members.len() <= room;
            room -= if fits { members.len() } else { 0 };
            fits
        });
        let places = |members: Vec<(Entity, [f32; 3])>| members.into_iter().map(|(_, at)| at);
        Ok(kinds
            .into_iter()
            .map(|(kind, members)| (kind, places(members).collect()))
            .collect())
    }

    /// Two seconds of trying everything, for getting past a menu.
    fn press_around(&mut self, dice: &mut Dice) -> Vec<Stretch> {
        let habits = Habits::default();
        let mut way = Vec::new();
        for turn in 0..12 {
            let controls = &self.known.controls;
            let mut stretch = hands::choose(controls, &habits, Temper::Reckless, &[], dice);
            if turn % 2 == 0 {
                stretch.shown = Some(thrum_playtest::explore::Shown::Any(dice.draw()));
            }
            way.push(stretch);
        }
        way
    }
}

pub(super) const fn resting(ticks: u32) -> Stretch {
    Stretch {
        ticks,
        fresh: false,
        again: false,
        sets: Vec::new(),
        shown: None,
    }
}

impl TestGame {
    /// How far the level, or everything in the world, reaches across.
    fn how_far(&self) -> f32 {
        let state: &State = &self.authority.state;
        if self.level2d().piece_count() > 0 {
            let bounds = self.level2d().bounds();
            return (bounds.max.x - bounds.min.x)
                .max(bounds.max.y - bounds.min.y)
                .float();
        }
        if state.space3d && state.level3d.recipe.piece_count() > 0 {
            let bounds = self.level3d().bounds();
            let far = (bounds.max.x - bounds.min.x).max(bounds.max.z - bounds.min.z);
            if far.float().is_finite() {
                return far.float();
            }
        }
        let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
        for at in self.all_places() {
            for axis in 0..3 {
                low[axis] = low[axis].min(at[axis]);
                high[axis] = high[axis].max(at[axis]);
            }
        }
        (0..3)
            .map(|axis| high[axis] - low[axis])
            .fold(0.0, f32::max)
    }
}
