//! What a 3D level shows, as rows that stand still beside the entities' rows.
//!
//! A piece keeps one place for as long as it stands, so putting a piece in or taking one out writes
//! that piece's rows alone. A terrain is a mesh of its own, added to the running scene.
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use glam::Vec3;
use thrum_render::{
    extract::RenderRow,
    synthetic::{
        SyntheticMesh,
        mesh_rows::{MeshRowError, MeshRowGeometry, MeshRowStatus, MeshRows},
    },
};

use crate::{
    Pose3d, Terrain, TestGame,
    level3d::{Drawn, Held, Recipe},
};

use super::{
    made::{For, Near, Shelf},
    meshes::{Mesh, vertex},
    solids::{PARTS, parts, whole},
    surfaces::{Covered, Stands},
};

/// Terrains a running scene keeps a mesh for, though a level has one at a time. A new one takes the
/// place of the one that was shown longest ago.
const TERRAINS: usize = 8;
/// Sets the pieces' identities apart from the entities'.
const PIECES: u128 = 1 << 127;

pub(super) struct LevelModels {
    /// The first of the scene's rows, and of its materials, that belong to the level.
    first: [u32; 2],
    /// Whether a piece stands in each place.
    places: Vec<bool>,
    /// Each standing piece's place.
    held: HashMap<u64, u32>,
    recipe: Option<Arc<Recipe>>,
    rows: Vec<RenderRow>,
    /// A terrain has to be asked for again, once the one before it is drawn.
    waits: bool,
    ground: Ground,
    shelf: Shelf,
    /// How much plainer than they ask the rows' made shapes are.
    eased: u8,
}

/// Whether anything beside these rows draws ground with soils.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Soils {
    Drawn,
    /// Such ground is a mesh here, as any other is, in the colour of the soil that lies everywhere.
    OneColour,
}

/// Which terrains these rows draw.
fn is_mesh(terrain: &Terrain, soils: Soils) -> bool {
    terrain.whole().is_some() || soils == Soils::OneColour
}

impl LevelModels {
    /// The most pieces any 3D scene of a game may hold.
    pub(super) fn places_in(game: &TestGame) -> u32 {
        let limits = game.views.iter().enumerate().filter_map(|(scene, view)| {
            view.camera3d?;
            Some(game.authority.program.level(scene).1)
        });
        u32::try_from(limits.max().unwrap_or(0)).unwrap_or(u32::MAX)
    }

    pub(super) fn new(
        game: &TestGame,
        first_row: u32,
        first_material: u32,
        binding: u64,
        soils: Soils,
    ) -> Self {
        let ground = Ground::new(&game.authority.state.level3d, binding, soils);
        Self {
            shelf: Shelf::new(ground.meshes.clone(), binding, &ground.prepared),
            eased: 0,
            first: [first_row, first_material],
            places: vec![false; Self::places_in(game) as usize],
            held: HashMap::new(),
            recipe: None,
            rows: Vec::new(),
            waits: false,
            ground,
        }
    }

    pub(super) fn places(&self) -> u32 {
        u32::try_from(self.places.len()).unwrap_or(u32::MAX)
    }

    pub(super) fn rows(&self) -> u32 {
        self.places().saturating_mul(PARTS)
    }

    /// The largest buffer the device binds.
    #[cfg(feature = "dev")]
    pub(super) const fn binding(&self) -> u64 {
        self.ground.binding
    }

    /// The meshes the scene is prepared with: the unit shapes, then any terrain standing already.
    pub(super) fn prepared(&self) -> Vec<SyntheticMesh> {
        self.ground.prepared.clone()
    }

    pub(super) fn meshes(&self) -> MeshRows {
        self.ground.meshes.clone()
    }

    /// The meshes of made shapes, the entities' too.
    pub(super) const fn shelf(&self) -> &Shelf {
        &self.shelf
    }

    /// Take each picture's step of a terrain that is being written.
    pub(super) fn settle(&mut self) {
        self.ground.settle();
    }

    pub(super) fn take_notice(&mut self) -> Option<String> {
        self.ground
            .notice
            .take()
            .or_else(|| self.shelf.take_notice())
    }

    /// The piece that a row of the scene belongs to.
    #[cfg(feature = "dev")]
    pub(super) fn piece_of(&self, row: u32) -> Option<u64> {
        let place = row.checked_sub(self.first[0])? / PARTS;
        let held = self.held.iter().find(|(_, of)| **of == place);
        held.map(|(&piece, _)| piece)
    }

    /// The rows of what stands now.
    pub(super) fn standing(&self) -> &[RenderRow] {
        &self.rows
    }

