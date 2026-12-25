//! A player's hands on a running game's screen, for a tool: what `TestScreen` does in a test.
//!
//! A request passes through the pictures a player's own press would. It waits for a submitted
//! picture, presses, waits for the picture whose frame functions read the press, lets the ticks
//! pass, lets go, and answers with the screen that came of it. The host calls
//! [`TestGame::work_hands`] once a frame; a game without a host runs the whole request at once.
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

use super::{Error, MOST_TICKS, Result, TestGame};
use crate::{
    __derive::PadReading,
    Key, Pad,
    frame::{
        pad::{Device, PadId, PadIntent},
        ui::{Control, Element, Group, Kind, Place, Rank, TestTarget, Thing, Works},
    },
    game::{
        screen_events::{Contact, ScreenEvent as Raw},
        seating::{At, Person, Told},
    },
};

/// The most pictures an act may wait for the game to take in what it asked for.
const SETTLING: u32 = 6;

/// What a request does to the screen. An empty one reads it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Hand {
    click: Option<String>,
    choose: Option<String>,
    key: Vec<String>,
    pad: Vec<String>,
    /// Which of the tool's pads, where more than one person may play. The first is 1.
    with_pad: Option<u32>,
    left_stick: Option<[f32; 2]>,
    right_stick: Option<[f32; 2]>,
    /// How far the left and the right one are pulled.
    triggers: Option<[f32; 2]>,
    pointer: Option<[f64; 2]>,
    ticks: Option<u32>,
}

/// One request on its way through the pictures.
pub(crate) struct Hands {
    id: u64,
    downs: Vec<Raw>,
    ups: Vec<Raw>,
    asked: u32,
    stage: Stage,
    /// A picture was submitted since the stage began.
    shown: bool,
    /// The tool holds the clock, so the ticks are run here.
    held: bool,
    from: u64,
    pressed: Vec<Value>,
    /// Which of the tool's pads it works.
    pad: PadId,
}

#[derive(Clone, Copy)]
enum Stage {
    Press,
    Pass { until: Option<Duration> },
    Settle(u32),
}

impl Hands {
    /// A picture whose frame functions could read the last press has reached the screen.
    pub(crate) const fn picture_shown(&mut self) {
        self.shown = true;
    }
}

/// What is drawn at a place of the interface.
#[derive(Clone, Copy)]
#[cfg_attr(
    not(all(feature = "play", feature = "ui")),
    allow(dead_code, reason = "only a laid-out interface has places")
)]
pub(in crate::game) enum Spot {
    /// The control with this identity.
    Control(u64),
    /// An element of a group, by their indices.
    Element(usize, usize),
}

/// Where the events land: the interface as a host has laid it out, or a screen without one.
pub(in crate::game) trait Fingers {
    /// Offer one event, and say what a press did.
    fn offer(&mut self, game: &mut TestGame, event: &Raw) -> Result<Option<Value>>;
    /// Work a menu with a pad's control.
    fn work(&mut self, game: &mut TestGame, intent: PadIntent, down: bool) {
        crate::game::seating::hands::bare(game, intent, down);
    }
    /// Where the last picture shows this, as left, top, width and height in its pixels.
    fn place(&self, _: Spot) -> Option<[f64; 4]> {
        None
    }
    /// The control that Enter or the pad's south button works.
    fn focus(&self, game: &TestGame) -> Option<u64> {
        game.screen.interface.borrow().focus
    }
    /// The picture's size in pixels.
    fn extent(&self) -> Option<[u32; 2]> {
        None
    }
}

/// The screen of a game whose interface nobody has laid out.
pub(in crate::game) struct Bare;

impl Fingers for Bare {
    fn offer(&mut self, game: &mut TestGame, event: &Raw) -> Result<Option<Value>> {
        bare(game, event).map(|()| None)
    }
}

