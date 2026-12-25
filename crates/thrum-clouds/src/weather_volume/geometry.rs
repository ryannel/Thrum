use super::cell_shapes::{CellShapes, Lattice};
use crate::{Error, RowStamp};
use thrum_cloud_model::{
    Field, HEAPED_PLUME_SIDE, HeapedForm, HeapedPlume, HeapedPuff, PLUME_DECK_OPENING,
    PLUME_DECK_RETREAT,
};

pub(crate) type Word = [u32; 4];

pub(crate) fn shader(source: &str, form: HeapedForm) -> String {
    let plume = form == HeapedForm::Plumes;
    let side = HEAPED_PLUME_SIDE;
    let shared = concat!(
        include_str!("plume.wgsl"),
        "\n",
        include_str!("plume_life.wgsl")
    );
    format!(
        "{source}\nconst HEAPED_PLUMES: bool = {plume};\nconst PLUME_SIDE: u32 = {side}u;
        const PLUME_DECK_OPENING: f32 = {PLUME_DECK_OPENING};
        const PLUME_DECK_RETREAT: f32 = {PLUME_DECK_RETREAT};\n{shared}"
    )
}

#[derive(Clone, Copy)]
pub(crate) struct Geometry {
    pub(crate) offset: u32,
    pub(crate) stride: u32,
    pub(crate) bin_width: f32,
}

