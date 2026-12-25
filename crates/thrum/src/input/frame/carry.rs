//! Give recorded input to rules whose actions may have changed, by the name of each action.
//!
//! A frame holds its values packed in the order the maps declare them, so a map that gained or lost
//! an action packs every later one elsewhere. A recording says where its own sat.

use serde::{Deserialize, Serialize};
use thrum_core::profile::{StateBytes, StateDecodeError, StateReader};

use super::{ACTION_BYTES, Cursor, Frame, Maps, OfferedFrame, RecordedFrame};
#[cfg(feature = "dev")]
use crate::Player;
use crate::{
    Button, Data, Players,
    player::{Roster, SEAT_COUNT},
};

/// Where each action's value sits in a frame.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Layout(Vec<MapLayout>);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct MapLayout {
    name: String,
    fields: Vec<FieldLayout>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct FieldLayout {
    name: String,
    /// The identity of the value's type.
    value: u128,
    bits: usize,
    bytes: usize,
}

/// One action's room in a frame.
#[derive(Clone, Copy, Debug, Default)]
struct Room {
    axis: usize,
    bits: usize,
    action: usize,
    bytes: usize,
}

/// One recorded action, and where the running rules keep the same one.
#[derive(Debug)]
struct Move {
    /// The map and the action, as an author writes them.
    name: String,
    button: bool,
    from: Room,
    to: Option<Room>,
}

/// How frames recorded under other rules become frames of these.
#[derive(Debug)]
pub(crate) struct Carry(Vec<Move>);

