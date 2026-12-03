//! Geometry, bed and shelter used by the opt-in valley patch.

use std::sync::{Arc, OnceLock};

use thrum_rain_model::{Canopy, Ground, Profile, RainError, Shelter, Tree};
use thrum_water::wet_ground::{GroundCell, HollowsGround};
use thrum_water_model::{Bed, NO_HOLLOW};

const ORIGIN: [f64; 2] = [-4.0, 2.0];
const SIZE: [usize; 2] = [144, 112];
const SPACING: f64 = 0.0625;
const OUTLETS: &[u8] = include_bytes!("../../assets/rain/outlets.bin");
const PATCH: &[u8] = include_bytes!("../../assets/rain/patch/exit-rain-patch.bin");
const BOULDER: (&str, &[u8]) = (
    include_str!("../../assets/exit/exit-boulder.gltf"),
    include_bytes!("../../assets/exit/exit-boulder.bin"),
);
const STANDING: (&str, &[u8]) = (
    include_str!("../../assets/exit/exit-standing-rock.gltf"),
    include_bytes!("../../assets/exit/exit-standing-rock.bin"),
);
const ROCK: (&str, &[u8]) = (
    include_str!("../../assets/showcase/rock.gltf"),
    include_bytes!("../../assets/showcase/rock.bin"),
);

// The centres lie on each cell's shared triangle edge. Read the same f32
// heights the cooker gets from the patch mesh.
pub(super) fn bed() -> Result<Ground, String> {
    let [width, height] = SIZE;
    let vertex = |x, z| {
        let offset = 12 * (z * (width + 1) + x) + 4;
        f64::from(f32::from_le_bytes(
            PATCH[offset..offset + 4]
                .try_into()
                .expect("authored patch height"),
        ))
    };
    let values = (0..height)
        .flat_map(|z| (0..width).map(move |x| f64::midpoint(vertex(x + 1, z), vertex(x, z + 1))))
        .collect();
    Ground::new(ORIGIN, SPACING, SIZE, values)
        .and_then(|bed| bed.with_outlets(OUTLETS.iter().map(|&value| value != 0).collect()))
        .map_err(|error| error.to_string())
}

pub(super) fn map_bed(tree: &Tree) -> Result<Bed, String> {
    Bed::new(
        ORIGIN.map(|coordinate| coordinate + SPACING / 2.0),
        SPACING,
        SIZE,
        tree.ground().heights().to_vec(),
    )
    .map_err(|error| format!("{error:?}"))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "prepared ground lattice and heights for WGSL"
)]
pub(super) fn wetness_grid(tree: &Tree) -> HollowsGround {
    let cells = tree
        .ground()
        .heights()
        .iter()
        .zip(tree.labels())
        .map(|(&bed, &hollow)| GroundCell {
            // The authored skirt intersects the original floor. An
            // unlabelled cell uses the open store on both meshes, so the
            // separate film pass cannot paint the lattice's outer rectangle.
            bed: if hollow == NO_HOLLOW {
                bed as f32 - 1.0
            } else {
                bed as f32
            },
            hollow,
            pit: if hollow == NO_HOLLOW {
                bed
            } else {
                tree.node(hollow).lower
            } as f32,
            class: 0,
        })
        .collect();
    HollowsGround {
        origin: ORIGIN.map(|v| v as f32),
        spacing: SPACING as f32,
        size: SIZE.map(|v| v as u32),
        cells,
    }
}

// The lattice extends across all authored rocks, with open columns omitted.
pub(super) fn canopy() -> Result<Arc<Canopy>, RainError> {
    static CANOPY: OnceLock<Result<Arc<Canopy>, RainError>> = OnceLock::new();
    CANOPY
        .get_or_init(|| prepare_canopy(&super::model_profile()).map(Arc::new))
        .clone()
}