/// Offer an event to a screen that has no laid-out interface.
fn bare(game: &mut TestGame, event: &Raw) -> Result {
    match event {
        Raw::Key(name, down) => game.screen_key(key(name)?, *down),
        Raw::Pad { .. } => game.screen_pad(event.pad_reading().expect("a pad event")),
        Raw::Hover(at) => game.screen.input.pointer(point(*at), 0.0),
        Raw::Down(Contact::Pointer(button), at) => {
            game.screen.input.pointer(point(*at), 0.0);
            game.screen_key(MOUSE[usize::from(*button)], true);
        }
        Raw::Up(Contact::Pointer(button), _) => {
            game.screen_key(MOUSE[usize::from(*button)], false);
        }
        Raw::ClickLabel(label) => game.screen().click(label)?,
        Raw::ChooseKey(name) => game.screen().choose_named(name)?,
        Raw::SetValue(label, value) => game.screen().set(label, value)?,
        _ => {}
    }
    Ok(())
}

const MOUSE: [Key; 3] = [Key::MouseLeft, Key::MouseRight, Key::MouseMiddle];

#[expect(clippy::cast_possible_truncation, reason = "picture pixels fit an f32")]
fn point(at: [f64; 2]) -> [f32; 2] {
    at.map(|axis| axis as f32)
}

fn key(name: &str) -> Result<Key> {
    // `Escape`, `escape` and `ESCAPE` are one key to somebody who has not read the list.
    let known: Vec<_> = (0..Key::COUNT)
        .filter_map(Key::from_index)
        .map(|key| (key, format!("{key:?}")))
        .collect();
    // And so are the names that other keyboards and engines print.
    let lower = name.to_ascii_lowercase();
    let meant = match lower.as_str() {
        "esc" => "escape",
        "return" => "enter",
        other => other.strip_prefix("arrow").unwrap_or(other),
    };
    let found = known
        .iter()
        .find(|(_, known)| known.eq_ignore_ascii_case(meant));
    Key::named(name)
        .or(found.map(|(key, _)| *key))
        .ok_or_else(|| {
            crate::error::unknown_name("key", name, known.iter().map(|(_, name)| name.as_str()))
        })
}

fn button(name: &str) -> Result<Pad> {
    let buttons = crate::frame::pad::BUTTONS;
    let asked = name.trim().replace([' ', '-'], "_");
    let found = buttons
        .into_iter()
        .find(|pad| pad.name().eq_ignore_ascii_case(&asked));
    found.ok_or_else(|| {
        let names = buttons.map(Pad::name).join(", ");
        Error::invalid(
            name,
            format!("no pad button by that name. They are {names}"),
        )
    })
}

impl Hand {
    /// The presses this makes, and the releases that end them.
    fn events(self, pad: PadReading, at: [f64; 2]) -> Result<(Vec<Raw>, Vec<Raw>)> {
        let (mut downs, mut ups) = (Vec::new(), Vec::new());
        if let Some(at) = self.pointer {
            downs.push(Raw::Hover(at));
        }
        let at = self.pointer.unwrap_or(at);
        for name in &self.key {
            let key = key(name)?;
            if let Some(button) = MOUSE.iter().position(|mouse| *mouse == key) {
                let mouse = Contact::Pointer(u16::try_from(button).expect("three buttons"));
                downs.push(Raw::Down(mouse, at));
                ups.push(Raw::Up(mouse, Some(at)));
            } else {
                downs.push(Raw::Key(format!("{key:?}"), true));
                ups.push(Raw::Key(format!("{key:?}"), false));
            }
        }
        let sticks = [(0, self.left_stick), (2, self.right_stick)];
        if !self.pad.is_empty()
            || sticks.iter().any(|(_, stick)| stick.is_some())
            || self.triggers.is_some()
        {
            let idle = PadReading {
                connected: true,
                ..PadReading::default()
            };
            let mut reading = idle;
            for name in &self.pad {
                let button = button(name)?;
                if let Some(axis) = button.axis() {
                    reading.axes[axis] = 1.0;
                }
                reading.set(button.button().expect("a listed button"), true);
            }
            for (axis, stick) in sticks {
                if let Some([x, y]) = stick {
                    reading.axes[axis] = x.clamp(-1.0, 1.0);
                    reading.axes[axis + 1] = y.clamp(-1.0, 1.0);
                }
            }
            if let Some(pulled) = self.triggers {
                reading.axes[4..].copy_from_slice(&pulled.map(|pull| pull.clamp(0.0, 1.0)));
            }
            if !pad.connected {
                downs.push(raw_pad(idle));
            }
            downs.push(raw_pad(reading));
            ups.push(raw_pad(idle));
        }
        // Last, so that a click made with the pointer or a key held is made with them held.
        if let Some(label) = self.click {
            downs.push(Raw::ClickLabel(label));
        }
        if let Some(name) = self.choose {
            downs.push(Raw::ChooseKey(name));
        }
        ups.reverse();
        Ok((downs, ups))
    }
}

