use serde_json::Value as Json;

use super::{TestGame, TestScreen};
use crate::{
    Error, Result,
    runtime::ValueRef,
    settings::{self, Panel, SettingValue},
};

impl TestGame {
    pub(super) fn initialize_settings(&mut self) -> Result {
        for setting in &self.local_settings {
            setting.install(&mut self.screen);
        }
        self.settings_panel(true).map(drop)
    }

    pub(super) fn settings_panel(&self, shared: bool) -> Result<Panel> {
        let mut panel = Panel::default();
        for setting in &self.local_settings {
            setting.declare(&self.screen, &mut panel)?;
        }
        if shared {
            for setting in &self.shared_settings {
                setting.declare(&self.authority.state.resources, &mut panel)?;
            }
        }
        Ok(panel)
    }

    pub(super) fn use_settings_file(&mut self, path: std::path::PathBuf) -> Result {
        self.settings_storage.path = Some(path);
        for (key, value) in self.settings_storage.read()? {
            let (group, field) = settings::split(&key)?;
            let Some(setting) = settings::local_named(&self.local_settings, group) else {
                continue;
            };
            let value = match value {
                Json::Number(value) => {
                    let parsed = serde_json::from_value(Json::Number(value))
                        .map_err(|error| Error::invalid(&key, error.to_string()))?;
                    SettingValue::Number(parsed)
                }
                Json::Bool(value) => SettingValue::Toggle(value),
                _ => continue,
            };
            setting.edit(&mut self.screen, field, value)?;
        }
        self.persist_settings()
    }

    pub(super) fn persist_settings(&mut self) -> Result {
        if self
            .settings_storage
            .changed(&self.local_settings, &self.screen)
        {
            let panel = self.settings_panel(false)?;
            self.settings_storage.sync(&panel.0)?;
            self.settings_storage
                .checkpoint(&self.local_settings, &self.screen);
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

    pub(super) fn panel_edit(&mut self, key: &str, value: &Json) -> Result {
        let (group, field) = settings::split(key)?;
        let value = settings::edit_value(&mut self.settings_panel(true)?, key, value)?;
        if let Some(setting) = settings::local_named(&self.local_settings, group) {
            setting.edit(&mut self.screen, field, value)?;
            self.persist_settings()
        } else if let Some(setting) = settings::shared_named(&self.shared_settings, group) {
            let value = (setting.edit)(
                &self.authority.state.resources,
                &self.inputs.settings,
                field,
                value,
            )?;
            self.queue_setting(value);
            Ok(())
        } else {
            Err(Error::invalid(key, "setting is not registered"))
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
        self.0.panel_edit(key, &value.into().json())
    }
}
