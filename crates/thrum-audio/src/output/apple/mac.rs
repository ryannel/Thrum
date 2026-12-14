#![expect(
    unsafe_code,
    reason = "Core Audio route listeners own their copied blocks and query fixed-size properties"
)]

use std::{
    ptr::{self, NonNull},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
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

/// Fixed interval between automatic Mac device open retries when no notification arrives.
pub(super) const RETRY_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Clone)]
pub(super) enum Backend {
    CoreAudio,
    StandIn(Arc<Mutex<StandInState>>),
}

#[derive(Default)]
pub(super) struct StandInState {
    default: Option<u32>,
    devices: Vec<StandInDevice>,
    listeners: Vec<StandInListener>,
    next_token: u64,
}

struct StandInDevice {
    id: u32,
    alive: bool,
    ready: bool,
}

struct StandInListener {
    token: u64,
    object: u32,
    selector: u32,
    changes: Arc<AtomicUsize>,
}

impl Backend {
    pub(super) fn core_audio() -> Self {
        Self::CoreAudio
    }

    pub(super) fn stand_in() -> Self {
        Self::StandIn(Arc::new(Mutex::new(StandInState::default())))
    }

    pub(super) fn is_stand_in(&self) -> bool {
        matches!(self, Self::StandIn(_))
    }

    fn default_device(&self) -> Option<u32> {
        match self {
            Self::CoreAudio => {
                value(SYSTEM, kAudioHardwarePropertyDefaultOutputDevice).filter(|&id| id != 0)
            }
            Self::StandIn(state) => lock(state).default,
        }
    }

    fn is_alive(&self, device: u32) -> bool {
        match self {
            Self::CoreAudio => value(device, kAudioDevicePropertyDeviceIsAlive) == Some(1),
            Self::StandIn(state) => lock(state)
                .devices
                .iter()
                .any(|entry| entry.id == device && entry.alive),
        }
    }

    fn latency(&self, device: u32, rate: f64) -> Option<f64> {
        match self {
            Self::CoreAudio => {
                let frames = read(
                    device,
                    kAudioDevicePropertyLatency,
                    kAudioObjectPropertyScopeOutput,
                )?;
                (rate > 0.0).then(|| f64::from(frames) / rate)
            }
            Self::StandIn(_) => None,
        }
    }

    fn listen(
        &self,
        object: u32,
        selector: u32,
        changes: &Arc<AtomicUsize>,
    ) -> Result<Listener, OutputError> {
        match self {
            Self::CoreAudio => Listener::core_audio(object, selector, changes),
            Self::StandIn(state) => {
                let mut guard = lock(state);
                guard.next_token += 1;
                let token = guard.next_token;
                guard.listeners.push(StandInListener {
                    token,
                    object,
                    selector,
                    changes: Arc::clone(changes),
                });
                Ok(Listener::StandIn {
                    object,
                    state: Arc::clone(state),
                    token,
                })
            }
        }
    }

    pub(super) fn open_stand_in_unit(&self, device: u32) -> Option<Result<(), OutputError>> {
        let Self::StandIn(state) = self else {
            return None;
        };
        let ready = lock(state)
            .devices
            .iter()
            .any(|entry| entry.id == device && entry.alive && entry.ready);
        Some(if ready {
            Ok(())
        } else {
            Err(OutputError::Unavailable)
        })
    }

    pub(super) fn stand_in_set_device(&self, id: u32, alive: bool, ready: bool, notify: bool) {
        let Self::StandIn(state) = self else {
            return;
        };
        let mut guard = lock(state);
        if let Some(entry) = guard.devices.iter_mut().find(|entry| entry.id == id) {
            entry.alive = alive;
            entry.ready = ready;
        } else {
            guard.devices.push(StandInDevice { id, alive, ready });
        }
        if notify {
            notify_listeners(&guard, id, kAudioDevicePropertyDeviceIsAlive);
        }
    }

    pub(super) fn stand_in_set_default(&self, id: Option<u32>, notify: bool) {
        let Self::StandIn(state) = self else {
            return;
        };
        let mut guard = lock(state);
        guard.default = id;
        if notify {
            notify_listeners(&guard, SYSTEM, kAudioHardwarePropertyDefaultOutputDevice);
        }
    }
}

