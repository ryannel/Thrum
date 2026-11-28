#![expect(
    unsafe_code,
    reason = "Core Audio route listeners own their copied blocks and query fixed-size properties"
)]

use std::{
    ptr::{self, NonNull},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use block2::{DynBlock, RcBlock};
use objc2_core_audio::{
    AudioObjectAddPropertyListenerBlock, AudioObjectGetPropertyData, AudioObjectPropertyAddress,
    AudioObjectRemovePropertyListenerBlock, kAudioDevicePropertyDeviceIsAlive,
    kAudioDevicePropertyLatency, kAudioHardwarePropertyDefaultOutputDevice,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyScopeOutput,
};

use crate::output::OutputError;

// kAudioObjectSystemObject has the fixed object ID 1.
const SYSTEM: u32 = 1;

pub(super) struct Route {
    changes: Arc<AtomicUsize>,
    device: Listener,
    _default: Listener,
}

impl Route {
    pub(super) fn new(changes: Arc<AtomicUsize>) -> Result<Self, OutputError> {
        let default = Listener::new(SYSTEM, kAudioHardwarePropertyDefaultOutputDevice, &changes)?;
        let id = default_device().ok_or(OutputError::Unavailable)?;
        let device = Listener::new(id, kAudioDevicePropertyDeviceIsAlive, &changes)?;
        if value(id, kAudioDevicePropertyDeviceIsAlive) != Some(1) {
            return Err(OutputError::Unavailable);
        }
        Ok(Self {
            changes,
            device,
            _default: default,
        })
    }

    pub(super) fn latency(&self, rate: f64) -> Option<f64> {
        let frames = read(
            self.device.object,
            kAudioDevicePropertyLatency,
            kAudioObjectPropertyScopeOutput,
        )?;
        (rate > 0.0).then(|| f64::from(frames) / rate)
    }

    pub(super) fn refresh(&mut self) -> Result<(), OutputError> {
        let default = default_device().ok_or(OutputError::Unavailable)?;
        // The default unit follows healthy route changes. A disconnected route
        // closes its epoch even when a replacement is already the system default.
        if value(self.device.object, kAudioDevicePropertyDeviceIsAlive) != Some(1) {
            return Err(OutputError::Unavailable);
        }
        if default != self.device.object {
            let device = Listener::new(default, kAudioDevicePropertyDeviceIsAlive, &self.changes)?;
            if value(default, kAudioDevicePropertyDeviceIsAlive) != Some(1) {
                return Err(OutputError::Unavailable);
            }
            self.device = device;
        }
        Ok(())
    }
}

type Notification = dyn Fn(u32, NonNull<AudioObjectPropertyAddress>);

struct Listener {
    object: u32,
    selector: u32,
    block: RcBlock<Notification>,
}

impl Listener {
    fn new(object: u32, selector: u32, changes: &Arc<AtomicUsize>) -> Result<Self, OutputError> {
        let changes = Arc::clone(changes);
        let block = RcBlock::new(move |_: u32, _: NonNull<AudioObjectPropertyAddress>| {
            changes.fetch_add(1, Ordering::Release);
        });
        let mut address = address(selector);
        // SAFETY: The block captures only atomic state. Core Audio copies it at registration.
        let status = unsafe {
            AudioObjectAddPropertyListenerBlock(
                object,
                NonNull::from(&mut address),
                None,
                ptr::from_ref::<DynBlock<Notification>>(&block).cast_mut(),
            )
        };
        if status != 0 {
            return Err(OutputError::Unit {
                operation: "AudioObjectAddPropertyListenerBlock",
                status,
            });
        }
        Ok(Self {
            object,
            selector,
            block,
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let mut address = address(self.selector);
        // SAFETY: These are the object, selector and retained block from registration.
        unsafe {
            AudioObjectRemovePropertyListenerBlock(
                self.object,
                NonNull::from(&mut address),
                None,
                ptr::from_ref::<DynBlock<Notification>>(&self.block).cast_mut(),
            )
        };
    }
}

fn address(selector: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
}

fn default_device() -> Option<u32> {
    value(SYSTEM, kAudioHardwarePropertyDefaultOutputDevice).filter(|&id| id != 0)
}

fn value(object: u32, selector: u32) -> Option<u32> {
    read(object, selector, kAudioObjectPropertyScopeGlobal)
}

fn read(object: u32, selector: u32, scope: u32) -> Option<u32> {
    let mut address = address(selector);
    address.mScope = scope;
    let mut size = 4;
    let mut value = 0_u32;
    // SAFETY: The queried properties are UInt32, and these pointers are owned for the synchronous call.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    (status == 0 && size == 4).then_some(value)
}
