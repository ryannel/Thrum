//! The device request shared by shells, offscreen hosts and diagnostics.

use std::{
    io::Write as _,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use super::{DeviceCapabilities, HardwareLaunchError, HardwareRequest};

/// First generation of an engine-owned GPU device.
pub const FIRST_DEVICE_GENERATION: u64 = 1;

/// Features and limits for an ordinary device request.
#[derive(Clone, Copy, Debug, Default)]
pub enum DeviceProfile {
    /// Use the adapter's limits and all timing and content features it offers.
    #[default]
    Native,
    /// Keep the browser's WebGPU default limits and timing features. Cooked
    /// textures stay uncompressed so Chrome's established output stays exact.
    Portable,
    /// What a page asks for: as [`Portable`](Self::Portable), and as many images and buffers for a
    /// shader stage as the browser offers. Chrome on a Mac has 48 images there where every browser has
    /// 16, and the light of a sunlit lake under clouds reads more than those.
    Page,
}

impl DeviceProfile {
    /// Limits requested by this profile before any restriction or hardware opt-in.
    #[must_use]
    pub fn limits(self, adapter: &wgpu::Adapter) -> wgpu::Limits {
        self.limits_of(&adapter.limits())
    }

    fn limits_of(self, offered: &wgpu::Limits) -> wgpu::Limits {
        let least = wgpu::Limits::default();
        match self {
            Self::Native => offered.clone(),
            Self::Portable => least,
            Self::Page => wgpu::Limits {
                max_sampled_textures_per_shader_stage: least
                    .max_sampled_textures_per_shader_stage
                    .max(offered.max_sampled_textures_per_shader_stage),
                max_storage_buffers_per_shader_stage: least
                    .max_storage_buffers_per_shader_stage
                    .max(offered.max_storage_buffers_per_shader_stage),
                max_uniform_buffers_per_shader_stage: least
                    .max_uniform_buffers_per_shader_stage
                    .max(offered.max_uniform_buffers_per_shader_stage),
                ..least
            },
        }
    }
}

/// The Metal instance every Apple host opens its device from.
///
/// wgpu checks the records of indirect draws on the graphics chip, in a compute pass of its own before
/// each render pass that has any. A culled scene has them in the camera's pass and in every depth layer
/// of the Sun, so the checks keep those passes from overlapping: 0.4 to 0.8 ms of an M3 Max's picture.
/// The engine writes every record itself, from ranges it checked when it loaded the mesh, so a finished
/// build leaves the checks out. A build with debug assertions keeps them, and so do the tests.
#[must_use]
pub fn metal_instance() -> wgpu::Instance {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    if !cfg!(debug_assertions) {
        descriptor
            .flags
            .remove(wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL);
    }
    wgpu::Instance::new(descriptor)
}

/// Replace specific parts of the selected request with lower capabilities.
#[derive(Default)]
pub struct DeviceRestriction {
    /// Complete replacement limits, each at most as capable as the profile.
    pub limits: Option<wgpu::Limits>,
    /// Exact subset of the profile's enabled features.
    pub features: Option<wgpu::Features>,
    /// Feature mask to remove a family without probing the adapter at the call site.
    pub remove_features: wgpu::Features,
}

/// Input to the shared device request. Shells leave the restriction unset.
pub struct DeviceRecipe<'a> {
    /// Native or portable request profile.
    pub profile: DeviceProfile,
    /// Identity assigned by the host's recovery state.
    pub generation: u64,
    /// Optional reduction for diagnostics and tests.
    pub restriction: Option<&'a DeviceRestriction>,
    /// Explicit opt-in hardware requests for this launch.
    pub hardware: &'a [HardwareRequest],
    /// Portable requests only: also ask for the adapter's 2D ASTC and BC texture compression,
    /// so cooked textures can use a compressed profile. Native requests always ask for them.
    pub compressed_textures: bool,
}

/// The 2D compressed-texture families a portable request may opt into. Sliced 3D BC stays
/// native only.
pub const PORTABLE_TEXTURE_COMPRESSION: wgpu::Features =
    wgpu::Features::TEXTURE_COMPRESSION_ASTC.union(wgpu::Features::TEXTURE_COMPRESSION_BC);

impl Default for DeviceRecipe<'_> {
    fn default() -> Self {
        Self {
            profile: DeviceProfile::Native,
            generation: FIRST_DEVICE_GENERATION,
            restriction: None,
            hardware: &[],
            compressed_textures: false,
        }
    }
}

