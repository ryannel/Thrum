use super::{MATCH_EPOCH, RosterEvents, SLOTS, Settings, frame};
use crate::{
    envelope::{self, Header, Kind},
    input_batch::{ActionView, ActionWire, MAX_ACTION_BYTES, MAX_ACTIONS, dequantize, quantize},
};
use thrum_core::sim::InputFrame;
use thrum_transport::{Lane, Link, LinkError, RELIABLE_LIMIT};

pub(super) const SET_PREFIX: usize = 10;
pub(super) const INPUT_PREFIX: usize = 16;
/// What a set says at least: its flags, whose frames came and that none of them holds anything new.
pub(super) const MIN_SET: usize = 3;
pub(super) const MAX_SET: usize =
    1 + 6 * 3 + 8 + SLOTS * (1 + 3 * 2 + 10 + 1 + MAX_ACTIONS * (5 + 2 + MAX_ACTION_BYTES));
/// The sequence that stands for an admitted frame where nobody has asked which.
pub(super) const ADMITTED: u64 = u64::MAX;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Connection {
    pub(super) id: [u8; 16],
    pub(super) epoch: u64,
}

impl Connection {
    pub(super) fn header(self, kind: Kind, tick: u64, sequence: u64) -> Header {
        Header {
            kind,
            match_id: self.id,
            connection_epoch: self.epoch,
            message_sequence: sequence,
            server_tick: tick,
            acknowledged_sequence: 0,
        }
    }
    pub(super) fn matches(self, header: Header) -> bool {
        header.match_id == self.id && header.connection_epoch == self.epoch
    }
}

pub(super) fn send(
    link: &Link,
    lane: Lane,
    header: Header,
    payload: &[u8],
    now: u64,
    scratch: &mut [u8],
) -> Result<(), LinkError> {
    let len =
        envelope::encode(header, payload, scratch).expect("bounded and valid session envelope");
    link.send(lane, &scratch[..len], now)
}

pub(super) struct Read<'a>(&'a [u8]);

impl<'a> Read<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }
    pub(super) fn fixed<const N: usize>(&mut self) -> Option<[u8; N]> {
        Some(*self.take(N)?.first_chunk()?)
    }
    pub(super) fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (data, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(data)
    }
    pub(super) fn rest(self) -> &'a [u8] {
        self.0
    }
    pub(super) fn done(self) -> Option<()> {
        self.0.is_empty().then_some(())
    }
    pub(super) fn byte(&mut self) -> Option<u8> {
        Some(self.fixed::<1>()?[0])
    }
    pub(super) fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.fixed()?))
    }
    pub(super) fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.fixed()?))
    }
    fn uint(&mut self) -> Option<u64> {
        let mut result = 0;
        for shift in (0..=63).step_by(7) {
            let byte = self.byte()?;
            if shift == 63 && byte > 1 {
                return None;
            }
            result |= u64::from(byte & 127) << shift;
            if byte < 128 {
                return Some(result);
            }
        }
        None
    }
}

fn uint(out: &mut Vec<u8>, mut value: u64) {
    let mut bytes = value.to_le_bytes();
    while value >= 128 {
        out.push(bytes[0] | 128);
        value >>= 7;
        bytes = value.to_le_bytes();
    }
    out.push(bytes[0]);
}

pub(super) fn write_settings(out: &mut Vec<u8>, settings: Settings) {
    out.extend(settings.tick_us.to_le_bytes());
    out.extend(settings.digest_interval.to_le_bytes());
    out.extend(settings.staging.to_le_bytes());
    out.extend(settings.backlog.to_le_bytes());
    out.extend(settings.behind.to_le_bytes());
    out.extend([settings.catch_up, settings.repeats]);
    out.extend(settings.playout_catch_up.to_le_bytes());
    out.extend(settings.playout_slow_down.to_le_bytes());
    out.extend(settings.image_limit.to_le_bytes());
    out.extend(settings.response_ms.to_le_bytes());
    out.extend(settings.join_ms.to_le_bytes());
    for bound in [
        settings.catch_up_deadline,
        settings.held_expiry,
        settings.absence,
        settings.grace,
        settings.command_cap,
        settings.digest_history,
        settings.steady,
    ] {
        out.extend(bound.to_le_bytes());
    }
    out.extend([settings.repairs, settings.link_cap]);
}

