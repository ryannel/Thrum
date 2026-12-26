//! A wood: thousands of plants of a few sorts, each a maker's own model or a shape, standing on a
//! scene's ground and leaning in its wind.
//!
//! [`Wood`] draws what its [`WoodFeed`] is told. The plants near the eye are the model itself. The
//! farther ones are cards that show it as it looks from where the eye is, made on the device from the
//! model when it is first held, so a wood of detailed trees costs little more than one of simple ones
//! and nobody makes a distant shape by hand. A plant gives way from one to the other pixel by pixel,
//! and none is ever left out, so a wood on a far hill stays a wood.
//!
//! It stands beside [`FoliageBatch`](crate::FoliageBatch) and does not grow out of it, because what that
//! asks for a rule does not have. Its plants, tiers and wind masks are fixed when a `CookedConfig` is
//! prepared, and somebody drew the atlases of its far crowns. A rule plants a wood while the scene runs,
//! of any model and with nothing but its file. The two share the noise that one tier gives way to another by.

use std::cell::Cell;
use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};

use glam::{Mat4, Vec2};
use thrum_render::contribution::{
    CasterChanges, ContributionFrame, ContributionPasses, QualityError, QualityInvalidation,
    QualityKnob, QualitySettings, SceneContribution, SceneSurface, SecondaryShadowCascade,
    SecondaryViewFrame, SecondaryViewSlot, ShadowBounds,
};
use thrum_render::memory::{MemoryHeld, MemoryTally};
use thrum_render::pick::{PickPass, Thing};
use thrum_render::runtime::FrameError;
use thrum_render::timing::{ContributedPass, PassOwners};

use crate::{InstanceLook, ModelInstances};

mod kind;
mod pictures;
mod programs;
mod stand;

pub use kind::PlantShape;
use kind::{CAST, Card, Kit, Resident, SHADED};
use programs::{Programs, Row};
use stand::{Eye, Lean, Stand};
pub use stand::{Planted, WoodAir};

/// Who a wood's passes and memory are counted under, and the system of a
/// [`Thing::Piece`](thrum_render::pick::Thing::Piece) that is a plant. Its key is [`Planting::id`]
/// and its part the plant's own number.
pub const OWNER: &str = "wood";
/// The control of how near a plant has to be to show as its model.
const DETAIL: &str = "wood-detail-percent";

/// What one sort of plant looks like.
#[derive(Clone)]
pub enum PlantForm {
    /// The model of a file.
    File {
        /// The list that holds it, attached to the cooked contribution of the same scene.
        models: ModelInstances,
        /// Its place in that list.
        model: usize,
        /// What stands it on its foot, column by column.
        stands: [[f32; 4]; 4],
        /// What it wears.
        look: InstanceLook,
    },
    /// Shapes, each in one plain material.
    Shapes(Arc<[(PlantShape, InstanceLook)]>),
}

impl PlantForm {
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::File {
                    models,
                    model,
                    stands,
                    look,
                },
                Self::File {
                    models: other_models,
                    model: other_model,
                    stands: other_stands,
                    look: other_look,
                },
            ) => {
                models.is(other_models)
                    && model == other_model
                    && stands == other_stands
                    && look == other_look
            }
            (Self::Shapes(own), Self::Shapes(other)) => Arc::ptr_eq(own, other) || own == other,
            _ => false,
        }
    }
}

/// Plants of one sort, and where each stands.
#[derive(Clone)]
pub struct Planting {
    /// The caller's own number for it, which a pick gives back.
    pub id: u64,
    /// Changes when any of them stands somewhere else.
    pub key: u128,
    /// What they look like.
    pub form: PlantForm,
    /// Where they stand.
    pub places: Arc<[Planted]>,
}

#[derive(Clone, Default)]
struct Asked {
    plantings: Arc<[Planting]>,
    air: WoodAir,
}

/// What a [`Wood`] is told to draw by.
#[derive(Clone, Default)]
pub struct WoodFeed(Arc<Mutex<Asked>>);

impl WoodFeed {
    fn held(&self) -> std::sync::MutexGuard<'_, Asked> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Show these from the next picture on, in place of the last.
    pub fn show(&self, plantings: impl Into<Arc<[Planting]>>) {
        self.held().plantings = plantings.into();
    }

