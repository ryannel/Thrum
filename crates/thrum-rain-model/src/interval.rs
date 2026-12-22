//! C09 vertical-rain interval, stream cursor and transactional exchange ledger.
//!
//! One interval `[from_tick, to_tick)` supplies cell-mean horizontal precipitation
//! flux in kg/(m²·world s) before shelter. [`RainExchange`] validates predecessor
//! order, deduplicates identical retries, refuses conflicting digests and partitions
//! incoming mass once among the canopy sink and the first ground or water receiver.

use crate::{Account, GroundClass, GroundStores, Rain, RainError, RainState, TickReport, Tree};

const KG_PER_CUBIC_METRE: f64 = 1000.0;
pub(crate) const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

pub(crate) fn fnv_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// One C09 vertical-rain interval `[from_tick, to_tick)`, identified by source
/// revision, control epoch and product revisions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RainInterval {
    /// Start world tick `n`.
    pub from_tick: u64,
    /// End world tick `n + 1`.
    pub to_tick: u64,
    /// Source revision for this interval.
    pub source_revision: u64,
    /// Committed environment control epoch.
    pub control_epoch: u64,
    /// Product revisions `[ground_revision, canopy_revision]`.
    pub product_revisions: [u64; 2],
    /// Incident cell-mean vertical flux in kg / (m² · world s), before shelter.
    pub flux: f64,
    /// Surface drying rate in kg / (m² · world s).
    pub drying: f64,
    /// World tick duration in world seconds.
    pub world_dt: f64,
}

impl RainInterval {
    /// Validate that this interval spans one consecutive world tick with finite,
    /// non-negative rates and a positive duration.
    ///
    /// # Errors
    /// Returns [`RainError::Input`] when any field violates the interval contract.
    pub fn validate(&self) -> Result<(), RainError> {
        if self.from_tick.checked_add(1) != Some(self.to_tick) {
            return Err(RainError::Input("rain interval must span one world tick"));
        }
        if !self.world_dt.is_finite() || self.world_dt <= 0.0 {
            return Err(RainError::Input("rain interval duration must be positive"));
        }
        if !self.flux.is_finite() || self.flux < 0.0 {
            return Err(RainError::Input(
                "rain interval flux must be finite and >= 0",
            ));
        }
        if !self.drying.is_finite() || self.drying < 0.0 {
            return Err(RainError::Input(
                "rain interval drying must be finite and >= 0",
            ));
        }
        Ok(())
    }

    /// Canonical digest identifying this interval's physical inputs and revisions.
    pub fn digest(&self) -> u64 {
        let mut h = FNV_OFFSET;
        h = fnv_update(h, &self.from_tick.to_le_bytes());
        h = fnv_update(h, &self.to_tick.to_le_bytes());
        h = fnv_update(h, &self.source_revision.to_le_bytes());
        h = fnv_update(h, &self.control_epoch.to_le_bytes());
        h = fnv_update(h, &self.product_revisions[0].to_le_bytes());
        h = fnv_update(h, &self.product_revisions[1].to_le_bytes());
        h = fnv_update(h, &self.flux.to_bits().to_le_bytes());
        h = fnv_update(h, &self.drying.to_bits().to_le_bytes());
        fnv_update(h, &self.world_dt.to_bits().to_le_bytes())
    }

    /// The uniform [`Rain`] record carried by this interval.
    pub fn rain(&self) -> Rain {
        Rain {
            flux: self.flux,
            drying: self.drying,
        }
    }
}

/// Per-stream applied-interval cursor and running digest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreamCursor {
    /// End tick of the last applied interval (`0` before any interval is applied).
    pub applied_tick: u64,
    /// Source revision of the last applied interval.
    pub source_revision: u64,
    /// Control epoch of the last applied interval.
    pub control_epoch: u64,
    /// Canonical digest of the last applied interval.
    pub last_digest: u64,
    /// Running digest chaining every applied interval in order.
    pub stream_digest: u64,
}

/// Mass balance of one applied rain interval, in kilograms.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RainReceipt {
    /// End tick `to_tick` of the interval.
    pub interval_tick: u64,
    /// Canonical digest of the interval.
    pub digest: u64,
    /// Total incident precipitation mass over the body's projected area, kg.
    pub incident_kg: f64,
    /// Mass withheld by the canopy sink during this interval, kg.
    pub canopy_sink_kg: f64,
    /// First ground or water receiver mass before infiltration and runoff, kg.
    pub first_receiver_kg: f64,
    /// Cumulative exchange account after this interval.
    pub account: Account,
}