pub(crate) struct Region {
    pub(crate) pitch: f64,
    pub(crate) spacing: f64,
    pub(crate) size: [u32; 2],
    pub(crate) origin: [f64; 2],
    pub(crate) bin_width: f64,
    pub(crate) sampled_centres: bool,
    pub(crate) height_origin: f64,
    pub(crate) apron: f64,
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "admitted lattice indices and origin-relative finite coordinates"
)]
pub(crate) fn append(
    words: &mut Vec<Word>,
    capacity: usize,
    field: &Field,
    shapes: &mut CellShapes,
    region: &Region,
    stamp: RowStamp,
) -> Result<Geometry, Error> {
    let Region {
        pitch,
        spacing,
        size,
        origin: metres,
        bin_width,
        sampled_centres,
        height_origin,
        apron,
    } = *region;
    // Store each sphere once; bins contain compact indices into that array.
    let sides = size.map(|extent| (f64::from(extent) * spacing / bin_width).ceil() as u32);
    let plume = field.heaped_form() == HeapedForm::Plumes;
    if plume && words.is_empty() {
        // Each profile's base is followed by its filtered mips, which the
        // coarse levels read at their own voxel size.
        let mips = super::far::profile_mip_words();
        if mips.len() > capacity {
            return Err(Error::DeviceLimit("weather plume profiles"));
        }
        words.extend_from_slice(mips);
    }
    let offset = words.len();
    let count = sides[0] as usize * sides[1] as usize;
    if count > capacity - offset {
        return Err(Error::DeviceLimit("weather puff bins"));
    }
    let reach = if plume {
        field.heaped_bank_reach() + apron
    } else {
        pitch
    };
    let first = metres.map(|axis| ((axis - reach) / pitch).floor());
    let last = std::array::from_fn::<_, 2, _>(|axis| {
        ((metres[axis] + f64::from(size[axis]) * spacing + reach) / pitch).floor()
    });
    let to_index = |value: f64| {
        if value.is_finite() && value.abs() < f64::from(i32::MAX - 1024) {
            Ok(value as i64)
        } else {
            Err(Error::Unsupported("weather volume lattice addressing"))
        }
    };
    let origin = [to_index(first[0])?, to_index(first[1])?];
    let limit = [to_index(last[0])?, to_index(last[1])?];
    words.resize(offset + count, [0; 4]);
    let mut bins = vec![Vec::new(); count];
    let mut overflow = false;
    shapes.begin(sampled_centres.then_some(Lattice {
        spacing,
        origin: metres,
    }));
    // Match the CPU column's site order for equal-strength age ties.
    for x in origin[0]..=limit[0] {
        for z in origin[1]..=limit[1] {
            if plume {
                field.visit_heaped_plumes(
                    [x, z],
                    stamp.time,
                    stamp.parameters,
                    stamp.procedural_share,
                    |plume| {
                        if words.len() + 4 > capacity {
                            overflow = true;
                        } else {
                            append_plume(
                                words,
                                0,
                                &mut bins,
                                sides,
                                [metres[0], height_origin, metres[1]],
                                bin_width,
                                apron,
                                plume,
                            );
                        }
                    },
                );
                continue;
            }
            field.visit_heaped_cells(
                [x, z],
                stamp.time,
                stamp.parameters,
                stamp.procedural_share,
                |cell| {
                    for sphere in shapes.of(field, &cell).puffs(&cell) {
                        if sampled_centres {
                            let delta: [f64; 2] = std::array::from_fn(|axis| {
                                let local = sphere.centre[2 * axis] - metres[axis];
                                let nearest = (local / spacing)
                                    .floor()
                                    .clamp(0.0, f64::from(size[axis] - 1));
                                local - (nearest + 0.5) * spacing
                            });
                            if delta[0].hypot(delta[1]) > sphere.radius {
                                continue;
                            }
                        }
                        if words.len() + 2 > capacity {
                            overflow = true;
                        } else {
                            append_sphere(
                                words,
                                &mut bins,
                                sides,
                                [metres[0], height_origin, metres[1]],
                                bin_width,
                                sphere,
                            );
                        }
                    }
                },
            );
        }
    }
    for (index, bin) in bins.into_iter().enumerate() {
        let start = words.len();
        if bin.len().div_ceil(4) > capacity - start || overflow {
            return Err(Error::DeviceLimit("weather puff geometry"));
        }
        for chunk in bin.chunks(4) {
            let mut indices = [0; 4];
            indices[..chunk.len()].copy_from_slice(chunk);
            words.push(indices);
        }
        words[offset + index] = [start as u32, bin.len() as u32, 0, 0];
    }
    Ok(Geometry {
        offset: offset as u32,
        stride: sides[0],
        bin_width: bin_width as f32,
    })
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded bin indices and origin-relative sphere positions"
)]
fn append_sphere(
    words: &mut Vec<Word>,
    bins: &mut [Vec<u32>],
    sides: [u32; 2],
    origin: [f64; 3],
    bin_width: f64,
    sphere: HeapedPuff,
) {
    let centre: [f64; 3] = std::array::from_fn(|axis| sphere.centre[axis] - origin[axis]);
    let lo = [centre[0], centre[2]].map(|p| ((p - sphere.radius) / bin_width).floor());
    let hi = [centre[0], centre[2]].map(|p| ((p + sphere.radius) / bin_width).floor());
    let last = sides.map(|side| f64::from(side - 1));
    if (0..2).any(|axis| lo[axis] > last[axis] || hi[axis] < 0.0) {
        return;
    }
    let index = words.len() as u32;
    // Keep the integer subtraction on the GPU. Subtracting reconstructed
    // f32 coordinates at the far edge of a strip loses sub-metre detail.
    let whole = [centre[0].floor(), centre[2].floor()];
    words.push([
        (whole[0] as i32) as u32,
        (centre[1] as f32).to_bits(),
        (whole[1] as i32) as u32,
        (sphere.radius as f32).to_bits(),
    ]);
    words.push([
        (sphere.strength as f32).to_bits(),
        (sphere.age as f32).to_bits(),
        ((centre[0] - whole[0]) * 65_536.0).round() as u32,
        ((centre[2] - whole[1]) * 65_536.0).round() as u32,
    ]);
    for z in lo[1].max(0.0) as u32..=hi[1].min(last[1]) as u32 {
        for x in lo[0].max(0.0) as u32..=hi[0].min(last[0]) as u32 {
            bins[(z * sides[0] + x) as usize].push(index);
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded bin indices and origin-relative plume positions"
)]
fn append_plume(
    words: &mut Vec<Word>,
    base: usize,
    bins: &mut [Vec<u32>],
    sides: [u32; 2],
    origin: [f64; 3],
    bin_width: f64,
    apron: f64,
    plume: HeapedPlume,
) {
    let centre: [f64; 3] = std::array::from_fn(|axis| plume.origin[axis] - origin[axis]);
    // The baked volume supports the full rotated horizontal rectangle.
    let [cos, sin] = plume.heading.map(f64::abs);
    let [x, z] = plume.half_width;
    let reach = [cos * x + sin * z + apron, sin * x + cos * z + apron];
    let position = [centre[0], centre[2]];
    let lo: [f64; 2] = std::array::from_fn(|i| ((position[i] - reach[i]) / bin_width).floor());
    let hi: [f64; 2] = std::array::from_fn(|i| ((position[i] + reach[i]) / bin_width).floor());
    let last = sides.map(|side| f64::from(side - 1));
    if (0..2).any(|i| lo[i] > last[i] || hi[i] < 0.0) {
        return;
    }
    let index = (base + words.len()) as u32;
    let whole = position.map(f64::floor);
    let float = |x: f64| (x as f32).to_bits();
    words.extend([
        [
            whole[0] as i32 as u32,
            float(centre[1]),
            whole[1] as i32 as u32,
            float(plume.height),
        ],
        [
            float(plume.strength),
            float(plume.age),
            ((position[0] - whole[0]) * 65_536.0).round() as u32,
            ((position[1] - whole[1]) * 65_536.0).round() as u32,
        ],
        [
            float(plume.heading[0]),
            float(plume.heading[1]),
            float(x.recip()),
            float(z.recip()),
        ],
        [(plume.profile * super::far::PROFILE_STRIDE) as u32, 0, 0, 0],
    ]);
    for z in lo[1].max(0.0) as u32..=hi[1].min(last[1]) as u32 {
        for x in lo[0].max(0.0) as u32..=hi[0].min(last[0]) as u32 {
            bins[(z * sides[0] + x) as usize].push(index);
        }
    }
}

/// Bins and formations of a plume list for a region whose words start at
/// `base` in the shared buffer. Bin ranges and formation indices are absolute.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded bin indices within the admitted partition"
)]
pub(crate) fn append_plume_list(
    base: usize,
    capacity: usize,
    plumes: &[HeapedPlume],
    region: &Region,
) -> Result<(Vec<Word>, Geometry), Error> {
    let sides = region
        .size
        .map(|extent| (f64::from(extent) * region.spacing / region.bin_width).ceil() as u32);
    let count = sides[0] as usize * sides[1] as usize;
    let mut words = vec![[0; 4]; count];
    let mut bins = vec![Vec::new(); count];
    let origin = [region.origin[0], region.height_origin, region.origin[1]];
    for plume in plumes {
        append_plume(
            &mut words,
            base,
            &mut bins,
            sides,
            origin,
            region.bin_width,
            region.apron,
            *plume,
        );
    }
    for (index, bin) in bins.into_iter().enumerate() {
        let start = base + words.len();
        for chunk in bin.chunks(4) {
            let mut indices = [0; 4];
            indices[..chunk.len()].copy_from_slice(chunk);
            words.push(indices);
        }
        words[index] = [start as u32, bin.len() as u32, 0, 0];
    }
    if words.len() > capacity {
        return Err(Error::DeviceLimit("weather coarse formations"));
    }
    Ok((
        words,
        Geometry {
            offset: base as u32,
            stride: sides[0],
            bin_width: region.bin_width as f32,
        },
    ))
}
