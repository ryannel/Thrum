//! Overlay execution: a second, light choice and routine running beside the main routine,
//! writing only the overlay layer of look, gesture and reach, never moving the body and never
//! ending the main routine.

use crate::{Entity, Mind, Scoring, ThinkView, Why, think};

use super::{
    cursor::Overlay,
    exec::{ActInput, ActOutbox, ActState, act_character},
    record::Doing,
    types::RoutineSet,
    wants::{CharacterWants, OverlayWants},
};

/// Run the think pass for a character's overlay on its own cadence, bonus and minimum stay.
///
/// Never touches the character's main choice or main routine.
pub fn think_overlay<State, Val>(
    character: Entity,
    overlay: &mut Overlay<State, Val>,
    tick: u64,
    mind: &Mind<'_>,
    scoring: &mut Scoring,
    score: impl FnOnce(&ThinkView, &mut Scoring),
    why: Option<&mut Why>,
) -> bool {
    let last_failure = overlay.cursor.last_failure;
    let ran = think(
        character,
        &mut overlay.choice,
        tick,
        mind,
        scoring,
        |view, s| {
            let view = ThinkView {
                last_failure,
                ..*view
            };
            score(&view, s);
        },
        why,
    );
    if ran {
        overlay.cursor.last_think_tick = tick;
        overlay.cursor.last_failure = None;
    }
    ran
}

/// Run the act pass for a character's overlay.
///
/// Steps `overlay.cursor` using `overlay_routines` and writes ONLY `wants.overlay` (`look`,
/// `gesture`, `reach`). Never alters `wants.step`, `wants.rule`, the main routine, or the main
/// choice.
pub fn act_overlay<Ctx, Char, State, Val, Evt>(
    overlay_routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    overlay: &mut Overlay<State, Val>,
    wants: &mut CharacterWants,
    target: (&mut Char, &mut ActOutbox<Evt>, Option<&mut Doing>),
) where
    State: Default,
    Val: Default,
{
    let (char_data, outbox, mut doing) = target;
    let mut scratch_wants = CharacterWants::default();
    let mut state = ActState::new(&mut overlay.cursor, &mut scratch_wants, char_data, outbox)
        .with_choice(&mut overlay.choice)
        .with_doing(doing.as_deref_mut());
    act_character(overlay_routines, input, &mut state);
    if let Some(d) = doing {
        d.mover = None;
    }
    wants.overlay = OverlayWants {
        look: scratch_wants.step.look,
        gesture: scratch_wants.step.gesture,
        reach: scratch_wants.step.reach,
    };
}
