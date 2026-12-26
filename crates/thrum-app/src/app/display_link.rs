//! Per-view AppKit display cadence. The Objective-C callback only wakes the
//! event loop; it never touches simulation, the renderer or the drawable.

use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained,
    runtime::AnyObject, sel,
};
use objc2_app_kit::NSApplicationDidChangeScreenParametersNotification;
use objc2_foundation::{
    MainThreadMarker, NSNotification, NSNotificationCenter, NSObject, NSObjectProtocol,
    NSProcessInfo, NSProcessInfoThermalState, NSProcessInfoThermalStateDidChangeNotification,
    NSRunLoop, NSRunLoopCommonModes,
};
use objc2_quartz_core::{CADisplayLink, CAFrameRateRange};
use std::{cell::Cell, time::Duration};
use thrum_render::governor::ThermalState;
use winit::{
    event_loop::EventLoopProxy,
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

use super::UserEvent;

/// What a display that doesn't say its rate is asked for, since every one has it.
const UNKNOWN_REFRESH_HZ: f32 = 60.0;

/// From here on half of a display's refreshes are enough pictures to make the others up from.
pub(super) const FAST_REFRESH_HZ: f32 = 90.0;

/// How a window's pictures share its display's refreshes.
pub(super) struct Pace {
    /// How many refreshes each picture is shown for. The governor asks for two on a fast display
    /// that the game cannot keep up with.
    refreshes: u8,
    /// Whether the chip can make up a picture between each two that it draws.
    pub(super) makes_up: bool,
    /// The last call of the display link for which a picture was due.
    due: u64,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            refreshes: 1,
            makes_up: false,
            due: 0,
        }
    }
}

impl Pace {
    /// How many pictures are due to be drawn by the display link's call `number`, with those whose own
    /// calls never came. None is due while the refresh is one of a picture that is made up.
    fn due_by(&mut self, number: u64, making_up: bool) -> u64 {
        let each = 1 + u64::from(making_up);
        if number < self.due {
            // Another display link counts from the start.
            self.due = number.saturating_sub(each);
        }
        let due = number.saturating_sub(self.due) / each;
        self.due += due * each;
        due
    }
}

#[derive(Clone, Copy)]
pub(super) struct FrameRateRequest {
    pub(super) preferred: f32,
    pub(super) fixed: bool,
    pub(super) forced: bool,
}

impl FrameRateRequest {
    pub(super) fn fixed_period(self) -> Option<f64> {
        self.fixed.then(|| 1.0 / f64::from(self.preferred))
    }

    /// Ask for the display's own rate and never for more, in a window and full screen alike. A full
    /// screen holds it fixed. When the governor finds that a fast display cannot be kept up with,
    /// `refreshes` is two and the display shows each picture twice, evenly.
    fn resolve(
        panel_hz: f32,
        fullscreen: bool,
        override_rate: Option<crate::MacFrameRate>,
        refreshes: u8,
    ) -> Self {
        let asked = match override_rate {
            Some(crate::MacFrameRate::Sixty) => panel_hz.min(60.0),
            Some(crate::MacFrameRate::Full) | None => panel_hz,
        };
        Self {
            preferred: asked / f32::from(refreshes.max(1)),
            fixed: override_rate.is_some() || fullscreen || refreshes > 1,
            forced: override_rate.is_some(),
        }
    }
}

struct LinkIvars {
    wake: EventLoopProxy<UserEvent>,
    callbacks: Cell<u64>,
}

