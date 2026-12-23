//! Spatial first-hit rain exchange. One committed page feeds the camera-free
//! stores and the short history used by display. All amounts at the API
//! boundary are kg. Internally a ground store uses metres of water and the
//! existing hollow solver uses cubic metres.
use crate::{
    DropHistory, DropSurface, GroundClass, RainError, RainField, RainInterval, RainRegion,
    RainState, Receiver, ShelterGrid, ShelterHit, Store, StreamCursor, TickReport, Tree, Wetness,
    ground::step_store,
    interval::{FNV_OFFSET, fnv_update},
    relief_share,
};
use std::{collections::VecDeque, sync::Arc};

mod save;
mod step;

const DENSITY: f64 = 1000.0;

/// Hydrological owner below a static ground tile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drain {
    /// Excess leaves the marked domain.
    Edge,
    /// Ground in the catchment of this leaf of the hollows tree.
    Hollow(u32),
    /// Prescribed water at the given world height. Rain changes no stage.
    Reservoir(f64),
}

/// One planar patch, centred in a square x/z tile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RainPatch {
    /// Bed height at the centre, metres.
    pub bed: f64,
    /// Unit outward normal. Vertical walls belong in the shelter grid.
    pub normal: [f64; 3],
    /// Index in the material table.
    pub class: usize,
    /// Where water goes after it fills this surface.
    pub drain: Drain,
}

/// Immutable receiver geometry, shared by retries and saved snapshots.
#[derive(Clone, Debug)]
pub struct RainTerrain {
    /// Incident domain including surrounding open water. The terrain
    /// stores need only cover the detailed ground and sheltered area.
    pub weather: RainRegion,
    /// Fine ground tiles. Coarser incident cells may cover several tiles.
    pub region: RainRegion,
    /// One patch per cell, x fastest.
    pub ground: Vec<RainPatch>,
    /// Class zero coats solid roofs and walls.
    pub classes: Vec<GroundClass>,
    /// A fixed grid for every instant of the moving storm.
    pub shelters: Arc<ShelterGrid>,
    /// Prepared hollows with the same physical datum as the tiles.
    pub tree: Option<Arc<Tree>>,
}

/// Per-interval partition and water balance in kilograms. First-hit
/// columns sum to incident. Internal transfers are excluded from losses.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpatialReceipt {
    /// End tick.
    pub tick: u64,
    /// Liquid input over the projected domain.
    pub incident: f64,
    /// Interception by partial crowns.
    pub intercepted: f64,
    /// First contact with a horizontal or sloping solid shelter.
    pub roofs: f64,
    /// First contact with a vertical wall.
    pub walls: f64,
    /// First contact with uncovered ground.
    pub ground: f64,
    /// First contact with water in a hollow.
    pub puddles: f64,
    /// Rain accepted by prescribed water.
    pub external_reservoir: f64,
    /// Water leaving through ground or coatings.
    pub percolated: f64,
    /// Water lost to drying.
    pub dried: f64,
    /// Drainage and spills leaving the domain.
    pub edge: f64,
    /// Stored mass before the tick.
    pub before: f64,
    /// Stored mass after the tick.
    pub after: f64,
}

impl SpatialReceipt {
    /// Signed error of the single first-hit partition.
    pub fn first_hit_error(self) -> f64 {
        self.incident
            - (self.intercepted
                + self.roofs
                + self.walls
                + self.ground
                + self.puddles
                + self.external_reservoir)
    }
    /// Signed error of the mass ledger after internal transfers.
    pub fn balance_error(self) -> f64 {
        self.before + self.incident
            - (self.after
                + self.intercepted
                + self.external_reservoir
                + self.percolated
                + self.dried
                + self.edge)
    }
}

// A drop touches the level and film at the start of its receiving interval.
// Retain only those two quantities. Dry and saturated intervals can share
// the same pages even while pores, weather or the water account change.
#[derive(Clone, Debug)]
struct ContactPage {
    levels: Arc<[f64]>,
    film: Arc<[f64]>,
}

/// Physical state at one committed step. A clone is a self-contained
/// snapshot with shared immutable products and independent mutable stores.
#[derive(Clone, Debug)]
pub struct RainTiles {
    terrain: Arc<RainTerrain>,
    history: DropHistory,
    contacts: VecDeque<ContactPage>,
    cursor: StreamCursor,
    products: [u64; 2],
    receipt: SpatialReceipt,
    stores: Vec<Store>,
    sides: Vec<Store>,
    exposure: Vec<f64>,
    hollows: Option<RainState>,
    levels: Vec<f64>,
}

