//! The menu a finished game has: its pause, and its player's options for sound, controls, picture
//! and accessibility with the game's own after them.
//!
//! [`PauseMenu`] is the whole of it and [`Options`] each part, for a menu of the maker's own. Neither
//! says where on the screen a menu stands: both describe their rows to a [`Ui`].

use std::{
    any::TypeId,
    cell::{RefCell, RefMut},
};

use super::{
    EventCursor, FrameArgument, FrameContext, MakeValue, Values,
    actions::{self, Catch, Caught},
    input::ScreenInput,
    pad::{Device, LookSetting, Pad, source_device, source_label},
    seats::Seats,
    ui::{Align, Glyph, Interface, Prompt, Size, Style, Ui, Works},
    window::Window,
};
use crate::{
    Error, Key, Result,
    runtime::{Resources, ValueRef},
    settings::{For, Local, Owner, Panel, SettingFields, SettingValue, Shared, split},
};

mod pause;
mod player;
pub use pause::PauseMenu;
#[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
pub(crate) use player::Pace;
pub(crate) use player::PictureOptions;
pub use player::{Accessibility, Holding, TextSize};

/// A part of the options a finished game offers, for [`PauseMenu::without`].
///
/// ```
/// use thrum::{OptionsPart, PauseMenu};
/// let _menu = PauseMenu::new().without(OptionsPart::Picture);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionsPart {
    /// The volumes, in a game with sound.
    ///
    /// ```
    /// let _ = thrum::OptionsPart::Sound;
    /// ```
    Sound,
    /// How a look turns, and every action with its key and its button.
    ///
    /// ```
    /// let _ = thrum::OptionsPart::Controls;
    /// ```
    Controls,
    /// Full screen, brightness, and what else this device can change about the picture.
    ///
    /// ```
    /// let _ = thrum::OptionsPart::Picture;
    /// ```
    Picture,
    /// The size of the words, how much shakes and flashes, and holding or pressing once.
    ///
    /// ```
    /// let _ = thrum::OptionsPart::Accessibility;
    /// ```
    Accessibility,
    /// The game's own options, from `Game::options` and `Game::local_options`.
    ///
    /// ```
    /// let _ = thrum::OptionsPart::Game;
    /// ```
    Game,
}

impl OptionsPart {
    const ALL: [Self; 5] = [
        Self::Sound,
        Self::Controls,
        Self::Picture,
        Self::Accessibility,
        Self::Game,
    ];

    const fn title(self) -> &'static str {
        match self {
            Self::Sound => "Sound",
            Self::Controls => "Controls",
            Self::Picture => "Picture",
            Self::Accessibility => "Accessibility",
            Self::Game => "Game",
        }
    }
}

/// What a game's screen offers its player to change, borrowed for one picture.
#[derive(Clone, Copy)]
pub(crate) struct Offered<'a> {
    pub(crate) local: &'a [Local],
    pub(crate) shared: &'a [Shared],
    /// Whether this screen may change the options of the world: always alone, and in a match the
    /// host's.
    pub(crate) world_is_theirs: bool,
}

/// Which menu is open, and what its player is doing in it.
#[derive(Default)]
struct Standing {
    open: Option<Level>,
    page: usize,
    /// Whether the options were opened from the pause, and go back to it.
    from_pause: bool,
    catch: Option<Catch>,
    /// What had the focus where the menu goes back to.
    focus: Option<u64>,
    /// The same, once the player went back and until that is drawn again.
    returns: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Pause,
    Options,
}

/// The options of this screen's player: each part of them for a menu of your own, and a way to open
/// the game's.
///
/// Each part draws its rows, their values and a way back to the defaults in the `ui` it is given.
/// What the player changes is kept on their machine. A scene with a [`PauseMenu`] has all of it
/// without this.
///
/// ```
/// use thrum::prelude::*;
/// fn title(mut ui: Ui, mut options: Options) {
///     ui.page("Skylark", |ui| {
///         if ui.button("Options").clicked() { options.open(); }
///     });
/// }
/// fn sound_page(mut ui: Ui, mut options: Options) {
///     ui.modal("Sound", |ui| options.sound(ui));
/// }
/// ```
pub struct Options<'a> {
    screens: &'a Values,
    input: &'a ScreenInput,
    seats: &'a Seats,
    interface: &'a RefCell<Interface>,
    world: &'a Resources,
    offered: Offered<'a>,
    has_menu: bool,
    /// The options of the world with what waits to go there, and what is changed in this picture.
    asked: &'a RefCell<Vec<ValueRef>>,
    window: &'a RefCell<Window>,
    seconds: f32,
}