define_class!(
    // SAFETY: NSObject has no subclass invariants; the target has no Drop
    // implementation and is used only on AppKit's main run loop.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = LinkIvars]
    struct LinkTarget;

    // SAFETY: NSObjectProtocol adds no callback signature requirements.
    unsafe impl NSObjectProtocol for LinkTarget {}

    impl LinkTarget {
        // SAFETY: NSNotificationCenter sends this selector a notification object.
        #[unsafe(method(screenParametersChanged:))]
        fn screen_parameters_changed(&self, _notification: &NSNotification) {
            let _ = self.ivars().wake.send_event(UserEvent::DisplayParametersChanged);
        }

        // SAFETY: CADisplayLink invokes this selector with one CADisplayLink
        // object. AppKit owns the callback lifetime until invalidate.
        #[unsafe(method(displayFrame:))]
        fn display_frame(&self, link: &CADisplayLink) {
            let target = link.targetTimestamp();
            let number = self.ivars().callbacks.get() + 1;
            self.ivars().callbacks.set(number);
            let _ = self.ivars().wake.send_event(UserEvent::DisplayTarget { target, callback: link.timestamp(), number });
        }
    }
);

impl LinkTarget {
    #[expect(
        unsafe_code,
        reason = "the NSObject initializer is the narrow AppKit callback owner bridge"
    )]
    fn new(wake: EventLoopProxy<UserEvent>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(LinkIvars {
            wake,
            callbacks: Cell::new(0),
        });
        // SAFETY: NSObject's initializer accepts this allocated subclass.
        unsafe { msg_send![super(this), init] }
    }
}

define_class!(
    // SAFETY: the observer carries a thread-safe event proxy and has no AppKit state.
    #[unsafe(super = NSObject)]
    #[thread_kind = AnyThread]
    #[ivars = EventLoopProxy<UserEvent>]
    struct ThermalObserver;

    impl ThermalObserver {
        // SAFETY: NSNotificationCenter supplies the notification to this selector.
        #[unsafe(method(thermalStateChanged:))]
        fn thermal_state_changed(&self, _notification: &NSNotification) {
            self.publish();
        }
    }
);

impl ThermalObserver {
    #[expect(
        unsafe_code,
        reason = "Foundation registration and NSObject initialization"
    )]
    fn start(wake: EventLoopProxy<UserEvent>) -> Retained<Self> {
        let observer = Self::alloc().set_ivars(wake);
        // SAFETY: the superclass initializer owns the allocated NSObject.
        let observer: Retained<Self> = unsafe { msg_send![super(observer), init] };
        // SAFETY: the selector accepts one notification and the owner unregisters before drop.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                &observer,
                sel!(thermalStateChanged:),
                Some(NSProcessInfoThermalStateDidChangeNotification),
                None,
            );
        }
        observer.publish();
        observer
    }

    fn publish(&self) {
        let _ = self
            .ivars()
            .send_event(UserEvent::ThermalState(thermal_state()));
    }
}

/// Read the Mac's current ProcessInfo thermal state.
#[must_use]
pub fn thermal_state() -> ThermalState {
    match NSProcessInfo::processInfo().thermalState() {
        NSProcessInfoThermalState::Nominal => ThermalState::Nominal,
        NSProcessInfoThermalState::Fair => ThermalState::Fair,
        NSProcessInfoThermalState::Serious => ThermalState::Serious,
        _ => ThermalState::Critical,
    }
}

/// A leased view can stop receiving callbacks when the display sleeps,
/// even if it received a few while hidden. Before its first submission,
/// allow one reconnection after a full second of visible silence.
#[derive(Default)]
pub(super) enum FirstSubmission {
    #[default]
    Off,
    Hidden,
    Visible {
        deadline: Duration,
        callbacks: u64,
    },
}

impl FirstSubmission {
    const GRACE: Duration = Duration::from_secs(1);

    pub(super) fn visibility(&mut self, visible: bool, now: Duration, callbacks: u64) {
        match (&*self, visible) {
            (Self::Hidden, true) => {
                *self = Self::Visible {
                    deadline: now + Self::GRACE,
                    callbacks,
                }
            }
            (Self::Visible { .. }, false) => *self = Self::Hidden,
            _ => {}
        }
    }

    fn poll(
        &mut self,
        now: Duration,
        count: u64,
        rearm: impl FnOnce() -> Result<(), String>,
    ) -> Result<Option<Duration>, String> {
        let Self::Visible {
            deadline,
            callbacks,
        } = self
        else {
            return Ok(None);
        };
        if *callbacks != count {
            *deadline = now + Self::GRACE;
            *callbacks = count;
        }
        if now < *deadline {
            return Ok(Some(*deadline));
        }
        *self = Self::Off;
        rearm()?;
        Ok(None)
    }
}

