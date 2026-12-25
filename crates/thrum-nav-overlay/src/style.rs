//! What the overlay shows and how it looks.

use thrum_nav::{OverlayPolygon, OverlayTileState};

/// Which parts of the overlay are drawn. Hiding a layer costs no upload: its data stays resident.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent switches a debug menu toggles one by one, not a state"
)]
pub struct OverlayLayers {
    /// The translucent polygons and their outlines.
    pub mesh: bool,
    /// The portals between polygons.
    pub portals: bool,
    /// The tile grid with each tile's state.
    pub tiles: bool,
    /// The path's ribbon and corner markers.
    pub path: bool,
    /// The solid shapes.
    pub solids: bool,
    /// The caller's own lines and dots.
    pub marks: bool,
}

impl Default for OverlayLayers {
    fn default() -> Self {
        Self {
            mesh: true,
            portals: true,
            tiles: true,
            path: true,
            solids: true,
            marks: true,
        }
    }
}

/// The fills of nav areas other than plain ground: area `n` takes entry `(n - 1) % 6`, so each area
/// class a level uses has its own colour, apart from the plain fill's blue and the gate fill's red.
const AREA_FILLS: [[f32; 4]; 6] = [
    [0.95, 0.45, 0.05, 0.45],
    [0.20, 0.85, 0.30, 0.40],
    [0.85, 0.25, 0.75, 0.42],
    [0.95, 0.85, 0.15, 0.42],
    [0.15, 0.85, 0.85, 0.40],
    [0.60, 0.35, 0.15, 0.45],
];

/// Colours, widths and placement. Colours are linear RGB with straight alpha, as they should look on
/// screen after exposure: the pass divides out the scene's exposure, so the overlay reads the same in
/// a bright noon and a dark dusk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayStyle {
    /// The fill of a polygon of plain ground, nav area 0.
    pub fill: [f32; 4],
    /// The fill of a nav gate's ground, whatever its area.
    pub gate_fill: [f32; 4],
    /// How much a polygon's fill brightness varies with its identity, so neighbours can be told apart.
    pub fill_variation: f32,
    /// A polygon edge.
    pub outline: [f32; 4],
    /// Half the width of a polygon edge, in pixels.
    pub outline_half_px: f32,
    /// A portal.
    pub portal: [f32; 4],
    /// Half the width of a portal, in pixels.
    pub portal_half_px: f32,
    /// The path's ribbon.
    pub path: [f32; 4],
    /// Half the ribbon's width, in pixels, the least it shows at a distance.
    pub path_half_px: f32,
    /// Half the ribbon's width, in metres, the least it shows close up.
    pub path_half_m: f32,
    /// A path corner marker's fill; its rim is white.
    pub corner: [f32; 4],
    /// A corner marker's radius in pixels, the least it shows at a distance.
    pub corner_px: f32,
    /// A corner marker's radius in metres, the least it shows close up.
    pub corner_m: f32,
    /// A usable tile's outline and wash alpha.
    pub tile_usable: [f32; 4],
    /// A queued tile's outline and wash alpha.
    pub tile_queued: [f32; 4],
    /// An absent tile's outline and wash alpha.
    pub tile_absent: [f32; 4],
    /// The wash alphas of a usable, a queued and an absent tile's square.
    pub tile_wash: [f32; 3],
    /// Half the width of a tile's outline inside its square, in pixels. Two tiles side by side each
    /// draw their own half, so a boundary between two states shows both colours.
    pub tile_half_px: f32,
    /// How far the polygons are lifted above their corners, in metres.
    pub mesh_lift_m: f32,
    /// How far outlines and portals are lifted, in metres.
    pub line_lift_m: f32,
    /// How far the path is lifted, in metres.
    pub path_lift_m: f32,
    /// The fraction of its distance from the camera by which every drawn point moves towards it, so a
    /// polygon that cuts a curved hill's chord is not lost under the ground far away.
    pub depth_pull: f32,
    /// A usable nav link's arc and end markers.
    pub link_usable: [f32; 4],
    /// A closed nav link's arc, cross and end markers.
    pub link_closed: [f32; 4],
    /// A nav link waiting for a tile.
    pub link_waiting: [f32; 4],
    /// An unattached nav link.
    pub link_unattached: [f32; 4],
    /// Half width of a nav link's arc, in pixels, the least it shows at a distance.
    pub link_half_px: f32,
    /// Half width of a nav link's arc, in metres, the least it shows close up.
    pub link_half_m: f32,
    /// Radius of a nav link's end marker, in pixels.
    pub link_end_px: f32,
    /// Radius of a nav link's end marker, in metres.
    pub link_end_m: f32,
    /// The most bytes the contribution copies to the GPU in one frame.
    pub upload_budget: u64,
}

