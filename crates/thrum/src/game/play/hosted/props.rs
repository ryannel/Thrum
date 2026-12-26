//! What shows a model from the game's assets, an entity or a piece of the level, as copies the
//! cooked contribution draws.
//!
//! The list is written once for each picture, after its frame functions. Only a game whose
//! catalog has models names the code that draws it: the catalog's own source installs it.
use std::{cell::RefCell, collections::BTreeSet, sync::OnceLock};

use glam::{Mat3, Mat4, Vec3};
use thrum_asset_gpu::{
    InstanceClip, InstanceClips, InstanceLook, InstancePose, InstancedModel, ModelInstance,
    ModelInstances,
};
use thrum_render::extract::SourceTick;

use super::{Source, solids::Solids};
use crate::{
    Entity, Model, ModelClip, Num, Pose3d, TestGame,
    data::Stored,
    frame::{
        held::Shrink,
        model::{Cover, Material, PlayedPose, Solid},
    },
    game::{assets::CatalogModel, figures},
    level3d::{Drawn, Held},
};

/// Sets the pieces' keys apart from the entities', which are 32 bits long.
const PIECES: u64 = 1 << 63;

/// The piece of the level that a copy shows, or none for an entity's, whose key is its slot.
#[cfg(feature = "dev")]
pub(super) const fn piece_of(key: u64) -> Option<u64> {
    if key & PIECES == 0 {
        None
    } else {
        Some(key & !PIECES)
    }
}

/// How much brighter than white a surface with a glow of one is.
const GLOW: f32 = 2.5;

type Draw = fn(Vec<InstancedModel>) -> ModelInstances;
static DRAW: OnceLock<Draw> = OnceLock::new();

/// Have this program draw models. The generated catalog calls it when it has one.
pub(crate) fn install() {
    let _first = DRAW.set(ModelInstances::new);
}

/// The copies of one picture and the joints of those that walk, kept from picture to picture.
type Lists = (Vec<ModelInstance>, Vec<[[f32; 4]; 4]>);

/// The models of a running 3D game.
pub(in crate::game::play) struct Props {
    list: ModelInstances,
    spare: RefCell<Lists>,
    /// The mistakes already told, by asset and clip.
    told: RefCell<BTreeSet<(u128, u128)>>,
}

impl Props {
    /// Prepare a list of the catalog's models, or `None` for a catalog without any.
    pub(in crate::game::play) fn new(models: &[CatalogModel]) -> Option<Self> {
        let draw = DRAW.get().filter(|_| !models.is_empty())?;
        let models = models
            .iter()
            .map(|model| InstancedModel {
                name: model.name.clone(),
                clips: model.clips.iter().map(|clip| clip.name.clone()).collect(),
                walks: model.no_figure.is_none(),
                cloths: model.cloths.clone(),
            })
            .collect();
        Some(Self {
            list: draw(models),
            spare: RefCell::default(),
            told: RefCell::default(),
        })
    }

    /// The list to attach to the cooked contribution.
    pub(in crate::game::play) fn list(&self) -> ModelInstances {
        self.list.clone()
    }

    /// The place of a planted model in the list, and what stands it on a plant's foot.
    #[cfg(feature = "outdoors")]
    pub(super) fn stands(&self, model: &Model, models: &[CatalogModel]) -> Option<(usize, Mat4)> {
        let Solid::Asset(asset) = model.solid else {
            return None;
        };
        let id = asset.name.id;
        let index = models.iter().position(|model| model.id == id);
        if index.is_none() {
            self.tell(id, 0, || {
                crate::game::assets::missing_model("a planting", asset)
            });
        }
        let shown = Shown {
            model,
            material: model.material,
            pose: Pose3d::sample(crate::Transform3d::ORIGIN, None, 1.0, false, false),
            scale: [1.0; 3],
            played: None,
            figure: None,
            held: None,
            key: 0,
            life: 0,
            of_carrier: false,
        };
        index.map(|index| (index, transform(&shown, &models[index], asset)))
    }

