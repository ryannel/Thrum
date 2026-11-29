use thrum_core::profile::Number;

use super::{MAX_MOVE_CONTACTS, MAX_MOVE_LEGS, MoveContact, MoveLeg, Vector3};

#[derive(Debug, Clone)]
pub(super) struct Path {
    start: Vector3,
    position: Vector3,
    time: Number,
    legs: [MoveLeg; MAX_MOVE_LEGS],
    leg_count: usize,
    contacts: [Option<MoveContact>; MAX_MOVE_CONTACTS],
    contact_count: usize,
}

impl Path {
    pub(super) fn new(start: Vector3) -> Self {
        Self {
            start,
            position: start,
            time: Number::ZERO,
            legs: [MoveLeg::default(); MAX_MOVE_LEGS],
            leg_count: 0,
            contacts: [None; MAX_MOVE_CONTACTS],
            contact_count: 0,
        }
    }

    pub(super) fn position(&self) -> Vector3 {
        self.position
    }

    pub(super) fn time(&self) -> Number {
        self.time
    }

    pub(super) fn legs(&self) -> &[MoveLeg] {
        &self.legs[..self.leg_count]
    }

    pub(super) fn contacts(&self) -> impl ExactSizeIterator<Item = &MoveContact> {
        self.contacts[..self.contact_count]
            .iter()
            .map(|contact| contact.as_ref().expect("written contact"))
    }

    pub(super) fn contact(&mut self, contact: MoveContact) {
        if self.contacts().any(|old| {
            old.surface.target == contact.surface.target && old.fraction == contact.fraction
        }) {
            return;
        }
        if self.contact_count < MAX_MOVE_CONTACTS {
            self.contacts[self.contact_count] = Some(contact);
            self.contact_count += 1;
        } else if contact.fraction == Number::ZERO && contact.depth > Number::ZERO {
            let last = self.contact_count - 1;
            if self.contacts[last].is_some_and(|old| old.surface.target > contact.surface.target) {
                self.contacts[last] = Some(contact);
            }
        }
        if contact.fraction == Number::ZERO && contact.depth > Number::ZERO {
            self.contacts[..self.contact_count]
                .sort_unstable_by_key(|entry| entry.map(|entry| entry.surface.target));
        }
    }

    pub(super) fn travel(&mut self, end: Vector3, time: Number) {
        self.position = end;
        let start = self.legs().last().map_or(self.start, |leg| leg.end);
        let start_time = self.legs().last().map_or(Number::ZERO, |leg| leg.end_time);
        self.time = time;
        if start != end && time > start_time {
            self.append(MoveLeg {
                start,
                end,
                start_time,
                end_time: time,
            });
        }
    }

    fn append(&mut self, leg: MoveLeg) {
        self.legs[self.leg_count] = leg;
        self.leg_count += 1;
    }

    pub(super) fn finish(&mut self) {
        let end = self.position;
        let last = self.legs().last().copied().unwrap_or_default();
        if self.leg_count == 0 && self.start != end {
            self.travel(end, Number::ONE);
            return;
        }
        if self.leg_count != 0 && last.end != end {
            // No travel followed the collapsed span. Join it to the previous leg.
            self.legs[self.leg_count - 1].end = end;
        }
        if last.end_time < Number::ONE {
            self.append(MoveLeg {
                start: end,
                end,
                start_time: last.end_time,
                end_time: Number::ONE,
            });
        }
    }

    pub(super) fn append_step(&mut self, crossing: &Self, landing: Vector3) {
        let start_time = self.time;
        let span = (Number::ONE - start_time) * crossing.time;
        let up_length = (crossing.start - self.position).length();
        let crossing_length = crossing.legs().iter().fold(Number::ZERO, |length, leg| {
            length + (leg.end - leg.start).length()
        });
        let down_length = (landing - crossing.position).length();
        let length = (up_length + crossing_length) + down_length;
        let crossing_start = start_time + span * (up_length / length);
        let crossing_span = span * (crossing_length / length);
        let crossing_time = |time| crossing_start + crossing_span * (time / crossing.time);
        self.travel(crossing.start, crossing_start);
        for leg in crossing.legs() {
            self.travel(leg.end, crossing_time(leg.end_time));
        }
        self.travel(landing, start_time + span);
        for &contact in crossing.contacts() {
            self.contact(MoveContact {
                fraction: crossing_time(contact.fraction),
                ..contact
            });
        }
    }

    pub(super) fn append_snap(&mut self, landing: Vector3) {
        let last = &mut self.legs[self.leg_count - 1];
        let length = (last.end - last.start).length();
        let descent = (landing - last.end).length();
        let cut =
            last.start_time + (last.end_time - last.start_time) * (length / (length + descent));
        let old = *last;
        for entry in self.contacts[..self.contact_count].iter_mut().flatten() {
            if entry.fraction > old.start_time && entry.fraction < old.end_time {
                let share = (entry.fraction - old.start_time) / (old.end_time - old.start_time);
                entry.fraction = old.start_time + (cut - old.start_time) * share;
            } else if entry.fraction == old.end_time {
                entry.fraction = cut;
            }
        }
        if cut == old.start_time {
            self.leg_count -= 1;
        } else {
            last.end_time = cut;
        }
        self.travel(landing, old.end_time);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::n;

    #[test]
    fn move_path_joins_travel_when_two_times_round_together() {
        let mut path = Path::new(Vector3::ZERO);
        let first = Vector3::AXES[0];
        let next = Vector3::AXES[1];
        let finish = first + next;
        let half = Number::ONE / n(2);
        let rounded = half + Number::ONE / n(1 << 26);
        assert_eq!(half, rounded);
        path.travel(first, half);
        path.travel(next, rounded);
        path.travel(finish, Number::ONE);
        path.finish();
        assert_eq!(path.legs().len(), 2);
        assert_eq!(path.legs()[0].start, Vector3::ZERO);
        assert_eq!(path.legs()[1].start, first);
        assert_eq!(path.legs()[1].start_time, half);
        assert_eq!(path.legs()[1].end, finish);
        assert_eq!(path.legs()[1].end_time, Number::ONE);
    }
}