    /// The air of the next picture.
    pub fn blow(&self, air: WoodAir) {
        self.held().air = air;
    }
}

/// Draws the plants of a [`WoodFeed`].
pub struct Wood {
    feed: WoodFeed,
    quality: QualitySettings,
    kit: Option<(u64, Kit)>,
    programs: Option<Programs>,
    live: Vec<Live>,
    /// What the last submitted picture cast, for the maps of the Sun it left behind.
    cast: Vec<(u64, ShadowBounds)>,
    /// Counts the plantings that were taken up, to tell each from those before it.
    counted: u64,
    /// The moment of the picture that is recorded, and of the last one.
    beats: [f32; 2],
    /// Whether the last map of the Sun held anything of it.
    drew: Cell<bool>,
}

/// Runs of plants in the buffer that never changes, and in the one written for each picture.
#[derive(Clone, Debug, Default, PartialEq)]
struct Runs {
    still: Vec<Range<u32>>,
    near: Vec<Range<u32>>,
}

impl Runs {
    fn clear(&mut self) {
        self.still.clear();
        self.near.clear();
    }

    fn of<'a>(&'a self, live: &'a Live) -> [(&'a wgpu::Buffer, &'a [Range<u32>]); 2] {
        [(&live.still, &self.still), (&live.rows, &self.near)]
    }
}

/// How many of the far squares are drawn from the nearest on, to hide what stands behind them.
const HIDES: usize = 96;

/// One planting on the device.
struct Live {
    /// Its own, as no other planting has had.
    id: u64,
    /// What the caller calls it.
    named: u64,
    key: u128,
    form: PlantForm,
    resident: Arc<Resident>,
    stand: Stand,
    /// Every plant as it stands without wind.
    still: wgpu::Buffer,
    /// The plants near the eye as they lean in this picture: all of them, then the parts below.
    rows: wgpu::Buffer,
    written: Vec<Row>,
    /// For each square, where its plants begin in `rows` if it is near.
    near: Vec<Option<u32>>,
    /// Which plants the picture shows as the model, as the model whose card shows through it, and as
    /// cards.
    whole: Vec<Range<u32>>,
    thinning: Vec<Range<u32>>,
    cards: Runs,
    /// The cards of each view beside the picture.
    mirrored: [Runs; SecondaryViewSlot::MAX_COUNT],
    /// How each plant leans now and leaned in the last submitted picture.
    leans: [Vec<Vec2>; 2],
    /// The squares whose plants lean another way than before, and by how much at most.
    swayed: Vec<(ShadowBounds, f32)>,
}

/// The farthest that a map of the Sun reaches to either side, in metres, for a model of so many
/// triangles to cast into it itself. Its card casts into wider ones.
fn casts_itself(triangles: u32) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "a rough measure")]
    let many = triangles.max(1) as f32;
    (64.0 * (2_000.0 / many).sqrt()).min(96.0)
}

/// Pack the share of the pixels that a plant has, from one value of a steady noise to another.
fn cover([from, to]: [f32; 2]) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "from 0 to 65535"
    )]
    let [from, to] = [from, to].map(|at| (at.clamp(0.0, 1.0) * 65_535.0).round() as u32);
    from | to << 16
}

/// All of the pixels.
const WHOLE: [f32; 2] = [0.0, 1.0];

fn count(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

fn vertex_buffer(kit: &Kit, bytes: usize) -> wgpu::Buffer {
    kit.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("wood plants"),
        size: (bytes as u64).max(size_of::<Row>() as u64),
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// One of the steps in which a picture shows a wood.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// What has no holes hides what is behind it by itself.
    Whole,
    /// Of the rest the nearest are found first,
    Finds,
    /// and then lit.
    Lights,
}

impl Step {
    const ALL: [Self; 3] = [Self::Whole, Self::Finds, Self::Lights];
}

/// The plants of one planting that a picture draws in one way.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
    Whole,
    Thinning,
    NearCards,
    FarCards,
}

/// The most triangles of a plant that shades the light of lamps, for dozens of faces a picture.
const SHADES: u32 = 24_000;