fn prepare_canopy(profile: &Profile) -> Result<Canopy, RainError> {
    const LOWER: [f64; 2] = [-5000.0, -6500.0];
    const SIZE: [usize; 2] = [40_000, 44_000];
    let boulder: Vec<_> = rock_triangles(BOULDER).collect();
    let standing: Vec<_> = rock_triangles(STANDING).collect();
    let mut triangles = Vec::new();
    let mut add = |local: &[[[f64; 3]; 3]], position: [f64; 3], angle: f32, scale: f32| {
        let (sin, cos) = angle.sin_cos();
        let (s, c, scale) = (f64::from(sin), f64::from(cos), f64::from(scale));
        for &face in local {
            let triangle = face.map(|[x, y, z]| {
                [
                    position[0] + (x * c + z * s) * scale,
                    position[1] + y * scale,
                    position[2] + (z * c - x * s) * scale,
                ]
            });
            let [a, b, c] = triangle;
            // Keep upward-facing facets. The lower hull lies beneath the
            // sheltered underside and would make exposed sides read as dry.
            if (b[2] - a[2]) * (c[0] - a[0]) > (b[0] - a[0]) * (c[2] - a[2]) {
                triangles.push(triangle);
            }
        }
    };
    add(
        &rock_triangles(ROCK).collect::<Vec<_>>(),
        [3.8, 240.645_977_762_758_75, -7.0],
        0.0,
        1.0,
    );
    for prop in &crate::exit_scene::layout().entities {
        let position = prop.position();
        let local = match prop.mesh_row() {
            0 => &boulder,
            3 => &standing,
            _ => continue,
        };
        let (angle, scale) = prop.orientation();
        add(local, position, angle, scale);
    }
    Canopy::prepare_sparse(
        LOWER,
        SIZE,
        &[Shelter {
            name: "valley rock overhangs".to_owned(),
            triangles,
            share: 0.07,
        }],
        profile,
    )?
    // A steep rock can cross several roof heights within a canopy cell.
    // Filter that sampling uncertainty in the material wetness queries.
    .with_material_half_width(0.25)
}

fn rock_triangles<'a>(
    (descriptor, bytes): (&str, &'a [u8]),
) -> impl Iterator<Item = [[f64; 3]; 3]> + 'a {
    // The generator and cooker already share these accessors. Use their
    // ranges for weather as well instead of pinning topology in the game.
    let mesh: serde_json::Value = serde_json::from_str(descriptor).expect("authored rock glTF");
    let primitive = &mesh["meshes"][0]["primitives"][0];
    let number = |value: &serde_json::Value| {
        usize::try_from(value.as_u64().expect("authored rock glTF integer"))
            .expect("addressable rock mesh")
    };
    let span = |id: &serde_json::Value, component, shape, width| {
        let accessor = &mesh["accessors"][number(id)];
        let view = &mesh["bufferViews"][number(&accessor["bufferView"])];
        assert_eq!(accessor["componentType"], component);
        assert_eq!(accessor["type"], shape);
        assert_eq!(view["buffer"], 0);
        assert!(view.get("byteStride").is_none());
        let mut start = view.get("byteOffset").map_or(0, number);
        start += accessor.get("byteOffset").map_or(0, number);
        &bytes[start..start + width * number(&accessor["count"])]
    };
    let positions = span(&primitive["attributes"]["POSITION"], 5126, "VEC3", 12);
    let indices = span(&primitive["indices"], 5123, "SCALAR", 2);
    let (triangles, []) = indices.as_chunks::<6>() else {
        panic!("authored rock indices must form triangles");
    };
    triangles.iter().map(move |triangle| {
        std::array::from_fn(|i| {
            let index = usize::from(u16::from_le_bytes([triangle[i * 2], triangle[i * 2 + 1]]));
            std::array::from_fn(|axis| {
                let start = 12 * index + 4 * axis;
                f64::from(f32::from_le_bytes(
                    positions[start..start + 4]
                        .try_into()
                        .expect("rock position"),
                ))
            })
        })
    })
}

#[cfg(feature = "proving")]
#[expect(
    clippy::cast_possible_truncation,
    reason = "the cooked mesh inputs are already f32"
)]
pub(super) fn boulder_samples() -> impl Iterator<Item = ([f32; 3], [f32; 3])> {
    rock_triangles(BOULDER).filter_map(|t| {
        let [a, b, c] = t.map(|p| glam::Vec3::from_array(p.map(|v| v as f32)));
        let normal = (b - a).cross(c - a).normalize_or_zero();
        (normal.y > 0.0).then(|| (((a + b + c) / 3.0).to_array(), normal.to_array()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rock_topology_follows_the_authored_accessors() {
        let descriptor = r#"{
          "meshes":[{"primitives":[{"attributes":{"POSITION":1},"indices":0}]}],
          "bufferViews":[{"buffer":0,"byteOffset":0},{"buffer":0,"byteOffset":20}],
          "accessors":[
            {"bufferView":0,"byteOffset":4,"componentType":5123,"count":3,"type":"SCALAR"},
            {"bufferView":1,"byteOffset":4,"componentType":5126,"count":3,"type":"VEC3"}
          ]
        }"#;
        let mut bytes = [0; 60];
        bytes[4..10].copy_from_slice(&[1, 0, 2, 0, 0, 0]);
        let positions = [0.0_f32, 0., 0., 1., 0., 0., 0., 0., 1.];
        for (position, word) in positions
            .into_iter()
            .zip(bytes[24..].as_chunks_mut::<4>().0)
        {
            *word = position.to_le_bytes();
        }
        let triangles: Vec<_> = rock_triangles((descriptor, &bytes)).collect();
        assert_eq!(triangles, [[[1., 0., 0.], [0., 0., 1.], [0., 0., 0.]]]);
    }
}
