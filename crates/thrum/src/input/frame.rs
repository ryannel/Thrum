use crate::frame::input::{DeviceInput, InputContext, ScreenInput};

use std::{
    any::{Any, TypeId},
    fmt,
};

use thrum_core::profile::{Digest, StateBytes, StateReader};

use super::Actions;
use crate::{
    Data, Error, Player, Players, Result,
    names::type_name,
    player::{FIRST_SEATS, Roster, SEAT_COUNT},
};

pub(crate) mod carry;
#[cfg(feature = "multiplayer")]
pub(crate) mod session;

const AXIS_BITS: usize = 3 * 16;
pub(crate) const ACTION_BYTES: usize = 256;

/// How a player's values were admitted to a tick.
#[doc(hidden)]
#[derive(Clone, Copy, Default)]
///
/// ```
/// use thrum::__derive::InputAdmission;
/// let _admission = InputAdmission::Sample;
/// ```
pub enum Admission {
    #[default]
    ///
    /// ```
    /// let _admission = thrum::__derive::InputAdmission::Sample;
    /// ```
    Sample,
    ///
    /// ```
    /// let _admission = thrum::__derive::InputAdmission::Repeat;
    /// ```
    Repeat,
    ///
    /// ```
    /// let _admission = thrum::__derive::InputAdmission::Neutral;
    /// ```
    Neutral,
    ///
    /// ```
    /// let _admission = thrum::__derive::InputAdmission::Bot;
    /// ```
    Bot,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Frame {
    axes: u64,
    action: [u8; ACTION_BYTES],
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            axes: 0,
            action: [0; ACTION_BYTES],
        }
    }
}

/// The cursor used by the generated action-map codecs.
#[doc(hidden)]
///
/// ```
/// use thrum::__derive::InputCursor;
/// fn put(cursor: &mut InputCursor<'_>) { cursor.put_sent(&42_u32); }
/// ```
pub struct Cursor<'a> {
    frame: &'a mut Frame,
    axis: usize,
    action: usize,
}

impl<'a> Cursor<'a> {
    fn at(frame: &'a mut Frame, axis: usize, action: usize) -> Self {
        Self {
            frame,
            axis,
            action,
        }
    }

    pub(crate) fn put_bits(&mut self, count: usize, value: u64) {
        self.frame.axes |= value << self.axis;
        self.axis += count;
    }

    pub(crate) fn take_bits(&mut self, count: usize) -> u64 {
        let value = (self.frame.axes >> self.axis) & ((1 << count) - 1);
        self.axis += count;
        value
    }

    pub(crate) fn put_action<const N: usize>(&mut self, value: [u8; N]) {
        self.frame.action[self.action..][..N].copy_from_slice(&value);
        self.action += N;
    }

    pub(crate) fn take_action<const N: usize>(&mut self) -> [u8; N] {
        let value = self.frame.action[self.action..][..N]
            .try_into()
            .expect("checked action layout");
        self.action += N;
        value
    }

    /// Write an authored sent field into its bounded position in the shared action.
    ///
    /// # Panics
    /// A custom data codec exceeded the size it declared.
    ///
    /// ```
    /// use thrum::__derive::InputCursor;
    /// fn put(cursor: &mut InputCursor<'_>) { cursor.put_sent(&42_u32); }
    /// ```
    pub fn put_sent<T: Data>(&mut self, value: &T) {
        let size = T::MAX_ENCODED_BYTES;
        let mut output = StateBytes::new(size);
        output.record(|digest| value.write(&mut crate::__derive::DataWriter::new(digest)));
        let bytes = output.into_bytes().expect("declared bounded data encoding");
        self.frame.action[self.action..][..bytes.len()].copy_from_slice(&bytes);
        self.action += size;
    }

