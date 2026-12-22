//! Little-endian save of the committed state, including the origin of
//! integrated drift when the first two seconds have rolled out of memory.
//! Terrain and source products are supplied by the owning game's save.
use super::{
    ContactPage, DropHistory, RainError, RainField, RainRegion, RainState, RainTiles,
    SpatialReceipt, Store, StreamCursor,
};
use crate::{Precipitation, state::Reader};
use std::sync::Arc;

const MAGIC: &[u8; 8] = b"THRWIND2";

fn integer(out: &mut Vec<u8>, n: u64) {
    out.extend(n.to_le_bytes());
}
fn put(out: &mut Vec<u8>, values: impl IntoIterator<Item = f64>) {
    for value in values {
        out.extend(value.to_le_bytes());
    }
}
fn size(r: &mut Reader<'_>) -> Result<usize, RainError> {
    usize::try_from(r.u64()?).map_err(|_| RainError::State("spatial count overflow"))
}
fn scalar(r: &mut Reader<'_>) -> Result<f64, RainError> {
    let value = r.f64()?;
    if !value.is_finite() {
        return Err(RainError::State("nonfinite spatial value"));
    }
    Ok(value)
}
fn amount(r: &mut Reader<'_>) -> Result<f64, RainError> {
    let value = scalar(r)?;
    if value < 0.0 {
        return Err(RainError::State("negative spatial inventory"));
    }
    Ok(value)
}
fn unit(r: &mut Reader<'_>) -> Result<f64, RainError> {
    let value = amount(r)?;
    if value > 1.0 {
        return Err(RainError::State("spatial fraction exceeds one"));
    }
    Ok(value)
}

fn write_slice(out: &mut Vec<u8>, values: &Arc<[f64]>, last: Option<&Arc<[f64]>>) {
    let repeat = last.is_some_and(|p| Arc::ptr_eq(p, values));
    out.push(u8::from(repeat));
    if !repeat {
        put(out, values.iter().copied());
    }
}

