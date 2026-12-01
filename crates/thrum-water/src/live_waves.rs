use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use thrum_render::contribution::EffectTime;
use thrum_render::extract::SourceTick;
use thrum_sea::{ForcingField, ForcingPublication, PreparedForcing};
use thrum_sea_model::{Cascade, Component, LongWaves, Spectrum, Transition};
use thrum_water_model::{Map, ShelterEnergies, Surface, limit};

use crate::{WaterError, offshore_displacement, optics::MirrorRoughness, records};

type BasinEnergies = Vec<(usize, ShelterEnergies)>;

#[derive(Debug)]
struct ShelterResponse {
    revision: u64,
    tick: u64,
    start: BasinEnergies,
    target: BasinEnergies,
}

impl ShelterResponse {
    fn at(&self, weight: f64) -> impl Iterator<Item = (usize, ShelterEnergies)> + '_ {
        self.start
            .iter()
            .zip(&self.target)
            .map(move |(&(body, start), &(_, target))| (body, start.blend(target, weight)))
    }
}

/// Sea forcing and the basin energies paired with each sea revision.
/// Fixed updates own writes. Readers use the sea field's clock for both.
pub struct LiveForcing {
    sea: ForcingField,
    shelter: VecDeque<Arc<ShelterResponse>>,
    maps: VecDeque<(u64, Arc<Map>)>,
    history_ticks: u64,
    authored_attenuation: bool,
}

impl LiveForcing {
    /// Seed the field and basin energy endpoints at the world's first endpoint.
    /// # Errors
    /// Refuses invalid wave preparation, time values or duplicate basin indices.
    pub fn new(
        source: SourceTick,
        initial: PreparedForcing,
        shelter: BasinEnergies,
        step: Duration,
        history_ticks: u64,
        response_seconds: f64,
    ) -> Result<Self, WaterError> {
        if !shelter.windows(2).all(|pair| pair[0].0 < pair[1].0) {
            return Err(WaterError::InvalidSpectrum(
                "basin indices must be in map order".into(),
            ));
        }
        let sea = ForcingField::new(source, 0, initial, step, history_ticks, response_seconds)
            .map_err(|error| WaterError::InvalidSpectrum(error.to_string()))?;
        Ok(Self {
            sea,
            shelter: VecDeque::from([Arc::new(ShelterResponse {
                revision: 0,
                tick: source.tick,
                start: shelter.clone(),
                target: shelter,
            })]),
            maps: VecDeque::new(),
            history_ticks,
            authored_attenuation: false,
        })
    }

    /// Treat the recorded map's gains as amplitude multipliers on live shelter.
    /// The authored value of one leaves the live shelter response unchanged.
    #[must_use]
    pub fn with_authored_attenuation(mut self) -> Self {
        self.authored_attenuation = true;
        self
    }

    /// Commit a prepared target and its basin energies together.
    /// # Errors
    /// Refuses edits outside the field's publication order or prepared basis.
    /// # Panics
    /// Panics if the retained shelter response was lost.
    pub fn commit(
        &mut self,
        source: SourceTick,
        revision: u64,
        target: PreparedForcing,
        shelter: BasinEnergies,
        response_seconds: f64,
    ) -> Result<(), WaterError> {
        let previous = self.shelter.back().expect("current shelter revision");
        if !previous
            .target
            .iter()
            .map(|entry| entry.0)
            .eq(shelter.iter().map(|entry| entry.0))
        {
            return Err(WaterError::InvalidSpectrum(
                "live shelter changed the basin basis".into(),
            ));
        }
        let previous_sea = Arc::clone(self.sea.latest());
        let publication = self
            .sea
            .commit(source, revision, target, response_seconds)
            .map_err(|error| WaterError::InvalidSpectrum(error.to_string()))?;
        let weight = previous_sea
            .transition()
            .weight_at(publication.transition().effective_time())
            .expect("validated effective time");
        let start = previous.at(weight).collect();
        self.shelter.push_back(Arc::new(ShelterResponse {
            revision,
            tick: source.tick,
            start,
            target: shelter,
        }));
        let earliest = source.tick.saturating_sub(self.history_ticks);
        while self
            .shelter
            .get(1)
            .is_some_and(|response| response.tick <= earliest)
        {
            self.shelter.pop_front();
        }
        Ok(())
    }

