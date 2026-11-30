use std::sync::{Arc, Mutex};

use thrum_render::contribution::EffectTime;
use thrum_sea::{ForcingField, ForcingPublication};
use thrum_sea_model::{Cascade, Component, Spectrum, Transition};

use crate::{offshore_displacement, optics::MirrorRoughness, records};

pub(super) struct LiveWaves {
    field: Arc<Mutex<Option<ForcingField>>>,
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
}

impl LiveWaves {
    pub(super) const fn new(field: Arc<Mutex<Option<ForcingField>>>) -> Self {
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
        let publication = {
            let field = self.field.lock().expect("water forcing");
            Arc::clone(field.as_ref()?.at(time.epoch, time.timeline, seconds)?)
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
        let choppiness = (0.85 / unit_contraction).min(4.0);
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
        Some(Sample {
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
