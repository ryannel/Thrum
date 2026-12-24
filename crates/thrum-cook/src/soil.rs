//! A folder of pictures of one soil, as the free libraries name them, to the two that ground is
//! drawn from: the colour and height, then the normal, roughness and occlusion.
//!
//! Both are 1024 pixels a side whatever the sources are, because a land keeps the pictures of all
//! its soils in one array.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use image::{DynamicImage, RgbaImage, imageops::FilterType};
use thrum_asset::ContentHash;

use crate::{
    CookError,
    texture::{TextureMips, plain, srgb_to_linear, to_u8},
};

/// Pixels along a side of a cooked picture.
const SIDE: u32 = 1_024;

/// Which of a soil's two pictures a product is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// The square root of the colour in light, and the height.
    Colour,
    /// The normal along x and z of the world, the roughness and the occlusion.
    Shape,
}

impl Part {
    pub(crate) const ALL: [Self; 2] = [Self::Colour, Self::Shape];

    /// What follows the soil's name in the store.
    pub(crate) const fn suffix(self) -> &'static str {
        match self {
            Self::Colour => "#colour",
            Self::Shape => "#shape",
        }
    }

    /// Whether it is made from a picture of this kind, in a folder that has `others`.
    fn reads(self, role: Role, others: &[Role]) -> bool {
        match role {
            Role::Colour => self == Self::Colour,
            Role::Height => {
                let leans = [Role::Normal, Role::NormalDown];
                self == Self::Colour || !others.iter().any(|other| leans.contains(other))
            }
            _ => self == Self::Shape,
        }
    }

    /// The pictures of a folder that it is made from, so that a save of one cooks no more than it
    /// must. A folder that is no soil keeps them all, for [`cook`] to say why.
    pub(crate) fn sources<T: Clone>(self, folder: &[(PathBuf, T)]) -> Vec<(PathBuf, T)> {
        let Ok(roles) = sort(folder.iter().map(|(path, _)| path.as_path())) else {
            return folder.to_vec();
        };
        let all: Vec<Role> = roles.iter().map(|(_, role)| *role).collect();
        let read = |path: &Path| {
            let role = roles.iter().find(|(known, _)| *known == path);
            role.is_some_and(|(_, role)| self.reads(*role, &all))
        };
        let read = folder.iter().filter(|(path, _)| read(path));
        read.cloned().collect()
    }

    /// Its own action for the same sources.
    pub(crate) fn key(self, sources: ContentHash) -> ContentHash {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"thrum-cook soil v2");
        hasher.update(self.suffix().as_bytes());
        hasher.update(sources.as_bytes());
        ContentHash::from_bytes(*hasher.finalize().as_bytes())
    }
}

/// The soil that a picture belongs to: the folder it is in, when that is in a folder named `soils`.
pub(crate) fn folder(path: &Path) -> Option<&Path> {
    let picture = path.extension().and_then(|kind| kind.to_str());
    let picture = picture.is_some_and(|kind| {
        ["png", "jpg", "jpeg"]
            .iter()
            .any(|known| kind.eq_ignore_ascii_case(known))
    });
    let folder = path.parent()?;
    (picture && folder.parent()?.file_name()? == "soils").then_some(folder)
}

/// What a picture says about its soil.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Role {
    Colour,
    /// Green points up the picture.
    Normal,
    /// Green points down it.
    NormalDown,
    Roughness,
    Occlusion,
    Height,
    /// Occlusion in red and roughness in green.
    Packed,
}

