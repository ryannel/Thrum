//! Boundary between the SDK's sampled action map and SESSION's three axes and
//! ordered actions. Only sampled maps use the first action. Commands use the
//! remaining positions once the host admits them.

use std::sync::Arc;

use smallvec::SmallVec;
use thrum_network::{
    input_batch::{ActionView, ActionWire, InputCodecError, MAX_ACTION_BYTES},
    session::Controls,
};

use super::{ACTION_BYTES, Frame, OfferedFrame};
use crate::input::offer::CardAt;

const SAMPLE: u32 = 1;
const PAUSE: u32 = 2;
const LOBBY_START: u32 = 3;
const LOBBY_READY: u32 = 4;
const LOBBY_CONTINUE: u32 = 5;
const LOBBY_SETUP: u32 = 6;
const PROFILE_PIECE: u32 = 9;
const OFFER_REPLY: u32 = 10;
const SCENE_REQUEST: u32 = 11;
const SHARED_SETTING: u32 = 12;
#[cfg(feature = "dev")]
const DEV_EDIT: u32 = 13;
mod restore;
pub(crate) use restore::take_restore;
use restore::{RESTORE_PIECE, RESTORE_SCENE};

const FIRST_COMMAND: u32 = 14;
const RADIX: u64 = 65_535;
const AXIS_MAX: i32 = 32_767;
const PACKED_LIMIT: u64 = 1 << (super::AXIS_BITS - 1);

#[derive(Clone)]
pub(crate) struct Sample {
    schema: u32,
    bytes: SmallVec<[u8; 32]>,
    value: Option<crate::runtime::ValueRef>,
}

impl PartialEq for Sample {
    fn eq(&self, other: &Self) -> bool {
        self.schema == other.schema && self.bytes == other.bytes
    }
}

pub(crate) struct Wire {
    commands: Vec<crate::runtime::DecodeValue>,
    shared_settings: Vec<crate::runtime::DecodeValue>,
    setup: Option<crate::game::multiplayer::lobby::SetupWire>,
    content: Arc<crate::content::Catalog>,
}

impl Wire {
    pub(crate) fn registered(
        program: &crate::scene::Program,
        shared_settings: &[crate::settings::Shared],
    ) -> Self {
        Self {
            commands: program
                .command_readers
                .iter()
                .map(|reader| reader.decode)
                .collect(),
            shared_settings: shared_settings
                .iter()
                .map(|setting| setting.decode)
                .collect(),
            content: Arc::clone(&program.content),
            setup: program.lobby_setup,
        }
    }
}

impl ActionWire<Sample> for Wire {
    fn encode(
        &self,
        sample: &Sample,
        destination: &mut [u8],
    ) -> Result<(u32, usize), InputCodecError> {
        if sample.bytes.len() > MAX_ACTION_BYTES {
            return Err(InputCodecError::ActionTooLarge);
        }
        let output = destination
            .get_mut(..sample.bytes.len())
            .ok_or(InputCodecError::DestinationTooSmall)?;
        output.copy_from_slice(&sample.bytes);
        Ok((sample.schema, sample.bytes.len()))
    }

