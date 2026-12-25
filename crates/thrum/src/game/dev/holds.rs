//! What a tool holds of the controls, across a code reload that makes a new page or a new app.
//!
//! The world comes with the input that its last tick read, so a key that was down is down. Only the link knows
//! that a tool holds it, and for how many ticks more.

use serde::{Deserialize, Serialize};

use super::TestGame;
use crate::{
    Aim, Angle, Heading, Player,
    dev::{ActionEdit, LinkedAction, SeatAction},
    num,
    player::RecordingPlayer,
};

/// One control that a tool holds, as the page or the app after it takes it over.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Held {
    #[serde(with = "RecordingPlayer")]
    player: Player,
    map: String,
    field: String,
    edit: Edit,
    ticks: Option<u32>,
    epoch: Option<u64>,
}

/// The edits that last. Angles are in turns.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Edit {
    Hold,
    Steer(f32, f32),
    Heading(f32),
    Aim(f32, f32),
    Zoom(f32),
}

impl Held {
    fn of(held: &LinkedAction) -> Option<Self> {
        let edit = match held.action.edit {
            ActionEdit::Hold { .. } => Edit::Hold,
            ActionEdit::Steer { x, y } => Edit::Steer(x, y),
            ActionEdit::Heading { angle } => Edit::Heading(angle.turns_f32()),
            ActionEdit::Aim { aim } => Edit::Aim(aim.yaw.turns_f32(), aim.pitch.turns_f32()),
            ActionEdit::Zoom { times } => Edit::Zoom(times),
            // They are over with the tick that reads them.
            ActionEdit::Press | ActionEdit::Release => return None,
        };
        Some(Self {
            player: held.player,
            map: held.action.map.clone(),
            field: held.action.field.clone(),
            edit,
            ticks: held.action.ticks,
            epoch: held.epoch,
        })
    }
}

impl TestGame {
    /// What the attached tool holds now.
    pub(in crate::game) fn held_by_the_tool(&self) -> Vec<Held> {
        let held = self.dev_link.iter().flat_map(|link| &link.actions);
        held.filter_map(Held::of).collect()
    }

    /// Give a tool that has attached what it held in the game before this one. An action that the new code
    /// no longer has is dropped.
    pub(super) fn hold_again(&mut self) {
        if self.dev_link.is_none() {
            return;
        }
        for held in std::mem::take(&mut self.held_before) {
            let turns = |turns| Angle::turns(num(turns));
            let action = SeatAction {
                seat: held.player.seat(),
                map: held.map,
                field: held.field,
                edit: match held.edit {
                    Edit::Hold => ActionEdit::Hold { edge: false },
                    Edit::Steer(x, y) => ActionEdit::Steer { x, y },
                    Edit::Heading(angle) => ActionEdit::Heading {
                        angle: Heading::of(turns(angle)).angle(),
                    },
                    Edit::Aim(yaw, pitch) => ActionEdit::Aim {
                        aim: Aim::of(turns(yaw), turns(pitch)),
                    },
                    Edit::Zoom(times) => ActionEdit::Zoom { times },
                },
                ticks: held.ticks,
            };
            let known = self.sampler.validate_dev_control(held.player, &action);
            if let (Ok((_, context, _)), Some(link)) = (known, &mut self.dev_link) {
                link.actions.push(LinkedAction {
                    action,
                    player: held.player,
                    context,
                    epoch: held.epoch,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use serde_json::json;

    use crate::{TestGame, prelude::*};

    #[derive(Actions)]
    struct Walk {
        #[bind(Key::D)]
        right: Button,
        #[bind(Keys::A_D)]
        go: Axis,
    }

    #[derive(Resource, Default)]
    struct Steps(u32, u32);

    #[expect(clippy::needless_pass_by_value, reason = "rules do so too")]
    fn walk(input: Inputs<'_, Walk>, mut steps: ResMut<'_, Steps>) {
        let walk = input.of(Player::FIRST);
        steps.0 += u32::from(walk.right.held);
        steps.1 += u32::from(walk.go > Num::ZERO);
    }

    fn yard() -> Game {
        Game::new("Yard")
            .resource(Steps::default())
            .scene(|scene: &mut Scene| scene.rules(walk))
    }

    fn attach(game: &mut TestGame) -> Result<TcpListener> {
        let tool = TcpListener::bind("127.0.0.1:0").expect("a socket");
        game.__dev_connect(tool.local_addr().expect("its address"))?;
        Ok(tool)
    }

    /// Hold for so many ticks, run two of them, reload onto a new page with a link of its own, and run on.
    fn steps(ticks: Option<u32>) -> Result<(u32, u32)> {
        let mut before = yard().test()?;
        let tool = attach(&mut before)?;
        for (field, edit) in [
            ("right", json!({"kind": "hold"})),
            ("go", json!({"kind": "steer", "x": 1})),
        ] {
            let edit =
                json!({"seat": 0, "map": "Walk", "field": field, "edit": edit, "ticks": ticks});
            before.queue_dev_action(serde_json::from_value(edit).expect("an edit"))?;
        }
        before.step_ticks(2)?;
        let handoff = before.__take_reload_handoff()?;
        drop(tool);
        let (mut after, kept, ..) = yard().__start_for_reload(&handoff)?;
        assert!(kept);
        let _tool = attach(&mut after)?;
        after.step_ticks(6)?;
        let steps = after.resource::<Steps>()?;
        Ok((steps.0, steps.1))
    }

    #[test]
    fn a_hold_that_runs_out_as_the_code_reloads_is_let_go_on_the_new_page() -> Result {
        assert_eq!(steps(Some(2))?, (2, 2));
        assert_eq!(steps(Some(5))?, (5, 5));
        assert_eq!(steps(None)?, (8, 8));
        Ok(())
    }
}
