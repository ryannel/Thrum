//! Compact restore pieces sent only by the listen host on the admitted clock.

use smallvec::SmallVec;

use super::{ACTION_BYTES, SCENE_REQUEST, Sample};
use crate::{
    game::save::Piece,
    runtime::{Value, ValueRef},
    scene::Program,
};

pub(super) const RESTORE_PIECE: u32 = 7;
pub(super) const RESTORE_SCENE: u32 = 8;
const PIECE_HEADER: usize = 2 + 4 + 4 + 1;

impl Sample {
    pub(crate) fn restore_piece(piece: &Piece, max: usize, program: &Program) -> Option<Self> {
        let decoder = program
            .save_decoders
            .iter()
            .position(|decoder| decoder.name == piece.name)?;
        let slot = piece.slot.as_bytes();
        let size = PIECE_HEADER + slot.len() + piece.bytes.len();
        if size > max.min(ACTION_BYTES) || piece.total > program.save_decoders[decoder].max {
            return None;
        }
        let mut bytes = SmallVec::with_capacity(size);
        bytes.extend_from_slice(&u16::try_from(decoder).ok()?.to_le_bytes());
        bytes.extend_from_slice(&u32::try_from(piece.total).ok()?.to_le_bytes());
        bytes.extend_from_slice(&u32::try_from(piece.offset).ok()?.to_le_bytes());
        bytes.push(u8::try_from(slot.len()).ok()?);
        bytes.extend_from_slice(slot);
        bytes.extend_from_slice(&piece.bytes);
        Some(Self {
            schema: RESTORE_PIECE,
            bytes,
            value: None,
        })
    }

    pub(crate) fn restore_scene(scene: &dyn Value, program: &Program) -> Option<Self> {
        Self::scene_action(RESTORE_SCENE, scene, program)
    }

    pub(crate) fn scene_request(scene: &dyn Value, program: &Program) -> Option<Self> {
        Self::scene_action(SCENE_REQUEST, scene, program)
    }

    fn scene_action(schema: u32, scene: &dyn Value, program: &Program) -> Option<Self> {
        let index = program
            .names()
            .0
            .iter()
            .position(|known| known.id == scene.id())?;
        let mut bytes = thrum_core::profile::StateBytes::new(ACTION_BYTES);
        let index = u16::try_from(index).ok()?.to_le_bytes();
        bytes.record(|digest| {
            digest.bytes(&index);
            scene.encode_value(digest);
        });
        Some(Self {
            schema,
            bytes: SmallVec::from_vec(bytes.into_bytes()?),
            value: None,
        })
    }

    pub(crate) fn restore_room(slot: &str, budget: usize) -> usize {
        budget
            .min(ACTION_BYTES)
            .saturating_sub(PIECE_HEADER + slot.len())
    }

    pub(crate) fn wire_bytes(&self) -> usize {
        self.bytes.len() + 6
    }

    pub(crate) fn is_restore(&self) -> bool {
        matches!(self.schema, RESTORE_PIECE | RESTORE_SCENE)
    }

    pub(crate) fn admitted_restore_piece(&self, program: &Program) -> Option<Piece> {
        if self.schema != RESTORE_PIECE {
            return None;
        }
        let (header, tail) = self.bytes.split_at_checked(PIECE_HEADER)?;
        let index = u16::from_le_bytes(header[..2].try_into().ok()?);
        let decoder = program.save_decoders.get(usize::from(index))?;
        let total = u32::from_le_bytes(header[2..6].try_into().ok()?) as usize;
        let offset = u32::from_le_bytes(header[6..10].try_into().ok()?) as usize;
        let (slot, content) = tail.split_at_checked(usize::from(header[10]))?;
        let slot = std::str::from_utf8(slot).ok()?;
        if total > decoder.max
            || content.is_empty()
            || offset.checked_add(content.len())? > total
            || slot.is_empty()
            || slot.len() > 64
            || !slot
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            return None;
        }
        Some(Piece {
            name: decoder.name.into(),
            slot: slot.into(),
            total,
            offset,
            bytes: content.to_vec(),
        })
    }

    pub(crate) fn admitted_restore_scene(&self, program: &Program) -> Option<ValueRef> {
        if self.schema != RESTORE_SCENE {
            return None;
        }
        self.decode_scene(program)
    }

    pub(crate) fn admitted_scene_request(&self, program: &Program) -> Option<ValueRef> {
        if self.schema != SCENE_REQUEST {
            return None;
        }
        self.decode_scene(program)
    }

    fn decode_scene(&self, program: &Program) -> Option<ValueRef> {
        let (index, bytes) = self.bytes.split_at_checked(2)?;
        let scene = program
            .names()
            .0
            .get(usize::from(u16::from_le_bytes(index.try_into().ok()?)))?;
        (scene.portable)(bytes, &program.content).ok()
    }
}

pub(crate) fn take_restore(
    input: &mut crate::player::TickInputs,
    action: &Sample,
    program: &Program,
) {
    if input.restore.is_none() {
        input.restore = action.admitted_restore_piece(program);
    }
    if input.scene.is_none()
        && input
            .restore
            .as_ref()
            .is_some_and(|piece| piece.offset + piece.bytes.len() == piece.total)
    {
        input.scene = action.admitted_restore_scene(program);
    }
}
