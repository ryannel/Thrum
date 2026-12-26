//! Layered ground on the scene contribution seam.
//!
//! A [`Ground`] draws the land that a [`Feed`] shows it. Patches of one grid double in size with
//! distance and slide into one another (`select.rs`, `ground.wgsl`). Near by a pixel reads the soils
//! of its triangle's three corners, and their height maps decide which shows (`soils.wgsl`). Far off
//! a page is painted once and read as a picture (`paint.wgsl`). A page that has not come yet counts
//! as farther away than it is, so what is there already stands in for it with no gap.
//!
//! It shades through the scene's own source, so it takes the scene's light, shadow and air. The maps
//! of the Sun draw the same patches in the same shape and hear of each that slides (`casts.rs`), so
//! the ground does not shade itself. A lake that mirrors the scene draws the same patches from under
//! its surface (`mirrored.wgsl`).
#![forbid(unsafe_code)]

mod among;
mod casts;
mod feed;
mod gpu;
mod grass;
mod maker;
mod making;
mod pages;
mod rays;
mod select;

pub use feed::{
    Air, Feed, GrassLook, MadeSoil, Pictures, Piece, PieceShape, SheetPicture, Shown, SoilLook,
    SoilPictures, Walker,
};
pub use making::PicturesOnShapes;

use thrum_render::{
    contribution::{
        CasterChanges, ContributionFrame, ContributionPasses, QualityError, QualityInvalidation,
        QualityKnob, QualitySettings, SceneContribution, SceneSurface, SecondaryShadowCascade,
        SecondaryViewFrame, SecondaryViewSlot, ShadowBounds,
    },
    memory::{MemoryHeld, MemoryTally},
    pick::{PickPass, Thing},
    runtime::{FrameError, RenderPipeline},
    timing::{ContributedPass, PassOwners},
};
use web_time::Instant;

use casts::Cast;
use feed::Asked;
use gpu::{CORNERS, Frame, Kit, PaintPlace, Programs, Soils, Store, WALL};
use grass::Field;
use maker::{Maker, Want, make_all};
use pages::{Drawn, Pages, SHARP, float};
use rays::{Rays, Tracer};
use select::{Eye, RING, START};

/// Texels a frame paints beside pages with nothing yet: four whole ones.
const PAINTED: usize = 4 * 272 * 272;
/// The control over how many blades of grass a picture has, in hundredths of all there may be.
const BLADES: &str = "grass";
/// Who the ground's memory and time belong to.
pub const OWNER: &str = "ground";
/// What a [pick](thrum_render::pick) calls the blades that stand on it.
pub const GRASS: &str = "grass";

/// The ground of a scene, drawn from pages.
pub struct Ground {
    feed: Feed,
    /// How much of the grass is drawn, by somebody's choice or the governor's.
    quality: QualitySettings,
    kit: Option<(u64, Kit)>,
    programs: Option<Programs>,
    live: Option<Live>,
    maker: Option<Maker>,
    /// What the last submitted picture cast, for the maps of the Sun it left behind.
    cast: Option<Cast>,
    /// When the last picture was begun, for ground that comes up in time.
    clock: Option<Instant>,
    /// What traces the scene's rays, for which the ground has to be there.
    tracer: Option<Tracer>,
}

/// The group that the ground is bound to: after the scene's camera and light where it is shaded, and
/// after a map's camera where its shape alone is.
const SHADED: u32 = 2;
const SHAPED: u32 = 1;

/// Patches one after another among those written for a picture.
type Run = std::ops::Range<u32>;

/// One land on the device.
struct Live {
    shown: Shown,
    pages: Pages,
    soils: Soils,
    store: Store,
    drawn: Drawn,
    /// The pages to paint in this frame: each one's layer and texels a cell.
    painting: Vec<(u32, i32)>,
    /// The patches and the walls that the picture shows, and all of them for the maps of the Sun.
    /// A map is kept when the camera turns away, so it holds what no picture shows too.
    seen: [Run; 2],
    casting: [Run; 2],
    /// Round each patch and wall of `casting`.
    boxes: Vec<ShadowBounds>,
    /// Those of `casting` that each view beside the picture shows.
    mirrored: [[Vec<Run>; 2]; SecondaryViewSlot::MAX_COUNT],
    /// What this picture casts, until it is submitted.
    cast: Option<Cast>,
    /// The device has drawn this ground before.
    known: bool,
    rays: Option<Rays>,
}

