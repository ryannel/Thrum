//! The pause of a scene, with the options behind it.

use super::{Level, Options, OptionsPart, Standing, pressed, standing};
use crate::{
    Key, Result,
    frame::{
        EventCursor, FrameCallback, FrameContext, FrameFunction, FrameShape,
        pad::{Device, Pad},
        seats::LocalSeats,
        ui::Ui,
    },
    rule::Function,
};

/// The menu a player opens with Escape or the pad's menu button, and on a phone with a button at
/// the top right. It holds the game while it is open, and offers the whole of the player's options:
/// sound, controls, picture, accessibility and the game's own.
///
/// ```
/// use thrum::prelude::*;
/// fn play(scene: &mut Scene) { scene.pause_menu(PauseMenu::new()); }
/// ```
///
/// A scene can add to it and leave parts of it out:
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Scene)] struct Title;
/// fn give_up(mut request: Request) { request.scene(Title); }
/// fn credits(mut ui: Ui) { ui.text("Made by two people and a dog"); }
/// fn play(scene: &mut Scene) {
///     scene.pause_menu(
///         PauseMenu::new()
///             .button("Give up", give_up)
///             .page("Credits", credits)
///             .without(OptionsPart::Picture),
///     );
///     scene.accepts::<Title>();
/// }
/// ```
#[derive(Default)]
#[must_use]
pub struct PauseMenu {
    without: Vec<OptionsPart>,
    pages: Vec<(String, FrameCallback)>,
    buttons: Vec<(String, FrameCallback)>,
}

/// One page of the options.
#[derive(Clone, Copy)]
enum Page {
    Part(OptionsPart),
    /// The maker's, by its place among theirs.
    Theirs(usize),
}

impl PauseMenu {
    /// The menu that a player expects, with everything this game and this device can offer.
    ///
    /// ```
    /// let _menu = thrum::PauseMenu::new();
    /// ```
    pub fn new() -> Self {
        Self::default()
    }

    /// Leave a part of the options out.
    ///
    /// ```
    /// let _menu = thrum::PauseMenu::new().without(thrum::OptionsPart::Controls);
    /// ```
    pub fn without(mut self, part: OptionsPart) -> Self {
        self.without.push(part);
        self
    }

    /// Add a page to the options, after the others. The function describes its rows to the `Ui` it
    /// takes, and runs while its page is open.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn credits(mut ui: Ui) { ui.text("Made by two people and a dog"); }
    /// let _menu = PauseMenu::new().page("Credits", credits);
    /// ```
    pub fn page<M>(
        mut self,
        name: impl Into<String>,
        page: impl FrameShape<Function<M>> + FrameFunction<M>,
    ) -> Self {
        self.pages.push((name.into(), page.compile()));
        self
    }

    /// Add a button to the pause, before the options. It closes the menu and runs the function once.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Scene)] struct Title;
    /// fn give_up(mut request: Request) { request.scene(Title); }
    /// let _menu = PauseMenu::new().button("Give up", give_up);
    /// ```
    pub fn button<M>(
        mut self,
        label: impl Into<String>,
        run: impl FrameShape<Function<M>> + FrameFunction<M>,
    ) -> Self {
        self.buttons.push((label.into(), run.compile()));
        self
    }