    /// Bring the rows to this level. Each material that changes is written to its place in
    /// `materials`, and named to `changed`.
    pub(super) fn follow(
        &mut self,
        level: &Held,
        materials: &mut [Covered],
        mut changed: impl FnMut(u32),
    ) {
        let same = !self.waits
            && self.eased == self.shelf.eased()
            && self
                .recipe
                .as_ref()
                .is_some_and(|known| Arc::ptr_eq(known, &level.recipe));
        if same {
            return;
        }
        self.recipe = Some(Arc::clone(&level.recipe));
        // Where its shapes do not all fit, they are laid again at once with fewer sides.
        loop {
            self.eased = self.shelf.eased();
            self.lay(level, materials, &mut changed);
            if self.eased == self.shelf.eased() {
                break;
            }
        }
    }

    fn lay(&mut self, level: &Held, materials: &mut [Covered], changed: &mut impl FnMut(u32)) {
        self.waits = false;
        self.shelf.lay_level();
        let before = std::mem::take(&mut self.held);
        self.places.fill(false);
        for (piece, _) in level.drawn() {
            if let Some(&place) = before.get(&piece.0) {
                self.held.insert(piece.0, place);
                self.places[place as usize] = true;
            }
        }
        self.rows.clear();
        let mut free = (0..).zip(&self.places).filter(|(_, taken)| !**taken);
        for (piece, drawn) in level.drawn() {
            if matches!(drawn, Drawn::Terrain(terrain) if !is_mesh(terrain, self.ground.soils)) {
                continue;
            }
            let known = self.held.get(&piece.0).copied();
            // A level never holds more than its scene's limit, which these places are.
            let Some(place) = known.or_else(|| free.next().map(|(place, _)| place)) else {
                debug_assert!(false, "a level piece has no place");
                break;
            };
            self.held.insert(piece.0, place);
            let slot = self.first[1] + place;
            let material = match drawn {
                Drawn::Model(model, at) => {
                    let pose = Pose3d::sample(at, None, 1.0, false, false);
                    let seed = (piece.0 & 0xffff) as u16;
                    let stands = Stands::Level { pose, seed };
                    Covered::new(&whole(model), [at.scale.float(); 3], stands)
                }
                Drawn::Terrain(terrain) => terrain.lowest().into(),
            };
            if let Some(row) = materials.get_mut(slot as usize)
                && *row != material
            {
                *row = material;
                changed(slot);
            }
            let row = |part: usize, position: [f32; 3]| {
                RenderRow::new(
                    self.first[0] + place * PARTS + u32::try_from(part).unwrap_or(0),
                    piece.0,
                    PIECES | u128::from(piece.0),
                    position.map(f64::from),
                    u64::from(slot) + 1,
                )
            };
            match drawn {
                Drawn::Model(model, at) => {
                    let pose = Pose3d::sample(at, None, 1.0, false, false);
                    let model = whole(model);
                    let shown = parts(&model, pose, [at.scale.float(); 3]).enumerate();
                    self.rows.extend(shown.map(|(index, part)| {
                        row(index, part.position)
                            .with_basis(part.basis)
                            .with_mesh(part.mesh(&model, &self.shelf, Near::LEVEL, For::Level))
                    }));
                }
                Drawn::Terrain(terrain) => {
                    let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| axis.to_array());
                    if let Some(mesh) = self.ground.mesh(terrain) {
                        self.rows
                            .push(row(0, [0.0; 3]).with_basis([x, y, z]).with_mesh(mesh));
                    } else {
                        self.waits = self.ground.busy;
                    }
                }
            }
        }
    }
}

/// The meshes a scene's terrains are drawn with.
struct Ground {
    meshes: MeshRows,
    prepared: Vec<SyntheticMesh>,
    /// Each terrain a mesh holds, by its identity: the mesh, and when it was last asked for.
    held: BTreeMap<u128, (u32, u64)>,
    /// How many of them have a mesh at once.
    most: usize,
    asked: u64,
    /// The last terrain asked for has to wait for the device to take the ones before it.
    busy: bool,
    /// The replacement being written, which shows a few pictures after it is asked for.
    writing: Option<u64>,
    /// The largest buffer the device binds.
    binding: u64,
    soils: Soils,
    notice: Option<String>,
}

