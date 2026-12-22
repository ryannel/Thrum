//! First contacts are partitioned at the old water levels. Only after
//! the last tile has contributed do levels spill, merge or part.
use super::{
    DENSITY, Drain, GroundClass, RainError, RainInterval, RainTiles, ShelterGrid, ShelterHit,
    SpatialReceipt, Store, TickReport, relief_share, step_store,
};
use crate::Precipitation;

#[derive(Default)]
struct Partition {
    hits: Vec<ShelterHit>,
    sides: Vec<f64>,
}

impl Partition {
    fn ray(
        &mut self,
        grid: &ShelterGrid,
        point: [f64; 3],
        velocity: [f64; 3],
        input: f64,
        account: &mut SpatialReceipt,
    ) -> f64 {
        grid.upwind(point, velocity, &mut self.hits);
        self.allocate(input, account)
    }

    fn allocate(&mut self, input: f64, account: &mut SpatialReceipt) -> f64 {
        let mut through = 1.0;
        for hit in &self.hits {
            let caught = input * through * (1.0 - hit.share);
            if hit.share > 0.0 {
                account.intercepted += caught;
            } else {
                self.sides[hit.side] += caught;
                if hit.normal[1].abs() < 1e-6 {
                    account.walls += caught;
                } else {
                    account.roofs += caught;
                }
            }
            through *= hit.share;
            if through == 0.0 {
                break;
            }
        }
        through
    }

    fn share(
        &mut self,
        grid: &ShelterGrid,
        point: [f64; 3],
        rain: Precipitation,
        input: f64,
        account: &mut SpatialReceipt,
    ) -> f64 {
        if rain.velocity[0] == 0.0 && rain.velocity[2] == 0.0 {
            return grid.canopy().integrate(point, 0.0, |at, area, share| {
                grid.upwind(at, rain.velocity, &mut self.hits);
                // A receiver inside a thick roof may see its upper face,
                // while vertical transmission is defined by the underside.
                let loss = 1.0 - self.hits.iter().map(|h| h.share).product::<f64>();
                if loss > 0.0 {
                    self.allocate(input * area * (1.0 - share) / loss, account);
                }
            });
        }
        let d = 0.25 * grid.edge_width();
        if grid.open(point, rain.velocity, d) {
            return 1.0;
        }
        if d <= 0.0 {
            return self.ray(grid, point, rain.velocity, input, account);
        }
        let [x, y, z] = point;
        let mut share = 0.0;
        for [dx, dz] in [[-d, -d], [-d, d], [d, -d], [d, d]] {
            share += 0.25
                * self.ray(
                    grid,
                    [x + dx, y, z + dz],
                    rain.velocity,
                    input * 0.25,
                    account,
                );
        }
        share
    }
}

fn wet(
    store: &mut Store,
    mut class: GroundClass,
    normal: [f64; 3],
    area: f64,
    input: f64,
    interval: RainInterval,
    receipt: &mut SpatialReceipt,
) -> f64 {
    class.relief *= relief_share(&class, normal);
    let scale = area * DENSITY;
    let dt = interval.world_dt;
    receipt.before += store.water(class.pores) * scale;
    let flow = step_store(
        &class,
        store,
        input / scale,
        interval.drying * dt / DENSITY,
        dt,
    );
    receipt.dried += flow.dried * scale;
    receipt.percolated += flow.percolated * scale;
    receipt.after += store.water(class.pores) * scale;
    flow.runoff * scale
}

