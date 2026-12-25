//! Observations alongside admitted inputs. Never part of the authority, history or packet.
use super::TestGame;
use crate::__derive::PadReading;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Observation {
    pub time: f64,
    /// Whose device it was, by their place at the machine. The window's own is 0.
    #[serde(default, skip_serializing_if = "is_first")]
    pub place: usize,
    pub event: ScreenEvent,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde lends the field it asks about"
)]
const fn is_first(place: &usize) -> bool {
    *place == 0
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub(super) enum Contact {
    Pointer(u16),
    Touch(u64),
}

/// The layout uses whole pixels per point and point-space safe insets.
/// Keep these optional, alongside the draw that used them, so a replay
/// segment can start without the previous window's resize notification.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub(super) struct Layout {
    pub scale: u32,
    pub insets: [f32; 4],
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(super) enum ScreenEvent {
    Key(String, bool),
    Pad {
        connected: bool,
        buttons: u16,
        axes: [f32; 6],
    },
    Down(Contact, [f64; 2]),
    Move(Contact, [f64; 2]),
    Up(Contact, Option<[f64; 2]>),
    Cancel(Contact),
    Hover([f64; 2]),
    Scroll([f64; 2], [f64; 2]),
    /// Two fingers on a trackpad, with the pointer here, moved apart to so many times as far.
    Pinch([f64; 2], f64),
    Motion([f32; 2]),
    Captured(bool),
    Interrupted,
    // Older development recordings stored a host-sized control hash.
    Activate(u64),
    ClickLabel(String),
    ChooseKey(String),
    /// A control given a value by its label and the words for it.
    SetValue(String, String),
    /// Letters from a keyboard, for the field the player writes in.
    Typed(String),
    Viewport([f32; 2], [f32; 4]),
    Draw {
        dt: f32,
        alpha: Option<f32>,
        viewport: Option<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layout: Option<Layout>,
    },
    Submit,
    SubmitInterface,
    // Only the source of a frame's effects. The values themselves live
    // in the original admitted inputs and are never admitted from here.
    Queued {
        command: Option<usize>,
        replies: std::ops::Range<usize>,
        scene: bool,
        /// A switch request from `Pause`.
        pause: Option<bool>,
        /// A modal hold request.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hold: Option<bool>,
    },
}

#[cfg(feature = "dev")]
impl ScreenEvent {
    pub(super) fn pad_reading(&self) -> Option<PadReading> {
        if let Self::Pad {
            connected,
            buttons,
            axes,
        } = *self
        {
            Some(PadReading {
                connected,
                buttons,
                axes,
            })
        } else {
            None
        }
    }
}

pub(super) struct Queues {
    empty: bool,
    replies: usize,
    scene_pending: bool,
}

impl TestGame {
    pub(super) fn queues_before_frame(&mut self) -> Option<Queues> {
        self.recording.as_ref()?;
        Some(Queues {
            empty: self.screen.outbox.get_mut().is_empty(),
            replies: self.screen.replies.get_mut().len(),
            scene_pending: self.screen.requested_scene.get_mut().is_some(),
        })
    }

    pub(super) fn observe_frame_outputs(&mut self, before: &Queues, pause: Option<bool>) {
        let command = if before.empty {
            self.screen
                .outbox
                .get_mut()
                .front()
                .map(|message| message.player.seat())
        } else {
            None
        };
        let scene = !before.scene_pending && self.screen.requested_scene.get_mut().is_some();
        let replies = before.replies..self.screen.replies.get_mut().len();
        if command.is_some() || scene || !replies.is_empty() || pause.is_some() {
            self.observe_input(|| ScreenEvent::Queued {
                command,
                replies,
                scene,
                pause,
                hold: None,
            });
        }
    }

    pub(super) fn observe_input(&mut self, event: impl FnOnce() -> ScreenEvent) {
        self.observe_input_at(0, event);
    }

    /// Keep an event of the device of one person at this machine.
    pub(super) fn observe_input_at(&mut self, place: usize, event: impl FnOnce() -> ScreenEvent) {
        if self.recording.is_some() {
            let time = f64::from(self.screen.seconds);
            #[cfg(all(
                feature = "play",
                any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
            ))]
            let time = if self.hosted {
                self.screen.observed.as_secs_f64()
            } else {
                time
            };
            #[cfg(feature = "dev")]
            if self.trace_live.is_some()
                && self.screen_events.len() >= super::recording::live::MAX_PENDING
            {
                self.screen_events
                    .drain(..super::recording::live::MAX_PENDING / 2);
            }
            self.screen_events.push(Observation {
                time,
                place,
                event: event(),
            });
        }
    }

    /// Paint already holds the display lock. The only possible event
    /// between the sampled draw and its paint is the frame's queued effects.
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(super) fn observe_layout(&mut self, measured: Layout) {
        let draw = self
            .screen_events
            .iter_mut()
            .rev()
            .map(|entry| &mut entry.event)
            .find(|event| !matches!(event, ScreenEvent::Queued { .. }));
        if let Some(ScreenEvent::Draw { layout, .. }) = draw {
            *layout = Some(measured);
        }
    }

    pub(super) fn observe_pad(&mut self, place: usize, reading: PadReading) {
        if self.screen.input.at(place).pad.raw != reading {
            self.observe_input_at(place, || ScreenEvent::Pad {
                connected: reading.connected,
                buttons: reading.buttons,
                axes: reading.axes,
            });
        }
    }
}

#[cfg(all(
    feature = "ui",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
impl ScreenEvent {
    pub(super) fn from_interface(
        event: &thrum_ui::Event<thrum_app::KeyCode>,
        key: impl Fn(thrum_app::KeyCode) -> Option<crate::Key>,
    ) -> Option<Self> {
        use thrum_ui::{Contact as C, Event as E};
        let spatial = |contact: &C<_>| match contact {
            C::Pointer(id) => Some(Contact::Pointer(*id)),
            C::Touch(id) => Some(Contact::Touch(*id)),
            C::Key(_) => None,
        };
        Some(match event {
            E::Press {
                contact: C::Key(code),
                ..
            } => Self::Key(format!("{:?}", key(*code)?), true),
            E::Release(C::Key(code), _) | E::Cancel(C::Key(code)) => {
                Self::Key(format!("{:?}", key(*code)?), false)
            }
            E::Press {
                contact,
                position: Some(at),
                ..
            } => Self::Down(spatial(contact)?, *at),
            E::Move(contact, at) => Self::Move(spatial(contact)?, *at),
            E::Release(contact, at) => Self::Up(spatial(contact)?, *at),
            E::Cancel(contact) => Self::Cancel(spatial(contact)?),
            E::Hover(at) => Self::Hover(*at),
            E::Scroll(at, by) => Self::Scroll(*at, *by),
            E::Pinch(at, times) => Self::Pinch(*at, *times),
            E::Interrupted => Self::Interrupted,
            E::Text(..) | E::Ask(_) | E::Repeat(_) | E::Press { .. } => return None,
        })
    }
}