impl Ground {
    fn new(level: &Held, binding: u64, soils: Soils) -> Self {
        let mut prepared: Vec<_> = Mesh::ALL.map(Mesh::build).into();
        let mut held = BTreeMap::new();
        for (_, drawn) in level.drawn() {
            if let Drawn::Terrain(terrain) = drawn
                && is_mesh(terrain, soils)
            {
                held.insert(terrain.id(), (mesh_index(prepared.len()), 0));
                prepared.push(surface(terrain));
            }
        }
        let spare = TERRAINS.saturating_sub(held.len());
        Self {
            meshes: MeshRows::new(prepared.clone()).with_spare_meshes(spare),
            prepared,
            most: held.len().max(TERRAINS),
            held,
            asked: 0,
            busy: false,
            writing: None,
            binding,
            soils,
            notice: None,
        }
    }

    /// The mesh of a terrain, made when no mesh holds it. `None` for a terrain that is too large to
    /// draw, or while the device takes the ones before it.
    fn mesh(&mut self, terrain: &Terrain) -> Option<u32> {
        self.asked += 1;
        self.busy = self.writing.is_some();
        if let Some((mesh, asked)) = self.held.get_mut(&terrain.id()) {
            *asked = self.asked;
            return Some(*mesh);
        }
        if self.busy {
            return None;
        }
        if terrain.whole().is_none() {
            self.notice = Some(
                "a terrain with soils is drawn in the colour of its first one, because no scene of \
                 this game stands on such ground and the game started without. Give it to \
                 `scene.ground`, or load it in the first scene's `on_enter`."
                    .to_owned(),
            );
        }
        let made = MeshRowGeometry::new(surface(terrain), self.binding).and_then(|geometry| {
            if self.held.len() < self.most
                && let Ok(mesh) = self.meshes.add(geometry.clone())
            {
                return Ok(mesh);
            }
            let oldest = self.held.iter().min_by_key(|(_, (_, asked))| *asked);
            let (&oldest, &(mesh, _)) = oldest.ok_or(MeshRowError::Capacity)?;
            let row = (mesh as usize, geometry);
            self.meshes.prepare(self.asked, vec![row])?;
            self.writing = Some(self.asked);
            self.held.remove(&oldest);
            Ok(mesh)
        });
        match made {
            Ok(mesh) => {
                self.held.insert(terrain.id(), (mesh, self.asked));
                Some(mesh)
            }
            // The mesh to replace has not reached the device yet.
            Err(MeshRowError::UnknownMesh) => {
                self.busy = true;
                None
            }
            Err(_) => {
                self.refuse();
                None
            }
        }
    }

    fn refuse(&mut self) {
        self.notice = Some(
            "a terrain is too large to draw on this device; it is still solid. Use fewer heights, \
             further apart."
                .to_owned(),
        );
    }

    /// Show a replacement once it has been written, and say when the device had no room for one.
    fn settle(&mut self) {
        if let Some(writing) = self.writing {
            match self.meshes.status(writing) {
                Some(MeshRowStatus::Ready) => _ = self.meshes.offer(writing),
                Some(MeshRowStatus::Writing) => {}
                Some(MeshRowStatus::Refused { .. }) => {
                    self.writing = None;
                    self.refuse();
                }
                Some(MeshRowStatus::Committed) | None => self.writing = None,
            }
        }
        let refused = |&(mesh, _): &(u32, u64)| {
            matches!(
                self.meshes.mesh_status(mesh),
                Some(MeshRowStatus::Refused { .. })
            )
        };
        if self.held.values().any(refused) {
            self.held.retain(|_, held| !refused(held));
            self.refuse();
        }
    }
}