/// What the name of a picture says it is. `Rock030_1K_Color.png`, `rocky_trail_nor_gl_1k.jpg` and
/// `normal.png` all do.
fn role(path: &Path) -> Option<Role> {
    let stem = path.file_stem()?.to_str()?;
    // Words end where the case rises, as in `AmbientOcclusion`, or at whatever is no letter.
    let mut words = vec![String::new()];
    let mut small = false;
    for letter in stem.chars() {
        if !letter.is_alphabetic() || (letter.is_uppercase() && small) {
            words.push(String::new());
        }
        if letter.is_alphabetic()
            && let Some(word) = words.last_mut()
        {
            word.extend(letter.to_lowercase());
        }
        small = letter.is_lowercase();
    }
    words.retain(|word| !word.is_empty());
    let any = |known: &[&str]| words.iter().any(|word| known.contains(&word.as_str()));
    if any(&["normal", "nor", "nrm", "norm"]) {
        return Some(if any(&["dx", "directx"]) {
            Role::NormalDown
        } else {
            Role::Normal
        });
    }
    [
        (Role::Packed, &["arm", "orm"][..]),
        (Role::Roughness, &["roughness", "rough"]),
        (Role::Occlusion, &["occlusion", "ao"]),
        (Role::Height, &["height", "displacement", "disp"]),
        (
            Role::Colour,
            &[
                "color",
                "colour",
                "albedo",
                "diffuse",
                "diff",
                "basecolor",
                "col",
            ],
        ),
    ]
    .into_iter()
    .find_map(|(role, known)| any(known).then_some(role))
}

/// Which picture of a folder says what, or why they are no soil.
pub(crate) fn sort<'a>(
    pictures: impl Iterator<Item = &'a Path>,
) -> Result<Vec<(&'a Path, Role)>, String> {
    let found = roles(pictures)?;
    if !found.contains_key(&Role::Colour) {
        return Err("a soil needs a picture of its colour, named as rock_color.png is".into());
    }
    Ok(found.into_iter().map(|(role, path)| (path, role)).collect())
}

fn roles<'a>(pictures: impl Iterator<Item = &'a Path>) -> Result<BTreeMap<Role, &'a Path>, String> {
    let mut found = BTreeMap::new();
    for path in pictures {
        // A library's own preview of the soil on a ball says nothing about it.
        let Some(role) = role(path) else {
            continue;
        };
        if let Some(other) = found.insert(role, path) {
            let [other, this] = [other, path].map(|path| path.display());
            return Err(format!(
                "{other} and {this} are both its {role:?}: keep one"
            ));
        }
    }
    Ok(found)
}

fn square(image: &DynamicImage) -> RgbaImage {
    if [image.width(), image.height()] == [SIDE; 2] {
        return image.to_rgba8();
    }
    image
        .resize_exact(SIDE, SIDE, FilterType::Triangle)
        .to_rgba8()
}

/// The normal that a height map has, where its folder has none: as if it rose a twentieth of its
/// width.
fn raised(height: &RgbaImage) -> RgbaImage {
    let at = |x: u32, y: u32| f32::from(height.get_pixel(x % SIDE, y % SIDE)[0]) / 255.0;
    RgbaImage::from_fn(SIDE, SIDE, |x, y| {
        let across = |before, after| (after - before) * 0.05 * 512.0;
        let east = across(at(x + SIDE - 1, y), at(x + 1, y));
        let south = across(at(x, y + SIDE - 1), at(x, y + 1));
        let normal = glam::vec3(-east, south, 1.0).normalize();
        let code = |axis: f32| to_u8(axis * 0.5 + 0.5);
        image::Rgba([code(normal.x), code(normal.y), code(normal.z), 255])
    })
}