const fn raw_pad(reading: PadReading) -> Raw {
    Raw::Pad {
        connected: reading.connected,
        buttons: reading.buttons,
        axes: reading.axes,
    }
}

/// One of a tool's pads, which count from 1.
const fn tool_pad(number: u32) -> PadId {
    PadId::new(PadId::PRETENDED + number as u64)
}

impl TestGame {
    /// Whether the game itself is paused, as its player sees it.
    fn own_pause(&self) -> bool {
        let pause = self.authority.state.pause.as_ref();
        pause.is_some_and(|pause| pause.shown(self.screen.tool_hold).is_some())
    }

    /// Take a press as the player's own. A tool's hold is nothing the player sees, so a press under
    /// it is play.
    pub(in crate::game) fn pressed_by_player<T>(
        &mut self,
        press: impl FnOnce(&mut Self) -> T,
    ) -> T {
        if self.screen.tool_hold.is_none() {
            return press(self);
        }
        let paused = !self.screen.input.accepts_play_presses();
        self.screen.input.paused(self.own_pause());
        let done = press(self);
        self.screen.input.paused(paused);
        done
    }

    /// Whether a tool's request moves the clock itself, so that the host leaves it alone.
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(in crate::game) fn hands_step(&self) -> bool {
        let link = self.dev_link.as_ref();
        link.and_then(|link| link.hands.as_ref())
            .is_some_and(|hands| hands.held)
    }

    /// The pads of this machine and those a tool plugged in. Where one person plays, the tool's is
    /// the only one while its request runs, and after that until the machine has one of its own.
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(in crate::game) fn with_tool_pads(
        &self,
        mut pads: Vec<(PadId, PadReading)>,
    ) -> Vec<(PadId, PadReading)> {
        if let Some(link) = &self.dev_link
            && let Some(reading) = link.pad
            && (link.hands.is_some() || pads.is_empty())
        {
            return vec![(tool_pad(1), reading)];
        }
        pads.extend(&self.pretended);
        pads
    }

    /// Let one tick pass while a tool holds the clock, as it would for a player: the game's own
    /// pause holds the world, and admits what the screen asked for.
    fn player_tick(&mut self) -> Result {
        self.go_on_from_the_end()?;
        let asks = !self.inputs.pause.is_empty();
        if !asks && !self.own_pause() {
            self.inputs.time_step = self.authority.state.paused();
            self.step()?;
        } else if asks || self.screen_waits() {
            self.step()?;
            self.pass_screen_time()?;
        } else {
            self.pass_screen_time()?;
        }
        self.keep_tool_hold()
    }

    /// Hold the clock for a tool that asked for it. Entering a scene ends every pause, and closing
    /// a modal ends its own, but neither lets go of what a tool holds.
    pub(in crate::game) fn keep_tool_hold(&mut self) -> Result {
        #[cfg(feature = "multiplayer")]
        if !matches!(self.dev_access, super::Access::Solo) {
            self.screen.tool_hold = None;
        }
        let switch = self.authority.state.pause.as_ref();
        // What a recording commits is all it commits.
        let replays = self.playback.is_some() || self.replay_finished;
        if replays
            || self.screen.tool_hold.is_none()
            || switch.is_some_and(|pause| pause.by.is_some())
        {
            return Ok(());
        }
        if !self.authority.state.paused() {
            self.screen.tool_hold = Some(false);
        }
        self.pause();
        self.step()
    }