    pub(crate) fn compile(mut self) -> FrameCallback {
        let mut whole = FrameCallback::named("PauseMenu");
        whole.screens.push(standing());
        whole.is_menu = true;
        #[cfg(all(
            feature = "ui",
            any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
        ))]
        {
            whole.uses_ui = true;
        }
        for (_, part) in self.pages.iter_mut().chain(&mut self.buttons) {
            whole.screens.append(&mut part.screens);
            whole.columns.append(&mut part.columns);
            whole.needs.append(&mut part.needs);
            whole.capture.append(&mut part.capture);
            whole.touch.append(&mut part.touch);
            whole.actions.append(&mut part.actions);
            whole.reads_events |= part.reads_events;
        }
        whole.call = Box::new(move |context, cursor| self.draw(context, cursor));
        whole
    }

    fn draw(&mut self, context: &FrameContext<'_>, cursor: &mut EventCursor) -> Result {
        let options = Options::of(context);
        let mut ui = Ui::of(context);
        let mut standing = std::mem::take(&mut *options.standing());
        let run = self.show(&options, &mut ui, &mut standing, context, cursor);
        *options.standing() = standing;
        match run? {
            Some(button) => (self.buttons[button].1.call)(context, cursor),
            None => Ok(()),
        }
    }

    /// Draw what is open. Returns the maker's button that was pressed.
    fn show(
        &mut self,
        options: &Options<'_>,
        ui: &mut Ui<'_>,
        standing: &mut Standing,
        context: &FrameContext<'_>,
        cursor: &mut EventCursor,
    ) -> Result<Option<usize>> {
        let input = context.input;
        // Escape while the menu waits for a key only ends the wait.
        let toggled = pressed(input, Key::Escape, Pad::START) && standing.catch.is_none();
        let others = context.interface.borrow().others();
        match standing.open {
            None if !others => {
                let mut opens = toggled || input.let_go;
                // It is there with the other controls on the glass, before the first touch.
                if input.touch.visible && input.device != Device::Pad && !opens {
                    opens = ui.corner("Menu");
                }
                if opens {
                    *standing = Standing {
                        open: Some(Level::Pause),
                        ..Standing::default()
                    };
                }
            }
            Some(_) if toggled => {
                // Escape goes one step back, and the pad's menu button leaves at once.
                if input.pad_went_down(Pad::START) {
                    standing.close();
                } else {
                    standing.back();
                }
            }
            Some(_) if input.pad_went_down(Pad::EAST) && standing.catch.is_none() => {
                standing.back();
            }
            _ => {}
        }
        // What the player left has the focus again in the first picture that shows it.
        if standing.open != Some(Level::Options)
            && let Some(focus) = standing.returns.take()
        {
            options.interface.borrow_mut().focus = Some(focus);
        }
        match standing.open {
            None => Ok(None),
            Some(Level::Pause) => Ok(self.show_pause(options, ui, standing, context)),
            Some(Level::Options) => self
                .show_options(options, ui, standing, context, cursor)
                .map(|()| None),
        }
    }

    fn show_pause(
        &self,
        options: &Options<'_>,
        ui: &mut Ui<'_>,
        standing: &mut Standing,
        context: &FrameContext<'_>,
    ) -> Option<usize> {
        let mut run = None;
        ui.menu("Paused", |ui| {
            if ui.button("Resume").key("resume").clicked() {
                standing.close();
            }
            for (index, (label, _)) in self.buttons.iter().enumerate() {
                if ui.button(label.as_str()).key(("own", index)).clicked() {
                    run = Some(index);
                    standing.close();
                }
            }
            if !self.pages(options).is_empty() && ui.button("Options").key("options").clicked() {
                *standing = Standing {
                    open: Some(Level::Options),
                    from_pause: true,
                    focus: options.interface.borrow().focus,
                    ..Standing::default()
                };
            }
            for friend in LocalSeats::of(context).iter().skip(1) {
                let player = friend.player();
                let goes = format!("Player {} goes home", player.index() + 1);
                if ui.button(goes).key(("home", player.index())).clicked() {
                    friend.leave();
                }
            }
            if options.window.borrow().closes && ui.button("Quit").key("quit").clicked() {
                options.window.borrow_mut().leaves = true;
            }
        });
        run
    }

    /// The pages that have something to offer in this game and on this device.
    fn pages(&self, options: &Options<'_>) -> Vec<(String, Page)> {
        let parts = OptionsPart::ALL
            .into_iter()
            .filter(|part| !self.without.contains(part) && options.has(*part))
            .map(|part| (part.title().to_owned(), Page::Part(part)));
        let own = self.pages.iter().enumerate();
        let own = own.map(|(index, (name, _))| (name.clone(), Page::Theirs(index)));
        parts.chain(own).collect()
    }

    fn show_options(
        &mut self,
        options: &Options<'_>,
        ui: &mut Ui<'_>,
        standing: &mut Standing,
        context: &FrameContext<'_>,
        cursor: &mut EventCursor,
    ) -> Result {
        let pages = self.pages(options);
        let mut result = Ok(());
        ui.menu("Options", |ui| {
            let last = pages.len().saturating_sub(1);
            standing.page = standing.page.min(last);
            if pages.len() > 1 {
                let input = options.input;
                // While an action waits for its new button, these are an answer like any other.
                let turns = |pad| input.pad_went_down(pad) && standing.catch.is_none();
                let by_pad = match (turns(Pad::LEFT_SHOULDER), turns(Pad::RIGHT_SHOULDER)) {
                    (true, false) => standing.page.saturating_sub(1),
                    (false, true) => (standing.page + 1).min(last),
                    _ => standing.page,
                };
                let names = pages.iter().map(|(name, _)| name.clone()).collect();
                let to = ui.tabs(names, by_pad);
                if to != standing.page {
                    // A page turned from one of its rows, or by a pad's shoulders, begins at its
                    // first row. On the names themselves the focus stays.
                    let mut interface = options.interface.borrow_mut();
                    if to == by_pad || !interface.on_tabs() {
                        interface.focus = None;
                    }
                    standing.page = to;
                    standing.catch = None;
                }
            }
            let Some((_, page)) = pages.get(standing.page) else {
                return;
            };
            match *page {
                Page::Part(part) => options.describe(ui, part, standing),
                Page::Theirs(index) => {
                    let call = &mut self.pages[index].1.call;
                    // The page may take the options itself, and wait for a key in them.
                    *options.standing() = std::mem::take(standing);
                    result = ui.lend(1 + index as u64, || call(context, cursor));
                    *standing = std::mem::take(&mut *options.standing());
                }
            }
            ui.foot();
            if let Page::Part(part) = *page {
                options.put_back(ui, part);
            }
            if ui.button("Back").key("back").clicked() {
                standing.back();
            }
        });
        result
    }
}

impl Standing {
    /// Go back to what the options were opened from.
    fn back(&mut self) {
        if self.open == Some(Level::Options) && self.from_pause {
            *self = Self {
                open: Some(Level::Pause),
                returns: self.focus,
                ..Self::default()
            };
        } else {
            self.close();
        }
    }

    fn close(&mut self) {
        *self = Self {
            returns: self.focus.filter(|_| !self.from_pause),
            ..Self::default()
        };
    }
}