    fn decode(&self, view: ActionView<'_>) -> Result<Sample, InputCodecError> {
        if view.payload.len() > ACTION_BYTES {
            return Err(InputCodecError::InvalidAction);
        }
        let value = match view.schema_id {
            SAMPLE if view.payload.last() != Some(&0) => None,
            PAUSE if matches!(view.payload, [0..=3]) => None,
            LOBBY_START | LOBBY_CONTINUE if view.payload.is_empty() => None,
            LOBBY_READY if matches!(view.payload, [0 | 1]) => None,
            RESTORE_PIECE | RESTORE_SCENE => None,
            SCENE_REQUEST if view.payload.len() >= 2 => None,
            OFFER_REPLY if view.payload.len() == 24 => None,
            PROFILE_PIECE
                if view.payload.len() > 8
                    && view.payload.len() <= 8 + crate::game::save::profile::CHUNK =>
            {
                None
            }
            LOBBY_SETUP => {
                let decoder = self.setup.ok_or(InputCodecError::InvalidAction)?.decode;
                Some(
                    decoder(view.payload, &self.content)
                        .map_err(|_| InputCodecError::InvalidAction)?,
                )
            }
            SHARED_SETTING => {
                let (head, body) = view
                    .payload
                    .split_at_checked(2)
                    .ok_or(InputCodecError::InvalidAction)?;
                let index = usize::from(u16::from_le_bytes([head[0], head[1]]));
                let decode = self
                    .shared_settings
                    .get(index)
                    .ok_or(InputCodecError::InvalidAction)?;
                Some(decode(body, &self.content).map_err(|_| InputCodecError::InvalidAction)?)
            }
            #[cfg(feature = "dev")]
            DEV_EDIT
                if serde_json::from_slice::<crate::game::recording::DevEdit>(view.payload)
                    .is_ok() =>
            {
                None
            }
            schema if schema >= FIRST_COMMAND => {
                let index = usize::try_from(schema - FIRST_COMMAND)
                    .map_err(|_| InputCodecError::InvalidAction)?;
                let decode = self
                    .commands
                    .get(index)
                    .ok_or(InputCodecError::InvalidAction)?;
                Some(
                    decode(view.payload, &self.content)
                        .map_err(|_| InputCodecError::InvalidAction)?,
                )
            }
            _ => return Err(InputCodecError::InvalidAction),
        };
        Ok(Sample {
            schema: view.schema_id,
            bytes: SmallVec::from_slice(view.payload),
            value,
        })
    }
}

impl Sample {
    /// Whether this is how a player's controls stand, and not something they ordered.
    pub(crate) fn is_a_hand(&self) -> bool {
        self.schema == SAMPLE
    }

    pub(crate) fn offer_reply(offer: crate::OfferId, card: CardAt) -> Self {
        Self {
            schema: OFFER_REPLY,
            bytes: SmallVec::from_slice(&offer.match_bytes(card)),
            value: None,
        }
    }

    pub(crate) fn admitted_reply(&self) -> Option<(crate::OfferId, CardAt)> {
        if self.schema != OFFER_REPLY {
            return None;
        }
        crate::OfferId::match_choice(&self.bytes)
    }

    pub(crate) fn profile_piece(total: u32, offset: u32, content: &[u8]) -> Self {
        let mut bytes = SmallVec::with_capacity(8 + content.len());
        bytes.extend_from_slice(&total.to_le_bytes());
        bytes.extend_from_slice(&offset.to_le_bytes());
        bytes.extend_from_slice(content);
        Self {
            schema: PROFILE_PIECE,
            bytes,
            value: None,
        }
    }

    pub(crate) fn admitted_profile(
        &self,
        seat: usize,
    ) -> Option<crate::game::save::profile::Piece> {
        if self.schema != PROFILE_PIECE {
            return None;
        }
        let (header, bytes) = self.bytes.split_at_checked(8)?;
        Some(crate::game::save::profile::Piece {
            seat: u8::try_from(seat).ok()?,
            total: u32::from_le_bytes(header[..4].try_into().ok()?),
            offset: u32::from_le_bytes(header[4..].try_into().ok()?),
            bytes: bytes.to_vec(),
        })
    }

    pub(crate) const fn is_ordered(&self) -> bool {
        self.schema != SAMPLE
    }

    /// A pause request on the wire: 0 and 1 work the switch, 2 and 3 are the
    /// sender's modal letting go and holding.
    pub(crate) fn pause(ask: crate::runtime::PauseAsk) -> Self {
        use crate::runtime::PauseAsk;
        let byte = match ask {
            PauseAsk::Switch(on) => u8::from(on),
            PauseAsk::Hold(held) => 2 + u8::from(held),
        };
        Self {
            schema: PAUSE,
            bytes: SmallVec::from_slice(&[byte]),
            value: None,
        }
    }