    /// Say once that something cannot be shown, and why.
    fn tell(&self, asset: u128, clip: u128, error: impl FnOnce() -> crate::Error) {
        if self.told.borrow_mut().insert((asset, clip)) {
            crate::notice::say(&error().to_string());
        }
    }
}

/// One copy of an asset in a picture.
pub(super) struct Shown<'a> {
    pub(super) model: &'a Model,
    pub(super) material: Material,
    pub(super) pose: Pose3d,
    /// The scale on each of the model's own axes, the pose's included.
    pub(super) scale: [f32; 3],
    pub(super) played: Option<PlayedPose>,
    /// How its body has it, when it is a figure.
    pub(super) figure: Option<figures::host::Drawn<'a>>,
    /// How a model in the player's hand is drawn from that pose.
    pub(super) held: Option<Shrink>,
    pub(super) key: u64,
    pub(super) life: u64,
    /// It is somebody who carries a lamp, or is attached to them.
    pub(super) of_carrier: bool,
}

/// The level's pieces that show an asset, where the level holds them.
fn pieces(level: &Held, time: (u64, f32, u32)) -> impl Iterator<Item = Shown<'_>> {
    let (tick, alpha, rate) = time;
    level.drawn().filter_map(move |(piece, drawn)| {
        let Drawn::Model(model, at) = drawn else {
            return None;
        };
        matches!(model.solid, Solid::Asset(_)).then(|| Shown {
            model,
            material: model.material,
            pose: Pose3d::sample(at, None, 1.0, false, false),
            scale: [at.scale.float(); 3],
            played: model.played.map(|played| played.pose(tick, alpha, rate)),
            figure: None,
            held: None,
            key: PIECES | piece.0,
            life: 1,
            of_carrier: false,
        })
    })
}

/// Where a model's own file coordinates are in the world.
fn transform(shown: &Shown<'_>, file: &CatalogModel, own: crate::ModelAsset) -> Mat4 {
    // A figure is turned from the front of its own file, which its feet give away, to the way an
    // entity faces. Any other model says so itself.
    let (own_turn, front) = shown.figure.map_or_else(
        || (shown.model.facing(), 0.0),
        |figure| (crate::Rot3::IDENTITY, figure.front),
    );
    let rotation = shown.pose.rotation * own_turn;
    let axis = |x, y, z| Vec3::from_array(rotation.rotate(crate::vec3(x, y, z)).f32());
    let axes = [axis(1, 0, 0), axis(0, 1, 0), axis(0, 0, 1)];
    let front = Mat3::from_rotation_y(front);
    let axes = Mat3::from_cols_array_2d(&axes.map(|axis| axis.to_array())) * front;
    let axes = [axes.x_axis, axes.y_axis, axes.z_axis];
    let by = Vec3::from_array(shown.model.stretch(own).f32()) * Vec3::from_array(shown.scale);
    let mut origin = Vec3::from_array(shown.pose.position);
    if shown.model.stance.standing {
        // The box is the file's as it was last cooked, so an edited model still stands.
        let [low, high] = [file.low, file.high].map(Vec3::from_array);
        let mut foot = ((low + high) * 0.5).with_y(low.y);
        if shown.model.stance.tip != crate::Angle::ZERO {
            // One that leans stands on its lowest corner, as its collider does.
            foot = (low + high) * 0.5;
            let up = Vec3::from_array(shown.pose.rotation.axes()[1].f32());
            origin += up * (shown.model.reaches_down().float() * shown.scale[1]);
        }
        let foot = foot * by;
        origin -= axes[0] * foot.x + axes[1] * foot.y + axes[2] * foot.z;
    }
    Mat4::from_cols(
        (axes[0] * by.x).extend(0.0),
        (axes[1] * by.y).extend(0.0),
        (axes[2] * by.z).extend(0.0),
        origin.extend(1.0),
    )
}