impl Live {
    fn shades_lamps(&self) -> bool {
        self.resident.triangles <= SHADES
    }

    fn runs(&self, layer: Layer) -> &[Range<u32>] {
        match layer {
            Layer::Whole => &self.whole,
            Layer::Thinning => &self.thinning,
            Layer::NearCards => &self.cards.near,
            Layer::FarCards => &self.cards.still,
        }
    }

    /// The plant at a place of what a layer draws from, and how far it leans.
    fn at(&self, layer: Layer, place: u32) -> (Planted, f32) {
        if layer == Layer::FarCards {
            return (self.stand.plants[place as usize], 0.0);
        }
        let row = &self.written[place as usize];
        let [x, y, z, scale] = row.place;
        let plant = Planted {
            at: [x, y, z],
            turn: [row.turn[0], row.turn[1]],
            scale,
        };
        (plant, Vec2::new(row.lean[0], row.lean[1]).length())
    }

    fn draw(
        &self,
        programs: &Programs,
        step: Step,
        layer: Layer,
        runs: &[Range<u32>],
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        let (model, thins) = match layer {
            Layer::Whole => (true, false),
            Layer::Thinning => (true, true),
            Layer::NearCards | Layer::FarCards => (false, true),
        };
        if model {
            let plants = (&self.rows, runs);
            self.resident.draw(pass, plants, SHADED, |finish| {
                let holes = thins || finish.cutout();
                match step {
                    Step::Whole => (!holes).then(|| programs.whole(finish)),
                    Step::Finds => holes.then(|| programs.fill(finish, thins)),
                    Step::Lights => holes.then(|| programs.light(finish)),
                }
            });
            return;
        }
        let (rows, card) = if layer == Layer::FarCards {
            (&self.still, Card::Far)
        } else {
            (&self.rows, Card::Near)
        };
        let cards = match step {
            Step::Whole => None,
            Step::Finds => Some(programs.fill_cards()),
            Step::Lights => Some(programs.light_cards()),
        };
        self.resident.draw_cards(pass, (rows, runs), card, cards);
    }

    fn new(kit: &Kit, id: u64, planting: &Planting, resident: Arc<Resident>) -> Option<Self> {
        let stand = Stand::new(&planting.places, &resident.kind)?;
        let still: Vec<_> = stand
            .plants
            .iter()
            .map(|plant| Row {
                place: [plant.at[0], plant.at[1], plant.at[2], plant.scale],
                turn: [plant.turn[0], plant.turn[1], 0.0, 0.0],
                lean: [0.0; 4],
                more: [cover(WHOLE), 1, stand::number(plant), 0],
            })
            .collect();
        let bytes = bytemuck::cast_slice(&still);
        let buffer = vertex_buffer(kit, bytes.len());
        kit.queue.write_buffer(&buffer, 0, bytes);
        let plants = stand.plants.len();
        Some(Self {
            id,
            named: planting.id,
            key: planting.key,
            form: planting.form.clone(),
            resident,
            near: vec![None; stand.squares.len()],
            stand,
            still: buffer,
            rows: vertex_buffer(kit, 0),
            written: Vec::new(),
            whole: Vec::new(),
            thinning: Vec::new(),
            cards: Runs::default(),
            mirrored: Default::default(),
            leans: [vec![Vec2::ZERO; plants], vec![Vec2::ZERO; plants]],
            swayed: Vec::new(),
        })
    }