impl Default for OverlayStyle {
    fn default() -> Self {
        Self {
            fill: [0.10, 0.55, 0.95, 0.38],
            gate_fill: [0.95, 0.10, 0.20, 0.55],
            fill_variation: 0.22,
            outline: [0.01, 0.04, 0.10, 0.85],
            outline_half_px: 1.0,
            portal: [0.70, 0.95, 1.00, 0.70],
            portal_half_px: 0.75,
            path: [1.00, 0.62, 0.04, 1.00],
            path_half_px: 3.0,
            path_half_m: 0.15,
            corner: [1.00, 0.20, 0.10, 1.00],
            corner_px: 7.0,
            corner_m: 0.35,
            tile_usable: [0.15, 0.95, 0.25, 0.90],
            tile_queued: [1.00, 0.62, 0.05, 0.95],
            tile_absent: [0.55, 0.55, 0.55, 0.50],
            tile_wash: [0.0, 0.16, 0.08],
            tile_half_px: 1.5,
            mesh_lift_m: 0.05,
            line_lift_m: 0.07,
            path_lift_m: 0.12,
            depth_pull: 0.002,
            link_usable: [0.05, 0.95, 0.85, 1.00],
            link_closed: [0.95, 0.12, 0.12, 1.00],
            link_waiting: [0.95, 0.70, 0.10, 0.90],
            link_unattached: [0.95, 0.15, 0.85, 0.95],
            link_half_px: 3.0,
            link_half_m: 0.09,
            link_end_px: 7.0,
            link_end_m: 0.30,
            upload_budget: 4 << 20,
        }
    }
}

impl OverlayStyle {
    /// The colour of one polygon's fill: a nav gate's ground in the gate fill, other ground in its nav
    /// area's colour, varied in brightness by its identity so neighbours can be told apart.
    #[must_use]
    pub fn polygon_colour(&self, polygon: &OverlayPolygon) -> [f32; 4] {
        let key = polygon.poly.tile[0]
            .wrapping_mul(73_856_093)
            .wrapping_add(polygon.poly.tile[1].wrapping_mul(19_349_663))
            .wrapping_add(i32::from(polygon.poly.poly).wrapping_mul(83_492_791))
            .cast_unsigned();
        let hashed = key.wrapping_mul(0x9E37_79B9) >> 24;
        // From -1 to 1, in 256 steps.
        let unit = f32::from(u8::try_from(hashed).unwrap_or(u8::MAX)) / 127.5 - 1.0;
        let scale = 1.0 + self.fill_variation * unit;
        let [r, g, b, a] = match (polygon.gate, polygon.area) {
            (Some(_), _) => self.gate_fill,
            (None, 0) => self.fill,
            (None, area) => AREA_FILLS[usize::from(area - 1) % AREA_FILLS.len()],
        };
        [r * scale, g * scale, b * scale, a]
    }

    /// The outline colour of a tile in `state`.
    #[must_use]
    pub fn tile_colour(&self, state: OverlayTileState) -> [f32; 4] {
        match state {
            OverlayTileState::Usable => self.tile_usable,
            OverlayTileState::Queued => self.tile_queued,
            OverlayTileState::Absent => self.tile_absent,
        }
    }
}

#[cfg(test)]
mod area_tests {
    use thrum_nav::{OverlayPolygon, PolyRef};

    use super::OverlayStyle;

    fn polygon(area: u8, gate: Option<u16>) -> OverlayPolygon {
        OverlayPolygon {
            poly: PolyRef {
                tile: [0, 0],
                poly: 0,
            },
            corners: Vec::new(),
            area,
            gate,
        }
    }

    #[test]
    fn each_area_class_and_gate_ground_has_its_own_fill() {
        let style = OverlayStyle::default();
        let hue = |c: [f32; 4]| {
            let m = c[0].max(c[1]).max(c[2]);
            [c[0] / m, c[1] / m, c[2] / m]
        };
        let fills: Vec<[f32; 3]> = [
            polygon(0, None),
            polygon(4, None),
            polygon(5, None),
            polygon(4, Some(1)),
        ]
        .iter()
        .map(|p| hue(style.polygon_colour(p)))
        .collect();
        for (i, a) in fills.iter().enumerate() {
            for b in &fills[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }
}
