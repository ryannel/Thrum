//! The import-free WebAssembly entry points. Samples are interleaved in module memory.
#![expect(
    unsafe_code,
    reason = "the documented WebAssembly exports have fixed symbol names"
)]

use std::cell::RefCell;

use crate::diagnostics::{ReferenceRun, TurningRun};

struct Module {
    reference: Option<ReferenceRun>,
    turning: Option<TurningRun>,
    echoing: Option<TurningRun>,
    output: [f32; 8192],
    products: [u8; 16_384],
    lengths: [usize; 4],
}

thread_local! {
    static MODULE: RefCell<Module> = const { RefCell::new(Module {
        reference: None, turning: None, echoing: None, output: [0.0; 8192],
        products: [0; 16_384], lengths: [0; 4],
    }) };
}

impl Module {
    fn inputs(&self) -> [&[u8]; 4] {
        let mut bytes = self.products.as_slice();
        self.lengths.map(|len| {
            let (product, remaining) = bytes.split_at(len);
            bytes = remaining;
            product
        })
    }
}

// SAFETY: Each export has an audio-specific name unique to this module.
#[unsafe(no_mangle)]
extern "C" fn audio_product_buffer() -> *mut u8 {
    MODULE.with_borrow_mut(|m| m.products.as_mut_ptr())
}

// SAFETY: Each export has an audio-specific name unique to this module.
#[unsafe(no_mangle)]
extern "C" fn audio_product_lengths(a: usize, b: usize, c: usize, d: usize) -> bool {
    MODULE.with_borrow_mut(|m| {
        let lengths = [a, b, c, d];
        if lengths.into_iter().fold(0_usize, usize::saturating_add) > m.products.len() {
            return false;
        }
        m.lengths = lengths;
        true
    })
}

// SAFETY: Each export has an audio-specific name unique to this module.
#[unsafe(no_mangle)]
extern "C" fn audio_reference_prepare() {
    MODULE.with_borrow_mut(|m| {
        m.reference = Some(ReferenceRun::new(m.inputs()).expect("valid reference products"));
    });
}

// SAFETY: Each export has an audio-specific name unique to this module.
#[unsafe(no_mangle)]
extern "C" fn audio_reference_pull(requested: usize) -> usize {
    MODULE.with_borrow_mut(|m| {
        let samples = requested.saturating_mul(2).min(m.output.len());
        m.reference
            .as_mut()
            .map_or(0, |reference| reference.pull(&mut m.output[..samples]))
    })
}

// SAFETY: Each export has an audio-specific name unique to this module.
#[unsafe(no_mangle)]
extern "C" fn audio_turning_prepare() {
    MODULE.with_borrow_mut(|m| m.turning = Some(TurningRun::new().expect("a valid run")));
}

// SAFETY: Each export has an audio-specific name unique to this module.
#[unsafe(no_mangle)]
extern "C" fn audio_turning_pull(requested: usize) -> usize {
    MODULE.with_borrow_mut(|m| {
        let samples = requested.saturating_mul(2).min(m.output.len());
        m.turning
            .as_mut()
            .map_or(0, |turning| turning.pull(&mut m.output[..samples]))
    })
}

// SAFETY: Each export has an audio-specific name unique to this module.
#[unsafe(no_mangle)]
extern "C" fn audio_echoing_prepare() {
    MODULE.with_borrow_mut(|m| m.echoing = Some(TurningRun::echoing().expect("a valid run")));
}

// SAFETY: Each export has an audio-specific name unique to this module.
#[unsafe(no_mangle)]
extern "C" fn audio_echoing_pull(requested: usize) -> usize {
    MODULE.with_borrow_mut(|m| {
        let samples = requested.saturating_mul(2).min(m.output.len());
        m.echoing
            .as_mut()
            .map_or(0, |echoing| echoing.pull(&mut m.output[..samples]))
    })
}

// SAFETY: Each export has an audio-specific name unique to this module.
#[unsafe(no_mangle)]
extern "C" fn audio_output_samples() -> *const f32 {
    MODULE.with_borrow(|m| m.output.as_ptr())
}
