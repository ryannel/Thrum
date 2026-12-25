//! What a model wears: the colours that show, and how fine its pictures are on it.

use rayon::prelude::*;

use super::{Picture, Seen, Wears};
use crate::texture::srgb_to_linear;

/// How a material's triangles use its pictures.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Use {
    /// In square metres.
    area: f32,
    /// In whole pictures.
    uv_area: f32,
    triangles: usize,
    /// Whether every corner reads the same place.
    pub(super) no_place: bool,
}

impl Use {
    /// Texels along a metre for a picture of `size`. A model that only picks colours from a table has
    /// triangles of hardly a texel.
    fn per_metre(&self, [width, height]: [u32; 2]) -> Option<f32> {
        let texels = self.uv_area * width as f32 * height as f32;
        (self.area > 0.0 && texels > 4.0 * self.triangles as f32)
            .then(|| (texels / self.area).sqrt())
    }
}

impl Seen<'_> {
    pub(super) fn materials(&self) -> Vec<(Wears, Use)> {
        let own = self.model.materials();
        let mut uses = vec![(Use::default(), None, true); own.len().max(1)];
        let mut places = vec![Vec::new(); own.len().max(1)];
        for triangle in &self.surface.triangles {
            let slot = self.parts[triangle.part as usize].material as usize;
            let Some((used, first, same)) = uses.get_mut(slot) else {
                continue;
            };
            used.area += triangle.area();
            used.uv_area += triangle.uv_area();
            let first = *first.get_or_insert(triangle.uvs[0]);
            *same &= triangle
                .uvs
                .iter()
                .all(|uv| uv.map(f32::to_bits) == first.map(f32::to_bits));
            let [a, b, c] = triangle.uvs;
            let middle = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0];
            places[slot].push((middle, triangle.area()));
        }
        for part in self.parts {
            if let Some((used, ..)) = uses.get_mut(part.material as usize) {
                used.triangles += part.indices.len() / 3;
            }
        }
        let images: Vec<_> = self
            .model
            .maps
            .par_iter()
            .map(|map| map.image(self.root, self.path).ok())
            .collect();
        let default = thrum_asset::ModelMaterial::default();
        let mut worn = Vec::new();
        for (slot, (mut used, _, same)) in uses.into_iter().enumerate() {
            used.no_place = same;
            let material = own.get(slot).unwrap_or(&default);
            let mut maps = Vec::new();
            let mut shown = None;
            // What it wears is as rough as its picture says, and as much metal.
            let (mut roughness, mut metalness) = (material.roughness, material.metalness);
            let named = [
                &material.colour_map,
                &material.normal_map,
                &material.surface_map,
                &material.emissive_map,
            ];
            for name in named.into_iter().flatten() {
                let Some(at) = self.model.maps.iter().position(|map| map.name == *name) else {
                    continue;
                };
                let Some(image) = &images[at] else { continue };
                let size = [image.width(), image.height()];
                let role = self.model.maps[at].role.name();
                if role == "colour" {
                    shown = Some(mean(image, &places[slot], srgb_to_linear));
                } else if role == "surface" && self.model.maps[at].has_metal() {
                    let of = mean(image, &places[slot], |value| f32::from(value) / 255.0);
                    roughness *= of[1];
                    metalness *= of[2];
                }
                maps.push(Picture {
                    role,
                    size,
                    per_metre: used.per_metre(size),
                });
            }
            let base = shown.unwrap_or([1.0; 3]);
            let colour: [f32; 3] =
                std::array::from_fn(|axis| base[axis] * material.base_colour[axis]);
            let [red, green, blue] = colour.map(srgb);
            let wears = Wears {
                name: material.name.clone(),
                colour: format!("#{red:02x}{green:02x}{blue:02x}"),
                metalness,
                roughness,
                glows: material.emissive.iter().any(|channel| *channel > 0.0),
                two_sided: material.double_sided,
                cut_out: material.alpha != thrum_asset::AlphaMode::Opaque,
                triangles: used.triangles,
                maps,
            };
            worn.push((wears, used));
        }
        worn
    }
}

/// The mean of what `value` makes of each channel of `image` where triangles read it, each by its
/// area.
fn mean(
    image: &image::RgbaImage,
    places: &[([f32; 2], f32)],
    value: impl Fn(u8) -> f32,
) -> [f32; 3] {
    let (width, height) = image.dimensions();
    let mut sum = [0.0_f32; 3];
    let mut whole = 0.0;
    // A few thousand triangles tell the mean of any number of them.
    for ([u, v], area) in places.iter().step_by(places.len().div_ceil(8192).max(1)) {
        let [red, green, blue, _] = image.get_pixel(texel(*u, width), texel(*v, height)).0;
        for (sum, channel) in sum.iter_mut().zip([red, green, blue]) {
            *sum += value(channel) * area;
        }
        whole += area;
    }
    sum.map(|channel| channel / f32::max(whole, f32::MIN_POSITIVE))
}

/// Which of a picture's texels a place on it is in, which goes round at its edges.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a float that is out of range ends at the first or the last texel"
)]
fn texel(at: f32, side: u32) -> u32 {
    ((at.rem_euclid(1.0) * side as f32) as u32).min(side - 1)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a channel from 0 to 1"
)]
fn srgb(linear: f32) -> u8 {
    let linear = linear.clamp(0.0, 1.0);
    let curved = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (curved * 255.0).round() as u8
}
