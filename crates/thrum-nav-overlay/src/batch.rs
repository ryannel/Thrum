//! The overlay geometry as the bytes the pass draws: polygon fans, line and marker instances, and the
//! tile grid. Built on the feed's caller thread, only for a part that changed.

use std::collections::HashSet;

use bytemuck::{Pod, Zeroable};
use thrum_nav::{OverlayLink, OverlayLinkState, OverlayPolygon, OverlayTile, OverlayTileState};
use thrum_sim3d::Vector3;

use crate::OverlayStyle;

/// One corner of a filled triangle.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct FillVertex {
    pub(crate) position: [f32; 3],
    /// Straight-alpha linear RGBA, eight bits a channel, red in the low byte.
    pub(crate) colour: u32,
}

/// One line segment or marker, expanded to a screen-facing quad by the vertex shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct LineInstance {
    pub(crate) a: [f32; 3],
    pub(crate) colour: u32,
    /// The other end; a marker's centre is `a` and this is unused.
    pub(crate) b: [f32; 3],
    /// Half width in sixteenths of a pixel in the low half, in millimetres in the high half.
    pub(crate) widths: u32,
}

/// The tile grid's header, ahead of one state word a tile.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub(crate) struct TileHeader {
    /// World x and z of the lowest corner of the grid's first square.
    pub(crate) origin: [f32; 2],
    /// A square's size along x and z.
    pub(crate) size: [f32; 2],
    /// Squares along x and z.
    pub(crate) count: [u32; 2],
    pub(crate) padding: [u32; 2],
}

/// A grid square the geometry did not list.
pub(crate) const TILE_NONE: u32 = 3;
/// The most squares a tile grid holds; a larger range draws no grid.
pub(crate) const MAX_TILE_SQUARES: u64 = 1 << 20;

/// One part's bytes and the ranges in them, in elements.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Payload {
    pub(crate) bytes: Vec<u8>,
    /// Mesh: fill vertices, outline instances, tile-edge instances, portal instances. Path:
    /// segments, markers. Tiles: squares. Solids: vertices. Marks: lines, dots. Unused ranges are zero.
    pub(crate) counts: [u32; 4],
}

impl Payload {
    /// Byte offset of the instances after the fill vertices.
    pub(crate) fn instance_offset(&self) -> u64 {
        u64::from(self.counts[0]) * size_of::<FillVertex>() as u64
    }
}

pub(crate) fn rgba(colour: [f32; 4]) -> u32 {
    let byte = |value: f32| -> u32 {
        // Clamped to 0..=255 before the conversion, so it is exact.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to a byte"
        )]
        let quantized = (value.clamp(0.0, 1.0) * 255.0).round() as u32;
        quantized
    };
    byte(colour[0]) | byte(colour[1]) << 8 | byte(colour[2]) << 16 | byte(colour[3]) << 24
}

pub(crate) fn widths(half_px: f32, half_m: f32) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to sixteen bits"
    )]
    let quantize = |value: f32, scale: f32| (value * scale).round().clamp(0.0, 65_535.0) as u32;
    quantize(half_px, 16.0) | quantize(half_m, 1000.0) << 16
}

fn point(vector: Vector3, lift: f32) -> Option<[f32; 3]> {
    let p = [
        f32::from_bits(vector.x.to_bits()),
        f32::from_bits(vector.y.to_bits()) + lift,
        f32::from_bits(vector.z.to_bits()),
    ];
    p.iter().all(|value| value.is_finite()).then_some(p)
}

fn edge_key(a: Vector3, b: Vector3) -> [u32; 6] {
    let bits = |v: Vector3| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()];
    let (low, high) = if bits(a) <= bits(b) {
        (bits(a), bits(b))
    } else {
        (bits(b), bits(a))
    };
    [low[0], low[1], low[2], high[0], high[1], high[2]]
}

/// The lines of the tile grid in the horizontal plane, for telling a polygon edge that runs along a
/// tile boundary from one inside a tile.
#[derive(Clone, Copy, Debug)]
struct TileLines {
    origin: [f32; 2],
    size: [f32; 2],
    /// How far from a grid line a corner may lie and still be on it.
    tolerance: f32,
}