/// A device, its enabled capabilities and its generation's fault watch.
pub struct OpenedDevice {
    /// Adapter retained for surface configuration.
    pub adapter: wgpu::Adapter,
    /// Device handle.
    pub device: wgpu::Device,
    /// Queue paired with the device.
    pub queue: wgpu::Queue,
    /// The registry's immutable record of what the device enabled.
    pub capabilities: DeviceCapabilities,
    /// Callback state for this device generation.
    pub watch: DeviceWatch,
}

impl DeviceRecipe<'_> {
    /// Select a surface-compatible adapter and open the device.
    ///
    /// # Errors
    /// Reports an invalid restriction or a hardware, adapter or device failure.
    pub async fn open(
        &self,
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<OpenedDevice, HardwareLaunchError> {
        self.open_with_wake(instance, surface, |_| {}).await
    }

    /// Open a device and notify the platform when its generation is lost.
    ///
    /// # Errors
    /// Reports an invalid restriction or a hardware, adapter or device failure.
    pub async fn open_with_wake(
        &self,
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        wake: impl Fn(u64) + Send + 'static,
    ) -> Result<OpenedDevice, HardwareLaunchError> {
        self.open_with_wake_adjusted(instance, surface, wake, |_| {})
            .await
    }

    /// Open a device, notify on loss, and allow a diagnostic adjustment to each
    /// device descriptor (for example, exercising preferred-hardware retry).
    ///
    /// # Errors
    /// Reports an invalid restriction or a hardware, adapter or device failure.
    pub async fn open_with_wake_adjusted(
        &self,
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        wake: impl Fn(u64) + Send + 'static,
        adjust: impl Fn(&mut wgpu::DeviceDescriptor<'static>),
    ) -> Result<OpenedDevice, HardwareLaunchError> {
        let options = wgpu::RequestAdapterOptions {
            compatible_surface: surface,
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        };
        self.open_from(
            async || instance.request_adapter(&options).await,
            wake,
            adjust,
        )
        .await
    }

    /// Open on an adapter already admitted by the caller, retaining the same instance for retries.
    ///
    /// # Errors
    /// Reports an invalid restriction or a hardware, adapter or device failure.
    pub async fn open_admitted(
        &self,
        instance: &wgpu::Instance,
        adapter: &wgpu::Adapter,
    ) -> Result<OpenedDevice, HardwareLaunchError> {
        let mut first = Some(adapter.clone());
        let options = wgpu::RequestAdapterOptions::default();
        self.open_from(
            async || match first.take() {
                Some(adapter) => Ok(adapter),
                None => instance.request_adapter(&options).await,
            },
            |_| {},
            |_| {},
        )
        .await
    }

    /// Open from a caller-supplied adapter source. Diagnostics can lower selected
    /// limits or set an unsupported feature flag to exercise preference retry.
    ///
    /// # Errors
    /// Reports an invalid restriction or a hardware, adapter or device failure.
    pub async fn open_from(
        &self,
        acquire_adapter: impl AsyncFnMut() -> Result<wgpu::Adapter, wgpu::RequestAdapterError>,
        wake: impl Fn(u64) + Send + 'static,
        adjust: impl Fn(&mut wgpu::DeviceDescriptor<'static>),
    ) -> Result<OpenedDevice, HardwareLaunchError> {
        let mut acquire_adapter = acquire_adapter;
        let compressing = std::cell::Cell::new(false);
        let opened = self
            .open_planned(&mut acquire_adapter, &adjust, &compressing)
            .await;
        let opened = match opened {
            // Optional compression alone may prevent opening: try once more as a clean
            // portable request under the same restrictions, keeping the original failure.
            Err(error @ HardwareLaunchError::Device { .. }) if compressing.get() => {
                let clean = DeviceRecipe {
                    compressed_textures: false,
                    ..*self
                };
                clean
                    .open_planned(&mut acquire_adapter, &adjust, &compressing)
                    .await
                    .map_err(|_| error)?
            }
            opened => opened?,
        };
        let (adapter, device, queue, capabilities) = opened;
        let watch = DeviceWatch::register(&device, self.generation, wake);
        Ok(OpenedDevice {
            adapter,
            device,
            queue,
            capabilities,
            watch,
        })
    }

    async fn open_planned(
        &self,
        acquire_adapter: &mut impl AsyncFnMut() -> Result<wgpu::Adapter, wgpu::RequestAdapterError>,
        adjust: &impl Fn(&mut wgpu::DeviceDescriptor<'static>),
        compressing: &std::cell::Cell<bool>,
    ) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue, DeviceCapabilities), HardwareLaunchError>
    {
        DeviceCapabilities::open_planned_generation(
            async || acquire_adapter().await,
            self.generation,
            self.hardware,
            |adapter| {
                let planned = self.plan(adapter)?;
                compressing.set(
                    self.optional_compression()
                        && planned
                            .0
                            .required_features
                            .intersects(PORTABLE_TEXTURE_COMPRESSION),
                );
                Ok(planned)
            },
            |adapter, descriptor| {
                let limits = descriptor.required_limits.clone();
                let features = descriptor.required_features;
                adjust(descriptor);
                // A supported feature must come from the recipe or the registry.
                // Unsupported flags reach wgpu so diagnostics can exercise its retry path.
                let supported = adapter.features();
                if descriptor.required_features & supported != features & supported
                    || !descriptor.required_limits.check_limits(&limits)
                {
                    return Err(HardwareLaunchError::InvalidRestriction);
                }
                Ok(())
            },
        )
        .await
    }

    fn optional_compression(&self) -> bool {
        !matches!(self.profile, DeviceProfile::Native) && self.compressed_textures
    }

    /// Preview the base request before the registry adds named hardware.
    ///
    /// # Errors
    /// Reports a restriction that would expand the profile.
    pub fn descriptor(
        &self,
        adapter: &wgpu::Adapter,
    ) -> Result<wgpu::DeviceDescriptor<'static>, HardwareLaunchError> {
        self.plan(adapter).map(|(descriptor, _)| descriptor)
    }

    fn plan(
        &self,
        adapter: &wgpu::Adapter,
    ) -> Result<
        (
            wgpu::DeviceDescriptor<'static>,
            (wgpu::Features, wgpu::Limits),
        ),
        HardwareLaunchError,
    > {
        self.plan_offer(adapter.features(), adapter.limits())
    }

    /// The request for an adapter offering `offered` features and `adapter_limits`.
    fn plan_offer(
        &self,
        offered: wgpu::Features,
        adapter_limits: wgpu::Limits,
    ) -> Result<
        (
            wgpu::DeviceDescriptor<'static>,
            (wgpu::Features, wgpu::Limits),
        ),
        HardwareLaunchError,
    > {
        let mut features = offered
            & (DeviceCapabilities::TIMING_FEATURES
                | DeviceCapabilities::SUN_MAP_FEATURES
                | DeviceCapabilities::EDGE_FEATURES);
        match self.profile {
            DeviceProfile::Native => features |= offered & DeviceCapabilities::CONTENT_FEATURES,
            DeviceProfile::Portable | DeviceProfile::Page if self.compressed_textures => {
                features |= offered & PORTABLE_TEXTURE_COMPRESSION;
            }
            DeviceProfile::Portable | DeviceProfile::Page => {}
        }
        let profile_limits = self.profile.limits_of(&adapter_limits);
        let adapter_features = offered;
        let (limits, hardware_offer) = if let Some(restriction) = self.restriction {
            let limits = restriction
                .limits
                .clone()
                .unwrap_or_else(|| profile_limits.clone());
            let subset = restriction.features.unwrap_or(features);
            if !features.contains(subset) || !limits.check_limits(&profile_limits) {
                return Err(HardwareLaunchError::InvalidRestriction);
            }
            features = subset - restriction.remove_features;
            // An exact feature subset or lowered limits also constrain named hardware.
            let available = restriction.features.map_or(adapter_features, |_| subset)
                - restriction.remove_features;
            let available_limits = restriction.limits.clone().unwrap_or(adapter_limits);
            (limits, (available, available_limits))
        } else {
            (profile_limits, (adapter_features, adapter_limits))
        };
        Ok((
            wgpu::DeviceDescriptor {
                required_features: features,
                required_limits: limits,
                ..Default::default()
            },
            hardware_offer,
        ))
    }
}

#[derive(Default)]
struct Faults {
    retired: AtomicBool,
    loss: OnceLock<String>,
    uncaptured: OnceLock<String>,
}

/// Shared fault state for exactly one device generation.
#[derive(Clone)]
pub struct DeviceWatch {
    /// Generation reported by this watch and its wake callback.
    pub generation: u64,
    faults: Arc<Faults>,
}

impl DeviceWatch {
    fn register(
        device: &wgpu::Device,
        generation: u64,
        wake: impl Fn(u64) + Send + 'static,
    ) -> Self {
        let faults = Arc::new(Faults::default());
        let signal = Arc::clone(&faults);
        device.set_device_lost_callback(move |reason, message| {
            drop(signal.loss.set(format!("{reason:?}: {message}")));
            signal.retired.store(true, Ordering::Release);
            wake(generation);
        });
        let errors = Arc::clone(&faults);
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            if errors.uncaptured.set(error.to_string()).is_ok() {
                drop(writeln!(
                    std::io::stderr().lock(),
                    "GPU generation {generation}: {error}"
                ));
            }
        }));
        Self { generation, faults }
    }

    /// Whether the generation can no longer accept GPU work.
    #[must_use]
    pub fn is_lost(&self) -> bool {
        self.faults.retired.load(Ordering::Acquire)
    }

    /// Retire this generation on a delayed execution error, even when wgpu
    /// does not emit its device-lost callback.
    pub fn retire(&self) {
        self.faults.retired.store(true, Ordering::Release);
    }

    /// First loss callback message from this generation.
    #[must_use]
    pub fn loss_message(&self) -> Option<&str> {
        self.faults.loss.get().map(String::as_str)
    }

    /// First uncaptured error from this generation. The generation may still be live.
    #[must_use]
    pub fn uncaptured_error(&self) -> Option<&str> {
        self.faults.uncaptured.get().map(String::as_str)
    }
}

