mod callback;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "ios")]
mod session;
mod tap;
mod unit;

use std::{ptr, sync::Arc};

use objc2_audio_toolbox::{
    AURenderCallbackStruct, kAudioUnitProperty_Latency, kAudioUnitProperty_MaximumFramesPerSlice,
    kAudioUnitProperty_PresentationLatency, kAudioUnitProperty_SetRenderCallback,
    kAudioUnitProperty_StreamFormat, kAudioUnitScope_Global, kAudioUnitScope_Input,
    kAudioUnitScope_Output,
};
use objc2_core_audio_types::{
    AudioStreamBasicDescription, kAudioFormatFlagIsFloat, kAudioFormatFlagIsPacked,
    kAudioFormatLinearPCM,
};

use self::{
    callback::{Callback, Source},
    tap::Capture,
    unit::Unit,
};
use super::{OutputError, OutputState};
use crate::{Mix, SAMPLE_RATE, diagnostics::ReferenceRun};

pub use tap::{Pull, Tap};

const CLIENT: AudioStreamBasicDescription = AudioStreamBasicDescription {
    mSampleRate: SAMPLE_RATE as f64,
    mFormatID: kAudioFormatLinearPCM,
    mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
    mBytesPerPacket: 8,
    mFramesPerPacket: 1,
    mBytesPerFrame: 8,
    mChannelsPerFrame: 2,
    mBitsPerChannel: 32,
    mReserved: 0,
};

/// Sample format read back from an Apple audio unit.
#[derive(Clone, Copy, Debug)]
pub struct OutputFormat {
    /// Samples per second.
    pub rate: f64,
    /// Channels per frame.
    pub channels: u32,
    /// Bits per channel sample.
    pub bits: u32,
    /// Whether samples are floating point PCM.
    pub float: bool,
    /// Whether channels are stored together in one buffer.
    pub interleaved: bool,
}

impl From<AudioStreamBasicDescription> for OutputFormat {
    fn from(value: AudioStreamBasicDescription) -> Self {
        Self {
            rate: value.mSampleRate,
            channels: value.mChannelsPerFrame,
            bits: value.mBitsPerChannel,
            float: value.mFormatID == kAudioFormatLinearPCM
                && value.mFormatFlags & kAudioFormatFlagIsFloat != 0,
            interleaved: value.mFormatFlags
                & objc2_core_audio_types::kAudioFormatFlagIsNonInterleaved
                == 0,
        }
    }
}

/// Formats and limits reported by the open output.
#[derive(Clone, Copy, Debug)]
pub struct OutputInfo {
    /// Unit client format.
    pub client: OutputFormat,
    /// Device-side unit format, when reported.
    pub device: Option<OutputFormat>,
    /// Largest render slice the unit reported at open.
    pub maximum_frames: u32,
    /// Output device latency in seconds, when reported by the route or audio session.
    pub device_latency: Option<f64>,
    /// Unit processing latency in seconds, when reported.
    pub unit_latency: Option<f64>,
    /// Presentation latency in seconds, when reported.
    pub presentation_latency: Option<f64>,
}

/// Whether the unit sends its filled buffer to the device or captures and silences it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputMode {
    /// Play through the system output.
    Audible,
    /// Capture this many frames at most, then zero every device buffer.
    Silenced {
        /// Maximum number of stereo frames to retain.
        frames: usize,
    },
}

enum OpenUnit {
    Native(Unit),
    #[cfg(target_os = "macos")]
    StandIn,
}

impl OpenUnit {
    #[cfg_attr(
        target_os = "ios",
        expect(
            clippy::unnecessary_wraps,
            reason = "the shared wrapper also holds the Mac device-free boundary"
        )
    )]
    fn native_mut(&mut self) -> Option<&mut Unit> {
        match self {
            Self::Native(unit) => Some(unit),
            #[cfg(target_os = "macos")]
            Self::StandIn => None,
        }
    }

    #[cfg_attr(
        target_os = "ios",
        expect(
            clippy::unnecessary_wraps,
            reason = "the shared wrapper also holds the Mac device-free boundary"
        )
    )]
    fn native(&self) -> Option<&Unit> {
        match self {
            Self::Native(unit) => Some(unit),
            #[cfg(target_os = "macos")]
            Self::StandIn => None,
        }
    }
}

