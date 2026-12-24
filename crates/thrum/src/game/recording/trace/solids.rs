//! What a traced picture of a 3D scene shows: its view, each model with where it stands on the
//! screen, and what `Draw3d` drew.
use super::{TestGame, Value, json};
use crate::{Data, Model, frame::camera3d::View, game::models::ShownAs};
use glam::{Mat3, Vec3};

pub(super) fn camera(view: View) -> Value {
    json!({"eye": view.eye, "direction": view.forward(), "fov": view.fov})
}

/// The box on the screen around a model, or `None` when a part of it is behind the view.
fn bounds(view: View, extent: [f32; 2], model: Model, shown: &ShownAs) -> Option<[f32; 4]> {
    let on_axes =
        |rotation: crate::Rot3| Mat3::from_cols_array_2d(&rotation.axes().map(crate::Vec3::f32));
    let turned = on_axes(shown.pose.rotation);
    let own = on_axes(model.facing());
    let half = Vec3::from_array(model.size.f32()) * 0.5;
    let middle = Vec3::from_array(model.centre().f32());
    let (mut min, mut max) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for corner in 0..8 {
        let side = |bit: u32| if corner & bit == 0 { -1.0 } else { 1.0 };
        let local = own * (half * Vec3::new(side(1), side(2), side(4))) + middle;
        let point = turned * (local * Vec3::from_array(shown.scale));
        let point = (point + Vec3::from_array(shown.pose.position)).to_array();
        let point = shown.held.map_or(point, |held| held.point(point));
        let at = view.pixel(point, extent)?;
        for i in 0..2 {
            min[i] = min[i].min(at[i]);
            max[i] = max[i].max(at[i]);
        }
    }
    Some([min[0], min[1], max[0] - min[0], max[1] - min[1]])
}

impl super::Screen {
    pub(super) fn drawn_models(&self, game: &TestGame, view: View, items: &mut Value) {
        let extent = self.extent.map(|axis| axis as f32);
        let looks = game.screen.looks.borrow();
        let showing = game.committed().showing(1.0, Some(&looks));
        let world = game.runtime.read();
        let mut entities = Vec::new();
        crate::runtime::collect_entities(&world, &mut entities);
        for (entity, handle) in entities {
            let Some(shown) = game
                .shown_model(showing, entity)
                .filter(|shown| !shown.hidden)
            else {
                continue;
            };
            let id = format!("{:032x}", entity.0);
            let look = looks.models.get(entity).copied().unwrap_or_default();
            items[format!("model/{id}")] = json!({
                "entity": id,
                "prefab": prefab(game, &world, handle),
                "position": shown.pose.position,
                "rotation": shown.pose.rotation.dev_read(),
                "scale": shown.scale,
                "solid": shown.model.solid.dev_read(),
                "size": shown.model.size.dev_read(),
                "material": look.material(shown.model.material).dev_read(),
                "clip": shown.played.map(|pose| json!({
                    "name": pose.to.0.clip.label,
                    "seconds": pose.to.1,
                })),
                "bounds": bounds(view, extent, shown.model, &shown),
            });
            if shown.held.is_some() {
                items[format!("model/{id}")]["held"] = true.into();
            }
        }
        drop(looks);
        drawn(game, view, extent, items);
    }
}

/// The most tracers, trails and lines, and the most decals, that one picture lists: the newest.
const LISTED: usize = 32;

/// What `Draw3d` drew: each burst and stream with a particle alive, the lines and the decals.
fn drawn(game: &TestGame, view: View, extent: [f32; 2], items: &mut Value) {
    let looks = game.screen.looks.borrow();
    let groups = looks.particles.iter().flat_map(|all| &all.groups);
    let effects: Vec<_> = groups
        .filter(|group| group.alive > 0)
        .map(|group| {
            json!({"effect": format!("{:?}", group.effect), "burst": group.burst,
                "position": group.place.at, "particles": group.alive,
                "pixel": view.pixel(group.place.at, extent)})
        })
        .collect();
    items["effects"] = json!(effects);
    let Some(drawn) = &looks.drawn3d else { return };
    let lines = drawn.ribbons.iter().rev().take(LISTED).map(|line| {
        let read = line.read(&drawn.joints);
        json!({"kind": format!("{:?}", read.kind), "points": read.points.len(),
            "from": read.points.first(), "to": read.points.last(), "width": read.width})
    });
    let decals = drawn.shown_decals.iter().rev().take(LISTED).map(|decal| {
        let decal = decal.drawn;
        json!({"sprite": format!("{:?}", decal.sprite), "position": decal.at,
            "normal": decal.normal, "size": decal.size,
            "on": decal.on.map(|on| format!("{:032x}", on.0)),
            "pixel": view.pixel(decal.at, extent)})
    });
    items["lines"] = json!({"drawn": drawn.ribbons.len(), "newest": lines.collect::<Vec<_>>()});
    items["decals"] =
        json!({"drawn": drawn.shown_decals.len(), "newest": decals.collect::<Vec<_>>()});
}

/// The prefab an entity was made from.
pub(super) fn prefab<'a>(
    game: &'a TestGame,
    world: &thrum_core::sim::WorldRead<'_>,
    handle: thrum_core::Handle,
) -> Option<&'a str> {
    let id = game.dev_origin(world, handle)?;
    let prefabs = &game.authority.program.prefabs;
    prefabs
        .keys_and_names()
        .find_map(|(key, name)| (key == id).then_some(name))
}
