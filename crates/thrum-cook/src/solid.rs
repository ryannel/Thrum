//! How solid a model is: what the rules of a game meet where a picture shows it.
//!
//! A model that stands takes its own triangles, or fewer where fewer lie as well, so a gate is open
//! where it looks open. One that moves takes up to eight hulls, which a body can roll and stack
//! with. A maker who wants another shape puts it in the file by the names that other engines have
//! taught: `UCX_`, `UBX_`, `USP_` and `UCP_` before the name of an object, or `-col`, `-convcol`,
//! `-colonly`, `-convcolonly` and `-noimp` after it, or gives the object a property `solid`.

use glam::{DVec3, Mat4, Vec3};
use thrum_scenery::{By, Solids, Surface};

use crate::mesh::Primitive;

pub(crate) mod fewer;
pub(crate) mod hull;
#[cfg(test)]
mod tests;

/// Raised when the same file gives other shapes.
pub(crate) const VERSION: u32 = 1;

/// The shape that a part gives what is solid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Form {
    Triangles,
    Hull,
    Box,
}

/// The part an object has in what is drawn and what is solid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Role {
    /// Drawn, and solid unless something else in the file is marked solid in its place.
    Looks,
    /// Drawn, and marked solid.
    Marked(Form),
    /// Solid, and not drawn.
    Unseen(Form),
    /// Drawn, and never solid.
    Air,
    /// Not in the game at all.
    Out,
}

impl Role {
    pub(crate) const fn drawn(self) -> bool {
        !matches!(self, Self::Unseen(_) | Self::Out)
    }
}

/// An object's name without the number that Blender gives a copy, such as `.001`.
pub(crate) fn plain(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((plain, number))
            if !plain.is_empty()
                && number.len() >= 3
                && number.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            plain
        }
        _ => name,
    }
}

const PREFIXES: [(&str, Form); 4] = [
    ("UCX_", Form::Hull),
    ("UBX_", Form::Hull),
    ("USP_", Form::Hull),
    ("UCP_", Form::Hull),
];
const SUFFIXES: [(&str, Role); 5] = [
    ("-convcolonly", Role::Unseen(Form::Hull)),
    ("-colonly", Role::Unseen(Form::Triangles)),
    ("-convcol", Role::Marked(Form::Hull)),
    ("-col", Role::Marked(Form::Triangles)),
    ("-noimp", Role::Out),
];

/// Whether an object's name begins with a mark, after which it names the object whose shape it is.
pub(crate) fn names_another(name: &str) -> bool {
    let begins = |(mark, _): &(&str, Form)| {
        let start = name.get(..mark.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(mark))
    };
    PREFIXES.iter().any(begins)
}

/// What an object's name says, and the name that is left of it: of the object that a shape is for,
/// where it names one.
pub(crate) fn named(name: &str) -> (Role, &str) {
    let plain = plain(name);
    let begins = |mark: &str| {
        plain
            .get(..mark.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(mark))
    };
    for (mark, form) in PREFIXES {
        if begins(mark) {
            return (Role::Unseen(form), &plain[mark.len()..]);
        }
    }
    for (mark, role) in SUFFIXES {
        if let Some(cut) = plain.len().checked_sub(mark.len())
            && plain
                .get(cut..)
                .is_some_and(|end| end.eq_ignore_ascii_case(mark))
        {
            return (role, &plain[..cut]);
        }
    }
    (Role::Looks, name)
}

