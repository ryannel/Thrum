//! The wheels under the cars of a picture. No entity holds them: each picture places them under
//! where it shows the car, part of the way through the last tick's steering, springs and rolling.
//!
//! They have rows and materials of their own behind the level's, so a car can appear at any tick.
//! A wheel that the game made from an asset is drawn among the picture's models instead.
use glam::{Mat3, Vec3};
use thrum_core::sim::PublicationPage;
use thrum_render::{
    extract::RenderRow,
    synthetic::{SyntheticMesh, SyntheticVertex},
};

use crate::{
    Car, Collider3d, Color, Entity, Material, Model, Pose3d, Rot3, TestGame, Transform3d,
    data::Stored,
    frame::{model::Solid, standing::Showing},
    physics3d::Rolling,
};

use super::{
    made::{For, Near, Shelf},
    meshes::{self, Mesh},
    solids::{PARTS, parts},
    surfaces::{Covered, Stands},
};

/// The most cars whose wheels are drawn as rows.
const CARS: u32 = 64;
const WHEELS: u32 = 4;
/// The engine's own wheel: rubber, a rim, and what is dark behind its spokes.
const OWN: u32 = 3;
/// Sets the wheels' identities apart from the entities' and the level's.
const ROWS: u128 = 1 << 126;
/// Sets the keys of wheels that an asset draws apart from the entities' and the level's.
const KEYS: u64 = 1 << 62;

/// The world slot of the car whose wheel an asset draws under a key.
#[cfg(feature = "dev")]
pub(super) fn slot_of(key: u64) -> Option<u32> {
    let place = key.checked_sub(KEYS).filter(|_| key < 1 << 63)?;
    u32::try_from(place >> 2).ok()
}

/// The materials of the engine's own wheel, whatever car it is under.
fn own() -> [Material; OWN as usize] {
    [
        Material::matte(Color::hex(0x17_1718)).roughness(0.86),
        Material::metal(Color::hex(0xb9_bcc2)).roughness(0.32),
        Material::metal(Color::hex(0x1c_1c1e)).roughness(0.6),
    ]
}

pub(super) struct Wheels {
    /// The first of the scene's rows, and of its materials, that belong to wheels.
    first: [u32; 2],
    /// The cars that have rows.
    room: u32,
    /// The cars of the last tick, in the order of their rows, and each one's life in the renderer.
    cars: Vec<(Entity, u64)>,
    /// A tick had more cars than have rows, and somebody was told.
    crowded: bool,
    told: bool,
}

/// One wheel in a picture.
struct Placed {
    pose: Pose3d,
    /// How it is scaled, as its car is.
    scale: [f32; 3],
}

impl Wheels {
    /// The cars that a game's wheels are drawn for. Only a 3D game with bodies can have any.
    pub(super) fn cars_in(game: &TestGame, capacity: u32) -> u32 {
        let bindings = game.authority.program.bindings();
        if bindings.try_read::<Car>().is_some() {
            capacity.min(CARS)
        } else {
            0
        }
    }

    pub(super) fn new(room: u32, first_row: u32, first_material: u32) -> Self {
        Self {
            first: [first_row, first_material],
            room,
            cars: Vec::new(),
            crowded: false,
            told: false,
        }
    }

    #[cfg(all(feature = "dev", target_os = "macos"))]
    pub(super) const fn room(&self) -> u32 {
        self.room
    }

    pub(super) const fn rows(&self) -> u32 {
        self.room * WHEELS * PARTS
    }

    /// The materials to prepare: the engine's own, then one for each car.
    pub(super) fn materials(&self) -> Vec<Covered> {
        if self.room == 0 {
            return Vec::new();
        }
        let given = std::iter::repeat_n(Material::matte(Color::WHITE), self.room as usize);
        own().into_iter().chain(given).map(Covered::from).collect()
    }

    /// The car that one of these rows is a wheel of.
    #[cfg(feature = "dev")]
    pub(super) fn car_of(&self, row: u32) -> Option<Entity> {
        let wheel = row.checked_sub(self.first[0])? / PARTS;
        let (entity, _) = self.cars.get((wheel / WHEELS) as usize)?;
        Some(*entity)
    }