/// Cook one of a soil's two pictures from the pictures it is made from.
///
/// # Errors
/// Refuses a colour that is missing, two pictures of one kind, or one that cannot be read.
pub(crate) fn cook(part: Part, pictures: &[(&Path, Vec<u8>)]) -> Result<TextureMips, CookError> {
    let named = roles(pictures.iter().map(|(path, _)| *path)).map_err(CookError::Source)?;
    let all: Vec<Role> = named.keys().copied().collect();
    let read = |role: &Role| {
        let path = *named.get(role)?;
        let (_, bytes) = pictures.iter().find(|(known, _)| *known == path)?;
        let image = image::load_from_memory(bytes);
        let image = image.map(|image| square(&image));
        Some(image.map_err(|error| CookError::Source(format!("{}: {error}", path.display()))))
    };
    let wanted: Vec<Role> = all
        .iter()
        .copied()
        .filter(|role| part.reads(*role, &all))
        .collect();
    // Each is a file to unpack and to make smaller, which takes the most of a soil's time.
    let read: Vec<_> = std::thread::scope(|scope| {
        let reading: Vec<_> = wanted
            .iter()
            .map(|role| scope.spawn(|| read(role)))
            .collect();
        let done = |thread: std::thread::ScopedJoinHandle<'_, _>| match thread.join() {
            Ok(read) => read,
            Err(panic) => std::panic::resume_unwind(panic),
        };
        reading.into_iter().map(done).collect()
    });
    let mut found = BTreeMap::new();
    for (role, image) in wanted.into_iter().zip(read) {
        if let Some(image) = image {
            found.insert(role, image?);
        }
    }
    Ok(plain(
        SIDE,
        match part {
            Part::Colour => colour(&found)?,
            Part::Shape => shape(&found),
        },
    ))
}

/// The square root of the light in each texel, and its height.
fn colour(found: &BTreeMap<Role, RgbaImage>) -> Result<Vec<u8>, CookError> {
    let Some(colour) = found.get(&Role::Colour) else {
        let why = "a soil needs a picture of its colour, named as rock_color.png is";
        return Err(CookError::Source(why.into()));
    };
    let height = found.get(&Role::Height);
    let light: Vec<f32> = (0..=255).map(srgb_to_linear).collect();
    let code: Vec<u8> = light.iter().map(|light| to_u8(light.sqrt())).collect();
    let mut face = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for (at, texel) in colour.pixels().enumerate() {
        let parts = [texel[0], texel[1], texel[2]].map(usize::from);
        // Without a height, what is lighter stands higher.
        let height = height.map_or_else(
            || {
                let light = glam::Vec3::from(parts.map(|part| light[part]));
                to_u8(light.dot(glam::vec3(0.2126, 0.7152, 0.0722)).sqrt())
            },
            |height| height.as_raw()[at * 4],
        );
        face.extend(parts.map(|part| code[part]));
        face.push(height);
    }
    Ok(face)
}

