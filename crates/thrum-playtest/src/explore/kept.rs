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
    /// The seed it was made with.
    pub seed: u64,
    /// The settings that differed from the game's own.
    pub settings: Settings,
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

/// Something found wrong, by what does not change from one search to the next.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptFault {
    /// What it is, in words without numbers.
    pub what: String,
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
    /// Parts of the level the player got to then, and not now, even by the way it went then.
    pub lost: Vec<Lost>,
    /// What the game's words came to then and not now.
    pub gone: Vec<Milestone>,
    /// What they come to now and did not then.
    pub come: Vec<Milestone>,
    /// Findings of the earlier search that this one does not have.
    pub mended: Vec<String>,
}

impl Since {
    /// Whether nothing the earlier search had is missing.
    #[must_use]
    pub const fn is_whole(&self) -> bool {
        self.lost.is_empty() && self.gone.is_empty()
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
    /// Where and when the way of the earlier search goes otherwise in this version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<([f32; 3], u64)>,
    /// The hands of the earlier search in this version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording: Option<std::path::PathBuf>,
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
    use super::{clusters, missing};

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
}