    /// Lean the plants near the eye in the air of a picture, and choose what each is drawn as.
    fn choose(
        &mut self,
        kit: &Kit,
        frame: &ContributionFrame,
        eye: &Eye,
        air: &WoodAir,
        [now, before]: [f32; 2],
    ) {
        let kind = self.resident.kind;
        self.written.clear();
        self.whole.clear();
        self.thinning.clear();
        self.cards.clear();
        self.swayed.clear();
        self.leans[0].fill(Vec2::ZERO);
        let (mut whole, mut thinning, mut cards) = (Vec::new(), Vec::new(), Vec::new());
        let mut far = Vec::new();
        for (index, square) in self.stand.squares.iter().enumerate() {
            let seen = square.bounds.overlaps_clip(frame.view_proj);
            if !stand::is_near(eye, square, &kind) {
                if self.near[index].take().is_some() {
                    let plants = square.plants.start as usize..square.plants.end as usize;
                    let leaned = self.leans[1][plants].iter().map(|lean| lean.length());
                    let most = leaned.fold(0.0, f32::max);
                    if most > 0.0 {
                        self.swayed.push((square.bounds, most));
                    }
                }
                if seen {
                    far.push((eye.off(square.bounds), square.plants.clone()));
                }
                continue;
            }
            self.near[index] = Some(count(self.written.len()));
            let mut most = 0.0_f32;
            for index in square.plants.clone().map(|index| index as usize) {
                let plant = &self.stand.plants[index];
                let number = stand::number(plant);
                let share = stand::lean_share(eye, plant, &kind);
                let held = if share > 0.0 {
                    let wind = (air.wind)([plant.at[0], plant.at[2]].map(f64::from));
                    #[expect(clippy::cast_precision_loss, reason = "a share")]
                    let own = (number >> 8) as f32 / 16_777_216.0;
                    let tall = kind.top * plant.scale;
                    stand::lean(wind.into(), air.seconds, tall, own)
                } else {
                    Lean::default()
                };
                let (top, last) = (held.top * share, self.leans[1][index]);
                self.leans[0][index] = top;
                most = most.max(top.distance(last));
                let force = if self.resident.is_shaken() {
                    held.force * share
                } else {
                    0.0
                };
                let mut row = Row {
                    place: [plant.at[0], plant.at[1], plant.at[2], plant.scale],
                    turn: [plant.turn[0], plant.turn[1], now, before],
                    lean: [top.x, top.y, last.x, last.y],
                    more: [
                        cover(WHOLE),
                        u32::from(!frame.history_reset),
                        number,
                        force.to_bits(),
                    ],
                };
                self.written.push(row);
                if !seen {
                    continue;
                }
                let bounds = stand::round(plant, &kind, top.length());
                if !bounds.overlaps_clip(frame.view_proj) {
                    continue;
                }
                let share = stand::model_share(eye, plant, &kind);
                if share >= 1.0 {
                    whole.push(row);
                    continue;
                }
                if share > 0.0 {
                    row.more[0] = cover([0.0, share]);
                    thinning.push(row);
                    row.more[0] = cover([share, 1.0]);
                }
                cards.push(row);
            }
            if most > 0.0 {
                self.swayed.push((square.bounds, most));
            }
        }
        // What hides the most is drawn first.
        let off = |row: &Row| {
            eye.at
                .distance_squared(glam::Vec4::from(row.place).truncate())
        };
        for rows in [&mut whole, &mut thinning, &mut cards] {
            rows.sort_unstable_by(|a, b| off(a).total_cmp(&off(b)));
        }
        far.sort_unstable_by(|(a, _), (b, _)| a.total_cmp(b));
        // The rest stand behind these, and are few runs in the order of the buffer.
        if let Some((_, behind)) = far.split_at_mut_checked(HIDES) {
            behind.sort_unstable_by_key(|(_, plants)| plants.start);
        }
        for (_, plants) in far {
            stand::add(&mut self.cards.still, plants);
        }
        let mut then = |rows: &[Row], runs: &mut Vec<Range<u32>>| {
            let first = count(self.written.len());
            self.written.extend_from_slice(rows);
            stand::add(runs, first..count(self.written.len()));
        };
        then(&whole, &mut self.whole);
        then(&thinning, &mut self.thinning);
        then(&cards, &mut self.cards.near);
        let bytes: &[u8] = bytemuck::cast_slice(&self.written);
        if bytes.len() as u64 > self.rows.size() {
            self.rows = vertex_buffer(kit, bytes.len().next_power_of_two());
        }
        if !bytes.is_empty() {
            kit.queue.write_buffer(&self.rows, 0, bytes);
        }
    }