impl Ground {
    /// Ground that draws what the feed shows.
    ///
    /// # Panics
    /// Never: its one control is within its range.
    #[must_use]
    pub fn new(feed: Feed) -> Self {
        let blades = QualityKnob {
            name: BLADES.into(),
            effect: "Blades of grass, in hundredths of those a full picture has",
            value: 100,
            range: 10..=200,
            invalidation: QualityInvalidation::None,
            governor_steps: Some([100, 60, 35]),
        };
        Self {
            feed,
            quality: QualitySettings::new(vec![blades]).expect("a value in its range"),
            kit: None,
            programs: None,
            live: None,
            maker: None,
            cast: None,
            clock: None,
            tracer: None,
        }
    }

    /// What it is told to draw by.
    #[must_use]
    pub const fn feed(&self) -> &Feed {
        &self.feed
    }

    /// Take on what is asked for, or nothing where no ground is shown.
    fn follow(&mut self) -> Option<Asked> {
        let asked = self.feed.asked();
        let Some(shown) = asked.shown.clone() else {
            self.live = None;
            return None;
        };
        let (_, kit) = self.kit.as_ref()?;
        let same_land = |live: &Live| std::sync::Arc::ptr_eq(&live.shown.land, &shown.land);
        if !self
            .live
            .as_ref()
            .is_some_and(|live| live.shown.same(&shown))
        {
            let kept = self
                .live
                .take()
                .filter(|live| live.soils.looks() == &*shown.soils);
            let soils = match kept {
                Some(live) if !same_land(&live) => live.soils,
                _ => Soils::new(kit, &shown.soils),
            };
            self.live = Some(Live {
                store: Store::new(kit, &shown.land, &soils),
                pages: Pages::new(std::sync::Arc::clone(&shown.land)),
                soils,
                shown,
                drawn: Drawn::default(),
                painting: Vec::new(),
                seen: [0..0, 0..0],
                casting: [0..0, 0..0],
                boxes: Vec::new(),
                mirrored: Default::default(),
                cast: None,
                known: false,
                rays: None,
            });
        }
        if let Some(live) = &mut self.live {
            live.pages.lose(asked.withheld);
            if self.tracer != live.rays.as_ref().map(|rays| rays.tracer) {
                live.rays = self.tracer.map(Rays::new);
            }
        }
        Some(asked)
    }

    /// Draw runs of patches and of walls with one program, whose group for the ground is `group`.
    fn draw_runs(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        program: impl FnOnce(&Programs) -> Option<&RenderPipeline>,
        group: u32,
        runs: impl FnOnce(&Live) -> [Vec<Run>; 2],
    ) {
        let (Some((_, kit)), Some(programs), Some(live)) = (&self.kit, &self.programs, &self.live)
        else {
            return;
        };
        let runs = runs(live);
        if runs.iter().all(Vec::is_empty) {
            return;
        }
        let Some(program) = program(programs) else {
            return;
        };
        pass.set_pipeline(program);
        // A map of the Sun is bound to the shape alone.
        let bound = if group == SHADED {
            &live.store.whole
        } else {
            &live.store.shape
        };
        pass.set_bind_group(group, bound, &[]);
        pass.set_vertex_buffer(0, live.store.squares.slice(..));
        pass.set_index_buffer(kit.grid.slice(..), wgpu::IndexFormat::Uint16);
        for (indices, runs) in [0..CORNERS, CORNERS..CORNERS + WALL].into_iter().zip(runs) {
            for run in runs {
                pass.draw_indexed(indices.clone(), 0, run);
            }
        }
    }