impl RainTiles {
    pub(super) fn advance(&mut self, interval: RainInterval) -> Result<(), RainError> {
        let mut receipt = SpatialReceipt {
            tick: interval.to_tick,
            ..SpatialReceipt::default()
        };
        let terrain = std::sync::Arc::clone(&self.terrain);
        let region = terrain.region;
        let area = region.spacing.powi(2);
        let mut partition = Partition {
            sides: vec![0.0; self.sides.len()],
            ..Partition::default()
        };
        if let Some(state) = &self.hollows {
            receipt.before += DENSITY * state.held();
        }
        for (i, &patch) in terrain.ground.iter().enumerate() {
            let [x, z] = region.centre(i);
            let rain = self
                .history
                .latest()
                .and_then(|field| field.at([x, z]))
                .ok_or(RainError::Input("weather does not cover the terrain"))?;
            let level = self.level(patch);
            let flooded = level > patch.bed;
            let normal = if flooded {
                [0.0, 1.0, 0.0]
            } else {
                patch.normal
            };
            let incident = rain.incident(normal) * interval.world_dt * area / normal[1];
            let point = [x, patch.bed.max(level), z];
            receipt.incident += incident;
            let reach = partition.share(&terrain.shelters, point, rain, incident, &mut receipt);
            self.exposure[i] = reach;
            let kg = incident * reach;
            if flooded {
                match patch.drain {
                    Drain::Reservoir(_) => receipt.external_reservoir += kg,
                    Drain::Hollow(h) => {
                        receipt.puddles += kg;
                        self.flooded(i, h, kg, interval, &mut receipt)?;
                    }
                    Drain::Edge => return Err(RainError::State("unowned pool")),
                }
            } else {
                receipt.ground += kg;
                let runoff = wet(
                    &mut self.stores[i],
                    terrain.classes[patch.class],
                    normal,
                    area / normal[1],
                    kg,
                    interval,
                    &mut receipt,
                );
                match patch.drain {
                    Drain::Hollow(h) => self.add_to_pool(h, runoff)?,
                    Drain::Edge | Drain::Reservoir(_) => receipt.edge += runoff,
                }
            }
        }
        for (i, kg) in partition.sides.into_iter().enumerate() {
            let (normal, area) = terrain
                .shelters
                .side(i)
                .ok_or(RainError::State("unknown shelter side"))?;
            let excess = wet(
                &mut self.sides[i],
                terrain.classes[0],
                normal,
                area,
                kg,
                interval,
                &mut receipt,
            );
            receipt.edge += excess;
        }
        if let (Some(state), Some(tree)) = (&mut self.hollows, &terrain.tree) {
            let mut report = TickReport::default();
            state.settle(tree, &mut report);
            state.account.edge += report.edge_spill;
            state.tick = interval.to_tick;
            self.levels = state.levels(tree);
            receipt.edge += report.edge_spill * DENSITY;
            receipt.after += state.held() * DENSITY;
        }
        self.receipt = receipt;
        Ok(())
    }

    fn add_to_pool(&mut self, h: u32, kg: f64) -> Result<(), RainError> {
        let (Some(state), Some(tree)) = (&mut self.hollows, &self.terrain.tree) else {
            return Err(RainError::State("ground drains into absent pool"));
        };
        let node = state.holder(tree, h) as usize;
        state.volume[node] += kg / DENSITY;
        state.account.rain += kg / DENSITY;
        Ok(())
    }

    // Surface film joins the free water once as the shoreline advances.
    // Pores remain with their tile. Debit only what the bed took, and
    // evaporate only from the exposed surface of the pool.
    fn flooded(
        &mut self,
        i: usize,
        h: u32,
        kg: f64,
        interval: RainInterval,
        receipt: &mut SpatialReceipt,
    ) -> Result<(), RainError> {
        let patch = self.terrain.ground[i];
        let class = self.terrain.classes[patch.class];
        let area = self.terrain.region.spacing.powi(2);
        let real = area / patch.normal[1];
        let film = self.stores[i].surface * real;
        receipt.before += self.stores[i].water(class.pores) * real * DENSITY;
        self.stores[i].surface = 0.0;
        self.add_to_pool(h, kg + DENSITY * film)?;
        let (Some(state), Some(tree)) = (&mut self.hollows, &self.terrain.tree) else {
            return Err(RainError::State("missing spatial pool"));
        };
        let node = state.holder(tree, h) as usize;
        let pool = &mut state.volume[node];
        let dt = interval.world_dt;
        let dried = (*pool).min(area * interval.drying * dt / DENSITY);
        *pool -= dried;
        receipt.dried += dried * DENSITY;
        state.account.dried += dried;
        let supply = (*pool / real).min((class.soak + class.percolation) * dt / DENSITY);
        let bed = GroundClass {
            relief: 0.0,
            ..class
        };
        let flow = step_store(&bed, &mut self.stores[i], supply, 0.0, dt);
        let take = (*pool).min((supply - flow.runoff) * real);
        *pool -= take;
        state.account.percolated += take;
        receipt.percolated += flow.percolated * real * DENSITY;
        receipt.after += self.stores[i].water(class.pores) * real * DENSITY;
        Ok(())
    }
}