fn mesh_index(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// How far a terrain's edge goes down below its lowest height, so that it has a thickness.
const DEPTH: f32 = 1.0;

/// The closed solid under a terrain's heights. Each cell is the two triangles it is stood on.
fn surface(terrain: &Terrain) -> SyntheticMesh {
    let (width, depth) = terrain.size();
    let cell = terrain.cell().float();
    let origin = Vec3::from_array(terrain.origin().f32());
    let heights: Vec<f32> = terrain
        .heights()
        .iter()
        .map(|height| f32::from_bits(height.to_bits()))
        .collect();
    let floor = heights.iter().copied().fold(f32::INFINITY, f32::min) - DEPTH;
    let height = |x: usize, z: usize| heights[z.min(depth - 1) * width + x.min(width - 1)];
    #[expect(
        clippy::cast_precision_loss,
        reason = "a grid has a few thousand cells a side"
    )]
    let place =
        |x: usize, z: usize, y: f32| origin + Vec3::new(x as f32 * cell, y, z as f32 * cell);
    let mut mesh = SyntheticMesh {
        vertices: Vec::with_capacity(width * depth + 8 * (width + depth)),
        indices: Vec::with_capacity(6 * width * depth + 24 * (width + depth)),
    };
    for z in 0..depth {
        for x in 0..width {
            let slope =
                |low: f32, high: f32, cells: usize| (low - high) / (cells.max(1) as f32 * cell);
            let (west, north) = (x.saturating_sub(1), z.saturating_sub(1));
            let (east, south) = ((x + 1).min(width - 1), (z + 1).min(depth - 1));
            let normal = Vec3::new(
                slope(height(west, z), height(east, z), east - west),
                1.0,
                slope(height(x, north), height(x, south), south - north),
            );
            mesh.vertices.push(vertex(
                place(x, z, height(x, z)),
                normal.normalize(),
                [0.0; 2],
            ));
        }
    }
    for z in 0..depth - 1 {
        for x in 0..width - 1 {
            let [a, b, c, d] = [(x, z), (x + 1, z), (x, z + 1), (x + 1, z + 1)]
                .map(|(x, z)| mesh_index(z * width + x));
            mesh.indices.extend([a, d, b, a, c, d]);
        }
    }
    let mut wall = |corners: [Vec3; 4], normal: Vec3| {
        let base = mesh_index(mesh.vertices.len());
        mesh.vertices
            .extend(corners.map(|corner| vertex(corner, normal, [0.0; 2])));
        mesh.indices
            .extend([0, 1, 2, 0, 2, 3].map(|corner| base + corner));
    };
    // Each side runs with the ground on its left as seen from above.
    let mut side = |from: (usize, usize), to: (usize, usize), normal: Vec3| {
        let [(ax, az), (bx, bz)] = [from, to];
        wall(
            [
                place(ax, az, floor),
                place(bx, bz, floor),
                place(bx, bz, height(bx, bz)),
                place(ax, az, height(ax, az)),
            ],
            normal,
        );
    };
    let (last_x, last_z) = (width - 1, depth - 1);
    for x in 0..last_x {
        side((x + 1, 0), (x, 0), Vec3::NEG_Z);
        side((x, last_z), (x + 1, last_z), Vec3::Z);
    }
    for z in 0..last_z {
        side((0, z), (0, z + 1), Vec3::NEG_X);
        side((last_x, z + 1), (last_x, z), Vec3::X);
    }
    // The underside meets every foot of the sides, so that no edge is left open.
    let middle = mesh_index(mesh.vertices.len());
    let centre = (place(0, 0, floor) + place(last_x, last_z, floor)) / 2.0;
    mesh.vertices.push(vertex(centre, Vec3::NEG_Y, [0.0; 2]));
    let rim = (0..last_x)
        .map(|x| (x, 0))
        .chain((0..last_z).map(|z| (last_x, z)))
        .chain((0..last_x).map(|x| (last_x - x, last_z)))
        .chain((0..last_z).map(|z| (0, last_z - z)));
    let first = mesh_index(mesh.vertices.len());
    mesh.vertices
        .extend(rim.map(|(x, z)| vertex(place(x, z, floor), Vec3::NEG_Y, [0.0; 2])));
    let count = mesh_index(mesh.vertices.len()) - first;
    for foot in 0..count {
        mesh.indices
            .extend([middle, first + foot, first + (foot + 1) % count]);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Camera3d, Color, Game, Layer, LevelMut3d, Material, Model, Result, Scene, Soil, vec3,
    };

    type At = crate::Vec3;

    const SOLID: Layer = Layer::new("solid");

    fn hill(height: i32) -> Terrain {
        Terrain::from_heights([[0, 0, 0, 1], [0, height, 0, 0], [0, 0, 1, 2]], 2)
    }

    #[test]
    fn a_terrain_is_drawn_as_the_closed_ground_it_is_stood_on() {
        let terrain = hill(3);
        let built = surface(&terrain);
        assert_eq!(super::super::meshes::tests::open_edges(&built), 0);
        let (min, max) = built.vertices.iter().fold(
            [Vec3::MAX, Vec3::MIN].into(),
            |(min, max): (Vec3, Vec3), at| {
                let at = Vec3::from_array(at.position);
                (min.min(at), max.max(at))
            },
        );
        assert_eq!((min, max), (vec(-3.0, -1.0, -2.0), vec(3.0, 3.0, 2.0)));
        // Both triangles of a cell share the edge from its lowest corner to its highest.
        assert_eq!(built.indices[..6], [0, 5, 1, 0, 4, 5]);
    }

    fn vec(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }

    #[test]
    fn a_piece_keeps_its_rows_until_it_is_taken_out() -> Result {
        let mut game = Game::new("Yard")
            .scene(|scene: &mut Scene| {
                scene.level_shapes(4);
                scene.camera(Camera3d::default());
            })
            .test()?;
        let mut materials = [Covered::from(Material::matte(Color::WHITE)); 6];
        let mut models = LevelModels::new(&game, 100, 2, 1 << 27, Soils::Drawn);
        let red = Material::matte(Color::RED);
        let [ball, post] = game.run(move |mut level: LevelMut3d<'_>| {
            let ball = level.place(Model::sphere(1), vec3(0, 1, 0));
            level.add_box(At::ZERO, vec3(1, 1, 1), SOLID);
            [
                ball,
                level.add(Model::capsule(1, 4).material(red), vec3(5, 2, 0), SOLID),
            ]
        })?;
        let mut follow = |game: &TestGame, models: &mut LevelModels| {
            let mut changed = Vec::new();
            let level = &game.authority.state.level3d;
            models.follow(level, &mut materials, |material| changed.push(material));
            let rows: Vec<_> = models
                .standing()
                .iter()
                .map(|row| (row.slot, row.mesh))
                .collect();
            (rows, changed)
        };
        // The ball, then the capsule's two ends and its side. A box that is solid only has none.
        let capsule = [(103, Some(4)), (104, Some(4)), (105, Some(2))];
        let (rows, changed) = follow(&game, &mut models);
        assert_eq!(rows[0], (100, Some(1)));
        assert_eq!(rows[1..], capsule);
        assert_eq!(changed, [3], "the ball is white already");

        game.run(move |mut level: LevelMut3d<'_>| assert!(level.remove(ball)))?;
        assert_eq!(follow(&game, &mut models), (capsule.to_vec(), vec![]));
        game.run(move |mut level: LevelMut3d<'_>| {
            assert!(level.remove(post));
            level.add(Model::cuboid(1, 1, 1).material(Color::BLUE), At::UP, SOLID);
        })?;
        assert_eq!(follow(&game, &mut models), (vec![(100, Some(0))], vec![2]));
        assert_eq!(
            models.standing()[0].material,
            3,
            "after the ground and two entities"
        );
        Ok(())
    }

    #[test]
    fn a_terrain_is_added_once_and_waits_for_the_device_to_make_room() -> Result {
        let mut game = Game::new("Dunes")
            .scene(|scene: &mut Scene| scene.camera(Camera3d::default()))
            .test()?;
        let mut materials = vec![Covered::from(Material::matte(Color::WHITE)); 256];
        let mut models = LevelModels::new(&game, 1, 0, 1 << 27, Soils::OneColour);
        for height in (0..9).chain([3, 3]) {
            game.run(move |mut level: LevelMut3d<'_>| {
                level.load(&hill(height).material(Color::GREEN), SOLID);
            })?;
            models.follow(&game.authority.state.level3d, &mut materials, |_| ());
            assert_eq!(materials[0], Material::matte(Color::GREEN).into());
            let drawn = models.standing().first().and_then(|row| row.mesh);
            // Nothing has reached a device here, so the ninth has nothing to take the place of.
            let mesh = mesh_index(Mesh::ALL.len()) + height.unsigned_abs();
            assert_eq!(drawn, (height < 8).then_some(mesh));
            assert_eq!(models.waits, height == 8);
        }
        assert_eq!(models.take_notice(), None);

        let models = LevelModels::new(&game, 1, 0, 1 << 27, Soils::Drawn);
        assert_eq!(
            models.prepared().len(),
            Mesh::ALL.len() + 1,
            "a level that stands already"
        );
        Ok(())
    }

    #[test]
    fn soils_that_nothing_else_draws_are_drawn_in_one_colour_and_said() -> Result {
        let mut game = Game::new("Moor")
            .scene(|scene: &mut Scene| scene.camera(Camera3d::default()))
            .test()?;
        game.run(|mut level: LevelMut3d<'_>| {
            let rock = Soil::new(Color::GREY).steep(20, 30);
            level.load(&hill(2).material(Color::GREEN).soil(rock), SOLID);
        })?;
        let mut materials = vec![Covered::from(Material::matte(Color::WHITE)); 256];
        for (soils, rows) in [(Soils::Drawn, 0), (Soils::OneColour, 1)] {
            let mut models = LevelModels::new(&game, 1, 0, 1 << 27, soils);
            models.ground.held.clear();
            models.follow(&game.authority.state.level3d, &mut materials, |_| ());
            assert_eq!(models.standing().len(), rows);
            assert_eq!(models.take_notice().is_some(), rows == 1);
        }
        assert_eq!(materials[0], Material::matte(Color::GREEN).into());
        Ok(())
    }
}