    /// Rebind the restored sea and shelter response to the new timeline.
    /// # Errors
    /// Refuses a restore outside the retained world history.
    pub fn restore(&mut self, source: SourceTick) -> Result<(), WaterError> {
        self.sea
            .restore(source)
            .map_err(|error| WaterError::InvalidSpectrum(error.to_string()))?;
        let revision = self.sea.latest().revision();
        self.shelter
            .retain(|response| response.revision == revision);
        self.maps.retain(|(tick, _)| *tick <= source.tick);
        Ok(())
    }

    /// Retain the map after applying the tick's stage edits at the forcing boundary.
    /// An unchanged spatial revision shares the last recorded map.
    pub fn record_map(&mut self, source: SourceTick, map: &Map) {
        let committed = self.sea.latest().source();
        if committed.epoch != source.epoch
            || committed.timeline != source.timeline
            || self
                .maps
                .back()
                .is_some_and(|(tick, _)| *tick > source.tick)
        {
            return;
        }
        if self
            .maps
            .back()
            .is_some_and(|(_, old)| old.spatial_revision() == map.spatial_revision())
        {
            return;
        }
        if self
            .maps
            .back()
            .is_some_and(|(tick, _)| *tick == source.tick)
        {
            self.maps.pop_back();
        }
        self.maps.push_back((source.tick, Arc::new(map.clone())));
        let earliest = source.tick.saturating_sub(self.history_ticks);
        while self.maps.get(1).is_some_and(|(tick, _)| *tick <= earliest) {
            self.maps.pop_front();
        }
    }

    /// The map published at or before this tick on the current timeline.
    #[must_use]
    pub fn map_at(&self, source: SourceTick) -> Option<&Map> {
        self.map_snapshot(source).map(Arc::as_ref)
    }

    fn map_snapshot(&self, source: SourceTick) -> Option<&Arc<Map>> {
        let committed = self.sea.latest().source();
        if committed.epoch != source.epoch || committed.timeline != source.timeline {
            return None;
        }
        self.maps
            .iter()
            .rev()
            .find_map(|(tick, map)| (*tick <= source.tick).then_some(map))
    }

    /// Select the sea response paired with the basin energies at this time.
    #[must_use]
    pub fn at(&self, epoch: u128, timeline: u64, seconds: f64) -> Option<&Arc<ForcingPublication>> {
        self.sea.at(epoch, timeline, seconds)
    }

    /// Revision of the current forcing response, excluding stage-only publications.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.sea.latest().revision()
    }

    fn shelter(&self, publication: &ForcingPublication) -> Option<&Arc<ShelterResponse>> {
        self.shelter
            .iter()
            .rev()
            .find(|entry| entry.revision == publication.revision() && !entry.target.is_empty())
    }

    /// Evaluate the live still-water row and its analytic long waves at a point.
    /// All four bands contribute to the depth limit and sheltered energy.
    #[must_use]
    pub fn analytic_surface(
        &self,
        source: SourceTick,
        alpha: f32,
        seconds: f64,
        point: [f64; 2],
    ) -> Option<(f64, Surface)> {
        self.resolve(source, alpha, seconds)?
            .surface(point, seconds)
    }

    pub(crate) fn resolve(
        &self,
        source: SourceTick,
        alpha: f32,
        seconds: f64,
    ) -> Option<ResolvedForcing> {
        let publication = self.at(source.epoch, source.timeline, seconds)?;
        let map = self
            .display_data(source, alpha, seconds, publication)?
            .sample()?;
        let long = publication.transition().long_at(seconds).ok()?;
        let chop = choppiness(&long);
        Some(ResolvedForcing {
            map,
            long: LongWaves::new(long, chop).ok()?,
            energies: publication.band_variances_at(seconds).ok()?,
            revision: publication.revision(),
        })
    }
}

pub(crate) struct ResolvedForcing {
    pub(crate) map: Map,
    pub(crate) long: LongWaves,
    pub(crate) energies: [f64; 4],
    pub(crate) revision: u64,
}

impl ResolvedForcing {
    pub(crate) fn surface(&self, point: [f64; 2], seconds: f64) -> Option<(f64, Surface)> {
        let map = &self.map;
        let sample = map.sample(point)?;
        let gain = limit(sample.row, sample.depth, self.energies, map.profile()).gains[0];
        let mut wave = self.long.scaled(gain).ok()?.evaluate(point, seconds).ok()?;
        let level = sample.row.level;
        wave.height += level;
        for (velocity, current) in [0, 2].into_iter().zip(sample.row.current) {
            wave.velocity[velocity] += current;
        }
        for (slope, base) in wave
            .slope
            .iter_mut()
            .zip(map.level_slope(sample.body, point))
        {
            *slope += base;
        }
        Some((
            level,
            Surface {
                body: Some(sample.body),
                sample: wave,
                depth: sample.depth,
                current: sample.row.current,
                wet: sample.bed.is_none_or(|bed| wave.height > bed),
            },
        ))
    }
}