/// How each texel leans, how rough it is and how open to the sky.
fn shape(found: &BTreeMap<Role, RgbaImage>) -> Vec<u8> {
    let image = |role: Role| found.get(&role);
    let packed = image(Role::Packed);
    let from_height = image(Role::Height).map(raised);
    let normal = image(Role::Normal)
        .map(|image| (image, 1.0))
        .or_else(|| image(Role::NormalDown).map(|image| (image, -1.0)))
        .or_else(|| from_height.as_ref().map(|image| (image, 1.0)));
    let of = |image: Option<&RgbaImage>, at: usize, part: usize| {
        image.map(|image| image.as_raw()[at * 4 + part])
    };
    let mut face = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for at in 0..(SIDE * SIDE) as usize {
        let [east, north] = normal.map_or([0.0; 2], |(image, up)| {
            let axis = |part: usize| (f32::from(image.as_raw()[at * 4 + part]) - 128.0) / 127.0;
            [axis(0), axis(1) * up]
        });
        face.extend([
            to_u8(east * 0.5 + 0.5),
            to_u8(-north * 0.5 + 0.5),
            of(image(Role::Roughness), at, 0)
                .or_else(|| of(packed, at, 1))
                .unwrap_or(230),
            of(image(Role::Occlusion), at, 0)
                .or_else(|| of(packed, at, 0))
                .unwrap_or(255),
        ]);
    }
    face
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(pixel: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let image = image::RgbImage::from_fn(8, 8, |x, y| image::Rgb(pixel(x, y)));
        let mut bytes = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut bytes, image::ImageFormat::Png)
            .expect("png");
        bytes.into_inner()
    }

    #[test]
    fn pictures_are_known_by_the_names_the_free_libraries_give_them() {
        for (name, known) in [
            ("Rock030_1K-PNG_Color.png", Some(Role::Colour)),
            ("Rock030_1K-PNG_NormalGL.png", Some(Role::Normal)),
            ("Rock030_1K-PNG_NormalDX.png", Some(Role::NormalDown)),
            ("Rock030_1K-PNG_AmbientOcclusion.png", Some(Role::Occlusion)),
            ("Rock030_1K-PNG_Displacement.png", Some(Role::Height)),
            ("Rock030.png", None),
            ("rocky_trail_diff_2k.jpg", Some(Role::Colour)),
            ("rocky_trail_nor_gl_2k.jpg", Some(Role::Normal)),
            ("rocky_trail_nor_dx_2k.jpg", Some(Role::NormalDown)),
            ("rocky_trail_arm_2k.jpg", Some(Role::Packed)),
            ("roughness.png", Some(Role::Roughness)),
        ] {
            assert_eq!(role(Path::new(name)), known, "{name}");
        }
        let soil = folder(Path::new("valley/soils/rock/color.png"));
        assert_eq!(soil, Some(Path::new("valley/soils/rock")));
        assert_eq!(folder(Path::new("rock/color.png")), None);
        assert_eq!(folder(Path::new("soils/color.png")), None);
    }

    #[test]
    fn a_normal_of_either_make_leans_the_same_way_in_the_world() {
        let colour = png(|_, _| [255, 0, 0]);
        // A slope that faces the top of the picture, which is north.
        let up = png(|_, _| [128, 228, 208]);
        let down = png(|_, _| [128, 28, 208]);
        for (name, normal) in [("nor_gl.png", up), ("nor_dx.png", down)] {
            let pictures = [
                (Path::new("color.png"), colour.clone()),
                (Path::new(name), normal),
            ];
            let first = |part| {
                let cooked = cook(part, &pictures).expect("soil");
                <[u8; 4]>::try_from(&cooked.levels[0].2[..4]).expect("four parts")
            };
            assert_eq!(first(Part::Colour), [255, 0, 0, 118]);
            let [east, south, rough, open] = first(Part::Shape);
            assert!(
                east.abs_diff(128) <= 1 && south < 40,
                "{name} {east} {south}"
            );
            assert_eq!([rough, open], [230, 255]);
        }
    }

    #[test]
    fn a_saved_picture_cooks_only_what_is_made_from_it() {
        let folder = |names: &[&str]| -> Vec<(PathBuf, ())> {
            names.iter().map(|name| (name.into(), ())).collect()
        };
        let sources = |part: Part, names: &[&str]| -> Vec<String> {
            let read = part.sources(&folder(names));
            read.iter()
                .map(|(path, ())| path.display().to_string())
                .collect()
        };
        let whole = [
            "color.png",
            "height.png",
            "normal.png",
            "readme.png",
            "rough.png",
        ];
        assert_eq!(sources(Part::Colour, &whole), ["color.png", "height.png"]);
        assert_eq!(sources(Part::Shape, &whole), ["normal.png", "rough.png"]);
        // A height stands in for a normal, and then both are made from it.
        let bare = ["color.png", "height.png"];
        assert_eq!(sources(Part::Colour, &bare), bare);
        assert_eq!(sources(Part::Shape, &bare), ["height.png"]);
        assert_eq!(sources(Part::Shape, &["rough.png"]), ["rough.png"]);
    }

    #[test]
    fn a_folder_without_a_colour_or_with_two_is_refused_by_name() {
        let grey = png(|_, _| [90; 3]);
        let none = cook(Part::Colour, &[(Path::new("rough.png"), grey.clone())]);
        assert!(none.is_err_and(|error| error.to_string().contains("of its colour")));
        let two = [
            (Path::new("a_color.png"), grey.clone()),
            (Path::new("b_albedo.png"), grey),
        ];
        let two = cook(Part::Colour, &two);
        let message = two.err().expect("refused").to_string();
        assert!(
            message.contains("a_color.png") && message.contains("b_albedo.png"),
            "{message}"
        );
    }
}
