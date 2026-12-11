//! The route trek's retained world digests, reproduced after its rewinds,
//! straight with corrected orders and with the rules scheduled in parallel,
//! and its witnesses, each counted on the run.

use thrum_core::profile::{Digest, StateBytes, StateDecode, StateEncode, StateReader};
use thrum_nav::NavMesh;
use trek_routes::{
    ROUTE_REWINDS, ROUTE_TICKS, RouteTraceResult, RouteTrekState, RouteWitnesses, WINDOW,
    route_predicted_ticks, run_routes,
};

const RETAINED: &str = include_str!("fixtures/route-trek-digests.txt");

/// The first tick whose digest differs from the retained one, as the
/// conformance command reports it.
fn first_difference(retained: &str, result: &RouteTraceResult) -> Option<String> {
    let actual: Vec<String> = result
        .timeline()
        .iter()
        .enumerate()
        .map(|(i, digest)| format!("{} {digest:016x}", i + 1))
        .collect();
    let mut expected = retained.lines();
    let mut tick = 0;
    loop {
        tick += 1;
        match (expected.next(), actual.get(tick - 1).map(String::as_str)) {
            (None, None) => return None,
            (want, got) if want == got => (),
            (want, got) => {
                return Some(format!(
                    "route trek tick {tick}: retained {want:?}, got {got:?}"
                ));
            }
        }
    }
}

fn counted(w: RouteWitnesses) -> [usize; 5] {
    [
        w.arrived,
        w.no_way,
        w.walked_on,
        w.stale_searched,
        w.waiting_ticks,
    ]
}

fn rewound(w: RouteWitnesses) -> [usize; 3] {
    [w.changed_rewinds, w.abandoned_shut, w.abandoned_served]
}

#[test]
fn the_route_trek_reproduces_every_retained_tick_after_its_rewinds() {
    let result = run_routes(false, false);
    assert_eq!(RETAINED.lines().count(), result.ticks.len(), "trek length");
    assert_eq!(first_difference(RETAINED, &result), None);
    let w = result.witnesses;
    assert!(counted(w).iter().all(|&count| count > 0), "{w:?}");
    assert_eq!(w.changed_rewinds, ROUTE_REWINDS.len(), "{w:?}");
    assert!(w.abandoned_shut > 0 && w.abandoned_served > 0, "{w:?}");
    assert_eq!(result.parallel_jobs, 0);
}

#[test]
fn a_straight_corrected_run_and_a_parallel_run_give_the_retained_digests() {
    let straight = run_routes(true, false);
    assert_eq!(first_difference(RETAINED, &straight), None, "straight");
    let w = straight.witnesses;
    assert!(counted(w).iter().all(|&count| count > 0), "{w:?}");
    assert_eq!(rewound(w), [0; 3], "a straight run has no rewinds");
    let parallel = run_routes(false, true);
    assert_eq!(first_difference(RETAINED, &parallel), None, "parallel");
    assert!(
        parallel.parallel_jobs > 0,
        "the parallel run dispatched no jobs"
    );
    assert_eq!(counted(parallel.witnesses), counted(w));
}

#[test]
fn a_changed_retained_digest_names_its_tick() {
    let result = run_routes(true, false);
    let tick = RETAINED.lines().count() / 2 + 1;
    let changed: String = RETAINED
        .lines()
        .enumerate()
        .map(|(i, row)| {
            if i + 1 == tick {
                let (number, word) = row.split_once(' ').expect("a tick and a digest");
                let word = u64::from_str_radix(word, 16).expect("a hexadecimal digest") ^ 1;
                format!("{number} {word:016x}\n")
            } else {
                format!("{row}\n")
            }
        })
        .collect();
    let error = first_difference(&changed, &result).expect("the changed digest is refused");
    assert!(
        error.starts_with(&format!("route trek tick {tick}:")),
        "{error}"
    );
}

#[test]
fn every_predicted_order_is_corrected_by_a_rewind_and_the_rewinds_fit_the_trace() {
    let window = u64::try_from(WINDOW.get()).expect("a small window");
    let predicted = route_predicted_ticks();
    assert_ne!(predicted.len(), 0, "no predicted orders");
    for tick in predicted {
        assert!(
            ROUTE_REWINDS
                .iter()
                .any(|&at| tick <= at && tick + window > at),
            "the predicted order of tick {tick} is outside every rewind"
        );
    }
    assert!(
        ROUTE_REWINDS
            .iter()
            .all(|&at| at >= window && at <= ROUTE_TICKS)
    );
}

fn encoded(state: &RouteTrekState) -> u64 {
    let mut digest = Digest::default();
    state.encode(&mut digest);
    digest.finish()
}

#[test]
fn routes_and_gates_are_in_every_ticks_resources_and_round_trip() {
    let result = run_routes(true, false);
    let (mut routed, mut gated) = (0, 0);
    for (i, tick) in result.ticks.iter().enumerate() {
        let mut bytes = StateBytes::new(1 << 20);
        bytes.record(|digest: &mut Digest<'_>| tick.state.encode(digest));
        let bytes = bytes.into_bytes().expect("the resources fit");
        let mut reader = StateReader::new(&bytes, 1 << 20).expect("a reader");
        let decoded = RouteTrekState::decode(&mut reader).expect("the resources decode");
        assert_eq!(decoded, tick.state, "tick {}", i + 1);
        let whole = encoded(&tick.state);
        // The same nav state with its routes cleared, then with a gate's
        // generation raised, digests differently.
        let routes: Vec<_> = tick.state.nav.routed().collect();
        if !routes.is_empty() {
            let mut mesh = NavMesh::new(thrum_nav_fixtures::levels::walker());
            mesh.restore(&tick.state.nav);
            for id in routes {
                mesh.clear_route(id);
            }
            let cleared = RouteTrekState {
                nav: mesh.state().clone(),
            };
            assert_ne!(encoded(&cleared), whole, "tick {}", i + 1);
            routed += 1;
        }
        if let Some((gate, state)) = tick.state.nav.gates().next() {
            let mut mesh = NavMesh::new(thrum_nav_fixtures::levels::walker());
            mesh.restore(&tick.state.nav);
            mesh.set_gate_open(gate, !state.open);
            mesh.set_gate_open(gate, state.open);
            let raised = mesh.state().gate(gate).expect("declared");
            assert_eq!(raised.open, state.open);
            assert!(raised.generation > state.generation);
            let regenerated = RouteTrekState {
                nav: mesh.state().clone(),
            };
            assert_ne!(encoded(&regenerated), whole, "tick {}", i + 1);
            gated += 1;
        }
    }
    assert!(routed > 0 && gated > 0, "{routed} {gated}");
}
