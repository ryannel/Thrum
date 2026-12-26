//! What a search leaves for the next one, and what changed between the two.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::{Hands, Milestone, Stretch};
use crate::protocol::Settings;

/// What a search found, with the way to all of it. In another version of the game the same hands
/// show what that changed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// The version of the game.
    pub version: String,
    /// The seed that was asked for.
    pub seed: u64,
    /// The seed of the world all this is of. It is another where nobody got past a tick of the
    /// first one.
    pub world: u64,
    /// The scenario it began at, if one was named.
    pub scenario: Option<String>,
    /// The settings that differed from the game's own.
    pub settings: Settings,
    /// The levels, each with where it lies.
    pub levels: Vec<KeptLevel>,
    /// The controls the ways were played on.
    pub controls: Vec<Hands>,
    /// Every moment a way leads through, each after the one it comes from.
    pub nodes: Vec<KeptNode>,
    /// Where the player stood.
    pub places: Vec<KeptPlace>,
    /// What the game's words came to.
    pub words: Vec<KeptWord>,
    /// What was found wrong, as each finding names it.
    pub faults: Vec<KeptFault>,
}

/// A level, by its name and its least and greatest corner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptLevel {
    /// What tells it from the others: how large it is.
    pub name: String,
    /// Its least corner.
    pub min: [f32; 3],
    /// Its greatest corner.
    pub max: [f32; 3],
}

/// Something found wrong, by what does not change from one search to the next.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptFault {
    /// What it is, in words without numbers.
    pub what: String,
    /// What it is, as the report had it.
    pub told: String,
    /// The level it is in.
    pub level: String,
    /// Where, for one that is known by its place.
    pub at: Option<[f32; 3]>,
}

impl KeptFault {
    /// Whether these are one fault, for places no farther apart than `near`. A search never finds
    /// the same hole at quite the same spot.
    #[must_use]
    pub fn is(&self, other: &Self, near: f32) -> bool {
        let close = match (self.at, other.at) {
            (Some(a), Some(b)) => {
                let far: f32 = (0..3).map(|axis| (a[axis] - b[axis]).powi(2)).sum();
                far <= near * near
            }
            (a, b) => a.is_none() && b.is_none(),
        };
        close && self.what == other.what && self.level == other.level
    }
}

/// A moment on a way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptNode {
    /// The moment before it. None at the start.
    pub from: Option<usize>,
    /// What was played since `from`.
    pub hands: Vec<Stretch>,
    /// The tick.
    pub tick: u64,
    /// The level it is in, as the kept levels are counted. None in a game with no level.
    pub level: Option<usize>,
    /// Where the player was.
    pub at: [f32; 3],
}

/// A place the player was at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptPlace {
    /// The level it is in.
    pub level: String,
    /// Where.
    pub at: [f32; 3],
    /// The tick.
    pub tick: u64,
    /// The moment.
    pub node: usize,
}

/// A value one of the game's words took.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptWord {
    /// The word.
    pub word: String,
    /// The value.
    pub value: String,
    /// The tick.
    pub tick: u64,
    /// The moment.
    pub node: usize,
}

/// What is otherwise than an earlier search of another version had it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Since {
    /// The version of the earlier search.
    pub version: String,
    /// Why only what was found wrong is compared, where the two searches are not of one world.
    /// Nothing is then said of places and words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_findings: Option<String>,
    /// Parts of the level the player got to then, and not now, even by the way it went then.
    pub lost: Vec<Lost>,
    /// What the game's words came to then and not now.
    pub gone: Vec<Gone>,
    /// What they come to now and did not then.
    pub come: Vec<Milestone>,
    /// Findings of the earlier search that this one does not have.
    pub mended: Vec<String>,
}

impl Since {
    /// Whether the search got everywhere the earlier one did.
    #[must_use]
    pub const fn is_whole(&self) -> bool {
        self.lost.is_empty() && self.gone.is_empty() && self.only_findings.is_none()
    }
}

/// A part of the level that was within reach.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lost {
    /// The level it is in.
    pub level: String,
    /// Its middle.
    pub at: [f32; 3],
    /// How many places it is large.
    pub places: usize,
    /// The tick the earlier search was first there.
    pub tick: u64,
    /// Where and when the way of the earlier search goes otherwise in this version. Without that,
    /// this search only did not get there again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<([f32; 3], u64)>,
    /// The hands of the earlier search in this version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording: Option<std::path::PathBuf>,
}

