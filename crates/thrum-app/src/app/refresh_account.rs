//! The window's account of present calls in display-link refresh intervals.

use std::io::{self, Write};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Place {
    DisplayLink,
    LateRequest,
    FrameSlot,
    Drawable,
    EncodeSubmit,
}

impl Place {
    const ALL: [Self; 5] = [
        Self::DisplayLink,
        Self::LateRequest,
        Self::FrameSlot,
        Self::Drawable,
        Self::EncodeSubmit,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::DisplayLink => "display_link",
            Self::LateRequest => "late_request",
            Self::FrameSlot => "frame_slot",
            Self::Drawable => "drawable",
            Self::EncodeSubmit => "encode_submit",
        }
    }
}

#[derive(Clone, Copy)]
struct Present {
    time: f64,
    submission: u64,
}

#[derive(Clone, Copy)]
struct Opportunity {
    target: f64,
    place: Place,
    requested_present: Option<Present>,
    interval_present: Option<Present>,
    multiple: bool,
}

impl Opportunity {
    fn new(target: f64, place: Place) -> Self {
        Self {
            target,
            place,
            requested_present: None,
            interval_present: None,
            multiple: false,
        }
    }

    fn unserved(self) -> Option<Place> {
        match (self.interval_present, self.multiple) {
            (_, true) => Some(Place::EncodeSubmit),
            (None, false) => Some(self.place),
            (Some(_), false) => None,
        }
    }

    fn record_present(&mut self, present: Present) {
        self.multiple |= self.interval_present.is_some();
        if self
            .interval_present
            .is_none_or(|previous| previous.time <= present.time)
        {
            self.interval_present = Some(present);
        }
    }
}

struct Measurement {
    start: f64,
    end: f64,
    rows: Vec<Opportunity>,
}

#[derive(Clone, Copy)]
struct Closed {
    row: Opportunity,
    start: f64,
    index: Option<usize>,
}

struct RequestTarget {
    target: f64,
    closed: Option<Closed>,
}

struct Projection {
    arrived: f64,
    confirmed: Option<RequestTarget>,
}

struct ProjectedOutcome {
    from: f64,
    arrived: f64,
    place: Place,
}

struct Request {
    callback: RequestTarget,
    late: bool,
    projection: Option<Projection>,
}

#[derive(Clone, Copy)]
pub(super) struct Admission {
    pub(super) target: f64,
    pub(super) interval_served: bool,
}

/// One refresh of the measured time.
pub(super) struct Refresh {
    pub(super) target: f64,
    /// What kept a new picture from it, or `None` when it got one.
    pub(super) unserved: Option<Place>,
    pub(super) submission: Option<u64>,
}

/// Boundaries just established by the account, on the Core Animation clock.
#[derive(Clone, Copy, Default)]
pub(super) struct CallbackInterval {
    pub(super) start: Option<f64>,
    // The first deadline after the previous delivered target. It can be
    // synthetic, and is where a request projected from that target belongs.
    pub(super) first_end: Option<f64>,
}

/// Only the render owner starts, completes and presents a request. The event loop adds
/// targets before dispatching work for them. Presents in known intervals go straight
/// to their opportunity. Only the in-flight frame and one for the latest callback can
/// present beyond the newest known target before another callback is processed.
#[derive(Default)]
pub(super) struct Account {
    fixed_rate: bool,
    current: Option<Opportunity>,
    previous_end: Option<f64>,
    latest_closed: Option<Closed>,
    presents: [Option<Present>; 2],
    request: Option<Request>,
    projected_outcome: Option<ProjectedOutcome>,
    measurement: Option<Measurement>,
    opportunities: u64,
    served: u64,
    unserved: [u64; 5],
    excess_presents: u64,
}

impl Account {
    pub(super) fn set_fixed_rate(&mut self, fixed: bool) {
        self.fixed_rate = fixed;
    }

    pub(super) fn measure(&mut self, start: f64, length: f64) {
        if self.measurement.is_none() {
            self.measurement = Some(Measurement {
                start,
                end: start + length,
                rows: Vec::new(),
            });
        }
    }

