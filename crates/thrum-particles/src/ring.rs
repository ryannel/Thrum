//! Oldest-first admission. A tentative front and a short append log let
//! discarded encoders leave the old records and their GPU slots untouched.
use crate::{Birth, Kind};
use glam::Vec2;
use std::collections::VecDeque;

/// A birth accepted at its original tick with its original wind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Record {
    /// Committed world tick, taken from the publication being sampled.
    pub tick: u64,
    /// The immutable origin of every draw from this record.
    pub birth: Birth,
    /// Horizontal world velocity, sampled at the birth in X,Z order.
    pub wind: Vec2,
}

#[derive(Clone, Copy, Debug, Default)]
struct Window {
    /// Offset in a circular device array. Only appends write into it.
    start: u32,
    /// Particles addressable throughout the displayed interval.
    count: u32,
}

pub(crate) struct Ring {
    pub(crate) kind: Kind,
    committed: VecDeque<Record>,
    window: Window,
    append: VecDeque<Record>,
    skip: usize,
    draw: Window,
    room: u32,
}

impl Ring {
    pub(crate) fn new(kind: Kind) -> Result<Self, std::collections::TryReserveError> {
        // At most capacity particles at either end of the display interval.
        // Old and new endpoints can be disjoint during a complete turnover.
        let slots = kind.capacity as usize * 2;
        let mut committed = VecDeque::new();
        let mut append = VecDeque::new();
        committed.try_reserve_exact(slots)?;
        append.try_reserve_exact(slots)?;
        Ok(Self {
            kind,
            committed,
            append,
            skip: 0,
            window: Window::default(),
            draw: Window::default(),
            room: 0,
        })
    }

    pub(crate) fn begin(&mut self, reset: bool) {
        self.append.clear();
        (self.skip, self.draw) = if reset {
            (self.committed.len(), Window::default())
        } else {
            (0, self.window)
        };
    }

    pub(crate) fn held(&self) -> impl Iterator<Item = &Record> {
        self.committed.iter()
    }

    pub(crate) fn records(&self) -> impl Iterator<Item = &Record> {
        self.committed.range(self.skip..).chain(&self.append)
    }

    // Reserve a birth for the longest possible lifetime of its kind. This
    // policy needs no per-particle retirement or feedback from the GPU.
    pub(crate) fn advance(&mut self, tick: u64, dt: f32, final_tick: bool) {
        let alive = |r: &Record, at: u64| (at - r.tick) as f32 * dt < self.kind.lifetime.max();
        let earliest = tick - u64::from(final_tick);
        while let Some(record) = self
            .committed
            .get(self.skip)
            .or_else(|| self.append.front())
        {
            if alive(record, earliest) {
                break;
            }
            self.draw.count -= record.birth.count;
            self.draw.start = (self.draw.start + record.birth.count) % (2 * self.kind.capacity);
            if self.skip < self.committed.len() {
                self.skip += 1;
            } else {
                self.append.pop_front();
            }
        }
        // At C the batch can retire for capacity, while a sample at C-1+phase
        // still sees it. Keep those slots readable until the next interval.
        let retired = if final_tick {
            self.records()
                .take_while(|r| !alive(r, tick))
                .map(|r| r.birth.count)
                .sum()
        } else {
            0
        };
        self.room = self.kind.capacity - (self.draw.count - retired);
    }

    pub(crate) fn fits(&self, count: u32) -> bool {
        count <= self.room
    }

    pub(crate) fn push(&mut self, record: Record) {
        self.room -= record.birth.count;
        self.draw.count += record.birth.count;
        self.append.push_back(record);
    }

    pub(crate) fn submitted(&mut self) {
        self.committed.drain(..self.skip);
        self.committed.append(&mut self.append);
        self.window = self.draw;
        self.skip = 0;
    }
}