pub(super) fn look(material: Material) -> InstanceLook {
    let [r, g, b, _] = material.color.0.map(Num::float);
    if material.cover == Cover::Own {
        return InstanceLook::Own([r, g, b].map(|channel| channel.max(0.0)));
    }
    let shine = material.glow.float() * GLOW;
    InstanceLook::Painted {
        colour: [r, g, b].map(|channel| channel.clamp(0.0, 1.0)),
        roughness: material.roughness.float().clamp(0.0, 1.0),
        metalness: f32::from(u8::from(material.metal)),
        glow: [r * shine, g * shine, b * shine],
    }
}

impl Props {
    /// Add one copy to a picture's list, if the model is an asset.
    pub(super) fn add(
        &self,
        (into, joints): (&mut Vec<ModelInstance>, &mut Vec<[[f32; 4]; 4]>),
        models: &[CatalogModel],
        shown: &Shown<'_>,
    ) {
        let Solid::Asset(asset) = shown.model.solid else {
            return;
        };
        let id = asset.name.id;
        let Some(index) = models.iter().position(|model| model.id == id) else {
            self.tell(id, 0, || {
                crate::game::assets::missing_model("a rule", asset)
            });
            return;
        };
        let file = &models[index];
        let transform = transform(shown, file, asset);
        let volume = transform.determinant();
        if !(transform.is_finite() && volume.is_finite() && volume.abs() > 1e-18) {
            return;
        }
        let drawn = shown.held.map_or(transform, |held| {
            let [x, y, z, at] = transform.to_cols_array_2d();
            let axes = [x, y, z].map(|[x, y, z, _]| [x, y, z]);
            let [x, y, z] = held
                .basis(axes)
                .map(|axis| Vec3::from_array(axis).extend(0.0));
            let at = held.point([at[0], at[1], at[2]]);
            Mat4::from_cols(x, y, z, Vec3::from_array(at).extend(1.0))
        });
        let clip = |(clip, seconds, looping): (ModelClip, f32, bool)| {
            let found = file.clips.iter().position(|own| own.id == clip.clip.id);
            if found.is_none() {
                self.tell(id, clip.clip.id, || {
                    crate::game::assets::missing_model_clip("a rule", asset, clip)
                });
            }
            found.map(|clip| InstanceClip {
                clip,
                seconds,
                looping,
            })
        };
        let pose = shown.played.and_then(|played| {
            Some(InstancePose::Clips(InstanceClips {
                to: clip(played.to)?,
                from: played.from.and_then(clip),
                blend: played.blend,
            }))
        });
        // A figure's body has what its model plays in it, unless a frame function plays it.
        let walked = shown.figure.filter(|figure| !figure.joints.is_empty());
        let walked = walked.map(|walked| {
            let first = joints.len();
            joints.extend_from_slice(walked.joints);
            InstancePose::Joints {
                first,
                reach: walked.reach,
                worn: walked.worn,
            }
        });
        let pose = walked.or(pose);
        into.push(ModelInstance {
            model: index,
            key: shown.key,
            life: shown.life,
            transform: drawn.to_cols_array_2d(),
            look: look(shown.material),
            pose,
            normals: shown
                .held
                .map(|_| Mat3::from_mat4(transform).to_cols_array_2d()),
            casts_shadows: shown.held.is_none(),
            of_carrier: shown.of_carrier,
        });
    }

