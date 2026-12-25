//! The controls a game declares, and how somebody who knows nothing else of it tries them.

use thrum_playtest::explore::{Dice, Hands, Set, Shown, Stretch, Temper};

use crate::{
    Player, Result,
    dev::{ActionEdit, SeatAction},
    game::TestGame,
};

/// The eight ways to push a stick, written out so that every machine pushes it alike.
const EIGHT: [[f32; 2]; 8] = {
    let slant = std::f32::consts::FRAC_1_SQRT_2;
    [
        [1.0, 0.0],
        [slant, slant],
        [0.0, 1.0],
        [-slant, slant],
        [-1.0, 0.0],
        [-slant, -slant],
        [0.0, -1.0],
        [slant, -slant],
    ]
};

/// The most ticks a careful player holds anything.
const LONGEST: usize = 50;

impl TestGame {
    /// Every action that rules read, in the order of its declaration.
    pub(super) fn controls(&self) -> Vec<Hands> {
        let maps = self.authority.program.input.dev_actions();
        let text = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_owned();
        maps.as_array()
            .into_iter()
            .flatten()
            .flat_map(|map| {
                let fields = map["fields"].as_array().into_iter().flatten();
                fields.map(|field| Hands {
                    map: text(&map["map"]),
                    field: text(&field["name"]),
                    kind: text(&field["kind"]),
                })
            })
            // What a game made itself says of no way to work it.
            .filter(|control| control.kind != "value")
            .collect()
    }

    /// Hold the controls so from the next tick on. `held` is how they are held now.
    /// Whatever has no entry there may be held any way.
    pub(super) fn hold_all(
        &mut self,
        controls: &[Hands],
        held: &mut Vec<Option<Set>>,
        sets: &[Set],
    ) -> Result {
        held.resize(controls.len(), None);
        let player = self.first_here();
        for (index, control) in controls.iter().enumerate() {
            let set = sets.get(index).copied().unwrap_or_default();
            if held[index] == Some(set) && set != Set::Press {
                continue;
            }
            let edit = match set {
                Set::Rest => ActionEdit::Release,
                Set::Press => ActionEdit::Press,
                Set::Hold => ActionEdit::Hold {
                    edge: held[index] != Some(Set::Hold),
                },
                Set::To([x, y]) => ActionEdit::Steer { x, y },
            };
            self.set_control(player, control, edit)?;
            // A press lets go by itself.
            held[index] = Some(if set == Set::Press { Set::Rest } else { set });
        }
        Ok(())
    }

    fn set_control(&mut self, player: Player, control: &Hands, edit: ActionEdit) -> Result {
        let action = SeatAction {
            seat: player.seat(),
            map: control.map.clone(),
            field: control.field.clone(),
            edit,
            ticks: None,
        };
        self.sampler.work_control(player, &action)
    }

    /// Do something on the game's screen, as it stands at this tick.
    pub(super) fn work_screen(&mut self, shown: &Shown) -> Result {
        match shown {
            // What a play came to without the picture before it may differ, so a control that is not
            // there is only not pressed.
            Shown::Click(label) => {
                let _absent = self.screen().click(label);
            }
            Shown::Any(draw) => {
                let labels = self.offered_labels();
                if let Some(label) = usize::try_from(*draw)
                    .ok()
                    .and_then(|draw| labels.get(draw.checked_rem(labels.len())?))
                {
                    let _absent = self.screen().click(label);
                }
            }
            Shown::Point(share) => {
                let window = self.screen.test_window.unwrap_or([1280.0, 720.0]);
                let at = [share[0] * window[0], share[1] * window[1]];
                self.screen.input.pointer(at, 0.0);
                self.screen_key(crate::Key::MouseLeft, true);
                self.draw(0.0)?;
                self.submit_screen_interface();
                self.screen_key(crate::Key::MouseLeft, false);
                self.draw(0.0)?;
                self.submit_screen_interface();
            }
        }
        Ok(())
    }