/// Preferred SDR drawable format, also used before an iOS surface is leased.
pub const PREFERRED_SDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

/// Select the engine's preferred SDR format from the surface's offer.
#[must_use]
pub fn sdr_surface_format(formats: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    [
        PREFERRED_SDR_FORMAT,
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Bgra8UnormSrgb,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    ]
    .into_iter()
    .find(|format| formats.contains(format))
}

/// Obtain a surface configuration using the engine's SDR preference.
#[must_use]
pub fn sdr_surface_config(
    surface: &wgpu::Surface<'_>,
    adapter: &wgpu::Adapter,
    extent: [u32; 2],
) -> Option<wgpu::SurfaceConfiguration> {
    let mut config = surface.get_default_config(adapter, extent[0].max(1), extent[1].max(1))?;
    config.format = sdr_surface_format(&surface.get_capabilities(adapter).formats)?;
    Some(config)
}

/// A native surface configuration failure, including a failed retry if attempted.
#[derive(Debug)]
pub struct SurfaceConfigError {
    first: wgpu::Error,
    retry: Option<wgpu::Error>,
}

impl std::fmt::Display for SurfaceConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "surface configuration: {}", self.first)?;
        if let Some(retry) = &self.retry {
            write!(f, "; retry: {retry}")?;
        }
        Ok(())
    }
}

