//! The route trek: walkers of one nav agent and two query filters hold
//! routes the engine keeps across the gate rooms, with a marsh and two nav
//! gates, over tiles built on demand; a goal moves, a warden shuts and opens
//! the gates, and the trace rewinds and replays with corrected orders.

mod rules;
mod state;
mod trace;

pub use rules::{
    MARSH, ROUTE_ALLOWANCE, ROUTE_GOALS, RouteFrames, RouteObservations, RouteOrder, marsh,
    route_filter_of, route_filters, route_goal, route_start,
};
pub use state::{FILTERS, RouteTrekState, RouteWalker, WALKERS as ROUTE_WALKERS};
pub use trace::{
    ROUTE_REWINDS, ROUTE_TICKS, RouteTickRecord, RouteTraceResult, RouteWitnesses, WINDOW,
    route_frames, route_predicted_ticks, run_routes,
};
