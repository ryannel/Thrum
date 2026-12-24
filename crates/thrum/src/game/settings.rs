use serde_json::Value as Json;

use super::{TestGame, TestScreen};
use crate::{
    Result,
    runtime::ValueRef,
    save::file::KeptFile,
    settings::{self, Chosen, Owner, Panel, SettingValue},
};

#[cfg(test)]
mod tests;

impl super::Game {
    /// Have the world begin with the options its player keeps in this file. What cannot be read is
    /// reported once the game has the file, in [`TestGame::use_settings`].
    pub(crate) fn begin_with(&mut self, file: &KeptFile) {
        self.description.save_setup.options = settings::kept_in(file).unwrap_or_default();
    }
}

impl TestGame {
    #[cfg(all(
        feature = "play",
        feature = "dev",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(super) fn has_settings(&self) -> bool {
        !self.local_settings.is_empty() || !self.shared_settings.is_empty()
    }

    pub(super) fn initialize_settings(&mut self) -> Result {
        for setting in &self.local_settings {
            setting.install(&mut self.screen);
        }
        self.settings_panel(true).map(drop)
    }

    pub(super) fn settings_panel(&self, shared: bool) -> Result<Panel> {
        let mut panel = Panel::default();
        self.fill_settings_panel(&mut panel, shared)?;
        Ok(panel)
    }

    pub(super) fn settings_panel_clamping(
        &self,
        shared: bool,
    ) -> Result<(Panel, Vec<super::reload::SettingClamp>)> {
        let mut panel = Panel::collecting_clamps();
        self.fill_settings_panel(&mut panel, shared)?;
        let clamps = panel.take_clamps();
        Ok((panel, clamps))
    }

    fn fill_settings_panel(&self, panel: &mut Panel, shared: bool) -> Result {
        for setting in &self.local_settings {
            panel.register(Owner::Local(*setting), |panel| {
                setting.declare(&self.screen, panel)
            })?;
        }
        if shared {
            for setting in &self.shared_settings {
                panel.register(Owner::Shared(*setting), |panel| {
                    setting.declare(&self.authority.state.resources, &[], panel)
                })?;
            }
        }
        Ok(())
    }

    /// The shared settings that stand elsewhere than these rules start them: each key with its value
    /// now and the one it would start with.
    pub(super) fn settings_moved(&self) -> Result<Vec<(String, [serde_json::Value; 2])>> {
        let values = |resources: &crate::runtime::Resources| -> Result<Vec<serde_json::Value>> {
            let mut panel = Panel::collecting_clamps();
            for setting in &self.shared_settings {
                panel.register(Owner::Shared(*setting), |panel| {
                    setting.declare(resources, &[], panel)
                })?;
            }
            let mut list =
                serde_json::from_str::<serde_json::Value>(&panel.controls.describe_json())
                    .map_err(|why| crate::Error::invalid("settings panel", why.to_string()))?;
            let rows = list["controls"].as_array_mut();
            Ok(rows.map_or_default(std::mem::take))
        };
        let now = values(&self.authority.state.resources)?;
        let started = values(&self.global_resources)?;
        let moved = now
            .into_iter()
            .zip(started)
            .filter_map(|(mut now, mut started)| {
                let pair = [now["value"].take(), started["value"].take()];
                let key = now["key"].as_str()?.to_owned();
                (pair[0] != pair[1]).then_some((key, pair))
            });
        Ok(moved.collect())
    }

    /// The keys of [`settings_moved`](Self::settings_moved), for a recording to keep.
    pub(super) fn moved_settings(&self) -> Result<Vec<String>> {
        let moved = self.settings_moved()?;
        Ok(moved.into_iter().map(|(key, _)| key).collect())
    }

    pub(super) fn queue_clamped_shared_setting(&mut self, key: &str, value: f32) -> Result {
        let (_, field) = settings::split(key)?;
        let (panel, _) = self.settings_panel_clamping(true)?;
        let Some(Owner::Shared(setting)) = panel.owner(key) else {
            return Err(crate::Error::invalid(key, "no shared setting at that key"));
        };
        let next = (setting.edit)(
            &self.authority.state.resources,
            &self.inputs.settings,
            field,
            SettingValue::Number(value),
        )?;
        self.queue_setting(next);
        Ok(())
    }

    pub(super) fn apply_clamped_local_setting(&mut self, key: &str, value: f32) -> Result {
        let (_, field) = settings::split(key)?;
        let (panel, _) = self.settings_panel_clamping(false)?;
        let Some(Owner::Local(setting)) = panel.owner(key) else {
            return Err(crate::Error::invalid(key, "no local setting at that key"));
        };
        setting.edit(&mut self.screen, field, SettingValue::Number(value))?;
        self.persist_settings()
    }