fn lock(state: &Mutex<StandInState>) -> MutexGuard<'_, StandInState> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn notify_listeners(state: &StandInState, object: u32, selector: u32) {
    for listener in &state.listeners {
        if listener.object == object && listener.selector == selector {
            listener.changes.fetch_add(1, Ordering::Release);
        }
    }
}

pub(super) struct Route {
    backend: Backend,
    default: Option<Listener>,
    device: Option<Listener>,
}

impl Route {
    pub(super) fn new(backend: Backend) -> Self {
        Self {
            backend,
            default: None,
            device: None,
        }
    }

    pub(super) fn backend(&self) -> &Backend {
        &self.backend
    }

    pub(super) fn ensure_default_listener(
        &mut self,
        changes: &Arc<AtomicUsize>,
    ) -> Result<(), OutputError> {
        if self.default.is_none() {
            self.default = Some(self.backend.listen(
                SYSTEM,
                kAudioHardwarePropertyDefaultOutputDevice,
                changes,
            )?);
        }
        Ok(())
    }

    pub(super) fn attach_default(
        &mut self,
        changes: &Arc<AtomicUsize>,
    ) -> Result<u32, OutputError> {
        self.ensure_default_listener(changes)?;
        let id = self
            .backend
            .default_device()
            .ok_or(OutputError::Unavailable)?;
        let device = self
            .backend
            .listen(id, kAudioDevicePropertyDeviceIsAlive, changes)?;
        if !self.backend.is_alive(id) {
            return Err(OutputError::Unavailable);
        }
        self.device = Some(device);
        Ok(id)
    }

    pub(super) fn detach_device(&mut self) {
        self.device = None;
    }

    pub(super) fn clear(&mut self) {
        self.device = None;
        self.default = None;
    }

    pub(super) fn latency(&self, rate: f64) -> Option<f64> {
        let id = self.device.as_ref()?.object();
        self.backend.latency(id, rate)
    }

    pub(super) fn refresh(&mut self, changes: &Arc<AtomicUsize>) -> Result<(), OutputError> {
        let current = self
            .device
            .as_ref()
            .ok_or(OutputError::Unavailable)?
            .object();
        let default = self
            .backend
            .default_device()
            .ok_or(OutputError::Unavailable)?;
        // The default unit follows healthy route changes. A disconnected route
        // closes its epoch even when a replacement is already the system default.
        if !self.backend.is_alive(current) {
            return Err(OutputError::Unavailable);
        }
        if default != current {
            let device =
                self.backend
                    .listen(default, kAudioDevicePropertyDeviceIsAlive, changes)?;
            if !self.backend.is_alive(default) {
                return Err(OutputError::Unavailable);
            }
            self.device = Some(device);
        }
        Ok(())
    }
}

type Notification = dyn Fn(u32, NonNull<AudioObjectPropertyAddress>);

enum Listener {
    CoreAudio {
        object: u32,
        selector: u32,
        block: RcBlock<Notification>,
    },
    StandIn {
        object: u32,
        state: Arc<Mutex<StandInState>>,
        token: u64,
    },
}

impl Listener {
    fn core_audio(
        object: u32,
        selector: u32,
        changes: &Arc<AtomicUsize>,
    ) -> Result<Self, OutputError> {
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
        Ok(Self::CoreAudio {
            object,
            selector,
            block,
        })
    }

    fn object(&self) -> u32 {
        match self {
            Self::CoreAudio { object, .. } | Self::StandIn { object, .. } => *object,
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        match self {
            Self::CoreAudio {
                object,
                selector,
                block,
            } => {
                let mut address = address(*selector);
                // SAFETY: These are the object, selector and retained block from registration.
                unsafe {
                    AudioObjectRemovePropertyListenerBlock(
                        *object,
                        NonNull::from(&mut address),
                        None,
                        ptr::from_ref::<DynBlock<Notification>>(block).cast_mut(),
                    )
                };
            }
            Self::StandIn { state, token, .. } => {
                lock(state)
                    .listeners
                    .retain(|listener| listener.token != *token);
            }
        }
    }
}

fn address(selector: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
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