impl LiveForcing {
    fn display_data(
        &self,
        source: SourceTick,
        alpha: f32,
        seconds: f64,
        publication: &ForcingPublication,
    ) -> Option<DisplayMap> {
        let current = self.map_snapshot(source)?;
        let prior = (alpha < 1.0)
            .then(|| {
                self.map_snapshot(SourceTick {
                    tick: source.tick.saturating_sub(1),
                    ..source
                })
            })
            .flatten()
            .filter(|prior| !Arc::ptr_eq(prior, current))
            .cloned();
        Some(DisplayMap {
            current: Arc::clone(current),
            prior,
            alpha: f64::from(alpha),
            shelter: self.shelter(publication).cloned(),
            authored_attenuation: self.authored_attenuation,
            weight: publication.transition().weight_at(seconds).ok()?,
        })
    }
}

struct DisplayMap {
    current: Arc<Map>,
    prior: Option<Arc<Map>>,
    alpha: f64,
    shelter: Option<Arc<ShelterResponse>>,
    weight: f64,
    authored_attenuation: bool,
}

/// CPU forcing inputs associated with a submitted water view.
#[derive(Clone, Debug)]
pub struct ForcingWitness {
    /// The publication selected at presentation time.
    pub publication: Arc<ForcingPublication>,
    shelter: Option<Arc<ShelterResponse>>,
    levels: [Option<f64>; super::map_gpu::BODY_LIMIT],
}

impl ForcingWitness {
    /// The authored target gains for the basin, independent of response progress.
    #[must_use]
    pub fn target_gains(&self, body: usize) -> Option<[f64; 4]> {
        self.shelter
            .as_ref()?
            .target
            .iter()
            .find_map(|&(candidate, energy)| (candidate == body).then(|| energy.gains()))
    }

    /// Still-water level used by the submitted surface for this body.
    #[must_use]
    pub fn level(&self, body: usize) -> Option<f64> {
        self.levels.get(body).copied().flatten()
    }
}

impl DisplayMap {
    fn sample(self) -> Option<Map> {
        let map = self.current.as_ref();
        let mut sample = if let Some(prior) = self.prior {
            let stages: Vec<_> = (0..)
                .map_while(|id| match (prior.body(id), map.body(id)) {
                    (Some(a), Some(b)) => {
                        Some((b.stage.value - a.stage.value).mul_add(self.alpha, a.stage.value))
                    }
                    _ => None,
                })
                .collect();
            map.sample_stages(&stages).ok()?
        } else {
            map.clone()
        };
        if let Some(response) = self.shelter {
            for (body, energy) in response.at(self.weight) {
                let mut gains = energy.gains();
                if self.authored_attenuation {
                    for (gain, attenuation) in gains.iter_mut().zip(sample.body(body)?.gains) {
                        *gain *= attenuation;
                    }
                }
                sample.set_wave_gains(body, gains).ok()?;
            }
        }
        Some(sample)
    }
}

pub(super) struct LiveWaves {
    field: Arc<Mutex<Option<LiveForcing>>>,
    cached: Option<Revision>,
}

struct Revision {
    publication: Arc<ForcingPublication>,
    displacement: [f64; 2],
    short_deformation: f64,
    jacobian_variances: [[f64; 4]; 2],
}

pub(super) struct Sample {
    pub(super) publication: Arc<ForcingPublication>,
    pub(super) long: Vec<Component>,
    pub(super) wind: [f32; 2],
    pub(super) jacobian_variances: [f32; 4],
    pub(super) choppiness: f64,
    pub(super) tail: f32,
    pub(super) heights: [f32; 4],
    pub(super) rms: f32,
    pub(super) covariance: [[f32; 4]; 8],
    pub(super) full_covariance: [f32; 3],
    pub(super) displacement: [f32; 2],
    pub(super) mirror_roughness: MirrorRoughness,
    pub(super) map: Option<Map>,
    pub(super) witness: ForcingWitness,
}

