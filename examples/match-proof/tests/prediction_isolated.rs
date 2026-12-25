//! Prediction isolation from committed worlds and publications.

use thrum_core::{
    profile::{Digest, StateBytes},
    sim::{InputFrame, RuleSetIdentity},
};
use thrum_network::{
    input_batch::{ActionView, ActionWire, InputCodecError},
    session::{
        Client, ControllerInput, Controls, CorrectionCause, Host, PredictedController,
        PredictionEvent, RosterEvents, SLOTS, Settings, World,
    },
};
use thrum_transport::{
    Profile,
    memory::{Conditioner, Memory},
};

#[test]
fn prediction_preserves_all_peer_digests_and_publication_pages() {
    let run = match_proof::run_prediction("isolated", "a0", 240, 128, 29_721)
        .expect("valid conditioned prediction fixture");
    assert_eq!(
        run["authority"]
            .as_array()
            .expect("valid conditioned prediction fixture")
            .len(),
        240
    );
    assert_eq!(
        run["replicas"]
            .as_array()
            .expect("valid conditioned prediction fixture")
            .len(),
        4
    );
}

const STRIDE_CHANGE: u64 = 20;
const INITIAL_STRIDE: [u8; 2] = [0, 2];
const CHANGED_STRIDE: [u8; 2] = [0, 5];

#[derive(Clone, Debug)]
struct StrideSnapshot {
    position: u64,
    stride: Box<[u8; 2]>,
}

struct StrideWorld {
    tick: u64,
    positions: [u64; SLOTS],
    stride: Box<[u8; 2]>,
}

impl Default for StrideWorld {
    fn default() -> Self {
        Self {
            tick: 0,
            positions: [0; SLOTS],
            stride: Box::new(INITIAL_STRIDE),
        }
    }
}

fn walk(position: &mut u64, stride: [u8; 2], actions: &[u8]) {
    for &action in actions {
        *position += u64::from(stride[usize::from(action)]);
    }
}

impl World for StrideWorld {
    type Action = u8;
    type Error = ();

    fn tick(&self) -> u64 {
        self.tick
    }

    fn identity(&self) -> RuleSetIdentity {
        RuleSetIdentity([21; 32])
    }

    fn step(&mut self, frames: &[InputFrame<u8>; SLOTS], _: RosterEvents) -> Result<(), ()> {
        self.tick += 1;
        for (position, frame) in self.positions.iter_mut().zip(frames) {
            walk(position, *self.stride, &frame.actions);
        }
        if self.tick == STRIDE_CHANGE {
            // A deterministic world rule changes the resource in place. The
            // character has not moved, and this is not a controller action.
            *self.stride = CHANGED_STRIDE;
        }
        Ok(())
    }

    fn digest(&self) -> u64 {
        let mut digest = Digest::default();
        for word in [self.tick].into_iter().chain(self.positions) {
            digest.bytes(&word.to_le_bytes());
        }
        digest.bytes(self.stride.as_slice());
        digest.finish()
    }

    fn image(&self, destination: &mut StateBytes) -> Result<(), ()> {
        for word in [self.tick].into_iter().chain(self.positions) {
            destination.append(&word.to_le_bytes());
        }
        destination.append(self.stride.as_slice());
        Ok(())
    }

    fn restore(&mut self, tick: u64, image: &[u8]) -> Result<(), ()> {
        let (words, stride) = image.split_last_chunk::<2>().ok_or(())?;
        let (chunks, rest) = words.as_chunks::<8>();
        let [image_tick, positions @ ..] =
            <&[[u8; 8]; SLOTS + 1]>::try_from(chunks).map_err(|_| ())?;
        if !rest.is_empty() || u64::from_le_bytes(*image_tick) != tick {
            return Err(());
        }
        self.tick = tick;
        self.positions = positions.map(u64::from_le_bytes);
        *self.stride = *stride;
        Ok(())
    }
}

struct StrideWire;

impl ActionWire<u8> for StrideWire {
    fn encode(&self, action: &u8, bytes: &mut [u8]) -> Result<(u32, usize), InputCodecError> {
        bytes[0] = *action;
        Ok((21, 1))
    }

    fn decode(&self, view: ActionView<'_>) -> Result<u8, InputCodecError> {
        match (view.schema_id, view.payload) {
            (21, [action @ (0 | 1)]) => Ok(*action),
            _ => Err(InputCodecError::InvalidAction),
        }
    }
}

struct StrideController;

impl PredictedController<StrideWorld> for StrideController {
    type State = StrideSnapshot;
    type Rules = ();

    fn read(world: &StrideWorld, slot: usize) -> Option<StrideSnapshot> {
        Some(StrideSnapshot {
            position: world.positions[slot],
            stride: world.stride.clone(),
        })
    }

    fn step(
        mut snapshot: StrideSnapshot,
        input: ControllerInput<'_, u8>,
        (): &(),
    ) -> StrideSnapshot {
        walk(&mut snapshot.position, *snapshot.stride, input.actions);
        snapshot
    }