impl RainTiles {
    /// Prepare a cold start. Pass an existing hollow state to start with water.
    /// # Errors
    /// Invalid area, class, hollow ownership, ground normal or time step.
    pub fn new(
        terrain: RainTerrain,
        initial: Option<RainState>,
        dt: f64,
    ) -> Result<Self, RainError> {
        let count = terrain.region.count()?;
        terrain.weather.count()?;
        for i in [0, count - 1] {
            if terrain.weather.index(terrain.region.centre(i)).is_none() {
                return Err(RainError::Ground("weather does not cover the terrain"));
            }
        }
        if count != terrain.ground.len()
            || terrain.classes.is_empty()
            || terrain.classes.len() > crate::MAX_CLASSES
        {
            return Err(RainError::Ground("spatial patch or class count"));
        }
        for class in &terrain.classes {
            class.validate()?;
        }
        for p in &terrain.ground {
            let square = p.normal.iter().map(|n| n * n).sum::<f64>();
            if !p.bed.is_finite()
                || !square.is_finite()
                || (square - 1.0).abs() > 1e-6
                || p.normal[1] <= 0.0
                || p.class >= terrain.classes.len()
            {
                return Err(RainError::Ground("invalid spatial ground patch"));
            }
            match p.drain {
                Drain::Reservoir(y) if !y.is_finite() => {
                    return Err(RainError::Ground("invalid reservoir datum"));
                }
                Drain::Hollow(i)
                    if terrain
                        .tree
                        .as_ref()
                        .is_none_or(|t| i as usize >= t.hollow_count()) =>
                {
                    return Err(RainError::Ground("invalid spatial hollow"));
                }
                _ => {}
            }
        }
        let (hollows, levels) = if let Some(tree) = terrain.tree.as_ref() {
            let state = initial.unwrap_or_else(|| RainState::new(tree));
            if state.volume.len() != tree.node_count() || state.mark.len() != tree.hollow_count() {
                return Err(RainError::State("spatial hollow tree mismatch"));
            }
            let levels = state.levels(tree);
            (Some(state), levels)
        } else {
            if initial.is_some() {
                return Err(RainError::State("missing spatial hollow tree"));
            }
            (None, Vec::new())
        };
        Ok(Self {
            stores: vec![Store::default(); count],
            sides: vec![Store::default(); terrain.shelters.sides()],
            terrain: Arc::new(terrain),
            history: DropHistory::new(dt)?,
            contacts: VecDeque::new(),
            cursor: StreamCursor::default(),
            products: [0; 2],
            receipt: SpatialReceipt::default(),
            exposure: vec![1.0; count],
            hollows,
            levels,
        })
    }

    /// Prepared physical receiver data.
    pub fn terrain(&self) -> &RainTerrain {
        &self.terrain
    }
    /// Rate and wind history committed with the stores.
    pub fn history(&self) -> &DropHistory {
        &self.history
    }
    /// Stream identity and applied interval.
    pub fn cursor(&self) -> StreamCursor {
        self.cursor
    }
    /// Last committed partition.
    pub fn receipt(&self) -> SpatialReceipt {
        self.receipt
    }
    /// Water level for each hollow, in metres.
    pub fn levels(&self) -> &[f64] {
        &self.levels
    }
    /// Committed hollow stores including water lines and held moisture.
    pub fn hollows(&self) -> Option<&RainState> {
        self.hollows.as_ref()
    }
    /// Water on one side of a roof or wall.
    pub fn side(&self, i: usize) -> Option<Store> {
        self.sides.get(i).copied()
    }
    /// Tile stores for the wet-material upload.
    pub fn stores(&self) -> &[Store] {
        &self.stores
    }
    /// The latest incident share on each tile.
    pub fn exposures(&self) -> &[f64] {
        &self.exposure
    }

    fn level(&self, patch: RainPatch) -> f64 {
        Self::water_level(patch, &self.levels)
    }

    fn water_level(patch: RainPatch, levels: &[f64]) -> f64 {
        match patch.drain {
            Drain::Reservoir(y) => y,
            Drain::Hollow(h) => levels[h as usize],
            Drain::Edge => f64::NEG_INFINITY,
        }
    }

    /// Resolve water, exposed bed or standing film at the caller's world x/z.
    pub fn surface(&self, point: [f64; 2]) -> Option<DropSurface> {
        let i = self.terrain.region.index(point)?;
        Some(self.contact(i, point, &self.levels, self.stores[i].surface))
    }

    /// Resolve a falling drop against the receiver at its crossing, so
    /// an advancing puddle cannot move or create a past impact. Only an
    /// in-flight preview may use the latest, still uncommitted interval.
    pub fn surface_at(&self, point: [f64; 2], time: f64) -> Option<DropSurface> {
        if time >= self.history.end()? {
            return self.surface(point);
        }
        let i = self.terrain.region.index(point)?;
        let page = self.contacts.get(self.history.page_index(time)?)?;
        Some(self.contact(i, point, &page.levels, page.film[i]))
    }

    fn contact(&self, i: usize, point: [f64; 2], levels: &[f64], film: f64) -> DropSurface {
        let patch = self.terrain.ground[i];
        let centre = self.terrain.region.centre(i);
        let level = Self::water_level(patch, levels);
        patch.contact([point[0] - centre[0], point[1] - centre[1]], level, film)
    }
}