impl<G: super::WindowGame + 'static> super::App<G> {
    pub(super) fn panel_hz(&self) -> f32 {
        self.refresh_period.map_or(UNKNOWN_REFRESH_HZ, |period| {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "AppKit's requested rate is f32"
            )]
            let rate = (1.0 / period) as f32;
            rate
        })
    }

    /// Whether every second picture that this display shows is made up.
    pub(super) fn makes_pictures_up(&self) -> bool {
        self.asked.make_up && !self.asked.sixty && self.told.is_some_and(|window| window.makes_up)
    }

    /// The number of the picture that is drawn for the display link's call `number`, if one is. A
    /// picture that is made up is shown by the render worker, together with the drawn one after it.
    pub(super) fn drawn_refresh(&mut self, number: u64) -> Option<u64> {
        let due = self.pace.due_by(number, self.makes_pictures_up());
        (due > 0).then_some(self.display_tick + due)
    }

    /// The governor works from the display's own refresh, which the link no longer follows while
    /// pictures stay for two.
    pub(super) fn note_refresh(&mut self, seconds: f64) {
        if self.pace.refreshes == 1 {
            self.governor_display.interval =
                Duration::try_from_secs_f64(seconds).unwrap_or_default();
        }
    }

    /// Show each picture for this many refreshes, as the governor of the last one asks.
    pub(super) fn hold_pictures(&mut self, refreshes: u8) {
        if self.pace.refreshes != refreshes {
            self.pace.refreshes = refreshes;
            self.ask_for_rate();
        }
    }

    pub(super) fn refresh_monitor_period(&mut self) {
        let before = self.refresh_period;
        self.refresh_period = self
            .window
            .as_ref()
            .and_then(|window| window.current_monitor())
            .and_then(|monitor| monitor.refresh_rate_millihertz())
            .filter(|&rate| rate > 0)
            .map(|rate| 1000.0 / f64::from(rate));
        if self.refresh_period != before {
            // What another display could not hold says nothing about this one.
            self.pace.refreshes = 1;
            self.fitted_output.reset();
        }
        self.ask_for_rate();
    }

    pub(super) fn ask_for_rate(&mut self) {
        let rate = FrameRateRequest::resolve(
            self.panel_hz(),
            self.output_mode.fullscreen(),
            self.config
                .mac_frame_rate
                .or(self.asked.sixty.then_some(crate::MacFrameRate::Sixty)),
            if self.makes_pictures_up() {
                2
            } else {
                self.pace.refreshes
            },
        );
        if let Some(link) = &self.display_link {
            // The display has to keep its own rate to show what is made up in between.
            let preferred = if self.makes_pictures_up() {
                self.panel_hz()
            } else {
                rate.preferred
            };
            link.set_rate(FrameRateRequest { preferred, ..rate });
        }
        self.frame_rate = Some(rate);
    }

    pub(super) fn check_first_submission(
        &mut self,
        now: Duration,
    ) -> Result<Option<Duration>, String> {
        if self.presented == 0
            && self.placement.unattended().is_some()
            && let (Some(link), Some(window)) = (&mut self.display_link, &self.window)
        {
            // Include callbacks already queued on AppKit's main loop, even
            // when winit has yet to deliver the matching DisplayTarget.
            let count = link.target.ivars().callbacks.get();
            return self
                .first_submission
                .poll(now, count, || link.rearm(window));
        }
        Ok(None)
    }
}

/// One display link tied to the actual NSView selected by winit. Retaining the
/// target and link together ensures the callback cannot outlive its event sink.
pub(super) struct ViewDisplayLink {
    link: Retained<CADisplayLink>,
    target: Retained<LinkTarget>,
    observes_display: bool,
    thermal: Retained<ThermalObserver>,
}

