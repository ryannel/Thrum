//! A profile arrives on the ordered lane before its stay is created.

use std::sync::Arc;

use crate::{
    Data, Player, Resource, SaveType, Slot,
    data::{DataReader, DataWriter, InvalidData},
    runtime::State,
    save::SlotBytes,
};

use super::Storage;

const MAX_PROFILE_TRANSFER: usize = 64 * 1024 * 1024;
const SEATS: usize = crate::player::SEAT_COUNT;

#[derive(Clone, Copy)]
pub(crate) struct Spec {
    pub(crate) slot: Slot,
    pub(crate) limit: usize,
    apply: fn(&mut State, Player, Option<&SlotBytes>, &crate::content::Catalog),
}

impl Spec {
    pub(super) fn of<T: Resource + SaveType + Default>(slot: Slot) -> Self {
        Self {
            slot,
            limit: T::MAX_BYTES + crate::save::HEADER_BYTES,
            apply: |state, player, bytes, catalog| {
                let (value, _) = super::initial::<T>(bytes, catalog);
                if let Some(profiles) = state.resources.get_mut::<crate::PerPlayer<T>>()
                    && let Some(place) = profiles.get_mut(player)
                {
                    *place = value;
                }
            },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Intake([Option<Partial>; SEATS]);

#[derive(Clone, Debug, Default, PartialEq)]
struct Partial {
    total: u32,
    chunks: Vec<Arc<[u8]>>,
    received: u32,
}

impl Intake {
    pub(crate) fn offset(&self, seat: usize) -> Option<usize> {
        self.0
            .get(seat)?
            .as_ref()
            .map(|partial| partial.received as usize)
    }

    pub(crate) fn complete(&mut self, input: &Input, specs: &[Spec]) -> Vec<(usize, Vec<u8>)> {
        if specs.is_empty() {
            return Vec::new();
        }
        let limit = specs
            .iter()
            .map(|spec| spec.limit.saturating_add(4))
            .fold(0_usize, usize::saturating_add)
            .min(MAX_PROFILE_TRANSFER);
        for (seat, slot) in self.0.iter_mut().enumerate() {
            let bit = 1 << seat;
            if input.left & bit != 0 {
                *slot = None;
            }
            if input.begin & bit != 0 {
                *slot = Some(Partial::default());
            }
        }
        let mut complete = Vec::new();
        for piece in &input.pieces {
            let index = usize::from(piece.seat);
            let Some(slot) = self.0.get_mut(index) else {
                continue;
            };
            let Some(partial) = slot else { continue };
            let Some(end) = piece
                .offset
                .checked_add(u32::try_from(piece.bytes.len()).unwrap_or(u32::MAX))
            else {
                continue;
            };
            if piece.bytes.is_empty()
                || piece.bytes.len() > CHUNK
                || piece.offset != partial.received
                || end > piece.total
                || piece.total as usize > limit
                || (partial.received > 0 && partial.total != piece.total)
            {
                continue;
            }
            partial.total = piece.total;
            partial.chunks.push(Arc::from(piece.bytes.as_slice()));
            partial.received = end;
            if end == piece.total {
                let mut bytes = Vec::with_capacity(end as usize);
                for chunk in &partial.chunks {
                    bytes.extend_from_slice(chunk);
                }
                *slot = None;
                complete.push((index, bytes));
            }
        }
        complete
    }
}

pub(crate) const CHUNK: usize = 240;

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Input {
    pub(crate) begin: u8,
    pub(crate) left: u8,
    pub(crate) pieces: Vec<Piece>,
}

impl Input {
    pub(crate) fn is_empty(&self) -> bool {
        self.begin == 0 && self.left == 0 && self.pieces.is_empty()
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Piece {
    pub(crate) seat: u8,
    pub(crate) total: u32,
    pub(crate) offset: u32,
    pub(crate) bytes: Vec<u8>,
}

pub(crate) fn apply(
    specs: &[Spec],
    state: &mut State,
    player: Player,
    mut packed: &[u8],
    catalog: &crate::content::Catalog,
) {
    for spec in specs {
        let bytes = packed.split_at_checked(4).and_then(|(size, rest)| {
            let size = u32::from_le_bytes(size.try_into().ok()?) as usize;
            let (bytes, remainder) = rest.split_at_checked(size)?;
            packed = remainder;
            (size != 0 && size <= spec.limit).then(|| SlotBytes(bytes.to_vec()))
        });
        (spec.apply)(state, player, bytes.as_ref(), catalog);
    }
}

pub(in crate::game) fn packed(specs: &[Spec], storage: &Storage) -> Vec<u8> {
    let mut result = Vec::new();
    for (index, spec) in specs.iter().enumerate() {
        let remaining_headers = (specs.len() - index).saturating_mul(4);
        let loaded = storage
            .slot_bytes(spec.slot)
            .ok()
            .flatten()
            .filter(|value| value.0.len() <= spec.limit);
        if let Some(SlotBytes(bytes)) = loaded
            && result
                .len()
                .saturating_add(bytes.len())
                .saturating_add(remaining_headers)
                <= MAX_PROFILE_TRANSFER
        {
            result.extend(
                u32::try_from(bytes.len())
                    .expect("bounded profile")
                    .to_le_bytes(),
            );
            result.extend(bytes);
        } else {
            result.extend(0_u32.to_le_bytes());
        }
    }
    result
}

impl Resource for Intake {}
impl Data for Intake {
    const SCHEMA: &'static str = "thrum::match::ProfileIntake";
    const MAX_ENCODED_BYTES: usize = SEATS * (MAX_PROFILE_TRANSFER + 16);

    fn same_encoding(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).all(|(a, b)| match (a, b) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                a.total == b.total
                    && a.received == b.received
                    && a.chunks
                        .iter()
                        .flat_map(|chunk| chunk.iter())
                        .eq(b.chunks.iter().flat_map(|chunk| chunk.iter()))
            }
            _ => false,
        })
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        for slot in &self.0 {
            slot.is_some().write(writer);
            if let Some(partial) = slot {
                partial.total.write(writer);
                partial.received.write(writer);
                for chunk in &partial.chunks {
                    writer.digest.bytes(chunk);
                }
            }
        }
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        let mut slots = Self::default();
        for slot in &mut slots.0 {
            if !bool::read(reader)? {
                continue;
            }
            let total = u32::read(reader)?;
            let received = u32::read(reader)?;
            if total as usize > MAX_PROFILE_TRANSFER || (received != 0 && received >= total) {
                return Err(InvalidData);
            }
            reader
                .0
                .charge_allocation(received as usize)
                .map_err(|_| InvalidData)?;
            let bytes = reader
                .0
                .read_slice(received as usize)
                .map_err(|_| InvalidData)?;
            let chunks = bytes.chunks(CHUNK).map(Arc::from).collect();
            *slot = Some(Partial {
                total,
                chunks,
                received,
            });
        }
        Ok(slots)
    }
}
