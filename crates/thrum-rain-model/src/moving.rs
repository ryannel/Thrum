//! A rigid receiver keeps its stores, sampling patches and shelter grid in
//! body coordinates. Motion changes the incident flux, never their addresses.
use crate::{
    DropHistory, GroundClass, Precipitation, RainError, RainField, RainInterval, ShelterGrid,
    ShelterHit, Store, StreamCursor,
    ground::step_store,
    interval::{FNV_OFFSET, fnv_update},
    relief_share,
};
use glam::{DQuat, DVec3};
use std::{collections::VecDeque, sync::Arc};

mod contacts;
pub(crate) use contacts::InterceptionScratch;
pub use contacts::MovingContact;

/// World pose and twist of a rigid receiver at a committed tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReceiverMotion {
    /// World position of the local origin, metres.
    pub position: [f64; 3],
    /// Local-to-world unit quaternion, x y z w.
    pub rotation: [f64; 4],
    /// World velocity at the local origin, m/s.
    pub velocity: [f64; 3],
    /// Angular velocity in world axes, radians/s.
    pub angular: [f64; 3],
}

impl ReceiverMotion {
    fn valid(self) -> bool {
        self.position
            .into_iter()
            .chain(self.velocity)
            .chain(self.angular)
            .all(f64::is_finite)
            && (DQuat::from_array(self.rotation).length_squared() - 1.).abs() < 1e-10
    }

    /// Convert a point, including translation, to body coordinates.
    pub fn to_local(self, world: [f64; 3]) -> [f64; 3] {
        let q = DQuat::from_array(self.rotation);
        (q.conjugate() * (DVec3::from_array(world) - DVec3::from_array(self.position))).to_array()
    }

    /// Carry a point rigidly with the receiver.
    pub fn to_world(self, local: [f64; 3]) -> [f64; 3] {
        (DVec3::from_array(self.position)
            + DQuat::from_array(self.rotation) * DVec3::from_array(local))
        .to_array()
    }

    /// Relative drop velocity in the patch's moving coordinate system.
    pub fn relative_velocity(self, local: [f64; 3], velocity: [f64; 3]) -> [f64; 3] {
        let q = DQuat::from_array(self.rotation);
        let lever = q * DVec3::from_array(local);
        let speed = DVec3::from_array(self.velocity) + DVec3::from_array(self.angular).cross(lever);
        (q.conjugate() * (DVec3::from_array(velocity) - speed)).to_array()
    }
}

/// A quadrature point on a physical surface. Material subpatches divide
/// the true area (e.g. plank and caulk) instead of each claiming it all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovingPatch {
    /// Local centre in metres.
    pub local: [f64; 3],
    /// Local outward unit normal.
    pub normal: [f64; 3],
    /// True surface area, m².
    pub area: f64,
    /// Index in the material table.
    pub class: usize,
}

/// Per-interval mass account, in kg. Runoff leaves for the prescribed
/// water body and never modifies a finite water level.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MovingReceipt {
    /// End tick.
    pub tick: u64,
    /// First hits integrated over exposed projected patches.
    pub incident: f64,
    /// Water on the receiver before the tick.
    pub before: f64,
    /// Water on the receiver after the tick.
    pub after: f64,
    /// Evaporation from the coatings.
    pub dried: f64,
    /// Drainage through porous materials.
    pub percolated: f64,
    /// Overboard runoff.
    pub external_reservoir: f64,
}

impl MovingReceipt {
    /// Signed residual of the store and sink balance, kg.
    pub fn balance_error(self) -> f64 {
        self.before + self.incident
            - self.after
            - self.dried
            - self.percolated
            - self.external_reservoir
    }
}

#[derive(Clone, Debug)]
struct Prepared {
    grid: Arc<ShelterGrid>,
    patches: Vec<MovingPatch>,
    classes: Vec<GroundClass>,
}

/// Body-local exposure, material stores and recent flight history. The
/// receipt and all patches change together only on a successful interval.
#[derive(Clone, Debug)]
pub struct MovingReceiver {
    prepared: Arc<Prepared>,
    stores: Vec<Store>,
    received: Vec<f64>,
    pending: Vec<(Store, f64)>,
    hits: Vec<ShelterHit>,
    poses: VecDeque<ReceiverMotion>,
    velocity: [f64; 3],
    history: DropHistory,
    cursor: StreamCursor,
    products: [u64; 2],
    receipt: MovingReceipt,
}