    /// Say once that some wheels are not drawn, however long that goes on.
    pub(super) fn take_notice(&mut self) -> Option<String> {
        (self.crowded && !std::mem::replace(&mut self.told, true)).then(|| {
            format!(
                "The scene draws the wheels of {CARS} cars, and it has more. Wheels that Car::wheel \
                 makes from a model of the game's assets have no such limit."
            )
        })
    }

    /// Take in the cars of a tick. Each material that changes is written to its place in
    /// `materials`, and named to `changed`.
    pub(super) fn follow(
        &mut self,
        page: &PublicationPage,
        life: impl Fn(thrum_core::Handle) -> u64,
        materials: &mut [Covered],
        mut changed: impl FnMut(u32),
    ) {
        if self.room == 0 {
            return;
        }
        self.cars.clear();
        page.visit(|handle, identity| {
            let Some(car) = page.component::<Stored<Car>>(handle) else {
                return;
            };
            if from_asset(&car.0).is_some() {
                return;
            }
            let at = u32::try_from(self.cars.len()).unwrap_or(u32::MAX);
            if at >= self.room {
                self.crowded = true;
                return;
            }
            if let Some(model) = car.0.wheel_model() {
                let place = self.first[1] + OWN + at;
                if let Some(own) = materials.get_mut(place as usize)
                    && let covered = Covered::new(&model, [1.0; 3], Stands::Free { seed: 0 })
                    && *own != covered
                {
                    *own = covered;
                    changed(place);
                }
            }
            // Another car that takes these rows starts a new life in them.
            let life = life(handle) ^ u64::from(handle.slot).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            self.cars.push((Entity(identity.0), life.max(1)));
        });
    }

    /// Every row of the wheels in one picture.
    pub(super) fn place(
        &self,
        game: &TestGame,
        page: &PublicationPage,
        showing: Showing<'_>,
        shelf: &Shelf,
        mut place: impl FnMut(RenderRow),
    ) {
        let [first, material] = self.first;
        for (at, &(entity, life)) in (0..).zip(&self.cars) {
            let Some((car, wheels)) = under(game, page, showing, entity) else {
                continue;
            };
            let model = car.wheel_model();
            for (wheel, placed) in (0..).zip(&wheels) {
                let first = first + (at * WHEELS + wheel) * PARTS;
                let mut row = |part: u32, material: u32, mesh: u32, basis, position: [f32; 3]| {
                    let position = position.map(f64::from);
                    let id = ROWS | entity.0 ^ u128::from(wheel) << 100;
                    let material = u64::from(material) + 1;
                    let row = RenderRow::new(first + part, life, id, position, material);
                    place(row.with_basis(basis).with_mesh(mesh));
                };
                let Some(model) = model else {
                    let [radius, width] = car.wheel_size();
                    let size = Vec3::from_array(placed.scale) * Vec3::new(width, radius, radius);
                    for (part, drawn) in (0..).zip(rows_of(&placed.pose, size)) {
                        row(
                            part,
                            material + part,
                            drawn.0,
                            drawn.1,
                            placed.pose.position,
                        );
                    }
                    continue;
                };
                for (part, drawn) in
                    (0..).zip(parts(&model, laid(&model, placed.pose), placed.scale))
                {
                    row(
                        part,
                        material + OWN + at,
                        drawn.mesh(&model, shelf, Near::LEVEL, For::Tick),
                        drawn.basis,
                        drawn.position,
                    );
                }
            }
        }
    }
}

/// The three rows of the engine's own wheel: each one's mesh and its axes.
fn rows_of(pose: &Pose3d, size: Vec3) -> [(u32, [[f32; 3]; 3]); OWN as usize] {
    let axes = pose
        .rotation
        .axes()
        .map(|axis| Vec3::from_array(axis.f32()));
    // The meshes stand on their axles, which look out along their y.
    let across = |out: f32, round: f32| {
        [
            (axes[1] * (size.y * 2.0 * round)).to_array(),
            (axes[0] * (size.x * out)).to_array(),
            (axes[2] * -(size.z * 2.0 * round)).to_array(),
        ]
    };
    [
        (Mesh::Tyre as u32, across(1.0, 1.0)),
        (Mesh::Rim as u32, across(1.0, 1.0)),
        (Mesh::Tube as u32, across(0.3, 0.6)),
    ]
}