    /// The plants of the squares that something may show, as they stand and lean now.
    fn reached(&self, shows: impl Fn(ShadowBounds) -> bool, runs: &mut Runs) {
        runs.clear();
        for (square, near) in self.stand.squares.iter().zip(&self.near) {
            if !shows(square.bounds) {
                continue;
            }
            match near {
                None => stand::add(&mut runs.still, square.plants.clone()),
                Some(first) => {
                    stand::add(&mut runs.near, *first..first + count(square.plants.len()));
                }
            }
        }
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

/// A moment on the round of what swings by itself.
fn beat(seconds: f64) -> f32 {
    #[expect(clippy::cast_possible_truncation, reason = "a part of a beat")]
    let beat = (seconds / stand::BEAT).rem_euclid(1.0) as f32;
    beat
}

impl Wood {
    /// A wood that draws what the feed shows.
    ///
    /// # Panics
    /// Never: its one control is within its range.
    #[must_use]
    pub fn new(feed: WoodFeed) -> Self {
        let detail = QualityKnob {
            name: DETAIL.into(),
            effect: "How near a tree shows as its own model, in hundredths of what a full picture has",
            value: 100,
            range: 25..=400,
            invalidation: QualityInvalidation::None,
            governor_steps: Some([100, 70, 45]),
        };
        Self {
            feed,
            quality: QualitySettings::new(vec![detail]).expect("a value in its range"),
            kit: None,
            programs: None,
            live: Vec::new(),
            cast: Vec::new(),
            counted: 0,
            beats: [0.0; 2],
            drew: Cell::new(false),
        }
    }

    fn install(&mut self, generation: u64, kit: Option<Kit>, programs: Programs) {
        if let Some(kit) = kit {
            self.kit = Some((generation, kit));
            self.live.clear();
        }
        for live in &self.live {
            programs.prepare(&live.resident.finishes());
        }
        self.programs = Some(programs);
    }

    fn fresh(&self, surface: &SceneSurface<'_>) -> Option<Kit> {
        let same = |(generation, _): &(u64, Kit)| *generation == surface.generation;
        (!self.kit.as_ref().is_some_and(same)).then(|| Kit::new(surface.device, surface.queue))
    }

    /// Take up what is asked for. A planting whose file is not here yet waits for it.
    fn follow(&mut self, plantings: &[Planting]) {
        let Some((_, kit)) = &self.kit else { return };
        let mut last = std::mem::take(&mut self.live);
        for planting in plantings {
            let of_file = match &planting.form {
                PlantForm::File { models, model, .. } => match models.still(*model) {
                    Some(still) => Some(still),
                    None => continue,
                },
                PlantForm::Shapes(_) => None,
            };
            let mesh = of_file.as_ref().map(|(mesh, _)| mesh);
            let same = |live: &Live| live.form.same(&planting.form) && live.resident.is_of(mesh);
            let kept = last
                .iter()
                .position(|live| live.key == planting.key && same(live));
            if let Some(kept) = kept {
                let mut kept = last.swap_remove(kept);
                kept.named = planting.id;
                self.live.push(kept);
                continue;
            }
            // Another planting may have the same plants already.
            let held = self.live.iter().chain(&last).find(|live| same(live));
            let resident = held.map(|live| Arc::clone(&live.resident));
            let resident = resident.unwrap_or_else(|| {
                let resident = match (&planting.form, &of_file) {
                    (PlantForm::File { stands, look, .. }, Some((mesh, model))) => {
                        let stands = Mat4::from_cols_array_2d(stands);
                        Resident::file(kit, mesh, model, &stands, *look)
                    }
                    (PlantForm::Shapes(shapes), _) => Resident::shapes(kit, shapes),
                    (PlantForm::File { .. }, None) => unreachable!("a file that is not here waits"),
                };
                if let Some(programs) = &self.programs {
                    programs.prepare(&resident.finishes());
                }
                Arc::new(resident)
            });
            self.counted += 1;
            self.live
                .extend(Live::new(kit, self.counted, planting, resident));
        }
    }

    /// What a step draws, in order: the models of every planting, then their cards from the nearest on.
    fn layers(&self, step: Step) -> impl Iterator<Item = (&Live, Layer)> {
        const TURNS: [&[Layer]; 3] = [
            &[Layer::Whole, Layer::Thinning],
            &[Layer::NearCards],
            &[Layer::FarCards],
        ];
        let turns: &[&[Layer]] = match step {
            Step::Whole => &[&[Layer::Whole]],
            Step::Finds | Step::Lights => &TURNS,
        };
        turns.iter().flat_map(|turn| {
            let live = self.live.iter();
            live.flat_map(|live| turn.iter().map(move |layer| (live, *layer)))
        })
    }

    fn casting(&self) -> Vec<(u64, ShadowBounds)> {
        let bounds = |live: &Live| (live.id, live.stand.bounds);
        self.live.iter().map(bounds).collect()
    }

    /// Draw what casts into one map of the Sun, which a view beside the picture may own.
    fn draw_casters(
        &self,
        view: Option<usize>,
        map: &SecondaryShadowCascade,
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        let programs = self.programs.as_ref();
        let Some(casters) = programs.and_then(|programs| programs.casters(view, map)) else {
            return;
        };
        let mut runs = Runs::default();
        for live in &self.live {
            live.reached(|bounds| map.overlaps(bounds), &mut runs);
            let itself = map.lateral_width_m() <= casts_itself(live.resident.triangles);
            for plants in runs.of(live) {
                self.drew.set(self.drew.get() || !plants.1.is_empty());
                if itself {
                    live.resident.draw(pass, plants, CAST, |finish| {
                        Some(casters.model(finish.cutout()))
                    });
                } else {
                    live.resident
                        .draw_cards(pass, plants, Card::Cast, Some(casters.card()));
                }
            }
        }
    }
}

impl SceneContribution for Wood {
    fn pass_owners(&self, _: ContributedPass) -> PassOwners {
        PassOwners::system(OWNER)
    }

    fn memory(&self) -> Vec<MemoryHeld> {
        let mut held = MemoryTally::default();
        for live in &self.live {
            live.resident.memory(&mut held);
            held.buffer("places", &live.still);
            held.buffer("places", &live.rows);
        }
        vec![held.finish(OWNER, None)]
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn supports_candidate_preparation(&self) -> bool {
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn prepare_candidate(
        &self,
        surface: &SceneSurface<'_>,
    ) -> Result<thrum_render::contribution::ContributionCandidate, FrameError> {
        let (fresh, programs) = (self.fresh(surface), Programs::new(surface));
        for live in &self.live {
            programs.prepare(&live.resident.finishes());
        }
        let generation = surface.generation;
        Ok(thrum_render::contribution::ContributionCandidate::new(
            self.passes(),
            self.effect_graph(),
            move |owner: &mut Self| owner.install(generation, fresh, programs),
        ))
    }

    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        let fresh = self.fresh(surface);
        self.install(surface.generation, fresh, Programs::new(surface));
        Ok(())
    }

    fn encode_upload(&mut self, encoder: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        let current = |(generation, _): &(u64, Kit)| *generation == frame.generation;
        if !self.kit.as_ref().is_some_and(current) {
            return;
        }
        let Asked { plantings, air } = self.feed.held().clone();
        self.follow(&plantings);
        let Some((_, kit)) = &self.kit else { return };
        #[expect(clippy::cast_precision_loss, reason = "a few hundred")]
        let detail = self.quality.knobs()[0].value as f32 / 100.0;
        let eye = Eye::new(frame.camera, frame.unjittered_view_proj, detail);
        self.beats[0] = beat(air.seconds);
        for live in &mut self.live {
            live.resident.draw_views(kit, encoder);
            live.choose(kit, frame, &eye, &air, self.beats);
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
        let Some(programs) = &self.programs else {
            return;
        };
        for step in Step::ALL {
            for (live, layer) in self.layers(step) {
                live.draw(programs, step, layer, live.runs(layer), pass);
            }
        }
    }

    fn draw_picked(&self, picked: &mut PickPass<'_, '_>) {
        let Some(programs) = &self.programs else {
            return;
        };
        for step in Step::ALL {
            for (live, layer) in self.layers(step) {
                // What only finds the nearest shows nothing by itself.
                if step == Step::Finds {
                    live.draw(programs, step, layer, live.runs(layer), picked.pass());
                    continue;
                }
                for place in live.runs(layer).iter().cloned().flatten() {
                    let (plant, leans) = live.at(layer, place);
                    let bounds = stand::round(&plant, &live.resident.kind, leans);
                    if !picked.view().reaches(bounds) {
                        continue;
                    }
                    let thing = Thing::Piece {
                        system: OWNER,
                        key: live.named,
                        part: stand::number(&plant),
                    };
                    let one = place..place + 1;
                    picked.thing(thing, |pass| {
                        live.draw(programs, step, layer, std::slice::from_ref(&one), pass);
                    });
                }
            }
        }
    }

    fn thing_bounds(&self, thing: &Thing) -> Option<ShadowBounds> {
        let Thing::Piece { system, key, part } = thing else {
            return None;
        };
        let live = self.live.iter().find(|live| live.named == *key);
        let live = live.filter(|_| *system == OWNER)?;
        let mut plants = live.stand.plants.iter().zip(&live.leans[0]);
        let (plant, lean) = plants.find(|(plant, _)| stand::number(plant) == *part)?;
        Some(stand::round(plant, &live.resident.kind, lean.length()))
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
        for live in &mut self.live {
            for view in views {
                let mut runs = std::mem::take(&mut live.mirrored[view.index]);
                live.reached(|bounds| shows(view, bounds), &mut runs);
                live.mirrored[view.index] = runs;
            }
        }
    }

    fn draw_secondary(&self, index: usize, pass: &mut wgpu::RenderPass<'_>) {
        let Some(programs) = &self.programs else {
            return;
        };
        for live in &self.live {
            let runs = live.mirrored[index].of(live);
            for (plants, card) in runs.into_iter().zip([Card::Far, Card::Near]) {
                live.resident
                    .draw_cards(pass, plants, card, programs.mirrored(index));
            }
        }
    }

    fn draw_secondary_shadow(
        &self,
        index: usize,
        cascade: &SecondaryShadowCascade,
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        self.draw_casters(Some(index), cascade, pass);
    }

    fn shadow_bounds(&self) -> Option<ShadowBounds> {
        let bounds = self.live.iter().map(|live| live.stand.bounds);
        bounds.reduce(ShadowBounds::union)
    }

    fn caster_changes(&self, changes: &mut CasterChanges) {
        let now = self.casting();
        for (one, other) in [(&now, &self.cast), (&self.cast, &now)] {
            for (id, bounds) in one {
                if !other.iter().any(|(known, _)| known == id) {
                    changes.replaced(*bounds);
                }
            }
        }
        for (bounds, metres) in self.live.iter().flat_map(|live| &live.swayed) {
            changes.swayed(*bounds, *metres);
        }
    }

    fn draw_main_shadow(&self, cascade: &SecondaryShadowCascade, pass: &mut wgpu::RenderPass<'_>) {
        self.drew.set(false);
        self.draw_casters(None, cascade, pass);
    }

    fn casters_beyond_rays(&self, boxes: &mut Vec<ShadowBounds>) {
        let shades = self.live.iter().filter(|live| live.shades_lamps());
        boxes.extend(shades.map(|live| live.stand.bounds));
    }

    fn draw_lamp_shadow(&self, face: &SecondaryShadowCascade, pass: &mut wgpu::RenderPass<'_>) {
        let programs = self.programs.as_ref();
        let Some(casters) = programs.and_then(|programs| programs.casters(None, face)) else {
            return;
        };
        let mut runs = Runs::default();
        for live in &self.live {
            if live.shades_lamps() {
                live.reached(|bounds| face.overlaps(bounds), &mut runs);
                for plants in runs.of(live) {
                    live.resident.draw(pass, plants, CAST, |finish| {
                        Some(casters.model(finish.cutout()))
                    });
                }
            }
        }
    }

    fn main_shadow_drew(&self) -> bool {
        self.drew.get()
    }

    fn submitted(&mut self, history_advanced: bool) {
        self.cast = self.casting();
        for live in &mut self.live {
            live.resident.submitted();
            // A capture is no picture that the next one moves on from.
            if history_advanced {
                live.leans.swap(0, 1);
            }
        }
        if history_advanced {
            self.beats[1] = self.beats[0];
        }
    }
}
