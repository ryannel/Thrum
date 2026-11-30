use std::{cell::RefCell, error::Error, sync::mpsc};

use js_sys::{Array, Float32Array, Float64Array};
use wasm_bindgen::{JsCast as _, prelude::*};
use web_sys::{ErrorEvent, MessageEvent, Worker, WorkerOptions, WorkerType};

use super::{PRESETS, Prepared, PreparedForcing, Target, prepare};

struct BrowserWorker {
    worker: Worker,
    message: Closure<dyn FnMut(MessageEvent)>,
    error: Closure<dyn FnMut(ErrorEvent)>,
}

thread_local! {
    static WORKERS: RefCell<Vec<Option<BrowserWorker>>> = const { RefCell::new(Vec::new()) };
    static PREPARED: RefCell<[Option<Vec<f64>>; PRESETS.len()]> = const {
        RefCell::new([const { None }; PRESETS.len()])
    };
}

// The browser's JS handles stay in that browser thread's registry. Fixed updates
// carry only the index and a receiver of Rust-owned spectra.
pub(super) struct Transport(usize);

impl Transport {
    pub(super) fn new(
        basis: &PreparedForcing,
        ready: mpsc::Sender<Prepared>,
    ) -> Result<Self, Box<dyn Error>> {
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        let worker =
            Worker::new_with_options("./water-forcing-worker.js", &options).map_err(js_error)?;
        let response = ready.clone();
        let basis = basis.clone();
        let message = Closure::new(move |event: MessageEvent| {
            let prepared = decode(&basis, event.data());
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
        Ok(Self(slot))
    }

    pub(super) fn send(&self, target: Target) -> bool {
        let message = Array::new();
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
            workers[self.0]
                .as_ref()
                .is_some_and(|slot| slot.worker.post_message(&message).is_ok())
        })
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        WORKERS.with_borrow_mut(|workers| {
            if let Some(slot) = workers[self.0].take() {
                slot.worker.set_onmessage(None);
                slot.worker.set_onerror(None);
                slot.worker.terminate();
                drop((slot.message, slot.error));
            }
        });
    }
}

fn decode(basis: &PreparedForcing, data: JsValue) -> Prepared {
    let values = data.dyn_into::<Float64Array>().map_err(js_error)?.to_vec();
    let (amplitudes, &[wind_x, wind_z, tail]) = values
        .split_last_chunk::<3>()
        .ok_or("empty forcing response")?;
    let spectrum = basis
        .spectrum()
        .with_amplitudes(amplitudes, tail)
        .map_err(|error| error.to_string())?;
    PreparedForcing::new(spectrum)
        .and_then(|prepared| prepared.with_wind([wind_x, wind_z]))
        .map_err(|error| error.to_string())
}

fn js_error(error: JsValue) -> String {
    error.as_string().unwrap_or_else(|| format!("{error:?}"))
}

#[wasm_bindgen]
/// Prepare only the route's amplitudes, tail variance and wind in the browser worker.
#[doc(hidden)]
pub fn prepare_water_forcing(preset: usize, values: &[f32]) -> Result<Vec<f64>, JsValue> {
    if let Some(&wind) = PRESETS.get(preset) {
        PREPARED.with_borrow_mut(|memo| {
            if let Some(value) = &memo[preset] {
                return Ok(value.clone());
            }
            let value = encode(Target::Named(wind))?;
            memo[preset] = Some(value.clone());
            Ok(value)
        })
    } else {
        let physical = values
            .try_into()
            .map_err(|_| JsValue::from_str("a custom wind needs five values"))?;
        encode(Target::Custom(physical))
    }
}

fn encode(target: Target) -> Result<Vec<f64>, JsValue> {
    let prepared = prepare(target).map_err(|error| JsValue::from_str(&error))?;
    let spectrum = prepared.spectrum();
    let components = spectrum.long.iter().chain(
        spectrum
            .cascades
            .iter()
            .flat_map(thrum_sea_model::Cascade::components),
    );
    let [wind_x, wind_z] = prepared.wind();
    Ok(components
        .map(|wave| wave.amplitude)
        .chain([wind_x, wind_z, spectrum.tail_slope_variance])
        .collect())
}