/// Owns the default output unit on Mac or Remote I/O on iOS.
///
/// Call lifecycle methods on the app's output owner. The game handle remains independent.
pub struct AppleOutput {
    unit: Option<OpenUnit>,
    callback: Option<Box<Callback>>,
    state: OutputState,
    epoch: u64,
    owner_suspended: bool,
    #[cfg(target_os = "macos")]
    route: Option<mac::Route>,
    #[cfg(target_os = "macos")]
    stand_in_available: Option<bool>,
    #[cfg(target_os = "ios")]
    session: Option<session::Session>,
    #[cfg(target_os = "ios")]
    session_interrupted: bool,
    #[cfg(target_os = "ios")]
    services_available: bool,
}

impl AppleOutput {
    /// Prepares an output for a mix. Call open to start the audio unit.
    pub fn new(mut mix: Mix, mode: OutputMode) -> Self {
        mix.stop_pulling();
        let epoch = mix.transport.state().0;
        Self::prepare(Source::Mix(Box::new(mix)), mode, epoch)
    }

    /// Prepares the retained frame-addressed diagnostic on the silenced output.
    #[doc(hidden)]
    pub fn reference(run: ReferenceRun, frames: usize) -> Self {
        Self::prepare(
            Source::Reference(Box::new(run)),
            OutputMode::Silenced { frames },
            0,
        )
    }

    fn prepare(source: Source, mode: OutputMode, epoch: u64) -> Self {
        let tap = match mode {
            OutputMode::Audible => None,
            OutputMode::Silenced { frames } => Some(Capture::new(frames)),
        };
        Self {
            unit: None,
            callback: Some(Box::new(Callback::new(source, tap, usize::MAX))),
            state: OutputState::WithoutDevice,
            epoch,
            owner_suspended: false,
            #[cfg(target_os = "macos")]
            route: None,
            #[cfg(target_os = "macos")]
            stand_in_available: None,
            #[cfg(target_os = "ios")]
            session: None,
            #[cfg(target_os = "ios")]
            session_interrupted: false,
            #[cfg(target_os = "ios")]
            services_available: true,
        }
    }

    /// Opens or reopens a device for the same mix.
    ///
    /// # Errors
    /// Returns the typed setup error. The device remains unavailable for a later retry.
    pub fn open(&mut self) -> Result<(), OutputError> {
        self.resume()?;
        if self.state == OutputState::WithoutDevice {
            return Err(OutputError::Unavailable);
        }
        Ok(())
    }

    fn open_device(&mut self) -> Result<(), OutputError> {
        let callback = self.callback.as_ref().ok_or(OutputError::Unavailable)?;
        #[cfg(target_os = "macos")]
        {
            if let Some(revision) = callback.pending_change() {
                callback.acknowledge(revision);
            }
            if let Some(available) = self.stand_in_available {
                if !available {
                    return Err(OutputError::Unavailable);
                }
                self.unit = Some(OpenUnit::StandIn);
                return self.start();
            }
            self.route = Some(mac::Route::new(Arc::clone(&callback.changes))?);
        }
        #[cfg(target_os = "ios")]
        if self.session.is_none() {
            if let Some(revision) = callback.pending_change() {
                callback.acknowledge(revision);
            }
            self.session = Some(session::Session::new(&callback.changes)?);
        }
        #[cfg(target_os = "ios")]
        session::Session::activate(true)?;
        let result = self.open_unit().and_then(|()| self.start());
        if result.is_err() {
            self.discard_unit();
            #[cfg(target_os = "ios")]
            let _ = session::Session::activate(false);
        }
        result
    }

    fn open_unit(&mut self) -> Result<(), OutputError> {
        let unit = Unit::new()?;
        unit.set(
            kAudioUnitProperty_StreamFormat,
            kAudioUnitScope_Input,
            &CLIENT,
        )?;
        // Keep the unit in self from registration onward so even failed setup
        // disposes it before releasing the callback pointer.
        self.unit = Some(OpenUnit::Native(unit));
        self.install_callback()
    }

    fn install_callback(&mut self) -> Result<(), OutputError> {
        let unit = self
            .unit
            .as_mut()
            .and_then(OpenUnit::native_mut)
            .ok_or(OutputError::Unavailable)?;
        let callback = AURenderCallbackStruct {
            inputProc: Some(callback::render),
            inputProcRefCon: ptr::from_ref(
                self.callback.as_deref().ok_or(OutputError::Unavailable)?,
            )
            .cast_mut()
            .cast(),
        };
        unit.set(
            kAudioUnitProperty_SetRenderCallback,
            kAudioUnitScope_Input,
            &callback,
        )?;
        unit.initialize()?;
        if unit.get(
            kAudioUnitProperty_StreamFormat,
            kAudioUnitScope_Input,
            CLIENT,
        )? != CLIENT
        {
            return Err(OutputError::ClientFormat);
        }
        Ok(())
    }