/// The rows of one type of options, and what they are when nothing is chosen.
struct Rows {
    owner: Owner,
    now: Panel,
    own: Panel,
}

impl<'a> Options<'a> {
    fn of(context: &'a FrameContext<'_>) -> Self {
        Self {
            screens: context.screens,
            input: context.input,
            seats: context.seats,
            interface: context.interface,
            world: &context.world.resources,
            offered: context.offered,
            has_menu: context.has_menu,
            asked: context.asked_options,
            window: context.window,
            seconds: context.frame.seconds(),
        }
    }

    /// Open the options in this scene's [`PauseMenu`], which goes back to what the scene shows.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn title(mut ui: Ui, mut options: Options) {
    ///     if ui.button("Options").clicked() { options.open(); }
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn open(&mut self) {
        if !self.has_menu {
            self.refuse(Error::invalid(
                "Options::open",
                "this scene has no menu to open. Give it one with scene.pause_menu(PauseMenu::new())",
            ));
            return;
        }
        let focus = self.interface.borrow().focus;
        let mut standing = self.standing();
        if standing.open.is_none() {
            *standing = Standing {
                open: Some(Level::Options),
                focus,
                ..Standing::default()
            };
        }
    }

    /// Whether the scene's [`PauseMenu`] is open, its options or the pause itself.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn hint(mut ui: Ui, options: Options) {
    ///     if !options.is_open() { ui.top_left(|ui| ui.text("Find the bell")); }
    /// }
    /// ```
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.has_menu && self.standing().open.is_some()
    }

    /// The volumes of a game with sound.
    ///
    /// ```
    /// fn menu(mut ui: thrum::Ui, mut options: thrum::Options) { ui.modal("Sound", |ui| options.sound(ui)); }
    /// ```
    pub fn sound(&mut self, ui: &mut Ui<'_>) {
        self.part(ui, OptionsPart::Sound);
    }

    /// How each look turns, and every action of the game with its key and its button. A player
    /// changes one by choosing it and pressing the new one.
    ///
    /// ```
    /// fn menu(mut ui: thrum::Ui, mut options: thrum::Options) { ui.modal("Controls", |ui| options.controls(ui)); }
    /// ```
    pub fn controls(&mut self, ui: &mut Ui<'_>) {
        self.part(ui, OptionsPart::Controls);
    }

    /// What this device can change about the picture.
    ///
    /// ```
    /// fn menu(mut ui: thrum::Ui, mut options: thrum::Options) { ui.modal("Picture", |ui| options.picture(ui)); }
    /// ```
    pub fn picture(&mut self, ui: &mut Ui<'_>) {
        self.part(ui, OptionsPart::Picture);
    }

    /// The size of the words, how much shakes and flashes, and holding or pressing once.
    ///
    /// ```
    /// fn menu(mut ui: thrum::Ui, mut options: thrum::Options) { ui.modal("Accessibility", |ui| options.accessibility(ui)); }
    /// ```
    pub fn accessibility(&mut self, ui: &mut Ui<'_>) {
        self.part(ui, OptionsPart::Accessibility);
    }

    /// The game's own options, each type of them under its name.
    ///
    /// ```
    /// fn menu(mut ui: thrum::Ui, mut options: thrum::Options) { ui.modal("Game", |ui| options.game(ui)); }
    /// ```
    pub fn game(&mut self, ui: &mut Ui<'_>) {
        self.part(ui, OptionsPart::Game);
    }

    /// One type of the game's own options, of this screen or of the world.
    ///
    /// In a match, only the host changes the world's.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Settings)] struct Rules { #[slider(1..=9, step = 1, default = 3)] lives: Num }
    /// fn new_game(mut ui: Ui, mut options: Options) { ui.modal("New game", |ui| options.show::<Rules>(ui)); }
    /// let _game = Game::new("Skylark").options::<Rules>();
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn show<T: SettingFields>(&mut self, ui: &mut Ui<'_>) {
        let kind = TypeId::of::<T>();
        let Some(owner) = self.owners().find(|owner| owner.kind() == kind) else {
            let name = crate::names::type_name::<T>();
            self.refuse(Error::invalid(
                name,
                "it is not one of the game's options. Register it with Game::options or Game::local_options",
            ));
            return;
        };
        let rows = self.rows(owner, |_| true);
        self.draw(ui, rows.as_slice());
        self.back_to_defaults(ui, rows.as_slice());
    }

    fn part(&mut self, ui: &mut Ui<'_>, part: OptionsPart) {
        let mut standing = std::mem::take(&mut *self.standing());
        self.describe(ui, part, &mut standing);
        self.put_back(ui, part);
        *self.standing() = standing;
    }

    fn standing(&self) -> RefMut<'a, Standing> {
        RefMut::map(
            self.screens[&TypeId::of::<Standing>()].borrow_mut(),
            |value| value.downcast_mut().expect("the menu's own value"),
        )
    }

    #[cfg_attr(feature = "dev", track_caller)]
    fn refuse(&self, error: Error) {
        self.interface
            .borrow_mut()
            .fault
            .get_or_insert(error.here());
    }

    /// Every type of options, the screen's before the world's.
    fn owners(&self) -> impl Iterator<Item = Owner> + 'a {
        let local = self.offered.local.iter().copied().map(Owner::Local);
        let shared = self.offered.shared.iter().copied().map(Owner::Shared);
        local.chain(shared).filter(|owner| owner.is_option())
    }

    /// The controls of a type as they are now, those that `offers` takes by name.
    fn rows(&self, owner: Owner, offers: impl Fn(&str) -> bool) -> Vec<Rows> {
        let now = match owner {
            Owner::Local(local) => self.screens[&local.kind]
                .try_borrow()
                .map_err(|_| {
                    Error::invalid(
                        local.name,
                        "this frame function holds it as a Screen while Options draws it. Take one of the two",
                    )
                })
                .and_then(|value| owner.now(Some(&**value), self.world, &[])),
            Owner::Shared(_) => owner.now(None, self.world, &self.asked.borrow()),
        };
        match now.and_then(|now| Ok((now, owner.defaults()?))) {
            Ok((mut now, own)) => {
                now.keep(|key| split(key).is_ok_and(|(_, field)| offers(field)));
                if now.shown().next().is_none() {
                    Vec::new()
                } else {
                    vec![Rows { owner, now, own }]
                }
            }
            Err(error) => {
                self.refuse(error);
                Vec::new()
            }
        }
    }

    /// The rows of the settings on one part, which is what its way back to the defaults puts back.
    fn listed(&self, part: OptionsPart) -> Vec<Rows> {
        let of = |kind: TypeId, offers: &dyn Fn(&str) -> bool| {
            self.owners()
                .find(|owner| owner.kind() == kind)
                .map_or_else(Vec::new, |owner| self.rows(owner, offers))
        };
        let window = *self.window.borrow();
        match part {
            OptionsPart::Sound => of(TypeId::of::<crate::Mix>(), &|_| true),
            OptionsPart::Controls => Vec::new(),
            OptionsPart::Picture => {
                let mut rows = of(TypeId::of::<PictureOptions>(), &|field| match field {
                    "full_screen" => window.full_screen.is_some(),
                    "pace" => window.paces,
                    "makes_up" => window.makes_up,
                    _ => window.lit,
                });
                rows.extend(of(TypeId::of::<super::particle::Particles>(), &|_| true));
                rows
            }
            OptionsPart::Accessibility => of(TypeId::of::<Accessibility>(), &|field| match field {
                "shake" => window.shakes,
                "hold" => self.holds(),
                _ => true,
            }),
            OptionsPart::Game => {
                let sdk = [
                    TypeId::of::<crate::Mix>(),
                    TypeId::of::<PictureOptions>(),
                    TypeId::of::<super::particle::Particles>(),
                    TypeId::of::<Accessibility>(),
                ];
                self.owners()
                    .filter(|owner| !sdk.contains(&owner.kind()))
                    .flat_map(|owner| self.rows(owner, |_| true))
                    .collect()
            }
        }
    }

    /// Whether the game has a button that a player holds.
    fn holds(&self) -> bool {
        let mut fields = self.input.maps.iter().flat_map(|map| map.fields);
        fields.any(|field| field.holds)
    }

    /// Whether a player has keys or a pad here to bind.
    fn has_buttons(&self) -> bool {
        let mut hands = self.input.everybody();
        hands.any(|one| one.device != Device::Touch || one.pad.connected())
    }

    fn has(&self, part: OptionsPart) -> bool {
        match part {
            OptionsPart::Controls => actions::rows(self.input)
                .iter()
                .any(|row| row.field.turns() || row.rebinds() && self.has_buttons()),
            part => !self.listed(part).is_empty(),
        }
    }

    /// Draw the rows of one part of the options.
    fn describe(&self, ui: &mut Ui<'_>, part: OptionsPart, standing: &mut Standing) {
        if part == OptionsPart::Controls {
            self.describe_controls(ui, &mut standing.catch);
            return;
        }
        let rows = self.listed(part);
        let named = part == OptionsPart::Game && rows.len() > 1;
        for one in &rows {
            if named {
                caption(ui, one.owner.title());
            }
            self.draw(ui, std::slice::from_ref(one));
        }
    }

    fn draw(&self, ui: &mut Ui<'_>, rows: &[Rows]) {
        for Rows { owner, now, .. } in rows {
            let own = matches!(owner, Owner::Local(_)) || self.offered.world_is_theirs;
            for (key, value) in now.draw(ui, own) {
                self.change(*owner, &key, value);
            }
        }
    }

    fn change(&self, owner: Owner, key: &str, value: SettingValue) {
        let changed = split(key).and_then(|(_, field)| match owner {
            Owner::Local(local) => {
                let mut held = self.screens[&local.kind].borrow_mut();
                local.change(&mut **held, field, value)
            }
            Owner::Shared(shared) => {
                let mut asked = self.asked.borrow_mut();
                let next = (shared.edit)(self.world, &asked, field, value)?;
                asked.retain(|other| other.id() != next.id());
                asked.push(next);
                Ok(())
            }
        });
        if let Err(error) = changed {
            self.refuse(error);
        }
    }

    /// The button that puts one part back to the defaults.
    fn put_back(&self, ui: &mut Ui<'_>, part: OptionsPart) {
        if part == OptionsPart::Controls {
            let mut remap = self.input.remap.borrow_mut();
            if defaults_button(ui, !remap.is_plain()) {
                remap.reset();
            }
        } else {
            self.back_to_defaults(ui, &self.listed(part));
        }
    }

    fn back_to_defaults(&self, ui: &mut Ui<'_>, rows: &[Rows]) {
        let mut chosen = Vec::new();
        for Rows { owner, now, own } in rows {
            if matches!(owner, Owner::Shared(_)) && !self.offered.world_is_theirs {
                continue;
            }
            for key in now.shown().map(thrum_controls::Spec::key) {
                // A window that shrinks by surprise is no way back.
                let stays = key.ends_with(".full_screen");
                if let Some(default) = own.value(key)
                    && now.value(key) != Some(default)
                    && !stays
                {
                    chosen.push((*owner, key.to_owned(), default));
                }
            }
        }
        if defaults_button(ui, !chosen.is_empty()) {
            for (owner, key, default) in chosen {
                self.change(owner, &key, default);
            }
        }
    }

    fn describe_controls(&self, ui: &mut Ui<'_>, catch: &mut Option<Catch>) {
        let rows = actions::rows(self.input);
        let looks: Vec<_> = rows.iter().filter(|row| row.field.turns()).collect();
        for look in &looks {
            let name = (looks.len() > 1).then_some(look.field.label);
            self.describe_look(ui, look, name);
        }
        if !self.has_buttons() {
            return;
        }
        if let Some(waiting) = catch {
            match waiting.take(self.input, self.seconds) {
                Caught::Waits => {}
                Caught::LetBe => *catch = None,
                Caught::Bound(device, source) => {
                    let field = rows.iter().find(|row| row.key == waiting.key);
                    if let Some(row) = field {
                        let mut remap = self.input.remap.borrow_mut();
                        let halves = self.seats.seating.halves();
                        remap.bind(row.key.clone(), &row.field, (device, source), halves);
                    }
                    *catch = None;
                }
            }
        }
        // As they are now, with what was pressed.
        let rows = actions::rows(self.input);
        if !looks.is_empty() && rows.iter().any(actions::Row::rebinds) {
            caption(ui, "Keys and buttons");
        }
        for row in rows.iter().filter(|row| row.rebinds()) {
            let waiting = catch.as_ref().filter(|catch| catch.key == row.key);
            let works = if let Some(catch) = waiting {
                Works::Waits {
                    asks: catch.asks(),
                    takes_mouse: catch.takes_mouse(),
                }
            } else {
                let clashes = row.clashes(&rows);
                let note =
                    (!clashes.is_empty()).then(|| format!("Shared with {}", clashes.join(", ")));
                Works::Binding(caps(&row.sources), note)
            };
            // Another action that is pressed meanwhile is the one that waits from then on.
            if ui.binding(row.field.label.to_owned(), &row.key, works) {
                *catch = Some(Catch::begin(row, self.seconds));
            }
        }
    }

    /// How fast a look turns and which way, under its name where the game has several.
    fn describe_look(&self, ui: &mut Ui<'_>, row: &actions::Row, name: Option<&str>) {
        let say = |what: &str| match name {
            Some(name) => format!("{name}, {}", what.to_lowercase()),
            None => what.to_owned(),
        };
        let remap = self.input.remap.borrow();
        let set = remap.look(&row.key).cloned();
        drop(remap);
        let (sensitivity, across, up) = set.as_ref().map_or((1.0, false, false), |look| {
            (look.sensitivity, look.invert_x, look.invert_y)
        });
        let change = |edit: &dyn Fn(&mut LookSetting)| {
            self.input.set_look(&row.key, row.field.bindings, edit);
        };
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a player's slider needs no more than an f32"
        )]
        let mut percent = (sensitivity * 100.0).round() as f32;
        if ui
            .slider(say("Sensitivity"), &mut percent, 10.0..=300.0)
            .step(5.0)
            .unit("%")
            .key((&row.key, "sensitivity"))
            .changed()
        {
            change(&|look| look.sensitivity = f64::from(percent) / 100.0);
        }
        let mut toggle = |what, field: &str, mut on: bool, set: fn(&mut LookSetting, bool)| {
            if ui
                .toggle(say(what), &mut on)
                .key((&row.key, field))
                .changed()
            {
                change(&|look| set(look, on));
            }
        };
        if row.field.aim.is_some() {
            toggle("Invert up and down", "up", up, |look, on| {
                look.invert_y = on;
            });
        }
        toggle("Invert left and right", "across", across, |look, on| {
            look.invert_x = on;
        });
    }
}