    /// What the screen offers to press.
    pub(super) fn offered_labels(&mut self) -> Vec<String> {
        if self.draw(0.0).is_err() {
            return Vec::new();
        }
        self.submit_screen_interface();
        let interface = self.screen.interface.get_mut();
        let labels = interface.controls().filter(|control| control.enabled);
        labels.map(|control| control.label.clone()).collect()
    }
}

/// How often to try each control, learned from what trying it led to.
#[derive(Clone, Debug, Default)]
pub(super) struct Habits {
    /// Attempts that used it, and those of them that found something new.
    tried: Vec<(f64, f64)>,
}

impl Habits {
    pub(super) fn learn(&mut self, hands: &[Stretch], found: bool) {
        for stretch in hands {
            self.tried
                .resize(self.tried.len().max(stretch.sets.len()), (0.0, 0.0));
        }
        for (index, tried) in self.tried.iter_mut().enumerate() {
            let used =
                |stretch: &Stretch| stretch.sets.get(index).is_some_and(|set| *set != Set::Rest);
            if hands.iter().any(used) {
                tried.0 += 1.0;
                tried.1 += f64::from(u8::from(found));
            }
        }
    }

    /// From a fifth, for a control that leads nowhere, to three for one that does.
    fn weight(&self, control: usize) -> f64 {
        let (all, new) = self
            .tried
            .iter()
            .fold((1.0, 1.0), |sum, tried| (sum.0 + tried.0, sum.1 + tried.1));
        let own = self.tried.get(control).copied().unwrap_or_default();
        // As many attempts as this are taken on trust.
        let trust = 20.0;
        let share = (own.1 + trust * new / all) / (own.0 + trust);
        (share * all / new).clamp(0.2, 3.0)
    }
}

/// Choose what to do for a while: which controls to hold, and for how many ticks.
pub(super) fn choose(
    controls: &[Hands],
    habits: &Habits,
    temper: Temper,
    held: &[Option<Set>],
    dice: &mut Dice,
) -> Stretch {
    let mut sets = vec![Set::Rest; controls.len()];
    // Where somebody looks stays where it was put.
    for (index, control) in controls.iter().enumerate() {
        if places_look(control) {
            sets[index] = held.get(index).copied().flatten().unwrap_or_default();
        }
    }
    let ticks = match temper {
        Temper::Careful => {
            let steers = pick(controls, habits, dice, is_steered);
            if let Some(index) = steers.filter(|_| dice.chance(0.9)) {
                sets[index] = steer(&controls[index], dice);
            }
            let looks = pick(controls, habits, dice, places_look);
            if let Some(index) = looks.filter(|_| dice.chance(0.15)) {
                sets[index] = steer(&controls[index], dice);
            }
            let buttons = pick(controls, habits, dice, is_button);
            if let Some(index) = buttons.filter(|_| dice.chance(0.45)) {
                sets[index] = if dice.chance(0.4) {
                    Set::Press
                } else {
                    Set::Hold
                };
            }
            8 + dice.below(LONGEST - 8)
        }
        Temper::Reckless => {
            for (index, control) in controls.iter().enumerate() {
                if is_button(control) {
                    let often = 0.45 * habits.weight(index).min(1.5);
                    if dice.chance(often) {
                        sets[index] = if dice.chance(0.6) {
                            Set::Press
                        } else {
                            Set::Hold
                        };
                    }
                } else if dice.chance(if places_look(control) { 0.2 } else { 0.85 }) {
                    sets[index] = steer(control, dice);
                }
            }
            1 + dice.below(14)
        }
    };
    Stretch {
        ticks: u32::try_from(ticks).unwrap_or(1),
        fresh: false,
        again: false,
        sets,
        shown: None,
    }
}

