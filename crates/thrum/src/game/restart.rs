use std::sync::Arc;

use serde::{Deserialize, Serialize};
use thrum_core::profile::{StateBytes, StateReader};

use super::{Game, TestGame};
use crate::{
    Data, Result,
    data::DataReader,
    player::{FIRST_SEATS, SEAT_COUNT},
    runtime::{State, Value, ValueRef},
    scene::SceneNames,
};

const LIMIT: usize = 64 * 1024;
type SeatCounts = [u32; SEAT_COUNT];

/// Every seat's count in a record: the first four, and the rest once one of them has been used.
mod seat_counts {
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

    use super::{FIRST_SEATS, SEAT_COUNT, SeatCounts, used};

    pub(super) fn serialize<S: Serializer>(
        counts: &SeatCounts,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        counts[..used(counts)].serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<SeatCounts, D::Error> {
        let kept = Vec::<u32>::deserialize(deserializer)?;
        if kept.len() != FIRST_SEATS && kept.len() != SEAT_COUNT {
            return Err(D::Error::custom("a record counts four seats or all"));
        }
        let mut counts = SeatCounts::default();
        counts[..kept.len()].copy_from_slice(&kept);
        Ok(counts)
    }
}

/// How many seats a record of these counts names.
fn used(counts: &SeatCounts) -> usize {
    let further = counts[FIRST_SEATS..].iter().any(|count| *count != 0);
    if further { SEAT_COUNT } else { FIRST_SEATS }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct EntryCounts {
    entity: u128,
    piece: u64,
    scene: u64,
    #[serde(with = "seat_counts")]
    stays: SeatCounts,
    /// Pieces of 3D levels. A record made before there were any holds none.
    #[serde(default)]
    piece3d: u64,
}

impl EntryCounts {
    pub(crate) fn at_entry(state: &State) -> Self {
        Self {
            entity: state.next_entity,
            piece: state.level.identity_count(),
            scene: state.scene_entry,
            stays: state.roster.identity_counts(),
            piece3d: state.level3d.recipe.identity_count(),
        }
    }

    /// Whether anybody had taken a seat past the first four.
    pub(crate) fn is_wide(&self) -> bool {
        used(&self.stays) > FIRST_SEATS
    }

    pub(crate) fn write_image(self, writer: &mut crate::data::DataWriter<'_, '_>, space3d: bool) {
        self.entity.write(writer);
        self.piece.write(writer);
        self.scene.write(writer);
        for stay in &self.stays[..used(&self.stays)] {
            stay.write(writer);
        }
        if space3d {
            self.piece3d.write(writer);
        }
    }

    pub(crate) fn read_image(
        reader: &mut StateReader<'_>,
        space3d: bool,
        wide: bool,
    ) -> std::result::Result<Self, thrum_core::profile::StateDecodeError> {
        use crate::runtime::image::read_data;
        let mut counts = Self {
            entity: read_data(reader)?,
            piece: read_data(reader)?,
            scene: read_data(reader)?,
            ..Self::default()
        };
        let seats = if wide { SEAT_COUNT } else { FIRST_SEATS };
        for stay in &mut counts.stays[..seats] {
            *stay = read_data(reader)?;
        }
        if space3d {
            counts.piece3d = read_data(reader)?;
        }
        Ok(counts)
    }

    pub(super) fn restore(self, state: &mut State) {
        state.entry_counts = Some(self);
        // Installation advances the count for the entry that is being rebuilt.
        state.scene_entry = self.scene.saturating_sub(1);
        state.next_entity = self.entity;
        Arc::make_mut(&mut state.level).restore_identity_count(self.piece);
        Arc::make_mut(&mut state.level3d.recipe).restore_identity_count(self.piece3d);
        state.roster = crate::player::Roster::restarting(self.stays);
    }
}

pub(super) enum Entry {
    Ordinary,
    #[cfg(feature = "multiplayer")]
    Match {
        headless: bool,
        startup_slot: bool,
    },
    Fresh,
    Resume(Restart),
    Reload(Box<super::reload::ReloadHandoff>),
    Replay {
        start: Restart,
        restore_counts: bool,
        headless: bool,
    },
    ReplayImage(super::reload::ReloadImage),
}

impl Entry {
    #[cfg(feature = "multiplayer")]
    pub(super) const fn holds_lobby_checkpoint(&self) -> bool {
        matches!(
            self,
            Self::Match {
                startup_slot: true,
                ..
            } | Self::Replay { .. }
        )
    }

    #[cfg(feature = "multiplayer")]
    pub(super) const fn reports_lobby_checkpoint(&self) -> bool {
        matches!(
            self,
            Self::Match {
                startup_slot: true,
                headless: true,
            }
        )
    }

    pub(super) const fn starts_without_player(&self) -> bool {
        match self {
            #[cfg(feature = "multiplayer")]
            Self::Match { headless, .. } => *headless,
            Self::Replay { headless, .. } => *headless,
            _ => false,
        }
    }

    pub(super) fn select(
        &self,
        value: &mut ValueRef,
        scenes: &[(SceneNames, crate::scene::Definition)],
        content: &crate::content::Catalog,
    ) -> Result<Option<String>> {
        if let Self::Replay { start, .. } = self {
            *value = start
                .resolve(scenes, content)
                .map_err(|why| crate::Error::invalid("recording entry", why))?;
        }
        if let Self::Resume(restart) = self {
            match restart.resolve(scenes, content) {
                Ok(resumed) => *value = resumed,
                Err(issue) => return Ok(Some(restart.warning(&issue, value.name()))),
            }
        }
        if let Self::Reload(handoff) = self
            && let Some(restart) = &handoff.restart
        {
            match restart.resolve(scenes, content) {
                Ok(resumed) => *value = resumed,
                Err(issue) => return Ok(Some(restart.warning(&issue, value.name()))),
            }
        }
        Ok(None)
    }

    pub(super) fn restore_counts(&self, state: &mut State) {
        if self.starts_without_player() {
            state.roster = crate::player::Roster::empty();
        }
        match self {
            Self::Fresh => state.entry_counts = Some(EntryCounts::default()),
            Self::Resume(restart)
            | Self::Replay {
                start: restart,
                restore_counts: true,
                ..
            } => restart.counts.restore(state),
            _ => (),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Restart {
    scene: String,
    schema: String,
    bytes: Vec<u8>,
    pub(super) counts: EntryCounts,
    /// The counts at which the running scene was entered, where `counts` are those it has reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    entered: Option<EntryCounts>,
}

impl Restart {
    pub(super) fn read(record: &str) -> Option<Self> {
        (record.len() <= LIMIT * 5)
            .then(|| serde_json::from_str(record).ok())
            .flatten()
    }

    pub(super) fn record_struct(game: &TestGame) -> Option<Self> {
        let state = &game.authority.state;
        let restart = Self::at_start(state, EntryCounts::at_entry(state))?;
        Some(Self {
            entered: state.entry_counts,
            ..restart
        })
    }

    /// The same entry with the identities that the scene gave out when it was entered, for a game
    /// of its own. In the running game they are taken.
    #[cfg(feature = "dev")]
    pub(super) fn with_first_counts(mut self) -> Self {
        self.counts = self.entered.unwrap_or(self.counts);
        self
    }

    pub(super) fn record(game: &TestGame) -> Option<String> {
        let state = &game.authority.state;
        let data = Self::at_start(state, state.entry_counts?)?;
        serde_json::to_string(&data).ok()
    }

    pub(super) fn at_start(state: &State, counts: EntryCounts) -> Option<Self> {
        let value = state.scene_value.as_ref()?;
        let bytes = encode(value.0.as_ref())?;
        Some(Self {
            scene: value.0.name().to_owned(),
            schema: format!("{:032x}", value.0.saved()),
            bytes,
            counts,
            entered: None,
        })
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
        let known = [names.saved, names.schema].map(|schema| format!("{schema:032x}"));
        if !known.contains(&self.schema) {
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

pub(crate) fn encode(value: &dyn Value) -> Option<Vec<u8>> {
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
            &restart.map_or(Entry::Fresh, Entry::Resume),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::{
        Offer, OfferId, Offers, PlayerStatus, Players, PlayersMut, Res, ResMut, Scenes,
    };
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
                &Entry::Fresh,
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

    #[test]
    fn a_carried_offer_id_stays_dead_through_tool_restore() -> Result {
        #[derive(crate::Scene)]
        struct Results(OfferId);

        #[derive(crate::Resource, Default)]
        struct Score(OfferId, u32);

        fn carry(mut offers: Offers<'_, u32>, mut scenes: Scenes<'_>) {
            scenes.go_to(Results(offers.open(Offer::to_each_player().choices([41]))));
        }

        fn deal(
            mut offers: Offers<'_, u32>,
            mut players: PlayersMut<'_>,
            mut score: ResMut<'_, Score>,
        ) {
            players.add_bot();
            score.0 = offers.open(Offer::to_each_player().choices([41]));
        }

        fn game() -> Game {
            Game::new("Offer IDs across tool restore")
                .scene(|scene: &mut Scene<First>| {
                    scene.on_enter(carry);
                })
                .scene(|scene: &mut Scene<Results>| {
                    scene.resource(Score::default());
                    scene.on_enter(deal);
                })
        }

        let mut previous = game().start_for_tool(None, None)?;
        previous.step()?;
        let carried = previous.scene::<Results>()?.0;
        let entry = previous.authority.state.scene_entry;
        let record = Restart::record(&previous).expect("an entered Results scene");
        let mut restored = game().start_for_tool(None, Restart::read(&record))?;
        assert_eq!(restored.scene::<Results>()?.0, carried);
        restored.step()?;

        let (stale, awards) = restored.run(
            |mut offers: Offers<'_, u32>, players: Players<'_>, value: Res<'_, Results>| {
                let bot = players
                    .iter()
                    .find(|&p| players.status(p) == PlayerStatus::Bot)
                    .unwrap();
                let accepted = offers.answer_for(bot, value.0, 41);
                (accepted, offers.accept().count())
            },
        )?;
        assert_eq!((stale, awards), (false, 0));
        assert_eq!(restored.authority.state.scene_entry, entry);
        assert_ne!(restored.resource::<Score>()?.0, carried);

        let accepted = restored.run(
            |mut offers: Offers<'_, u32>, players: Players<'_>, mut score: ResMut<'_, Score>| {
                let bot = players
                    .iter()
                    .find(|&p| players.status(p) == PlayerStatus::Bot)
                    .unwrap();
                let accepted = offers.answer_for(bot, score.0, 41);
                score.1 += offers.accept().map(|answer| answer.choice).sum::<u32>();
                assert_eq!(offers.accept().count(), 0);
                accepted
            },
        )?;
        assert!(accepted);
        assert_eq!(restored.resource::<Score>()?.1, 41);
        Ok(())
    }
}
