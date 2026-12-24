//! What stands on each lot. Sizes are in centimetres.

use thrum::prelude::*;

/// Lots across the town and along each street.
const ACROSS: i32 = 20;
const ALONG: i32 = 10;
/// How far apart the lots are, across and along.
const LOT: [i32; 2] = [1_400, 1_200];
/// How many solids stand on a lot, its lamp's glass among them.
pub const ON_A_LOT: usize = 25;

/// The town at night.
#[derive(Scene, Default)]
pub struct Town {
    /// Hold the camera at the end of the street.
    pub still: bool,
}

/// A tree's crown, which turns a little in the wind.
#[derive(Component)]
pub struct Crown;

/// Turn every crown to and fro.
pub fn sway(mut crowns: Query<'_, &mut Transform3d, With<Crown>>, tick: Tick) {
    let turn = Angle::turns(tick.in_scene().num() / 4).sin() * 6;
    for at in &mut crowns {
        at.rotation = Rot3::about_y(Angle::degrees(turn));
    }
}

fn cm(length: i32) -> Num {
    Num::from(length) / 100
}

fn at([x, y, z]: [i32; 3]) -> Transform3d {
    Transform3d::at(cm(x), cm(y), cm(z))
}

/// Two hundred lots, in pairs that face a street.
pub fn build(mut entities: Entities<'_>) {
    for column in 0..ACROSS {
        for row in 0..ALONG {
            let side = if column % 2 == 0 { 1 } else { -1 };
            let x = LOT[0] * (column - ACROSS / 2) + LOT[0] / 2;
            let z = LOT[1] * (row - ALONG / 2) + LOT[1] / 2;
            lot(&mut entities, [x, z], side, column * ALONG + row);
        }
    }
}

/// One house, its garden and the lamp at its gate. `side` is the way the street lies.
fn lot(entities: &mut Entities<'_>, [x, z]: [i32; 2], side: i32, number: i32) {
    const WALLS: [u32; 5] = [
        0x00b8_ac98,
        0x008a_4a38,
        0x00a9_a28c,
        0x007d_868c,
        0x00c2_b27e,
    ];
    let wall = WALLS[usize::try_from(number * 7 % 5).unwrap_or(0)];
    let stone = Color::hex(0x007c_7870);
    let wood = Color::hex(0x005a_3c24);
    let mut slab = |[dx, y, dz]: [i32; 3], [w, h, d]: [i32; 3], material: Material| {
        entities.spawn((
            at([x + side * dx, y, z + dz]),
            Model::cuboid(cm(w), cm(h), cm(d))
                .standing()
                .material(material),
        ));
    };
    let tall = 320 + number * 11 % 5 * 60;
    slab([-200, 0, 0], [600, tall, 700], Color::hex(wall).into());
    slab(
        [-200, tall, 0],
        [680, 24, 780],
        Color::hex(0x003a_2c28).into(),
    );
    slab([-330, tall + 24, 180], [70, 110, 70], stone.into());
    slab([102, 20, 0], [8, 210, 95], wood.into());
    for (pane, dz) in [(0, -240), (1, -130), (2, 130), (3, 240)] {
        let glass = if (number + pane) % 3 == 0 {
            Material::glowing(Color::rgb(1.0, 0.75, 0.45))
        } else {
            Material::matte(Color::hex(0x0010_1418)).roughness(0.1)
        };
        slab([101, 100, dz], [6, 130, 80], glass);
    }
    slab([125, 0, 0], [50, 20, 130], stone.into());
    slab([330, 0, 0], [360, 4, 110], stone.into());
    slab(
        [300, 0, -360],
        [380, 90, 60],
        Color::hex(0x002a_4a24).into(),
    );
    slab([300, 0, 360], [380, 90, 60], Color::hex(0x002a_4a24).into());
    for post in [-3, -2, -1, 1, 2, 3, 4] {
        slab([510, 0, post * 100], [9, 100, 9], wood.into());
    }
    slab([510, 80, -230], [5, 9, 320], wood.into());
    slab([510, 80, 250], [5, 9, 340], wood.into());
    let iron = Material::metal(Color::hex(0x002b_2f33)).roughness(0.6);
    slab([560, 0, 80], [9, 300, 9], iron);
    let tree = [x + side * 320, z - 200];
    entities.spawn((
        at([tree[0], 0, tree[1]]),
        Model::cylinder(0.14, 1.4).standing().material(wood),
    ));
    entities.spawn((
        at([tree[0], 120, tree[1]]),
        Model::cone(1.1, 2.6)
            .standing()
            .material(Color::hex(0x002f_5e2b)),
        Crown,
    ));
    let warm = Color::rgb(1.0, 0.72, 0.42);
    entities.spawn((
        at([x + side * 560, 312, z + 80]).facing(vec3(0, -1, 0)),
        Model::sphere(0.12).material(Material::glowing(warm)),
        Light3d::cone(warm, 9, Angle::degrees(150)).lumens(2_000),
    ));
}
