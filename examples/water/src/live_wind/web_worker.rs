use std::{cell::RefCell, error::Error, sync::mpsc};

use js_sys::{Array, Float32Array, Float64Array};
use wasm_bindgen::{JsCast as _, prelude::*};
use web_sys::{ErrorEvent, MessageEvent, Worker, WorkerOptions, WorkerType};

use super::{
    PRESETS, Prepared, PreparedForcing, PreparedTarget, Route, ShelterEnergies, Target, prepare,
};

struct BrowserWorker {
    worker: Worker,
    message: Closure<dyn FnMut(MessageEvent)>,
    error: Closure<dyn FnMut(ErrorEvent)>,
}

thread_local! {
    static WORKERS: RefCell<Vec<Option<BrowserWorker>>> = const { RefCell::new(Vec::new()) };
    static PREPARED: RefCell<[[Option<Vec<f64>>; PRESETS.len()]; 3]> = const {
        RefCell::new([const { [const { None }; PRESETS.len()] }; 3])
    };
}

// The browser's JS handles stay in that browser thread's registry. Fixed updates
// carry only the index and a receiver of Rust-owned spectra.
pub(super) struct Transport {
    slot: usize,
    route: Route,
}

impl Transport {
    pub(super) fn new(
        route: Route,
        basis: &PreparedForcing,
        ready: mpsc::Sender<Prepared>,
    ) -> Result<Self, Box<dyn Error>> {
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        let worker = Worker::new_with_options("./water-forcing-worker.js", &options)
            .map_err(|error| js_error(&error))?;
        let response = ready.clone();
        let basis = basis.clone();
        let message = Closure::new(move |event: MessageEvent| {
            let prepared = decode(route, &basis, event.data());
            drop(response.send(prepared));
        });
        let error = Closure::new(move |event: ErrorEvent| {
            drop(ready.send(Err(event.message())));
        });
        worker.set_onmessage(Some(message.as_ref().unchecked_ref()));
        worker.set_onerror(Some(error.as_ref().unchecked_ref()));
        let slot = WORKERS.with_borrow_mut(|workers| {
            let value = Some(BrowserWorker {
                worker,
                message,
                error,
            });
            if let Some(slot) = workers.iter().position(Option::is_none) {
                workers[slot] = value;
                slot
            } else {
                workers.push(value);
                workers.len() - 1
            }
        });
        Ok(Self { slot, route })
    }

    pub(super) fn send(&self, target: Target) -> bool {
        let message = Array::new();
        message.push(&JsValue::from(match self.route {
            Route::OpenSea => 0_u32,
            Route::HighLakeCraft => 1,
            Route::IslandMirrors => 2,
        }));
        match target {
            Target::Named(wind) => {
                let preset = PRESETS
                    .iter()
                    .position(|&name| name == wind)
                    .expect("known preset");
                message.push(&JsValue::from(u32::try_from(preset).expect("five presets")));
            }
            Target::Custom(values) => {
                message.push(&JsValue::from(
                    u32::try_from(PRESETS.len()).expect("five presets"),
                ));
                message.push(&Float32Array::from(values.as_slice()));
            }
        }
        WORKERS.with_borrow(|workers| {
            workers[self.slot]
                .as_ref()
                .is_some_and(|slot| slot.worker.post_message(&message).is_ok())
        })
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        WORKERS.with_borrow_mut(|workers| {
            if let Some(slot) = workers[self.slot].take() {
                slot.worker.set_onmessage(None);
                slot.worker.set_onerror(None);
                slot.worker.terminate();
                drop((slot.message, slot.error));
            }
        });
    }
}

fn decode(route: Route, basis: &PreparedForcing, data: JsValue) -> Prepared {
    let values = data
        .dyn_into::<Float64Array>()
        .map_err(|error| js_error(&error))?
        .to_vec();
    let (waves, shelter) = match route {
        Route::OpenSea => (values.as_slice(), None),
        Route::HighLakeCraft | Route::IslandMirrors => {
            let (waves, powers) = values
                .split_last_chunk::<16>()
                .ok_or("missing shelter energies")?;
            let [lake, pond] = powers.as_chunks::<8>().0 else {
                unreachable!("two shelter endpoints");
            };
            let decode_shelter = |powers: &[f64; 8]| {
                let [local, exposed] = powers.as_chunks::<4>().0 else {
                    unreachable!("local and exposed bands");
                };
                ShelterEnergies::from_variances([*local, *exposed])
                    .map_err(|error| format!("{error:?}"))
            };
            (waves, Some([decode_shelter(lake)?, decode_shelter(pond)?]))
        }
    };
    let (amplitudes, &[wind_x, wind_z, tail]) = waves
        .split_last_chunk::<3>()
        .ok_or("empty forcing response")?;
    let spectrum = basis
        .spectrum()
        .with_amplitudes(amplitudes, tail)
        .map_err(|error| error.to_string())?;
    let sea = PreparedForcing::new(spectrum)
        .and_then(|prepared| prepared.with_wind([wind_x, wind_z]))
        .map_err(|error| error.to_string())?;
    Ok(PreparedTarget { sea, shelter })
}

fn js_error(error: &JsValue) -> String {
    error.as_string().unwrap_or_else(|| format!("{error:?}"))
}

#[wasm_bindgen]
/// Prepare the route's amplitudes, tail variance, wind and shelter energies in the browser worker.
#[doc(hidden)]
pub fn prepare_water_forcing(
    route_index: usize,
    preset: usize,
    values: &[f32],
) -> Result<Vec<f64>, JsValue> {
    let route = match route_index {
        0 => Route::OpenSea,
        1 => Route::HighLakeCraft,
        2 => Route::IslandMirrors,
        _ => return Err(JsValue::from_str("unknown water route")),
    };
    if let Some(&wind) = PRESETS.get(preset) {
        PREPARED.with_borrow_mut(|memo| {
            if let Some(value) = &memo[route_index][preset] {
                return Ok(value.clone());
            }
            let value = encode(route, Target::Named(wind))?;
            memo[route_index][preset] = Some(value.clone());
            Ok(value)
        })
    } else {
        let physical = values
            .try_into()
            .map_err(|_| JsValue::from_str("a custom wind needs five values"))?;
        encode(route, Target::Custom(physical))
    }
}

fn encode(route: Route, target: Target) -> Result<Vec<f64>, JsValue> {
    let prepared = prepare(route, target).map_err(|error| JsValue::from_str(&error))?;
    let spectrum = prepared.sea.spectrum();
    let components = spectrum.long.iter().chain(
        spectrum
            .cascades
            .iter()
            .flat_map(thrum_sea_model::Cascade::components),
    );
    let [wind_x, wind_z] = prepared.sea.wind();
    Ok(components
        .map(|wave| wave.amplitude)
        .chain([wind_x, wind_z, spectrum.tail_slope_variance])
        .chain(
            prepared
                .shelter
                .into_iter()
                .flatten()
                .flat_map(|energy| energy.variances().into_iter().flatten()),
        )
        .collect())
}
