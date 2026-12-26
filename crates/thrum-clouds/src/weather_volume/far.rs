//! Air-frame bins and reusable padded density mips for distant heaped clouds.
use super::{geometry, keys::Keys};
use crate::{Error, RowStamp, weather::resolve_type};
use thrum_cloud_model::{Field, HEAPED_PLUME_PROFILES, HEAPED_PLUME_SIDE, Profile, Type};

#[cfg(test)]
mod tests;

const GRID: u32 = 112;
const BIN_METRES: f64 = 4096.0;
const CENTRE_INCREMENT: f64 = 16_384.0;
pub(super) const HEADER_WORDS: usize = 4;

pub(super) struct Far {
    origin: [f64; 2],
    stamps: Option<[RowStamp; 2]>,
    offsets: [u32; 2],
    words: Vec<geometry::Word>,
    capacity: usize,
    apron: f64,
}

impl Far {
    pub(super) fn new(capacity: usize, apron: f64) -> Self {
        Self {
            origin: [0.0; 2],
            stamps: None,
            offsets: [0; 2],
            words: Vec::new(),
            capacity,
            apron,
        }
    }

    pub(super) fn upload(
        &mut self,
        queue: &wgpu::Queue,
        buffer: &wgpu::Buffer,
        field: &Field,
        model: Profile,
        keys: &Keys,
        air: [f64; 2],
    ) -> Result<u64, Error> {
        let origin = air.map(|axis| {
            (axis / CENTRE_INCREMENT).floor() * CENTRE_INCREMENT - f64::from(GRID / 2) * BIN_METRES
        });
        let stamps = keys.published();
        if self.stamps.is_some_and(|old| {
            old.into_iter().zip(stamps).all(|(a, b)| same_weather(a, b))
                && crate::weather::same_origin(self.origin, origin)
        }) {
            return Ok(0);
        }

        self.stamps = None;
        self.words.clear();
        self.words.push([0; 4]);
        let region = geometry::Region {
            pitch: model.pitch,
            spacing: BIN_METRES,
            size: [GRID; 2],
            origin,
            bin_width: BIN_METRES,
            sampled_centres: false,
            height_origin: 0.0,
            apron: self.apron,
        };
        let mut offsets = [0; 2];
        for (slot, stamp) in stamps.into_iter().enumerate() {
            offsets[slot] = if slot == 1 && same_weather(stamps[0], stamp) {
                offsets[0]
            } else {
                // Plumes have no spheres to keep.
                let shapes = &mut super::CellShapes::default();
                geometry::append(
                    &mut self.words,
                    self.capacity,
                    field,
                    shapes,
                    &region,
                    stamp,
                )?
                .offset
            };
        }
        let mip_offset = u32::try_from(self.words.len())
            .map_err(|_| Error::DeviceLimit("far cloud profile offset"))?;
        let packed = profile_mips();
        let mip_words = &packed.words;
        if mip_words.len() > self.capacity - self.words.len() {
            return Err(Error::DeviceLimit("far cloud density profiles"));
        }
        self.words.extend_from_slice(mip_words);
        self.words[0][0] = mip_offset;
        self.words[0][1] = mip_offset + packed.occupancy;
        queue.write_buffer(
            buffer,
            ((super::VIEW_HEADER_WORDS + 1 + HEADER_WORDS) * size_of::<geometry::Word>()) as u64,
            bytemuck::cast_slice(&self.words),
        );
        self.origin = origin;
        self.offsets = offsets;
        self.stamps = Some(stamps);
        Ok(size_of_val(self.words.as_slice()) as u64)
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "local metres and material uniforms"
    )]
    pub(super) fn header(
        &self,
        anchor: [f64; 2],
        types: &[Type],
        newer: f64,
    ) -> [geometry::Word; HEADER_WORDS] {
        let Some(stamps) = self.stamps else {
            return [[0; 4]; HEADER_WORDS];
        };
        let [a, b] = stamps.map(|stamp| resolve_type(types, stamp.parameters.kind));
        let [older, last] = stamps.map(|stamp| stamp.time);
        let lift = crate::noise::plume_lift(older + (last - older) * newer);
        // Column windows can have older stamps than the heaped keys.
        // A mixed type's base and depth interpolate within these bounds.
        // The small pad includes f32 packing of each column's height sum.
        let deck_bottom = types.iter().map(|t| t.base).fold(f64::INFINITY, f64::min) - 1.0;
        let deck_top = types
            .iter()
            .map(|t| t.base + t.depth[0])
            .fold(f64::NEG_INFINITY, f64::max)
            + 1.0;
        [
            [GRID, self.offsets[0], self.offsets[1], 0],
            [
                (self.origin[0] - anchor[0]) as f32,
                (self.origin[1] - anchor[1]) as f32,
                BIN_METRES as f32,
                self.apron as f32,
            ]
            .map(f32::to_bits),
            [a.base as f32, b.base as f32, 0.0, lift].map(f32::to_bits),
            [
                a.deck as f32,
                b.deck as f32,
                deck_bottom as f32,
                deck_top as f32,
            ]
            .map(f32::to_bits),
        ]
    }
}

fn same_weather(a: RowStamp, b: RowStamp) -> bool {
    a.time.to_bits() == b.time.to_bits()
        && a.parameters == b.parameters
        && a.procedural_share.to_bits() == b.procedural_share.to_bits()
}

// Each mip is averaged from base texels with a zero border, but for the base plane, which a heap
// stands on. The box's extent stays fixed at each level.
const SIDES: [usize; 4] = [
    HEAPED_PLUME_SIDE,
    1 + ((HEAPED_PLUME_SIDE - 1) >> 1),
    1 + ((HEAPED_PLUME_SIDE - 1) >> 2),
    1 + ((HEAPED_PLUME_SIDE - 1) >> 3),
];