    /// Read an authored sent field from its bounded position.
    ///
    /// # Panics
    /// The compiler-generated layout exceeds the fixed input frame.
    ///
    /// ```
    /// use thrum::__derive::InputCursor;
    /// fn take(cursor: &mut InputCursor<'_>) -> u32 { cursor.take_sent() }
    /// ```
    pub fn take_sent<T: Data + Default>(&mut self) -> T {
        let size = T::MAX_ENCODED_BYTES;
        let bytes = &self.frame.action[self.action..][..size];
        self.action += size;
        let mut reader = StateReader::new(bytes, ACTION_BYTES).expect("checked action layout");
        T::read(&mut crate::__derive::DataReader::new(&mut reader)).unwrap_or_default()
    }
}

#[derive(Clone, Copy, Default)]
#[expect(
    clippy::large_enum_variant,
    reason = "a frame stays inline in retained input so no tick needs a boxed payload"
)]
pub(crate) enum OfferedFrame {
    Sample(Frame),
    Repeat,
    #[default]
    Neutral,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) enum RecordedFrame {
    Sample { axes: u64, action: Vec<u8> },
    Repeat,
    Neutral,
}

impl RecordedFrame {
    pub(crate) fn into_frame(self) -> Result<OfferedFrame> {
        Ok(match self {
            Self::Repeat => OfferedFrame::Repeat,
            Self::Neutral => OfferedFrame::Neutral,
            Self::Sample { axes, action } => {
                if action.len() > ACTION_BYTES {
                    return Err(Error::invalid(
                        "recorded input frame",
                        "action exceeds the frame budget",
                    ));
                }
                let mut frame = Frame {
                    axes,
                    ..Frame::default()
                };
                frame.action[..action.len()].copy_from_slice(&action);
                OfferedFrame::Sample(frame)
            }
        })
    }
}

impl OfferedFrame {
    pub(crate) fn record(self) -> RecordedFrame {
        match self {
            Self::Neutral => RecordedFrame::Neutral,
            Self::Repeat => RecordedFrame::Repeat,
            Self::Sample(frame) => {
                let end = frame
                    .action
                    .iter()
                    .rposition(|&byte| byte != 0)
                    .map_or(0, |i| i + 1);
                RecordedFrame::Sample {
                    axes: frame.axes,
                    action: frame.action[..end].to_vec(),
                }
            }
        }
    }

    pub(crate) const fn fresh(&self) -> bool {
        matches!(self, Self::Sample(frame) if frame.axes & 1 != 0)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Map {
    id: TypeId,
    pub(crate) name: &'static str,
    bits: usize,
    bytes: usize,
    slots: &'static [(&'static str, u128, usize, usize)],
    #[cfg(feature = "multiplayer")]
    schema: u128,
    allocate: fn() -> Box<dyn MapValues>,
    capture: (Option<InputContext>, bool),
    touch: (
        Option<InputContext>,
        &'static [crate::frame::touch::TouchBinding],
    ),
    actions: crate::frame::actions::ActionMap,
}

impl Map {
    /// The type of the action map.
    pub(crate) fn kind(&self) -> TypeId {
        self.id
    }

    /// The one input context the map works in, if it has one.
    pub(crate) fn context(&self) -> Option<InputContext> {
        self.capture.0
    }

    pub(crate) fn of<A: Actions>() -> Self {
        Self {
            id: TypeId::of::<A>(),
            name: type_name::<A>(),
            #[cfg(feature = "multiplayer")]
            schema: A::WIRE_SCHEMA,
            bits: A::AXIS_BITS,
            bytes: A::ACTION_BYTES,
            slots: A::SLOTS,
            allocate: || Box::new(Values::<A>::default()),
            capture: (A::CONTEXT, A::MOUSE_LOOK),
            touch: (A::CONTEXT, A::TOUCH_CONTROLS),
            actions: crate::frame::actions::ActionMap::of::<A>(),
        }
    }
}

/// The same type-erased maps hold sampled and admitted input. Values stay in typed arrays.
#[derive(Default)]
pub(crate) struct Maps {
    maps: Vec<(Map, Box<dyn MapValues>)>,
    players: [Option<Player>; SEAT_COUNT],
}

