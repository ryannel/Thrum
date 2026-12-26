//! Minimal binding for the MetalFX frame interpolator from the Apple SDK, which makes a picture up
//! between two that were drawn.
use super::super::{CommandBuffer, Texture};
use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_metal::{MTLPixelFormat, MTLTexture as _};

const NAME: &std::ffi::CStr = c"MTLFXFrameInterpolatorDescriptor";

/// Makes the picture between the last one and this one.
pub(crate) struct Interpolator(Retained<AnyObject>);

#[expect(
    unsafe_code,
    reason = "MetalFX ownership crosses preparation and coordinator threads"
)]
// SAFETY: The host records with it on one thread at a time, through a unique reference.
unsafe impl Send for Interpolator {}

/// What one picture is made up from.
pub(crate) struct Between<'a> {
    pub(crate) now: &'a Texture,
    pub(crate) before: &'a Texture,
    pub(crate) depth: &'a Texture,
    /// Where each pixel was in the last picture, in pixels of this texture.
    pub(crate) motion: &'a Texture,
    pub(crate) output: &'a Texture,
    /// The seconds from the last picture to this one.
    pub(crate) seconds: f32,
    /// The camera's nearest distance, its field of view from top to bottom in degrees, and how much wider
    /// than high its picture is.
    pub(crate) camera: [f32; 3],
    /// Whether the last picture says nothing about this one.
    pub(crate) reset: bool,
}

impl Interpolator {
    /// Whether this chip and system make pictures up.
    #[expect(unsafe_code, reason = "One checked class method of the SDK")]
    pub(crate) fn supported(device: &wgpu::Device) -> bool {
        let Some(class) = AnyClass::get(NAME) else {
            return false;
        };
        // SAFETY: The guard only gives the device, and no wgpu operation runs under it.
        let Some(raw) = (unsafe { device.as_hal::<wgpu::hal::api::Metal>() }) else {
            return false;
        };
        // SAFETY: The class answers this for any device.
        let supported: Bool = unsafe { msg_send![class, supportsDevice: &**raw.raw_device()] };
        supported.as_bool()
    }

    /// For colour like `colour`, made up into `output`, from a depth and a motion like these.
    #[expect(
        unsafe_code,
        reason = "Checked Objective-C selectors and wgpu Metal device access"
    )]
    #[expect(
        clippy::multiple_unsafe_ops_per_block,
        reason = "One descriptor configuration uses one SDK lifetime and ABI contract"
    )]
    pub(crate) fn prepare(
        device: &wgpu::Device,
        [colour, output, depth, motion]: [&Texture; 4],
    ) -> Option<Self> {
        if !Self::supported(device) {
            return None;
        }
        let class = AnyClass::get(NAME)?;
        // SAFETY: The guard only gives the device, and no wgpu operation runs under it.
        let raw = unsafe { device.as_hal::<wgpu::hal::api::Metal>() }?;
        // SAFETY: The types and ownership follow the SDK's descriptor interface.
        unsafe {
            let descriptor: Retained<AnyObject> = msg_send![class, new];
            let formats: [MTLPixelFormat; 4] =
                [colour, output, depth, motion].map(|texture| texture.pixelFormat());
            let _: () = msg_send![&*descriptor, setColorTextureFormat: formats[0]];
            let _: () = msg_send![&*descriptor, setOutputTextureFormat: formats[1]];
            let _: () = msg_send![&*descriptor, setDepthTextureFormat: formats[2]];
            let _: () = msg_send![&*descriptor, setMotionTextureFormat: formats[3]];
            let _: () = msg_send![&*descriptor, setInputWidth: motion.width()];
            let _: () = msg_send![&*descriptor, setInputHeight: motion.height()];
            let _: () = msg_send![&*descriptor, setOutputWidth: output.width()];
            let _: () = msg_send![&*descriptor, setOutputHeight: output.height()];
            let made: Option<Retained<AnyObject>> =
                msg_send![&*descriptor, newFrameInterpolatorWithDevice: &**raw.raw_device()];
            made.map(Self)
        }
    }

    #[expect(
        unsafe_code,
        reason = "Raw MetalFX selectors encode only on the supplied buffer"
    )]
    #[expect(
        clippy::multiple_unsafe_ops_per_block,
        reason = "One configuration and encode use the same retained textures and buffer"
    )]
    pub(crate) fn encode(&mut self, buffer: &CommandBuffer, picture: &Between<'_>) {
        let interpolator = &*self.0;
        let [near, field_of_view, aspect] = picture.camera;
        // SAFETY: All objects have their declared Metal protocol and live until the buffer completes.
        unsafe {
            let _: () = msg_send![interpolator, setColorTexture: &**picture.now];
            let _: () = msg_send![interpolator, setPrevColorTexture: &**picture.before];
            let _: () = msg_send![interpolator, setDepthTexture: &**picture.depth];
            let _: () = msg_send![interpolator, setMotionTexture: &**picture.motion];
            let _: () = msg_send![interpolator, setOutputTexture: &**picture.output];
            let _: () = msg_send![interpolator, setMotionVectorScaleX: 1.0_f32];
            let _: () = msg_send![interpolator, setMotionVectorScaleY: 1.0_f32];
            let _: () = msg_send![interpolator, setDeltaTime: picture.seconds];
            let _: () = msg_send![interpolator, setNearPlane: near];
            // The engine's depth has no far end, and this is further than any of its sceneries.
            let _: () = msg_send![interpolator, setFarPlane: 1e6_f32];
            let _: () = msg_send![interpolator, setFieldOfView: field_of_view];
            let _: () = msg_send![interpolator, setAspectRatio: aspect];
            // The colour is rebuilt, so what jitter the depth has is less than a pixel of it.
            let _: () = msg_send![interpolator, setJitterOffsetX: 0.0_f32];
            let _: () = msg_send![interpolator, setJitterOffsetY: 0.0_f32];
            let _: () = msg_send![interpolator, setDepthReversed: Bool::YES];
            let _: () = msg_send![interpolator, setShouldResetHistory: Bool::new(picture.reset)];
            let _: () = msg_send![interpolator, encodeToCommandBuffer: buffer];
        }
    }
}