    pub(crate) fn lobby_start() -> Self {
        Self {
            schema: LOBBY_START,
            bytes: SmallVec::new(),
            value: None,
        }
    }

    pub(crate) fn lobby_ready(ready: bool) -> Self {
        Self {
            schema: LOBBY_READY,
            bytes: SmallVec::from_slice(&[u8::from(ready)]),
            value: None,
        }
    }

    pub(crate) fn admits_ready(&self) -> Option<bool> {
        (self.schema == LOBBY_READY).then(|| self.bytes.as_slice() == [1])
    }

    pub(crate) fn lobby_setup(setup: &dyn crate::runtime::Value) -> Option<Self> {
        let mut bytes = thrum_core::profile::StateBytes::new(ACTION_BYTES);
        bytes.record(|digest| setup.encode_value(digest));
        Some(Self {
            schema: LOBBY_SETUP,
            bytes: SmallVec::from_vec(bytes.into_bytes()?),
            value: Some(Arc::from(setup.copy_box())),
        })
    }

    pub(crate) fn admitted_setup(&self) -> Option<&crate::runtime::ValueRef> {
        if self.schema == LOBBY_SETUP {
            self.value.as_ref()
        } else {
            None
        }
    }

    pub(crate) fn lobby_continue() -> Self {
        Self {
            schema: LOBBY_CONTINUE,
            bytes: SmallVec::new(),
            value: None,
        }
    }

    pub(crate) const fn lobby_entry(&self) -> Option<bool> {
        match self.schema {
            LOBBY_START => Some(false),
            LOBBY_CONTINUE => Some(true),
            _ => None,
        }
    }

    pub(crate) fn admitted_pause(&self) -> Option<crate::runtime::PauseAsk> {
        use crate::runtime::PauseAsk;
        if self.schema != PAUSE {
            return None;
        }
        match self.bytes.as_slice() {
            [0] => Some(PauseAsk::Switch(false)),
            [1] => Some(PauseAsk::Switch(true)),
            [2] => Some(PauseAsk::Hold(false)),
            [3] => Some(PauseAsk::Hold(true)),
            _ => None,
        }
    }

    pub(crate) fn command(
        message: &crate::input::command::Message,
        program: &crate::scene::Program,
    ) -> Option<Self> {
        let index = program
            .command_readers
            .iter()
            .position(|reader| reader.name == message.name())?;
        let schema = u32::try_from(index).ok()?.checked_add(FIRST_COMMAND)?;
        let mut bytes = thrum_core::profile::StateBytes::new(ACTION_BYTES);
        bytes.record(|digest| message.value.encode_value(digest));
        Some(Self {
            schema,
            bytes: SmallVec::from_vec(bytes.into_bytes()?),
            value: Some(Arc::clone(&message.value)),
        })
    }

    pub(crate) fn admitted_command(
        &self,
        player: crate::Player,
    ) -> Option<crate::input::command::Message> {
        if self.schema < FIRST_COMMAND {
            return None;
        }
        let value = Arc::clone(self.value.as_ref()?);
        Some(crate::input::command::Message { player, value })
    }

    pub(crate) fn shared_setting(
        setting: &dyn crate::runtime::Value,
        shared_settings: &[crate::settings::Shared],
    ) -> Option<Self> {
        let index = shared_settings
            .iter()
            .position(|entry| entry.name == setting.name())?;
        let index = u16::try_from(index).ok()?;
        let mut bytes = thrum_core::profile::StateBytes::new(ACTION_BYTES.saturating_sub(2));
        bytes.record(|digest| setting.encode_value(digest));
        let body = bytes.into_bytes()?;
        let mut payload = SmallVec::with_capacity(2 + body.len());
        payload.extend_from_slice(&index.to_le_bytes());
        payload.extend_from_slice(&body);
        Some(Self {
            schema: SHARED_SETTING,
            bytes: payload,
            value: Some(Arc::from(setting.copy_box())),
        })
    }

