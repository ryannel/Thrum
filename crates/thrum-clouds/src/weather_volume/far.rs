//! Air-frame bins and reusable padded density mips for distant heaped clouds.
use super::{geometry, keys::Keys};
use crate::{Error, RowStamp, weather::resolve_type};
use thrum_cloud_model::{Field, HEAPED_PLUME_PROFILES, HEAPED_PLUME_SIDE, Profile, Type};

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
        keys: Keys,
        air: [f64; 2],
    ) -> Result<(), Error> {
        let origin = air.map(|axis| {
            (axis / CENTRE_INCREMENT).floor() * CENTRE_INCREMENT - f64::from(GRID / 2) * BIN_METRES
        });
        let stamps = keys.published();
        if self.stamps.is_some_and(|old| {
            old.into_iter().zip(stamps).all(|(a, b)| same_weather(a, b))
                && crate::weather::same_origin(self.origin, origin)
        }) {
            return Ok(());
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
                geometry::append(&mut self.words, self.capacity, field, &region, stamp)?.offset
            };
        }
        let mip_offset = u32::try_from(self.words.len())
            .map_err(|_| Error::DeviceLimit("far cloud profile offset"))?;
        let mip_words = profile_mips();
        if mip_words.len() > self.capacity - self.words.len() {
            return Err(Error::DeviceLimit("far cloud density profiles"));
        }
        self.words.extend_from_slice(mip_words);
        self.words[0][0] = mip_offset;
        queue.write_buffer(
            buffer,
            ((super::VIEW_HEADER_WORDS + 1 + HEADER_WORDS) * size_of::<geometry::Word>()) as u64,
            bytemuck::cast_slice(&self.words),
        );
        self.origin = origin;
        self.offsets = offsets;
        self.stamps = Some(stamps);
        Ok(())
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "local metres and material uniforms"
    )]
    pub(super) fn header(
        &self,
        anchor: [f64; 2],
        types: &[Type],
        model: Profile,
    ) -> [geometry::Word; HEADER_WORDS] {
        let Some(stamps) = self.stamps else {
            return [[0; 4]; HEADER_WORDS];
        };
        let [a, b] = stamps.map(|stamp| resolve_type(types, stamp.parameters.kind));
        [
            [GRID, self.offsets[0], self.offsets[1], 0],
            [
                (self.origin[0] - anchor[0]) as f32,
                (self.origin[1] - anchor[1]) as f32,
                BIN_METRES as f32,
                self.apron as f32,
            ]
            .map(f32::to_bits),
            [a.base as f32, b.base as f32, model.puff_fade as f32, 0.0].map(f32::to_bits),
            [a.deck as f32, b.deck as f32, 0.0, 0.0].map(f32::to_bits),
        ]
    }
}

fn same_weather(a: RowStamp, b: RowStamp) -> bool {
    a.time.to_bits() == b.time.to_bits()
        && a.parameters == b.parameters
        && a.procedural_share.to_bits() == b.procedural_share.to_bits()
}

// Each mip is averaged from base texels with a zero border. The box's extent
// stays fixed at each level, and the outer voxel at each side stays empty.
const SIDES: [usize; 4] = [
    HEAPED_PLUME_SIDE,
    1 + ((HEAPED_PLUME_SIDE - 1) >> 1),
    1 + ((HEAPED_PLUME_SIDE - 1) >> 2),
    1 + ((HEAPED_PLUME_SIDE - 1) >> 3),
];

fn profile_mips() -> &'static [geometry::Word] {
    static MIPS: std::sync::OnceLock<Vec<geometry::Word>> = std::sync::OnceLock::new();
    MIPS.get_or_init(|| {
        let side = HEAPED_PLUME_SIDE;
        let mut bytes = Vec::new();
        for profile in HEAPED_PLUME_PROFILES.chunks_exact(side.pow(3)) {
            bytes.extend_from_slice(profile);
            for (level, &mip_side) in SIDES.iter().enumerate().skip(1) {
                let scale = 1 << level;
                let radius = scale / 2;
                for y in 0..mip_side {
                    for z in 0..mip_side {
                        for x in 0..mip_side {
                            if [x, y, z].iter().any(|&v| v == 0 || v + 1 == mip_side) {
                                bytes.push(0);
                                continue;
                            }
                            let mut sum = 0;
                            for sy in y * scale - radius..y * scale + radius {
                                for sz in z * scale - radius..z * scale + radius {
                                    for sx in x * scale - radius..x * scale + radius {
                                        sum += usize::from(profile[(sy * side + sz) * side + sx]);
                                    }
                                }
                            }
                            bytes.push(u8::try_from(sum / scale.pow(3)).expect("byte average"));
                        }
                    }
                }
            }
        }
        bytes.resize(bytes.len().next_multiple_of(16), 0);
        bytes
            .as_chunks::<16>()
            .0
            .iter()
            .map(|bytes| {
                std::array::from_fn(|i| {
                    u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().expect("four bytes"))
                })
            })
            .collect()
    })
}