impl Clone for Maps {
    fn clone(&self) -> Self {
        let mut result = Self::default();
        result.clone_from(self);
        result
    }

    fn clone_from(&mut self, source: &Self) {
        if self.maps.len() != source.maps.len() {
            self.maps = source
                .maps
                .iter()
                .map(|(map, _)| (*map, (map.allocate)()))
                .collect();
        }
        for ((_, target), (_, origin)) in self.maps.iter_mut().zip(&source.maps) {
            target.copy_from(origin.as_ref());
        }
        self.players = source.players;
    }
}

impl PartialEq for Maps {
    fn eq(&self, other: &Self) -> bool {
        self.players == other.players
            && self.maps.len() == other.maps.len()
            && self
                .maps
                .iter()
                .zip(&other.maps)
                .all(|((_, this), (_, other))| this.equals(other.as_ref()))
    }
}

impl Maps {
    /// Whether the game itself puts an action on this source, such as `Key::F2`.
    #[cfg(all(feature = "dev", feature = "play"))]
    pub(crate) fn binds(&self, source: &str) -> bool {
        self.maps.iter().any(|(_, values)| {
            let actions = values.actions();
            let mut actions = actions.as_array().into_iter().flatten();
            actions.any(|action| {
                let bindings = action["bindings"].as_array();
                bindings.is_some_and(|bindings| bindings.iter().any(|known| known == source))
            })
        })
    }

    #[cfg(all(
        feature = "dev",
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn trace_bindings(
        &self,
        screen: &ScreenInput,
        matches: impl Fn(&str) -> bool,
    ) -> Vec<serde_json::Value> {
        let mut rows = Vec::new();
        for (map, values) in &self.maps {
            values.bindings(screen, &mut |field, source| {
                if matches(source) {
                    rows.push(
                        serde_json::json!({"map":map.name,"field":field,"source":source,
                        "active":screen.context.0,"required":map.capture.0.map(|ctx|ctx.0),
                        "enabled": screen.binding_epoch(map.capture.0).is_some()}),
                    );
                }
            });
        }
        rows
    }
    #[cfg(feature = "dev")]
    pub(crate) fn trace_fields(&self) -> serde_json::Value {
        let mut rows = serde_json::Map::new();
        for (map, values) in &self.maps {
            for (seat, player) in self.players.iter().enumerate() {
                if player.is_some() {
                    rows.insert(format!("{seat}/{}", map.name), values.fields(seat));
                }
            }
        }
        rows.into()
    }
    #[cfg(feature = "multiplayer")]
    pub(crate) fn controller(&self, player: Player) -> Self {
        let seat = player.seat();
        let mut result = self.clone();
        for other in 0..SEAT_COUNT {
            if other != seat {
                result.reset_seat(other, None);
            }
        }
        result
    }

    #[cfg(feature = "multiplayer")]
    pub(crate) fn controller_matches(&self, other: &Self, seat: usize) -> bool {
        self.players[seat] == other.players[seat]
            && self.maps.len() == other.maps.len()
            && self
                .maps
                .iter()
                .zip(&other.maps)
                .all(|((_, this), (_, that))| this.seat_matches(that.as_ref(), seat))
    }

