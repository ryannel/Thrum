use std::{any::TypeId, marker::PhantomData, sync::Arc};

use thrum_core::profile::{Digest, StateEncode};

use crate::{
    Data, Player, Result,
    frame::{EventCursor, FrameArgument, FrameContext},
    names::type_name,
    rule::params::{Context, Param, ParameterList, ReadContext},
    runtime::ValueRef,
};

/// Portable data sent once by a screen and read by a rule.
///
/// ```
/// #[derive(thrum::Command)] struct Buy(u16);
/// ```
pub trait Command: Data {}

/// Whether the screen queued a command for admission.
///
/// ```
/// assert_ne!(thrum::Delivery::Queued, thrum::Delivery::Closed);
/// ```
#[must_use]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Delivery {
    /// The command will be offered to the game.
    ///
    /// ```
    /// let delivery = thrum::Delivery::Queued;
    /// assert_eq!(delivery, thrum::Delivery::Queued);
    /// ```
    Queued,
    /// The command cannot be sent.
    ///
    /// ```
    /// let delivery = thrum::Delivery::Closed;
    /// assert_eq!(delivery, thrum::Delivery::Closed);
    /// ```
    Closed,
}

#[derive(Clone)]
pub(crate) struct Message {
    pub(crate) player: Player,
    pub(crate) value: ValueRef,
}

impl Message {
    pub(crate) fn new<T: Command>(player: Player, command: T) -> Option<Self> {
        (T::MAX_ENCODED_BYTES <= super::frame::ACTION_BYTES
            && crate::runtime::check_value(&command).is_ok())
        .then(|| Self {
            player,
            value: Arc::new(command),
        })
    }

    pub(crate) fn kind(&self) -> TypeId {
        self.value.id()
    }

    pub(crate) fn name(&self) -> &'static str {
        self.value.name()
    }

    pub(crate) fn send_identity(&self) -> usize {
        Arc::as_ptr(&self.value).cast::<()>() as usize
    }
}

impl PartialEq for Message {
    fn eq(&self, rhs: &Self) -> bool {
        self.player == rhs.player && self.value.equals(rhs.value.as_ref())
    }
}

impl StateEncode for Message {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.player
            .write(&mut crate::__derive::DataWriter::new(digest));
        self.value.schema().encode(digest);
        self.value.encode_value(digest);
    }
}

/// The screen's queue of commands waiting to be admitted.
///
/// ```
/// #[derive(thrum::Command)] struct Buy(u16);
/// fn send(mut outbox: thrum::Outbox) { let _ = outbox.send(Buy(12)); }
/// ```
pub struct Outbox<'a>(&'a FrameContext<'a>);

impl Outbox<'_> {
    /// Queue a value after this player's earlier commands.
    ///
    /// ```
    /// #[derive(thrum::Command)] struct Buy(u16);
    /// fn send(mut outbox: thrum::Outbox) { let _ = outbox.send(Buy(12)); }
    /// ```
    pub fn send<T: Command>(&mut self, command: T) -> Delivery {
        if self.0.outbox_closed {
            return Delivery::Closed;
        }
        let Some(message) = Message::new(self.0.player, command) else {
            return Delivery::Closed;
        };
        self.0.outbox.borrow_mut().push_back(message);
        Delivery::Queued
    }
}

impl FrameArgument for Outbox<'_> {
    type Scratch = ();
    type Item<'a> = Outbox<'a>;

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Outbox<'a>> {
        Ok(Outbox(context))
    }
}

/// Read admitted commands and who sent them, in admission order.
///
/// ```
/// #[derive(thrum::Command)] struct Buy(u16);
/// fn sell(mut commands: thrum::Commands<Buy>) {
///     for (player, buy) in commands.read() { let _ = (player, buy.0); }
/// }
/// ```
pub struct Commands<'a, T>(&'a mut CommandRead<T>);

impl<T: Command> Commands<'_, T> {
    /// Read and take all messages of this type. A second read is empty.
    ///
    /// ```
    /// #[derive(thrum::Command)] struct Buy(u16);
    /// fn sell(mut commands: thrum::Commands<Buy>) { let _ = commands.read().count(); }
    /// ```
    #[expect(
        clippy::missing_panics_doc,
        reason = "only messages of the checked command type are loaned"
    )]
    pub fn read(&mut self) -> impl Iterator<Item = (Player, &T)> {
        let start = std::mem::replace(&mut self.0.read, true);
        let messages = if start { &[][..] } else { &self.0.messages };
        messages.iter().map(|message| {
            (
                message.player,
                message.value.any().downcast_ref().expect("typed commands"),
            )
        })
    }
}

#[doc(hidden)]
/// The prepared command loan for one rule invocation.
///
/// ```
/// use thrum::{Command, __derive::CommandRead};
/// #[derive(Command)] struct Buy(u16);
/// let _ = CommandRead::<Buy>::default();
/// ```
pub struct CommandRead<T> {
    messages: Vec<Message>,
    read: bool,
    kind: PhantomData<T>,
}

impl<T> Default for CommandRead<T> {
    fn default() -> Self {
        Self {
            messages: Vec::new(),
            read: false,
            kind: PhantomData,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct CommandReader {
    pub(crate) kind: TypeId,
    pub(crate) name: &'static str,
    pub(crate) max_bytes: usize,
    pub(crate) decode: crate::runtime::DecodeValue,
    #[cfg(feature = "multiplayer")]
    pub(crate) schema: u128,
}

// SAFETY: Commands lend an owned copy of only this type and finish consumption at the rule boundary.
#[expect(unsafe_code, reason = "trusted SDK command adapter")]
unsafe impl<T: Command> Param for Commands<'_, T> {
    type State = CommandRead<T>;
    type Item<'a> = Commands<'a, T>;

    fn describe(name: &str, list: &mut ParameterList) {
        list.writer::<CommandRead<T>>(name);
        list.0.2.push((
            crate::runtime::image::ValueKind::Command,
            T::SCHEMA_ID,
            TypeId::of::<T>(),
            T::SCHEMA,
            crate::runtime::image::read_value::<T>,
        ));
        list.0.1.push(CommandReader {
            kind: TypeId::of::<T>(),
            name: type_name::<T>(),
            max_bytes: T::MAX_ENCODED_BYTES,
            decode: crate::game::restart::decode::<T>,
            #[cfg(feature = "multiplayer")]
            schema: T::SCHEMA_ID,
        });
    }

    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        state.read = false;
        state.messages.clear();
        state.messages.extend(
            context
                .candidate
                .state
                .commands
                .iter()
                .filter(|message| message.value.id() == TypeId::of::<T>())
                .cloned(),
        );
        if !state.messages.is_empty() {
            context.candidate.hear_a_hand();
        }
        Ok(())
    }

    fn item<'a>(state: &'a mut Self::State, _: &ReadContext<'_>) -> Self::Item<'a> {
        Commands(state)
    }

    fn write(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        if state.read {
            context
                .candidate
                .state
                .commands
                .retain(|message| message.value.id() != TypeId::of::<T>());
        }
        Ok(())
    }
}