impl MovingReceiver {
    /// Prepare one grid for the life of the body.
    /// # Errors
    /// Invalid positions, normals, areas, material indices or time step.
    pub fn new(
        grid: Arc<ShelterGrid>,
        patches: Vec<MovingPatch>,
        classes: Vec<GroundClass>,
        dt: f64,
    ) -> Result<Self, RainError> {
        let count = patches.len();
        if count == 0
            || count > crate::Profile::default().max_cells
            || classes.is_empty()
            || classes.len() > crate::MAX_CLASSES
        {
            return Err(RainError::Ground("moving receiver size"));
        }
        for class in &classes {
            class.validate()?;
        }
        for p in &patches {
            let square = DVec3::from_array(p.normal).length_squared();
            if p.class >= classes.len()
                || !p.area.is_finite()
                || p.area <= 0.
                || !p.local.iter().all(|v| v.is_finite())
                || !square.is_finite()
                || (square - 1.).abs() > 1e-8
            {
                return Err(RainError::Ground("invalid moving patch"));
            }
        }
        let history = DropHistory::new(dt)?;
        Ok(Self {
            prepared: Arc::new(Prepared {
                grid,
                patches,
                classes,
            }),
            stores: vec![Store::default(); count],
            received: vec![0.; count],
            pending: Vec::with_capacity(count),
            hits: Vec::with_capacity(2),
            poses: VecDeque::with_capacity(history.capacity() + 1),
            velocity: [0.; 3],
            history,
            cursor: StreamCursor::default(),
            products: [0; 2],
            receipt: MovingReceipt::default(),
        })
    }

    /// Immutable body-local shelter geometry.
    pub fn grid(&self) -> &Arc<ShelterGrid> {
        &self.prepared.grid
    }
    /// Physical sample order, shared by the stores and the per-patch receipts.
    pub fn patches(&self) -> &[MovingPatch] {
        &self.prepared.patches
    }
    /// Committed film and pore stores.
    pub fn stores(&self) -> &[Store] {
        &self.stores
    }

    /// Physical properties indexed by each patch's class.
    pub fn classes(&self) -> &[GroundClass] {
        &self.prepared.classes
    }

    /// World drop velocity at the last committed sample.
    pub fn precipitation_velocity(&self) -> [f64; 3] {
        self.velocity
    }
    /// Incident kilograms per patch during the last committed interval.
    pub fn received(&self) -> &[f64] {
        &self.received
    }
    /// C09 interval identity and chain digest.
    pub fn cursor(&self) -> StreamCursor {
        self.cursor
    }
    /// C09 exchange of the last committed interval.
    pub fn receipt(&self) -> MovingReceipt {
        self.receipt
    }
    /// Current exposure of a world water point under the moving silhouette.
    pub fn water_exposure(&self, point: [f64; 3]) -> f64 {
        let Some(&pose) = self.poses.back() else {
            return 1.;
        };
        let local = pose.to_local(point);
        let velocity = pose.relative_velocity(local, self.velocity);
        let mut hits = Vec::new();
        self.grid().upwind(local, velocity, &mut hits);
        hits.iter().map(|h| h.share).product()
    }

