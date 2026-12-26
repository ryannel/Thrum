//! The woods that a 3D level holds.
//!
//! The level says where each plant stands; this only shows it, as the model of a file or as shapes,
//! and brings it the same gusts that rules read and grass leans in.

use std::{
    cell::RefCell,
    sync::{Arc, OnceLock},
};

use glam::{Mat3, Vec3};
use thrum_asset_gpu::{
    ModelInstances,
    wood::{PlantForm, PlantShape, Planted, Planting, WoodAir, WoodFeed},
};
use thrum_render::{contribution::ScenePlace, extract::SourceTick, synthetic::SyntheticMesh};

use super::super::{super::hosted_assets::AssetReader, lands, made, meshes::Mesh, props, solids};
use crate::{LevelPiece, Model, Pose3d, TestGame, Transform3d, frame::model::Solid, level3d};

/// The plants that a picture shows.
pub(super) struct Woods {
    place: ScenePlace,
    feed: WoodFeed,
    shown: RefCell<Shown>,
}

#[derive(Default)]
struct Shown {
    woods: Vec<(LevelPiece, Arc<level3d::Wood>)>,
    /// The list that holds the models of files.
    models: Option<ModelInstances>,
    /// Whether anything draws them yet. A game without a wood prepares nothing for one.
    drawn: bool,
}

/// Make a place for the woods, and what draws them if the level has some.
pub(super) fn prepare(game: &TestGame) -> (Woods, ScenePlace) {
    let woods = Woods {
        place: ScenePlace::default(),
        feed: WoodFeed::default(),
        shown: RefCell::default(),
    };
    if game.authority.state.level3d.woods().next().is_some() {
        woods.draw(&mut woods.shown.borrow_mut());
    }
    let place = woods.place.clone();
    (woods, place)
}

impl Woods {
    fn draw(&self, shown: &mut Shown) {
        if !shown.drawn {
            shown.drawn = true;
            let wood = thrum_asset_gpu::wood::Wood::new(self.feed.clone());
            self.place.put(Some(Box::new(wood)));
        }
    }

    /// Bring the woods to the level and the weather of a picture.
    pub(super) fn show(
        &self,
        game: &TestGame,
        assets: &AssetReader,
        source: SourceTick,
        alpha: f32,
    ) {
        let shown = &mut *self.shown.borrow_mut();
        let woods = || game.authority.state.level3d.woods();
        let list = assets.props.as_deref().map(props::Props::list);
        let same_list = match (&shown.models, &list) {
            (Some(shown), Some(list)) => shown.is(list),
            (None, None) => true,
            _ => false,
        };
        let same = same_list
            && woods()
                .map(|(piece, wood)| (piece, wood.key()))
                .eq(shown.woods.iter().map(|(piece, wood)| (*piece, wood.key())));
        if !same {
            let held = woods().map(|(piece, wood)| (piece, Arc::clone(wood)));
            shown.woods = held.collect();
            shown.models = list;
            let plantings: Vec<_> = shown
                .woods
                .iter()
                .filter_map(|(piece, wood)| {
                    Some(Planting {
                        id: piece.0,
                        key: wood.key(),
                        form: form(wood, assets)?,
                        places: wood.places().iter().map(planted).collect(),
                    })
                })
                .collect();
            self.feed.show(plantings);
        }
        if shown.woods.is_empty() {
            return;
        }
        self.draw(shown);
        let air = lands::air(game, source, alpha);
        let seconds = air.seconds;
        self.feed.blow(WoodAir {
            wind: Arc::new(move |at| {
                #[expect(clippy::cast_possible_truncation, reason = "a share of the wind")]
                let gust = air.gust(at) as f32;
                air.wind.map(|axis| axis * gust)
            }),
            seconds,
        });
    }
}

fn planted(place: &Transform3d) -> Planted {
    let across = place.rotation.axes()[0].f32();
    Planted {
        at: place.position.f32(),
        turn: [across[0], -across[2]],
        scale: place.scale.float(),
    }
}