    /// Stops the output and closes the running epoch once.
    ///
    /// # Errors
    /// Reports a native stop or session error. The mix still stops.
    pub fn suspend(&mut self) -> Result<(), OutputError> {
        self.owner_suspended = true;
        let result = self.pause();
        #[cfg(target_os = "ios")]
        if self.session.is_some() {
            return result.and(session::Session::activate(false));
        }
        result
    }

    fn pause(&mut self) -> Result<(), OutputError> {
        if self.state != OutputState::Running {
            return Ok(());
        }
        if let Some(callback) = &self.callback {
            callback.enable(false);
            callback.control(|source| {
                if let Some(Source::Mix(mix)) = source {
                    mix.stop_pulling();
                    self.epoch = mix.transport.state().0;
                }
            });
        }
        self.state = OutputState::Suspended;
        self.unit
            .as_ref()
            .and_then(OpenUnit::native)
            .map_or(Ok(()), Unit::stop)
    }

    /// Resumes from the stopped positions using the current game state.
    /// On iOS, a system interruption or media-services loss can defer the restart.
    ///
    /// # Errors
    /// Returns a native activation or start error.
    pub fn resume(&mut self) -> Result<(), OutputError> {
        self.owner_suspended = false;
        #[cfg(target_os = "ios")]
        self.service()?;
        self.resume_if_allowed()
    }

    fn resume_if_allowed(&mut self) -> Result<(), OutputError> {
        if self.owner_suspended || self.state == OutputState::Running {
            return Ok(());
        }
        #[cfg(target_os = "ios")]
        if self.session_interrupted || !self.services_available {
            return Ok(());
        }
        if self.unit.is_none() {
            return self.open_device();
        }
        #[cfg(target_os = "ios")]
        session::Session::activate(true)?;
        self.start()
    }

    fn start(&mut self) -> Result<(), OutputError> {
        let unit = self.unit.as_ref().ok_or(OutputError::Unavailable)?;
        let callback = self.callback.as_ref().ok_or(OutputError::Unavailable)?;
        unit.native().map_or(Ok(()), Unit::start)?;
        callback.control(|source| {
            if let Some(Source::Mix(mix)) = source {
                mix.start_pulling();
            }
        });
        self.state = OutputState::Running;
        callback.enable(true);
        Ok(())
    }

    /// Closes the unit and retains the stopped mix for a replacement device.
    pub fn close(&mut self) {
        self.discard_unit();
        #[cfg(target_os = "ios")]
        if self.session.take().is_some() {
            self.session_interrupted = false;
            self.services_available = true;
            let _ = session::Session::activate(false);
        }
    }

    fn discard_unit(&mut self) {
        let _ = self.pause();
        self.state = OutputState::WithoutDevice;
        #[cfg(target_os = "macos")]
        {
            self.route = None;
        }
        if let Some(mut unit) = self.unit.take()
            && unit.native_mut().is_some_and(|unit| !unit.dispose())
        {
            // The OS can still have the registration. Keep the disabled context valid.
            if let Some(callback) = self.callback.take() {
                let source = callback.control(Option::take);
                let tap = callback
                    .tap
                    .as_ref()
                    .map(|tap| Capture::new(tap.capacity()));
                let callback = Box::leak(callback);
                self.callback = source.map(|source| {
                    let mut replacement = Callback::new(source, tap, usize::MAX);
                    replacement.changes = Arc::clone(&callback.changes);
                    Box::new(replacement)
                });
            }
        }
    }

    /// Services device notifications on the shell's output owner, outside gameplay frame work.
    /// When no route or session notification is pending, this does only atomic reads.
    ///
    /// # Errors
    /// Reports a native error when stopping or reactivating the device.
    pub fn service(&mut self) -> Result<(), OutputError> {
        let Some(revision) = self
            .callback
            .as_ref()
            .and_then(|callback| callback.pending_change())
        else {
            return Ok(());
        };
        let result = self.service_change();
        if let Some(callback) = &self.callback {
            callback.acknowledge(revision);
        }
        result
    }

    #[cfg(target_os = "macos")]
    fn service_change(&mut self) -> Result<(), OutputError> {
        let route = if let Some(available) = self.stand_in_available {
            available.then_some(()).ok_or(OutputError::Unavailable)
        } else {
            self.route.as_mut().map_or(Ok(()), mac::Route::refresh)
        };
        if route.is_err() {
            self.close();
        }
        route
    }