fn short(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

impl Layout {
    pub(crate) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn add(&mut self, name: &str, slots: &[(&str, u128, usize, usize)]) {
        self.0.push(MapLayout {
            name: name.to_owned(),
            fields: slots
                .iter()
                .map(|&(name, value, bits, bytes)| FieldLayout {
                    name: name.to_owned(),
                    value,
                    bits,
                    bytes,
                })
                .collect(),
        });
    }

    /// Every action and its room. The first bit says that the frame is a sample.
    fn rooms(&self) -> impl Iterator<Item = (&MapLayout, &FieldLayout, Room)> {
        let (mut axis, mut action) = (1, 0);
        self.0
            .iter()
            .flat_map(|map| map.fields.iter().map(move |field| (map, field)))
            .map(move |(map, field)| {
                let room = Room {
                    axis,
                    bits: field.bits,
                    action,
                    bytes: field.bytes,
                };
                axis += field.bits;
                action += field.bytes;
                (map, field, room)
            })
    }

    fn fits(&self) -> bool {
        self.rooms().last().is_none_or(|(_, _, room)| {
            room.axis + room.bits <= 64 && room.action + room.bytes <= ACTION_BYTES
        })
    }
}

fn axis_bits(frame: &Frame, room: Room) -> u64 {
    let mask = 1_u64
        .checked_shl(u32::try_from(room.bits).unwrap_or(64))
        .map_or(u64::MAX, |end| end - 1);
    frame
        .axes
        .checked_shr(u32::try_from(room.axis).unwrap_or(64))
        .unwrap_or(0)
        & mask
}

fn bytes(frame: &Frame, room: Room) -> &[u8] {
    &frame.action[room.action..room.action + room.bytes]
}

impl Carry {
    /// `recorded` is what a file says of itself, so nothing here trusts it.
    pub(crate) fn between(recorded: &Layout, current: &Layout) -> Option<Self> {
        if !recorded.fits() {
            return None;
        }
        let here: Vec<_> = current.rooms().collect();
        Some(Self(
            recorded
                .rooms()
                .map(|(map, field, from)| {
                    let same = |whole: bool| {
                        here.iter().find(|(other, action, _)| {
                            (other.name == map.name
                                || !whole && short(&other.name) == short(&map.name))
                                && action.name == field.name
                                && action.value == field.value
                        })
                    };
                    Move {
                        name: format!("{}.{}", short(&map.name), field.name),
                        button: field.value == Button::SCHEMA_ID,
                        from,
                        to: same(true).or_else(|| same(false)).map(|(_, _, room)| *room),
                    }
                })
                .collect(),
        ))
    }

    /// The frame of these rules that says what `sample` did.
    ///
    /// A button counts its presses, so what a tick pressed is the difference from the sample
    /// `before` it, and that is added to what this world `last` admitted.
    fn frame(&self, sample: &Frame, before: &Frame, last: &Frame) -> Frame {
        let mut frame = Frame {
            axes: sample.axes & 1,
            ..Frame::default()
        };
        for (step, to) in self.0.iter().filter_map(|step| Some((step, step.to?))) {
            let mut value = axis_bits(sample, step.from);
            if step.button {
                let pressed = (value >> 1).wrapping_sub(axis_bits(before, step.from) >> 1);
                let presses = (axis_bits(last, to) >> 1).wrapping_add(pressed) & 3;
                value = value & 1 | presses << 1;
            }
            frame.axes |= value << to.axis;
            frame.action[to.action..to.action + to.bytes].copy_from_slice(bytes(sample, step.from));
        }
        frame
    }

    /// The actions worked in `sample` that these rules do not have.
    fn gone(&self, sample: &Frame, before: &Frame) -> impl Iterator<Item = &str> {
        let (sample, before) = (*sample, *before);
        self.0
            .iter()
            .filter(|step| step.to.is_none())
            .filter(move |step| {
                let value = axis_bits(&sample, step.from);
                let worked = if step.button {
                    value & 1 != 0 || value >> 1 != axis_bits(&before, step.from) >> 1
                } else {
                    value != 0
                };
                worked || bytes(&sample, step.from).iter().any(|&byte| byte != 0)
            })
            .map(|step| step.name.as_str())
    }
}

/// Every seat's last sample, as a recording goes on. It is laid out as the recording is.
#[derive(Clone, Copy, Default)]
pub(crate) struct Before([Frame; SEAT_COUNT]);

impl Before {
    /// What the world a recording starts from had last admitted. A recording that starts with its
    /// scene had admitted nothing.
    pub(crate) fn root(part: Option<&Part>) -> Self {
        let mut before = Self::default();
        if let Some(part) = part {
            before.pass(&part.last);
        }
        before
    }

    pub(crate) fn pass(&mut self, frames: &[RecordedFrame]) {
        for (before, frame) in self.0.iter_mut().zip(frames) {
            if let Some(sample) = frame.sample() {
                *before = sample;
            }
        }
    }

    /// Rewrite one tick's recorded frames for the rules that `maps` belong to. Returns the actions
    /// they work that these rules do not have.
    pub(crate) fn carry(
        &mut self,
        carry: &Carry,
        frames: &mut [RecordedFrame],
        maps: &Maps,
    ) -> Vec<String> {
        let mut gone = Vec::new();
        for (seat, frame) in frames.iter_mut().enumerate().take(SEAT_COUNT) {
            let Some(sample) = frame.sample() else {
                continue;
            };
            let before = &mut self.0[seat];
            for name in carry.gone(&sample, before) {
                if !gone.iter().any(|known| known == name) {
                    gone.push(name.to_owned());
                }
            }
            *frame = OfferedFrame::Sample(carry.frame(&sample, before, &maps.last(seat))).record();
            *before = sample;
        }
        gone
    }
}

/// The input of a world image, for rules that declare other actions than the ones that wrote it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Part {
    layout: Layout,
    /// How long it is in the image.
    bytes: usize,
    /// What each seat had last admitted.
    last: Vec<RecordedFrame>,
}

impl Part {
    pub(crate) fn of(maps: &Maps, roster: &Roster) -> Self {
        let wide = roster.is_wide();
        let mut image = StateBytes::new(usize::MAX);
        image.record(|sink| maps.write_image(sink, wide));
        Self {
            layout: maps.frame_layout(),
            bytes: image.len(),
            last: (0..super::seats(wide))
                .map(|seat| OfferedFrame::Sample(maps.last(seat)).record())
                .collect(),
        }
    }

    pub(crate) fn fits(&self, maps: &Maps) -> bool {
        self.layout == maps.frame_layout()
    }

