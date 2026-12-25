//! Looking for what lies round a place among many shells: which of them hold it, and which lie where
//! another does.

use std::collections::HashMap;

use glam::Vec3;

use super::surface::{Shell, Triangle, whole};

/// Off the axes, so that a ray does not run along the faces of a box.
const WAY: Vec3 = Vec3::new(0.137, 0.951, 0.277);
/// How many triangles a leaf has at most.
const LEAF: usize = 4;

/// The triangles of the shells that hold something, for rays that all go one way. Seen along it a ray
/// is a point, so a flat tree of boxes finds what it meets.
pub(super) struct Rays {
    /// Two directions across the rays, and the rays' own.
    axes: [Vec3; 3],
    /// Each triangle by its place in the surface, with its shell.
    triangles: Vec<(u32, u32)>,
    boxes: Vec<Flat>,
}

/// A box of the tree as the rays see it. Its first child follows it.
struct Flat {
    low: Vec3,
    high: Vec3,
    /// Where its second child is, or for a leaf where its triangles start.
    next: usize,
    /// How many triangles a leaf has, and zero for a box with children.
    count: usize,
}

impl Rays {
    pub(super) fn new(all: &[Triangle], shells: &[Shell], size: f32) -> Self {
        let along = WAY.normalize();
        let across = along.any_orthonormal_vector();
        let axes = [across, along.cross(across), along];
        let mut own = Vec::new();
        for (index, shell) in (0..).zip(shells) {
            if shell.holds() {
                own.extend(shell.triangles.iter().map(|triangle| (*triangle, index)));
            }
        }
        let mut rays = Self {
            axes,
            triangles: Vec::with_capacity(own.len()),
            boxes: Vec::new(),
        };
        // Turning a corner rounds it, so each box is a little larger than what it holds.
        let round = Vec3::splat(size * 1e-5);
        let mut own: Vec<_> = own
            .into_iter()
            .map(|(triangle, shell)| {
                let corners = all[triangle as usize]
                    .corners
                    .map(|corner| rays.seen(corner));
                let [a, b, c] = corners;
                let (low, high) = (a.min(b).min(c) - round, a.max(b).max(c) + round);
                (low, high, (triangle, shell))
            })
            .collect();
        if !own.is_empty() {
            rays.split(&mut own);
        }
        rays
    }

    /// `at` as the rays see it: across them twice, and along them.
    fn seen(&self, at: Vec3) -> Vec3 {
        Vec3::from(self.axes.map(|axis| axis.dot(at)))
    }

    fn split(&mut self, own: &mut [(Vec3, Vec3, (u32, u32))]) {
        let ends = own.iter().map(|(low, high, _)| (*low, *high));
        let (low, high) = ends
            .reduce(|(a, b), (low, high)| (a.min(low), b.max(high)))
            .unwrap_or_default();
        let here = self.boxes.len();
        self.boxes.push(Flat {
            low,
            high,
            next: self.triangles.len(),
            count: own.len(),
        });
        if own.len() <= LEAF {
            self.triangles.extend(own.iter().map(|(_, _, own)| *own));
            return;
        }
        let wide = high - low;
        let axis = usize::from(wide.y > wide.x);
        let middle = own.len() / 2;
        own.select_nth_unstable_by(middle, |a, b| {
            (a.0[axis] + a.1[axis]).total_cmp(&(b.0[axis] + b.1[axis]))
        });
        let (first, second) = own.split_at_mut(middle);
        self.split(first);
        self.boxes[here].count = 0;
        self.boxes[here].next = self.boxes.len();
        self.split(second);
    }

    /// The shells that hold `at`, whose triangles are among `all`.
    pub(super) fn round(&self, all: &[Triangle], at: Vec3) -> impl Iterator<Item = u32> {
        let seen = self.seen(at);
        // How often the ray goes out of each shell that it meets, less how often it goes in.
        let mut met = Vec::<(u32, i32)>::new();
        let mut open = Vec::new();
        open.extend((!self.boxes.is_empty()).then_some(0));
        while let Some(here) = open.pop() {
            let own = &self.boxes[here];
            let beside = seen.x < own.low.x
                || seen.y < own.low.y
                || seen.x > own.high.x
                || seen.y > own.high.y;
            if beside || seen.z > own.high.z {
                continue;
            }
            if own.count == 0 {
                open.extend([here + 1, own.next]);
                continue;
            }
            for (triangle, shell) in &self.triangles[own.next..own.next + own.count] {
                let crossed = crosses(&all[*triangle as usize], at);
                if crossed == 0 {
                    continue;
                }
                match met.iter_mut().find(|(own, _)| own == shell) {
                    Some((_, times)) => *times += crossed,
                    None => met.push((*shell, crossed)),
                }
            }
        }
        met.into_iter()
            .filter(|(_, times)| *times > 0)
            .map(|(shell, _)| shell)
    }
}

/// One when a ray goes out through a triangle, minus one when it goes in, and zero when it misses.
fn crosses(triangle: &Triangle, from: Vec3) -> i32 {
    let [a, b, c] = triangle.corners;
    let facing = triangle.out.dot(WAY);
    if facing.abs() < 1e-20 {
        return 0;
    }
    let along = (a - from).dot(triangle.out) / facing;
    if along <= 0.0 {
        return 0;
    }
    let at = from + WAY * along;
    let side = |p: Vec3, q: Vec3| (q - p).cross(at - p).dot(triangle.out);
    let (one, two, three) = (side(a, b), side(b, c), side(c, a));
    if one >= 0.0 && two >= 0.0 && three >= 0.0 {
        if facing > 0.0 { 1 } else { -1 }
    } else {
        0
    }
}

/// Every shell by its size and where its box starts, to find the back of a sheet.
pub(super) struct Backs(HashMap<(i64, [i64; 3]), Vec<u32>>);

/// How far the back of a sheet may lie from it, as a share of its size.
const NEAR: f32 = 0.1;

impl Backs {
    pub(super) fn new(shells: &[Shell]) -> Self {
        let mut own = HashMap::<_, Vec<_>>::new();
        for (index, shell) in (0..).zip(shells) {
            let level = level(shell.size());
            own.entry((level, cell(shell.low, level)))
                .or_default()
                .push(index);
        }
        Self(own)
    }

    /// Whether a shell with its face the other way fills the box of `sheet`.
    pub(super) fn has(&self, shells: &[Shell], sheet: &Shell) -> bool {
        let size = sheet.size();
        let near = size * NEAR;
        // Two boxes whose ends are near each other are nearly as large.
        (level(size - 2.0 * near)..=level(size + 2.0 * near)).any(|level| {
            let low = cell(sheet.low - near, level);
            let high = cell(sheet.low + near, level);
            let along = |axis: usize| low[axis]..=high[axis];
            along(0).any(|x| {
                along(1).any(|y| {
                    along(2).any(|z| {
                        let there = self.0.get(&(level, [x, y, z])).into_iter().flatten();
                        there.map(|index| &shells[*index as usize]).any(|other| {
                            other.out.dot(sheet.out)
                                < -0.5 * other.out.length() * sheet.out.length()
                                && other.low.distance(sheet.low) < near
                                && other.high.distance(sheet.high) < near
                        })
                    })
                })
            })
        })
    }
}

/// The power of two that a length is over.
fn level(size: f32) -> i64 {
    whole(size.max(f32::MIN_POSITIVE).log2().floor())
}

/// Which cell of its level a place is in. A cell is as large as the smallest shell of its level.
fn cell(at: Vec3, level: i64) -> [i64; 3] {
    (at / (level as f32).exp2()).floor().to_array().map(whole)
}