/// Outcome of delivering one [`RainInterval`] to a [`RainExchange`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ApplyOutcome {
    /// Interval was newly applied and advanced the stream cursor.
    Applied(RainReceipt),
    /// Identical interval was already applied; no mass was added and state is unchanged.
    Duplicate(RainReceipt),
}

/// Transactional rain receiver stores, exchange ledger and stream cursor.
#[derive(Clone, Debug, PartialEq)]
pub struct RainExchange {
    state: RainState,
    stores: GroundStores,
    cursor: StreamCursor,
    last_interval: Option<RainInterval>,
    last_receipt: RainReceipt,
    last_report: TickReport,
}

impl RainExchange {
    /// Create a dry exchange for `tree` and `classes` at tick zero.
    ///
    /// # Errors
    /// Returns [`RainError`] if `classes` are invalid.
    pub fn new(tree: &Tree, classes: &[GroundClass]) -> Result<Self, RainError> {
        Ok(Self {
            state: RainState::new(tree),
            stores: GroundStores::new(classes)?,
            cursor: StreamCursor::default(),
            last_interval: None,
            last_receipt: RainReceipt::default(),
            last_report: TickReport::default(),
        })
    }

    /// Current puddle and hollow state.
    pub fn state(&self) -> &RainState {
        &self.state
    }

    /// Current ground wetness stores.
    pub fn stores(&self) -> &GroundStores {
        &self.stores
    }

    /// Current stream cursor and running digest.
    pub fn cursor(&self) -> StreamCursor {
        self.cursor
    }

    /// Last committed interval, if any.
    pub fn last_interval(&self) -> Option<RainInterval> {
        self.last_interval
    }

    /// Last committed mass receipt.
    pub fn last_receipt(&self) -> RainReceipt {
        self.last_receipt
    }

    /// Last tick's detailed receiver report.
    pub fn last_report(&self) -> &TickReport {
        &self.last_report
    }

    /// Apply one C09 vertical-rain interval atomically.
    ///
    /// - An identical duplicate of the last applied interval returns
    ///   [`ApplyOutcome::Duplicate`] without adding mass or modifying state.
    /// - A conflicting digest for the same tick or a missing predecessor is refused
    ///   with state unchanged.
    /// - A zero-flux (source-off) interval publishes a zero-input receipt, runs
    ///   the ordinary drainage step and advances the cursor.
    ///
    /// # Errors
    /// Returns [`RainError`] if the interval is invalid, conflicts with an already
    /// applied digest, skips a predecessor or fails model validation.
    pub fn apply(
        &mut self,
        tree: &Tree,
        class: usize,
        interval: RainInterval,
    ) -> Result<ApplyOutcome, RainError> {
        interval.validate()?;
        let digest = interval.digest();
        if self.cursor.applied_tick > 0 && interval.to_tick == self.cursor.applied_tick {
            if digest == self.cursor.last_digest {
                return Ok(ApplyOutcome::Duplicate(self.last_receipt));
            }
            return Err(RainError::State(
                "conflicting duplicate rain interval digest",
            ));
        }
        if interval.from_tick != self.cursor.applied_tick {
            return Err(RainError::State("missing predecessor rain interval"));
        }

        let mut next_state = self.state.clone();
        let mut next_stores = self.stores.clone();
        let mut next_report = TickReport::default();
        let before = *next_state.account();
        let rain = interval.rain();
        next_state.step_with(
            tree,
            rain,
            &next_stores,
            class,
            interval.world_dt,
            1,
            &mut next_report,
        )?;
        next_stores.step(rain, interval.world_dt)?;
        let after = *next_state.account();

        let incident_kg = (after.rain - before.rain) * KG_PER_CUBIC_METRE;
        let canopy_sink_kg = (after.canopy - before.canopy) * KG_PER_CUBIC_METRE;
        let first_receiver_kg = incident_kg - canopy_sink_kg;
        let receipt = RainReceipt {
            interval_tick: interval.to_tick,
            digest,
            incident_kg,
            canopy_sink_kg,
            first_receiver_kg,
            account: after,
        };
        let stream_digest = fnv_update(
            if self.cursor.applied_tick == 0 {
                FNV_OFFSET
            } else {
                self.cursor.stream_digest
            },
            &digest.to_le_bytes(),
        );
        self.state = next_state;
        self.stores = next_stores;
        self.last_report = next_report;
        self.last_interval = Some(interval);
        self.last_receipt = receipt;
        self.cursor = StreamCursor {
            applied_tick: interval.to_tick,
            source_revision: interval.source_revision,
            control_epoch: interval.control_epoch,
            last_digest: digest,
            stream_digest,
        };
        Ok(ApplyOutcome::Applied(receipt))
    }
}