/// A plain round shape stands upright, and as a wheel it lies on its side.
fn laid(model: &Model, pose: Pose3d) -> Pose3d {
    let quarter = std::f32::consts::FRAC_PI_2;
    match model.solid {
        Solid::Cylinder | Solid::Cone | Solid::Capsule | Solid::Made(_) => Pose3d {
            rotation: pose.rotation * Rot3::turned([0.0, 0.0, -quarter]),
            ..pose
        },
        Solid::Cuboid | Solid::Sphere | Solid::Asset(_) => pose,
    }
}

/// The wheels of a car as this picture shows them. Each looks out of the car along its own x.
fn under(
    game: &TestGame,
    page: &PublicationPage,
    showing: Showing<'_>,
    entity: Entity,
) -> Option<(Car, [Placed; WHEELS as usize])> {
    let state = &game.authority.state;
    if state.tree.is_disabled(entity) {
        return None;
    }
    let handle = game.runtime.handle(entity.stable())?;
    let car = page.component::<Stored<Car>>(handle)?.0;
    let stood = showing.shown::<Transform3d>(handle, entity)?;
    if stood.hidden {
        return None;
    }
    let lowest = game.get::<Collider3d>(entity).ok()?.lowest();
    let before = page.previous_component::<Stored<Car>>(handle);
    let before = before.filter(|_| !showing.standing.cut(entity));
    #[expect(clippy::cast_precision_loss, reason = "a rate is a small number")]
    let dt = 1.0 / game.authority.program.rate() as f32;
    // The springs work along the body, which has one scale on all its axes.
    let rolling = car.rolling(
        before.map(|before| &before.0),
        showing.alpha,
        (dt, stood.pose.scale, lowest),
    );
    let axes = Mat3::from_cols_array_2d(&stood.pose.rotation.axes().map(crate::Vec3::f32));
    let place = |at: usize, wheel: Rolling| {
        let hub = Vec3::from_array(wheel.hub) * Vec3::from_array(stood.scale);
        let looks_left = if at.is_multiple_of(2) {
            std::f32::consts::PI
        } else {
            0.0
        };
        let rotation = stood.pose.rotation
            * Rot3::turned([0.0, -wheel.turned, 0.0])
            * Rot3::turned([-wheel.rolled, 0.0, 0.0])
            * Rot3::turned([0.0, looks_left, 0.0]);
        Placed {
            pose: Pose3d {
                position: (Vec3::from_array(stood.pose.position) + axes * hub).to_array(),
                rotation,
                ..stood.pose
            },
            scale: stood.scale,
        }
    };
    let mut at = 0..;
    Some((
        car,
        rolling.map(|wheel| place(at.next().expect("four wheels"), wheel)),
    ))
}

/// One wheel for a tool that draws round it.
#[cfg(feature = "dev")]
pub(super) struct Hub {
    pub(super) pose: Pose3d,
    pub(super) radius: f32,
}

/// The wheels of a car where this picture shows them.
#[cfg(feature = "dev")]
pub(super) fn hubs(
    game: &TestGame,
    page: &PublicationPage,
    showing: Showing<'_>,
    entity: Entity,
) -> Option<[Hub; WHEELS as usize]> {
    let (car, wheels) = under(game, page, showing, entity)?;
    let [radius, _] = car.wheel_size();
    Some(wheels.map(|wheel| Hub {
        radius: radius * wheel.scale[1],
        pose: wheel.pose,
    }))
}

/// What an asset draws for a wheel, which takes no row.
fn from_asset(car: &Car) -> Option<Model> {
    car.wheel_model()
        .filter(|model| matches!(model.solid, Solid::Asset(_)))
}

/// A wheel that an asset draws.
pub(super) struct Shown {
    pub(super) model: Model,
    pub(super) pose: Pose3d,
    pub(super) scale: [f32; 3],
    pub(super) key: u64,
}

/// The wheels in a picture that their game made from an asset.
pub(super) fn from_assets(
    game: &TestGame,
    page: &PublicationPage,
    showing: Showing<'_>,
    mut each: impl FnMut(thrum_core::Handle, Shown),
) {
    page.visit(|handle, identity| {
        let Some(model) = page
            .component::<Stored<Car>>(handle)
            .and_then(|car| from_asset(&car.0))
        else {
            return;
        };
        let entity = Entity(identity.0);
        for (wheel, placed) in (0_u64..).zip(
            under(game, page, showing, entity)
                .map(|(_, wheels)| wheels)
                .into_iter()
                .flatten(),
        ) {
            let key = KEYS | u64::from(handle.slot) << 2 | wheel;
            each(
                handle,
                Shown {
                    model,
                    pose: placed.pose,
                    scale: placed.scale,
                    key,
                },
            );
        }
    });
}

