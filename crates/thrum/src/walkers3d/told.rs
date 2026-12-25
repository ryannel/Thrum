//! What only the tools show of a mind: which line of a rule gave an order, what came before it and what
//! was noticed last. A build without the tools keeps nothing of it.

use std::{marker::PhantomData, panic::Location};

use crate::{
    Data, Entity,
    data::{DataReader, DataWriter, InvalidData},
};

use super::orders::Order;

/// Something kept beside the world for the tools. It is no part of the world: it is in no digest, no save
/// and no image, and two that differ count as the same.
#[derive(Clone, Copy, Default)]
pub(super) struct Aside<T>(#[cfg(feature = "dev")] T, PhantomData<T>);

impl<T> Aside<T> {
    /// Change it, where it is kept.
    #[cfg_attr(
        not(feature = "dev"),
        expect(
            clippy::unused_self,
            clippy::needless_pass_by_ref_mut,
            reason = "a build without the tools keeps nothing"
        )
    )]
    pub(super) fn note(&mut self, change: impl FnOnce(&mut T)) {
        #[cfg(feature = "dev")]
        change(&mut self.0);
        #[cfg(not(feature = "dev"))]
        drop(change);
    }
}

impl<T> std::fmt::Debug for Aside<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Aside")
    }
}

impl<T> PartialEq for Aside<T> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl<T: Copy + Default + PartialEq + Send + Sync + 'static> Data for Aside<T> {
    const SCHEMA: &'static str = "thrum::walkers3d::Aside()";
    const MAX_ENCODED_BYTES: usize = 0;

    /// Whether nothing would be lost by keeping the other, so that a row is written for this alone too.
    fn same_encoding(&self, other: &Self) -> bool {
        #[cfg(feature = "dev")]
        let same = self.0 == other.0;
        #[cfg(not(feature = "dev"))]
        let same = self == other;
        same
    }

    fn write(&self, _: &mut DataWriter<'_, '_>) {}

    fn read(_: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        Ok(Self::default())
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        crate::dev::FieldValue::Null
    }

    #[cfg(feature = "dev")]
    fn dev_decode(_: &crate::dev::FieldValue) -> crate::Result<Self> {
        Ok(Self::default())
    }
}

/// A line of the game's code.
pub(super) type Line = &'static Location<'static>;

/// What is known of a walker's orders besides them.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Told {
    /// The line that gave the order last, or stopped him.
    pub(super) given: Option<Line>,
    pub(super) before: Option<Before>,
}

/// The order before the one that stands.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Before {
    /// Nothing, if he had been stopped.
    pub(super) order: Option<Order>,
    pub(super) runs: bool,
    pub(super) given: Option<Line>,
    /// The tick in which it ended, once a step has seen that, and what he noticed just before.
    pub(super) ended: Option<(u64, Option<Event>)>,
}

impl Told {
    /// Nothing told yet.
    pub(super) const NONE: Aside<Self> = Aside(
        #[cfg(feature = "dev")]
        Self {
            given: None,
            before: None,
        },
        PhantomData,
    );

    /// Another order takes the place of this one.
    pub(super) fn change(&mut self, order: Option<Order>, runs: bool, line: Line) {
        if order.is_some() || self.given.is_some() {
            self.before = Some(Before {
                order,
                runs,
                given: self.given,
                ended: None,
            });
        }
        self.given = Some(line);
    }

    /// Say when the last order ended, and what he had noticed in the tick before.
    pub(super) fn settle(&mut self, tick: u64, noticed: Option<(Event, u64)>) {
        if let Some(before) = &mut self.before
            && before.ended.is_none()
        {
            let why = noticed.filter(|&(_, at)| at + 1 >= tick);
            before.ended = Some((tick, why.map(|(event, _)| event)));
        }
    }
}

/// The last thing that changed in what somebody knows, and the tick it did in.
pub(super) type Sensed = Aside<Option<(Event, u64)>>;

/// Something that changed in what somebody knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Event {
    /// He saw this one.
    Saw(Entity),
    /// He no longer sees this one.
    Lost(Entity),
    /// Somebody told him of this one.
    WasTold(Entity),
    /// He heard a noise.
    Heard,
    /// He forgot this one, or a noise.
    Forgot(Option<Entity>),
}

impl Sensed {
    #[cfg(feature = "dev")]
    pub(super) const fn last(self) -> Option<(Event, u64)> {
        self.0
    }

    #[cfg(not(feature = "dev"))]
    #[expect(
        clippy::unused_self,
        reason = "a build without the tools keeps nothing"
    )]
    pub(super) const fn last(self) -> Option<(Event, u64)> {
        None
    }
}

impl Aside<Told> {
    /// The line that gave the order, to begin a message with, where it is known.
    #[cfg_attr(
        not(feature = "dev"),
        expect(
            clippy::unused_self,
            reason = "a build without the tools keeps nothing"
        )
    )]
    pub(super) fn line(self) -> String {
        #[cfg(feature = "dev")]
        if let Some(line) = self.0.given {
            return format!("{}:{}: ", line.file(), line.line());
        }
        String::new()
    }
}

#[cfg(feature = "dev")]
impl Aside<Told> {
    pub(super) const fn given(&self) -> Option<Line> {
        self.0.given
    }

    pub(super) const fn before(&self) -> Option<Before> {
        self.0.before
    }
}