impl TileLines {
    fn new(tiles: &[OverlayTile]) -> Option<Self> {
        let first = tiles.first()?;
        let float = |value: thrum_core::profile::Number| f32::from_bits(value.to_bits());
        let origin = [float(first.min[0]), float(first.min[1])];
        let size = [
            float(first.max[0]) - origin[0],
            float(first.max[1]) - origin[1],
        ];
        (size.iter().all(|value| value.is_finite() && *value > 0.0)
            && origin.iter().all(|value| value.is_finite()))
        .then(|| Self {
            origin,
            size,
            // Tile corners come from one cell grid; a millimetre a metre absorbs their rounding.
            tolerance: (size[0].min(size[1]) * 1.0e-3).max(1.0e-4),
        })
    }

    fn on_line(&self, value: f32, axis: usize) -> bool {
        let steps = (value - self.origin[axis]) / self.size[axis];
        ((steps - steps.round()) * self.size[axis]).abs() <= self.tolerance
    }

    /// Whether the segment lies along one tile boundary line.
    fn along(&self, a: [f32; 3], b: [f32; 3]) -> bool {
        (self.on_line(a[0], 0) && self.on_line(b[0], 0) && (a[0] - b[0]).abs() <= self.tolerance)
            || (self.on_line(a[2], 1)
                && self.on_line(b[2], 1)
                && (a[2] - b[2]).abs() <= self.tolerance)
    }

    /// The segment's ends in the horizontal plane, snapped to the tolerance and in a fixed order, so
    /// both tiles' copies of a boundary edge share a key whatever their heights.
    fn key(&self, a: [f32; 3], b: [f32; 3]) -> [i64; 4] {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "world coordinates over the tolerance stay far inside i64"
        )]
        let snap = |value: f32| (value / self.tolerance).round() as i64;
        let a = [snap(a[0]), snap(a[2])];
        let b = [snap(b[0]), snap(b[2])];
        let (low, high) = if a <= b { (a, b) } else { (b, a) };
        [low[0], low[1], high[0], high[1]]
    }
}

/// What the tile edges depend on in a tile list: its grid's square size and the grid lines' offset.
/// Lists with one key give the mesh the same tile edges.
pub(crate) fn grid_key(tiles: &[OverlayTile]) -> Option<[u32; 4]> {
    TileLines::new(tiles).map(|grid| {
        // Adding zero folds a negative zero remainder into the positive one.
        let offset = |axis: usize| (grid.origin[axis].rem_euclid(grid.size[axis]) + 0.0).to_bits();
        [
            grid.size[0].to_bits(),
            grid.size[1].to_bits(),
            offset(0),
            offset(1),
        ]
    })
}