    #[cfg(feature = "multiplayer")]
    pub(crate) fn wire_layout(
        &self,
    ) -> impl ExactSizeIterator<Item = (&'static str, u128, usize, usize)> + '_ {
        self.maps
            .iter()
            .map(|(map, _)| (map.name, map.schema, map.bits, map.bytes))
    }

    /// The action maps that rules read.
    pub(crate) fn read_by_rules(&self) -> impl Iterator<Item = &Map> {
        self.maps.iter().map(|(map, _)| map)
    }

    pub(crate) fn capture_bindings(&self) -> impl Iterator<Item = (Option<InputContext>, bool)> {
        self.maps.iter().map(|(map, _)| map.capture)
    }

    pub(crate) fn touch_bindings(
        &self,
    ) -> impl Iterator<
        Item = (
            Option<InputContext>,
            &'static [crate::frame::touch::TouchBinding],
        ),
    > {
        self.maps.iter().map(|(map, _)| map.touch)
    }

    pub(crate) fn actions(&self) -> impl Iterator<Item = crate::frame::actions::ActionMap> {
        self.maps.iter().map(|(map, _)| map.actions)
    }

    /// The heading or aim this player holds in a map.
    pub(crate) fn look(&self, player: Player, map: &str, field: &str) -> Option<crate::Aim> {
        if self.players[player.seat()] != Some(player) {
            return None;
        }
        let (_, values) = self.maps.iter().find(|(known, _)| known.name == map)?;
        values.look(player.seat(), field)
    }

    /// Sample this player's devices from the screen, then add a test's own controls for the
    /// player, which are one more device bound to every action.
    pub(crate) fn poll_devices(&mut self, player: Player, input: &ScreenInput, controls: &Self) {
        let seat = player.seat();
        if self.players[seat] != Some(player) {
            self.reset_seat(seat, Some(player));
        }
        let held = controls.players[seat] == Some(player);
        for ((_, map), (_, controls)) in self.maps.iter_mut().zip(&controls.maps) {
            map.poll_devices(seat, input, held.then_some(controls.as_ref()));
        }
    }

    pub(crate) fn layout(maps: impl Iterator<Item = Map>) -> Result<Self> {
        let mut unique = Vec::<Map>::new();
        for map in maps {
            if !unique.iter().any(|known| known.id == map.id) {
                unique.push(map);
            }
        }
        unique.sort_unstable_by_key(|map| map.name);
        let bits = unique
            .iter()
            .map(|map| map.bits)
            .fold(1_usize, usize::saturating_add);
        let action = unique
            .iter()
            .map(|map| map.bytes)
            .fold(0_usize, usize::saturating_add);
        if bits > AXIS_BITS || action > ACTION_BYTES {
            let names = unique
                .iter()
                .map(|map| map.name)
                .collect::<Vec<_>>()
                .join(", ");
            return Err(Error::refused(
                "T0233",
                format!("action maps {names}"),
                format!(
                    "the sampled input needs {bits} axis bits and {action} action bytes; the input frame holds {AXIS_BITS} axis bits and {ACTION_BYTES} action bytes"
                ),
                "Reduce the shared action set or move screen-only fields to LocalActions.",
            ));
        }
        Ok(Self {
            maps: unique
                .into_iter()
                .map(|map| (map, (map.allocate)()))
                .collect(),
            players: [None; SEAT_COUNT],
        })
    }

    pub(crate) fn synchronize(&mut self, roster: &Roster) {
        if self.maps.is_empty() {
            return;
        }
        let mut players = [None; SEAT_COUNT];
        for player in Players(roster).iter() {
            players[player.seat()] = Some(player);
        }
        for (seat, value) in players.into_iter().enumerate() {
            if value != self.players[seat] {
                self.reset_seat(seat, value);
            }
        }
    }

    pub(crate) fn reset_seat(&mut self, seat: usize, player: Option<Player>) {
        for (_, values) in &mut self.maps {
            values.clear(seat);
        }
        self.players[seat] = player;
    }

    pub(crate) fn read<A: Actions>(&self, seat: usize) -> Option<&A> {
        let values = self
            .maps
            .iter()
            .find_map(|(_, values)| values.any().downcast_ref::<Values<A>>())?;
        Some(&values.admitted[seat])
    }

    pub(crate) fn sample<A: Actions>(&mut self, player: Player) -> Option<&mut A> {
        let seat = player.seat();
        if Some(player) != self.players[seat] {
            self.reset_seat(seat, Some(player));
        }
        let values = self
            .maps
            .iter_mut()
            .find_map(|(_, values)| values.any_mut().downcast_mut::<Values<A>>())?;
        values.uses(seat);
        Some(&mut values.admitted[seat])
    }

    #[cfg(feature = "dev")]
    pub(crate) fn dev_control(
        &mut self,
        player: Player,
        action: &crate::dev::SeatAction,
        edit: &crate::dev::ActionEdit,
        sampled: Option<&ScreenInput>,
    ) -> Result<(&'static str, Option<InputContext>, crate::dev::ActionEdit)> {
        let seat = player.seat();
        if self.players[seat] != Some(player) {
            self.reset_seat(seat, Some(player));
        }
        let names: Vec<_> = self.maps.iter().map(|(map, _)| map.name).collect();
        let mut maps = self
            .maps
            .iter_mut()
            .filter(|(map, _)| crate::dev::names_match(map.name, &action.map));
        let (map, values) = maps
            .next()
            .ok_or_else(|| crate::error::unknown_name("action map", &action.map, names))?;
        if maps.next().is_some() {
            return Err(Error::invalid(&action.map, "action map name is ambiguous"));
        }
        let edit = values.dev_control(seat, &action.field, edit, sampled)?;
        Ok((map.name, map.capture.0, edit))
    }

    /// Every action map with its bound fields, for the catalogue of a running game.
    #[cfg(feature = "dev")]
    pub(crate) fn dev_actions(&self) -> serde_json::Value {
        self.maps
            .iter()
            .map(|(map, values)| serde_json::json!({"map": map.name, "fields": values.actions()}))
            .collect()
    }
    pub(crate) fn capture(&self, player: Player) -> Frame {
        let seat = player.seat();
        let mut frame = Frame::default();
        let mut cursor = Cursor::at(&mut frame, 0, 0);
        cursor.put_bits(1, 1);
        let has_sample = self.players[seat] == Some(player);
        for (_, map) in &self.maps {
            map.pack(seat, has_sample, &mut cursor);
        }
        frame
    }

    pub(crate) fn finish_sample(&mut self) {
        for (_, values) in &mut self.maps {
            values.finish_sample();
        }
    }

    pub(crate) fn resume_samples(&mut self, authority: &Self) {
        self.players = authority.players;
        for ((_, samples), (_, committed)) in self.maps.iter_mut().zip(&authority.maps) {
            samples.resume_samples(committed.as_ref());
        }
    }

    pub(crate) fn admit(&mut self, player: Player, offered: &OfferedFrame, is_bot: bool) {
        let (admission, mut frame) = if is_bot {
            (Admission::Repeat, Frame::default())
        } else {
            match offered {
                OfferedFrame::Sample(frame) if offered.fresh() => (Admission::Sample, *frame),
                OfferedFrame::Sample(_) | OfferedFrame::Repeat => {
                    (Admission::Repeat, Frame::default())
                }
                OfferedFrame::Neutral => (Admission::Neutral, Frame::default()),
            }
        };
        let mut cursor = Cursor::at(&mut frame, 1, 0);
        for (_, map) in &mut self.maps {
            map.admit(player.seat(), &mut cursor, admission, is_bot);
        }
    }

    pub(crate) fn bot<A: Actions>(&mut self, player: Player, input: &A) {
        if let Some(values) = self
            .maps
            .iter_mut()
            .find_map(|(_, values)| values.any_mut().downcast_mut::<Values<A>>())
        {
            let seat = player.seat();
            values.uses(seat);
            let mut last = values.bot_entry[seat].clone();
            values.admitted[seat].admit(input, &mut last, Admission::Bot);
            values.last[seat] = last;
        }
    }

    /// Write every map as it is held for the first four seats, or for all of a `wide` world.
    pub(crate) fn write_image(&self, digest: &mut Digest<'_>, wide: bool) {
        let mut writer = crate::data::DataWriter::new(digest);
        for player in &self.players[..seats(wide)] {
            player.write(&mut writer);
        }
        for (_, values) in &self.maps {
            values.encode(digest, wide);
        }
    }

    pub(crate) fn read_image(
        layout: &Self,
        roster: &Roster,
        reader: &mut StateReader<'_>,
    ) -> std::result::Result<Self, thrum_core::profile::StateDecodeError> {
        use thrum_core::profile::StateDecodeError;
        let wide = roster.is_wide();
        let mut reader = crate::data::DataReader::new(reader);
        let mut players = [None::<Player>; SEAT_COUNT];
        for player in &mut players[..seats(wide)] {
            *player = Data::read(&mut reader).map_err(|_| StateDecodeError::Invalid)?;
        }
        for (seat, player) in players.iter().enumerate() {
            if let Some(player) = player
                && (player.seat() != seat || roster.get(*player).is_none())
            {
                return Err(StateDecodeError::Invalid);
            }
        }
        let count = layout.maps.len();
        reader.0.charge_allocation(
            count
                .checked_mul(size_of::<(Map, Box<dyn MapValues>)>())
                .ok_or(StateDecodeError::Limit)?,
        )?;
        let mut maps = Vec::with_capacity(count);
        for (map, template) in &layout.maps {
            reader.0.charge_allocation(size_of_val(template.as_ref()))?;
            let mut values = (map.allocate)();
            values
                .read_image(&mut reader, wide)
                .map_err(|_| StateDecodeError::Invalid)?;
            maps.push((*map, values));
        }
        Ok(Self { maps, players })
    }

    pub(crate) fn encode(&self, digest: &mut Digest<'_>, wide: bool) {
        for (map, values) in &self.maps {
            digest.bytes(map.name.as_bytes());
            values.encode(digest, wide);
        }
    }
}

trait MapValues: Send + Sync {
    #[cfg(all(
        feature = "dev",
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    fn bindings(&self, screen: &ScreenInput, visit: &mut dyn FnMut(&str, &str));
    #[cfg(feature = "dev")]
    fn fields(&self, seat: usize) -> serde_json::Value;
    #[cfg(feature = "dev")]
    fn actions(&self) -> serde_json::Value;
    #[cfg(feature = "dev")]
    fn dev_control(
        &mut self,
        seat: usize,
        field: &str,
        edit: &crate::dev::ActionEdit,
        sampled: Option<&ScreenInput>,
    ) -> Result<crate::dev::ActionEdit>;

