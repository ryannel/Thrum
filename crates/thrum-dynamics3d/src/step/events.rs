//! Partner-level contact and sensor event aggregation and dominant-entry selection.
use thrum_core::{StableId, profile::Number as N};
use thrum_sim3d::Vector3;

use super::solver::Constraint;
use crate::contacts::{
    ContactEntry, ContactEvent, ContactEventKind, ContactKey, ContactPartner, SensorOverlap,
    event_id,
};

/// Summary of one touching sub-shape constraint entry for partner-level aggregation.
#[derive(Clone, Copy, Debug)]
pub(super) struct TouchingEntry {
    pub(super) key: ContactKey,
    pub(super) point: Vector3,
    pub(super) normal: Vector3,
    pub(super) speed: N,
    pub(super) impulse: N,
}

/// Summarise a touching contact for its partner's events: the middle of the points that touch,
/// and the fastest of them.
pub(super) fn touching_entry(contact: &Constraint, entry: &ContactEntry) -> TouchingEntry {
    let mut middle = Vector3::ZERO;
    let mut count = 0_i32;
    let mut speed = N::ZERO;
    for point in contact.points().iter().filter(|point| point.touches()) {
        middle = middle + point.position;
        count += 1;
        speed = speed.max(-point.relative_velocity);
    }
    TouchingEntry {
        key: contact.key,
        point: middle / N::from_i32(count.max(1)),
        normal: contact.normal,
        speed,
        impulse: entry.solved_impulse,
    }
}

/// Aggregated partner-level contact data for one `(a, partner)` group.
#[derive(Clone, Copy, Debug)]
struct PartnerContact {
    a: StableId,
    partner: ContactPartner,
    point: Vector3,
    normal: Vector3,
    speed: N,
    impulse: N,
}

/// Aggregate touching sub-shape entries by `(a, partner)` and emit canonical events
/// (`Begin`, `Pressed`, `End` for solid partners; `Begin`, `End` with zero geometry for
/// sensors) into `out`.
pub(super) fn emit_partner_events(
    tick: u64,
    report_threshold: N,
    touching_before: &[ContactKey],
    prev_sensors: &[SensorOverlap],
    touching_entries: &[TouchingEntry],
    curr_sensors: &[SensorOverlap],
    out: &mut Vec<ContactEvent>,
) {
    out.clear();

    // 1. Collect sorted unique previously touching solid partners.
    let mut prev_solid: Vec<(StableId, ContactPartner)> =
        touching_before.iter().map(|key| key.partner()).collect();
    prev_solid.dedup();

    // 2. Group currently touching solid entries by `(a, partner)` (already sorted by key).
    let mut curr_solid: Vec<PartnerContact> = Vec::new();
    let mut start = 0;
    while start < touching_entries.len() {
        let partner_key = touching_entries[start].key.partner();
        let mut end = start + 1;
        while end < touching_entries.len() && touching_entries[end].key.partner() == partner_key {
            end += 1;
        }
        curr_solid.push(aggregate_group(&touching_entries[start..end]));
        start = end;
    }

    // 3. Emit solid events and sensor events into `out`, then sort by canonical `(a, partner, kind)`.
    emit_solid_transitions(tick, report_threshold, &prev_solid, &curr_solid, out);
    emit_sensor_transitions(tick, prev_sensors, curr_sensors, out);

    // Canonical order: `(a, partner)` ascending (`Body(b)` before `LevelPiece(piece)`),
    // and `Begin`, `Pressed`, `End` within a pair.
    out.sort_unstable_by(|x, y| {
        x.a.cmp(&y.a)
            .then_with(|| x.partner.cmp(&y.partner))
            .then_with(|| x.kind.cmp(&y.kind))
            .then_with(|| x.sensor.cmp(&y.sensor))
    });
}