impl LiveWaves {
    pub(super) const fn new(field: Arc<Mutex<Option<LiveForcing>>>) -> Self {
        Self {
            field,
            cached: None,
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "surface settings use bounded GPU metres and variance"
    )]
    pub(super) fn sample(&mut self, time: EffectTime, seconds: f64) -> Option<Sample> {
        let (publication, map) = {
            let field = self.field.lock().expect("water forcing");
            let field = field.as_ref()?;
            let publication = field.at(time.epoch, time.timeline, seconds)?;
            let source = SourceTick {
                epoch: time.epoch,
                timeline: time.timeline,
                tick: time.tick,
            };
            (
                Arc::clone(publication),
                field.display_data(source, time.alpha, seconds, publication),
            )
        };
        let transition = publication.transition();
        if self
            .cached
            .as_ref()
            .is_none_or(|cached| !Arc::ptr_eq(&cached.publication, &publication))
        {
            self.cached = Some(Revision::new(&publication));
        }
        let cached = self.cached.as_ref().expect("cached wave moments");
        let [long_amplitude, short_amplitude] = cached.displacement;
        let long = transition.long_at(seconds).expect("finite display time");
        let unit_contraction =
            thrum_sea_model::contraction_bound(&long, 1.0).expect("prepared long waves");
        let choppiness = bounded_choppiness(unit_contraction);
        let weight = transition.weight_at(seconds).expect("finite display time");
        let tail = transition.start().tail_slope_variance * (1.0 - weight)
            + transition.target().tail_slope_variance * weight;
        let energies = publication
            .band_variances_at(seconds)
            .expect("finite display time");
        let heights = records::significant_heights(energies);
        let covariance = records::long_variances(&long);
        let full_covariance = records::long_covariance(&long, 0.0);
        let [start, end] = cached.jacobian_variances;
        let shelter = map.as_ref().and_then(|data| data.shelter.clone());
        let map = map.and_then(DisplayMap::sample);
        let witness = ForcingWitness {
            publication: Arc::clone(&publication),
            shelter,
            levels: std::array::from_fn(|id| {
                map.as_ref()?
                    .body(id)
                    .map(|body| body.level + body.stage.value)
            }),
        };
        Some(Sample {
            witness,
            map,
            wind: publication
                .wind_at(seconds)
                .expect("finite display time")
                .map(|axis| axis as f32),
            jacobian_variances: std::array::from_fn(|i| {
                let power = start[i] * (1.0 - weight) + end[i] * weight;
                (power * choppiness.powi(2)) as f32
            }),
            publication,
            long,
            choppiness,
            tail: tail as f32,
            heights,
            rms: energies.into_iter().sum::<f64>().sqrt() as f32,
            covariance,
            full_covariance,
            displacement: offshore_displacement(long_amplitude, short_amplitude, 4.0),
            mirror_roughness: MirrorRoughness::from_deformation(
                unit_contraction * choppiness + cached.short_deformation,
                tail,
                heights[3],
            ),
        })
    }
}

fn choppiness(long: &[Component]) -> f64 {
    bounded_choppiness(thrum_sea_model::contraction_bound(long, 1.0).expect("prepared long waves"))
}

fn bounded_choppiness(contraction: f64) -> f64 {
    (0.85 / contraction).min(4.0)
}

impl Revision {
    fn new(publication: &Arc<ForcingPublication>) -> Self {
        let transition = publication.transition();
        let (displacement, short_deformation) = component_maxima(transition);
        Self {
            publication: Arc::clone(publication),
            displacement,
            short_deformation,
            jacobian_variances: [transition.start(), transition.target()].map(jacobian_variances),
        }
    }
}

fn jacobian_variances(spectrum: &Spectrum) -> [f64; 4] {
    let [outer, middle, inner] = spectrum.cascades.each_ref().map(Cascade::components);
    [&spectrum.long[..], outer, middle, inner].map(|band| {
        band.iter()
            .map(|wave| {
                let [x, z] = wave.wave_vector;
                0.5 * wave.amplitude.powi(2) * (x * x + z * z)
            })
            .sum()
    })
}

// Two distinct wave trains can coexist during a transition. Bound each mode
// individually before summing so neither endpoint's peak is taken as a ceiling.
fn component_maxima(transition: &Transition) -> ([f64; 2], f64) {
    let start = transition.start();
    let target = transition.target();
    let long = start
        .long
        .iter()
        .zip(&target.long)
        .map(|(a, b)| a.amplitude.max(b.amplitude))
        .sum();
    let short = start
        .cascades
        .iter()
        .flat_map(Cascade::components)
        .zip(target.cascades.iter().flat_map(Cascade::components));
    let (amplitude, deformation) = short.fold((0.0, 0.0), |(amplitude, deformation), (a, b)| {
        let maximum = a.amplitude.max(b.amplitude);
        let [x, z] = a.wave_vector;
        (amplitude + maximum, deformation + maximum * x.hypot(z))
    });
    ([long, amplitude], deformation)
}