impl ViewDisplayLink {
    #[expect(
        unsafe_code,
        reason = "register a display callback on AppKit's main loop"
    )]
    fn connect(window: &Window, target: &LinkTarget) -> Result<Retained<CADisplayLink>, String> {
        let view = super::display::window_view(window)?;
        // SAFETY: the live NSView owns the selector and the retained target
        // accepts one CADisplayLink argument on the main thread.
        let link: Retained<CADisplayLink> = unsafe {
            msg_send![&*view, displayLinkWithTarget: target, selector: sel!(displayFrame:)]
        };
        // SAFETY: window_view requires the main thread, as does removal.
        unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
        Ok(link)
    }

    fn rearm(&mut self, window: &Window) -> Result<(), String> {
        let link = Self::connect(window, &self.target)?;
        link.setPreferredFrameRateRange(self.link.preferredFrameRateRange());
        self.link.invalidate();
        self.link = link;
        Ok(())
    }

    #[expect(
        unsafe_code,
        reason = "register the display notification observer on the main thread"
    )]
    pub(super) fn start(
        window: &Window,
        wake: EventLoopProxy<UserEvent>,
        observes_display: bool,
        rate: FrameRateRequest,
    ) -> Result<Self, String> {
        let mtm = MainThreadMarker::new().ok_or("display link must start on AppKit main thread")?;
        let target = LinkTarget::new(wake.clone(), mtm);
        let link = Self::connect(window, &target)?;
        let thermal = ThermalObserver::start(wake);
        if observes_display {
            // SAFETY: AppKit posts this notification on the main thread. The
            // retained target implements the selector and unregisters in Drop.
            unsafe {
                NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                    &target,
                    sel!(screenParametersChanged:),
                    Some(NSApplicationDidChangeScreenParametersNotification),
                    None,
                );
            }
        }
        let owner = Self {
            link,
            target,
            observes_display,
            thermal,
        };
        owner.set_rate(rate);
        Ok(owner)
    }

    fn set_rate(&self, rate: FrameRateRequest) {
        let range = CAFrameRateRange {
            minimum: if rate.fixed {
                rate.preferred
            } else {
                rate.preferred.min(60.0)
            },
            maximum: rate.preferred,
            preferred: rate.preferred,
        };
        let previous = self.link.preferredFrameRateRange();
        if previous.minimum.to_bits() != range.minimum.to_bits()
            || previous.maximum.to_bits() != range.maximum.to_bits()
            || previous.preferred.to_bits() != range.preferred.to_bits()
        {
            self.link.setPreferredFrameRateRange(range);
        }
    }
}

impl Drop for ViewDisplayLink {
    #[expect(
        unsafe_code,
        reason = "the main-thread display link unregisters its notification target"
    )]
    fn drop(&mut self) {
        self.link.invalidate();
        // SAFETY: this object is the registered thermal observer.
        unsafe { NSNotificationCenter::defaultCenter().removeObserver(&self.thermal) };
        if self.observes_display {
            // SAFETY: This is the retained observer registered during start.
            unsafe { NSNotificationCenter::defaultCenter().removeObserver(&self.target) };
        }
    }
}

/// Stable OS window number for joining this process to Instruments surface rows.
#[expect(
    unsafe_code,
    reason = "the live winit NSView owns its AppKit window; only its numeric windowNumber is read"
)]
pub(super) fn window_number(window: &Window) -> Result<isize, String> {
    let handle = window.window_handle().map_err(|e| e.to_string())?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return Err("window has no AppKit view".to_owned());
    };
    // SAFETY: winit retains the NSView and attached NSWindow throughout this call.
    let view = unsafe { &*handle.ns_view.as_ptr().cast::<AnyObject>() };
    // SAFETY: NSView's window selector returns its owning live NSWindow.
    let native: Option<Retained<AnyObject>> = unsafe { msg_send![view, window] };
    let native = native.ok_or("view has no AppKit window")?;
    // SAFETY: windowNumber is an NSInteger-returning selector on NSWindow.
    Ok(unsafe { msg_send![&*native, windowNumber] })
}

