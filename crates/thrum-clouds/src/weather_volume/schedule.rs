//! Expose the same fill and read operations for either weather-volume recipe.
use super::{WeatherVolumeKeys, keys, part_keys};
use crate::RowStamp;
use thrum_render::contribution::EffectTime;

pub(super) enum Schedule {
    Shared(Box<keys::Schedule>),
    Parts(Box<part_keys::Schedule>),
}

impl Schedule {
    pub(super) fn new(interval: u32, part_count: u32, local_volumes: bool) -> Self {
        if local_volumes {
            Self::Shared(Box::new(keys::Schedule::new(interval, part_count)))
        } else {
            Self::Parts(Box::new(part_keys::Schedule::new(interval, part_count)))
        }
    }

    pub(super) fn rebuild(&mut self, generation: u64, epoch: u64) {
        match self {
            Self::Shared(schedule) => schedule.rebuild(generation, epoch),
            Self::Parts(schedule) => schedule.rebuild(generation, epoch),
        }
    }

    pub(super) fn invalidate(&mut self) {
        match self {
            Self::Shared(schedule) => schedule.invalidate(),
            Self::Parts(schedule) => schedule.invalidate(),
        }
    }

    pub(super) fn begin(&mut self, time: EffectTime, stamp: RowStamp) {
        match self {
            Self::Shared(schedule) => schedule.begin(time, stamp),
            Self::Parts(schedule) => schedule.begin(time, stamp),
        }
    }

    pub(super) fn recording(&self) -> Option<Recording<'_>> {
        match self {
            Self::Shared(schedule) => {
                let (keys, writes, reset) = schedule.recording()?;
                Some(Recording::Shared(keys, writes, reset))
            }
            Self::Parts(schedule) => {
                let (shown, parts, writes) = schedule.recording()?;
                Some(Recording::Parts(shown, parts, writes))
            }
        }
    }

    pub(super) fn committed(&self) -> Option<Published<'_>> {
        match self {
            Self::Shared(schedule) => schedule.committed().map(Published::Shared),
            Self::Parts(schedule) => schedule
                .committed()
                .map(|(shown, parts)| Published::Parts(shown, parts)),
        }
    }

    pub(super) fn submitted(&mut self) {
        match self {
            Self::Shared(schedule) => schedule.submitted(),
            Self::Parts(schedule) => schedule.submitted(),
        }
    }

    pub(super) fn dropped_ticks(&self) -> u64 {
        match self {
            Self::Shared(schedule) => schedule.dropped_ticks(),
            Self::Parts(schedule) => schedule.dropped_ticks(),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Recording<'a> {
    Shared(&'a keys::Keys, &'a [keys::PartWrites], bool),
    Parts(u64, &'a [part_keys::PartKeys], &'a [[bool; 2]]),
}

impl<'a> Recording<'a> {
    pub(super) fn keys(self) -> Published<'a> {
        match self {
            Self::Shared(keys, _, _) => Published::Shared(keys),
            Self::Parts(shown, parts, _) => Published::Parts(shown, parts),
        }
    }

    pub(super) fn part_reset(self, part: usize) -> bool {
        match self {
            Self::Shared(_, _, reset) => reset,
            Self::Parts(_, _, writes) => writes[part] == [true; 2],
        }
    }

    pub(super) fn fill(self, part: usize, slot: usize) -> Option<(RowStamp, bool)> {
        match self {
            Self::Shared(keys, writes, _) => writes[part][slot]
                .or_else(|| keys.stamp(part, slot))
                .map(|stamp| (stamp, writes[part][slot].is_some())),
            Self::Parts(_, keys, writes) => Some((keys[part].stamps[slot], writes[part][slot])),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Published<'a> {
    Shared(&'a keys::Keys),
    Parts(u64, &'a [part_keys::PartKeys]),
}

impl Published<'_> {
    pub(super) fn shown(self) -> u64 {
        match self {
            Self::Shared(keys) => keys.shown,
            Self::Parts(shown, _) => shown,
        }
    }

    pub(super) fn part(self, index: usize) -> WeatherVolumeKeys {
        match self {
            Self::Shared(keys) => WeatherVolumeKeys {
                stamps: keys.published(),
                weight: keys.blend(),
                older_key: keys.pair[0],
                newer_key: keys.pair[1],
            },
            Self::Parts(shown, parts) => {
                let keys = parts[index];
                let older = 1 - keys.newer;
                WeatherVolumeKeys {
                    stamps: [keys.stamps[older], keys.stamps[keys.newer]],
                    weight: keys.blend(shown),
                    older_key: older,
                    newer_key: keys.newer,
                }
            }
        }
    }
}