    fn draw_seen(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        program: impl FnOnce(&Programs) -> Option<&RenderPipeline>,
    ) {
        self.draw_runs(pass, program, SHADED, |live| {
            live.seen
                .clone()
                .map(|run| Vec::from_iter((!run.is_empty()).then_some(run)))
        });
    }

    fn draw_casters(
        &self,
        map: &SecondaryShadowCascade,
        pass: &mut wgpu::RenderPass<'_>,
        program: impl FnOnce(&Programs) -> Option<&RenderPipeline>,
    ) {
        self.draw_runs(pass, program, SHAPED, |live| {
            live.reached(|bounds| map.overlaps(bounds))
        });
    }
}

/// Whether some of a box may show in a view, on the side of its plane that it keeps.
fn shows(view: &SecondaryViewFrame, bounds: ShadowBounds) -> bool {
    let [x, y, z, offset] = view.record.clip_plane;
    let [low, high] = bounds.corners();
    let most = [x, y, z]
        .into_iter()
        .zip(low.into_iter().zip(high))
        .fold(offset, |sum, (along, (low, high))| {
            sum + (along * low).max(along * high)
        });
    (view.record.options[0] == 0.0 || most >= 0.0) && bounds.overlaps_clip(view.record.view_proj)
}

/// Where a picture is seen from. A long lens brings far ground near.
fn eye(frame: &ContributionFrame, stands: Option<[f32; 2]>, live: &Live) -> Eye {
    let land = &live.shown.land;
    let (origin, cell) = (land.origin().map(float), float(land.cell()));
    let matrix = glam::Mat4::from_cols_array_2d(&frame.unjittered_view_proj);
    let tall = matrix.row(1).truncate().length();
    // A lens of 60 degrees counts as it is.
    let lens = 3.0_f32.sqrt() / tall.max(1e-3);
    let [x, z] = stands.unwrap_or([frame.camera[0], frame.camera[2]]);
    let at = [(x - origin[0]) / cell, (z - origin[1]) / cell];
    live.pages.eye(at, lens)
}

impl Live {
    /// Take pages that were made, and send their heights and near soils.
    fn take(&mut self, kit: &Kit, made: Vec<(Want, thrum_land::Page)>) {
        for (want, page) in made {
            if let Some(sent) = self.pages.accept(want, page) {
                self.store.write_page(kit, &sent);
            }
        }
    }

    /// Choose the picture's patches, having made whatever it cannot go without.
    fn choose(&mut self, kit: &Kit, eye: Eye, seconds: f32, patient: bool) {
        let first = self.pages.fresh();
        if first || patient {
            // Nothing stands in for ground that was never there. A still waits for all of it.
            self.pages.draw(eye, None, &mut self.drawn);
            let mut wants = self.pages.wants.clone();
            if patient {
                for want in &mut wants {
                    want.density = SHARP;
                }
            }
            self.take(kit, make_all(&self.shown.land, &wants));
        }
        let budget = if patient { usize::MAX } else { PAINTED };
        let painting = self.pages.paint(budget);
        let origin = self.shown.land.origin().map(float);
        let cell = float(self.shown.land.cell());
        let places: Vec<_> = painting
            .iter()
            .filter_map(|page| {
                let paint = self.pages.source(page.key)?;
                let stride = page.key.stride();
                #[expect(clippy::cast_precision_loss, reason = "cells are far fewer than 2^24")]
                let corner = page
                    .key
                    .corner()
                    .map(|at| (at - thrum_land::Paint::EDGE * stride) as f32 * cell);
                #[expect(clippy::cast_precision_loss, reason = "both are small powers of two")]
                let metres = cell * stride as f32 / page.density as f32;
                let place = PaintPlace {
                    corner: [origin[0] + corner[0], origin[1] + corner[1]],
                    metres,
                    side: paint.side.cast_unsigned(),
                };
                Some((place, paint))
            })
            .collect();
        self.store.write_paint(kit, &places);
        self.painting = painting
            .iter()
            .map(|page| (page.layer, page.density))
            .collect();
        let seconds = (!(first || patient)).then_some(seconds);
        self.pages.draw(eye, seconds, &mut self.drawn);
    }

