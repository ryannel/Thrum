//! Per-view projection of the committed spatial rain domain. The same
//! schedule emits both the after-opaque geometry and the local wave input.
//! No simulation state is mutated during preparation or recording.
mod moving;
use super::RainSurface;
use std::sync::{Arc, Mutex};
use thrum_rain_model::{
    DropScratch, ImpactSchedule, RainImpacts, RainReceivers, RainRegion, RainWindow, Receiver,
    ScheduledImpact, StreamCursor,
};
use thrum_render::contribution::ContributionFrame;
use thrum_sea::rain::Bands;
use thrum_water_model::{CanopyGrid, Drop, Exposure, Map, RainBands};

/// Near-field events in the last submitted view. Streaks count falling
/// drops and splashes count impacts, independent of the spray vertex count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RainImpactReport {
    /// Airborne streak records.
    pub streaks: usize,
    /// Ballistic splash emitters.
    pub splashes: usize,
    /// Ring records in the world-aligned local pair.
    pub rings: usize,
    /// Streaks in the total that end on a moving surface.
    pub moving_streaks: usize,
    /// Splash emitters in the total that ride a moving surface.
    pub moving_splashes: usize,
    /// World drops withheld from the lake because a moving surface intercepted them.
    pub intercepted: usize,
}

/// A world-tick source shared by water queries and the view. Writers
/// commit tiles and band history under the map lock, in map → tiles
/// order. The entry and lower planes are fixed in the world.
#[derive(Clone)]
pub struct SpatialRain {
    tiles: Arc<Mutex<dyn RainReceivers>>,
    bottom: f64,
    top: f64,
    uniform_exterior: bool,
}

impl SpatialRain {
    /// Connect a populated or cold domain. Heights are metres above the
    /// world datum. Keep the entry plane above the highest shelter and
    /// all relevant ground within the drop history's flight interval.
    /// # Errors
    /// Invalid bounds, unavailable tiles, or an exposed roof above entry.
    pub fn new(
        tiles: Arc<Mutex<impl RainReceivers + 'static>>,
        bottom: f64,
        top: f64,
    ) -> Result<Self, crate::WaterError> {
        let grid = tiles
            .lock()
            .map_err(|_| crate::WaterError::UnavailableMap)?;
        let field = grid.field();
        let highest = grid.highest_bed();
        if !bottom.is_finite()
            || !top.is_finite()
            || bottom >= top
            || field.shelters.ceiling() > top
            || !highest.is_finite()
            || highest >= top
            || field.region.count().ok() != Some(field.exposures.len())
            || field.weather.count().is_err()
            || [0, field.exposures.len() - 1]
                .iter()
                .any(|&i| field.weather.index(field.region.centre(i)).is_none())
            || field.exposures.iter().any(|p| !(0.0..=1.0).contains(p))
        {
            return Err(crate::WaterError::UnsupportedMap(
                "invalid rain flight bounds",
            ));
        }
        drop(grid);
        Ok(Self {
            tiles,
            bottom,
            top,
            uniform_exterior: false,
        })
    }

    /// Keep a game's uniform rain outside the local receiver area. Use
    /// this when the rest of the map has no shared contact plane, for
    /// example a hilltop courtyard overlooking a beach and a higher lake.
    #[must_use]
    pub fn with_uniform_exterior(mut self) -> Self {
        self.uniform_exterior = true;
        self
    }
}

impl Exposure for SpatialRain {
    fn canopy_grid(&self) -> Option<CanopyGrid> {
        self.tiles
            .lock()
            .ok()?
            .field()
            .shelters
            .canopy()
            .canopy_grid()
    }

    fn exposure(&self, point: [f64; 3]) -> f64 {
        let tiles = self.tiles.lock().expect("rain tiles");
        let domain = tiles.field();
        let Some(field) = domain.history.latest() else {
            return 0.0;
        };
        let Some(sample) = field.at([point[0], point[2]]) else {
            return 0.0;
        };
        if field.peak() <= 0.0 {
            return 0.0;
        }
        let share = tiles.moving().iter().fold(
            domain.shelters.exposure(point, sample.velocity),
            |open, body| open * body.water_exposure(point),
        );
        (sample.flux / field.peak() * share).sqrt()
    }
}

