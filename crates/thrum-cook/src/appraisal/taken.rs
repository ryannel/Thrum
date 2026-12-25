//! What a game's rules take from a model or a level: how solid it is, and what it brings in.

use std::collections::BTreeMap;

use glam::{Mat4, Quat, Vec3};
use serde::Serialize;
use serde_json::{Value as Json, json};
use thrum_scenery::{By, Kind, Level, Solids, Thing, Value, Wish};

use crate::solid::{self, Study, plain};

/// How solid a model is in a game.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Solidity {
    /// What a copy that stands is solid by: `triangles`, its own; `fewer`, simpler ones; `maker`, the
    /// shapes that its file marks; or `nothing`.
    pub by: &'static str,
    /// How many triangles that is.
    pub triangles: usize,
    /// How many triangles they were made from.
    pub of: usize,
    /// How far from what is drawn they are at most, in metres.
    pub away: f32,
    /// How many hulls a body that moves takes from it.
    pub hulls: usize,
    /// How large the largest hollow is that those hulls fill, in metres.
    pub fills: f32,
}

/// What a level file brings into a scene.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Brought {
    /// Each model with its copies.
    pub models: Vec<BroughtModel>,
    /// Each mark.
    pub marks: Vec<BroughtMark>,
    /// Each lamp.
    pub lamps: Vec<BroughtLamp>,
    /// Each camera.
    pub cameras: Vec<BroughtCamera>,
    /// The properties of each object that has some.
    pub properties: Vec<(String, String)>,
}

/// A model of a level.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct BroughtModel {
    /// Its name in the store, such as `village#House`.
    pub name: String,
    /// How many copies are drawn or solid.
    pub copies: usize,
    /// How many of them are not solid.
    pub air: usize,
    /// How many of them are solid as the box around them.
    pub boxes: usize,
    /// How solid it is.
    pub solid: Solidity,
}

/// A mark of a level.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct BroughtMark {
    /// Its name, without the number that Blender gives a copy.
    pub name: String,
    /// Where it is.
    pub at: [f32; 3],
}

/// A camera of a level.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct BroughtCamera {
    /// The object's name.
    pub name: String,
    /// Where it is.
    pub at: [f32; 3],
    /// A point that it looks at.
    pub target: [f32; 3],
    /// How much it sees from bottom to top, in degrees.
    pub fov: f32,
}

/// A lamp of a level.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct BroughtLamp {
    /// The object's name.
    pub name: String,
    /// Where it is.
    pub at: [f32; 3],
    /// How bright it is, in candela.
    pub candela: f32,
    /// How far it reaches, or `None` where the file sets no end and a game works one out.
    pub reach: Option<f32>,
    /// Half the angle of a spot, in degrees.
    pub spot: Option<f32>,
}

impl Solidity {
    pub(super) fn of(study: &Study) -> Self {
        let Solids {
            surface,
            hulls,
            away,
            by,
            ..
        } = &study.solids;
        Self {
            by: match (surface, by) {
                (None, _) => "nothing",
                (_, By::Triangles) => "triangles",
                (_, By::Fewer) => "fewer",
                (_, By::Maker) => "maker",
            },
            triangles: surface.as_ref().map_or(0, |own| own.triangles.len()),
            of: study.triangles,
            away: *away,
            hulls: hulls.len(),
            fills: study.hollow,
        }
    }
}

impl Brought {
    pub(super) fn of(level: &Level, studies: &[Study]) -> Self {
        let mut models: Vec<_> = level
            .models
            .iter()
            .zip(studies)
            .map(|(model, study)| BroughtModel {
                name: model.name.clone(),
                solid: Solidity::of(study),
                ..BroughtModel::default()
            })
            .collect();
        let mut brought = Self::default();
        for thing in &level.things {
            match &thing.kind {
                Kind::Mark => brought.marks.push(BroughtMark {
                    name: plain(&thing.name).to_owned(),
                    at: thing.place.at,
                }),
                Kind::Model { model, solid } => {
                    if let Some(own) = models.get_mut(*model as usize) {
                        own.copies += 1;
                        own.air += usize::from(*solid == Wish::Nothing);
                        own.boxes += usize::from(*solid == Wish::Box);
                    }
                }
                Kind::Lamp(lamp) => brought.lamps.push(BroughtLamp {
                    name: thing.name.clone(),
                    at: thing.place.at,
                    candela: lamp.candela,
                    reach: lamp.reach,
                    spot: lamp.cone.map(|[_, outer]| outer.to_degrees()),
                }),
                Kind::Camera { tall, .. } => brought.cameras.push(BroughtCamera {
                    name: thing.name.clone(),
                    at: thing.place.at,
                    target: placed(thing)
                        .transform_point3(Vec3::NEG_Z * 10.0)
                        .to_array(),
                    fov: tall.to_degrees(),
                }),
            }
            if !thing.values.is_empty() {
                let values = thing.values.iter();
                let values = values.map(|(name, value)| format!("{name} = {}", said(value)));
                let values = values.collect::<Vec<_>>().join(", ");
                brought.properties.push((thing.name.clone(), values));
            }
        }
        brought.models = models;
        brought
    }
}

