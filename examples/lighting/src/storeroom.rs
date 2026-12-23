//! The same courtyard walk with a high west opening and a stocked, lamp-lit room.
use super::{CookedMaterial, MeshPlacement, SyntheticPointLight, paint};

pub(super) fn furnish(meshes: &mut Vec<MeshPlacement>, transmission: bool) -> SyntheticPointLight {
    const FLOOR: f32 = 0.015;
    let plaster = paint([0.8, 0.79, 0.76], 0.9);
    let wood = paint([0.36, 0.25, 0.15], 0.8);
    let dark = paint([0.13, 0.075, 0.051], 0.64);
    let iron = CookedMaterial {
        base_colour: [0.10, 0.10, 0.11, 1.0],
        roughness: 0.45,
        metalness: 0.9,
    };
    let place = |mesh: &str, at: [f32; 3], material: CookedMaterial| {
        MeshPlacement::new(format!("meshes/{mesh}"), "textures/white")
            .material(material)
            .at(at)
    };
    // Keep the doorway and roof. The lower wall stops at the sill, 1.88 m up.
    meshes.retain(|p| !matches!(p.mesh.as_str(), "meshes/west-wall" | "meshes/lamp-post"));
    for z in [-4.5, 4.5] {
        meshes.push(place("east-wall", [-4.2, 0., z], plaster));
    }
    meshes.push(place("room-side", [-4.2, -1.12, -12.], plaster));
    for z in [-14.85, -13., -11., -9.15] {
        meshes.push(place("post", [-4.1, 1.88, z], dark).scale(1.12 / 2.1));
    }

    // The camera turns at the end of the aisle. Keep the floor, crate bases and shelf flush.
    for (x, z, count) in [
        (-2.62, -10.22, 2),
        (-1.79, -10.22, 2),
        (-1.79, -11.05, 1),
        (1.55, -10.54, 2),
        (2.38, -10.54, 3),
        (3.21, -10.54, 1),
        (2.38, -11.37, 1),
        (1.55, -11.37, 1),
        (-2.6, -14.1, 2),
        (-1.77, -14.1, 1),
    ] {
        for level in 0..count {
            let at = [x, FLOOR + f32::from(level) * 0.8, z];
            meshes.push(place("crate", at, if level == 0_u8 { dark } else { wood }));
        }
    }
    for x in [1.44, 2.24, 3.04] {
        for y in [FLOOR, FLOOR + 0.45] {
            meshes.push(place("plinth", [x, y, -13.91], dark));
        }
    }
    let top = FLOOR + 0.9;
    meshes.extend([
        place(
            "metal-sphere",
            [1.44, top, -13.91],
            CookedMaterial {
                base_colour: [0.75, 0.71, 0.64, 1.0],
                roughness: 0.12,
                metalness: 1.0,
            },
        ),
        place("crate", [2.26, top, -13.91], paint([0.67, 0.33, 0.08], 0.6))
            .yaw_degrees(12.)
            .scale(0.55),
        place("crate", [3.04, top, -13.91], wood).scale(0.85),
        place("lamp-post", [2.32, FLOOR, -14.56], iron),
    ]);

    // A hanging panel across the light from the high opening.
    for z in [-12.99, -11.73] {
        meshes.push(place("cloth-post", [-2.64, FLOOR, z], wood));
    }
    meshes.push(place("cloth-bar", [-2.64, FLOOR + 2.08, -12.36], wood).yaw_degrees(90.));
    let cloth = place(
        "cloth-panel",
        [-2.64, FLOOR, -12.36],
        paint([0.76, 0.30, 0.14], 0.85),
    )
    .yaw_degrees(90.);
    meshes.push(if transmission {
        cloth.transmission(0.42, [0.95, 0.52, 0.22])
    } else {
        cloth
    });
    SyntheticPointLight {
        position: [2.32, FLOOR + 2.57, -14.56],
        radius: 5.0,
        candela: [2200.0, 1150.0, 380.0],
        ..SyntheticPointLight::DARK
    }
}