pub(super) struct View<'a> {
    pub frame: &'a ContributionFrame,
    pub time: f64,
    pub previous: f64,
    pub map: &'a Map,
    pub quality: u32,
}

impl View<'_> {
    fn impacts(&self) -> RainImpacts {
        match self.quality {
            0 => RainImpacts::Off,
            1 => RainImpacts::Low,
            2 => RainImpacts::Medium,
            3 => RainImpacts::High,
            _ => RainImpacts::Ultra,
        }
    }

    fn window(&self, source: &SpatialRain) -> RainWindow {
        let direction = std::array::from_fn(|i| f64::from(self.frame.unjittered_view_proj[i][3]));
        RainWindow::new(
            self.frame.camera.map(f64::from),
            direction,
            source.top,
            source.bottom,
        )
    }
}

// One instance for a streak. A splash reuses the same record for its
// crown and spray segments. Position and age come directly from the hit,
// without requantising its world coordinates or looking up today's shelter.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Event {
    head_size: [f32; 4],
    tail_weight: [f32; 4],
    // Streaks carry shutter coverage in z. Splashes use age, incoming
    // x slope, water depth and incoming z slope at the instant of impact.
    // Negative depth encodes a moving contact's stable local seed.
    phase: [f32; 4],
}

const SHUTTER: f64 = 1.0 / 60.0;
// The lip of the impact and four secondary droplets share the first hit.
const SPLASH_SEGMENTS: u32 = 5;
const EVENT_LIMIT: usize = 2 * Bands::NEAR_LIMIT;

// Each bin supplies two samples in the inner air volume, one in the
// distant sheet and one on the surface. Keep bins fixed so a stronger
// shower adds drops without relocating those already falling. Only
// coarsen for schedules beyond the normal 256 drops per m² per second.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "nonnegative weather rate capped at 16,384 bins"
)]
fn residual_bins(peak: f32) -> (u32, f32) {
    let bins = (peak * 64.0).ceil().min(16_384.0);
    let step = (peak / 16_384.0).max(1.0 / 64.0);
    (4 * bins as u32, step)
}