struct ProfileMips {
    words: Vec<geometry::Word>,
    occupancy: u32,
}

fn profile_mips() -> &'static ProfileMips {
    static MIPS: std::sync::OnceLock<ProfileMips> = std::sync::OnceLock::new();
    MIPS.get_or_init(|| {
        let side = HEAPED_PLUME_SIDE;
        let mut bytes = Vec::new();
        let mut masks = Vec::new();
        for profile in HEAPED_PLUME_PROFILES.chunks_exact(side.pow(3)) {
            bytes.extend_from_slice(profile);
            masks.push(profile_occupancy(profile, side));
            for (level, &mip_side) in SIDES.iter().enumerate().skip(1) {
                let start = bytes.len();
                let scale = 1 << level;
                let radius = scale / 2;
                for y in 0..mip_side {
                    for z in 0..mip_side {
                        for x in 0..mip_side {
                            let edge = |v| v == 0 || v + 1 == mip_side;
                            if edge(x) || edge(z) || y + 1 == mip_side {
                                bytes.push(0);
                                continue;
                            }
                            let mut sum = 0;
                            for sy in (y * scale).saturating_sub(radius)..y * scale + radius {
                                for sz in z * scale - radius..z * scale + radius {
                                    for sx in x * scale - radius..x * scale + radius {
                                        sum += usize::from(profile[(sy * side + sz) * side + sx]);
                                    }
                                }
                            }
                            let rows = if y == 0 { radius } else { scale };
                            let average = sum / (rows * scale * scale);
                            bytes.push(u8::try_from(average).expect("byte average"));
                        }
                    }
                }
                masks.push(profile_occupancy(&bytes[start..], mip_side));
            }
        }
        bytes.resize(bytes.len().next_multiple_of(16), 0);
        let occupancy = u32::try_from(bytes.len() / 16).expect("profile sizes are fixed");
        let mut words: Vec<_> = bytes
            .as_chunks::<16>()
            .0
            .iter()
            .map(|bytes| {
                std::array::from_fn(|i| {
                    u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().expect("four bytes"))
                })
            })
            .collect();
        words.extend(
            masks
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[a, b]| [a[0], a[1], b[0], b[1]]),
        );
        ProfileMips { words, occupancy }
    })
}

/// Every profile's filtered mips stacked in one 3D texture for hardware
/// trilinear reads. Mip `m` of profile `p` occupies x and z rows below its
/// side and the layers from `MIP_ATLAS_BASES[m] + p * side`. Returns the
/// bytes and the extent; the unused texels are zero.
/// Bytes of every profile's base and filtered mips, profile after profile,
/// packed sixteen to a word. The fill addresses a profile's mips from its base.
pub(super) fn profile_mip_words() -> &'static [geometry::Word] {
    let mips = profile_mips();
    &mips.words[..mips.occupancy as usize]
}

/// Bytes from one profile's base to the next, across its four mips.
pub(super) const PROFILE_STRIDE: usize =
    SIDES[0].pow(3) + SIDES[1].pow(3) + SIDES[2].pow(3) + SIDES[3].pow(3);

pub(crate) fn profile_mip_atlas() -> (Vec<u8>, [u32; 3]) {
    let side = HEAPED_PLUME_SIDE;
    let count = HEAPED_PLUME_PROFILES.len() / side.pow(3);
    let mips = profile_mips();
    let bytes: Vec<u8> = mips.words[..mips.occupancy as usize]
        .iter()
        .flat_map(|word| word.iter().flat_map(|w| w.to_le_bytes()))
        .collect();
    let per_profile: usize = SIDES.iter().map(|s| s.pow(3)).sum();
    let depth: usize = SIDES.iter().map(|s| s * count).sum();
    let mut atlas = vec![0u8; side * side * depth];
    let mut base = 0;
    for (level, &mip_side) in SIDES.iter().enumerate() {
        let first: usize = SIDES[..level].iter().map(|s| s.pow(3)).sum();
        for profile in 0..count {
            let source = &bytes[profile * per_profile + first..][..mip_side.pow(3)];
            for y in 0..mip_side {
                for z in 0..mip_side {
                    let from = (y * mip_side + z) * mip_side;
                    let to = ((base + profile * mip_side + y) * side + z) * side;
                    atlas[to..to + mip_side].copy_from_slice(&source[from..from + mip_side]);
                }
            }
        }
        base += mip_side * count;
    }
    let extent = [side, side, depth].map(|v| u32::try_from(v).expect("atlas extent"));
    (atlas, extent)
}

// 4^3 bricks in profile coordinates. Include both trilinear endpoints
// at each brick boundary. Build after baking the warp, and separately for
// each filtered mip, whose interpolation can reach beyond a base brick.
fn profile_occupancy(voxels: &[u8], side: usize) -> [u32; 2] {
    let mut mask = [0; 2];
    let intervals = side - 1;
    for brick in 0..64 {
        let [x, z, y] = [brick % 4, brick / 4 % 4, brick / 16]
            .map(|axis| axis * intervals / 4..=((axis + 1) * intervals).div_ceil(4));
        if y.into_iter().any(|j| {
            z.clone().any(|k| {
                let row = (j * side + k) * side;
                voxels[row + *x.start()..=row + *x.end()]
                    .iter()
                    .any(|&v| v != 0)
            })
        }) {
            mask[brick / 32] |= 1 << (brick % 32);
        }
    }
    mask
}