    /// The runs of `casting` whose boxes a view or a map of the Sun may show.
    fn reached(&self, shows: impl Fn(ShadowBounds) -> bool) -> [Vec<Run>; 2] {
        let start = self.casting[0].start;
        let shows = |at: u32| {
            let bounds = self.boxes.get((at - start) as usize);
            bounds.is_some_and(|bounds| shows(*bounds))
        };
        self.casting.clone().map(|run| {
            let mut runs: Vec<Run> = Vec::new();
            for at in run.filter(|&at| shows(at)) {
                match runs.last_mut() {
                    Some(last) if last.end == at => last.end += 1,
                    _ => runs.push(at..at + 1),
                }
            }
            runs
        })
    }

    /// Write the patches of the picture and of the maps of the Sun.
    fn list(&mut self, kit: &Kit, frame: &ContributionFrame, eye: Eye) {
        let count = |len: usize| u32::try_from(len).unwrap_or(0);
        let mut squares = Vec::new();
        let drawn = [&*self.drawn.squares, &*self.drawn.walls];
        self.seen = drawn.map(|drawn| {
            let first = count(squares.len());
            let seen = |(_, bounds): &&(_, ShadowBounds)| bounds.overlaps_clip(frame.view_proj);
            squares.extend(drawn.iter().filter(seen).map(|(square, _)| *square));
            first..count(squares.len())
        });
        self.boxes.clear();
        self.casting = drawn.map(|drawn| {
            let first = count(squares.len());
            squares.extend(drawn.iter().map(|(square, _)| *square));
            self.boxes.extend(drawn.iter().map(|(_, bounds)| *bounds));
            first..count(squares.len())
        });
        self.cast = self.pages.bounds().map(|bounds| Cast {
            land: std::sync::Arc::clone(&self.shown.land),
            eye,
            bounds,
            patches: self.drawn.lying.clone(),
            cones: self.drawn.selection.cones.clone(),
        });
        let land = &self.shown.land;
        #[expect(clippy::cast_precision_loss, reason = "cells are far fewer than 2^24")]
        let size = land.cells().map(|cells| cells as f32);
        let written = Frame {
            origin: land.origin().map(float),
            cell: float(land.cell()),
            ring: RING,
            eye: eye.at,
            lens: eye.lens,
            history: u32::from(self.known && !frame.history_reset),
            size,
            top: u32::from(land.top()),
            start: START,
            floor: self.pages.floor(),
            padding: [0.0; 3],
            grass: self.store.seen(),
        };
        let cones = bytemuck::cast_slice(&self.drawn.selection.cones);
        self.store
            .write_frame(kit, &self.soils, &written, cones, &squares);
    }
}

impl Live {
    /// Look for the grass of a picture on the patches it draws.
    fn grow(
        &mut self,
        kit: &Kit,
        frame: &ContributionFrame,
        eye: Eye,
        asked: &Asked,
        (blades, seconds): (u32, f32),
    ) {
        let grows = |soil: &SoilLook| soil.grass;
        let grown = self.shown.soils.iter().filter_map(grows);
        let (tallest, flowers) = grown.fold((0.0_f32, 0.0_f32), |(tallest, flowers), grass| {
            (tallest.max(grass.height), flowers.max(grass.flowers))
        });
        if tallest <= 0.0 {
            return;
        }
        let land = &self.shown.land;
        let cell = float(land.cell());
        let [x, y, z] = frame.camera;
        let field = Field {
            frame,
            eye: asked.stands.map_or([x, y, z], |[x, z]| [x, y, z]),
            squares: &self.drawn.squares,
            origin: land.origin().map(float),
            cell,
            size: land.cells().map(|cells| grass::whole(cells) * cell),
            finest: RING * START * cell / eye.lens,
            air: asked.air,
            walkers: &asked.walkers,
            pieces: &asked.pieces,
            tallest,
            blades,
            seconds,
            history: self.known && !frame.history_reset,
            blooms: flowers > 0.0,
        };
        self.store.grow(kit, &self.soils, &field);
    }
}