    pub(super) fn callback(&mut self, target: f64, period: f64) -> CallbackInterval {
        if !target.is_finite() || !period.is_finite() || period <= 0.0 {
            return CallbackInterval::default();
        }
        if self.current.is_some_and(|row| target <= row.target) {
            return CallbackInterval::default();
        }
        let mut first_end = target;
        if let Some(previous) = self.current.take() {
            self.close(previous);
            // A target gap contains the nominal deadlines the link did not send.
            // Anchor them to the new target so a small change in phase cannot drift.
            // A half-period phase change is possible with variable refresh.
            // Count a missing slot only near an entire additional period.
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a nonnegative elapsed period count, rounded before conversion"
            )]
            let periods = {
                let phase_tolerance = if self.fixed_rate { 0.5 } else { 0.25 };
                ((target - previous.target) / period + phase_tolerance).floor() as u64
            };
            for gap in (1..periods).rev() {
                let end = target - gap as f64 * period;
                if gap == periods - 1 {
                    first_end = end;
                }
                let row = self.open(end, Place::DisplayLink);
                self.close(row);
            }
        } else {
            self.previous_end = Some(target - period);
        }
        self.current = Some(self.open(target, Place::LateRequest));
        CallbackInterval {
            start: self.previous_end,
            first_end: Some(first_end),
        }
    }

    fn open(&mut self, target: f64, place: Place) -> Opportunity {
        let mut row = Opportunity::new(target, place);
        let start = self.previous_end.expect("tracked interval start");
        // The real callback can shift phase slightly or skip a deadline. Match
        // the attempted interval by its start and leave other gaps as link misses.
        if let Some(outcome) = self.projected_outcome.take()
            && start.to_bits() == outcome.from.to_bits()
            && outcome.arrived < target
        {
            row.place = outcome.place;
        }
        if let Some(request) = &mut self.request
            && let Some(projection) = &mut request.projection
            && start.to_bits() == request.callback.target.to_bits()
            && projection.arrived < target
        {
            projection.confirmed = Some(RequestTarget {
                target,
                closed: None,
            });
        }
        self.place_pending(&mut row);
        row
    }

    /// Start accounting for the request and report whether its interval already
    /// contains a present from an earlier render request.
    pub(super) fn begin(&mut self, target: f64, arrived: f64) -> bool {
        let closed = self
            .latest_closed
            .filter(|closed| closed.row.target.to_bits() == target.to_bits())
            .or_else(|| {
                let measurement = self.measurement.as_ref()?;
                let index = measurement
                    .rows
                    .binary_search_by(|row| row.target.total_cmp(&target))
                    .ok()?;
                Some(Closed {
                    row: measurement.rows[index],
                    start: measurement.start,
                    index: Some(index),
                })
            });
        self.request = Some(Request {
            callback: RequestTarget { target, closed },
            late: arrived >= target,
            projection: None,
        });
        self.current
            .filter(|row| row.target.to_bits() == target.to_bits())
            .or_else(|| closed.map(|closed| closed.row))
            .is_some_and(|row| row.interval_present.is_some())
    }

    pub(super) fn admit(&mut self, target: f64, arrived: f64, period: Option<f64>) -> Admission {
        let interval_served = self.begin(target, arrived);
        // A late fixed-rate callback can still wake work for the following
        // interval. Keep the expired callback in the account and let the actual
        // next callback close the new interval, using the call's own timestamp.
        // Only use the latest callback, and project no further than one period.
        if let Some(period) = period
            && self
                .current
                .is_some_and(|row| row.target.to_bits() == target.to_bits())
            && (target..target + period).contains(&arrived)
        {
            let interval_served = self
                .presents
                .iter()
                .flatten()
                .any(|call| call.time >= target);
            if !interval_served {
                self.request.as_mut().expect("begun request").projection = Some(Projection {
                    arrived,
                    confirmed: None,
                });
            }
            return Admission {
                target: target + period,
                interval_served,
            };
        }
        Admission {
            target,
            interval_served,
        }
    }

    pub(super) fn present(&mut self, time: f64, submission: u64) {
        let present = Present { time, submission };
        if let Some(mut closed) = self.latest_closed
            && (closed.start..closed.row.target).contains(&time)
        {
            // A new callback can be delivered just before the prior target's
            // deadline. A present in that last sliver still belongs to it.
            let before = closed.row.unserved();
            closed.row.record_present(present);
            self.revise(closed, before);
            self.track_closed(closed);
            return;
        }
        if let Some(row) = &mut self.current
            && (self.previous_end.expect("tracked interval start")..row.target).contains(&time)
        {
            row.record_present(present);
            return;
        }
        if let Some(slot) = self.presents.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(present);
        } else {
            // A failed device can discard a present reply and retry the same target.
            // Expose such a discontinuity in the record, without an unbounded backlog.
            self.excess_presents += 1;
        }
    }

    pub(super) fn complete(&mut self, place: Place, call: Option<(f64, u64)>) {
        let Some(request) = self.request.take() else {
            return;
        };
        // Refusals can be retried on the same target. Preserve a stage reached by
        // an earlier on-time attempt if a later retry only finds an expired target.
        self.update_opportunity(&request.callback, |row| {
            if !request.late {
                row.place = place;
            }
            if let Some((time, submission)) = call {
                row.requested_present = Some(Present { time, submission });
            }
        });
        if let Some(projection) = request.projection {
            if let Some(confirmed) = projection.confirmed {
                self.update_opportunity(&confirmed, |row| row.place = place);
            } else if self
                .current
                .is_some_and(|row| row.target.to_bits() == request.callback.target.to_bits())
            {
                self.projected_outcome = Some(ProjectedOutcome {
                    from: request.callback.target,
                    arrived: projection.arrived,
                    place,
                });
            }
        }
    }

    fn update_opportunity(
        &mut self,
        target: &RequestTarget,
        update: impl FnOnce(&mut Opportunity),
    ) {
        if let Some(row) = &mut self.current
            && row.target.to_bits() == target.target.to_bits()
        {
            update(row);
        } else if let Some(mut closed) = target.closed {
            let before = closed.row.unserved();
            update(&mut closed.row);
            self.revise(closed, before);
        }
    }

    fn revise(&mut self, closed: Closed, before: Option<Place>) {
        if let Some(before) = before {
            self.unserved[before as usize] -= 1;
        } else {
            self.served -= 1;
        }
        self.count(closed.row);
        if let (Some(measurement), Some(index)) = (&mut self.measurement, closed.index) {
            measurement.rows[index] = closed.row;
        }
        if self
            .latest_closed
            .is_some_and(|last| last.row.target.to_bits() == closed.row.target.to_bits())
        {
            self.latest_closed = Some(closed);
        }
    }

    fn count(&mut self, row: Opportunity) {
        if let Some(place) = row.unserved() {
            self.unserved[place as usize] += 1;
        } else {
            self.served += 1;
        }
    }

    fn place_pending(&mut self, row: &mut Opportunity) {
        let start = self.previous_end.expect("tracked interval start");
        for slot in &mut self.presents {
            if let Some(present) = *slot
                && present.time < row.target
            {
                if present.time >= start {
                    row.record_present(present);
                }
                *slot = None;
            }
        }
    }

    fn close(&mut self, mut row: Opportunity) {
        let start = self.previous_end.expect("tracked interval start");
        self.place_pending(&mut row);
        self.previous_end = Some(row.target);
        self.opportunities += 1;
        self.count(row);
        let index = self.measurement.as_mut().and_then(|measurement| {
            (measurement.start <= row.target && row.target < measurement.end).then(|| {
                measurement.rows.push(row);
                measurement.rows.len() - 1
            })
        });
        let closed = Closed { row, start, index };
        self.latest_closed = Some(closed);
        self.track_closed(closed);
    }

    fn track_closed(&mut self, closed: Closed) {
        if let Some(request) = &mut self.request {
            if closed.row.target.to_bits() == request.callback.target.to_bits() {
                request.callback.closed = Some(closed);
            } else if let Some(confirmed) = request
                .projection
                .as_mut()
                .and_then(|projection| projection.confirmed.as_mut())
                && closed.row.target.to_bits() == confirmed.target.to_bits()
            {
                confirmed.closed = Some(closed);
            }
        }
    }

    pub(super) fn finish(&mut self) {
        if let Some(row) = self.current.take() {
            self.close(row);
        }
    }

    /// Every refresh of the measured time, in order.
    pub(super) fn measured(&self) -> impl Iterator<Item = Refresh> + '_ {
        self.measurement
            .iter()
            .flat_map(|measurement| &measurement.rows)
            .map(|row| Refresh {
                target: row.target,
                unserved: row.unserved(),
                submission: row.interval_present.map(|present| present.submission),
            })
    }

    pub(super) fn counts(&self) -> String {
        let mut report = format!(
            "refresh opportunities={}; served={}; excess_present_records={}",
            self.opportunities, self.served, self.excess_presents,
        );
        for place in Place::ALL {
            use std::fmt::Write as _;
            let _ = write!(
                report,
                "; {}={}",
                place.name(),
                self.unserved[place as usize]
            );
        }
        report
    }

    pub(super) fn write(&self, output: &std::path::Path) -> io::Result<()> {
        std::fs::write(output.join("refresh-counts.txt"), self.counts() + "\n")?;
        let Some(measurement) = &self.measurement else {
            return Ok(());
        };
        std::fs::write(
            output.join("refresh-interval.tsv"),
            format!(
                "start_media_seconds\tend_media_seconds\n{:.9}\t{:.9}\n",
                measurement.start, measurement.end
            ),
        )?;
        let mut file =
            io::BufWriter::new(std::fs::File::create(output.join("refresh-account.tsv"))?);
        writeln!(
            file,
            "target_media_seconds\tpresent_call_media_seconds\tsubmission_id\tinterval_call_media_seconds\tinterval_submission_id\tplace\trequest_place"
        )?;
        for row in &measurement.rows {
            let columns = |present: Option<Present>| {
                present.map_or_else(
                    || "\t".to_owned(),
                    |present| format!("{:.9}\t{}", present.time, present.submission),
                )
            };
            writeln!(
                file,
                "{:.9}\t{}\t{}\t{}\t{}",
                row.target,
                columns(row.requested_present),
                columns(row.interval_present),
                row.unserved().map_or("served", Place::name),
                row.place.name(),
            )?;
        }
        file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::{Account, Place};

    const PERIOD: f64 = 0.125;

    fn call(account: &mut Account, target: f64, arrived: f64, presented: f64) {
        account.begin(target, arrived);
        account.present(presented, 1);
        account.complete(Place::EncodeSubmit, Some((presented, 1)));
    }

    #[test]
    fn serves_one_new_present_in_each_interval() {
        let mut account = Account::default();
        for tick in 1..=3 {
            let target = f64::from(tick) * PERIOD;
            account.callback(target, PERIOD);
            call(&mut account, target, target - 0.10, target - 0.01);
        }
        account.finish();
        assert_eq!((account.opportunities, account.served), (3, 3));
        assert_eq!(account.unserved, [0; 5]);
        assert!(account.measurement.is_none());
    }

    #[test]
    fn a_skipped_callback_has_its_own_opportunity() {
        let mut account = Account::default();
        account.measure(0.0, 1.0);
        account.callback(PERIOD, PERIOD);
        call(&mut account, PERIOD, 0.01, 0.10);
        account.callback(PERIOD * 3.0, PERIOD);
        call(&mut account, PERIOD * 3.0, 0.27, 0.32);
        account.finish();
        assert_eq!((account.opportunities, account.served), (3, 2));
        assert_eq!(
            account.measurement.unwrap().rows[1].unserved(),
            Some(Place::DisplayLink)
        );
    }

    #[test]
    fn fixed_rate_counts_a_skipped_callback_across_a_phase_shift() {
        let mut account = Account::default();
        account.set_fixed_rate(true);
        account.measure(0.0, 1.0);
        account.callback(PERIOD, PERIOD);
        call(&mut account, PERIOD, 0.01, 0.10);
        let target = PERIOD * 2.74;
        account.callback(target, PERIOD);
        call(&mut account, target, 0.27, 0.32);
        account.finish();
        let rows = account.measurement.unwrap().rows;
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].unserved(), Some(Place::DisplayLink));
    }

    #[test]
    fn numbered_window_admission_exports_the_accounts_gap_and_projection_boundaries() {
        let mut account = Account::default();
        account.set_fixed_rate(true);
        account.measure(0.0, 1.0);
        let first = account.callback(2.0 * PERIOD, PERIOD);
        assert_eq!(first.start, Some(PERIOD));
        assert_eq!(first.first_end, Some(2.0 * PERIOD));
        // Work projects one period, but the next callback is three opportunities
        // later and changes phase. It confirms the first synthesized deadline.
        let projected = account.admit(2.0 * PERIOD, 2.1 * PERIOD, Some(PERIOD));
        assert_eq!(projected.target.to_bits(), (3.0 * PERIOD).to_bits());
        account.present(3.1 * PERIOD, 7);
        let target = 5.25 * PERIOD;
        let interval = account.callback(target, PERIOD);
        assert_eq!(interval.first_end, Some(3.25 * PERIOD));
        assert_eq!(interval.start, Some(4.25 * PERIOD));
        let duplicate = account.callback(target, PERIOD);
        assert!(duplicate.start.is_none() && duplicate.first_end.is_none());
        account.complete(Place::EncodeSubmit, Some((3.1 * PERIOD, 7)));
        account.finish();
        let rows = account.measurement.unwrap().rows;
        assert_eq!(rows[1].target.to_bits(), (3.25 * PERIOD).to_bits());
        assert_eq!(rows[1].interval_present.unwrap().submission, 7);
        assert!(rows.last().unwrap().interval_present.is_none());
    }

    #[test]
    fn an_expired_request_is_placed_by_its_arrival() {
        let mut account = Account::default();
        account.callback(PERIOD, PERIOD);
        call(&mut account, PERIOD, 0.13, 0.15);
        account.callback(2.0 * PERIOD, PERIOD);
        account.finish();
        assert_eq!((account.opportunities, account.served), (2, 1));
        assert_eq!(account.unserved[Place::LateRequest as usize], 1);
    }

    #[test]
    fn a_frame_slot_refusal_can_arrive_after_its_opportunity_closed() {
        let mut account = Account::default();
        account.measure(0.0, 1.0);
        account.callback(PERIOD, PERIOD);
        account.begin(PERIOD, 0.04);
        account.callback(2.0 * PERIOD, PERIOD);
        account.complete(Place::FrameSlot, None);
        account.finish();
        assert_eq!(account.unserved[Place::FrameSlot as usize], 1);
        assert_eq!(
            account.measurement.unwrap().rows[0].unserved(),
            Some(Place::FrameSlot)
        );
    }

    #[test]
    fn numbered_window_admission_accounts_for_the_interval_of_another_requests_present() {
        for another_present in [None, Some((0.20, 7))] {
            let mut account = Account::default();
            account.set_fixed_rate(true);
            account.measure(0.0, 1.0);
            account.callback(PERIOD, PERIOD);
            // Request 3 is timely but calls present into request 4's interval.
            account.admit(PERIOD, 0.04, Some(PERIOD));
            account.callback(2.0 * PERIOD, PERIOD);
            if let Some((time, submission)) = another_present {
                account.present(time, submission);
            }
            account.complete(Place::EncodeSubmit, another_present);
            let fourth = account.admit(2.0 * PERIOD, 0.21, Some(PERIOD));
            assert_eq!(fourth.target.to_bits(), (2.0 * PERIOD).to_bits());
            assert_eq!(fourth.interval_served, another_present.is_some());
            account.complete(
                if fourth.interval_served {
                    Place::EncodeSubmit
                } else {
                    Place::FrameSlot
                },
                None,
            );
            account.finish();

            let rows = account.measurement.unwrap().rows;
            assert!(rows[1].requested_present.is_none());
            assert_eq!(
                rows[1]
                    .interval_present
                    .map(|present| (present.time, present.submission)),
                another_present
            );
            assert_eq!(
                rows[1].unserved(),
                another_present.is_none().then_some(Place::FrameSlot)
            );
        }
    }

    #[test]
    fn encoding_that_passes_the_target_serves_the_interval_of_the_call() {
        let mut account = Account::default();
        account.measure(0.0, 1.0);
        account.callback(PERIOD, PERIOD);
        account.begin(PERIOD, 0.04);
        account.callback(2.0 * PERIOD, PERIOD);
        account.present(0.15, 7);
        account.complete(Place::EncodeSubmit, Some((0.15, 7)));
        account.finish();
        assert_eq!(account.unserved[Place::EncodeSubmit as usize], 1);
        let rows = account.measurement.unwrap().rows;
        assert_eq!(rows[0].requested_present.unwrap().submission, 7);
        assert!(rows[0].interval_present.is_none());
        assert_eq!(rows[1].interval_present.unwrap().submission, 7);
        assert!(rows[1].unserved().is_none());
    }

    #[test]
    fn projected_submission_miss_keeps_both_the_callback_and_actual_call() {
        // Valley request 535 was admitted for the next deadline. It called
        // present after that deadline, while the next callback was current.
        let mut account = Account::default();
        account.set_fixed_rate(true);
        account.measure(0.0, 1.0);
        account.callback(PERIOD, PERIOD);
        let admission = account.admit(PERIOD, 0.13, Some(PERIOD));
        assert_eq!(admission.target.to_bits(), (2.0 * PERIOD).to_bits());
        account.callback(2.0 * PERIOD, PERIOD);
        account.callback(3.0 * PERIOD, PERIOD);
        account.present(0.27, 279);
        account.complete(Place::EncodeSubmit, Some((0.27, 279)));
        account.finish();

        assert_eq!((account.opportunities, account.served), (3, 1));
        assert_eq!(account.unserved, [0, 1, 0, 0, 1]);
        let rows = account.measurement.unwrap().rows;
        assert_eq!(rows[0].unserved(), Some(Place::LateRequest));
        assert_eq!(rows[0].requested_present.unwrap().submission, 279);
        assert_eq!(rows[1].unserved(), Some(Place::EncodeSubmit));
        assert!(rows[1].requested_present.is_none());
        assert_eq!(rows[2].interval_present.unwrap().submission, 279);
    }

    #[test]
    fn projected_refusal_is_applied_when_the_next_callback_confirms_the_interval() {
        // Valley request 715 found both slots occupied and completed before
        // the projected deadline. Also cover a shifted real deadline.
        for place in [Place::FrameSlot, Place::Drawable] {
            let mut account = Account::default();
            account.set_fixed_rate(true);
            account.measure(0.0, 1.0);
            account.callback(PERIOD, PERIOD);
            account.admit(PERIOD, 0.13, Some(PERIOD));
            account.complete(place, None);
            account.callback(0.249, PERIOD);
            // A later request for this interval expires without overwriting
            // the failure already recorded by the earlier attempt.
            account.begin(0.249, 0.250);
            account.complete(Place::EncodeSubmit, None);
            account.finish();

            assert_eq!(account.unserved[place as usize], 1);
            let rows = account.measurement.unwrap().rows;
            assert_eq!(rows[0].unserved(), Some(Place::LateRequest));
            assert_eq!(rows[1].unserved(), Some(place));
        }
    }

    #[test]
    fn a_projection_attributes_only_the_attempted_interval_across_link_gaps() {
        for (arrived, next, expected) in [
            (
                0.13,
                0.5,
                vec![Place::FrameSlot, Place::DisplayLink, Place::LateRequest],
            ),
            (0.245, 0.24, vec![Place::LateRequest]),
        ] {
            let mut account = Account::default();
            account.set_fixed_rate(true);
            account.measure(0.0, 1.0);
            account.callback(PERIOD, PERIOD);
            account.admit(PERIOD, arrived, Some(PERIOD));
            account.complete(Place::FrameSlot, None);
            account.callback(next, PERIOD);
            account.finish();

            let rows = account.measurement.unwrap().rows;
            assert_eq!(rows[0].unserved(), Some(Place::LateRequest));
            assert_eq!(
                rows[1..]
                    .iter()
                    .filter_map(|row| row.unserved())
                    .collect::<Vec<_>>(),
                expected
            );
        }
    }

    #[test]
    fn the_next_fixed_rate_request_can_reuse_a_present_already_in_its_interval() {
        let mut account = Account::default();
        account.set_fixed_rate(true);
        account.callback(PERIOD, PERIOD);
        assert!(!account.begin(PERIOD, 0.04));
        account.present(0.15, 7);
        account.complete(Place::EncodeSubmit, Some((0.15, 7)));

        account.callback(2.0 * PERIOD, PERIOD);
        assert!(account.begin(2.0 * PERIOD, 0.17));
        account.complete(Place::EncodeSubmit, None);

        account.callback(3.0 * PERIOD, PERIOD);
        assert!(!account.begin(3.0 * PERIOD, 0.3));
        account.present(0.34, 8);
        account.complete(Place::EncodeSubmit, Some((0.34, 8)));
        account.finish();
        assert_eq!((account.opportunities, account.served), (3, 2));
        assert_eq!(account.unserved[Place::EncodeSubmit as usize], 1);
    }

    #[test]
    fn only_the_measured_interval_keeps_rows() {
        let mut account = Account::default();
        account.measure(2.0, 1.0);
        for tick in 1..=80 {
            account.callback(f64::from(tick) * PERIOD, PERIOD);
        }
        account.finish();
        assert_eq!(account.opportunities, 80);
        let rows = account.measurement.unwrap().rows;
        assert_eq!(rows.len(), 8);
        assert_eq!(rows[0].target, 2.0);
        assert_eq!(rows[7].target, 3.0 - PERIOD);
    }

    #[test]
    fn an_early_callback_does_not_lose_a_present_in_the_previous_interval() {
        let mut account = Account::default();
        account.measure(0.0, 1.0);
        account.callback(PERIOD, PERIOD);
        account.begin(PERIOD, 0.04);
        account.callback(PERIOD * 2.0, PERIOD);
        account.present(0.12, 3);
        account.complete(Place::EncodeSubmit, Some((0.12, 3)));
        account.finish();
        assert_eq!(account.served, 1);
        assert_eq!(account.unserved[Place::LateRequest as usize], 1);
        let rows = account.measurement.unwrap().rows;
        assert_eq!(rows[0].interval_present.unwrap().submission, 3);
        assert_eq!(rows[0].requested_present.unwrap().submission, 3);
    }

    #[test]
    fn an_old_request_records_its_present_against_the_original_target() {
        let mut account = Account::default();
        account.measure(0.0, 1.0);
        for tick in 1..=4 {
            account.callback(f64::from(tick) * PERIOD, PERIOD);
        }
        call(&mut account, PERIOD, 0.41, 0.42);
        account.finish();
        assert_eq!(account.served, 1);
        let rows = account.measurement.unwrap().rows;
        assert_eq!(rows[0].requested_present.unwrap().submission, 1);
        assert_eq!(rows[0].unserved(), Some(Place::LateRequest));
        assert_eq!(rows[3].interval_present.unwrap().submission, 1);
    }

    #[test]
    fn two_presents_in_one_interval_do_not_serve_it() {
        let mut account = Account::default();
        account.callback(PERIOD, PERIOD);
        call(&mut account, PERIOD, 0.01, 0.14);
        account.callback(2.0 * PERIOD, PERIOD);
        call(&mut account, 2.0 * PERIOD, 0.16, 0.20);
        account.finish();
        assert_eq!(account.served, 0);
        assert_eq!(account.unserved[Place::EncodeSubmit as usize], 2);
    }

    #[test]
    fn learning_an_interval_releases_pending_space_for_the_next_present() {
        let mut account = Account::default();
        account.measure(0.0, 1.0);
        account.callback(PERIOD, PERIOD);

        account.begin(PERIOD, 0.1);
        account.present(0.27, 1);
        account.complete(Place::EncodeSubmit, Some((0.27, 1)));
        account.callback(2.0 * PERIOD, PERIOD);
        account.begin(2.0 * PERIOD, 0.27);
        account.present(0.28, 2);
        account.complete(Place::EncodeSubmit, Some((0.28, 2)));
        account.callback(3.0 * PERIOD, PERIOD);
        account.begin(3.0 * PERIOD, 0.36);
        account.present(0.39, 3);
        account.complete(Place::EncodeSubmit, Some((0.39, 3)));
        account.callback(4.0 * PERIOD, PERIOD);
        account.finish();

        assert_eq!(account.excess_presents, 0);
        let rows = account.measurement.unwrap().rows;
        assert!(rows[2].multiple);
        assert_eq!(rows[3].interval_present.unwrap().submission, 3);
        assert_eq!(rows[3].unserved(), None);
    }
}