    #[cfg(target_os = "ios")]
    fn service_change(&mut self) -> Result<(), OutputError> {
        use session::Services;
        let Some(session) = &self.session else {
            return Ok(());
        };
        let events = session.events();
        // A begin still closes the running epoch when an end was coalesced with it.
        // An end only releases the interruption if no more recent begin superseded it.
        if events.began || events.ended {
            self.session_interrupted = !events.ended;
        }
        let paused = if events.services != Services::Unchanged {
            self.services_available = events.services == Services::Reset;
            self.discard_unit();
            Ok(())
        } else if events.began {
            self.pause()
        } else {
            Ok(())
        };
        if events.services == Services::Reset {
            session::Session::ambient()?;
        }
        if events.ended || events.services == Services::Reset {
            return paused.and(self.resume_if_allowed());
        }
        paused
    }

    /// Prepares the production Mac output owner with a device-free native boundary.
    #[cfg(target_os = "macos")]
    #[doc(hidden)]
    pub fn stand_in(mix: Mix) -> Self {
        let mut output = Self::new(mix, OutputMode::Audible);
        output.stand_in_available = Some(false);
        output
    }

    /// Signals availability through the same service entry point as a native route change.
    #[cfg(target_os = "macos")]
    #[doc(hidden)]
    pub fn stand_in_route(&mut self, available: bool) {
        if let Some(value) = &mut self.stand_in_available {
            *value = available;
            if let Some(callback) = &self.callback {
                callback
                    .changes
                    .fetch_add(1, std::sync::atomic::Ordering::Release);
            }
        }
    }

    /// Runs the render callback against a borrowed stereo buffer on the device-free boundary.
    #[cfg(target_os = "macos")]
    #[doc(hidden)]
    pub fn stand_in_pull(&self, samples: &mut [f32]) {
        if self.stand_in_available.is_some()
            && let Some(callback) = &self.callback
        {
            callback.fill(samples, 0);
        }
    }

    /// Returns the output's current state and epoch.
    pub fn state(&self) -> (OutputState, u64) {
        (self.state, self.epoch)
    }

    /// Returns the format and latency properties of the open unit.
    ///
    /// # Errors
    /// Returns a property error or an unavailable error for a closed unit.
    pub fn info(&self) -> Result<OutputInfo, OutputError> {
        let unit = self
            .unit
            .as_ref()
            .and_then(OpenUnit::native)
            .ok_or(OutputError::Unavailable)?;
        let device: Option<OutputFormat> = unit
            .get(
                kAudioUnitProperty_StreamFormat,
                kAudioUnitScope_Output,
                CLIENT,
            )
            .ok()
            .map(Into::into);
        #[cfg(target_os = "macos")]
        let device_latency = device.and_then(|format| self.route.as_ref()?.latency(format.rate));
        #[cfg(target_os = "ios")]
        let device_latency = Some(session::Session::latency());
        Ok(OutputInfo {
            client: unit
                .get(
                    kAudioUnitProperty_StreamFormat,
                    kAudioUnitScope_Input,
                    CLIENT,
                )?
                .into(),
            device,
            device_latency,
            maximum_frames: unit.get(
                kAudioUnitProperty_MaximumFramesPerSlice,
                kAudioUnitScope_Global,
                0_u32,
            )?,
            unit_latency: unit
                .get(kAudioUnitProperty_Latency, kAudioUnitScope_Global, 0.0_f64)
                .ok(),
            presentation_latency: unit
                .get(
                    kAudioUnitProperty_PresentationLatency,
                    kAudioUnitScope_Output,
                    0.0_f64,
                )
                .ok(),
        })
    }

    /// Reads the captured client samples without gating the render callback.
    pub fn tap(&self) -> Option<Tap> {
        self.callback.as_ref()?.tap.as_ref().map(Capture::read)
    }

    /// The number of complete tap publications, without copying samples.
    #[doc(hidden)]
    pub fn captured_pulls(&self) -> usize {
        self.callback
            .as_ref()
            .and_then(|callback| callback.tap.as_ref())
            .map_or(0, Capture::count)
    }

    /// Limits further rendering to the requested number of unit pulls for a silenced diagnostic.
    /// Call while stopped or after the previous budget has rendered.
    ///
    /// # Errors
    /// Returns an error for an audible output.
    #[doc(hidden)]
    pub fn arm_pulls(&self, pulls: usize) -> Result<(), OutputError> {
        let callback = self.callback.as_ref().ok_or(OutputError::Unavailable)?;
        if callback.tap.is_none() {
            return Err(OutputError::NotSilenced);
        }
        callback.arm(pulls);
        Ok(())
    }
}

impl Drop for AppleOutput {
    fn drop(&mut self) {
        self.close();
    }
}
