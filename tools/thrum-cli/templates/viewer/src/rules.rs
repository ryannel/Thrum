//! The world of the viewer: the copies of the model that stand in it, a person and a rule to measure
//! them by, and which picture of the sheet it is.

use thrum::prelude::*;

/// The first tick still belongs to the picture before, which may be drawn a tick late.
const LATE: u64 = 1;

/// What stands on the ground of a picture.
#[derive(Component)]
pub struct Shown;

/// A copy of the model in a sheet.
#[derive(Component)]
pub struct Subject;

/// The model itself, in the window.
#[derive(Component)]
pub struct Whole;

/// Somebody beside it, in the window.
#[derive(Component)]
pub struct Beside;

/// What a sheet shows: the model, and everything that stands in any of its pictures.
#[derive(Resource)]
pub struct Sheet {
    pub model: ModelAsset,
    /// The model files that the tool writes of what is solid.
    pub stands: ModelAsset,
    pub moves: ModelAsset,
    pub pages: u32,
    /// How many ticks each picture has. The last of them is kept.
    pub ticks: u32,
    pub rows: List<Row, 192>,
}

/// One thing in one picture of a sheet.
#[derive(Data, Copy)]
pub struct Row {
    pub page: u32,
    pub at: Vec3,
    pub what: What,
}

#[derive(Data, Copy)]
pub enum What {
    /// The model, turned by so many degrees and held at a moment of a clip.
    Model {
        turn: Num,
        pose: Option<(ModelClip, Seconds)>,
    },
    /// What a copy of the model that stands is solid by, or the hulls of one that moves.
    Solid {
        turn: Num,
        moves: bool,
    },
    /// Somebody 1.8 metres tall.
    Person,
    /// A rule that stands up.
    Measure {
        stripe: Num,
        stripes: u32,
    },
    Lamp {
        reach: Num,
        lumens: Num,
    },
}

/// Which picture stands in the world.
#[derive(Resource, Default)]
pub struct Now {
    pub page: Option<u32>,
    ticks: u64,
}

pub fn sheet(scene: &mut Scene) {
    scene.resource(Now::default());
    scene.rules(turn_page);
}

pub fn stage(scene: &mut Scene) {
    scene.on_enter(put_up);
}

fn turn_page(
    sheet: Res<Sheet>,
    mut now: ResMut<Now>,
    shown: Query<Entity, With<Shown>>,
    mut entities: Entities,
) {
    now.ticks += 1;
    let page = now.ticks.saturating_sub(LATE) / u64::from(sheet.ticks.max(1));
    let page = (page as u32).min(sheet.pages.saturating_sub(1));
    if now.page == Some(page) {
        return;
    }
    now.page = Some(page);
    for old in &shown {
        entities.despawn(old);
    }
    for row in sheet.rows.iter().filter(|row| row.page == page) {
        match row.what {
            What::Model { turn, pose } => {
                let mut model = Model::new(sheet.model).turned_y(Angle::degrees(turn));
                if let Some((clip, moment)) = pose {
                    model = model.playing(clip.starting_at(moment).speed(0));
                }
                entities.spawn((stood(row.at), Shown, Subject, model));
            }
            What::Solid { turn, moves } => {
                let shapes = if moves { sheet.moves } else { sheet.stands };
                let model = Model::new(shapes).turned_y(Angle::degrees(turn));
                entities.spawn((stood(row.at), Shown, model));
            }
            What::Lamp { reach, lumens } => {
                let lamp = Light3d::point(Color::rgb(1.0, 0.78, 0.5), reach).lumens(lumens);
                entities.spawn((stood(row.at), Shown, lamp));
            }
            What::Person => {
                for (place, model) in body() {
                    entities.spawn((stood(row.at + place), Shown, model));
                }
            }
            What::Measure { stripe, stripes } => {
                let wide = stripe * num(0.3);
                for nth in 0..stripes {
                    let color = if nth % 2 == 0 { 0xd8412f } else { 0xf2efe8 };
                    let up = stripe * (Num::from(nth) + num(0.5));
                    let model = Model::cuboid(wide, stripe, wide)
                        .material(Material::matte(Color::hex(color)));
                    entities.spawn((stood(row.at + vec3(0, up, 0)), Shown, model));
                }
            }
        }
    }
}

fn stood(at: Vec3) -> Transform3d {
    Transform3d::at(at.x, at.y, at.z)
}

/// The model in the window, with somebody beside it. The frame functions move, light and hide them.
fn put_up(sheet: Res<Sheet>, mut entities: Entities) {
    entities.spawn((Transform3d::ORIGIN, Whole, Model::new(sheet.model)));
    let size = sheet.model.size();
    let aside = size.x.max(size.z) / 2 + num(0.6);
    for (place, model) in body() {
        entities.spawn((stood(place + vec3(-aside, 0, 0)), Beside, model));
    }
}

/// Somebody 1.8 metres tall, whose feet are at the origin.
fn body() -> [(Vec3, Model); 6] {
    let cloth = Material::matte(Color::hex(0x6f7f8c));
    let skin = Material::matte(Color::hex(0xb9a797));
    let limb = |x: f32, y: f32, radius: f32, height: f32| {
        (
            vec3(x, y, 0.0),
            Model::capsule(radius, height).material(cloth),
        )
    };
    [
        limb(0.11, 0.44, 0.085, 0.88),
        limb(-0.11, 0.44, 0.085, 0.88),
        limb(0.0, 1.14, 0.175, 0.72),
        limb(0.27, 1.05, 0.055, 0.74),
        limb(-0.27, 1.05, 0.055, 0.74),
        (vec3(0.0, 1.67, 0.0), Model::sphere(0.13).material(skin)),
    ]
}
