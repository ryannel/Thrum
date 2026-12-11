use thrum_core::profile::Number;
use thrum_nav::{OverlayPolygon, OverlayTile, OverlayTileState, PolyRef};
use thrum_sim3d::Vector3;

use super::{FillVertex, LineInstance, TILE_NONE, TileHeader, mesh, path, rgba, tiles, widths};
use crate::OverlayStyle;

pub(crate) fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(Number::literal(x), Number::literal(y), Number::literal(z))
}

pub(crate) fn polygon(index: u16, corners: &[[f32; 3]]) -> OverlayPolygon {
    OverlayPolygon {
        poly: PolyRef {
            tile: [0, 0],
            poly: index,
        },
        corners: corners.iter().map(|&[x, y, z]| v(x, y, z)).collect(),
        area: 0,
        gate: None,
    }
}

pub(crate) fn tile(coord: [i32; 2], size: f32, state: OverlayTileState) -> OverlayTile {
    let corner =
        |axis: usize| Number::literal(f32::from(i16::try_from(coord[axis]).unwrap()) * size);
    let far =
        |axis: usize| Number::literal(f32::from(i16::try_from(coord[axis] + 1).unwrap()) * size);
    OverlayTile {
        coord,
        min: [corner(0), corner(1)],
        max: [far(0), far(1)],
        state,
    }
}

fn fills(payload: &super::Payload) -> &[FillVertex] {
    let end = usize::try_from(payload.instance_offset()).unwrap();
    bytemuck::cast_slice(&payload.bytes[..end])
}

fn instances(payload: &super::Payload, offset: u64) -> &[LineInstance] {
    bytemuck::cast_slice(&payload.bytes[usize::try_from(offset).unwrap()..])
}

#[test]
fn a_polygon_is_a_fan_of_lifted_triangles_from_its_first_corner() {
    let style = OverlayStyle::default();
    let pentagon = polygon(
        0,
        &[
            [0.0, 1.0, 0.0],
            [2.0, 1.0, 0.0],
            [3.0, 1.5, 2.0],
            [1.0, 2.0, 3.0],
            [-1.0, 1.5, 2.0],
        ],
    );
    let payload = mesh(&[pentagon], &[], &style);
    let vertices = fills(&payload);
    assert_eq!(payload.counts[0], 9, "three triangles");
    assert_eq!(vertices.len(), 9);
    let lifted = |x: f32, y: f32, z: f32| [x, y + style.mesh_lift_m, z];
    for (triangle, (b, c)) in vertices.chunks(3).zip([
        (lifted(2.0, 1.0, 0.0), lifted(3.0, 1.5, 2.0)),
        (lifted(3.0, 1.5, 2.0), lifted(1.0, 2.0, 3.0)),
        (lifted(1.0, 2.0, 3.0), lifted(-1.0, 1.5, 2.0)),
    ]) {
        assert_eq!(triangle[0].position, lifted(0.0, 1.0, 0.0));
        assert_eq!([triangle[1].position, triangle[2].position], [b, c]);
    }
    let colour = rgba(style.polygon_colour(&polygon(0, &[])));
    assert!(vertices.iter().all(|vertex| vertex.colour == colour));
}

#[test]
fn degenerate_and_non_finite_polygons_draw_nothing() {
    let style = OverlayStyle::default();
    let payload = mesh(
        &[
            polygon(0, &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]),
            polygon(1, &[[0.0, 0.0, 0.0], [f32::NAN, 0.0, 0.0], [0.0, 0.0, 1.0]]),
        ],
        &[],
        &style,
    );
    assert_eq!(payload.counts, [0, 0, 0]);
    assert_eq!(payload.bytes.len(), 0);
}