/// How one plant looks, or nothing for the model of a file that the game does not have.
fn form(wood: &level3d::Wood, assets: &AssetReader) -> Option<PlantForm> {
    let model = wood.model();
    if let Solid::Asset(_) = model.solid {
        let props = assets.props.as_deref()?;
        let (index, stands) = props.stands(model, &assets.catalog.models)?;
        return Some(PlantForm::File {
            models: props.list(),
            model: index,
            stands: stands.to_cols_array_2d(),
            look: props::look(model.material),
        });
    }
    let first = (*model, Transform3d::ORIGIN);
    let shapes = std::iter::once(&first).chain(wood.more());
    let shapes = shapes.map(|(model, at)| (shape(model, *at), props::look(model.material)));
    Some(PlantForm::Shapes(shapes.collect()))
}

/// A model of a shape as one mesh in metres, with the plant's foot at the origin.
fn shape(model: &Model, at: Transform3d) -> PlantShape {
    static MESHES: OnceLock<Vec<SyntheticMesh>> = OnceLock::new();
    let meshes = MESHES.get_or_init(|| Mesh::ALL.map(Mesh::build).into());
    let made = match model.solid {
        Solid::Made(made) => Some(made::planted(made)),
        _ => None,
    };
    let pose = Pose3d::sample(at, None, 1.0, false, false);
    let mut shape = PlantShape::default();
    for part in solids::parts(model, pose, [at.scale.float(); 3]) {
        let engines = || &meshes[part.engines_mesh() as usize];
        let mesh = made.as_ref().unwrap_or_else(engines);
        let basis = Mat3::from_cols_array_2d(&part.basis);
        let facing = basis.inverse().transpose();
        let first = u32::try_from(shape.positions.len()).unwrap_or(0);
        for vertex in &mesh.vertices {
            let at = basis * Vec3::from_array(vertex.position) + Vec3::from_array(part.position);
            shape.positions.push(at.to_array());
            let normal = facing * Vec3::from_array(vertex.normal);
            shape.normals.push(normal.normalize_or(Vec3::Y).to_array());
        }
        shape
            .indices
            .extend(mesh.indices.iter().map(|index| first + *index));
    }
    shape
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Angle, vec3};

    #[test]
    fn a_plant_of_shapes_stands_on_its_foot_and_turns_as_its_place_does() {
        for model in [Model::cone(2, 6), Model::cylinder(2, 6).tapered(0.5)] {
            let crown = shape(&model.standing(), Transform3d::at(0, 1, 0));
            let heights = crown.positions.iter().map(|at| at[1]);
            let (low, high) = heights.fold((9.0_f32, 0.0_f32), |(low, high), y| {
                (low.min(y), high.max(y))
            });
            assert!(
                (low - 1.0).abs() < 1e-4 && (high - 7.0).abs() < 1e-4,
                "{low} to {high}"
            );
            assert!(
                crown
                    .indices
                    .iter()
                    .all(|at| (*at as usize) < crown.positions.len())
            );
            for corner in crown.indices.chunks(3) {
                let [a, b, c] =
                    [0, 1, 2].map(|at| Vec3::from(crown.positions[corner[at] as usize]));
                let normal = Vec3::from(crown.normals[corner[0] as usize]);
                let faces = (b - a).cross(c - a);
                assert!(faces.dot(normal) >= -1e-5, "a triangle faces in");
            }
        }

        let place = Transform3d::at(3, 0, 5)
            .turned_y(Angle::degrees(40))
            .scaled(2);
        let Planted {
            at,
            turn: [cos, sin],
            scale,
        } = planted(&place);
        let [x, z] = [0.7_f32, -0.2];
        let own = [cos * x + sin * z, cos * z - sin * x].map(|along| along * scale);
        let ruled =
            (place.position + place.rotation.rotate(vec3(0.7, 0, -0.2)) * place.scale).f32();
        assert!(
            (own[0] + at[0] - ruled[0]).abs() < 1e-3 && (own[1] + at[2] - ruled[2]).abs() < 1e-3
        );
    }
}