fn read_slice(
    r: &mut Reader<'_>,
    count: usize,
    last: Option<&Arc<[f64]>>,
    read: fn(&mut Reader<'_>) -> Result<f64, RainError>,
) -> Result<Arc<[f64]>, RainError> {
    match r.take(1)?[0] {
        0 => (0..count).map(|_| read(r)).collect(),
        1 => last
            .cloned()
            .ok_or(RainError::State("missing previous contact page")),
        _ => Err(RainError::State("invalid contact page")),
    }
}

impl RainTiles {
    /// Save a committed physical snapshot. Visual quality and camera are absent.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(MAGIC);
        let c = self.cursor;
        for value in [
            c.applied_tick,
            c.source_revision,
            c.control_epoch,
            c.last_digest,
            c.stream_digest,
        ] {
            integer(&mut out, value);
        }
        for product in self.products {
            integer(&mut out, product);
        }
        let s = self.receipt;
        put(
            &mut out,
            [
                s.incident,
                s.intercepted,
                s.roofs,
                s.walls,
                s.ground,
                s.puddles,
                s.external_reservoir,
                s.percolated,
                s.dried,
                s.edge,
                s.before,
                s.after,
            ],
        );
        integer(&mut out, self.stores.len() as u64);
        integer(&mut out, self.sides.len() as u64);
        for store in self.stores.iter().chain(&self.sides) {
            put(&mut out, [store.surface, store.fill]);
        }
        put(&mut out, self.exposure.iter().copied());
        let pool = self
            .hollows
            .as_ref()
            .map(RainState::encode)
            .unwrap_or_default();
        integer(&mut out, pool.len() as u64);
        out.extend(pool);
        put(&mut out, [self.history.step()]);
        let pages = self.history.pages();
        integer(&mut out, pages.len() as u64);
        if let Some(origin) = self.history.first_drift() {
            put(&mut out, origin);
        }
        let mut last: Option<&ContactPage> = None;
        for (page, contact) in pages.zip(&self.contacts) {
            integer(&mut out, page.tick());
            write_slice(&mut out, &contact.levels, last.map(|p| &p.levels));
            write_slice(&mut out, &contact.film, last.map(|p| &p.film));
            last = Some(contact);
            let region = page.region();
            put(
                &mut out,
                [region.origin[0], region.origin[1], region.spacing],
            );
            for n in region.size {
                integer(&mut out, n as u64);
            }
            for cell in page.cells() {
                put(
                    &mut out,
                    [
                        cell.flux,
                        cell.velocity[0],
                        cell.velocity[1],
                        cell.velocity[2],
                    ],
                );
            }
        }
        out
    }

    /// Restore against the matching immutable products. Validate the entire
    /// stream before publishing any part of it.
    /// # Errors
    /// Refuses unknown versions, changed products or layout, incomplete
    /// history, malformed stores and trailing bytes, leaving the state intact.
    pub fn restore(&mut self, data: &[u8], products: [u64; 2]) -> Result<(), RainError> {
        let mut r = Reader { bytes: data, at: 0 };
        if r.take(8)? != MAGIC {
            return Err(RainError::State("spatial version mismatch"));
        }
        let cursor = StreamCursor {
            applied_tick: r.u64()?,
            source_revision: r.u64()?,
            control_epoch: r.u64()?,
            last_digest: r.u64()?,
            stream_digest: r.u64()?,
        };
        let revision = [r.u64()?, r.u64()?];
        if cursor.applied_tick > 0 && revision != products {
            return Err(RainError::State("different receiver products"));
        }
        let receipt = SpatialReceipt {
            tick: cursor.applied_tick,
            incident: amount(&mut r)?,
            intercepted: amount(&mut r)?,
            roofs: amount(&mut r)?,
            walls: amount(&mut r)?,
            ground: amount(&mut r)?,
            puddles: amount(&mut r)?,
            external_reservoir: amount(&mut r)?,
            percolated: amount(&mut r)?,
            dried: amount(&mut r)?,
            edge: amount(&mut r)?,
            before: amount(&mut r)?,
            after: amount(&mut r)?,
        };
        if size(&mut r)? != self.stores.len() || size(&mut r)? != self.sides.len() {
            return Err(RainError::State("spatial layout mismatch"));
        }
        let mut next = self.clone();
        next.cursor = cursor;
        next.products = revision;
        next.receipt = receipt;
        for store in next.stores.iter_mut().chain(&mut next.sides) {
            *store = Store {
                surface: amount(&mut r)?,
                fill: unit(&mut r)?,
            };
        }
        for v in &mut next.exposure {
            *v = unit(&mut r)?;
        }
        let count = size(&mut r)?;
        let bytes = r.take(count)?;
        if let Some(tree) = &next.terrain.tree {
            let state = RainState::decode(bytes, tree)?;
            next.levels = state.levels(tree);
            next.hollows = Some(state);
        } else if count != 0 {
            return Err(RainError::State("unexpected saved hollows"));
        }
        let dt = scalar(&mut r)?;
        if dt.to_bits() != next.history.step().to_bits() {
            return Err(RainError::State("rain clock changed"));
        }
        next.history = DropHistory::new(dt)?;
        next.contacts.clear();
        let pages = size(&mut r)?;
        if pages as u64 != cursor.applied_tick.min(next.history.capacity() as u64) {
            return Err(RainError::State("wrong history length"));
        }
        if pages > 0 {
            let origin = [scalar(&mut r)?, scalar(&mut r)?];
            for index in 0..pages {
                let tick = r.u64()?;
                if tick != cursor.applied_tick - (pages - index) as u64 {
                    return Err(RainError::State("history cursor mismatch"));
                }
                let last = next.contacts.back();
                let levels =
                    read_slice(&mut r, next.levels.len(), last.map(|p| &p.levels), scalar)?;
                let film = read_slice(&mut r, next.stores.len(), last.map(|p| &p.film), amount)?;
                next.contacts.push_back(ContactPage { levels, film });
                let region = RainRegion {
                    origin: [scalar(&mut r)?, scalar(&mut r)?],
                    spacing: scalar(&mut r)?,
                    size: [size(&mut r)?, size(&mut r)?],
                };
                let count = region.count()?;
                if region != next.terrain.weather {
                    return Err(RainError::State("saved weather domain mismatch"));
                }
                if count > (data.len() - r.at) / 32 {
                    return Err(RainError::State("missing weather cells"));
                }
                let mut cells = Vec::with_capacity(count);
                for _ in 0..count {
                    cells.push(Precipitation {
                        flux: amount(&mut r)?,
                        velocity: [scalar(&mut r)?, scalar(&mut r)?, scalar(&mut r)?],
                    });
                }
                next.history
                    .commit(RainField::from_cells(region, tick, cells)?)?;
                if index == 0 {
                    next.history.set_start(origin);
                }
            }
        }
        if r.at != data.len() {
            return Err(RainError::State("trailing spatial data"));
        }
        *self = next;
        Ok(())
    }
}
