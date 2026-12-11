//! The route trek's authority: walkers in the registered world, and the nav
//! state a rewind restores, which holds every route and every nav gate.

use thrum_core::profile::{
    Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_nav::NavState;
use thrum_sim3d::Vector3 as V;

/// Walkers of the route trek, all of one nav agent.
pub const WALKERS: usize = 3;
/// Query filters the walkers hold routes under.
pub const FILTERS: u32 = 2;

/// A walker in the registered world: where its foot stands and its query filter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RouteWalker {
    /// Foot position.
    pub foot: V,
    /// Index of its query filter.
    pub filter: u32,
}

impl StateEncode for RouteWalker {
    fn encode(&self, digest: &mut Digest<'_>) {
        [self.foot.x, self.foot.y, self.foot.z].encode(digest);
        self.filter.encode(digest);
    }
    fn is_finite(&self) -> bool {
        [self.foot.x, self.foot.y, self.foot.z].is_finite()
    }
}

impl StateDecode for RouteWalker {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let [x, y, z] = <[N; 3]>::decode(reader)?;
        let filter = u32::decode(reader)?;
        if filter >= FILTERS {
            return Err(StateDecodeError::Invalid);
        }
        Ok(Self {
            foot: V::new(x, y, z),
            filter,
        })
    }
}

/// The resources a rewind restores: the nav state, with the usable tiles,
/// their generations, the queue, every route and every nav gate. The tile
/// bytes are derived and kept apart.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RouteTrekState {
    /// The nav state of the walkers' nav agent.
    pub nav: NavState,
}

impl StateEncode for RouteTrekState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.nav.encode(digest);
    }
    fn is_finite(&self) -> bool {
        self.nav.is_finite()
    }
}

impl StateDecode for RouteTrekState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            nav: NavState::decode(reader)?,
        })
    }
}
