//! The test kit: GPU admission, the test device, the small render target, readback, waiting, scratch folders, PPM
//! images, allocation counts and the check that holds WGSL records to Rust structs. This package is a
//! dev-dependency only.
use std::io::Write as _;

pub mod allocations;
#[cfg(not(target_arch = "wasm32"))]
pub mod clock;
pub mod composed;
#[cfg(feature = "creation-trace")]
pub mod creation_trace;
#[cfg(feature = "no-gpu")]
mod no_gpu;
#[cfg(all(feature = "render", not(target_arch = "wasm32")))]
pub mod paired;
pub mod ppm;
#[cfg(not(target_arch = "wasm32"))]
pub mod progress;
pub mod readback;
pub mod record;
mod scratch;
pub mod target;
pub mod wait;

pub use allocations::CountingAllocator;
#[cfg(feature = "no-gpu")]
pub use no_gpu::device_without_gpu;
pub use scratch::Scratch;
#[cfg(feature = "render")]
pub use thrum_render::capabilities::DeviceProfile as Profile;
#[cfg(feature = "render")]
use thrum_render::capabilities::{
    DeviceCapabilities, DeviceRecipe, DeviceRestriction, HardwareLaunchError, HardwareRequest,
};

// The record check reflects WGSL through naga, which wgpu exposes only on native targets.
#[cfg(all(feature = "render", not(target_arch = "wasm32")))]
pub mod records;

/// Gate result retaining the instance and admitted adapter.
pub struct Gpu {
    /// Instance owning the selected backend.
    pub instance: wgpu::Instance,
    /// Admitted adapter.
    pub adapter: wgpu::Adapter,
}

/// Admit the browser WebGPU backend at portable limits without a canvas.
///
/// # Errors
/// Reports unavailable WebGPU or a failed portable device request.
#[cfg(all(target_arch = "wasm32", feature = "render"))]
pub async fn browser_gpu() -> Result<(Gpu, wgpu::Device, wgpu::Queue), Box<dyn std::error::Error>> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::BROWSER_WEBGPU,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let thrum_render::capabilities::OpenedDevice {
        adapter,
        device,
        queue,
        ..
    } = DeviceRecipe {
        profile: Profile::Portable,
        restriction: Some(&DeviceRestriction {
            features: Some(wgpu::Features::empty()),
            ..Default::default()
        }),
        ..Default::default()
    }
    .open(&instance, None)
    .await?;
    Ok((Gpu { instance, adapter }, device, queue))
}

/// Record a GPU admission attempt when `THRUM_GPU_ATTEMPT_LOG` is set, and fail visibly
/// when `THRUM_FORBID_GPU=1`, as `./dev quick` and `./dev check` run the CPU tests.
fn check_gpu_admission_allowed(test: &str, site: &str) {
    if let Some(path) = std::env::var_os("THRUM_GPU_ATTEMPT_LOG")
        && !path.is_empty()
        && let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        drop(writeln!(file, "gpu-attempt\t{site}\t{test}"));
    }
    if std::env::var_os("THRUM_FORBID_GPU").as_deref() == Some(std::ffi::OsStr::new("1")) {
        let named = |name| std::env::var(name).ok();
        let listing = listing(
            named("NEXTEST_BINARY_ID"),
            named("NEXTEST_TEST_NAME"),
            named("THRUM_TEST_CONFIGURATION").as_deref(),
        );
        panic!(
            "thrum-cpu-only-gpu-attempt: {test}: attempted GPU device acquisition via {site} in a \
             CPU-only lane (THRUM_FORBID_GPU=1)\n{listing}"
        );
    }
}

/// How to list the running test as one that needs a GPU, from what cargo-nextest and `./dev` say
/// about it.
fn listing(binary: Option<String>, case: Option<String>, build: Option<&str>) -> String {
    let (Some(binary), Some(case)) = (binary, case) else {
        return "A test that needs a GPU has a line in .config/device-tests.tsv; ./dev quick prints the \
                command that adds it"
            .to_owned();
    };
    // One build may have the features of several packages' lines, `feature:<package>:<features>` each.
    let package = binary.split("::").next();
    let builds = build.unwrap_or("workspace");
    let line = builds
        .split(' ')
        .find(|build| build.split(':').nth(1) == package);
    // A command, because cargo-nextest drops the tabs of a line it shows.
    let add = format!(
        "If this test needs a GPU, list it in .config/device-tests.tsv:\n\
         python3 scripts/device_tests.py add {binary} {case}"
    );
    match line {
        // `./dev quick` has one build for both.
        Some(line) if builds.starts_with("workspace ") => {
            format!("{add} workspace\nor, if it is behind a feature of that line, end with {line}")
        }
        line => format!("{add} {}", line.unwrap_or("workspace")),
    }
}