/// What an object's name and its property `solid` say, and an oddity to tell its maker.
pub(crate) fn role(node: &gltf::Node<'_>) -> (Role, Option<String>) {
    let (role, _) = named(node.name().unwrap_or_default());
    let mesh = node.mesh();
    let asked = property(node.extras().as_deref())
        .or_else(|| property(mesh.as_ref().and_then(|mesh| mesh.extras().as_deref())));
    let Some(asked) = asked else {
        return (role, None);
    };
    let unseen = !role.drawn();
    let form = |form| {
        if unseen {
            Role::Unseen(form)
        } else {
            Role::Marked(form)
        }
    };
    let told = match &asked {
        serde_json::Value::Bool(false) => Some(Role::Air),
        serde_json::Value::Bool(true) => Some(form(Form::Triangles)),
        serde_json::Value::Number(number) => Some(if number.as_f64() == Some(0.0) {
            Role::Air
        } else {
            form(Form::Triangles)
        }),
        serde_json::Value::String(words) => match words.to_ascii_lowercase().as_str() {
            "box" => Some(form(Form::Box)),
            "hull" => Some(form(Form::Hull)),
            "no" | "none" | "false" => Some(Role::Air),
            "yes" | "true" => Some(form(Form::Triangles)),
            _ => None,
        },
        _ => None,
    };
    match told {
        Some(told) => (told, None),
        None => (
            role,
            Some(format!(
                "'{}' has solid = {asked}, which says nothing; use true, false, \"box\" or \"hull\"",
                node.name().unwrap_or("an object without a name")
            )),
        ),
    }
}

fn property(extras: Option<&gltf::json::extras::RawValue>) -> Option<serde_json::Value> {
    let extras: serde_json::Value = serde_json::from_str(extras?.get()).ok()?;
    extras.get("solid").cloned()
}

/// One object's triangles, and its part in what is solid.
pub(crate) struct Part {
    pub(crate) role: Role,
    pub(crate) triangles: Vec<[Vec3; 3]>,
    /// The object's own axes, along which a box around it lies.
    pub(crate) axes: Mat4,
}

/// Start the number for what a model's solid shape is made from.
pub(crate) fn printer() -> blake3::Hasher {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"solid\0");
    hasher.update(&VERSION.to_le_bytes());
    hasher.update(&thrum_scenery::VERSION.to_le_bytes());
    hasher
}

pub(crate) fn print(hasher: &mut blake3::Hasher, parts: &[Part]) {
    for part in parts {
        hasher.update(format!("{:?}{:?}", part.role, part.axes).as_bytes());
        for triangle in &part.triangles {
            hasher.update(bytemuck::bytes_of(
                &triangle.map(|corner| corner.to_array()),
            ));
        }
    }
}

pub(crate) fn printed(hasher: &blake3::Hasher) -> u64 {
    let hash = *hasher.finalize().as_bytes();
    u64::from_le_bytes(hash[..8].try_into().expect("eight bytes of thirty-two"))
}

impl Part {
    /// The parts that are objects of a file, with the primitives of one object together.
    pub(crate) fn of(primitives: &[Primitive]) -> Vec<Self> {
        let mut parts: Vec<(usize, Self)> = Vec::new();
        for primitive in primitives {
            let at = |index: u32| Vec3::from(primitive.vertices[index as usize].position);
            let triangles = primitive.indices.as_chunks::<3>().0.iter();
            let triangles = triangles.map(|triangle| triangle.map(at));
            match parts.last_mut() {
                Some((node, part)) if *node == primitive.node => part.triangles.extend(triangles),
                _ => parts.push((
                    primitive.node,
                    Self {
                        role: primitive.role,
                        triangles: triangles.collect(),
                        axes: primitive.axes,
                    },
                )),
            }
        }
        parts.into_iter().map(|(_, part)| part).collect()
    }

    fn points(&self) -> Vec<DVec3> {
        self.triangles
            .iter()
            .flatten()
            .map(|at| at.as_dvec3())
            .collect()
    }

    /// The box around it, along its own axes.
    fn boxed(&self) -> Vec<DVec3> {
        let back = self.axes.inverse();
        let back = if back.is_finite() {
            back
        } else {
            Mat4::IDENTITY
        };
        let to = if back == Mat4::IDENTITY {
            Mat4::IDENTITY
        } else {
            self.axes
        };
        let own = self
            .triangles
            .iter()
            .flatten()
            .map(|&at| back.transform_point3(at));
        let (low, high) = own.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        (0..8)
            .map(|corner: usize| {
                let of = |axis: usize| {
                    if corner >> axis & 1 == 0 {
                        low[axis]
                    } else {
                        high[axis]
                    }
                };
                to.transform_point3(Vec3::new(of(0), of(1), of(2)))
                    .as_dvec3()
            })
            .collect()
    }
}