fn said(value: &Value) -> String {
    let all = |values: &mut dyn Iterator<Item = String>| values.collect::<Vec<_>>().join(", ");
    match value {
        Value::Bool(own) => own.to_string(),
        Value::Whole(own) => own.to_string(),
        Value::Number(own) => own.to_string(),
        Value::Words(own) => format!("{own:?}"),
        Value::List(own) => format!("[{}]", all(&mut own.iter().map(said))),
        Value::Group(own) => {
            let own = &mut own.iter().map(|(key, own)| format!("{key}: {}", said(own)));
            format!("({})", all(own))
        }
    }
}

/// The colours that tell one hull from the next.
const HULLS: [[u8; 3]; 8] = [
    [0x5b, 0x9b, 0xd5],
    [0xe5, 0x8b, 0x3f],
    [0x6d, 0xb3, 0x65],
    [0xd3, 0x5f, 0x5f],
    [0x9a, 0x7c, 0xc4],
    [0xc9, 0xb0, 0x45],
    [0x4f, 0xb0, 0xa8],
    [0xc8, 0x78, 0xa8],
];
const STANDS: [u8; 3] = [0x8f, 0xb4, 0xd2];
const BOXED: [u8; 3] = [0xd8, 0xa0, 0x60];
const MARK: [u8; 3] = [0x3f, 0xc0, 0x5a];
const LAMP: [u8; 3] = [0xff, 0xc8, 0x40];
const CAMERA: [u8; 3] = [0xb0, 0x60, 0xd8];

/// Flat triangles, each with a colour.
#[derive(Default)]
struct Drawn(BTreeMap<[u8; 3], Vec<[Vec3; 3]>>);

impl Drawn {
    fn add(&mut self, colour: [u8; 3], at: Mat4, triangles: impl IntoIterator<Item = [Vec3; 3]>) {
        let own = self.0.entry(colour).or_default();
        let placed = triangles.into_iter();
        own.extend(placed.map(|own| own.map(|corner| at.transform_point3(corner))));
    }

    fn block(&mut self, colour: [u8; 3], at: Mat4, low: Vec3, high: Vec3) {
        let corner = |index: usize| {
            Vec3::from_array(std::array::from_fn(|axis| {
                let end = if index >> axis & 1 == 0 { low } else { high };
                end[axis]
            }))
        };
        let faces = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let sides = faces
            .iter()
            .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]]);
        self.add(colour, at, sides.map(|side| side.map(corner)));
    }

    fn surface(&mut self, colour: [u8; 3], at: Mat4, solids: &Solids) {
        if let Some(surface) = &solids.surface {
            let corner = |index: u32| Vec3::from(surface.corners[index as usize]);
            self.add(
                colour,
                at,
                surface.triangles.iter().map(|own| own.map(corner)),
            );
        }
    }

    /// As a model file. None of nothing.
    fn glb(&self) -> Option<Vec<u8>> {
        if self.0.values().all(Vec::is_empty) {
            return None;
        }
        let (mut bin, mut views, mut accessors) = (Vec::new(), Vec::new(), Vec::new());
        let (mut primitives, mut materials) = (Vec::new(), Vec::new());
        for (colour, triangles) in self.0.iter().filter(|(_, own)| !own.is_empty()) {
            let ends = |pick: fn(Vec3, Vec3) -> Vec3| {
                let corners = triangles.iter().flatten().copied();
                corners.reduce(pick).unwrap_or_default().to_array()
            };
            let corners = triangles.iter().flatten().map(|corner| corner.to_array());
            let corners: Vec<[f32; 3]> = corners.collect();
            let normals: Vec<[f32; 3]> = triangles
                .iter()
                .flat_map(|[a, b, c]| {
                    let out = (*b - *a).cross(*c - *a).normalize_or(Vec3::Y);
                    [out.to_array(); 3]
                })
                .collect();
            for (bytes, ends) in [
                (
                    bytemuck::cast_slice::<[f32; 3], u8>(&corners),
                    json!({"min": ends(Vec3::min), "max": ends(Vec3::max)}),
                ),
                (bytemuck::cast_slice::<[f32; 3], u8>(&normals), json!({})),
            ] {
                views.push(json!({
                    "buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len()
                }));
                bin.extend_from_slice(bytes);
                let mut own = json!({
                    "bufferView": views.len() - 1, "componentType": 5126,
                    "count": corners.len(), "type": "VEC3",
                });
                if let (Some(own), Json::Object(ends)) = (own.as_object_mut(), ends) {
                    own.extend(ends);
                }
                accessors.push(own);
            }
            let linear = colour.map(|channel| (f32::from(channel) / 255.0).powf(2.2));
            let [red, green, blue] = linear;
            materials.push(json!({
                "name": format!("shape {}", materials.len()),
                "doubleSided": true,
                "pbrMetallicRoughness": {
                    "baseColorFactor": [red, green, blue, 1.0],
                    "metallicFactor": 0, "roughnessFactor": 0.9,
                },
            }));
            primitives.push(json!({
                "attributes": {"POSITION": accessors.len() - 2, "NORMAL": accessors.len() - 1},
                "material": materials.len() - 1,
            }));
        }
        let document = json!({
            "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
            "nodes": [{"name": "shapes", "mesh": 0}],
            "meshes": [{"primitives": primitives}],
            "materials": materials, "accessors": accessors, "bufferViews": views,
            "buffers": [{"byteLength": bin.len()}],
        });
        Some(crate::demo::glb(&document, &bin))
    }
}

