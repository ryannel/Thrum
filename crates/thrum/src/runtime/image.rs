use thrum_core::profile::{Digest, StateDecode, StateDecodeError, StateEncode, StateReader};

use super::{ResourceSlot, Resources};

impl Resources {
    /// The receiving program registers the same ordered providers when it
    /// starts. Names need not be cloned or resolved from untrusted input.
    pub(crate) fn write_image(&self, digest: &mut Digest<'_>) {
        (self.active().count() as u64).encode(digest);
        for slot in self.active() {
            slot.value.schema().encode(digest);
            slot.local.encode(digest);
            slot.value.encode_value(digest);
        }
    }

    pub(crate) fn read_image(
        layout: &Self,
        reader: &mut StateReader<'_>,
        content: &crate::content::Catalog,
        library_set: usize,
    ) -> Result<Self, StateDecodeError> {
        let count = layout.active().count();
        if u64::decode(reader)? != count as u64 {
            return Err(StateDecodeError::Invalid);
        }
        reader.charge_allocation(
            count
                .checked_mul(size_of::<ResourceSlot>())
                .ok_or(StateDecodeError::Limit)?,
        )?;
        let mut active = Vec::with_capacity(count);
        for slot in layout.active() {
            if u128::decode(reader)? != slot.value.schema() || bool::decode(reader)? != slot.local {
                return Err(StateDecodeError::Invalid);
            }
            let owner = Some(format!("resource {}", slot.value.name()));
            active.push(ResourceSlot {
                value: slot
                    .value
                    .read_image_value(reader, content, library_set, owner)?,
                local: slot.local,
                active: true,
            });
        }
        Ok(Self(active))
    }
}

pub(crate) fn read_data<T: crate::Data>(
    reader: &mut StateReader<'_>,
) -> Result<T, StateDecodeError> {
    T::read(&mut crate::data::DataReader::new(reader)).map_err(|_| StateDecodeError::Invalid)
}

pub(crate) fn read_index(reader: &mut StateReader<'_>) -> Result<usize, StateDecodeError> {
    usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)
}

pub(crate) fn read_count<T>(
    reader: &mut StateReader<'_>,
    limit: usize,
) -> Result<usize, StateDecodeError> {
    let count = read_index(reader)?;
    if count > limit {
        return Err(StateDecodeError::Limit);
    }
    reader.charge_allocation(
        count
            .checked_mul(size_of::<T>())
            .ok_or(StateDecodeError::Limit)?,
    )?;
    Ok(count)
}

pub(crate) fn text<'a>(reader: &mut StateReader<'a>) -> Result<&'a str, StateDecodeError> {
    let count = read_index(reader)?;
    std::str::from_utf8(reader.read_slice(count)?).map_err(|_| StateDecodeError::Invalid)
}

pub(crate) type ReadValue = fn(
    &mut StateReader<'_>,
    &crate::content::Catalog,
    usize,
    Option<String>,
) -> Result<super::ValueRef, StateDecodeError>;