impl SceneContribution for Ground {
    fn pass_owners(&self, _: ContributedPass) -> PassOwners {
        PassOwners::system(OWNER)
    }

    fn memory(&self) -> Vec<MemoryHeld> {
        let mut held = MemoryTally::default();
        if let Some(live) = &self.live {
            live.store.memory(&live.soils, &mut held);
            // A shader's tree is counted with those of the scene.
            let rays = live.rays.as_ref().map_or(0, Rays::bytes);
            if rays > 0 {
                held.bytes("shape for rays", rays);
            }
        }
        vec![held.finish(OWNER, None)]
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn supports_candidate_preparation(&self) -> bool {
        // The programs of another picture are compiled while this one is still drawn.
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn prepare_candidate(
        &self,
        surface: &SceneSurface<'_>,
    ) -> Result<thrum_render::contribution::ContributionCandidate, FrameError> {
        let same = self
            .kit
            .as_ref()
            .filter(|(generation, _)| *generation == surface.generation);
        let fresh = same
            .is_none()
            .then(|| Kit::new(surface.device, surface.queue));
        let Some(kit) = fresh.as_ref().or(same.map(|(_, kit)| kit)) else {
            return Err(FrameError::InvalidState("the ground has no device"));
        };
        let programs = Programs::new(surface, &kit.bindings);
        let (generation, tracer) = (surface.generation, Tracer::of(surface));
        Ok(thrum_render::contribution::ContributionCandidate::new(
            self.passes(),
            self.effect_graph(),
            move |owner: &mut Self| owner.install(generation, fresh, programs, tracer),
        ))
    }

    fn ray_instances(&self, instances: &mut thrum_render::contribution::RayInstances<'_>) {
        if let Some(live) = &self.live
            && let Some(rays) = &live.rays
        {
            rays.offer(instances, live.soils.looks());
        }
    }

    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: true,
        }
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        let same = |(generation, _): &(u64, Kit)| *generation == surface.generation;
        let fresh =
            (!self.kit.as_ref().is_some_and(same)).then(|| Kit::new(surface.device, surface.queue));
        let Some(kit) = fresh.as_ref().or(self.kit.as_ref().map(|(_, kit)| kit)) else {
            return Ok(());
        };
        let programs = Programs::new(surface, &kit.bindings);
        self.install(surface.generation, fresh, programs, Tracer::of(surface));
        Ok(())
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        let now = Instant::now();
        let passed = self.clock.map_or(0.0, |before| {
            now.duration_since(before).as_secs_f32().min(0.1)
        });
        self.clock = Some(now);
        let Some(asked) = self.follow() else {
            return;
        };
        let patient = asked.patient;
        let (Some((generation, kit)), Some(live)) = (&self.kit, &mut self.live) else {
            return;
        };
        if *generation != frame.generation {
            return;
        }
        let maker = self.maker.get_or_insert_with(Maker::new);
        live.take(kit, maker.take());
        let eye = eye(frame, asked.stands, live);
        live.choose(kit, eye, passed, patient);
        maker.ask(&live.shown.land, &live.pages.wants);
        let blades = self.quality.knobs()[0].value;
        let settle = if patient { f32::INFINITY } else { passed };
        live.grow(kit, frame, eye, &asked, (blades, settle));
        live.list(kit, frame, eye);
        if let Some(rays) = &mut live.rays {
            rays.build(kit, &live.shown.land, patient);
        }
    }

    fn computes(&self, _: &ContributionFrame) -> bool {
        self.live.as_ref().is_some_and(|live| {
            live.soils.waits() || !live.painting.is_empty() || live.store.grass().is_some()
        })
    }