    pub(crate) fn admitted_shared_setting(&self) -> Option<&crate::runtime::ValueRef> {
        if self.schema == SHARED_SETTING {
            self.value.as_ref()
        } else {
            None
        }
    }

    #[cfg(feature = "dev")]
    pub(crate) fn dev_edit(edit: &crate::game::recording::DevEdit) -> Option<Self> {
        let bytes = serde_json::to_vec(edit).ok()?;
        if bytes.len() > ACTION_BYTES {
            return None;
        }
        Some(Self {
            schema: DEV_EDIT,
            bytes: SmallVec::from_vec(bytes),
            value: None,
        })
    }

    #[cfg(feature = "dev")]
    pub(crate) fn admitted_dev_edit(&self) -> Option<crate::game::recording::DevEdit> {
        if self.schema != DEV_EDIT {
            return None;
        }
        serde_json::from_slice(&self.bytes).ok()
    }
}

pub(crate) fn controls(sample: &OfferedFrame) -> Controls<Sample> {
    let OfferedFrame::Sample(frame) = sample else {
        return Controls::axes([0.0; 3]);
    };
    if !sample.fresh() {
        return Controls::axes([0.0; 3]);
    }
    let end = frame
        .action
        .iter()
        .rposition(|&byte| byte != 0)
        .map_or(0, |i| i + 1);
    // Drop the sampled flag from the 48-bit word. There are then exactly
    // 2^47 possible values, all of which fit three base-65535 digits. Offset by
    // one so transport's all-zero neutral axes can never be a fresh sample.
    let mut packed = (frame.axes >> 1) + 1;
    let axes = std::array::from_fn(|_| {
        let digit = i32::try_from(packed % RADIX).expect("a digit fits i32");
        packed /= RADIX;
        let signed = if digit > AXIS_MAX {
            digit - 65_535
        } else {
            digit
        };
        f32::from(i16::try_from(signed).expect("a signed SESSION axis")) / 32_767.0
    });
    let mut controls = Controls::axes(axes);
    controls.actions.push(Sample {
        schema: SAMPLE,
        bytes: SmallVec::from_slice(&frame.action[..end]),
        value: None,
    });
    controls
}

pub(crate) fn admitted(axes: [f32; 3], samples: &[Sample]) -> OfferedFrame {
    let Some(packed) = unpack_axes(axes) else {
        return OfferedFrame::Neutral;
    };
    let Some(sample) = samples.first().filter(|sample| sample.schema == SAMPLE) else {
        // SESSION retains axes on a held frame but removes its timed actions.
        // Leave the SDK's last press count and sent fields standing.
        return OfferedFrame::Repeat;
    };
    let mut frame = Frame {
        axes: ((packed - 1) << 1) | 1,
        ..Frame::default()
    };
    frame.action[..sample.bytes.len()].copy_from_slice(&sample.bytes);
    OfferedFrame::Sample(frame)
}

fn unpack_axes(axes: [f32; 3]) -> Option<u64> {
    let mut packed = 0;
    for axis in axes.into_iter().rev() {
        if !(-1.0..=1.0).contains(&axis) {
            return None;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "values are finite and bounded to a signed axis"
        )]
        let signed = (f64::from(axis) * f64::from(AXIS_MAX)).round() as i32;
        let digit = if signed < 0 { signed + 65_535 } else { signed };
        packed = packed * RADIX + u64::try_from(digit).expect("nonnegative digit");
    }
    (1..=PACKED_LIMIT).contains(&packed).then_some(packed)
}

#[cfg(test)]
mod tests {
    use thrum_network::input_batch::canonical_axes;

    use super::*;

    fn sampled_only() -> Wire {
        Wire {
            commands: Vec::new(),
            shared_settings: Vec::new(),
            setup: None,
            content: Arc::default(),
        }
    }

