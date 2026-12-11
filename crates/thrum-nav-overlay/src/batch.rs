//! The overlay geometry as the bytes the pass draws: polygon fans, line and marker instances, and the
//! tile grid. Built on the feed's caller thread, only for a part that changed.

use std::collections::HashSet;

use bytemuck::{Pod, Zeroable};
use thrum_nav::{OverlayPolygon, OverlayTile, OverlayTileState};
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
    /// Mesh: fill vertices, outline instances, portal instances. Path: segments, markers, unused.
    pub(crate) counts: [u32; 3],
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

/// Polygons as triangle fans with their outlines, then the portals.
pub(crate) fn mesh(
    polygons: &[OverlayPolygon],
    portals: &[[Vector3; 2]],
    style: &OverlayStyle,
) -> Payload {
    let mut fills = Vec::new();
    let mut lines = Vec::new();
    let mut edges = HashSet::new();
    let outline = rgba(style.outline);
    let outline_widths = widths(style.outline_half_px, 0.0);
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
            if let (Some(a), Some(b)) = (point(a, style.line_lift_m), point(b, style.line_lift_m)) {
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
    lines.extend(portals.iter().filter_map(|&[a, b]| {
        Some(LineInstance {
            a: point(a, style.line_lift_m + 0.005)?,
            colour: portal,
            b: point(b, style.line_lift_m + 0.005)?,
            widths: portal_widths,
        })
    }));
    let count = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
    let counts = [
        count(fills.len()),
        count(outlines),
        count(lines.len() - outlines),
    ];
    let mut bytes = Vec::with_capacity(
        fills.len() * size_of::<FillVertex>() + lines.len() * size_of::<LineInstance>(),
    );
    bytes.extend_from_slice(bytemuck::cast_slice(&fills));
    bytes.extend_from_slice(bytemuck::cast_slice(&lines));
    Payload { bytes, counts }
}

/// The path's ribbon segments, then a marker at each corner; the ends' markers are larger.
pub(crate) fn path(corners: &[Vector3], style: &OverlayStyle) -> Payload {
    let points: Vec<[f32; 3]> = corners
        .iter()
        .filter_map(|&corner| point(corner, style.path_lift_m))
        .collect();
    let ribbon = rgba(style.path);
    let ribbon_widths = widths(style.path_half_px, style.path_half_m);
    let mut instances: Vec<LineInstance> = points
        .windows(2)
        .filter(|pair| pair[0].map(f32::to_bits) != pair[1].map(f32::to_bits))
        .map(|pair| LineInstance {
            a: pair[0],
            colour: ribbon,
            b: pair[1],
            widths: ribbon_widths,
        })
        .collect();
    let segments = instances.len();
    let corner = rgba(style.corner);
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
    let count = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
    Payload {
        bytes: bytemuck::cast_slice(&instances).to_vec(),
        counts: [count(segments), count(instances.len() - segments), 0],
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
        counts: [0; 3],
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
        counts: [count[0].saturating_mul(count[1]), 0, 0],
    }
}

#[cfg(test)]
pub(crate) mod tests;