/// The caps of a row: what binds the action on the keys, then on the pad.
fn caps(sources: &[String]) -> Vec<Prompt> {
    let on = |device| {
        sources
            .iter()
            .filter(move |source| source_device(source) == Some(device))
            .filter_map(move |source| {
                Some(Prompt {
                    label: source_label(source)?,
                    device,
                    glyph: Glyph::of(Pad::parse(source)),
                    caption: None,
                })
            })
    };
    let mut caps: Vec<Prompt> = on(Device::Keys).chain(on(Device::Pad)).collect();
    if caps.is_empty() {
        // The player took its last one for another action's device.
        caps.push(Prompt {
            label: "None".to_owned(),
            device: Device::Keys,
            glyph: Glyph::Key,
            caption: None,
        });
    }
    caps
}

/// A line that says what the rows below it are.
fn caption(ui: &mut Ui<'_>, text: &str) {
    let small = Style::new().size(Size::Small).align(Align::Left);
    ui.text(text).style(small.alpha(0.72));
}

fn defaults_button(ui: &mut Ui<'_>, chosen: bool) -> bool {
    ui.button("Reset to defaults")
        .key("defaults")
        .enabled(chosen)
        .clicked()
}

impl Panel {
    /// Draw its controls in the order they were declared, and say what was changed.
    pub(super) fn draw(&self, ui: &mut Ui<'_>, enabled: bool) -> Vec<(String, SettingValue)> {
        use thrum_controls::Kind;
        let mut changes = Vec::new();
        for spec in self.shown() {
            let key = spec.key();
            let label = spec.label();
            let changed = match (self.value(key), spec.kind()) {
                (
                    Some(SettingValue::Number(mut value)),
                    Kind::Slider {
                        min,
                        max,
                        step,
                        display,
                    },
                ) => ui
                    .slider(label, &mut value, *min..=*max)
                    .step(*step)
                    .unit(display.unit())
                    .key(key)
                    .enabled(enabled)
                    .changed()
                    .then_some(SettingValue::Number(value)),
                (Some(SettingValue::Toggle(mut on)), Kind::Toggle) => ui
                    .toggle(label, &mut on)
                    .key(key)
                    .enabled(enabled)
                    .changed()
                    .then_some(SettingValue::Toggle(on)),
                (Some(SettingValue::Choice(at)), _) => {
                    let words = spec.choices().unwrap_or_default();
                    let to = ui.choose(label, key, words, at, enabled);
                    (to != at).then_some(SettingValue::Choice(to))
                }
                // A readout tells a maker something and gives a player nothing to change.
                _ => None,
            };
            changes.extend(changed.map(|value| (key.to_owned(), value)));
        }
        changes
    }
}