    /// Write the list of one picture, and say which models it shows.
    fn show(
        &self,
        models: &[CatalogModel],
        solids: &Solids,
        game: &TestGame,
        source: SourceTick,
        alpha: f32,
    ) -> BTreeSet<usize> {
        let Some(page) = game
            .runtime
            .latest()
            .filter(|page| page.id().tick == source.tick && page.timeline() == source.timeline)
        else {
            return BTreeSet::new();
        };
        let looks = game.screen.looks.borrow();
        let showing = game.standing(&page).showing(alpha, Some(&looks));
        let (mut list, mut joints) = self.spare.take();
        page.visit(|handle, _| {
            let (Some(id), Some(model)) = (
                page.stable_id(handle.slot),
                page.component::<Stored<Model>>(handle),
            ) else {
                return;
            };
            if !matches!(model.0.solid, Solid::Asset(_)) {
                return;
            }
            let entity = Entity(id.0);
            let Some(shown) = game
                .shown_model(showing, entity)
                .filter(|shown| !shown.hidden)
            else {
                return;
            };
            if game.screen.figures.waits(entity) {
                return;
            }
            let own = shown.model.material;
            let material = looks
                .models
                .get(entity)
                .map_or(own, |dressing| dressing.material(own));
            let shown = Shown {
                model: &shown.model,
                material,
                pose: shown.pose,
                scale: shown.scale,
                played: shown.played,
                figure: game.screen.figures.drawn(entity),
                held: shown.held,
                key: u64::from(handle.slot),
                life: solids.life(handle, shown.held.is_some()),
                of_carrier: looks.lamps.carries(entity),
            };
            self.add((&mut list, &mut joints), models, &shown);
        });
        super::wheels::from_assets(game, &page, showing, |handle, wheel| {
            let shown = Shown {
                model: &wheel.model,
                material: wheel.model.material,
                pose: wheel.pose,
                scale: wheel.scale,
                played: None,
                figure: None,
                held: None,
                key: wheel.key,
                life: solids.life(handle, false),
                of_carrier: false,
            };
            self.add((&mut list, &mut joints), models, &shown);
        });
        let state = &game.authority.state;
        let time = (
            state.tick_number(source.tick),
            state.way_through(alpha),
            game.authority.program.rate(),
        );
        for piece in pieces(&state.level3d, time) {
            self.add((&mut list, &mut joints), models, &piece);
        }
        // One by one: collected at once, a set first lists and sorts every copy.
        let mut shown = BTreeSet::new();
        for copy in &list {
            shown.insert(copy.model);
        }
        for (_, wood) in state.level3d.woods() {
            if let Solid::Asset(asset) = wood.model().solid {
                shown.extend(models.iter().position(|model| model.id == asset.name.id));
            }
        }
        self.spare.replace(self.list.show_posed(list, joints));
        shown
    }
}

impl Source {
    /// Give the figures the gaits and the cloths that the renderer holds.
    pub(super) fn lend_gaits(&self, game: &mut TestGame) {
        let Some(props) = &self.assets.props else {
            return;
        };
        for (index, model) in self.assets.catalog.models.iter().enumerate() {
            if model.no_figure.is_none()
                && let Some(gaits) = props.list.gaits(index)
            {
                let garments = props.list.garments(index);
                let clips = props.list.clips(index);
                let figures = &mut game.screen.figures;
                figures.take_gaits(model.id, gaits, garments, &clips);
            }
        }
    }