/// Every single thing a player can do with these controls, to see what each moves.
pub(super) fn each_alone(controls: &[Hands]) -> Vec<Vec<Set>> {
    let mut all = Vec::new();
    for (index, control) in controls.iter().enumerate() {
        let sets: &[Set] = match control.kind.as_str() {
            "button" => &[Set::Hold],
            "pull" => &[Set::To([1.0, 0.0])],
            "axis" => &[Set::To([1.0, 0.0]), Set::To([-1.0, 0.0])],
            "stick" => &[
                Set::To([1.0, 0.0]),
                Set::To([-1.0, 0.0]),
                Set::To([0.0, 1.0]),
                Set::To([0.0, -1.0]),
            ],
            _ => &[Set::To([0.25, 0.0])],
        };
        for set in sets {
            let mut one = vec![Set::Rest; controls.len()];
            one[index] = *set;
            all.push(one);
        }
    }
    all
}

/// One of the controls of this kind, each as often as trying it was worth it.
fn pick(
    controls: &[Hands],
    habits: &Habits,
    dice: &mut Dice,
    kind: fn(&Hands) -> bool,
) -> Option<usize> {
    let weights = controls.iter().enumerate().map(|(index, control)| {
        if kind(control) {
            habits.weight(index)
        } else {
            0.0
        }
    });
    dice.weighed(weights)
}

fn is_button(control: &Hands) -> bool {
    control.kind == "button"
}

fn places_look(control: &Hands) -> bool {
    matches!(control.kind.as_str(), "aim" | "heading" | "zoom")
}

fn is_steered(control: &Hands) -> bool {
    matches!(control.kind.as_str(), "stick" | "axis" | "pull")
}

/// A way to push it: mostly all the way in one of eight directions, as thumbs do.
fn steer(control: &Hands, dice: &mut Dice) -> Set {
    #[expect(clippy::cast_possible_truncation, reason = "a share needs no more")]
    let share = |dice: &mut Dice| dice.share() as f32;
    #[expect(clippy::cast_precision_loss, reason = "one of eight")]
    let eighth = |dice: &mut Dice| dice.below(8) as f32 / 8.0;
    match control.kind.as_str() {
        "stick" => {
            let [x, y] = EIGHT[dice.below(EIGHT.len())];
            let far = if dice.chance(0.85) { 1.0 } else { share(dice) };
            Set::To([x * far, y * far])
        }
        "axis" => {
            let far = if dice.chance(0.85) { 1.0 } else { share(dice) };
            Set::To([if dice.chance(0.5) { far } else { -far }, 0.0])
        }
        "pull" => Set::To([if dice.chance(0.8) { 1.0 } else { share(dice) }, 0.0]),
        "aim" => {
            let level = dice.chance(0.6);
            let pitch = if level {
                0.0
            } else {
                share(dice).mul_add(0.3, -0.15)
            };
            Set::To([eighth(dice), pitch])
        }
        // So many times larger, which is never none.
        "zoom" => Set::To([[0.5, 1.0, 2.0, 4.0][dice.below(4)], 0.0]),
        _ => Set::To([eighth(dice), 0.0]),
    }
}

/// The first `ticks` of what was played.
pub(super) fn cut(hands: &[Stretch], ticks: u64) -> Vec<Stretch> {
    let mut left = ticks;
    let mut kept = Vec::new();
    for stretch in hands {
        if left == 0 {
            break;
        }
        let ticks = u64::from(stretch.ticks).min(left);
        left -= ticks;
        kept.push(Stretch {
            ticks: u32::try_from(ticks).unwrap_or(u32::MAX),
            ..stretch.clone()
        });
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zoom_is_never_steered_to_nothing() {
        let control = Hands {
            map: "Eye".into(),
            field: "zoom".into(),
            kind: "zoom".into(),
        };
        let mut dice = Dice::of(&[1]);
        for _ in 0..50 {
            let Set::To([times, _]) = steer(&control, &mut dice) else {
                panic!("a zoom is steered")
            };
            assert!(times > 0.0);
        }
    }
}