impl Ui<'_> {
    /// Draw a settings type: a row for each of its values in the order it declares them, and a way
    /// back to the defaults.
    ///
    /// The value can be one of the game's options, or any that a frame function holds.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Settings)]
    /// struct Subtitles {
    ///     #[toggle(default = true)] shown: bool,
    ///     #[slider(0.0..=1.0, default = 0.5)] backdrop: f32,
    /// }
    /// fn menu(mut ui: Ui, mut subtitles: Screen<Subtitles>) {
    ///     ui.modal("Subtitles", |ui| ui.settings(&mut *subtitles));
    /// }
    /// ```
    pub fn settings<T: SettingFields>(&mut self, value: &mut T) {
        let mut panel = Panel::default();
        let group = crate::names::type_name::<T>();
        let group = group.rsplit("::").next().unwrap_or(group).to_lowercase();
        let changed = value.declare(&group, &mut panel).and_then(|()| {
            for (key, to) in panel.draw(self, true) {
                value.set_field(split(&key)?.1, to)?;
            }
            Ok(())
        });
        if let Err(error) = changed {
            self.fail(error);
        }
        if defaults_button(self, *value != T::default()) {
            *value = T::default();
        }
    }
}

impl FrameArgument for Options<'_> {
    type Scratch = ();
    type Item<'a> = Options<'a>;

    fn screen() -> Option<MakeValue> {
        Some(standing())
    }

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Options<'a>> {
        Ok(Options::of(context))
    }
}

fn standing() -> MakeValue {
    (TypeId::of::<Standing>(), || {
        RefCell::new(Box::new(Standing::default()))
    })
}

/// Whether a frame function draws this player's options, which the game then registers.
pub(crate) fn is_used(callback: &super::FrameCallback) -> bool {
    callback.takes_screen(TypeId::of::<Standing>())
}

/// The options the engine itself offers a player, for a game that has a menu of them.
pub(crate) fn own_options() -> [Local; 2] {
    [
        Local::of::<Accessibility>(For::Player),
        Local::of::<PictureOptions>(For::Player),
    ]
}

/// Whether a key or a pad's button went down since the last picture.
fn pressed(input: &ScreenInput, key: Key, pad: Pad) -> bool {
    input.went_down(key) || input.pad_went_down(pad)
}