#[test]
fn rain_bins_cover_air_and_surface_from_onset_to_saturation() {
    for peak in [0.0, 0.0001, 0.9, 8.0, 64.0, 145.8, 256.0, 512.0] {
        let (instances, step) = residual_bins(peak);
        assert_eq!(instances % 4, 0);
        assert_eq!(instances == 0, peak == 0.0);
        let bins = f32::from(u16::try_from(instances / 4).unwrap());
        assert!(bins <= 16_384.0);
        assert!((bins - 1.0) * step < peak && peak <= bins * step);
        if peak <= 256.0 {
            assert!((step - 1.0 / 64.0).abs() < f32::EPSILON);
            // Sixteen contacts per second per bin spread over 32 × 32 m.
            assert!((bins * 16.0 / (32.0 * 32.0) - peak).abs() < step);
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn contact_vertices_read_the_submitted_event_layout() {
    use thrum_test_support::{record, records};
    records::named(
        "rain impact event",
        &records::declarations(include_str!("../rain_streaks.wgsl")),
        &[record!(Event as "RainEvent", head_size, tail_weight, phase)],
    );
}

#[derive(Default)]
struct Contacts {
    schedule: ImpactSchedule,
    crossing: DropScratch,
    events: Vec<Event>,
    spray: Vec<Event>,
    report: RainImpactReport,
}

impl Contacts {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded local metres and times in GPU units"
    )]
    fn on_deck(
        &mut self,
        tiles: &dyn RainReceivers,
        model: &RainBands,
        quality: RainImpacts,
        view: RainWindow,
        now: f64,
    ) {
        let xyz = |p: [f64; 3], w| [p[0] as f32, p[1] as f32, p[2] as f32, w];
        for body in tiles.moving() {
            let Some(pose) = body.pose_at(now) else {
                continue;
            };
            // Move the camera footprint into the same lattice as the
            // shelter. Its release plane is fixed to this body's datum.
            let [x, _, z] = pose.to_local([view.centre[0], pose.position[1], view.centre[1]]);
            let local = RainWindow {
                centre: [x, z],
                top: view.top.max(body.grid().ceiling() + 0.1),
                bottom: view.bottom,
            };
            let (origin, step, size) = body.grid().lattice();
            if (0..2).any(|i| {
                let d = local.centre[i] - origin[i];
                d < -RainWindow::OUTER || d > step * size[i] as f64 + RainWindow::OUTER
            }) {
                continue;
            }
            for entry in self
                .schedule
                .evaluate(body, model, quality, local, now, SHUTTER)
            {
                let impact = entry.impact;
                let Some(contact) = body.contact(impact, now, SHUTTER) else {
                    continue;
                };
                let drop = impact.drop;
                let size = (model.table().classes[drop.class].diameter * 1000.) as f32;
                let weight = entry.weight as f32;
                if let Some([head, tail]) = contact.phases.streak {
                    self.events.push(Event {
                        head_size: xyz(head, size),
                        tail_weight: xyz(tail, weight),
                        phase: [
                            -1.,
                            0.,
                            ((now - drop.time) / SHUTTER).clamp(0., 1.) as f32,
                            0.,
                        ],
                    });
                }
                if let Some(age) = contact.phases.splash {
                    let [vx, vy, vz] = contact.velocity;
                    let fall = (-vy).max(0.1);
                    self.spray.push(Event {
                        head_size: xyz(contact.point, size),
                        tail_weight: xyz(contact.normal, weight),
                        phase: [
                            age as f32,
                            (vx / fall) as f32,
                            -1. - drop.shelter as f32,
                            (vz / fall) as f32,
                        ],
                    });
                }
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "world metres, sizes and times in GPU units"
    )]
    fn generate(
        &mut self,
        view: &View<'_>,
        model: &RainBands,
        tiles: &dyn RainReceivers,
        window: RainWindow,
        rings: &mut Vec<Drop>,
    ) -> bool {
        self.events.clear();
        self.spray.clear();
        self.report = RainImpactReport::default();
        rings.clear();
        let origin = window.origin();
        let history = tiles.field().history;
        let visible =
            self.schedule
                .evaluate(tiles, model, view.impacts(), window, view.time, SHUTTER);
        for &ScheduledImpact {
            impact,
            phases,
            weight,
        } in visible
        {
            if matches!(impact.receiver, Receiver::Water(_))
                && tiles
                    .moving()
                    .iter()
                    .any(|body| body.intercepts(impact, history, &mut self.crossing))
            {
                self.report.intercepted += 1;
                continue;
            }
            let drop = impact.drop;
            let size = (model.table().classes[drop.class].diameter * 1000.0) as f32;
            let xyz = |p: [f64; 3], w| [p[0] as f32, p[1] as f32, p[2] as f32, w];
            if let Some([head, tail]) = phases.streak {
                self.events.push(Event {
                    head_size: xyz(head, size),
                    tail_weight: xyz(tail, weight as f32),
                    phase: [
                        -1.0,
                        0.0,
                        ((view.time - drop.time) / SHUTTER).clamp(0.0, 1.0) as f32,
                        0.0,
                    ],
                });
            }
            if let Some(age) = phases.splash {
                let [vx, _, vz] = impact.velocity(history).expect("retained impact");
                self.spray.push(Event {
                    head_size: xyz(impact.point, size),
                    tail_weight: xyz(impact.normal, weight as f32),
                    phase: [
                        age as f32,
                        (vx / drop.fall) as f32,
                        match impact.receiver {
                            Receiver::Water(depth) => depth as f32,
                            _ => 0.0,
                        },
                        (vz / drop.fall) as f32,
                    ],
                });
            }
            if let (Some(age), Receiver::Water(depth)) = (phases.ring, impact.receiver) {
                let xz = [impact.point[0], impact.point[2]];
                let current = view
                    .map
                    .sample(xz)
                    .filter(|s| s.depth > 0.0)
                    .map_or([0.0; 2], |s| s.row.current);
                let place = std::array::from_fn(|i| xz[i] + age * current[i] - origin[i]);
                rings.push(Drop {
                    band: 2,
                    place,
                    time: impact.time,
                    tick: model.history().tick_of(impact.time),
                    class: drop.class,
                    weight: weight.sqrt() * model.table().response(depth),
                });
            }
        }
        let world = (self.events.len(), self.spray.len());
        self.on_deck(tiles, model, view.impacts(), window, view.time);
        // An extreme profile can exceed the prepared bound. Keep the whole
        // periodic share in this case. A sliced list would leave orphan rings.
        if self.events.len() + self.spray.len() > EVENT_LIMIT || rings.len() > Bands::NEAR_LIMIT {
            self.events.clear();
            self.spray.clear();
            rings.clear();
            self.report = RainImpactReport::default();
            return false;
        }
        self.report.streaks = self.events.len();
        self.report.splashes = self.spray.len();
        self.report.moving_streaks = self.events.len() - world.0;
        self.report.moving_splashes = self.spray.len() - world.1;
        self.events.append(&mut self.spray);
        true
    }
}

pub(super) struct Local {
    source: SpatialRain,
    region: RainRegion,
    interval_start: usize,
    tile_start: usize,
    body_start: usize,
    bodies: Vec<usize>,
    cursor: Option<StreamCursor>,
    row: Vec<[f32; 4]>,
    contacts: Contacts,
    residual: u32,
    pub(super) rings: Vec<Drop>,
}

impl Local {
    pub(super) fn capacity(spatial: bool) -> u64 {
        (size_of::<Event>() * if spatial { EVENT_LIMIT } else { 1 }) as u64
    }

    pub(super) fn new(
        source: &SpatialRain,
        records: &mut Vec<[f32; 4]>,
        width: usize,
    ) -> Result<Box<Self>, String> {
        let tiles = source.tiles.lock().map_err(|_| "rain tiles unavailable")?;
        let domain = tiles.field();
        let region = domain.region;
        let interval_start = moving::columns(domain.shelters, records);
        let bodies = tiles
            .moving()
            .iter()
            .map(|body| moving::columns(body.grid(), records))
            .collect::<Vec<_>>();
        let tile_start = records.len().div_ceil(width) * width;
        let weather = domain.weather.count().map_err(|e| e.to_string())?;
        let body_start = domain.exposures.len() + weather;
        let tile_count = (body_start + moving::ROWS * bodies.len()).div_ceil(width) * width;
        if tile_start + tile_count > 1 << 24 {
            return Err("spatial rain exceeds exact texture indices".into());
        }
        records.resize(tile_start + tile_count, [0.0; 4]);
        Ok(Box::new(Self {
            source: source.clone(),
            region,
            interval_start,
            tile_start,
            body_start,
            bodies,
            cursor: None,
            row: vec![[0.0; 4]; tile_count],
            contacts: Contacts::default(),
            residual: 0,
            rings: Vec::new(),
        }))
    }

    pub(super) fn instances(&self) -> u32 {
        let report = self.report();
        self.residual
            + u32::try_from(report.streaks).expect("bounded streaks")
            + SPLASH_SEGMENTS * u32::try_from(report.splashes).expect("bounded spray")
    }

    pub(super) fn report(&self) -> RainImpactReport {
        RainImpactReport {
            rings: self.rings.len(),
            ..self.contacts.report
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "world metres and validated texture dimensions"
    )]
    fn upload(
        &mut self,
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
        tiles: &dyn RainReceivers,
        model: &RainBands,
        time: f64,
    ) {
        let domain = tiles.field();
        let Some(field) = domain.history.latest() else {
            return;
        };
        if self.cursor == Some(domain.cursor) && self.bodies.is_empty() {
            return;
        }
        let end = domain.history.end().expect("committed weather");
        for (i, &exposure) in domain.exposures.iter().enumerate() {
            let xz = self.region.centre(i);
            let here = field.at(xz).expect("committed weather covers terrain");
            let rate = model.profile().count * model.table().scheduled_share(here.flux);
            let surface = tiles.surface_at(xz, end).expect("ground in region");
            self.row[i] = [
                rate as f32,
                exposure as f32,
                surface.height as f32,
                here.flux as f32,
            ];
        }
        // The coarse incident field extends over open water beyond the
        // last detailed store. It shares the existing surface upload.
        let remaining = &mut self.row[domain.exposures.len()..];
        for (out, here) in remaining.iter_mut().zip(field.cells()) {
            let rate = model.profile().count * model.table().scheduled_share(here.flux);
            *out = [
                rate as f32,
                1.0,
                self.source.bottom as f32,
                here.flux as f32,
            ];
        }
        moving::encode(
            &mut self.row[self.body_start..],
            tiles.moving(),
            &self.bodies,
            time,
        );
        self.cursor = Some(domain.cursor);
        let width = texture.width();
        let mut copy = texture.as_image_copy();
        copy.origin.y = self.tile_start as u32 / width;
        queue.write_texture(
            copy,
            bytemuck::cast_slice(&self.row),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 16),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width,
                height: self.row.len() as u32 / width,
                depth_or_array_layers: 1,
            },
        );
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "prepared array and event limits and GPU world units"
    )]
    pub(super) fn record(
        &mut self,
        view: &View<'_>,
        settings: &mut RainSurface,
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
        events: &wgpu::Buffer,
    ) -> f32 {
        self.rings.clear();
        self.contacts.events.clear();
        self.contacts.report = RainImpactReport::default();
        self.residual = 0;
        settings.handover = [0.0; 4];
        settings.local_field = [0.0; 4];
        settings.events = [0.0; 4];
        settings.moving = [0.; 4];
        let Some(model) = view.map.rain() else {
            return 0.0;
        };
        let source = self.source.clone();
        let tiles = source.tiles.lock().expect("rain tiles");
        let domain = tiles.field();
        let history = domain.history;
        let Some(field) = history.latest() else {
            return 0.0;
        };
        let window = view.window(&source);
        // The residual spray covers a 32 m square. Clear the previous
        // view's instances before falling back to the uniform field.
        if source.uniform_exterior
            && (0..2).any(|axis| {
                let offset = window.centre[axis] - self.region.origin[axis];
                offset < -16.0
                    || offset > self.region.size[axis] as f64 * self.region.spacing + 16.0
            })
        {
            settings.tiles = [0.0; 4];
            self.residual = super::Rain::STREAK_COUNT;
            return settings.streak[0];
        }
        self.upload(queue, texture, &*tiles, model, view.time);
        settings.moving = [
            (self.tile_start + self.body_start) as f32,
            self.bodies.len() as f32,
            0.,
            0.,
        ];
        let admitted = self
            .contacts
            .generate(view, model, &*tiles, window, &mut self.rings);
        let [x, z] = window.origin();
        settings.local_field = [
            x as f32,
            z as f32,
            RainWindow::SIDE as f32,
            f32::from(!self.rings.is_empty()),
        ];
        let track = if admitted {
            view.impacts().ceiling()
        } else {
            0.0
        };
        settings.handover = [
            RainWindow::INNER as f32,
            RainWindow::OUTER as f32,
            track as f32,
            (model.profile().count * model.table().scheduled_share(field.peak())) as f32,
        ];
        let region = self.region;
        settings.region = [
            region.origin[0] as f32,
            region.origin[1] as f32,
            region.spacing as f32,
            source.top as f32,
        ];
        settings.tiles = [
            region.size[0] as f32,
            region.size[1] as f32,
            self.tile_start as f32,
            self.interval_start as f32,
        ];
        let weather = field.region();
        settings.weather = [
            weather.origin[0] as f32,
            weather.origin[1] as f32,
            weather.spacing as f32,
            (self.tile_start + domain.exposures.len()) as f32,
        ];
        settings.weather_size = [weather.size[0] as f32, weather.size[1] as f32, 0.0, 0.0];
        let [vx, vz] = field.drift_velocity();
        let shift = history.drift(view.time).unwrap_or_default();
        let elapsed = view.time - view.previous;
        let blend = if view.frame.history_reset || elapsed <= 0.0 {
            0.0
        } else {
            (SHUTTER / elapsed).min(1.0)
        };
        settings.wind = [
            shift[0] as f32,
            shift[1] as f32,
            -field.cells()[0].velocity[1] as f32,
            blend as f32,
        ];
        settings.streak[2] = vx as f32;
        settings.streak[3] = vz as f32;
        if view.impacts() == RainImpacts::Off {
            return 0.0;
        }
        // The shader removes the share already in flight as coupled drops.
        (self.residual, settings.streak[0]) = residual_bins(settings.handover[3]);
        settings.events = [
            self.contacts.report.streaks as f32,
            self.residual as f32,
            SHUTTER as f32,
            SPLASH_SEGMENTS as f32,
        ];
        if !self.contacts.events.is_empty() {
            queue.write_buffer(events, 0, bytemuck::cast_slice(&self.contacts.events));
            return 1.0;
        }
        settings.handover[3]
    }
}
