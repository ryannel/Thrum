use thrum_core::profile::{Number, StateEncode};
use thrum_sim3d::{MoveSettings, Vector3};

use crate::n;

/// Cells along one edge of a nav tile, inside its padded bounds.
pub const TILE_CELLS: i32 = 64;

/// Cells added beyond the nav agent's radius on every side of a tile's square
/// to make its padded bounds.
pub const BORDER_CELLS: i32 = 3;

/// Cells per nav agent radius, the cell fraction's denominator, chosen by the
/// cell comparison recorded in `docs/provenance/NAVIGATION.md`.
pub const CELL_DIVISIONS: i32 = 4;

/// Vertical cells per nav agent radius.
pub const HEIGHT_DIVISIONS: i32 = 64;

/// Why a nav agent was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentError {
    /// A number is not finite.
    NonFinite,
    /// The radius, height or cell count is not positive, or the step is negative.
    Size,
    /// The slope limit is outside zero through one.
    Slope,
}

/// The body a mesh is built for. Its numbers are the ones its kinematic move is given.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavAgent {
    /// Body radius.
    pub radius: Number,
    /// Body height, from the floor to the top.
    pub height: Number,
    /// Highest step the kinematic move climbs.
    pub step_height: Number,
    /// Cosine of the steepest walkable slope.
    pub slope_limit: Number,
    /// Collision layers walked on, with bit zero selecting layer zero.
    pub layers: u64,
    /// Cells per radius. The cell size is the radius divided by this.
    pub cell_divisions: i32,
}

impl NavAgent {
    /// A nav agent with the chosen cell fraction.
    ///
    /// # Errors
    /// Refuses a number that is not finite, a size that is not positive and a
    /// slope limit outside zero through one.
    pub fn new(
        radius: Number,
        height: Number,
        step_height: Number,
        slope_limit: Number,
        layers: u64,
    ) -> Result<Self, AgentError> {
        Self {
            radius,
            height,
            step_height,
            slope_limit,
            layers,
            cell_divisions: CELL_DIVISIONS,
        }
        .validated()
    }

    /// The same agent with another cell fraction, as the cell comparison uses.
    ///
    /// # Errors
    /// Refuses a count that is not positive.
    pub fn with_cell_divisions(self, cell_divisions: i32) -> Result<Self, AgentError> {
        Self {
            cell_divisions,
            ..self
        }
        .validated()
    }

    fn validated(self) -> Result<Self, AgentError> {
        let numbers = [self.radius, self.height, self.step_height, self.slope_limit];
        if !numbers.iter().all(StateEncode::is_finite) {
            return Err(AgentError::NonFinite);
        }
        if self.radius <= Number::ZERO
            || self.height <= Number::ZERO
            || self.step_height < Number::ZERO
            || !(1..=64).contains(&self.cell_divisions)
        {
            return Err(AgentError::Size);
        }
        if self.slope_limit < Number::ZERO || self.slope_limit > Number::ONE {
            return Err(AgentError::Slope);
        }
        Ok(self)
    }

    /// Horizontal cell size.
    pub fn cell_size(&self) -> Number {
        self.radius / n(self.cell_divisions)
    }

    /// Vertical cell size.
    pub fn cell_height(&self) -> Number {
        self.radius / n(HEIGHT_DIVISIONS)
    }

    /// Edge of a tile's square in world units.
    pub fn tile_size(&self) -> Number {
        n(TILE_CELLS) * self.cell_size()
    }

    /// The kinematic move's settings for this body, with the ground followed
    /// down by up to one step.
    pub fn move_settings(&self) -> MoveSettings {
        MoveSettings {
            up: Vector3::AXES[1],
            slope_limit: self.slope_limit,
            step_height: self.step_height,
            snap_distance: self.step_height,
        }
    }

    /// Tile that holds a world position.
    pub fn tile_of(&self, x: Number, z: Number) -> [i32; 2] {
        let size = self.tile_size();
        [(x / size).floor().to_i32(), (z / size).floor().to_i32()]
    }

    /// Padded bounds of a tile, as lowest and highest x and z. Every primitive
    /// whose bounds reach them is in the tile's input.
    pub fn padded_bounds(&self, tile: [i32; 2]) -> ([Number; 2], [Number; 2]) {
        let grid = Grid::new(self);
        let cs = grid.cs;
        let low = tile.map(|t| n(t * TILE_CELLS - grid.border) * cs);
        let high = tile.map(|t| n((t + 1) * TILE_CELLS + grid.border) * cs);
        (low, high)
    }
}

/// Integer sizes of one agent's grid.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Grid {
    pub(crate) cs: Number,
    pub(crate) ch: Number,
    pub(crate) radius: i32,
    pub(crate) border: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) climb: i32,
    pub(crate) lift: i32,
    pub(crate) slope: Number,
}

impl Grid {
    pub(crate) fn new(agent: &NavAgent) -> Self {
        let cs = agent.cell_size();
        let ch = agent.cell_height();
        let radius = agent.cell_divisions;
        let border = radius + BORDER_CELLS;
        Self {
            cs,
            ch,
            radius,
            border,
            width: TILE_CELLS + 2 * border,
            height: (agent.height / ch).ceil().to_i32(),
            climb: (agent.step_height / ch).floor().to_i32(),
            lift: (agent.step_height / ch).ceil().to_i32(),
            slope: agent.slope_limit,
        }
    }
}