/// How solid a model is, and what its maker may want to know of it.
#[derive(Debug, Default)]
pub(crate) struct Study {
    pub(crate) solids: Solids,
    /// How many triangles of the file are solid, before any were left out.
    pub(crate) triangles: usize,
    /// How large the largest hollow is that the hulls of what moves still fill, in metres.
    pub(crate) hollow: f32,
    pub(crate) notes: Vec<String>,
    /// Whether it was worked out before, and only its shapes are here.
    pub(crate) known: bool,
}

impl Study {
    /// What was found before.
    pub(crate) fn known(solids: &Solids, source: u64) -> Self {
        Self {
            solids: Solids {
                source,
                ..solids.clone()
            },
            known: true,
            ..Self::default()
        }
    }
}

/// Find how solid the model named `model` is.
pub(crate) fn study(model: &str, parts: &[Part]) -> Study {
    let marked = |part: &&Part| matches!(part.role, Role::Marked(_) | Role::Unseen(_));
    let mut solid: Vec<_> = parts.iter().filter(marked).collect();
    let mut by = By::Maker;
    if solid.is_empty() {
        solid = parts
            .iter()
            .filter(|part| part.role == Role::Looks)
            .collect();
        by = By::Triangles;
    }
    let mut notes = Vec::new();
    let mut soup: Vec<[Vec3; 3]> = Vec::new();
    let mut hulls = Vec::new();
    // Triangles that no hull of the maker's stands for.
    let mut open = Vec::new();
    for part in &solid {
        let form = match part.role {
            Role::Marked(form) | Role::Unseen(form) => form,
            _ => Form::Triangles,
        };
        let points = match form {
            Form::Triangles => {
                soup.extend(&part.triangles);
                open.extend(&part.triangles);
                continue;
            }
            Form::Hull => part.points(),
            Form::Box => part.boxed(),
        };
        if let Some(hull) = hull::around(&points, 0.0) {
            soup.extend(sides(&hull));
            hulls.push(hull);
        }
    }
    if soup.is_empty() {
        return Study {
            solids: Solids {
                model: model.to_owned(),
                by,
                ..Solids::default()
            },
            notes,
            ..Study::default()
        };
    }
    let triangles = soup.len();
    let (surface, away) = fewer::surface(&soup);
    if by == By::Triangles && surface.triangles.len() < triangles {
        by = if away > 0.0 { By::Fewer } else { By::Triangles };
    }
    let mut hollow = 0.0;
    if !open.is_empty() {
        let (own, deep) = hull::apart(soup_of(&fewer::surface(&open).0), 0.0);
        hollow = deep;
        hulls.extend(own);
    }
    if hulls.len() > hull::HULLS {
        notes.push(format!(
            "it has {} collision hulls, and a body has at most {}, so one that moves is shaped by \
             all of them together; join some in Blender",
            hulls.len(),
            hull::HULLS
        ));
        let (own, deep) = hull::apart(soup_of(&surface), 0.0);
        hollow = deep;
        hulls = own;
    }
    #[expect(clippy::cast_possible_truncation, reason = "a depth in metres")]
    let hollow = hollow as f32;
    Study {
        solids: Solids {
            model: model.to_owned(),
            surface: Some(surface),
            hulls,
            away,
            by,
            source: 0,
        },
        triangles,
        hollow,
        notes,
        known: false,
    }
}

fn soup_of(surface: &Surface) -> hull::Soup {
    let at = |corner: u32| Vec3::from(surface.corners[corner as usize]).as_dvec3();
    surface
        .triangles
        .iter()
        .map(|triangle| triangle.map(at))
        .collect()
}

/// The faces of a hull as triangles.
fn sides(hull: &thrum_scenery::Hull) -> impl Iterator<Item = [Vec3; 3]> + '_ {
    let at = |corner: u8| Vec3::from(hull.corners[usize::from(corner)]);
    hull.faces.iter().flat_map(move |face| {
        (2..face.len()).map(move |last| [at(face[0]), at(face[last - 1]), at(face[last])])
    })
}