    fn same_bits(first: &StrideSnapshot, second: &StrideSnapshot) -> bool {
        // u64 equality is exact for its little-endian encoding, and the
        // complete resource is already bytes. No allocation identity.
        first.position == second.position && *first.stride == *second.stride
    }
}

#[test]
fn owned_resource_corrects_a_stationary_controller() {
    let mut carrier = Memory::new(
        Profile::default(),
        Conditioner {
            delay_ms: 2,
            jitter_ms: 0,
            loss_ppm: 0,
            ..Conditioner::default()
        },
    )
    .expect("memory link");
    let [local, remote] = carrier.connect().expect("two connected endpoints");
    let settings = Settings::default();
    let mut host = Host::new(
        StrideWorld::default(),
        StrideWire,
        settings,
        [4; 16],
        5,
        false,
        0,
    )
    .expect("one host");
    host.connect(remote, 0).expect("one connected guest");
    host.start(0);
    let mut client = Client::<_, _, StrideController>::with_controller(
        StrideWorld::default(),
        StrideWire,
        local,
        0,
        Some(5),
        Some(()),
    );
    let mut compared = Vec::new();
    let mut corrections = Vec::new();
    let mut before_change = None;
    let mut after_change = None;
    for tick in 1..=STRIDE_CHANGE + 20 {
        let now = tick * u64::from(settings.tick_us);
        carrier.advance(now / 1_000);
        host.advance(now, tick);
        client
            .advance_with_prediction_events(
                now,
                1,
                |authored| {
                    let mut controls = Controls::axes([0.0; 3]);
                    if authored > STRIDE_CHANGE {
                        controls.actions.push(1);
                    }
                    controls
                },
                |event| match event {
                    PredictionEvent::Compared {
                        tick,
                        admitted,
                        equal,
                    } => {
                        compared.push((tick, admitted, equal));
                    }
                    PredictionEvent::Corrected(correction) => corrections.push(correction),
                    PredictionEvent::Replayed { .. } => {
                        unreachable!("this world does not say what it costs")
                    }
                },
            )
            .expect("advance the guest");
        if client.world().tick() == STRIDE_CHANGE - 1 {
            before_change = client.controller(now);
        }
        if client.world().tick() == STRIDE_CHANGE && after_change.is_none() {
            let slot = client.slot().expect("negotiated slot");
            let current = StrideController::read(client.world(), slot).expect("committed read");
            after_change = client.controller(now).map(|view| (current, view));
        }
        while client.result().is_some() {}
    }

    assert!(compared.contains(&(STRIDE_CHANGE - 1, true, true)));
    assert!(compared.contains(&(STRIDE_CHANGE, true, false)));
    let [correction] = corrections.as_slice() else {
        panic!("expected exactly one correction: {corrections:?}");
    };
    assert_eq!(correction.tick, STRIDE_CHANGE);
    assert_eq!(correction.cause, CorrectionCause::Rule);
    assert!(correction.horizon > correction.tick && correction.replayed > 0);
    assert_eq!(
        correction.replayed as u64,
        correction.horizon - correction.tick
    );
    assert_eq!(*correction.before.stride, INITIAL_STRIDE);
    assert_eq!(*correction.after.stride, CHANGED_STRIDE);

    let old_view = before_change.expect("view before the changed resource was committed");
    let (confirmed, revised_view) =
        after_change.expect("view after committing the resource change");
    assert_eq!(confirmed.position, 0);
    assert_eq!(*confirmed.stride, CHANGED_STRIDE);
    assert!(old_view.predicted);
    assert_eq!(*old_view.previous.stride, INITIAL_STRIDE);
    assert_eq!(*old_view.current.stride, INITIAL_STRIDE);
    assert!(!std::ptr::eq(
        old_view.previous.stride.as_ref(),
        old_view.current.stride.as_ref()
    ));

    // Independent of the prediction step: start at the stationary confirmed
    // position and apply the one authored walk action per tick to the horizon.
    let mut before = confirmed.position;
    let mut after = confirmed.position;
    for tick in correction.tick + 1..=correction.horizon {
        assert!(
            compared.contains(&(tick, true, true)),
            "replayed frame {tick}"
        );
        before += u64::from(INITIAL_STRIDE[1]);
        after += u64::from(confirmed.stride[1]);
    }
    assert_eq!(correction.before.position, before);
    assert_eq!(correction.after.position, after);
    assert_ne!(before, after);
    assert!(revised_view.predicted);
    assert_eq!(revised_view.tick, correction.horizon);
    assert!(StrideController::same_bits(
        &revised_view.current,
        &correction.after
    ));
    assert_eq!(*revised_view.previous.stride, *confirmed.stride);
    assert_eq!(
        revised_view.previous.position,
        after - u64::from(confirmed.stride[1])
    );
}