/// Polygons as triangle fans with their outlines, then the tile edges, then the portals.
///
/// A polygon edge or portal that runs along a tile boundary is drawn once, as a tile edge in the
/// usable tile colour at mesh height, and not again as an outline or a portal. Tile edges therefore
/// follow the mesh's own heights, and only tiles with a mesh have them.
pub(crate) fn mesh(
    polygons: &[OverlayPolygon],
    portals: &[[Vector3; 2]],
    tiles: &[OverlayTile],
    style: &OverlayStyle,
) -> Payload {
    let grid = TileLines::new(tiles);
    let on_boundary = |a: [f32; 3], b: [f32; 3]| grid.is_some_and(|grid| grid.along(a, b));
    let mut fills = Vec::new();
    let mut lines = Vec::new();
    let mut boundary = Vec::new();
    let mut edges = HashSet::new();
    let mut boundary_edges = HashSet::new();
    let outline = rgba(style.outline);
    let outline_widths = widths(style.outline_half_px, 0.0);
    let tile_colour = rgba(style.tile_usable);
    let tile_widths = widths(style.tile_half_px, 0.0);
    let mut tile_edge = |a: [f32; 3], b: [f32; 3], boundary: &mut Vec<LineInstance>| {
        if let Some(grid) = grid
            && boundary_edges.insert(grid.key(a, b))
        {
            boundary.push(LineInstance {
                a,
                colour: tile_colour,
                b,
                widths: tile_widths,
            });
        }
    };
    for polygon in polygons {
        let corners = &polygon.corners;
        let Some(points) = corners
            .iter()
            .map(|&corner| point(corner, style.mesh_lift_m))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        if points.len() < 3 {
            continue;
        }
        let colour = rgba(style.polygon_colour(polygon));
        for pair in points[1..].windows(2) {
            for position in [points[0], pair[0], pair[1]] {
                fills.push(FillVertex { position, colour });
            }
        }
        for (index, &a) in corners.iter().enumerate() {
            let b = corners[(index + 1) % corners.len()];
            if a == b || !edges.insert(edge_key(a, b)) {
                continue;
            }
            let (Some(a), Some(b)) = (point(a, style.line_lift_m), point(b, style.line_lift_m))
            else {
                continue;
            };
            if on_boundary(a, b) {
                tile_edge(a, b, &mut boundary);
            } else {
                lines.push(LineInstance {
                    a,
                    colour: outline,
                    b,
                    widths: outline_widths,
                });
            }
        }
    }
    let outlines = lines.len();
    let portal = rgba(style.portal);
    let portal_widths = widths(style.portal_half_px, 0.0);
    let mut inner_portals = Vec::new();
    for &[a, b] in portals {
        let (Some(a), Some(b)) = (
            point(a, style.line_lift_m + 0.005),
            point(b, style.line_lift_m + 0.005),
        ) else {
            continue;
        };
        if on_boundary(a, b) {
            // Its polygon edges are the tile edge already; one that is not adds the missing span.
            let lowered = |p: [f32; 3]| [p[0], p[1] - 0.005, p[2]];
            tile_edge(lowered(a), lowered(b), &mut boundary);
        } else {
            inner_portals.push(LineInstance {
                a,
                colour: portal,
                b,
                widths: portal_widths,
            });
        }
    }
    let tile_edges = boundary.len();
    lines.append(&mut boundary);
    let portal_count = inner_portals.len();
    lines.append(&mut inner_portals);
    let count = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
    let counts = [
        count(fills.len()),
        count(outlines),
        count(tile_edges),
        count(portal_count),
    ];
    let mut bytes = Vec::with_capacity(
        fills.len() * size_of::<FillVertex>() + lines.len() * size_of::<LineInstance>(),
    );
    bytes.extend_from_slice(bytemuck::cast_slice(&fills));
    bytes.extend_from_slice(bytemuck::cast_slice(&lines));
    Payload { bytes, counts }
}

/// Sample a lip-clearing quadratic Bezier arc between two lifted link endpoints.
/// For flat links (`a.y == b.y`) this reduces to a symmetric parabola of height
/// `clearance`; for vertical links it arches above `a.y.max(b.y)` so the curve
/// and its directional chevrons clear solid ledges and platform walls.
fn sample_link_arc(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    let horiz = (dx * dx + dz * dz).sqrt();
    let clearance = (horiz * 0.24).clamp(0.55, 2.2);
    let peak_y = a[1].max(b[1]) + 2.0 * clearance + 0.5 * dy.abs();
    let mid = [f32::midpoint(a[0], b[0]), peak_y, f32::midpoint(a[2], b[2])];
    let u = 1.0 - t;
    let w0 = u * u;
    let w1 = 2.0 * u * t;
    let w2 = t * t;
    [
        w0 * a[0] + w1 * mid[0] + w2 * b[0],
        w0 * a[1] + w1 * mid[1] + w2 * b[1],
        w0 * a[2] + w1 * mid[2] + w2 * b[2],
    ]
}

fn points_close(a: [f32; 3], b: [f32; 3]) -> bool {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz <= 0.15 * 0.15
}