impl RainPatch {
    /// Resolve a contact at a horizontal offset from the tile centre, in
    /// metres. The pool level and film belong to the receiving interval.
    /// Use negative infinity where there is no pool.
    pub fn contact(self, offset: [f64; 2], level: f64, film: f64) -> DropSurface {
        let [nx, ny, nz] = self.normal;
        let bed = self.bed - (offset[0] * nx + offset[1] * nz) / ny;
        let (height, normal, receiver) = if level > bed {
            (level, [0.0, 1.0, 0.0], Receiver::Water(level - bed))
        } else if film > 0.0 {
            (bed + film * ny, self.normal, Receiver::Water(film))
        } else {
            (bed, self.normal, Receiver::Ground)
        };
        DropSurface {
            height,
            normal,
            receiver,
        }
    }
}

impl RainTiles {
    fn retain_surface(&mut self) {
        let last = self.contacts.back();
        let levels = last
            .filter(|p| self.levels == p.levels.as_ref())
            .map_or_else(
                || Arc::from(self.levels.as_slice()),
                |p| Arc::clone(&p.levels),
            );
        let film = last
            .filter(|p| {
                self.stores
                    .iter()
                    .map(|s| s.surface)
                    .eq(p.film.iter().copied())
            })
            .map_or_else(
                || self.stores.iter().map(|s| s.surface).collect(),
                |p| Arc::clone(&p.film),
            );
        if self.contacts.len() == self.history.capacity() {
            self.contacts.pop_front();
        }
        self.contacts.push_back(ContactPage { levels, film });
    }

    /// Pores, film and cover on a physical tile. Slope retention is already
    /// included in the stepped store, so there is no second exposure factor.
    pub fn wetness(&self, i: usize) -> Option<Wetness> {
        let store = *self.stores.get(i)?;
        let patch = self.terrain.ground[i];
        let class = self.terrain.classes[patch.class];
        let cover = if class.relief > 0.0 {
            store.surface / class.relief
        } else {
            0.0
        };
        Some(Wetness {
            pores: store.fill,
            surface: store.surface,
            cover,
        })
    }

    /// Commit one physical interval. Source and product revisions identify
    /// the tick. The flux declared on the interval is the page's upper
    /// bound, used for the periodic rain bands. A retry compares every cell.
    /// # Errors
    /// Missing coverage, wrong source time, changed input on retry, skipped
    /// tick or nonfinite result. No receiver or cursor changes on failure.
    pub fn apply(
        &mut self,
        interval: RainInterval,
        field: RainField,
    ) -> Result<SpatialReceipt, RainError> {
        interval.validate()?;
        if self.terrain.weather != field.region()
            || interval.from_tick != field.tick()
            || interval.world_dt.to_bits() != self.history.step().to_bits()
            || interval.flux.to_bits() != field.peak().to_bits()
        {
            return Err(RainError::Input(
                "weather interval and precipitation page disagree",
            ));
        }
        let mut digest = interval.digest();
        let region = field.region();
        for v in [region.origin[0], region.origin[1], region.spacing] {
            digest = fnv_update(digest, &v.to_le_bytes());
        }
        for v in region.size {
            digest = fnv_update(digest, &(v as u64).to_le_bytes());
        }
        for cell in field.cells() {
            for v in [
                cell.flux,
                cell.velocity[0],
                cell.velocity[1],
                cell.velocity[2],
            ] {
                digest = fnv_update(digest, &v.to_le_bytes());
            }
        }
        if interval.to_tick == self.cursor.applied_tick && digest == self.cursor.last_digest {
            return Ok(self.receipt);
        }
        if interval.from_tick != self.cursor.applied_tick {
            return Err(RainError::State("wrong spatial rain predecessor"));
        }
        let mut next = self.clone();
        if interval.from_tick > 0 && self.products != interval.product_revisions {
            return Err(RainError::State("spatial receiver products changed"));
        }
        next.products = interval.product_revisions;
        next.history.commit(field)?;
        next.retain_surface();
        next.advance(interval)?;
        let receipt = next.receipt;
        let tolerance = 1e-9 * (1.0 + receipt.before + receipt.incident);
        if !receipt.balance_error().is_finite()
            || receipt.first_hit_error().abs() > tolerance
            || receipt.balance_error().abs() > tolerance
        {
            return Err(RainError::State("spatial rain account failed to close"));
        }
        let previous = if interval.from_tick == 0 {
            FNV_OFFSET
        } else {
            self.cursor.stream_digest
        };
        next.cursor = StreamCursor {
            applied_tick: interval.to_tick,
            source_revision: interval.source_revision,
            control_epoch: interval.control_epoch,
            last_digest: digest,
            stream_digest: fnv_update(previous, &digest.to_le_bytes()),
        };
        *self = next;
        Ok(receipt)
    }
}
