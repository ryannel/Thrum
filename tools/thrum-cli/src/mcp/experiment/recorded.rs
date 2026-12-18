//! Offer an ordinary experiment plan for button holds and digital steering.
//! Leave a range intact if a roster change, analogue value, partial hold or
//! more complex edge pattern can't be expressed by timed tool input.
use std::collections::BTreeMap;

use super::{Plan, Value, json};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Control {
    Button(bool),
    Axis(i8),
}

impl Control {
    fn idle(self) -> bool {
        matches!(self, Self::Button(false) | Self::Axis(0))
    }

    fn read(value: &Value) -> Option<Self> {
        let fields = value.as_object()?;
        if fields.len() == 1 {
            let axis = match value["0"].as_f64()? {
                -1.0 => -1,
                0.0 => 0,
                1.0 => 1,
                _ => return None,
            };
            return Some(Self::Axis(axis));
        }
        if fields.len() != 4 {
            return None;
        }
        Some(Self::Button(value["held"].as_bool()?))
    }

    fn changed(self, next: &Value) -> Option<Self> {
        let after = Self::read(next)?;
        match (self, after) {
            (Self::Axis(_), Self::Axis(_)) => Some(after),
            (Self::Button(was), Self::Button(now))
                if next["pressed"] == (!was && now)
                    && next["released"] == (was && !now)
                    && next["presses"] == u8::from(!was && now) =>
            {
                Some(after)
            }
            _ => None,
        }
    }
}

pub(in crate::mcp) fn recorded_plan(range: &Value) -> Option<Value> {
    let initial = range["initial"].as_object()?;
    for map in initial.values() {
        for field in map.as_object()?.values() {
            if !Control::read(field)?.idle() {
                return None;
            }
        }
    }
    let mut held = BTreeMap::new();
    let mut actions = Vec::new();
    for change in range["changes"].as_array()? {
        let at = change["at"].as_u64()?;
        for delta in change["actions"].as_array()? {
            let path = delta["path"].as_str()?;
            let (seat, map) = path.split_once('/')?;
            let seat = seat.parse::<u8>().ok()?;
            let before = delta["before"].as_object()?;
            let after = delta["after"].as_object()?;
            if before.len() != after.len() || !initial.contains_key(path) {
                return None;
            }
            for (field, value) in before {
                let prior = Control::read(value)?;
                let next = prior.changed(after.get(field)?)?;
                if prior == next {
                    continue;
                }
                let key = (path, field);
                if !prior.idle() {
                    let start = held.remove(&key)?;
                    let ticks = at.checked_sub(start)?;
                    let edit = match prior {
                        Control::Button(_) => json!({"kind":"hold"}),
                        Control::Axis(x) => json!({"kind":"steer","x":x}),
                    };
                    if actions.len() == 32 {
                        return None;
                    }
                    actions.push(json!({"seat":seat,"map":map,"field":field,
                        "edit":edit,"at":start,"ticks":ticks}));
                }
                if !next.idle() {
                    held.insert(key, at);
                }
            }
        }
    }
    if !held.is_empty() || actions.is_empty() {
        return None;
    }
    actions.sort_by_key(|step| step["at"].as_u64());
    let plan = json!({"frames":[range["ticks"]],"actions":actions});
    Plan::parse(&plan, None).ok()?;
    // The optional plan shares the trace's reply budget.
    (range.to_string().len() + plan.to_string().len() + 256 <= 256 * 1024).then_some(plan)
}

#[cfg(test)]
mod tests {
    use super::{Value, json, recorded_plan};

    fn button(down: bool, pressed: bool, released: bool) -> Value {
        json!({"held":down,"presses":u8::from(pressed),"pressed":pressed,"released":released})
    }

    fn trace(steps: &[(u64, Value)]) -> Value {
        let map = "2/port::Pilot";
        let initial = &steps[0].1;
        let changes:Vec<_>=steps.windows(2).map(|pair| {
            json!({"at":pair[1].0,"actions":[{"path":map,"before":pair[0].1,"after":pair[1].1}]})
        }).collect();
        json!({"initial":{map:initial},"changes":changes,"ticks":12})
    }

    #[test]
    fn button_and_opposite_axes_retain_their_offsets_durations_seat_and_map() {
        let sample = |button: Value, x: f64| json!({"cast":button,"wheel":{"0":x}});
        let idle = sample(button(false, false, false), 0.0);
        let range = trace(&[
            (0, idle.clone()),
            (0, sample(button(true, true, false), 0.0)),
            (1, sample(button(true, false, false), -1.0)),
            (3, sample(button(false, false, true), -1.0)),
            (4, sample(button(false, false, false), -1.0)),
            (7, sample(button(false, false, false), 1.0)),
            (9, idle),
        ]);
        assert_eq!(
            recorded_plan(&range),
            Some(json!({"frames":[12],"actions":[
                {"at":0,"seat":2,"map":"port::Pilot","field":"cast","ticks":3,"edit":{"kind":"hold"}},
                {"at":1,"seat":2,"map":"port::Pilot","field":"wheel","ticks":6,"edit":{"kind":"steer","x":-1}},
                {"at":7,"seat":2,"map":"port::Pilot","field":"wheel","ticks":2,"edit":{"kind":"steer","x":1}}
            ]}))
        );
    }

    #[test]
    fn never_guess_a_partial_hold_an_analogue_turn_or_multiple_edges() {
        let axis = |x: f64| json!({"wheel":{"0":x}});
        let key = |button: Value| json!({"cast":button});
        let up = key(button(false, false, false));
        let press = key(button(true, true, false));
        let cases = [
            trace(&[(0, axis(1.)), (3, axis(0.))]),
            trace(&[(0, axis(0.)), (2, axis(0.5)), (4, axis(0.))]),
            trace(&[(0, up.clone()), (1, press.clone())]),
            trace(&[
                (0, up.clone()),
                (1, press),
                (2, key(button(false, true, true))),
            ]),
            trace(&[
                (0, up.clone()),
                (1, key(button(false, true, false))),
                (2, up),
            ]),
            trace(&[(0, axis(0.)), (2, Value::Null)]),
        ];
        for range in cases {
            assert_eq!(recorded_plan(&range), None);
        }
    }
}