    /// Move the screen of a held game on by a tick's time, though no tick was run.
    #[cfg_attr(
        not(feature = "play"),
        expect(
            clippy::unused_self,
            clippy::unnecessary_wraps,
            reason = "nothing draws this screen"
        )
    )]
    fn pass_screen_time(&mut self) -> Result {
        #[cfg(feature = "play")]
        if self.hosted {
            self.finish_unseen_tick()?;
            let tick = self.tick_seconds();
            if let Some(link) = &mut self.dev_link {
                link.pending_screen_dt = tick;
            }
        }
        Ok(())
    }

    fn tick_seconds(&self) -> f32 {
        crate::Num::ratio(1, u64::from(self.authority.program.rate())).float()
    }

    /// Take a tool's request to work or read the screen.
    pub(super) fn ask_hands(&mut self, id: u64, hand: Hand) -> Result<Option<Value>> {
        let ticks = hand.ticks.unwrap_or(1);
        let reads = hand.ticks.is_none()
            && hand.click.is_none()
            && hand.choose.is_none()
            && hand.key.is_empty()
            && hand.pad.is_empty()
            && hand.left_stick.is_none()
            && hand.right_stick.is_none()
            && hand.triggers.is_none()
            && hand.pointer.is_none();
        if ticks > MOST_TICKS {
            return Err(Error::invalid(
                "dev screen",
                format!("hold for at most {MOST_TICKS} ticks at a time"),
            ));
        }
        let link = self.dev_link.as_ref().expect("attached tool");
        if link.hands.is_some() {
            return Err(Error::invalid(
                "dev screen",
                "wait for the answer to the last screen request",
            ));
        }
        let rest = self.screen.input.position.map(f64::from);
        let number = hand.with_pad.unwrap_or(1);
        if number == 0 || number > 1 && !self.seats_several() {
            return Err(Error::invalid(
                "dev screen",
                "with_pad counts from 1, and only a game that seats several people at one machine \
                 has a second",
            ));
        }
        let pad = tool_pad(number);
        let raw = if self.seats_several() {
            let known = self.pretended.iter().find(|(id, _)| *id == pad);
            known.map_or_else(PadReading::default, |(_, reading)| *reading)
        } else {
            self.screen.input.pad.raw
        };
        let (downs, ups) = hand.events(raw, rest)?;
        let ticks = if reads { 0 } else { ticks };
        let hands = Hands {
            id,
            downs,
            ups,
            asked: ticks,
            stage: Stage::Press,
            shown: false,
            // Nobody but this request moves a game without a host.
            held: self.screen.tool_hold.is_some() || !self.hosted,
            from: self.game_tick(),
            pressed: Vec::new(),
            pad,
        };
        self.dev_link.as_mut().expect("attached tool").hands = Some(Box::new(hands));
        if self.hosted {
            return Ok(None);
        }
        // Nobody draws this game, so its pictures are made here.
        let frame = crate::seconds(f64::from(self.tick_seconds()));
        loop {
            self.screen().advance(frame)?;
            if let Some(hands) = &mut self.dev_link.as_mut().expect("attached tool").hands {
                hands.picture_shown();
            }
            if let Some(answer) = self.pass_hands(&mut Bare, Duration::ZERO)? {
                return Ok(Some(answer));
            }
        }
    }

    fn game_tick(&self) -> u64 {
        self.authority.state.tick_number(self.runtime.tick())
    }

    /// Take a request one picture further, and answer it when it is done.
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(in crate::game) fn work_hands(&mut self, fingers: &mut dyn Fingers, now: Duration) {
        let Some(id) = self
            .dev_link
            .as_ref()
            .and_then(|link| link.hands.as_ref())
            .map(|hands| hands.id)
        else {
            return;
        };
        match self.pass_hands(fingers, now) {
            Ok(None) => {}
            Ok(Some(answer)) => self.dev_answer(id, Ok(answer)),
            Err(error) => self.dev_answer(id, Err(error)),
        }
    }

    /// The next part of the request, whose answer comes with its last.
    fn pass_hands(&mut self, fingers: &mut dyn Fingers, now: Duration) -> Result<Option<Value>> {
        let link = self.dev_link.as_mut().expect("attached tool");
        let Some(mut hands) = link.hands.take_if(|hands| hands.shown) else {
            return Ok(None);
        };
        match self.pass_stage(&mut hands, fingers, now) {
            Ok(true) => {
                let mut answer = self.screen_value(fingers);
                answer["ticks"] = (self.game_tick().saturating_sub(hands.from)).into();
                if hands.asked != 0 {
                    answer["pressed"] = hands.pressed.into();
                }
                Ok(Some(answer))
            }
            Ok(false) => {
                self.dev_link.as_mut().expect("attached tool").hands = Some(hands);
                Ok(None)
            }
            Err(error) => {
                for event in std::mem::take(&mut hands.ups) {
                    let _released = self.offer_named(event, hands.pad, fingers);
                }
                Err(error)
            }
        }
    }

    fn pass_stage(
        &mut self,
        hands: &mut Hands,
        fingers: &mut dyn Fingers,
        now: Duration,
    ) -> Result<bool> {
        match hands.stage {
            Stage::Press => {
                if hands.asked == 0 {
                    return Ok(true);
                }
                let pad = hands.pad;
                self.pressed_by_player(|game| {
                    let mut downs = std::mem::take(&mut hands.downs).into_iter();
                    downs.try_for_each(|event| {
                        let row = game.offer_named(event, pad, fingers)?;
                        hands.pressed.extend(row);
                        Ok::<_, Error>(())
                    })
                })?;
                hands.stage = Stage::Pass { until: None };
            }
            Stage::Pass { until } if !hands.held => {
                let rate = f64::from(self.authority.program.rate());
                let until =
                    until.unwrap_or(now + Duration::from_secs_f64(f64::from(hands.asked) / rate));
                if now < until {
                    hands.stage = Stage::Pass { until: Some(until) };
                    return Ok(false);
                }
                self.let_go(hands, fingers)?;
            }
            Stage::Pass { .. } => {
                for _ in 0..hands.asked {
                    self.player_tick()?;
                }
                self.let_go(hands, fingers)?;
            }
            Stage::Settle(rounds) => {
                let waits = !self.inputs.pause.is_empty() || self.screen_waits();
                // The first picture's frame functions read the release after they described the
                // screen as it was. The next shows what they made of it.
                if rounds >= SETTLING || (rounds > 0 && !waits) {
                    return Ok(true);
                }
                if waits && hands.held {
                    self.player_tick()?;
                }
                hands.stage = Stage::Settle(rounds + 1);
            }
        }
        hands.shown = false;
        Ok(false)
    }

    /// Offer one press, by the words on the screen where it names a control.
    fn offer_named(
        &mut self,
        mut event: Raw,
        pad: PadId,
        fingers: &mut dyn Fingers,
    ) -> Result<Option<Value>> {
        let interface = self.screen.interface.borrow();
        // `Music=40%` chooses a value for the control of that name.
        if let Raw::ChooseKey(name) = &event
            && let Some((label, value)) = name.split_once('=')
            && let target = TestTarget::Label(label.trim())
            && let mut named = interface
                .controls()
                .filter(|control| target.matches(control))
            && named.any(|control| control.works.holds_value())
        {
            event = Raw::SetValue(label.trim().to_owned(), value.trim().to_owned());
        }
        let known = match &mut event {
            Raw::ClickLabel(label) | Raw::SetValue(label, _) => {
                let target = TestTarget::Label(label.as_str());
                let alike = |control: &&Control| target.matches(control);
                let count = interface.controls().filter(alike).count();
                if count > 1 {
                    let why = format!(
                        "{count} controls have that name. Click one by a point in the `at` of its \
                         row, with `pointer` and a `key` of MouseLeft"
                    );
                    return Err(Error::invalid(label.clone(), why));
                }
                count == 1
            }
            Raw::ChooseKey(name) => {
                let named = |control: &&Control| {
                    key_name(control).as_ref() == Some(name)
                        || control.choice_key.as_ref() == Some(name)
                };
                let card = interface.controls().find(named);
                if let Some(raw) = card.and_then(|card| card.choice_key.clone()) {
                    *name = raw;
                }
                card.is_some()
            }
            _ => true,
        };
        if !known {
            let (kind, name, target) = match event {
                Raw::ClickLabel(name) | Raw::SetValue(name, _) => {
                    ("control", name.clone(), TestTarget::Label(name))
                }
                Raw::ChooseKey(name) => {
                    let key = crate::frame::ui::key_id(&name);
                    ("card", name.clone(), TestTarget::Key(name, key))
                }
                _ => unreachable!("only a control has a name"),
            };
            // The interface says when a modal is in the way. Otherwise list what is there.
            if interface.blocked(&target) {
                target.resolve(&interface, None)?;
            }
            let names: Vec<_> = interface
                .controls()
                .flat_map(|control| match (kind, &control.works) {
                    ("card", works) if works.holds_value() => {
                        vec![format!("{}=…", control.label)]
                    }
                    ("card", _) => key_name(control).into_iter().collect(),
                    (_, Works::Tabs(names, _)) => names.clone(),
                    _ => vec![control.label.clone()],
                })
                .collect();
            let there = if names.is_empty() {
                format!("no {kind}s")
            } else {
                names.join(", ")
            };
            let why = format!("no {kind} by that name. The screen has {there}");
            return Err(Error::invalid(name, why));
        }
        drop(interface);
        if let Some(reading) = event.pad_reading() {
            if self.seats_several() {
                return Ok(self.offer_pad(pad, reading, fingers));
            }
            self.dev_link.as_mut().expect("attached tool").pad = Some(reading);
        }
        fingers.offer(self, &event)
    }

    fn let_go(&mut self, hands: &mut Hands, fingers: &mut dyn Fingers) -> Result {
        for event in std::mem::take(&mut hands.ups) {
            // A control under the pointer acts on the release, which then says what the press did.
            if let Some(row) = self.offer_named(event, hands.pad, fingers)?
                && let Some(press) = hands
                    .pressed
                    .iter_mut()
                    .find(|press| press["press"] == row["press"])
            {
                *press = row;
            }
        }
        hands.stage = Stage::Settle(0);
        Ok(())
    }

    /// Press one of a tool's pads where several people may play, and say what that did at the seats.
    fn offer_pad(
        &mut self,
        pad: PadId,
        reading: PadReading,
        fingers: &mut dyn Fingers,
    ) -> Option<Value> {
        let told = self.press_pad(pad, reading, &mut |game, intent, down| {
            fingers.work(game, intent, down);
        });
        if reading.buttons == 0 && !reading.pushed() {
            return None;
        }
        let seating = &self.screen.seats.seating;
        let did = match told.last() {
            Some(Told::Ask(_)) => "asked_to_join",
            Some(Told::Join(_)) => "joined",
            Some(Told::Back(_)) => "came_back",
            _ if seating.asking().is_some_and(|ask| ask.pad == pad) => "waits_for_an_answer",
            _ => "passed_to_game",
        };
        let mut row = json!({"press": "pad", "did": did});
        let holder = |one: &&Person| one.at == At::Pad(pad);
        if let Some(person) = seating.people().iter().find(holder) {
            row["player"] = person.player.index().into();
        }
        Some(row)
    }

    /// What the screen says: each text and control with its words, its state and its place.
    fn screen_value(&self, fingers: &dyn Fingers) -> Value {
        let interface = self.screen.interface.borrow();
        let focus = fingers.focus(self);
        let modal = interface.modal();
        let mut rows = Vec::new();
        // As they are painted: a modal over everything else.
        for over in [false, true] {
            for (index, group) in interface.submitted.iter().enumerate() {
                if group.exclusive() == over {
                    rows.extend(group_rows(group, index, focus, modal && !over, fingers));
                }
            }
        }
        let mut value = json!({
            "scene": self.authority.program.dev_place(self.authority.state.scene, self.authority.state.phase),
            "modal": interface.modal_title(),
            "paused": self.own_pause(),
            "size": fingers.extent(),
            "rows": rows,
        });
        if self.seats_several() {
            let people = self.screen.seats.seating.people().iter();
            value["here"] = people
                .map(|person| {
                    let device = match person.at {
                        _ if person.without.is_some() => "needs a pad",
                        At::Nothing => "none yet",
                        At::Keys => "keys",
                        At::Pad(_) => "pad",
                    };
                    json!({"player": person.player.index(), "device": device})
                })
                .collect();
        }
        value
    }
}