/// Report that a test's GPU prerequisite could not be met.
///
/// # Panics
/// Fails visibly when `THRUM_FORBID_GPU=1`, or with the skip reason when `THRUM_REQUIRE_GPU=1`.
pub fn skip(test: &str, reason: &str) {
    check_gpu_admission_allowed(test, "skip");
    let message = format!("thrum-gpu-skip: {test}: {reason}");
    assert!(
        std::env::var_os("THRUM_REQUIRE_GPU").as_deref() != Some(std::ffi::OsStr::new("1")),
        "{message}"
    );
    writeln!(std::io::stderr().lock(), "{message}").expect("write visible GPU skip reason");
}

/// Keep a macOS-only GPU test in the harness when its host APIs are unavailable.
///
/// The macOS body still admits its GPU through the shared gate.
#[macro_export]
macro_rules! macos_gpu_test {
    ($(#[$attribute:meta])* fn $name:ident() $body:block) => {
        #[test]
        $(#[$attribute])*
        fn $name() {
            #[cfg(target_os = "macos")]
            $body
            #[cfg(not(target_os = "macos"))]
            $crate::skip(stringify!($name), "requires macOS Metal and its host APIs");
        }
    };
}

/// Admit a GPU, optionally requiring a particular backend. None means a reported skip.
///
/// # Panics
/// Fails visibly when `THRUM_FORBID_GPU=1`, or with the skip reason when `THRUM_REQUIRE_GPU=1`
/// and no adapter is available.
pub fn gpu(test: &str, backend: Option<wgpu::Backend>) -> Option<Gpu> {
    check_gpu_admission_allowed(test, "gpu");
    let backends = backend.map_or(wgpu::Backends::all(), wgpu::Backends::from);
    if !wgpu::Instance::enabled_backend_features().intersects(backends) {
        skip(
            test,
            &format!("adapter unavailable: {backends:?} backend is absent from this build"),
        );
        return None;
    }
    admit(test, backends)
}

fn admit(test: &str, backends: wgpu::Backends) -> Option<Gpu> {
    check_gpu_admission_allowed(test, "admit");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    gpu_on(test, &instance)
}

/// Admit an adapter on a test-owned instance whose backend selection is already fixed.
///
/// # Panics
/// Fails visibly when `THRUM_FORBID_GPU=1`, or with the skip reason when `THRUM_REQUIRE_GPU=1`
/// and no adapter is available.
pub fn gpu_on(test: &str, instance: &wgpu::Instance) -> Option<Gpu> {
    check_gpu_admission_allowed(test, "gpu_on");
    match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) {
        Ok(adapter) => Some(Gpu {
            instance: instance.clone(),
            adapter,
        }),
        Err(error) => {
            skip(test, &format!("adapter unavailable: {error}"));
            None
        }
    }
}

/// A restriction can only remove capabilities from the selected profile.
#[cfg(feature = "render")]
#[derive(Default)]
pub struct Restriction {
    /// Cap storage buffers per shader stage.
    pub storage_buffers: Option<u32>,
    /// Remove all features outside this mask.
    pub features: Option<wgpu::Features>,
}

#[cfg(feature = "render")]
impl Restriction {
    fn apply(
        &self,
        mut limits: wgpu::Limits,
        features: wgpu::Features,
    ) -> (wgpu::Limits, wgpu::Features) {
        if let Some(cap) = self.storage_buffers {
            limits.max_storage_buffers_per_shader_stage =
                limits.max_storage_buffers_per_shader_stage.min(cap);
        }
        (
            limits,
            self.features.map_or(features, |mask| features & mask),
        )
    }
}

#[cfg(feature = "render")]
impl Restriction {
    /// Translate the gate's storage cap and feature mask to the engine recipe's restriction.
    #[must_use]
    pub fn for_profile(&self, profile: Profile, adapter: &wgpu::Adapter) -> DeviceRestriction {
        let (limits, features) = self.apply(profile.limits(adapter), wgpu::Features::all());
        DeviceRestriction {
            limits: self.storage_buffers.map(|_| limits),
            remove_features: wgpu::Features::all() - features,
            ..Default::default()
        }
    }
}

impl Gpu {
    /// Fresh adapter for device-replacement tests, retaining the same instance.
    /// Backend device identities are only comparable within that instance.
    /// # Panics
    /// Fails if the already admitted instance cannot provide another adapter.
    #[must_use]
    pub fn fresh_adapter(&self) -> Self {
        check_gpu_admission_allowed("fresh_adapter", "fresh_adapter");
        let adapter = pollster::block_on(
            self.instance
                .request_adapter(&wgpu::RequestAdapterOptions::default()),
        )
        .expect("replacement adapter on admitted GPU instance");
        Self {
            instance: self.instance.clone(),
            adapter,
        }
    }
}

/// The gate's admission and the recipe's device, from [`open`].
#[cfg(feature = "render")]
pub struct Opened {
    /// The admitted instance and adapter.
    pub gpu: Gpu,
    /// The device the recipe opened.
    pub device: wgpu::Device,
    /// Its queue.
    pub queue: wgpu::Queue,
    /// The capabilities the recipe recorded for the device.
    pub capabilities: DeviceCapabilities,
}

/// Ask the gate for a GPU, on `backend` where given, and open the recipe's device for `profile` with
/// `restriction`, as generation 1. None means the gate reported a skip.
///
/// # Panics
/// Fails when `THRUM_REQUIRE_GPU=1` and no adapter is available, or when the admitted adapter cannot open the
/// device.
#[cfg(feature = "render")]
#[must_use]
pub fn open(
    test: &str,
    backend: Option<wgpu::Backend>,
    profile: Profile,
    restriction: &Restriction,
) -> Option<Opened> {
    let gpu = gpu(test, backend)?;
    let (device, queue, capabilities) = gpu
        .device_with_hardware(profile, restriction, 1, &[])
        .expect("admitted GPU test device");
    Some(Opened {
        gpu,
        device,
        queue,
        capabilities,
    })
}

#[cfg(feature = "render")]
impl Gpu {
    /// Open a portable device with the profile's timing features or a subset.
    ///
    /// # Panics
    /// Fails if the admitted adapter cannot create the requested device.
    pub fn portable(&self, features: Option<wgpu::Features>) -> (wgpu::Device, wgpu::Queue) {
        self.device(
            Profile::Portable,
            &Restriction {
                features,
                ..Default::default()
            },
        )
    }

    /// Open the ordinary device for this profile. Restrictions never add capabilities.
    /// # Panics
    /// Fails if the admitted adapter cannot create the requested device.
    pub fn device(
        &self,
        profile: Profile,
        restriction: &Restriction,
    ) -> (wgpu::Device, wgpu::Queue) {
        let (device, queue, _) = self
            .device_with_hardware(profile, restriction, 1, &[])
            .expect("admitted GPU test device");
        (device, queue)
    }

    /// Open a device for this profile with explicit named hardware and capture its registry.
    ///
    /// # Errors
    /// Reports registry admission or device creation failures.
    pub fn device_with_hardware(
        &self,
        profile: Profile,
        restriction: &Restriction,
        generation: u64,
        requests: &[HardwareRequest],
    ) -> Result<(wgpu::Device, wgpu::Queue, DeviceCapabilities), HardwareLaunchError> {
        self.device_with_hardware_adjusted(profile, restriction, generation, requests, |_| {})
    }

    /// Open a generation with diagnostic limit reductions or an unsupported feature
    /// flag to exercise wgpu request failure.
    /// The adjustment runs again if the registry retries without a preference.
    ///
    /// # Errors
    /// Reports registry admission or device creation failures.
    pub fn device_with_hardware_adjusted(
        &self,
        profile: Profile,
        restriction: &Restriction,
        generation: u64,
        requests: &[HardwareRequest],
        adjust: impl Fn(&mut wgpu::DeviceDescriptor<'static>),
    ) -> Result<(wgpu::Device, wgpu::Queue, DeviceCapabilities), HardwareLaunchError> {
        let restriction = restriction.for_profile(profile, &self.adapter);
        let recipe = DeviceRecipe {
            profile,
            generation,
            restriction: Some(&restriction),
            hardware: requests,
            ..Default::default()
        };
        let thrum_render::capabilities::OpenedDevice {
            device,
            queue,
            capabilities,
            ..
        } = self.open_recipe(&recipe, adjust)?;
        Ok((device, queue, capabilities))
    }

    /// Open any recipe on this admitted adapter; a retry asks the instance for a fresh one.
    /// `adjust` runs on each attempt's descriptor, so a test can make an attempt fail.
    ///
    /// # Errors
    /// Reports registry admission or device creation failures.
    pub fn open_recipe(
        &self,
        recipe: &DeviceRecipe<'_>,
        adjust: impl Fn(&mut wgpu::DeviceDescriptor<'static>),
    ) -> Result<thrum_render::capabilities::OpenedDevice, HardwareLaunchError> {
        let mut admitted = Some(self.adapter.clone());
        pollster::block_on(recipe.open_from(
            async || {
                if let Some(adapter) = admitted.take() {
                    return Ok(adapter);
                }
                self.instance
                    .request_adapter(&wgpu::RequestAdapterOptions::default())
                    .await
            },
            |_| {},
            adjust,
        ))
    }
}

#[cfg(test)]
mod tests;