/// A value that a word took and no longer does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gone {
    /// The word.
    pub word: String,
    /// The value.
    pub value: String,
    /// The tick the earlier search first had it at.
    pub tick: u64,
    /// See [`Lost::parts`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<([f32; 3], u64)>,
    /// The hands of the earlier search in this version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording: Option<std::path::PathBuf>,
}

/// A level as one search knows it: where it lies, and where in it a player stood.
#[derive(Clone, Debug)]
pub struct Stood {
    /// The level.
    pub level: KeptLevel,
    /// The places.
    pub places: Vec<[f32; 3]>,
}

/// Which level of now each level of before is, and how far what is in it moved.
///
/// A level is known by its size, so one that an edit made longer has another name. It is then the
/// one of the new names where a player stands in the same places. A row or a column added before
/// the others moves all of them, by as much as one end of the level moved.
#[must_use]
pub fn same_levels(before: &[Stood], now: &[Stood], reach: f32) -> Vec<Option<(usize, [f32; 3])>> {
    let named = |name: &str| now.iter().position(|now| now.level.name == name);
    let mut found: Vec<_> = before
        .iter()
        .map(|before| named(&before.level.name).map(|now| (now, [0.0; 3])))
        .collect();
    let mut order: Vec<_> = (0..before.len()).filter(|&i| found[i].is_none()).collect();
    order.sort_by_key(|&index| std::cmp::Reverse(before[index].places.len()));
    for index in order {
        let old = &before[index];
        let free = (0..now.len()).filter(|now| found.iter().flatten().all(|(is, _)| is != now));
        let likeness = |&new: &usize| {
            let (moved, same) = moved(old, &now[new], reach);
            // As many of the places as both could share.
            let could = old.places.len().min(now[new].places.len());
            (same * 2 > could).then_some((new, moved, same))
        };
        let best = free.collect::<Vec<_>>();
        let best = best.iter().filter_map(likeness).rev().max_by_key(|b| b.2);
        found[index] = best.map(|(new, moved, _)| (new, moved));
    }
    found
}

/// How far a level moved for the most of its places to be in the other, and how many are.
fn moved(before: &Stood, now: &Stood, reach: f32) -> ([f32; 3], usize) {
    let grid = Grid::of(&now.places, reach);
    let ways = |axis: usize| {
        let low = now.level.min[axis] - before.level.min[axis];
        let high = now.level.max[axis] - before.level.max[axis];
        let mut ways = vec![0.0, low, high, low.midpoint(high)];
        ways.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
        ways.dedup();
        ways
    };
    // Some from everywhere say as much as all.
    let every = before.places.len().div_ceil(500).max(1);
    let mut best = ([0.0; 3], 0);
    for x in ways(0) {
        for y in ways(1) {
            for z in ways(2) {
                let by = [x, y, z];
                let there = |at: &&[f32; 3]| grid.near(&now.places, shifted(**at, by), reach);
                let same = before.places.iter().step_by(every).filter(there).count();
                // The first of two that are as good moves it least.
                if same > best.1 {
                    best = (by, same);
                }
            }
        }
    }
    (best.0, best.1 * every)
}

/// A place moved by so much.
#[must_use]
pub fn shifted(at: [f32; 3], by: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|axis| at[axis] + by[axis])
}

/// Which of `before` have none of `now` within `reach`.
#[must_use]
pub fn missing(before: &[[f32; 3]], now: &[[f32; 3]], reach: f32) -> Vec<usize> {
    let grid = Grid::of(now, reach);
    let gone = before.iter().enumerate();
    gone.filter(|(_, at)| !grid.near(now, **at, reach))
        .map(|(index, _)| index)
        .collect()
}

/// Put points together that are within `reach` of one another, directly or by others. The largest
/// group first.
#[must_use]
pub fn clusters(points: &[[f32; 3]], reach: f32) -> Vec<Vec<usize>> {
    let grid = Grid::of(points, reach);
    let mut taken = vec![false; points.len()];
    let mut groups = Vec::new();
    for start in 0..points.len() {
        if std::mem::replace(&mut taken[start], true) {
            continue;
        }
        let (mut group, mut next) = (vec![start], 0);
        while let Some(&at) = group.get(next) {
            next += 1;
            for near in grid.around(points[at]) {
                if !taken[near] && distance(points[at], points[near]) <= reach {
                    taken[near] = true;
                    group.push(near);
                }
            }
        }
        group.sort_unstable();
        groups.push(group);
    }
    groups.sort_by_key(|group| (std::cmp::Reverse(group.len()), group[0]));
    groups
}