    /// Show the picture's models.
    pub(super) fn show_props(&self, source: SourceTick, alpha: f32) {
        if let (Some(props), Some(solids)) = (&self.assets.props, &self.solids) {
            let models = &self.assets.catalog.models;
            let shown = props.show(models, solids, &self.game.borrow_mut(), source, alpha);
            if let Some(loading) = &self.assets.loading {
                loading.borrow_mut().shown(&shown);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, ModelAsset, Transform3d};

    const CART: ModelAsset = ModelAsset::new("cart", [0.0, 1.0, 0.0], [2.0, 2.0, 4.0]);

    fn cart() -> CatalogModel {
        CatalogModel::new("cart".into(), [0.0, 1.0, 0.0], [2.0, 2.0, 4.0], Vec::new())
    }

    fn at(model: &Model, point: Vec3) -> Vec3 {
        let pose = Transform3d::at(5, 0, 0).turned_y(crate::Angle::degrees(90));
        let shown = Shown {
            model,
            material: model.material,
            pose: Pose3d::sample(pose, None, 1.0, false, false),
            scale: [1.0; 3],
            played: None,
            figure: None,
            held: None,
            key: 0,
            life: 1,
            of_carrier: false,
        };
        transform(&shown, &cart(), CART).transform_point3(point)
    }

    #[test]
    fn a_model_keeps_its_files_origin_or_stands_on_the_middle_of_its_foot() {
        let near = |got: Vec3, want: [f32; 3]| {
            assert!(got.distance(want.into()) < 1e-5, "{got} is not {want:?}");
        };
        let model = Model::new(CART);
        near(at(&model, Vec3::ZERO), [5.0, 0.0, 0.0]);
        near(at(&model, Vec3::X), [5.0, 0.0, -1.0]);
        let foot = Vec3::new(1.0, 1.0, 2.0);
        near(at(&model.standing(), foot), [5.0, 0.0, 0.0]);
        let tall = model.standing().height(3);
        near(at(&tall, foot), [5.0, 0.0, 0.0]);
        near(at(&tall, foot + Vec3::Y), [5.0, 3.0, 0.0]);
        near(at(&tall, foot + Vec3::Z), [8.0, 0.0, 0.0]);
        let wide = model.size(6, 1, 4);
        near(at(&wide, Vec3::X), [5.0, 0.0, -3.0]);
        // The entity faces -x. A file that faces +z shows its back until it is turned, and its
        // collider turns with it.
        let front = Vec3::new(1.0, 1.0, 4.0);
        near(at(&model, front), [9.0, 1.0, -1.0]);
        let turned = model.turned_y(crate::Angle::degrees(180));
        near(at(&turned, front), [1.0, 1.0, 1.0]);
        near(at(&turned.standing(), front), [3.0, 0.0, 0.0]);
        near(turned.centre().f32().into(), [-1.0, 1.5, -2.0]);
        assert_eq!(turned.collider().parts()[0].offset, turned.centre());
    }

    #[test]
    fn a_levels_file_models_are_shown_where_they_stand() -> crate::Result {
        use crate::prelude::*;
        const ROLL: ModelClip = ModelClip::new("cart", "Roll", 2.0);
        fn build(mut level: LevelMut3d<'_>) {
            level.place(Model::cuboid(1, 1, 1), vec3(9, 0, 0));
            level.place(Model::new(CART).playing(ROLL), vec3(1, 2, 3));
            level.add(
                Model::new(CART).material(Material::matte(Color::RED)),
                Transform3d::at(5, 0, 0).scaled(2),
                Layer::new("solid"),
            );
        }
        let game = Game::new("Yard")
            .scene(|scene: &mut Scene| {
                scene.camera(Camera3d::default());
                scene.on_enter(build);
            })
            .test()?;
        let level = &game.authority.state.level3d;
        let shown: Vec<_> = pieces(level, (30, 1.0, 60)).collect();
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[0].pose.position, [1.0, 2.0, 3.0]);
        assert!(shown[0].played.is_some_and(|played| played.to.1 > 0.4));
        assert_eq!(shown[1].material, Material::matte(Color::RED));
        assert_eq!(shown[1].scale, [2.0; 3]);
        assert!(shown.iter().all(|piece| piece.key > u64::from(u32::MAX)));
        assert_ne!(shown[0].key, shown[1].key);
        Ok(())
    }

    #[test]
    fn a_tint_keeps_the_files_materials_and_a_material_paints_over_them() {
        assert_eq!(look(Model::new(CART).material), InstanceLook::Own([1.0; 3]));
        let InstanceLook::Painted { glow, .. } = look(Material::glowing(Color::WHITE)) else {
            panic!("painted");
        };
        assert_eq!(glow, [GLOW; 3]);
    }
}