    /// Read past this part, and keep the actions that `maps` declare too as they were held.
    pub(crate) fn pass_over(
        &self,
        maps: &Maps,
        roster: &Roster,
        reader: &mut StateReader<'_>,
    ) -> Result<Maps, StateDecodeError> {
        reader.read_slice(self.bytes)?;
        let mut maps = maps.clone();
        maps.synchronize(roster);
        if let Some(carry) = Carry::between(&self.layout, &maps.frame_layout()) {
            for player in Players(roster).iter() {
                if let Some(last) = self.last.get(player.seat()).and_then(RecordedFrame::sample) {
                    // Nothing was pressed since the sample itself.
                    let frame = carry.frame(&last, &last, &maps.last(player.seat()));
                    maps.admit(player, &OfferedFrame::Sample(frame), false);
                }
            }
        }
        Ok(maps)
    }
}

impl RecordedFrame {
    fn sample(&self) -> Option<Frame> {
        match self.clone().into_frame() {
            Ok(OfferedFrame::Sample(frame)) if frame.axes & 1 != 0 => Some(frame),
            _ => None,
        }
    }
}

impl Maps {
    /// Where each action sits in a frame of these maps.
    pub(crate) fn frame_layout(&self) -> Layout {
        let mut layout = Layout::default();
        for (map, _) in &self.maps {
            layout.add(map.name, map.slots);
        }
        layout
    }

    /// The last sample this seat admitted, as a frame.
    fn last(&self, seat: usize) -> Frame {
        let mut frame = Frame::default();
        let mut cursor = Cursor::at(&mut frame, 0, 0);
        cursor.put_bits(1, 1);
        for (_, map) in &self.maps {
            map.pack_last(seat, &mut cursor);
        }
        frame
    }

    /// Put a recorded frame where this player's devices would have sampled.
    #[cfg(feature = "dev")]
    pub(crate) fn stand_in(&mut self, player: Player, frame: &RecordedFrame) -> crate::Result {
        let seat = player.seat();
        if self.players[seat] != Some(player) {
            self.reset_seat(seat, Some(player));
        }
        // A tick whose sample was lost keeps the hands where they were.
        let mut frame = match frame.clone().into_frame()? {
            OfferedFrame::Sample(frame) => frame,
            OfferedFrame::Repeat => return Ok(()),
            OfferedFrame::Neutral => Frame::default(),
        };
        let mut cursor = Cursor::at(&mut frame, 1, 0);
        for (_, map) in &mut self.maps {
            map.unpack(seat, &mut cursor);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Axis;

    fn layout(fields: &[(&str, u128, usize)]) -> Layout {
        let slots: Vec<_> = fields
            .iter()
            .map(|&(name, value, bits)| (name, value, bits, 0))
            .collect();
        let mut layout = Layout::default();
        layout.add("game::rules::Steer", &slots);
        layout
    }

    #[test]
    fn a_recorded_action_finds_its_own_name_among_actions_that_moved() {
        let (axis, button) = (Axis::SCHEMA_ID, Button::SCHEMA_ID);
        let old = layout(&[
            ("brake", button, 3),
            ("jump", button, 3),
            ("turn", axis, 16),
        ]);
        let new = layout(&[("turn", axis, 16), ("dash", button, 3), ("jump", button, 3)]);
        let carry = Carry::between(&old, &new).expect("a layout that fits");
        // Held with one press counted since the sample before.
        let sample = Frame {
            axes: 1 | 0b011 << 1 | 0b101 << 4 | 0x1234 << 7,
            ..Frame::default()
        };
        let before = Frame {
            axes: 1 | 0b010 << 1 | 0b010 << 4,
            ..Frame::default()
        };
        // This world had already admitted three presses of `jump`.
        let last = Frame {
            axes: 1 | 0b110 << 20,
            ..Frame::default()
        };
        let frame = carry.frame(&sample, &before, &last);
        assert_eq!(frame.axes, 1 | 0x1234 << 1 | 0b001 << 20);
        let gone = |sample, before| {
            carry
                .gone(sample, before)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert_eq!(gone(&sample, &before), ["Steer.brake"]);
        assert_eq!(
            gone(&Frame::default(), &Frame::default()),
            Vec::<String>::new()
        );
        // The same name with another kind of value is another action.
        let retyped = layout(&[("jump", axis, 16)]);
        let carry = Carry::between(&old, &retyped).expect("a layout that fits");
        assert_eq!(carry.gone(&sample, &before).count(), 3);
        assert!(Carry::between(&layout(&[("huge", axis, 99)]), &new).is_none());
    }
}