/// The tyre of the engine's own wheel, one metre across and wide, its axle upright: a tread with
/// four grooves, round shoulders and a wall that leans in to the rim.
pub(super) fn tyre() -> SyntheticMesh {
    /// Half of the outline, from the middle of the tread to the bead: radius, height, and the way
    /// the surface looks there.
    const HALF: [([f32; 2], [f32; 2]); 13] = [
        ([0.5, 0.0], [1.0, 0.0]),
        ([0.5, 0.07], [1.0, 0.0]),
        ([0.5, 0.07], [0.0, 1.0]),
        ([0.484, 0.075], [0.0, 1.0]),
        ([0.484, 0.075], [1.0, 0.0]),
        ([0.484, 0.12], [1.0, 0.0]),
        ([0.484, 0.12], [0.0, -1.0]),
        ([0.4985, 0.125], [0.0, -1.0]),
        ([0.4985, 0.125], [1.0, 0.03]),
        ([0.494, 0.34], [1.0, 0.08]),
        ([0.468, 0.455], [0.62, 0.78]),
        ([0.42, 0.5], [0.12, 1.0]),
        ([0.352, 0.44], [-0.55, 0.83]),
    ];
    let upper = HALF.iter().rev().copied();
    let lower = HALF
        .iter()
        .map(|&([radius, height], [out, up])| ([radius, -height], [out, -up]));
    // The bead goes on inside, against the rim, back to where it began.
    let inside = [([0.352, -0.44], [-1.0, 0.0]), ([0.352, 0.44], [-1.0, 0.0])];
    let outline: Vec<_> = upper.chain(lower.skip(1)).chain(inside).collect();
    meshes::lathe(&outline)
}

/// The rim of the engine's own wheel, in the measure of its tyre: a barrel with a lip, a hub and
/// five split spokes that fall back toward the hub.
pub(super) fn rim() -> SyntheticMesh {
    let barrel = meshes::lathe(&[
        ([0.319, 0.45], [-0.3, 1.0]),
        ([0.352, 0.47], [0.2, 1.0]),
        ([0.36, 0.45], [1.0, 0.3]),
        ([0.356, 0.43], [1.0, 0.0]),
        ([0.356, -0.43], [1.0, 0.0]),
        ([0.356, -0.43], [0.0, -1.0]),
        ([0.332, -0.43], [0.0, -1.0]),
        ([0.332, -0.43], [-1.0, 0.0]),
        ([0.319, 0.38], [-1.0, 0.02]),
        ([0.319, 0.45], [-1.0, 0.1]),
        ([0.319, 0.45], [-0.3, 1.0]),
    ]);
    let hub = meshes::lathe(&[
        ([0.0, 0.31], [0.0, 1.0]),
        ([0.05, 0.31], [0.0, 1.0]),
        ([0.062, 0.29], [0.7, 0.7]),
        ([0.095, 0.27], [0.25, 1.0]),
        ([0.105, 0.24], [1.0, 0.2]),
        ([0.105, 0.05], [1.0, 0.0]),
        ([0.105, 0.05], [0.0, -1.0]),
        ([0.0, 0.05], [0.0, -1.0]),
    ]);
    let mut mesh = barrel;
    add(&mut mesh, &hub);
    for spoke in 0..5_u8 {
        for side in [-1.0, 1.0] {
            let turn = std::f32::consts::TAU * f32::from(spoke) / 5.0;
            add(&mut mesh, &arm(turn, side));
        }
    }
    mesh
}