pub(crate) fn read_value<T: crate::Data>(
    reader: &mut StateReader<'_>,
    content: &crate::content::Catalog,
    library_set: usize,
    owner: Option<String>,
) -> Result<super::ValueRef, StateDecodeError> {
    reader.charge_allocation(size_of::<T>())?;
    let value = T::read(&mut crate::data::DataReader::checking_for(
        reader,
        content,
        library_set,
        owner,
    ))
    .map_err(|_| StateDecodeError::Invalid)?;
    Ok(std::sync::Arc::new(value))
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ValueKind {
    Command,
    Offer,
}

pub(crate) type ValueReaders =
    std::collections::BTreeMap<(ValueKind, u128), (std::any::TypeId, &'static str, ReadValue)>;

pub(crate) fn registered(
    program: &crate::scene::Program,
    kind: ValueKind,
    schema: u128,
    reader: &mut StateReader<'_>,
) -> Result<super::ValueRef, StateDecodeError> {
    let (_, name, read) = program
        .image_readers
        .get(&(kind, schema))
        .ok_or(StateDecodeError::Invalid)?;
    read(
        reader,
        &program.content,
        program.library_set,
        Some((*name).to_owned()),
    )
}

impl super::State {
    pub(crate) fn write_image(&self, sink: &mut Digest<'_>) {
        use crate::{Data, data::DataWriter};
        // 1: a world that never had weather; 2: its air follows.
        (1 + u16::from(self.air.is_some())).encode(sink);
        if let Some(air) = &self.air {
            air.write(&mut DataWriter::new(sink));
        }
        (self.scene as u64).encode(sink);
        if let Some(value) = &self.scene_value {
            value.0.encode_value(sink);
        }
        self.scene_entered.encode(sink);
        self.scene_entry.encode(sink);
        self.phase
            .map(|index| index as u64)
            .write(&mut DataWriter::new(sink));
        self.phase_clock.write(&mut DataWriter::new(sink));
        self.next_entity.encode(sink);
        self.seed.encode(sink);
        // 0: no counts; 1: counts of the first four seats; 2: counts of every seat.
        let counted = self
            .entry_counts
            .map_or(0_u8, |counts| 1 + u8::from(counts.is_wide()));
        counted.encode(sink);
        if let Some(counts) = self.entry_counts {
            counts.write_image(&mut DataWriter::new(sink), self.space3d);
        }
        (self.random_runs.len() as u64).encode(sink);
        for &(_, count) in &self.random_runs {
            count.encode(sink);
        }
        self.resources.write_image(sink);
        self.tree.encode(sink);
        self.level.encode(&mut DataWriter::new(sink));
        if self.space3d {
            self.level3d.recipe.write_image(&mut DataWriter::new(sink));
        }
        self.roster.write(&mut DataWriter::new(sink));
        self.input.write_image(sink, self.roster.is_wide());
        write_list(sink, &self.entry_characters);
        self.write_pending(sink);
    }

    fn write_pending(&self, sink: &mut Digest<'_>) {
        use crate::{Data, data::DataWriter};
        // 0: no pause record; 1: a record with no modal hold, as before holds;
        // 2: a record whose modal holds follow it. 3 and 4 are 1 and 2 with the ticks still to
        // stand for a blow after them.
        let still = self
            .pause
            .as_ref()
            .is_some_and(|pause| pause.still > 0 || pause.stood);
        let holds = self
            .pause
            .as_ref()
            .is_some_and(|pause| !pause.holds.is_empty());
        let tag: u8 = match (&self.pause, holds) {
            (None, _) => 0,
            (Some(_), false) => 1,
            (Some(_), true) => 2,
        };
        (tag + if still { 2 } else { 0 }).encode(sink);
        if let Some(pause) = &self.pause {
            pause.game_tick.encode(sink);
            pause.by.write(&mut DataWriter::new(sink));
            write_list(sink, &pause.waiting_joins);
            if holds {
                write_list(sink, &pause.holds);
            }
            if still {
                pause.still.encode(sink);
                pause.stood.encode(sink);
            }
        }
        self.held.is_some().encode(sink);
        if let Some(held) = &self.held {
            held.encode(sink);
        }
        (self.commands.len() as u64).encode(sink);
        for command in &self.commands {
            command.encode(sink);
        }
        self.offers.encode_entries(sink);
        self.restoring.is_some().encode(sink);
        if let Some(assembly) = &self.restoring {
            assembly.encode_payload(sink);
        }
    }

    pub(crate) fn read_image(
        reader: &mut StateReader<'_>,
        program: &crate::scene::Program,
        unseeded: &Self,
        tick: u64,
        capacity: usize,
        other_actions: Option<&crate::input::frame::carry::Part>,
    ) -> Result<Self, StateDecodeError> {
        use super::{SceneValue, Transition};
        let invalid = StateDecodeError::Invalid;
        let air = match u16::decode(reader)? {
            1 => None,
            2 => Some(read_data(reader)?),
            _ => return Err(invalid),
        };
        let scene = read_index(reader)?;
        let (layout, space_cell, away) = program
            .image_scene_layout(scene, &unseeded.resources)
            .ok_or(invalid)?;
        let (space3d, floor) = program.space3d(scene);
        let names = &program.names().0;
        let scene_label = program.scene_label(scene);
        let scene_value = Some(SceneValue((names[scene].image)(
            reader,
            &program.content,
            program.library_set,
            Some(format!("scene {scene_label}")),
        )?));
        let scene_entered = u64::decode(reader)?;
        let scene_entry = u64::decode(reader)?;
        if scene_entered > tick || scene_entry == 0 {
            return Err(invalid);
        }
        let phase = read_data::<Option<u64>>(reader)?
            .map(usize::try_from)
            .transpose()
            .map_err(|_| invalid)?;
        if phase.is_some_and(|index| index >= names[scene].phase_values.len()) {
            return Err(invalid);
        }
        let phase_clock = read_data(reader)?;
        let next_entity = u128::decode(reader)?;
        let seed = u64::decode(reader)?;
        let entry_counts = match u8::decode(reader)? {
            0 => None,
            counted @ (1 | 2) => Some(crate::game::restart::EntryCounts::read_image(
                reader,
                space3d,
                counted == 2,
            )?),
            _ => return Err(invalid),
        };
        let mut random_runs = program.rule_names.run_counters();
        if read_index(reader)? != random_runs.len() {
            return Err(invalid);
        }
        for (_, counter) in &mut random_runs {
            *counter = u64::decode(reader)?;
        }
        let resources =
            Resources::read_image(&layout, reader, &program.content, program.library_set)?;
        let tree = std::sync::Arc::new(crate::entity::family::Tree::read_image(reader, capacity)?);
        let (tiles, limit) = program.level(scene);
        let level = std::sync::Arc::new(crate::level::Recipe::read_image(
            reader,
            limit,
            &program.content,
        )?);
        let level_built = level.rebuild(tiles, &program.content)?;
        let level3d = if space3d {
            crate::level3d::Recipe::read_image(reader, limit)?
        } else {
            crate::level3d::Recipe::default()
        };
        let level3d = level3d.hold(floor)?;
        let roster = crate::player::Roster::read(&mut crate::data::DataReader::new(reader))
            .map_err(|_| invalid)?;
        let input = match other_actions {
            Some(part) => part.pass_over(&program.input, &roster, reader)?,
            None => crate::input::frame::Maps::read_image(&program.input, &roster, reader)?,
        };
        let entry_characters = read_list(reader, usize::MAX)?;
        let pause = read_pause(reader, tick)?;
        let held = if bool::decode(reader)? {
            let tag = u8::decode(reader)?;
            let index = read_index(reader)?;
            Some(match tag {
                0 => Transition::Scene(
                    index,
                    (names.get(index).ok_or(invalid)?.image)(
                        reader,
                        &program.content,
                        program.library_set,
                        Some(format!("scene {}", program.scene_label(index))),
                    )?,
                ),
                1 if index < names[scene].phase_values.len() => Transition::Phase(index),
                _ => return Err(invalid),
            })
        } else {
            None
        };
        let commands = read_commands(reader, program)?;
        let offers = crate::input::offer::Book::read_image(reader, program, scene, scene_entry)?;
        let restoring = if bool::decode(reader)? {
            Some(std::sync::Arc::new(
                crate::game::save::Assembly::read_image(reader, &program.save_decoders)?,
            ))
        } else {
            None
        };
        Ok(Self {
            restoring,
            entry_counts,
            resources,
            scene_value,
            scene,
            space_cell,
            level,
            level_built,
            space3d,
            level3d,
            scene_entered,
            scene_entry,
            phase,
            phase_clock,
            air,
            presentation: unseeded.presentation,
            cuts: Vec::new(),
            pause,
            commands,
            offers,
            held,
            next_entity,
            tree_before: None,
            tree,
            seed,
            random_runs,
            roster,
            input,
            away,
            entry_characters,
        })
    }
}

fn read_commands(
    reader: &mut StateReader<'_>,
    program: &crate::scene::Program,
) -> Result<Vec<crate::input::command::Message>, StateDecodeError> {
    use crate::input::command::Message;
    let count = read_count::<Message>(reader, usize::MAX)?;
    (0..count)
        .map(|_| {
            let player = read_data(reader)?;
            let schema = u128::decode(reader)?;
            let value = registered(program, ValueKind::Command, schema, reader)?;
            Ok(Message { player, value })
        })
        .collect()
}

fn read_pause(
    reader: &mut StateReader<'_>,
    tick: u64,
) -> Result<Option<super::PauseState>, StateDecodeError> {
    let (holds, still) = match u8::decode(reader)? {
        0 => return Ok(None),
        1 => (false, false),
        2 => (true, false),
        3 => (false, true),
        4 => (true, true),
        _ => return Err(StateDecodeError::Invalid),
    };
    let game_tick = u64::decode(reader)?;
    if game_tick > tick {
        return Err(StateDecodeError::Invalid);
    }
    let mut pause = super::PauseState {
        game_tick,
        by: read_data(reader)?,
        waiting_joins: read_list(reader, crate::player::SEAT_COUNT)?,
        holds: Vec::new(),
        still: 0,
        stood: false,
    };
    if holds {
        pause.holds = read_list(reader, crate::player::SEAT_COUNT)?;
        let mut seen = 0_u64;
        for player in &pause.holds {
            let bit = 1_u64 << player.seat().min(63);
            if player.seat() >= crate::player::SEAT_COUNT || seen & bit != 0 {
                return Err(StateDecodeError::Invalid);
            }
            seen |= bit;
        }
        if pause.holds.is_empty() {
            return Err(StateDecodeError::Invalid);
        }
    }
    if still {
        pause.still = u16::decode(reader)?;
        pause.stood = bool::decode(reader)?;
        if pause.still == 0 && !pause.stood {
            return Err(StateDecodeError::Invalid);
        }
    }
    Ok(Some(pause))
}

fn write_list<T: crate::Data>(sink: &mut Digest<'_>, list: &[T]) {
    (list.len() as u64).encode(sink);
    let mut writer = crate::data::DataWriter::new(sink);
    for value in list {
        value.write(&mut writer);
    }
}

fn read_list<T: crate::Data>(
    reader: &mut StateReader<'_>,
    max: usize,
) -> Result<Vec<T>, StateDecodeError> {
    let count = read_count::<T>(reader, max)?;
    (0..count).map(|_| read_data(reader)).collect()
}
#[cfg(test)]
mod tests {
    use thrum_core::profile::StateBytes;

    use super::*;
    use crate::{Data, Num, num};

    #[derive(Data)]
    struct Speed(Num);

    #[test]
    fn resources_restore_the_host_value_not_the_local_starting_value() {
        let content = crate::content::Catalog::default();
        let mut world = Resources::default();
        world.install(&Speed(num(2.0)), false);
        world.install(&Speed(num(4.0)), true);
        let mut layout = Resources::default();
        layout.install(&Speed(num(1.0)), false);
        layout.install(&Speed(num(1.0)), true);

        let mut buffer = StateBytes::new(1_024);
        buffer.record(|digest| world.write_image(digest));
        let image = buffer.into_bytes().unwrap();
        let mut input = StateReader::new(&image, 1_024).unwrap();
        let restored = Resources::read_image(&layout, &mut input, &content, 0).unwrap();
        assert!(input.is_finished());
        assert_eq!(restored.get::<Speed>(), Some(&Speed(num(4.0))));

        let mut missing = Resources::default();
        missing.install(&Speed(num(1.0)), true);
        assert!(matches!(
            Resources::read_image(
                &missing,
                &mut StateReader::new(&image, 1_024).unwrap(),
                &content,
                0,
            ),
            Err(StateDecodeError::Invalid)
        ));
    }
}