/// The paths' ribbon segments and nav link arcs/arrows, then markers at each
/// path corner and nav link end.
pub(crate) fn paths(
    paths: &[Vec<Vector3>],
    links: &[OverlayLink],
    style: &OverlayStyle,
) -> Payload {
    let paths: Vec<Vec<[f32; 3]>> = paths
        .iter()
        .map(|corners| {
            let points = corners.iter();
            points
                .filter_map(|&corner| point(corner, style.path_lift_m))
                .collect()
        })
        .collect();
    let corners: usize = paths.iter().map(Vec::len).sum();
    let lifted_links: Vec<([f32; 3], [f32; 3], &OverlayLink)> = links
        .iter()
        .filter_map(|link| {
            let a = point(link.start, style.path_lift_m)?;
            let b = point(link.end, style.path_lift_m)?;
            Some((a, b, link))
        })
        .collect();
    let ribbon = rgba(style.path);
    let ribbon_widths = widths(style.path_half_px, style.path_half_m);
    let mut instances: Vec<LineInstance> = Vec::with_capacity(corners * 2 + links.len() * 20);
    let arc_steps = 12usize;
    for pair in paths.iter().flat_map(|points| points.windows(2)) {
        if pair[0].map(f32::to_bits) == pair[1].map(f32::to_bits) {
            continue;
        }
        let is_link_leg = lifted_links.iter().any(|&(a, b, _)| {
            (points_close(pair[0], a) && points_close(pair[1], b))
                || (points_close(pair[0], b) && points_close(pair[1], a))
        });
        if is_link_leg {
            let sample = |t: f32| {
                let mut p = sample_link_arc(pair[0], pair[1], t);
                p[1] += 0.04;
                p
            };
            for step in 0..arc_steps {
                let t0 = step as f32 / arc_steps as f32;
                let t1 = (step + 1) as f32 / arc_steps as f32;
                instances.push(LineInstance {
                    a: sample(t0),
                    colour: ribbon,
                    b: sample(t1),
                    widths: ribbon_widths,
                });
            }
        } else {
            instances.push(LineInstance {
                a: pair[0],
                colour: ribbon,
                b: pair[1],
                widths: ribbon_widths,
            });
        }
    }
    let mut link_markers: Vec<LineInstance> = Vec::with_capacity(links.len() * 2);
    let link_widths = widths(style.link_half_px, style.link_half_m);
    let end_widths = widths(style.link_end_px, style.link_end_m);
    for &(a, b, link) in &lifted_links {
        let colour = rgba(match link.state {
            OverlayLinkState::Usable => style.link_usable,
            OverlayLinkState::Closed => style.link_closed,
            OverlayLinkState::WaitingForTile => style.link_waiting,
            OverlayLinkState::Unattached(_) => style.link_unattached,
        });
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let dz = b[2] - a[2];
        let horiz = (dx * dx + dz * dz).sqrt();
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if dist < 1e-4 {
            continue;
        }
        let sample = |t: f32| -> [f32; 3] { sample_link_arc(a, b, t) };
        for step in 0..arc_steps {
            let t0 = step as f32 / arc_steps as f32;
            let t1 = (step + 1) as f32 / arc_steps as f32;
            instances.push(LineInstance {
                a: sample(t0),
                colour,
                b: sample(t1),
                widths: link_widths,
            });
        }
        // Perpendicular horizontal axis for chevron arrowheads.
        let (side_x, side_z) = if horiz > 1e-3 {
            (-dz / horiz, dx / horiz)
        } else {
            (1.0, 0.0)
        };
        let mut push_chevron = |t: f32, forward: bool| {
            let tip = sample(t);
            let dt = if forward { -0.08 } else { 0.08 };
            let back = sample((t + dt).clamp(0.0, 1.0));
            let tx = tip[0] - back[0];
            let ty = tip[1] - back[1];
            let tz = tip[2] - back[2];
            let len = (tx * tx + ty * ty + tz * tz).sqrt().max(1e-4);
            let barb = 0.55_f32;
            let back_len = 0.65_f32;
            let base = [
                tip[0] - (tx / len) * back_len,
                tip[1] - (ty / len) * back_len,
                tip[2] - (tz / len) * back_len,
            ];
            for sign in [-1.0_f32, 1.0_f32] {
                let wing = [
                    base[0] + side_x * barb * sign,
                    base[1],
                    base[2] + side_z * barb * sign,
                ];
                instances.push(LineInstance {
                    a: tip,
                    colour,
                    b: wing,
                    widths: link_widths,
                });
            }
        };
        // Forward arrowhead(s): two chevrons on one-way links so direction is unmistakable;
        // opposing chevrons at both ends on two-way links.
        push_chevron(0.78, true);
        if link.bidirectional {
            push_chevron(0.22, false);
        } else {
            push_chevron(0.48, true);
        }
        // Closed link: draw an X cross at the midpoint of the arc.
        if link.state == OverlayLinkState::Closed {
            let mid = sample(0.5);
            let arm = 0.6_f32;
            let dir_x = if horiz > 1e-3 { dx / horiz } else { 0.0 };
            let dir_z = if horiz > 1e-3 { dz / horiz } else { 1.0 };
            for (sx, sz) in [(1.0_f32, 1.0_f32), (1.0_f32, -1.0_f32)] {
                let off = [
                    (dir_x * sx + side_x * sz) * arm,
                    arm * 0.5,
                    (dir_z * sx + side_z * sz) * arm,
                ];
                instances.push(LineInstance {
                    a: [mid[0] - off[0], mid[1] - off[1], mid[2] - off[2]],
                    colour,
                    b: [mid[0] + off[0], mid[1] + off[1], mid[2] + off[2]],
                    widths: link_widths,
                });
            }
        }
        link_markers.push(LineInstance {
            a,
            colour,
            b: a,
            widths: end_widths,
        });
        link_markers.push(LineInstance {
            a: b,
            colour,
            b,
            widths: end_widths,
        });
    }
    let segments = instances.len();
    let corner = rgba(style.corner);
    for points in &paths {
        let last = points.len().saturating_sub(1);
        instances.extend(points.iter().enumerate().map(|(index, &a)| {
            let scale = if index == 0 || index == last {
                1.4
            } else {
                1.0
            };
            LineInstance {
                a,
                colour: corner,
                b: a,
                widths: widths(style.corner_px * scale, style.corner_m * scale),
            }
        }));
    }
    instances.extend(link_markers);
    let count = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
    Payload {
        bytes: bytemuck::cast_slice(&instances).to_vec(),
        counts: [count(segments), count(instances.len() - segments), 0, 0],
    }
}