    fn look(&self, seat: usize, field: &str) -> Option<crate::Aim>;
    fn poll_devices(&mut self, seat: usize, input: &ScreenInput, controls: Option<&dyn MapValues>);
    fn any(&self) -> &dyn Any;
    fn any_mut(&mut self) -> &mut dyn Any;
    fn copy_from(&mut self, source: &dyn MapValues);
    #[cfg(feature = "multiplayer")]
    fn seat_matches(&self, other: &dyn MapValues, seat: usize) -> bool;
    fn equals(&self, other: &dyn MapValues) -> bool;
    fn pack(&self, seat: usize, has_sample: bool, cursor: &mut Cursor<'_>);
    fn pack_last(&self, seat: usize, cursor: &mut Cursor<'_>);
    #[cfg(feature = "dev")]
    fn unpack(&mut self, seat: usize, cursor: &mut Cursor<'_>);
    fn admit(&mut self, seat: usize, cursor: &mut Cursor<'_>, admission: Admission, bot: bool);
    fn finish_sample(&mut self);
    fn resume_samples(&mut self, authority: &dyn MapValues);
    fn clear(&mut self, seat: usize);
    fn read_image(
        &mut self,
        reader: &mut crate::data::DataReader<'_, '_>,
        wide: bool,
    ) -> std::result::Result<(), crate::data::InvalidData>;
    fn encode(&self, digest: &mut Digest<'_>, wide: bool);
}

/// How many seats' values are written: the first four, and all of them in a wide world.
const fn seats(wide: bool) -> usize {
    if wide { SEAT_COUNT } else { FIRST_SEATS }
}

#[derive(Debug)]
struct Values<A> {
    admitted: [A; SEAT_COUNT],
    last: [A; SEAT_COUNT],
    bot_entry: [A; SEAT_COUNT],
    /// Every seat from this one on is as it was made, so that a tick copies no seats that nobody has.
    used: usize,
}

impl<A: Actions> Default for Values<A> {
    fn default() -> Self {
        Self {
            admitted: std::array::from_fn(|_| A::default()),
            last: std::array::from_fn(|_| A::default()),
            bot_entry: std::array::from_fn(|_| A::default()),
            used: FIRST_SEATS,
        }
    }
}

impl<A> Values<A> {
    /// Somebody has this seat.
    fn uses(&mut self, seat: usize) {
        self.used = self.used.max(seat + 1);
    }
}

impl<A: Actions> MapValues for Values<A> {
    #[cfg(all(
        feature = "dev",
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    fn bindings(&self, screen: &ScreenInput, visit: &mut dyn FnMut(&str, &str)) {
        let device = DeviceInput::tick::<A>(screen);
        for field in A::FIELDS {
            device.with_field::<A>(field.name, field.bindings, |effective| {
                for source in effective.bindings {
                    visit(field.name, source);
                }
            });
        }
    }
    #[cfg(feature = "dev")]
    fn fields(&self, seat: usize) -> serde_json::Value {
        self.admitted[seat].dev_read()
    }
    #[cfg(feature = "dev")]
    fn actions(&self) -> serde_json::Value {
        A::dev_kinds()
            .iter()
            .map(|&(name, kind)| {
                let edits: &[_] = match kind {
                    "button" => &["press", "hold", "release"],
                    _ => &["steer", "release"],
                };
                let bindings = A::FIELDS
                    .iter()
                    .find(|field| field.name == name)
                    .map_or(&[][..], |field| field.bindings);
                serde_json::json!({
                    "name": name, "kind": kind, "edits": edits, "bindings": bindings,
                })
            })
            .collect()
    }
    #[cfg(feature = "dev")]
    fn dev_control(
        &mut self,
        seat: usize,
        field: &str,
        edit: &crate::dev::ActionEdit,
        sampled: Option<&ScreenInput>,
    ) -> Result<crate::dev::ActionEdit> {
        let kinds = A::dev_kinds();
        let Some(&(_, kind)) = kinds.iter().find(|(name, _)| *name == field) else {
            let known = kinds.iter().map(|&(name, _)| name);
            return Err(crate::error::unknown_name("bound action", field, known));
        };
        let steers = matches!(edit, crate::dev::ActionEdit::Steer { .. });
        let presses = matches!(
            edit,
            crate::dev::ActionEdit::Press | crate::dev::ActionEdit::Hold { .. }
        );
        if kind == "button" && steers || kind != "button" && presses {
            let use_instead = if steers {
                "press, hold or release"
            } else {
                "steer or release"
            };
            return Err(Error::invalid(
                field,
                format!("this action's kind is {kind}. Use an edit of kind {use_instead}"),
            ));
        }
        let device = sampled.map(DeviceInput::tick::<A>);
        self.uses(seat);
        self.admitted[seat].dev_control(field, edit, device.as_ref())
    }

    fn look(&self, seat: usize, field: &str) -> Option<crate::Aim> {
        self.admitted[seat].look(field)
    }

    fn poll_devices(&mut self, seat: usize, input: &ScreenInput, controls: Option<&dyn MapValues>) {
        self.uses(seat);
        self.admitted[seat].sample(&DeviceInput::tick::<A>(input));
        if let Some(controls) = controls.and_then(|controls| controls.any().downcast_ref::<Self>())
        {
            self.admitted[seat].combine_controls(&controls.admitted[seat]);
        }
    }

    fn any(&self) -> &dyn Any {
        self
    }
    fn any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn copy_from(&mut self, source: &dyn MapValues) {
        let source = source.any().downcast_ref::<Self>();
        let source = source.expect("same action map");
        let used = self.used.max(source.used);
        self.admitted[..used].clone_from_slice(&source.admitted[..used]);
        self.last[..used].clone_from_slice(&source.last[..used]);
        self.bot_entry[..used].clone_from_slice(&source.bot_entry[..used]);
        self.used = source.used;
    }
    fn equals(&self, other: &dyn MapValues) -> bool {
        other.any().downcast_ref::<Self>().is_some_and(|other| {
            self.admitted == other.admitted
                && self.last == other.last
                && self.bot_entry == other.bot_entry
        })
    }
    #[cfg(feature = "multiplayer")]
    fn seat_matches(&self, other: &dyn MapValues, seat: usize) -> bool {
        other.any().downcast_ref::<Self>().is_some_and(|other| {
            self.admitted[seat].same_encoding(&other.admitted[seat])
                && self.last[seat].same_encoding(&other.last[seat])
                && self.bot_entry[seat].same_encoding(&other.bot_entry[seat])
        })
    }
    fn pack(&self, seat: usize, has_sample: bool, cursor: &mut Cursor<'_>) {
        if has_sample {
            self.admitted[seat].pack(cursor);
        } else {
            A::default().pack(cursor);
        }
    }
    fn pack_last(&self, seat: usize, cursor: &mut Cursor<'_>) {
        self.last[seat].pack(cursor);
    }
    #[cfg(feature = "dev")]
    fn unpack(&mut self, seat: usize, cursor: &mut Cursor<'_>) {
        self.uses(seat);
        self.admitted[seat] = A::default();
        self.admitted[seat].unpack(cursor);
    }
    fn admit(&mut self, seat: usize, cursor: &mut Cursor<'_>, admission: Admission, bot: bool) {
        let mut sample = A::default();
        if matches!(admission, Admission::Sample) {
            sample.unpack(cursor);
        }
        self.uses(seat);
        if bot {
            self.bot_entry[seat].clone_from(&self.last[seat]);
        }
        self.admitted[seat].admit(&sample, &mut self.last[seat], admission);
    }
    fn finish_sample(&mut self) {
        for map in &mut self.admitted[..self.used] {
            map.finish_sample();
        }
    }
    fn resume_samples(&mut self, authority: &dyn MapValues) {
        let authority = authority
            .any()
            .downcast_ref::<Self>()
            .expect("same action map");
        self.used = self.used.max(authority.used);
        for (value, (admitted, last)) in self.admitted[..self.used]
            .iter_mut()
            .zip(authority.admitted.iter().zip(&authority.last))
        {
            value.resume_sample(admitted, last);
        }
    }
    fn clear(&mut self, seat: usize) {
        if seat >= self.used {
            return;
        }
        self.admitted[seat] = A::default();
        self.last[seat] = A::default();
        self.bot_entry[seat] = A::default();
    }
    fn read_image(
        &mut self,
        reader: &mut crate::data::DataReader<'_, '_>,
        wide: bool,
    ) -> std::result::Result<(), crate::data::InvalidData> {
        for held in [&mut self.admitted, &mut self.last, &mut self.bot_entry] {
            for value in &mut held[..seats(wide)] {
                *value = Data::read(reader)?;
            }
        }
        self.used = seats(wide);
        Ok(())
    }

    fn encode(&self, digest: &mut Digest<'_>, wide: bool) {
        let mut writer = crate::__derive::DataWriter::new(digest);
        for held in [&self.admitted, &self.last, &self.bot_entry] {
            for value in &held[..seats(wide)] {
                value.write(&mut writer);
            }
        }
    }
}

impl fmt::Debug for Maps {
    fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt.debug_struct("Maps")
            .field("count", &self.maps.len())
            .field("players", &self.players)
            .finish()
    }
}
