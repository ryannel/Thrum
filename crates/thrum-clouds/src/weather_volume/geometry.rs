use crate::{Error, RowStamp};
use thrum_cloud_model::{Field, HeapedPuff};

pub(super) type Word = [u32; 4];

#[derive(Clone, Copy)]
pub(super) struct Geometry {
    pub(super) offset: u32,
    pub(super) stride: u32,
    pub(super) local: [f32; 2],
    pub(super) bin_width: f32,
}

pub(super) struct Region {
    pub(super) pitch: f64,
    pub(super) spacing: f64,
    pub(super) size: u32,
    pub(super) window: [i32; 2],
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "admitted lattice indices and origin-relative finite coordinates"
)]
pub(super) fn append(
    words: &mut Vec<Word>,
    capacity: usize,
    field: &Field,
    region: &Region,
    stamp: RowStamp,
) -> Result<Geometry, Error> {
    let Region {
        pitch,
        spacing,
        size,
        window,
    } = *region;
    // One bin per eight voxel columns, plus the apron on both sides.
    // Store each sphere once; bins contain compact indices into that array.
    let bin_width = 8.0 * spacing;
    let side = size.saturating_add(2).div_ceil(8);
    let offset = words.len();
    let count = side as usize * side as usize;
    if count > capacity - offset {
        return Err(Error::DeviceLimit("weather volume puff bins"));
    }
    let metres = window.map(|axis| (f64::from(axis) - 1.0) * spacing);
    let first = metres.map(|axis| (axis / pitch).floor() - 1.0);
    let last = metres.map(|axis| ((axis + f64::from(size + 2) * spacing) / pitch).floor() + 1.0);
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
    for z in origin[1]..=limit[1] {
        for x in origin[0]..=limit[0] {
            field.visit_heaped_puffs(
                [x, z],
                stamp.time,
                stamp.parameters,
                stamp.procedural_share,
                |sphere| {
                    if words.len() + 2 > capacity {
                        overflow = true;
                    } else {
                        append_sphere(words, &mut bins, side, metres, bin_width, sphere);
                    }
                },
            );
        }
    }
    for (index, bin) in bins.into_iter().enumerate() {
        let start = words.len();
        if bin.len().div_ceil(4) > capacity - start || overflow {
            return Err(Error::DeviceLimit("weather volume puff geometry"));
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
        stride: side,
        local: [spacing as f32; 2],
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
    side: u32,
    origin: [f64; 2],
    bin_width: f64,
    sphere: HeapedPuff,
) {
    let centre = [
        sphere.centre[0] - origin[0],
        sphere.centre[1],
        sphere.centre[2] - origin[1],
    ];
    let lo = [centre[0], centre[2]].map(|p| ((p - sphere.radius) / bin_width).floor());
    let hi = [centre[0], centre[2]].map(|p| ((p + sphere.radius) / bin_width).floor());
    let last = f64::from(side - 1);
    if lo.iter().any(|&i| i > last) || hi.iter().any(|&i| i < 0.0) {
        return;
    }
    let index = words.len() as u32;
    words.push([centre[0], centre[1], centre[2], sphere.radius].map(|v| (v as f32).to_bits()));
    words.push([(sphere.strength as f32).to_bits(), 0, 0, 0]);
    for z in lo[1].max(0.0) as u32..=hi[1].min(last) as u32 {
        for x in lo[0].max(0.0) as u32..=hi[0].min(last) as u32 {
            bins[(z * side + x) as usize].push(index);
        }
    }
}