/// The state word the shader reads for a tile.
pub(crate) fn tile_state(state: OverlayTileState) -> u32 {
    match state {
        OverlayTileState::Usable => 0,
        OverlayTileState::Queued => 1,
        OverlayTileState::Absent => 2,
    }
}

/// The tiles as a dense grid over their range: a header, then a state word a square, in rows along x.
/// A square the list does not hold reads [`TILE_NONE`]. An empty list, a list whose squares differ in
/// size, or a range larger than [`MAX_TILE_SQUARES`] gives an empty grid.
pub(crate) fn tiles(tiles: &[OverlayTile]) -> Payload {
    let header_only = |header: TileHeader| Payload {
        bytes: bytemuck::bytes_of(&header).to_vec(),
        counts: [0; 4],
    };
    let Some(first) = tiles.first() else {
        return header_only(TileHeader::default());
    };
    let float = |value: thrum_core::profile::Number| f32::from_bits(value.to_bits());
    let size = [
        float(first.max[0]) - float(first.min[0]),
        float(first.max[1]) - float(first.min[1]),
    ];
    let low = tiles.iter().fold(first.coord, |low, tile| {
        [low[0].min(tile.coord[0]), low[1].min(tile.coord[1])]
    });
    let high = tiles.iter().fold(first.coord, |high, tile| {
        [high[0].max(tile.coord[0]), high[1].max(tile.coord[1])]
    });
    let span = |axis: usize| u64::from(high[axis].abs_diff(low[axis])) + 1;
    let same_size = tiles.iter().all(|tile| {
        // Exactly: tiles of one level share one size, and the grid is built from it.
        (0..2).all(|axis| {
            (float(tile.max[axis]) - float(tile.min[axis])).to_bits() == size[axis].to_bits()
        })
    });
    if !(size[0] > 0.0 && size[1] > 0.0 && same_size) || span(0) * span(1) > MAX_TILE_SQUARES {
        return header_only(TileHeader::default());
    }
    let count = [span(0), span(1)].map(|value| u32::try_from(value).unwrap_or(u32::MAX));
    // The first tile's own corner, stepped back to the low corner of the range.
    let steps = |axis: usize| {
        let delta = first.coord[axis].abs_diff(low[axis]);
        f32::from(u16::try_from(delta).unwrap_or(u16::MAX))
    };
    let header = TileHeader {
        origin: [
            float(first.min[0]) - steps(0) * size[0],
            float(first.min[1]) - steps(1) * size[1],
        ],
        size,
        count,
        padding: [0; 2],
    };
    let mut states = vec![TILE_NONE; usize::try_from(span(0) * span(1)).unwrap_or(0)];
    for tile in tiles {
        let x = u64::from(tile.coord[0].abs_diff(low[0]));
        let z = u64::from(tile.coord[1].abs_diff(low[1]));
        if let Some(slot) = usize::try_from(z * span(0) + x)
            .ok()
            .and_then(|index| states.get_mut(index))
        {
            *slot = tile_state(tile.state);
        }
    }
    let mut bytes = bytemuck::bytes_of(&header).to_vec();
    bytes.extend_from_slice(bytemuck::cast_slice(&states));
    Payload {
        bytes,
        counts: [count[0].saturating_mul(count[1]), 0, 0, 0],
    }
}

#[cfg(test)]
pub(crate) mod tests;