    /// Keep this player's options in a file, and take up what it holds.
    pub(crate) fn use_settings(&mut self, file: KeptFile) -> Result {
        self.settings_storage.file = file;
        let options = self.chosen();
        if options.local.is_empty() && options.shared.is_empty() {
            // The file belongs to a build that has some. This one neither reads nor writes it.
            return Ok(());
        }
        let held = self.settings_storage.read();
        self.restore_settings(held, Owner::is_option)
    }

    /// Take over the local settings of the build this one replaces, as they are now.
    #[cfg(all(
        feature = "dev",
        feature = "play",
        any(target_os = "macos", target_arch = "wasm32")
    ))]
    pub(super) fn carry_settings(&mut self, from: &mut Self) -> Result {
        let panel = from.settings_panel(false)?;
        let values = self
            .settings_storage
            .carry_on(&mut from.settings_storage, &panel);
        // The world comes over whole, or begins with its options, so only what stands on this
        // screen is taken up here.
        self.restore_settings(Ok(values), |owner| matches!(owner, Owner::Local(_)))
    }

    /// The options of the running game, for the next build of it to begin with.
    #[cfg(all(
        feature = "dev",
        feature = "play",
        any(target_os = "macos", target_arch = "wasm32")
    ))]
    pub(super) fn options_now(&self) -> serde_json::Map<String, Json> {
        let panel = self.chosen().panel();
        panel.map_or_else(
            |_| serde_json::Map::new(),
            |panel| settings::options(&panel),
        )
    }

    /// Whether this screen says what the world's settings are: always alone, and in a match the
    /// host's.
    #[cfg_attr(
        not(feature = "multiplayer"),
        expect(clippy::unused_self, reason = "a game alone is always its player's")
    )]
    pub(super) fn changes_the_world(&self) -> bool {
        #[cfg(feature = "multiplayer")]
        return self.check_shared_setting_authority("options").is_ok();
        #[cfg(not(feature = "multiplayer"))]
        true
    }

    /// What this player has chosen, with the world's options only where the world is theirs.
    fn chosen(&self) -> Chosen<'_> {
        let own_world = self.changes_the_world();
        let local = self.local_settings.iter().copied();
        let shared = self.shared_settings.iter().copied();
        Chosen {
            local: local
                .filter(|setting| Owner::Local(*setting).is_option())
                .collect(),
            shared: shared
                .filter(|setting| own_world && Owner::Shared(*setting).is_option())
                .collect(),
            screen: &self.screen,
            world: &self.authority.state.resources,
            queued: &self.inputs.settings,
        }
    }

    /// What cannot be read leaves its setting at the game's default, and never stops the game.
    fn restore_settings(
        &mut self,
        held: Result<serde_json::Map<String, Json>>,
        takes: impl Fn(Owner) -> bool,
    ) -> Result {
        let panel = self.settings_panel(true)?;
        let mut unread = Vec::new();
        match held {
            Ok(stored) => {
                for (key, value) in stored {
                    let Some(owner) = panel.owner(&key) else {
                        self.settings_storage.carried.insert(key, value);
                        continue;
                    };
                    if !takes(owner) {
                        continue;
                    }
                    let (_, field) = settings::split(&key)?;
                    let restored = match owner {
                        Owner::Local(setting) => {
                            setting.restore(&mut self.screen, field, &panel, &key, value)
                        }
                        // The world began with it.
                        Owner::Shared(_) => panel.stored(&key, &value).map(drop),
                    };
                    if let Err(error) = restored {
                        unread.push(error.why());
                    }
                }
            }
            Err(error) => unread.push(error.why()),
        }
        if !unread.is_empty() {
            let kept = self.settings_storage.file.keep_aside();
            self.storage.notices.push(format!(
                "T0315: settings: this game cannot read what is kept, so it uses its defaults there: {}. It is kept as {kept} when the settings are next written.",
                unread.join("; ")
            ));
        }
        self.persist_settings()
    }

    pub(super) fn persist_settings(&mut self) -> Result {
        if self.settings_storage.file.is_kept() {
            let mut storage = std::mem::take(&mut self.settings_storage);
            let options = self.chosen();
            let kept = if storage.changed(&options) {
                storage.checkpoint(&options);
                options.panel().and_then(|panel| storage.sync(&panel))
            } else {
                Ok(())
            };
            self.settings_storage = storage;
            kept?;
        }
        if let Some(why) = self.settings_storage.file.failure() {
            self.storage
                .notices
                .push(format!("T0316: settings could not be kept: {why}."));
        }
        Ok(())
    }

    pub(super) fn queue_setting(&mut self, value: ValueRef) {
        if let Some(waiting) = self
            .inputs
            .settings
            .iter_mut()
            .find(|waiting| waiting.id() == value.id())
        {
            *waiting = value;
        } else {
            self.inputs.settings.push(value);
        }
    }

    pub(super) fn panel_edit(&mut self, key: &str, value: &Json) -> Result<Owner> {
        self.panel_edit_inner(key, value, None)
    }

    #[cfg(feature = "play")]
    pub(super) fn panel_edit_from_screen(&mut self, key: &str, value: &Json) -> Result {
        #[cfg(feature = "multiplayer")]
        {
            let panel = self.settings_panel(true)?;
            if matches!(panel.owner(key), Some(Owner::Shared(_)))
                && self.check_shared_setting_authority(key).is_err()
            {
                return Ok(());
            }
        }
        self.panel_edit(key, value).map(|_| ())
    }

    #[cfg(all(feature = "dev", feature = "multiplayer"))]
    pub(super) fn panel_edit_for_dev(&mut self, key: &str, value: &Json, id: u64) -> Result<Owner> {
        self.panel_edit_inner(key, value, Some(id))
    }

    fn panel_edit_inner(&mut self, key: &str, value: &Json, dev_id: Option<u64>) -> Result<Owner> {
        let (_, field) = settings::split(key)?;
        let mut panel = self.settings_panel(true)?;
        let value = settings::edit_value(&mut panel, key, value)?;
        let owner = panel.owner(key).expect("registered control");
        match owner {
            Owner::Local(setting) => {
                #[cfg(feature = "multiplayer")]
                if matches!(
                    self.match_screen,
                    Some(super::multiplayer::MatchScreen::NoWindow)
                ) {
                    return Err(crate::Error::invalid(
                        key,
                        "a windowless host has no local screen",
                    ));
                }
                setting.edit(&mut self.screen, field, value)?;
                self.persist_settings()?;
            }
            Owner::Shared(setting) => {
                #[cfg(feature = "multiplayer")]
                self.check_shared_setting_authority(key)?;
                #[cfg(all(feature = "dev", feature = "multiplayer"))]
                if let Some(id) = dev_id
                    && !matches!(self.dev_access, crate::game::dev::Access::Solo)
                {
                    let mut overlay = self.inputs.settings.clone();
                    for (queued, _) in &self.pending_match_settings {
                        if let Some(slot) = overlay.iter_mut().find(|w| w.id() == queued.id()) {
                            *slot = std::sync::Arc::clone(queued);
                        } else {
                            overlay.push(std::sync::Arc::clone(queued));
                        }
                    }
                    let next =
                        (setting.edit)(&self.authority.state.resources, &overlay, field, value)?;
                    self.pending_match_settings.push_back((next, id));
                    return Ok(owner);
                }
                let _ = dev_id;
                let value = (setting.edit)(
                    &self.authority.state.resources,
                    &self.inputs.settings,
                    field,
                    value,
                )?;
                self.queue_setting(value);
            }
        }
        Ok(owner)
    }

    #[cfg(feature = "multiplayer")]
    pub(super) fn check_shared_setting_authority(&self, key: &str) -> Result {
        match self.match_screen {
            None => Ok(()),
            Some(super::multiplayer::MatchScreen::NoWindow) => Err(crate::Error::invalid(
                key,
                "a windowless host has no screen; send shared settings from the lowest seat",
            )),
            Some(super::multiplayer::MatchScreen::Loading) => Err(crate::Error::invalid(
                key,
                "cannot change shared settings before joining the match",
            )),
            Some(super::multiplayer::MatchScreen::Seated(seat)) => {
                let windowless = matches!(
                    self.screen.match_saves.role,
                    crate::save::params::ScreenSaveRole::WindowlessMatch
                );
                if windowless {
                    let lowest = self
                        .authority
                        .state
                        .roster
                        .iter()
                        .find(|entry| entry.status == crate::PlayerStatus::Here)
                        .map(|entry| entry.player.seat());
                    if lowest == Some(seat) {
                        Ok(())
                    } else {
                        Err(crate::Error::invalid(
                            key,
                            "only the lowest seat may change shared settings in a windowless match",
                        ))
                    }
                } else if seat == 0 {
                    Ok(())
                } else {
                    Err(crate::Error::invalid(
                        key,
                        "only the host may change shared settings in a match",
                    ))
                }
            }
        }
    }
}

impl TestScreen<'_> {
    /// Read the typed settings controls from this screen and the last committed world.
    ///
    /// ```
    /// let mut game = thrum::Game::new("Room").scene(|_: &mut thrum::Scene| {}).test().unwrap();
    /// assert!(game.screen().settings_panel().unwrap().value("missing").is_none());
    /// ```
    ///
    /// # Errors
    /// The game's settings could not be described as controls.
    pub fn settings_panel(&self) -> Result<Panel> {
        self.0.settings_panel(true)
    }

    /// Edit a settings control as a panel does.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Settings)] struct Sun { #[slider(0.0..=90.0, default = 25.0)] angle: f32 }
    /// let mut game = Game::new("Room").local_settings::<Sun>().scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().edit_setting("sun.angle", 40.0).unwrap();
    /// ```
    ///
    /// # Errors
    /// The control or value is invalid, or the machine's settings could not be saved.
    pub fn edit_setting(&mut self, key: &str, value: impl Into<SettingValue>) -> Result {
        self.0.panel_edit(key, &value.into().json()).map(drop)
    }
}