#[test]
fn a_shared_edge_is_outlined_once_and_portals_follow_in_their_own_colour() {
    let style = OverlayStyle::default();
    let left = polygon(
        0,
        &[
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
        ],
    );
    // The shared edge runs the other way round the second square.
    let right = polygon(
        1,
        &[
            [1.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
        ],
    );
    let portal = [v(1.0, 0.0, 0.0), v(1.0, 0.0, 1.0)];
    let payload = mesh(&[left, right], &[portal], &style);
    assert_eq!(payload.counts, [12, 7, 1]);
    let lines = instances(&payload, payload.instance_offset());
    assert_eq!(lines.len(), 8);
    assert!(lines[..7].iter().all(|line| {
        line.colour == rgba(style.outline) && line.widths == widths(style.outline_half_px, 0.0)
    }));
    let portal = lines[7];
    assert_eq!(portal.colour, rgba(style.portal));
    assert_ne!(
        portal.colour,
        rgba(style.outline),
        "portals read apart from outlines"
    );
    assert!(
        portal.a[1] > lines[0].a[1],
        "portals sit over the outline they cover"
    );
    assert!(
        lines[0].a[1] > fills(&payload)[0].position[1],
        "lines sit over the fill"
    );
}

#[test]
fn a_path_is_a_ribbon_with_a_marker_at_each_corner_and_larger_ends() {
    let style = OverlayStyle::default();
    let corners = [
        v(0.0, 0.0, 0.0),
        v(4.0, 0.0, 0.0),
        v(4.0, 0.0, 0.0),
        v(4.0, 1.0, 6.0),
    ];
    let payload = path(&corners, &style);
    assert_eq!(
        payload.counts,
        [2, 4, 0],
        "the repeated corner gives no segment"
    );
    let all = instances(&payload, 0);
    let ribbon = widths(style.path_half_px, style.path_half_m);
    assert!(all[..2].iter().all(|segment| segment.widths == ribbon));
    assert_eq!(all[1].a, [4.0, style.path_lift_m, 0.0]);
    assert_eq!(all[1].b, [4.0, 1.0 + style.path_lift_m, 6.0]);
    let markers = &all[2..];
    assert!(markers.iter().all(
        |marker| marker.a.map(f32::to_bits) == marker.b.map(f32::to_bits)
            && marker.colour == rgba(style.corner)
    ));
    let radius = |marker: &LineInstance| marker.widths & 0xffff;
    assert!(radius(&markers[0]) > radius(&markers[1]));
    assert_eq!(radius(&markers[0]), radius(&markers[3]));
    assert_eq!(path(&[], &style).counts, [0, 0, 0]);
}

#[test]
fn widths_and_colours_pack_as_the_shader_reads_them() {
    assert_eq!(widths(1.5, 0.25), 0x18 | 250 << 16);
    assert_eq!(
        widths(-1.0, 1e9),
        65_535 << 16,
        "clamped to sixteen bits each"
    );
    assert_eq!(rgba([1.0, 0.0, 0.5, 2.0]), 0xFF80_00FF);
}

#[test]
fn tiles_form_a_dense_grid_with_each_state_and_gaps() {
    let size = 16.0;
    let list = [
        tile([-1, 2], size, OverlayTileState::Usable),
        tile([0, 2], size, OverlayTileState::Queued),
        tile([1, 3], size, OverlayTileState::Absent),
    ];
    let payload = tiles(&list);
    let header: TileHeader =
        bytemuck::pod_read_unaligned(&payload.bytes[..size_of::<TileHeader>()]);
    assert_eq!(header.origin, [-16.0, 32.0]);
    assert_eq!(header.size, [size, size]);
    assert_eq!(header.count, [3, 2]);
    let states: &[u32] = bytemuck::cast_slice(&payload.bytes[size_of::<TileHeader>()..]);
    assert_eq!(states, [0, 1, TILE_NONE, TILE_NONE, TILE_NONE, 2]);
    assert_eq!(payload.counts[0], 6);
}

#[test]
fn an_unusable_tile_list_gives_an_empty_grid() {
    let empty = |payload: super::Payload| {
        let header: TileHeader = bytemuck::pod_read_unaligned(&payload.bytes);
        header.count == [0, 0] && payload.bytes.len() == size_of::<TileHeader>()
    };
    assert!(empty(tiles(&[])));
    assert!(empty(tiles(&[
        tile([0, 0], 16.0, OverlayTileState::Usable),
        tile([1, 0], 8.0, OverlayTileState::Usable),
    ])));
    assert!(empty(tiles(&[
        tile([0, 0], 1.0, OverlayTileState::Usable),
        tile([2000, 2000], 1.0, OverlayTileState::Usable),
    ])));
}

#[test]
fn each_tile_state_has_its_own_colour() {
    let style = OverlayStyle::default();
    let colours = [
        OverlayTileState::Usable,
        OverlayTileState::Queued,
        OverlayTileState::Absent,
    ]
    .map(|state| style.tile_colour(state));
    assert_ne!(colours[0], colours[1]);
    assert_ne!(colours[1], colours[2]);
    assert_ne!(colours[0], colours[2]);
    assert!(colours[1][0] > colours[1][2], "queued is amber");
    assert!(colours[0][1] > colours[0][0], "usable is green");
    assert!(colours[2][3] < colours[0][3], "absent is faint");
}

#[test]
fn neighbouring_polygons_vary_in_brightness_but_keep_their_alpha() {
    let style = OverlayStyle::default();
    let fills: Vec<[f32; 4]> = (0..32)
        .map(|index| style.polygon_colour(&polygon(index, &[])))
        .collect();
    assert!(
        fills
            .windows(2)
            .any(|pair| pair[0].map(f32::to_bits) != pair[1].map(f32::to_bits))
    );
    for fill in &fills {
        assert_eq!(fill[3], style.fill[3]);
        let scale = fill[2] / style.fill[2];
        assert!(
            (1.0 - style.fill_variation - 1e-6..=1.0 + style.fill_variation + 1e-6)
                .contains(&scale)
        );
    }
}