    /// Apply the precipitation interval sampled at the world origin of
    /// the body. The sky velocity is in world m/s, including downward fall.
    /// # Errors
    /// A conflicting retry or skipped tick, changed products, a non-rigid
    /// transform, invalid relative flight or a non-closing mass account.
    pub fn apply(
        &mut self,
        interval: RainInterval,
        motion: ReceiverMotion,
        velocity: [f64; 3],
    ) -> Result<MovingReceipt, RainError> {
        interval.validate()?;
        if !motion.valid()
            || !velocity.iter().all(|v| v.is_finite())
            || velocity[1] >= 0.
            || interval.world_dt.to_bits() != self.history.step().to_bits()
        {
            return Err(RainError::Input("invalid rigid precipitation input"));
        }
        let mut digest = interval.digest();
        for v in velocity
            .into_iter()
            .chain(motion.position)
            .chain(motion.rotation)
            .chain(motion.velocity)
            .chain(motion.angular)
        {
            digest = fnv_update(digest, &v.to_le_bytes());
        }
        if interval.to_tick == self.cursor.applied_tick && digest == self.cursor.last_digest {
            return Ok(self.receipt);
        }
        if interval.from_tick != self.cursor.applied_tick
            || (interval.from_tick > 0 && self.products != interval.product_revisions)
        {
            return Err(RainError::State(
                "moving receiver predecessor or products changed",
            ));
        }
        let region = self.region();
        let local = motion.relative_velocity([0.; 3], velocity);
        let field = RainField::from_cells(
            region,
            interval.from_tick,
            vec![Precipitation {
                flux: interval.flux * (local[1] / velocity[1]),
                velocity: local,
            }],
        )?;
        let receipt = self.stage(interval, motion, velocity)?;
        self.history.commit(field)?;
        for ((target, kg), &(next, value)) in self
            .stores
            .iter_mut()
            .zip(&mut self.received)
            .zip(&self.pending)
        {
            *target = next;
            *kg = value;
        }
        let previous = if interval.from_tick == 0 {
            FNV_OFFSET
        } else {
            self.cursor.stream_digest
        };
        self.cursor = StreamCursor {
            applied_tick: interval.to_tick,
            source_revision: interval.source_revision,
            control_epoch: interval.control_epoch,
            last_digest: digest,
            stream_digest: fnv_update(previous, &digest.to_le_bytes()),
        };
        self.products = interval.product_revisions;
        // Keep both boundaries of even the oldest retained interval.
        if self.poses.is_empty() {
            self.poses.push_back(motion);
        } else if self.poses.len() > self.history.capacity() {
            self.poses.pop_front();
        }
        self.poses.push_back(motion);
        self.velocity = velocity;
        self.receipt = receipt;
        Ok(receipt)
    }

    fn stage(
        &mut self,
        interval: RainInterval,
        motion: ReceiverMotion,
        velocity: [f64; 3],
    ) -> Result<MovingReceipt, RainError> {
        let dt = interval.world_dt;
        let mut receipt = MovingReceipt {
            tick: interval.to_tick,
            ..MovingReceipt::default()
        };
        self.pending.clear();
        // A seam and its plank partition one physical sample. Expose
        // their shared point once, then step each material independently.
        for group in self.prepared.patches.chunk_by(|a, b| {
            a.local.map(f64::to_bits) == b.local.map(f64::to_bits)
                && a.normal.map(f64::to_bits) == b.normal.map(f64::to_bits)
        }) {
            let p = &group[0];
            let v = motion.relative_velocity(p.local, velocity);
            if !v.iter().all(|x| x.is_finite()) || v[1] >= 0. {
                return Err(RainError::Input(
                    "drop must fall in local receiver coordinates",
                ));
            }
            // Incoming density is fixed by the world vertical velocity.
            // Yaw, pitch and roll affect the projected area of each patch.
            let dot = DVec3::from_array(v).dot(DVec3::from_array(p.normal));
            let mut flux = interval.flux * (dot / velocity[1]).max(0.);
            if flux > 0. {
                // Step just outside this patch so its own triangles cannot
                // mask it. Use the same first-hit grid as the visible drops.
                let at = std::array::from_fn(|i| p.local[i] + p.normal[i] * 1e-6);
                self.prepared.grid.upwind(at, v, &mut self.hits);
                for hit in &self.hits {
                    flux *= hit.share;
                }
            }
            let input = flux * dt;
            let normal =
                (DQuat::from_array(motion.rotation) * DVec3::from_array(p.normal)).to_array();
            for p in group {
                let old = self.stores[self.pending.len()];
                let mut class = self.prepared.classes[p.class];
                class.relief *= relief_share(&class, normal);
                let mut next = old;
                let flow = step_store(
                    &class,
                    &mut next,
                    input / 1000.,
                    interval.drying * dt / 1000.,
                    dt,
                );
                let scale = 1000. * p.area;
                let kg = input * p.area;
                self.pending.push((next, kg));
                receipt.incident += kg;
                receipt.before += old.water(class.pores) * scale;
                receipt.after += next.water(class.pores) * scale;
                receipt.dried += flow.dried * scale;
                receipt.percolated += flow.percolated * scale;
                receipt.external_reservoir += flow.runoff * scale;
            }
        }
        let error = receipt.balance_error();
        if !error.is_finite() || error.abs() > 1e-9 * (1. + receipt.before + receipt.incident) {
            return Err(RainError::State("moving rain account failed to close"));
        }
        Ok(receipt)
    }
}
