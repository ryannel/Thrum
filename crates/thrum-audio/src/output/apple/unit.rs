#![expect(
    unsafe_code,
    reason = "this module owns AudioToolbox's unit and typed property calls"
)]

use std::{
    ffi::c_void,
    mem,
    ptr::{self, NonNull},
};

#[cfg(target_os = "macos")]
use objc2_audio_toolbox::kAudioUnitSubType_DefaultOutput;
use objc2_audio_toolbox::{
    AudioComponentDescription, AudioComponentFindNext, AudioComponentInstanceDispose,
    AudioComponentInstanceNew, AudioOutputUnitStart, AudioOutputUnitStop, AudioUnit,
    AudioUnitGetProperty, AudioUnitInitialize, AudioUnitSetProperty, AudioUnitUninitialize,
    kAudioUnitManufacturer_Apple, kAudioUnitType_Output,
};

use crate::output::OutputError;

#[cfg(target_os = "ios")]
const SUBTYPE: u32 = u32::from_be_bytes(*b"rioc"); // kAudioUnitSubType_RemoteIO
#[cfg(target_os = "macos")]
const SUBTYPE: u32 = kAudioUnitSubType_DefaultOutput;

pub(super) struct Unit {
    raw: AudioUnit,
    initialized: bool,
}

impl Unit {
    pub(super) fn new() -> Result<Self, OutputError> {
        let mut description = AudioComponentDescription {
            componentType: kAudioUnitType_Output,
            componentSubType: SUBTYPE,
            componentManufacturer: kAudioUnitManufacturer_Apple,
            componentFlags: 0,
            componentFlagsMask: 0,
        };
        let mut raw = ptr::null_mut();
        // SAFETY: The description is initialized and the null seed starts the search.
        let component =
            unsafe { AudioComponentFindNext(ptr::null_mut(), NonNull::from(&mut description)) };
        if component.is_null() {
            return Err(OutputError::Unavailable);
        }
        // SAFETY: FindNext supplied a component and raw is valid out storage.
        status("AudioComponentInstanceNew", unsafe {
            AudioComponentInstanceNew(component, NonNull::from(&mut raw))
        })?;
        Ok(Self {
            raw,
            initialized: false,
        })
    }

    pub(super) fn initialize(&mut self) -> Result<(), OutputError> {
        // SAFETY: This owner holds the live component until dispose.
        status("AudioUnitInitialize", unsafe {
            AudioUnitInitialize(self.raw)
        })?;
        self.initialized = true;
        Ok(())
    }

    pub(super) fn start(&self) -> Result<(), OutputError> {
        // SAFETY: This owner holds the initialized output unit.
        status("AudioOutputUnitStart", unsafe {
            AudioOutputUnitStart(self.raw)
        })
    }

    pub(super) fn stop(&self) -> Result<(), OutputError> {
        // SAFETY: This owner holds the initialized output unit.
        status("AudioOutputUnitStop", unsafe {
            AudioOutputUnitStop(self.raw)
        })
    }

    pub(super) fn set<T>(&self, id: u32, scope: u32, value: &T) -> Result<(), OutputError> {
        let size = size::<T>();
        // SAFETY: Each caller supplies the value type for its unit property, which copies the value.
        status("AudioUnitSetProperty", unsafe {
            AudioUnitSetProperty(
                self.raw,
                id,
                scope,
                0,
                ptr::from_ref(value).cast::<c_void>(),
                size,
            )
        })
    }

    pub(super) fn get<T: Copy>(&self, id: u32, scope: u32, mut value: T) -> Result<T, OutputError> {
        let mut bytes = size::<T>();
        // SAFETY: Callers use plain values of the matching property type, with their full size supplied.
        status("AudioUnitGetProperty", unsafe {
            AudioUnitGetProperty(
                self.raw,
                id,
                scope,
                0,
                NonNull::from(&mut value).cast(),
                NonNull::from(&mut bytes),
            )
        })?;
        if bytes != size::<T>() {
            return Err(OutputError::ClientFormat);
        }
        Ok(value)
    }

    pub(super) fn dispose(&mut self) -> bool {
        if self.raw.is_null() {
            return true;
        }
        let raw = mem::replace(&mut self.raw, ptr::null_mut());
        if self.initialized {
            // SAFETY: This unit was initialized and is still owned.
            unsafe { AudioUnitUninitialize(raw) };
        }
        // SAFETY: This is the last use of the owned unit. The callback context still lives.
        unsafe { AudioComponentInstanceDispose(raw) == 0 }
    }
}

impl Drop for Unit {
    fn drop(&mut self) {
        self.dispose();
    }
}

fn size<T>() -> u32 {
    u32::try_from(size_of::<T>()).expect("fixed audio property fits a UInt32")
}

fn status(operation: &'static str, status: i32) -> Result<(), OutputError> {
    if status == 0 {
        Ok(())
    } else {
        Err(OutputError::Unit { operation, status })
    }
}