pub(super) fn read_settings(input: &mut Read<'_>) -> Option<Settings> {
    let settings = Settings {
        tick_us: u32::from_le_bytes(input.fixed()?),
        digest_interval: input.u16()?,
        staging: input.u16()?,
        backlog: input.u16()?,
        behind: input.u16()?,
        catch_up: input.byte()?,
        repeats: input.byte()?,
        playout_catch_up: input.u16()?,
        playout_slow_down: input.u16()?,
        image_limit: u32::from_le_bytes(input.fixed()?),
        response_ms: u32::from_le_bytes(input.fixed()?),
        join_ms: u32::from_le_bytes(input.fixed()?),
        catch_up_deadline: input.u16()?,
        held_expiry: input.u16()?,
        absence: input.u16()?,
        grace: input.u16()?,
        command_cap: input.u16()?,
        digest_history: input.u16()?,
        steady: input.u16()?,
        repairs: input.byte()?,
        link_cap: input.byte()?,
    };
    settings.valid().then_some(settings)
}

pub(super) fn write_axes(out: &mut Vec<u8>, axes: [f32; 3]) {
    for axis in axes {
        out.extend(
            quantize(axis)
                .expect("canonical session axis")
                .to_le_bytes(),
        );
    }
}

pub(super) fn read_axes(input: &mut Read<'_>) -> Option<[f32; 3]> {
    let mut axes = [0.0; 3];
    for axis in &mut axes {
        *axis = dequantize(i16::from_le_bytes(input.fixed()?)).ok()?;
    }
    Some(axes)
}

pub(super) fn action<A>(out: &mut Vec<u8>, value: &A, wire: &impl ActionWire<A>) -> Option<()> {
    let mut bytes = [0; MAX_ACTION_BYTES];
    let (schema, size) = wire.encode(value, &mut bytes).ok()?;
    if size > bytes.len() {
        return None;
    }
    uint(out, u64::from(schema));
    uint(out, size as u64);
    out.extend(&bytes[..size]);
    Some(())
}

pub(super) fn read_action<A>(input: &mut Read<'_>, wire: &impl ActionWire<A>) -> Option<A> {
    let schema_id = u32::try_from(input.uint()?).ok()?;
    let size = usize::try_from(input.uint()?).ok()?;
    if size > MAX_ACTION_BYTES {
        return None;
    }
    wire.decode(ActionView {
        schema_id,
        payload: input.take(size)?,
    })
    .ok()
}

#[derive(Clone, Copy, Default)]
pub(super) struct SlotResult {
    pub(super) frame: u64,
    pub(super) last_command: u64,
    pub(super) commands: u8,
}

pub(super) struct Set<A> {
    pub(super) frames: [InputFrame<A>; SLOTS],
    pub(super) results: [SlotResult; SLOTS],
    pub(super) events: RosterEvents,
    pub(super) changed_axes: u16,
    pub(super) digest: Option<u64>,
}

// What a set's first byte says.
const DIGEST: u8 = 1;
const ROSTER: u8 = 2;
// What the byte before a slot's part says, above its count of actions.
const AXES: u8 = 16;
const COMMANDS: u8 = 32;

/// Write what one tick's set says that the set before it did not. A slot whose player held still is left out, so a
/// match costs by what its players do and not by how many seats it has.
pub(super) fn write_set<A>(
    output: &mut Vec<u8>,
    set: &Set<A>,
    prior: [[f32; 3]; SLOTS],
    wire: &impl ActionWire<A>,
) -> Option<()> {
    output.clear();
    let events = set.events;
    let roster = events != RosterEvents::default();
    let holds = |held: bool, flag: u8| if held { flag } else { 0 };
    output.push(holds(set.digest.is_some(), DIGEST) | holds(roster, ROSTER));
    let mut flags = [0; SLOTS];
    let (mut came, mut said) = (0_u16, 0_u16);
    let slots = set.frames.iter().zip(set.results).zip(prior).enumerate();
    for (slot, ((frame, result), old)) in slots {
        let changed = frame.axes.map(f32::to_bits) != old.map(f32::to_bits);
        flags[slot] = u8::try_from(frame.actions.len()).ok()?
            | holds(changed, AXES)
            | holds(result.commands != 0, COMMANDS);
        came |= u16::from(result.frame != 0) << slot;
        said |= u16::from(flags[slot] != 0) << slot;
    }
    uint(output, u64::from(came));
    uint(output, u64::from(said));
    if roster {
        for mask in [events.joined, events.away, events.back, events.left] {
            uint(output, u64::from(mask));
        }
    }
    if let Some(digest) = set.digest {
        output.extend(digest.to_le_bytes());
    }
    for (slot, (frame, result)) in set.frames.iter().zip(set.results).enumerate() {
        if flags[slot] == 0 {
            continue;
        }
        output.push(flags[slot]);
        if flags[slot] & AXES != 0 {
            write_axes(output, frame.axes);
        }
        if result.commands != 0 {
            uint(output, result.last_command);
            output.push(result.commands);
        }
        for value in &frame.actions {
            action(output, value, wire)?;
        }
    }
    Some(())
}