impl std::error::Error for SurfaceConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.retry.as_ref().unwrap_or(&self.first))
    }
}

/// Configure one native surface attempt with scoped errors.
///
/// Extent switches use this to try a candidate and restore the committed
/// configuration on failure. For a same-configuration retry use
/// [`configure_surface`].
///
/// # Errors
/// Returns validation, allocation or internal errors from the attempt.
#[cfg(not(target_arch = "wasm32"))]
pub fn configure_surface_once(
    surface: &wgpu::Surface<'_>,
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
) -> Result<(), wgpu::Error> {
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let allocation = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    surface.configure(device, config);
    let validation_error = pollster::block_on(validation.pop());
    let allocation_error = pollster::block_on(allocation.pop());
    let internal_error = pollster::block_on(internal.pop());
    validation_error
        .or(allocation_error)
        .or(internal_error)
        .map_or(Ok(()), Err)
}

/// Apply the native stale-drawable retry policy to individually observed calls.
///
/// # Errors
/// Returns the first failure and any failed retry.
#[cfg(not(target_arch = "wasm32"))]
pub fn retry_surface_configuration(
    mut configure: impl FnMut() -> Result<(), wgpu::Error>,
) -> Result<(), SurfaceConfigError> {
    if let Err(first) = configure() {
        if !matches!(first, wgpu::Error::Validation { .. }) {
            return Err(SurfaceConfigError { first, retry: None });
        }
        if let Err(retry) = configure() {
            return Err(SurfaceConfigError {
                first,
                retry: Some(retry),
            });
        }
    }
    Ok(())
}

/// Configure and retry once if native validation rejects a stale drawable.
/// WebGPU configure returns void and the shell checks the next drawable.
///
/// # Errors
/// Returns a native configuration failure and any failed retry.
#[cfg_attr(
    target_arch = "wasm32",
    expect(
        clippy::unnecessary_wraps,
        reason = "the shared API reports synchronous native configuration failures"
    )
)]
pub fn configure_surface(
    surface: &wgpu::Surface<'_>,
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
) -> Result<(), SurfaceConfigError> {
    #[cfg(not(target_arch = "wasm32"))]
    // wgpu retires the stale presentation on the first configure even when
    // it reports an outstanding drawable left by a lost device.
    return retry_surface_configuration(|| configure_surface_once(surface, device, config));
    #[cfg(target_arch = "wasm32")]
    {
        surface.configure(device, config);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
