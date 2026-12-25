//! Triangles that are wound against their neighbours, as a face that was flipped by hand is.

use glam::Vec3;

use super::surface::{Edges, HOLDS, SHEET_RIM, Surface};

/// A piece of surface whose triangles face two ways. Two that share an edge and face one way go along
/// it against each other.
pub(super) struct Turned {
    /// Its triangles that face the way of the first one, and those that face the other way.
    pub(super) sides: [Vec<u32>; 2],
    /// Which of the two face into it, when it is closed enough to have an inside.
    pub(super) inwards: Option<usize>,
}

/// Two triangles that go along one edge in one way lie on each other when they face the same way as
/// nearly as this, as a cosine: 25 degrees. One that is turned over beside the other faces away.
const COVERS: f32 = 0.9;
/// No triangle.
const NONE: u32 = u32::MAX;

/// Every piece of `surface` that does not face one way all over. Pieces are joined where an edge has
/// two triangles.
pub(super) fn mixed(surface: &Surface, edges: &Edges) -> Vec<Turned> {
    let starts = |(triangle, corner): (u32, u8)| {
        surface.triangles[triangle as usize].points[usize::from(corner)]
    };
    let against = |at: &[(u32, u8)]| starts(at[0]) == starts(at[1]);
    let faces = |(own, _): (u32, u8)| surface.triangles[own as usize].out.normalize_or_zero();
    // One coat of a model lies on another with its rim at the same place, and does not go on from it.
    let covers = |at: &[(u32, u8)]| against(at) && faces(at[0]).dot(faces(at[1])) > COVERS;
    if !edges
        .values()
        .any(|at| at.len() == 2 && against(at) && !covers(at))
    {
        return Vec::new();
    }
    // The triangle at each side of another, and whether they face two ways.
    let mut beside = vec![[(NONE, false); 3]; surface.triangles.len()];
    for at in edges.values().filter(|at| at.len() == 2 && !covers(at)) {
        let turns = against(at);
        for (own, other) in [(at[0], at[1]), (at[1], at[0])] {
            beside[own.0 as usize][usize::from(own.1)] = (other.0, turns);
        }
    }
    let mut side = vec![None; beside.len()];
    let mut mixed = Vec::new();
    for first in 0..beside.len() {
        if side[first].is_some() {
            continue;
        }
        side[first] = Some(0_usize);
        let mut sides = [Vec::new(), Vec::new()];
        let mut open = vec![u32::try_from(first).unwrap_or(NONE)];
        while let Some(own) = open.pop() {
            let here = side[own as usize].unwrap_or(0);
            sides[here].push(own);
            for (other, turns) in beside[own as usize] {
                if other != NONE && side[other as usize].is_none() {
                    side[other as usize] = Some(if turns { 1 - here } else { here });
                    open.push(other);
                }
            }
        }
        if !sides[1].is_empty() {
            let inwards = inwards(surface, &beside, &sides);
            mixed.push(Turned { sides, inwards });
        }
    }
    mixed
}

/// Which side of a piece faces into what it holds, or none for one that is open like a sheet.
fn inwards(surface: &Surface, beside: &[[(u32, bool); 3]], sides: &[Vec<u32>; 2]) -> Option<usize> {
    let triangles = || {
        let of = |side: usize, sign: f32| sides[side].iter().map(move |own| (*own, sign));
        of(0, 1.0).chain(of(1, -1.0))
    };
    let corners = || triangles().flat_map(|(own, _)| surface.triangles[own as usize].corners);
    let low = corners().fold(Vec3::INFINITY, Vec3::min);
    let high = corners().fold(Vec3::NEG_INFINITY, Vec3::max);
    let middle = low.midpoint(high);
    let (mut area, mut volume, mut rim) = (0.0_f32, 0.0_f32, 0.0_f32);
    for (own, sign) in triangles() {
        let triangle = &surface.triangles[own as usize];
        area += triangle.area();
        volume += sign * (triangle.corners[0] - middle).dot(triangle.out) / 6.0;
        for (corner, (other, _)) in (0..).zip(beside[own as usize]) {
            if other == NONE {
                rim += surface
                    .end((own, corner), 0)
                    .distance(surface.end((own, corner), 1));
            }
        }
    }
    let held = volume / area.powf(1.5).max(f32::MIN_POSITIVE);
    let is_open = held.abs() < HOLDS || rim * rim > SHEET_RIM * area;
    // The first side faces out when the piece holds something once all of it faces that way.
    (!is_open).then_some(usize::from(held > 0.0))
}