/// The rows of one group. `under` says that a modal is over it, so that its controls do nothing.
fn group_rows<'a>(
    group: &'a Group,
    index: usize,
    focus: Option<u64>,
    under: bool,
    fingers: &'a dyn Fingers,
) -> impl Iterator<Item = Value> + 'a {
    let place = match group.place {
        Place::TopLeft => "top left",
        Place::TopCenter => "top center",
        Place::TopRight => "top right",
        Place::Left => "left",
        Place::Center => "center",
        Place::Right => "right",
        Place::BottomLeft => "bottom left",
        Place::BottomCenter => "bottom center",
        Place::BottomRight => "bottom right",
        Place::Modal => "modal",
        Place::Page => "page",
        Place::Cover => "loading",
        Place::Free if group.over_play => "over the modal",
        Place::Free => "its own place",
        Place::Over => "over a thing",
    };
    let over = group.over.map(|over| match over.thing {
        Thing::Entity(entity) => format!("{entity:?}"),
        Thing::Spot(spot) => format!("{spot:?}"),
        Thing::Flat(place) => format!("{place:?}"),
    });
    group
        .elements
        .iter()
        .enumerate()
        .filter_map(move |(element, value)| {
            let mut spot = Spot::Element(index, element);
            let mut row = match value {
                Element::Text(words, Rank::Text, _) => json!({"text": words.text}),
                Element::Text(words, ..) => json!({"title": words.text}),
                Element::Bar(bar) if bar.words.is_empty() => json!({"bar": bar.fraction}),
                Element::Bar(bar) => json!({"bar": bar.fraction, "called": bar.words}),
                Element::Image(picture) if picture.words.is_empty() => return None,
                Element::Image(picture) => json!({"picture": picture.words}),
                Element::Open(nest) => match nest.kind {
                    Kind::Map(chart) => {
                        json!({"map": {"middle": chart.middle, "across": chart.across}})
                    }
                    _ => return None,
                },
                Element::Mark(mark) if !mark.words.is_empty() => {
                    json!({"on the map": mark.words, "place": mark.at})
                }
                Element::Mark(_) | Element::Close | Element::Space => return None,
                Element::Prompt(prompt) => {
                    let device = match prompt.device {
                        Device::Keys => "keys",
                        Device::Pad => "pad",
                        Device::Touch => "touch",
                    };
                    json!({"prompt": prompt.label, "caption": prompt.caption, "device": device})
                }
                Element::Control(control) => {
                    spot = Spot::Control(control.id);
                    let mut row = json!({"enabled": control.enabled && !under});
                    match &control.works {
                        Works::Slot(cell) => {
                            row["slot"] = json!(control.label);
                            if cell.selected {
                                row["selected"] = true.into();
                            }
                            if cell.cooling > 0.0 {
                                row["cooling"] = json!(cell.cooling);
                            }
                            if let Some(prompt) = &cell.prompt {
                                row["prompt"] = json!(prompt.label);
                            }
                        }
                        Works::Tile => row["tile"] = json!(control.label),
                        Works::Field(written) => {
                            row["field"] = json!(control.label);
                            row["letters at most"] = json!(written.most);
                            if written.caret.is_some() {
                                row["typing"] = true.into();
                            }
                        }
                        Works::Press => {
                            let kind = if control.detail.is_some() {
                                "card"
                            } else {
                                "button"
                            };
                            row[kind] = json!(control.label);
                            if let Some(detail) = &control.detail {
                                row["detail"] = json!(detail);
                            }
                        }
                        Works::Slider(_) => row["slider"] = json!(control.label),
                        Works::Toggle(_) => row["toggle"] = json!(control.label),
                        Works::Choice(options, _) => {
                            row["choice"] = json!(control.label);
                            row["of"] = json!(options);
                        }
                        Works::Tabs(names, _) => row["pages"] = json!(names),
                        Works::Binding(_, note) => {
                            row["keys of"] = json!(control.label);
                            if let Some(note) = note {
                                row["note"] = json!(note);
                            }
                        }
                        Works::Waits { asks, .. } => {
                            row["keys of"] = json!(control.label);
                            row["note"] = json!(asks);
                        }
                    }
                    if let Some(value) = control.works.shown() {
                        row["value"] = value.into();
                    }
                    if let Some(name) = key_name(control) {
                        row["key"] = name.into();
                    }
                    if focus == Some(control.id) {
                        row["focused"] = true.into();
                    }
                    row
                }
            };
            row["in"] = place.into();
            if let Some(over) = &over {
                row["over"] = json!(over);
            }
            if let Some(at) = fingers.place(spot) {
                row["at"] = json!(at.map(f64::round));
            }
            Some(row)
        })
}

/// A card's key as a person writes it: a text without its quotes.
fn key_name(control: &Control) -> Option<String> {
    let name = control.choice_key.as_ref()?;
    Some(serde_json::from_str::<String>(name).unwrap_or_else(|_| name.clone()))
}