/// One half of a split spoke: a bar from the hub to the barrel that narrows and rises outward.
fn arm(turn: f32, side: f32) -> SyntheticMesh {
    let round = |along: f32, across: f32, height: f32| {
        let (sin, cos) = turn.sin_cos();
        Vec3::new(
            along * cos - across * sin,
            height,
            along * sin + across * cos,
        )
    };
    // At the hub, then at the barrel: how far out, how far aside, how wide, and its two faces.
    let ends = [
        [0.09, 0.022, 0.026, 0.27, 0.12],
        [0.325, 0.062, 0.020, 0.40, 0.27],
    ];
    let mut corners = [[Vec3::ZERO; 4]; 2];
    for (corners, [along, aside, half, high, low]) in corners.iter_mut().zip(ends) {
        let aside = aside * side;
        *corners = [
            round(along, aside - half, high),
            round(along, aside + half, high),
            round(along, aside + half * 1.25, low),
            round(along, aside - half * 1.25, low),
        ];
    }
    let [near, far] = corners;
    let mut mesh = SyntheticMesh {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    let middle = (near.iter().sum::<Vec3>() + far.iter().sum::<Vec3>()) / 8.0;
    let mut face = |corners: [Vec3; 4]| {
        let [a, b, c, d] = corners;
        let normal = (c - a).cross(d - b).normalize();
        let centre = (a + b + c + d) / 4.0;
        let flip = normal.dot(centre - middle) < 0.0;
        let corners = if flip { [d, c, b, a] } else { corners };
        let normal = if flip { -normal } else { normal };
        let base = u32::try_from(mesh.vertices.len()).expect("a few corners");
        for corner in corners {
            mesh.vertices
                .push(meshes::vertex(corner, normal, [0.0, 0.0]));
        }
        mesh.indices
            .extend([0, 1, 2, 0, 2, 3].map(|corner| base + corner));
    };
    for at in 0..4 {
        let next = (at + 1) % 4;
        face([near[at], near[next], far[next], far[at]]);
    }
    face(near);
    face(far);
    mesh
}

fn add(mesh: &mut SyntheticMesh, other: &SyntheticMesh) {
    let base = u32::try_from(mesh.vertices.len()).expect("a small mesh");
    mesh.vertices.extend(
        other
            .vertices
            .iter()
            .copied()
            .map(|vertex: SyntheticVertex| vertex),
    );
    mesh.indices
        .extend(other.indices.iter().map(|index| base + index));
}

#[cfg(test)]
mod tests {
    use thrum_render::synthetic::mesh_rows::MeshRows;

    use super::*;
    use crate::{Body3d, Camera3d, Game, Ground, ModelAsset, Query, Scene, physics3d, vec3};

    const HOOP: ModelAsset = ModelAsset::new("hoop", [-0.1, -0.3, -0.3], [0.1, 0.3, 0.3]);

    /// A yard with a car in it, which goes ahead at 20 metres a second as it steers right.
    fn moving(car: &Car) -> crate::Result<(TestGame, Entity)> {
        let mut game = Game::new("Yard")
            .scene(|scene: &mut Scene| {
                scene.camera(Camera3d::default());
                scene.ground(Ground::flat().on(crate::Layer::new("road")));
                scene.rules(physics3d::step);
            })
            .test()?;
        let car = game.spawn((
            Transform3d::at(0, 0.55, 0),
            Body3d::dynamic().mass(1200).moving(vec3(0, 0, -20)),
            Collider3d::cuboid(1.7, 0.7, 4),
            *car,
        ))?;
        for _ in 0..40 {
            let mut driven = game.get::<Car>(car)?;
            driven.drive(1, 0, 0.4);
            game.set(car, driven)?;
            game.step()?;
        }
        Ok((game, car))
    }

    fn rows(game: &TestGame, share: f32) -> Vec<RenderRow> {
        let page = game.runtime.latest().unwrap();
        let mut wheels = Wheels::new(Wheels::cars_in(game, 256), 1000, 50);
        let mut materials = vec![Covered::from(Material::matte(Color::WHITE)); 50];
        materials.extend(wheels.materials());
        wheels.follow(&page, |_| 7, &mut materials, |_| ());
        let mut rows = Vec::new();
        let showing = game.standing(&page).showing(share, None);
        let shelf = Shelf::new(MeshRows::new(vec![Mesh::Cuboid.build()]), 1 << 27, &[]);
        wheels.place(game, &page, showing, &shelf, |row| rows.push(row));
        rows
    }

    #[test]
    fn a_car_stands_on_wheels_that_roll_and_steer_between_ticks() -> crate::Result {
        let (game, car) = moving(&Car::four_wheels(1.5, 2.6, 0.34))?;
        let tyres = |share| {
            let rows = rows(&game, share);
            assert_eq!(rows.len(), 12);
            [0, 3, 6, 9].map(|at| rows[at])
        };
        let basis = |row: &RenderRow| row.basis.unwrap().map(Vec3::from_array);
        let shares: Vec<_> = [0.0, 0.25, 0.5, 0.75, 1.0].map(tyres).into();
        for tyres in &shares {
            for (at, tyre) in tyres.iter().enumerate() {
                #[expect(clippy::cast_possible_truncation, reason = "a place in a yard")]
                let height = tyre.position[1] as f32;
                assert!((height - 0.34).abs() < 0.02, "wheel {at} is at {height} m");
                // Its outside looks away from the car, whichever side it is on.
                let out = basis(tyre)[1];
                assert!(out.x * if at % 2 == 0 { -1.0 } else { 1.0 } > 0.1);
            }
            // The front ones look further back on the right than the back ones, as they steer.
            let [front, back] = [1, 3].map(|at| basis(&tyres[at])[1].normalize());
            assert!(front.z > back.z + 0.005, "{front} and {back}");
        }
        // It rolls forward by more than a radian in a tick, and a pulled wheel a little more.
        let goes = game.get::<Car>(car)?.speed().float() / 60.0 / 0.34;
        let up = |tyres: &[RenderRow; 4]| basis(&tyres[3])[0].normalize();
        let turned: f32 = shares
            .windows(2)
            .map(|two| {
                let [from, to] = [up(&two[0]), up(&two[1])];
                let axle = basis(&two[1][3])[1].normalize();
                from.cross(to).dot(axle).atan2(from.dot(to))
            })
            .inspect(|step| assert!((step * 4.0 + goes).abs() < 0.2, "{step} radians"))
            .sum();
        assert!(goes > 1.0 && (turned + goes).abs() < 0.2, "{turned}");
        Ok(())
    }

    #[test]
    fn a_wheel_of_the_games_own_lies_on_its_side_or_is_the_catalogs() -> crate::Result {
        let own = Model::cylinder(0.34, 0.2).material(Color::RED);
        let (game, _) = moving(&Car::four_wheels(1.5, 2.6, 0.34).wheel(own))?;
        let drawn = rows(&game, 1.0);
        assert_eq!(drawn.len(), 4);
        for row in &drawn {
            let axle = Vec3::from_array(row.basis.unwrap()[1]);
            assert!((axle.length() - 0.2).abs() < 1e-3 && axle.y.abs() < 0.02);
            assert_eq!((row.mesh, row.material), (Some(Mesh::Tube as u32), 54));
        }
        let (game, _) = moving(&Car::four_wheels(1.5, 2.6, 0.34).wheel(Model::new(HOOP)))?;
        assert_eq!(rows(&game, 1.0).len(), 0);
        let page = game.runtime.latest().unwrap();
        let mut keys = Vec::new();
        let showing = game.standing(&page).showing(1.0, None);
        from_assets(&game, &page, showing, |_, shown| {
            let out = shown.pose.rotation.axes()[0].f32()[0];
            assert!(out.abs() > 0.1 && (out > 0.0) == (keys.len() % 2 == 1));
            keys.push(shown.key);
        });
        keys.dedup();
        assert_eq!(keys.len(), 4);
        Ok(())
    }

    #[test]
    fn a_crowd_of_cars_is_told_once_of_the_wheels_that_are_not_drawn() -> crate::Result {
        let mut game = Game::new("Rally")
            .scene(|scene: &mut Scene| {
                scene.camera(Camera3d::default());
                scene.rules(|_: Query<'_, &Car>| ());
            })
            .test()?;
        let mut wheels = Wheels::new(Wheels::cars_in(&game, 256), 1000, 50);
        let mut told = |game: &TestGame| {
            wheels.follow(&game.runtime.latest().unwrap(), |_| 7, &mut [], |_| ());
            (wheels.cars.len(), wheels.take_notice())
        };
        let car = Car::four_wheels(1.5, 2.6, 0.34);
        let enter = |game: &mut TestGame, car: Car, count: u32| {
            for _ in 0..count {
                game.spawn((Transform3d::ORIGIN, car))?;
            }
            game.step()
        };
        // Those with a model of the game's own take no row.
        enter(&mut game, car.wheel(Model::new(HOOP)), 3)?;
        enter(&mut game, car, CARS)?;
        assert_eq!(told(&game), (64, None));
        enter(&mut game, car, 1)?;
        let (drawn, said) = told(&game);
        assert!(drawn == 64 && said.unwrap().contains("64 cars"));
        for _ in 0..3 {
            game.step()?;
            assert_eq!(told(&game), (64, None));
        }
        Ok(())
    }
}