/// What a copy that stands is solid by, and the hulls of one that moves, each as a model file. Of a
/// level it is everything that is solid, with its marks, lamps and cameras.
pub(super) fn pictures(level: Option<&Level>, studies: &[Study]) -> [Option<Vec<u8>>; 2] {
    let (mut stands, mut moves) = (Drawn::default(), Drawn::default());
    let Some(level) = level else {
        for Study { solids, .. } in studies {
            stands.surface(STANDS, Mat4::IDENTITY, solids);
            for (hull, colour) in solids.hulls.iter().zip(HULLS.iter().cycle()) {
                let corner = |index: u8| Vec3::from(hull.corners[usize::from(index)]);
                let faces = hull.faces.iter().flat_map(|face| {
                    let ends = face.windows(2).skip(1);
                    ends.map(|pair| [face[0], pair[0], pair[1]].map(corner))
                });
                moves.add(*colour, Mat4::IDENTITY, faces);
            }
        }
        return [stands.glb(), moves.glb()];
    };
    for thing in &level.things {
        let at = placed(thing);
        match &thing.kind {
            Kind::Model { model, solid } => {
                let of = *model as usize;
                let (Some(own), Some(study)) = (level.models.get(of), studies.get(of)) else {
                    continue;
                };
                match solid {
                    Wish::Nothing => {}
                    Wish::Box => {
                        stands.block(BOXED, at, Vec3::from(own.low), Vec3::from(own.high));
                    }
                    Wish::AsItLooks | Wish::Unseen => stands.surface(STANDS, at, &study.solids),
                }
            }
            Kind::Mark => {
                // As high as somebody, with an arm the way the mark looks.
                stands.block(
                    MARK,
                    at,
                    Vec3::new(-0.06, 0.0, -0.06),
                    Vec3::new(0.06, 1.8, 0.06),
                );
                stands.block(
                    MARK,
                    at,
                    Vec3::new(-0.05, 1.4, -0.8),
                    Vec3::new(0.05, 1.6, 0.0),
                );
            }
            Kind::Lamp(_) => {
                let half = Vec3::splat(0.18);
                stands.block(LAMP, at, -half, half);
            }
            Kind::Camera { .. } => {
                stands.block(
                    CAMERA,
                    at,
                    Vec3::new(-0.2, -0.15, 0.0),
                    Vec3::new(0.2, 0.15, 0.5),
                );
                stands.block(
                    CAMERA,
                    at,
                    Vec3::new(-0.08, -0.08, -0.25),
                    Vec3::new(0.08, 0.08, 0.0),
                );
            }
        }
    }
    [stands.glb(), None]
}

fn placed(thing: &Thing) -> Mat4 {
    let place = thing.place;
    Mat4::from_scale_rotation_translation(
        Vec3::from(place.size),
        Quat::from_array(place.turn),
        Vec3::from(place.at),
    )
}

/// The shapes of one model.
pub(super) fn study(parts: &[crate::mesh::Primitive]) -> Study {
    solid::study("", &solid::Part::of(parts))
}