    fn encode_compute(&mut self, pass: &mut wgpu::ComputePass<'_>, _: &ContributionFrame) {
        if let (Some((_, kit)), Some(live)) = (&self.kit, &self.live) {
            if live.soils.waits() {
                live.soils.encode(kit, pass);
            }
            live.store
                .encode_paint(kit, &live.soils, &live.painting, pass);
            if let Some(grass) = live.store.grass() {
                grass.encode(kit, pass);
            }
        }
    }

    fn quality_knobs(&self) -> Vec<QualityKnob> {
        self.quality.knobs().to_vec()
    }

    fn set_quality_knob(&mut self, name: &str, value: u32) -> Result<(), QualityError> {
        self.quality.set(name, value)
    }

    fn commit_quality_knobs(&mut self) -> QualityInvalidation {
        self.quality.commit()
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        // Grass first: what it hides of the ground is then never lit.
        self.draw_grass(pass);
        self.draw_seen(pass, |programs| Some(&programs.forward));
    }

    fn draw_picked(&self, picked: &mut PickPass<'_, '_>) {
        if self
            .live
            .as_ref()
            .is_some_and(|live| live.store.grass().is_some())
        {
            picked.thing(Thing::System(GRASS.into()), |pass| self.draw_grass(pass));
        }
        picked.thing(Thing::System(OWNER.into()), |pass| {
            self.draw_seen(pass, |programs| Some(&programs.forward));
        });
    }

    fn draw_ambient_receivers(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.draw_seen(pass, |programs| programs.receiver.as_ref());
    }

    fn secondary_views_enabled(&self) -> bool {
        true
    }

    fn encode_secondary_upload(
        &mut self,
        _: &mut wgpu::CommandEncoder,
        _: &ContributionFrame,
        views: &[SecondaryViewFrame],
    ) {
        if let Some(live) = &mut self.live {
            for view in views {
                live.mirrored[view.index] = live.reached(|bounds| shows(view, bounds));
            }
        }
    }

    fn draw_secondary(&self, index: usize, pass: &mut wgpu::RenderPass<'_>) {
        self.draw_runs(
            pass,
            |programs| Some(&programs.mirrored.get(index)?.forward),
            SHADED,
            |live| live.mirrored[index].clone(),
        );
    }

    fn draw_secondary_shadow(
        &self,
        index: usize,
        cascade: &SecondaryShadowCascade,
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        self.draw_casters(cascade, pass, |programs| {
            programs.mirrored.get(index)?.caster.as_ref()
        });
    }

    fn shadow_bounds(&self) -> Option<ShadowBounds> {
        self.live.as_ref()?.pages.bounds()
    }

    fn caster_changes(&self, changes: &mut CasterChanges) {
        let now = self.live.as_ref().and_then(|live| live.cast.as_ref());
        casts::changes(self.cast.as_ref(), now, changes);
    }

    fn draw_main_shadow(&self, cascade: &SecondaryShadowCascade, pass: &mut wgpu::RenderPass<'_>) {
        self.draw_casters(cascade, pass, |programs| {
            programs.casters.get(Some(cascade))
        });
    }

    fn submitted(&mut self, _: bool) {
        self.cast = None;
        if let Some(live) = &mut self.live {
            live.pages.submitted();
            live.soils.submitted();
            live.store.submitted();
            self.cast = live.cast.take();
            live.known |= self.cast.is_some();
        }
    }
}

impl Ground {
    fn draw_grass(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let (Some(programs), Some(live)) = (&self.programs, &self.live)
            && let Some(grass) = live.store.grass()
        {
            pass.set_bind_group(SHADED, &live.store.whole, &[]);
            grass.draw(&programs.grass, pass);
        }
    }

    fn install(
        &mut self,
        generation: u64,
        kit: Option<Kit>,
        programs: Programs,
        tracer: Option<Tracer>,
    ) {
        if let Some(kit) = kit {
            self.kit = Some((generation, kit));
            self.live = None;
        }
        self.programs = Some(programs);
        self.tracer = tracer;
    }
}