pub(super) fn read_set<A>(
    bytes: &[u8],
    tick: u64,
    prior: [[f32; 3]; SLOTS],
    wire: &impl ActionWire<A>,
) -> Option<Set<A>> {
    let mut input = Read::new(bytes);
    let mask = |input: &mut Read<'_>| u16::try_from(input.uint()?).ok();
    let holds = input.byte()?;
    if holds & !(DIGEST | ROSTER) != 0 {
        return None;
    }
    let came = mask(&mut input)?;
    let said = mask(&mut input)?;
    let mut events = RosterEvents::default();
    if holds & ROSTER != 0 {
        for part in [
            &mut events.joined,
            &mut events.away,
            &mut events.back,
            &mut events.left,
        ] {
            *part = mask(&mut input)?;
        }
    }
    let digest = if holds & DIGEST == 0 {
        None
    } else {
        Some(input.u64()?)
    };
    let mut set = Set {
        frames: std::array::from_fn(|slot| frame(slot, MATCH_EPOCH, tick, tick, prior[slot])),
        results: [SlotResult::default(); SLOTS],
        events,
        changed_axes: 0,
        digest,
    };
    for (slot, (frame, result)) in set.frames.iter_mut().zip(&mut set.results).enumerate() {
        if came & (1 << slot) != 0 {
            result.frame = ADMITTED;
        }
        if said & (1 << slot) == 0 {
            continue;
        }
        let flags = input.byte()?;
        let count = flags & 15;
        if flags == 0 || flags >= 64 || usize::from(count) > MAX_ACTIONS {
            return None;
        }
        if flags & AXES != 0 {
            set.changed_axes |= 1 << slot;
            frame.axes = read_axes(&mut input)?;
        }
        if flags & COMMANDS != 0 {
            result.last_command = input.uint()?;
            result.commands = input.byte()?;
            if result.commands == 0
                || result.commands > count
                || result.last_command < u64::from(result.commands)
            {
                return None;
            }
        }
        for _ in 0..count {
            frame.actions.push(read_action(&mut input, wire)?);
        }
    }
    input.done()?;
    Some(set)
}

pub(super) fn scratch() -> Box<[u8]> {
    vec![0; RELIABLE_LIMIT].into_boxed_slice()
}

#[cfg(test)]
mod tests;

pub(super) fn read_hello(bytes: &[u8]) -> Option<(u16, [u8; 32], Option<super::PlayerToken>)> {
    let mut input = Read::new(bytes);
    let protocol = input.u16()?;
    let identity = input.fixed()?;
    // Other protocol versions need only the negotiation prefix to be refused.
    if protocol != super::PROTOCOL {
        return Some((protocol, identity, None));
    }
    let token = input.fixed()?;
    input.done()?;
    Some((
        protocol,
        identity,
        (token != [0; 16]).then_some(super::PlayerToken(token)),
    ))
}

pub(super) fn write_divergence(
    out: &mut Vec<u8>,
    actual: Option<u64>,
    parts: &[super::DigestPart],
) {
    out.clear();
    out.push(u8::from(actual.is_some()));
    if let Some(digest) = actual {
        out.extend(digest.to_le_bytes());
    }
    for (id, digest) in parts {
        out.extend(id.to_le_bytes());
        out.extend(digest.to_le_bytes());
    }
}

pub(super) fn read_divergence(bytes: &[u8]) -> Option<(Option<u64>, Vec<super::DigestPart>)> {
    let mut data = Read::new(bytes);
    let actual = match data.byte()? {
        0 => return data.done().map(|()| (None, Vec::new())),
        1 => Some(data.u64()?),
        _ => return None,
    };
    let bytes = data.rest();
    if !bytes.len().is_multiple_of(24) || bytes.len() / 24 > super::MAX_DIGEST_PARTS {
        return None;
    }
    let mut parts = Vec::with_capacity(bytes.len() / 24);
    let mut data = Read::new(bytes);
    for _ in 0..bytes.len() / 24 {
        parts.push((u128::from_le_bytes(data.fixed()?), data.u64()?));
    }
    if !parts.windows(2).all(|pair| pair[0].0 < pair[1].0) {
        return None;
    }
    Some((actual, parts))
}

pub(super) fn digest_parts<W: super::World>(world: &W, parts: &mut Vec<super::DigestPart>) -> u64 {
    parts.clear();
    let digest = world.digest_with_parts(&mut |part| {
        if parts.len() < super::MAX_DIGEST_PARTS {
            parts.push(part);
        }
    });
    parts.sort_unstable_by_key(|part| part.0);
    parts.dedup_by_key(|part| part.0);
    digest
}