#[cfg(test)]
mod tests {
    use super::{Duration, FirstSubmission, FrameRateRequest, Pace};
    use crate::MacFrameRate::{Full, Sixty};

    #[test]
    fn every_second_refresh_is_left_to_a_picture_that_is_made_up() {
        let mut pace = Pace::default();
        let mut due = |making_up, numbers: &[u64]| -> Vec<u64> {
            let calls = numbers.iter();
            calls
                .map(|&number| pace.due_by(number, making_up))
                .collect()
        };
        assert_eq!(
            due(false, &[1, 2, 3, 5]),
            [1, 1, 1, 2],
            "a call that never came"
        );
        // Turning it on and off again leaves no hole in the count.
        assert_eq!(due(true, &[6, 7, 8, 9, 13]), [0, 1, 0, 1, 2]);
        assert_eq!(due(false, &[14, 15]), [1, 1]);
        assert_eq!(due(false, &[1, 2]), [1, 1], "another link");
    }

    #[test]
    fn a_display_is_asked_for_its_own_rate_and_no_more() {
        let asked = |panel, fullscreen, rate, refreshes| {
            let request = FrameRateRequest::resolve(panel, fullscreen, rate, refreshes);
            (request.preferred, request.fixed)
        };
        assert_eq!(asked(120.0, true, None, 1), (120.0, true), "full screen");
        assert_eq!(asked(120.0, false, None, 1), (120.0, false), "a window");
        for rate in [None, Some(Full), Some(Sixty)] {
            for fullscreen in [false, true] {
                assert_eq!(asked(60.0, fullscreen, rate, 1).0, 60.0, "{rate:?}");
                assert_eq!(asked(50.0, fullscreen, rate, 1).0, 50.0, "{rate:?}");
            }
        }
        assert_eq!(asked(120.0, true, Some(Sixty), 1), (60.0, true));
        // Every second refresh of a display that cannot be kept up with.
        assert_eq!(asked(120.0, true, None, 2), (60.0, true));
        assert_eq!(asked(120.0, false, None, 2), (60.0, true));
    }

    #[test]
    fn a_leased_view_gets_one_check_after_it_stays_visible() {
        let at = Duration::from_secs;
        let unexpected = || -> Result<(), String> {
            panic!("a hidden, healthy or ordinary view must not retry")
        };
        let mut ordinary = FirstSubmission::default();
        ordinary.visibility(true, at(1), 0);
        assert_eq!(ordinary.poll(at(9), 0, unexpected).unwrap(), None);

        for hidden_callbacks in [0, 2] {
            let mut leased = FirstSubmission::Hidden;
            assert_eq!(leased.poll(at(7), 0, unexpected).unwrap(), None);
            leased.visibility(true, at(8), 0);
            assert_eq!(leased.poll(at(8), 0, unexpected).unwrap(), Some(at(9)));
            leased.visibility(false, at(8), 0);
            assert_eq!(
                leased.poll(at(9), hidden_callbacks, unexpected).unwrap(),
                None
            );
            leased.visibility(true, at(10), hidden_callbacks);
            leased.visibility(true, at(11), hidden_callbacks);
            let mut attempts = 0;
            let result = leased.poll(at(11), hidden_callbacks, || {
                attempts += 1;
                Ok(())
            });
            assert_eq!(result.unwrap(), None);
            assert_eq!(attempts, 1);
            leased.visibility(false, at(12), hidden_callbacks);
            leased.visibility(true, at(14), hidden_callbacks);
            assert_eq!(
                leased.poll(at(20), hidden_callbacks, unexpected).unwrap(),
                None
            );
        }

        let mut active = FirstSubmission::Hidden;
        active.visibility(true, at(1), 2);
        // A callback queued at the deadline must win over the timer.
        assert_eq!(active.poll(at(2), 3, unexpected).unwrap(), Some(at(3)));
        assert_eq!(active.poll(at(3), 4, unexpected).unwrap(), Some(at(4)));
    }
}