/// Points by the cube they are in, for asking what is near.
struct Grid(HashMap<[i64; 3], Vec<usize>>, f32);

impl Grid {
    fn of(points: &[[f32; 3]], cell: f32) -> Self {
        let mut grid = Self(HashMap::new(), cell.max(f32::MIN_POSITIVE));
        for (index, point) in points.iter().enumerate() {
            grid.0.entry(grid.key(*point)).or_default().push(index);
        }
        grid
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "a conversion that does not fit stops at the largest number, which is a cell too"
    )]
    fn key(&self, point: [f32; 3]) -> [i64; 3] {
        point.map(|axis| (axis / self.1).floor() as i64)
    }

    fn around(&self, point: [f32; 3]) -> Vec<usize> {
        let key = self.key(point);
        let mut near = Vec::new();
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    let key = [
                        key[0].saturating_add(x),
                        key[1].saturating_add(y),
                        key[2].saturating_add(z),
                    ];
                    near.extend(self.0.get(&key).into_iter().flatten());
                }
            }
        }
        near.sort_unstable();
        near
    }

    fn near(&self, points: &[[f32; 3]], at: [f32; 3], reach: f32) -> bool {
        let mut around = self.around(at).into_iter();
        around.any(|near| distance(points[near], at) <= reach)
    }
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let across = [0, 1, 2].map(|axis| (a[axis] - b[axis]).powi(2));
    across.iter().sum::<f32>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::{KeptLevel, Stood, clusters, missing, same_levels};

    #[test]
    fn what_is_missing_is_told_as_the_parts_it_makes() {
        let before: Vec<_> = [0.0, 1.0, 2.0, 10.0, 11.0, 30.0]
            .map(|x| [x, 0.0, 0.0])
            .into();
        let now = [[0.2, 0.0, 0.0], [1.4, 0.0, 0.0], [2.0, 0.0, 0.0]];
        let gone = missing(&before, &now, 1.0);
        assert_eq!(gone, [3, 4, 5]);
        let gone: Vec<_> = gone.iter().map(|&index| before[index]).collect();
        assert_eq!(clusters(&gone, 1.5), [vec![0, 1], vec![2]]);
        assert_eq!(missing(&before, &before, 0.1), [0_usize; 0]);
        assert_eq!(clusters(&[], 1.0).len(), 0);
    }

    /// A level of stairs that begins at `left` and is this wide, whose first `skip` columns are new.
    fn stairs(left: f32, columns: u8, skip: u8) -> Stood {
        let stands = |column: u8| {
            let step = f32::from((column - skip) / 3 % 4);
            [left + f32::from(column) + 0.5, step, 0.0]
        };
        Stood {
            level: KeptLevel {
                name: format!("{columns} by 9"),
                min: [left, 0.0, 0.0],
                max: [left + f32::from(columns), 9.0, 0.0],
            },
            places: (skip..columns).map(stands).collect(),
        }
    }

    #[test]
    fn a_level_that_grew_is_the_same_level_wherever_it_grew() {
        let before = [stairs(0.0, 30, 0), stairs(0.0, 12, 0)];
        let is = |now: &[Stood]| same_levels(&before, now, 0.8);
        let stays = Some((0, [0.0; 3]));
        assert_eq!(is(&before), [stays, Some((1, [0.0; 3]))]);
        // A column at the end moves nothing. Three before the first move all of it.
        assert_eq!(is(&[stairs(0.0, 31, 0)]), [stays, None]);
        assert_eq!(is(&[stairs(0.0, 33, 3)])[0], Some((0, [3.0, 0.0, 0.0])));
        // A level whose middle is at zero grows to both sides.
        let middle = [stairs(-15.0, 30, 0)];
        let grown = [stairs(-16.0, 32, 0)];
        assert_eq!(
            same_levels(&middle, &grown, 0.8),
            [Some((0, [-1.0, 0.0, 0.0]))]
        );
        // Where a player stands in other places it is another level.
        let mut other = stairs(0.0, 40, 0);
        for place in &mut other.places {
            place[1] += 30.0;
        }
        assert_eq!(is(&[other]), [None, None]);
    }
}
