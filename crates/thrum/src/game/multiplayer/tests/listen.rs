use thrum_core::{
    profile::StateBytes,
    sim::{InputFrame, RuleSetIdentity},
};
use thrum_network::session::{Host, RosterEvents, SLOTS, Settings, World};

use crate::{
    TestGame,
    input::frame::session::{Sample, Wire, controls},
    prelude::*,
};

#[derive(Actions)]
struct Flight {
    #[bind(Key::Space)]
    fire: Button,
}

#[derive(Resource, Default)]
struct Shots {
    fired: u16,
    held: bool,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn fire(inputs: Inputs<'_, Flight>, mut shots: ResMut<'_, Shots>) {
    if let Some(input) = inputs.iter().next().map(|(_, input)| input) {
        shots.fired += u16::from(input.fire.presses);
        shots.held = input.fire.held;
    }
}

// This fixture exercises the listen host's real admission barrier, not
// negotiation: no remote connections are opened in this test.
struct ListenWorld(TestGame);

impl World for ListenWorld {
    type Action = Sample;
    type Error = Error;

    fn tick(&self) -> u64 {
        self.0.committed_tick()
    }

    fn identity(&self) -> RuleSetIdentity {
        RuleSetIdentity([1; 32])
    }

    fn step(&mut self, frames: &[InputFrame<Sample>; SLOTS], events: RosterEvents) -> Result {
        self.0.commit_session_input(frames, events, true)
    }

    fn digest(&self) -> u64 {
        self.0.digest()
    }

    fn image(&self, _: &mut StateBytes) -> Result {
        Err(Error::invalid(
            "listen fixture",
            "has no remote connections",
        ))
    }

    fn restore(&mut self, _: u64, _: &[u8]) -> Result {
        Err(Error::invalid(
            "listen fixture",
            "has no remote connections",
        ))
    }
}

#[test]
fn the_listen_barrier_admits_one_press_then_holds_without_repeating_it() {
    let mut game = Game::new("Listen host")
        .resource(Shots::default())
        .scene(|scene: &mut Scene| scene.rules(fire))
        .test()
        .unwrap();
    game.hold(Flight::FIRE);
    let initial = controls(&game.sampler.frames(&game.authority.state.roster)[0]);
    let settings = Settings {
        held_expiry: 2,
        ..Settings::default()
    };
    let wire = Wire::registered(&game.authority.program, &game.shared_settings);
    let mut host = Host::new(ListenWorld(game), wire, settings, [1; 16], 0, true, 0).unwrap();
    host.start(0);
    host.stage_local(1, initial.axes, initial.actions).unwrap();
    let tick_us = u64::from(settings.tick_us);
    host.advance(tick_us, 1);
    assert_eq!(
        host.world().0.resource::<Shots>().unwrap(),
        Shots {
            fired: 1,
            held: true
        }
    );
    host.advance(tick_us * 2, 2);
    assert_eq!(
        host.world().0.resource::<Shots>().unwrap(),
        Shots {
            fired: 1,
            held: true
        }
    );
}
