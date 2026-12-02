use std::sync::Arc;

use serde::{Deserialize, Serialize};
use thrum_core::profile::{StateBytes, StateReader};

use super::{Game, TestGame};
use crate::{
    Data, Result,
    data::DataReader,
    runtime::{State, Value, ValueRef},
    scene::SceneNames,
};

const LIMIT: usize = 64 * 1024;
type SeatCounts = [u32; crate::player::SEAT_COUNT];

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct EntryCounts {
    entity: u128,
    piece: u64,
    scene: u64,
    stays: SeatCounts,
}

impl EntryCounts {
    pub(crate) fn at_entry(self, state: &State) -> Self {
        Self {
            entity: state.next_entity,
            piece: state.level.identity_count(),
            scene: self.scene.checked_add(1).expect("scene identity exhausted"),
            stays: state.roster.identity_counts(),
        }
    }

    pub(super) fn restore(self, state: &mut State) {
        state.entry_counts = Some(Self {
            scene: self.scene.saturating_sub(1),
            ..self
        });
        state.next_entity = self.entity;
        Arc::make_mut(&mut state.level).restore_identity_count(self.piece);
        state.roster = crate::player::Roster::restarting(self.stays);
    }
}

pub(super) enum Entry {
    Ordinary,
    Fresh,
    Resume(Restart),
}

impl Entry {
    pub(super) fn select(
        &self,
        value: &mut ValueRef,
        scenes: &[(SceneNames, crate::scene::Definition)],
        content: &crate::content::Catalog,
    ) -> Option<String> {
        if let Self::Resume(restart) = self {
            match restart.resolve(scenes, content) {
                Ok(resumed) => *value = resumed,
                Err(issue) => return Some(restart.warning(&issue, value.name())),
            }
        }
        None
    }

    pub(super) fn restore_counts(self, state: &mut State) {
        match self {
            Self::Ordinary => (),
            Self::Fresh => state.entry_counts = Some(EntryCounts::default()),
            Self::Resume(restart) => restart.counts.restore(state),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Restart {
    scene: String,
    schema: String,
    bytes: Vec<u8>,
    counts: EntryCounts,
}

impl Restart {
    pub(super) fn read(record: &str) -> Option<Self> {
        (record.len() <= LIMIT * 5)
            .then(|| serde_json::from_str(record).ok())
            .flatten()
    }

    pub(super) fn record(game: &TestGame) -> Option<String> {
        let state = &game.authority.state;
        let counts = state.entry_counts?;
        let value = state.scene_value.as_ref()?;
        let bytes = encode(value.0.as_ref())?;
        let data = Self {
            scene: value.0.name().to_owned(),
            schema: format!("{:032x}", value.0.schema()),
            bytes,
            counts,
        };
        serde_json::to_string(&data).ok()
    }

    pub(super) fn resolve(
        &self,
        scenes: &[(SceneNames, crate::scene::Definition)],
        content: &crate::content::Catalog,
    ) -> std::result::Result<ValueRef, String> {
        let (names, _) = scenes
            .iter()
            .find(|(_, def)| def.label == self.scene)
            .ok_or("its name is gone")?;
        if format!("{:032x}", names.schema) != self.schema {
            return Err("its fields changed".into());
        }
        (names.portable)(&self.bytes, content)
    }

    pub(super) fn warning(&self, issue: &str, fallback: &str) -> String {
        format!(
            "T0311: could not return to {}: {issue}; started in {} instead",
            self.scene,
            short_name(fallback)
        )
    }
}

fn short_name(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

fn encode(value: &dyn Value) -> Option<Vec<u8>> {
    let mut bytes = StateBytes::new(LIMIT);
    bytes.record(|digest| value.encode_value(digest));
    bytes.into_bytes()
}

pub(crate) fn decode<T: Data>(
    bytes: &[u8],
    content: &crate::content::Catalog,
) -> std::result::Result<ValueRef, String> {
    let mut encoded = StateReader::new(bytes, LIMIT).map_err(|error| error.to_string())?;
    let mut reader = DataReader::checking(&mut encoded, content);
    let value = T::read(&mut reader).map_err(|_| {
        reader
            .issue()
            .unwrap_or("its portable value could not be read")
            .to_owned()
    })?;
    if encode(&value).as_deref() != Some(bytes) {
        return Err("its portable value could not be read whole".into());
    }
    Ok(Arc::new(value))
}

impl Game {
    pub(super) fn start_for_tool(
        self,
        scene: Option<&str>,
        restart: Option<Restart>,
    ) -> Result<TestGame> {
        let first = (self.first)();
        let value = if restart.is_none() {
            if let Some(scene) = scene {
                self.authored_value(scene)?
            } else {
                first
            }
        } else {
            first
        };
        self.start_with_entry(
            value,
            0,
            super::DEFAULT_HISTORY,
            restart.map_or(Entry::Fresh, Entry::Resume),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Scene, SceneType};

    #[derive(crate::Scene, Default)]
    struct First;

    mod bonus {
        #[derive(crate::Scene)]
        pub(super) struct First(pub(super) super::Gift);
    }

    #[derive(crate::Data)]
    enum Gift {
        First,
        Kept,
    }

    #[derive(crate::Scene)]
    struct Award(Gift);

    fn description() -> Game {
        Game::new("Restart check")
            .scene(|_: &mut Scene<First>| {})
            .scene(|_: &mut Scene<bonus::First>| {})
            .scene(|_: &mut Scene<Award>| {})
    }

    #[test]
    fn another_scene_with_the_same_short_name_is_not_the_entry() {
        let previous = entered(bonus::First(Gift::Kept));
        let record = Restart::record(&previous).expect("an entered scene");
        let next = description()
            .start_for_tool(None, Restart::read(&record))
            .expect("restart");
        assert_eq!(next.scene::<bonus::First>().unwrap().0, Gift::Kept);
        assert!(next.restart_warning.is_none());
    }

    fn entered<S: SceneType>(value: S) -> TestGame {
        description()
            .start_with_entry(
                Arc::new(value),
                0,
                super::super::DEFAULT_HISTORY,
                Entry::Fresh,
            )
            .expect("tool-managed scene")
    }

    #[test]
    fn portable_scene_value_is_not_authored_ron() {
        let previous = entered(Award(Gift::Kept));
        let record = Restart::record(&previous).expect("an entered scene");
        assert!(description().authored_value("Award(Kept)").is_err());
        let next = description()
            .start_for_tool(None, Restart::read(&record))
            .expect("restart");
        assert_eq!(
            next.scene::<Award>().expect("returned to Award").0,
            Gift::Kept
        );
        assert!(next.restart_warning.is_none());
    }

    #[test]
    fn schema_failure_precedes_even_an_unreadable_value() {
        let previous = entered(Award(Gift::Kept));
        let record = Restart::record(&previous).expect("an entered scene");
        let mut restart = Restart::read(&record).expect("a restart record");
        restart.schema = "not this schema".to_owned();
        restart.bytes.clear();
        let next = description()
            .start_for_tool(None, Some(restart))
            .expect("fallback starts");
        assert!(next.in_scene::<First>());
        let line = next.restart_warning.expect("fallback is reported");
        assert!(
            line.contains("Award: its fields changed") && line.contains("First instead"),
            "{line}"
        );
    }
}