fn aggregate_group(group: &[TouchingEntry]) -> PartnerContact {
    let (a, partner) = group[0].key.partner();
    let total_impulse = group.iter().fold(N::ZERO, |sum, e| sum + e.impulse);

    // Pick the directional-impulse dominant touching entry e*:
    // D_e = sum_{f: n_f . n_e > 0} (n_f . n_e) * J_f
    // Ties broken by J_e, then approach speed, then smallest canonical entry key.
    let mut best_idx = 0;
    let mut best_dir = directional_impulse(group, 0);
    for i in 1..group.len() {
        let dir = directional_impulse(group, i);
        let cand = &group[i];
        let best = &group[best_idx];
        let better = if dir != best_dir {
            dir > best_dir
        } else if cand.impulse != best.impulse {
            cand.impulse > best.impulse
        } else if cand.speed != best.speed {
            cand.speed > best.speed
        } else {
            cand.key < best.key
        };
        if better {
            best_idx = i;
            best_dir = dir;
        }
    }

    let dom = &group[best_idx];
    PartnerContact {
        a,
        partner,
        point: dom.point,
        normal: dom.normal,
        speed: dom.speed,
        impulse: total_impulse,
    }
}

fn directional_impulse(group: &[TouchingEntry], idx: usize) -> N {
    let n_e = group[idx].normal;
    group.iter().fold(N::ZERO, |acc, f| {
        let align = f.normal.dot(n_e);
        if align > N::ZERO {
            acc + align * f.impulse
        } else {
            acc
        }
    })
}

fn emit_solid_transitions(
    tick: u64,
    report_threshold: N,
    prev: &[(StableId, ContactPartner)],
    curr: &[PartnerContact],
    out: &mut Vec<ContactEvent>,
) {
    let mut pi = 0;
    let mut ci = 0;
    while pi < prev.len() || ci < curr.len() {
        let ord = match (prev.get(pi), curr.get(ci)) {
            (Some(&p), Some(c)) => p.cmp(&(c.a, c.partner)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => break,
        };
        match ord {
            std::cmp::Ordering::Less => {
                let (a, partner) = prev[pi];
                out.push(zero_event(tick, a, partner, ContactEventKind::End, false));
                pi += 1;
            }
            std::cmp::Ordering::Greater => {
                let c = &curr[ci];
                out.push(solid_event(tick, c, ContactEventKind::Begin));
                if c.impulse > report_threshold {
                    out.push(solid_event(tick, c, ContactEventKind::Pressed));
                }
                ci += 1;
            }
            std::cmp::Ordering::Equal => {
                let c = &curr[ci];
                if c.impulse > report_threshold {
                    out.push(solid_event(tick, c, ContactEventKind::Pressed));
                }
                pi += 1;
                ci += 1;
            }
        }
    }
}

fn emit_sensor_transitions(
    tick: u64,
    prev: &[SensorOverlap],
    curr: &[SensorOverlap],
    out: &mut Vec<ContactEvent>,
) {
    let mut pi = 0;
    let mut ci = 0;
    while pi < prev.len() || ci < curr.len() {
        let ord = match (prev.get(pi), curr.get(ci)) {
            (Some(p), Some(c)) => p.cmp(c),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => break,
        };
        match ord {
            std::cmp::Ordering::Less => {
                let s = prev[pi];
                out.push(zero_event(
                    tick,
                    s.a,
                    ContactPartner::Body(s.b),
                    ContactEventKind::End,
                    true,
                ));
                pi += 1;
            }
            std::cmp::Ordering::Greater => {
                let s = curr[ci];
                out.push(zero_event(
                    tick,
                    s.a,
                    ContactPartner::Body(s.b),
                    ContactEventKind::Begin,
                    true,
                ));
                ci += 1;
            }
            std::cmp::Ordering::Equal => {
                pi += 1;
                ci += 1;
            }
        }
    }
}

fn solid_event(tick: u64, c: &PartnerContact, kind: ContactEventKind) -> ContactEvent {
    ContactEvent {
        id: event_id(tick, c.a, c.partner, kind),
        kind,
        sensor: false,
        a: c.a,
        partner: c.partner,
        point: c.point,
        normal: c.normal,
        speed: c.speed,
        impulse: c.impulse,
    }
}

fn zero_event(
    tick: u64,
    a: StableId,
    partner: ContactPartner,
    kind: ContactEventKind,
    sensor: bool,
) -> ContactEvent {
    ContactEvent {
        id: event_id(tick, a, partner, kind),
        kind,
        sensor,
        a,
        partner,
        point: Vector3::ZERO,
        normal: Vector3::ZERO,
        speed: N::ZERO,
        impulse: N::ZERO,
    }
}