    #[test]
    fn the_wire_refuses_unknown_and_noncanonical_actions() {
        let wire = sampled_only();
        for (schema_id, payload) in [
            (0, &[][..]),
            (SAMPLE, &[8, 0]),
            (PAUSE, &[]),
            (PAUSE, &[4]),
            (FIRST_COMMAND, &[]),
        ] {
            assert!(matches!(
                wire.decode(ActionView { schema_id, payload }),
                Err(InputCodecError::InvalidAction)
            ));
        }
    }

    #[test]
    fn sampled_bits_round_trip_through_session_quantization() {
        let essentials = [
            0,
            1,
            32_767,
            32_768,
            RADIX - 1,
            RADIX,
            RADIX + 1,
            PACKED_LIMIT - 1,
        ];
        let mut bits = 1_u64;
        for packed in essentials.into_iter().chain((0..8_192).map(|_| {
            bits = bits.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            bits % PACKED_LIMIT
        })) {
            let frame = Frame {
                axes: packed << 1 | 1,
                ..Frame::default()
            };
            let mut frame = frame;
            frame.action[0] = 8;
            frame.action[ACTION_BYTES - 1] = 17;
            let controls = controls(&OfferedFrame::Sample(frame));
            let axes = canonical_axes(controls.axes).unwrap();
            let mut bytes = vec![0; ACTION_BYTES];
            let wire = sampled_only();
            let (schema_id, len) = wire.encode(&controls.actions[0], &mut bytes).unwrap();
            let sample = wire
                .decode(ActionView {
                    schema_id,
                    payload: &bytes[..len],
                })
                .unwrap();
            let restored = admitted(axes, &[sample]);
            assert!(matches!(restored, OfferedFrame::Sample(candidate) if candidate == frame));
        }
    }

    #[test]
    fn idle_samples_held_controls_and_neutral_controls_stay_distinct() {
        let authored = controls(&OfferedFrame::Sample(Frame {
            axes: 1,
            ..Frame::default()
        }));
        let axes = canonical_axes(authored.axes).unwrap();
        assert!(admitted(axes, &authored.actions).fresh());
        assert!(matches!(admitted(axes, &[]), OfferedFrame::Repeat));
        assert!(matches!(
            admitted([0.0; 3], &authored.actions),
            OfferedFrame::Neutral
        ));
        assert!(matches!(
            admitted([f32::NAN; 3], &[]),
            OfferedFrame::Neutral
        ));
    }
}

#[cfg(test)]
mod baseline_tests {
    use thrum_core::profile::{StateBytes, StateReader};

    use super::super::{Map, Maps};
    use crate::{Actions, Button, Player, input::frame::OfferedFrame, player::Roster};

    #[derive(Actions)]
    struct Buttons {
        #[bind(Key::Space)]
        jump: Button,
    }

    #[test]
    fn a_joined_world_does_not_read_an_already_admitted_press_again() {
        let roster = Roster::default();
        let layout = Maps::layout(std::iter::once(Map::of::<Buttons>())).unwrap();
        let mut host = layout.clone();
        let mut device = layout.clone();
        host.synchronize(&roster);
        device.synchronize(&roster);

        let player = Player::FIRST;
        let sample = device.sample::<Buttons>(player).unwrap();
        sample.jump.held = true;
        sample.jump.presses = 1;
        let pressed = OfferedFrame::Sample(device.capture(player));
        host.admit(player, &pressed, false);
        assert!(host.read::<Buttons>(0).unwrap().jump.pressed);

        let mut image = StateBytes::new(1_024);
        image.record(|digest| host.write_image(digest, false));
        let bytes = image.into_bytes().unwrap();
        let mut reader = StateReader::new(&bytes, 1_024).unwrap();
        let mut joined = Maps::read_image(&layout, &roster, &mut reader).unwrap();
        assert!(reader.is_finished());
        joined.admit(player, &pressed, false);
        assert!(joined.read::<Buttons>(0).unwrap().jump.held);
        assert!(!joined.read::<Buttons>(0).unwrap().jump.pressed);
        host.admit(player, &pressed, false);
        assert!(joined.eq(&host), "decoded action state differs");
    }
}
