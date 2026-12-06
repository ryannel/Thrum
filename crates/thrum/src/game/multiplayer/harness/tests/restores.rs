use crate::game::multiplayer::tests::fixture_game;
use crate::prelude::*;

use super::super::{Link, TestMatch};

#[derive(Scene, Default)]
struct Running;

#[derive(Scene)]
struct Resumed;

#[derive(Save, Default)]
struct Checkpoint(List<u64, 8128>);

#[derive(Resource, Default)]
struct Live(u64);

#[derive(Resource, Default)]
struct Readback(u64);

#[derive(Command)]
struct Mark;

fn capture() -> Checkpoint {
    Checkpoint::default()
}

fn restore_screen(mut ui: Ui<'_>, mut request: Request<'_>) {
    if ui.button("Restore").clicked() {
        request.scene(Resumed).restoring::<Checkpoint>(Slot::AUTO);
    }
}

fn count(mut marks: Commands<'_, Mark>, mut live: ResMut<'_, Live>) {
    live.0 += marks.read().count() as u64;
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are value loans"
)]
fn restored(save: Restored<'_, Checkpoint>, mut read: ResMut<'_, Readback>) {
    let save = save.get().unwrap();
    assert_eq!(save.0.len(), 8128);
    read.0 = save.0.iter().copied().sum();
}

fn running() -> Game {
    Game::new("In-play restore")
        .max_entities(8)
        .multiplayer(Multiplayer::players(1..=4))
        .resource(Live::default())
        .resource(Readback::default())
        .save(capture)
        .scene(|scene: &mut Scene<Running>| {
            scene.accepts::<Resumed>();
            scene.each_frame(restore_screen);
            scene.rules(count);
        })
        .scene(|scene: &mut Scene<Resumed>| {
            scene.on_enter(restored);
            scene.rules(count);
        })
}

#[test]
fn the_host_transfers_a_near_limit_save_through_live_ticks() {
    let mut payload = List::new();
    for index in 1..=8128 {
        assert!(payload.push(index));
    }
    let bytes = crate::save::SlotBytes::encode(&Checkpoint(payload))
        .unwrap()
        .0;
    assert!(((63 * 1024)..=(64 * 1024 + crate::save::HEADER_BYTES)).contains(&bytes.len()));
    for damage in [false, true] {
        let mut checkpoint = bytes.clone();
        if damage {
            *checkpoint.last_mut().unwrap() ^= 1;
        }
        let mut setup = TestMatch::setup(|| fixture_game(running()));
        setup.host = setup.host.with_save_bytes(Slot::AUTO, checkpoint);
        let mut table = setup.start_match().unwrap();
        let peer = table.join(Link::default()).unwrap();
        table.step_for(seconds(1)).unwrap();
        let begin = table.host().committed_tick();
        let started = std::time::Instant::now();
        table.host().screen().click("Restore").unwrap();
        let mut marks = 0;
        for _ in 0..400 {
            if marks < 12 {
                assert_eq!(table.host().send(Mark), Delivery::Queued);
                marks += 1;
            }
            table.pulse().unwrap();
            if table.host().in_scene::<Resumed>()
                || matches!(table.host().save_status(Slot::AUTO), SaveStatus::Failed(_))
            {
                break;
            }
        }
        let elapsed = table.host().committed_tick() - begin;
        let wall = started.elapsed();
        assert!(elapsed > 1 && elapsed < 400);
        table.step_for(seconds(1)).unwrap();
        assert_eq!(table.host().resource::<Live>().unwrap().0, marks);
        assert_eq!(table.peer(peer).resource::<Live>().unwrap().0, marks);
        assert!(table.digests_agree());
        if damage {
            assert!(table.host().in_scene::<Running>() && table.peer(peer).in_scene::<Running>());
            assert!(matches!(
                table.host().save_status(Slot::AUTO),
                SaveStatus::Failed(_)
            ));
        } else {
            assert!(table.host().in_scene::<Resumed>() && table.peer(peer).in_scene::<Resumed>());
            assert_eq!(
                table.host().resource::<Readback>().unwrap().0,
                (1_u64..=8128).sum::<u64>()
            );
            assert_eq!(
                table.peer(peer).resource::<Readback>().unwrap().0,
                (1_u64..=8128).sum::<u64>()
            );
        }
        println!(
            "{} checkpoint: {} bytes, {} admitted ticks ({} µs simulated, {:.3} s elapsed), {} host commands, common digests",
            if damage { "Damaged" } else { "Near-limit" },
            bytes.len(),
            elapsed,
            elapsed * table.period,
            wall.as_secs_f64(),
            marks
        );
    }
}
