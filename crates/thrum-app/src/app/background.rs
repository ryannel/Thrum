//! An unattended window is still a normal Metal surface, but never uses the focus or
//! fullscreen paths. Placement and observations use AppKit's point coordinates.

use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained, sel};
use objc2_app_kit::{
    NSApplication, NSNormalWindowLevel, NSScreen, NSWindow, NSWindowCollectionBehavior,
    NSWindowDidBecomeKeyNotification, NSWindowDidChangeOcclusionStateNotification,
    NSWindowDidResignKeyNotification, NSWindowOcclusionState, NSWindowOrderingMode,
};
use objc2_foundation::{
    MainThreadMarker, NSNotification, NSNotificationCenter, NSNumber, NSObject, NSPoint, NSRect,
    NSSize, ns_string,
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    fs::{File, OpenOptions},
    io::Write as _,
    time::{Duration, Instant},
};
use winit::{dpi::Size, window::Window};

#[derive(Default)]
pub(super) struct LaunchOptions {
    pub(super) unattended: bool,
    pub(super) built_in: bool,
    pub(super) show_controls: bool,
    pub(super) frames: Option<String>,
    pub(super) report: Option<String>,
    pub(super) params: Option<std::path::PathBuf>,
    selector: Option<std::ffi::OsString>,
    role: Option<String>,
    lease_display: Option<u32>,
    sitting: Option<String>,
    journal: Option<std::path::PathBuf>,
}

impl LaunchOptions {
    pub(super) fn from_vars(
        frames_variable: &str,
        vars: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
    ) -> Self {
        let mut options = Self::default();
        let mut background = None;
        let mut role = None;
        for (key, value) in vars {
            match key.to_str() {
                Some("THRUM_BACKGROUND") => background = value.into_string().ok(),
                Some("ORCHESTRATE_ROLE") => role = value.into_string().ok(),
                Some("THRUM_REQUIRE_BUILTIN_DISPLAY") => options.built_in = value == "1",
                Some("THRUM_BACKGROUND_CONTROLS") => options.show_controls = value == "1",
                Some("THRUM_DISPLAY") => options.selector = Some(value),
                Some("THRUM_VIRTUAL_DISPLAY_ID") => {
                    options.lease_display = value.to_str().and_then(|id| id.parse().ok());
                }
                Some("THRUM_PANEL_SITTING") => options.sitting = value.into_string().ok(),
                Some("THRUM_WINDOW_REPORT") => options.journal = Some(value.into()),
                Some("THRUM_PARAMS") => options.params = Some(value.into()),
                Some(super::REPORT_VARIABLE) => options.report = value.into_string().ok(),
                Some(key) if key == frames_variable => options.frames = value.into_string().ok(),
                _ => {}
            }
        }
        options.role = role.filter(|role| thrum_panel_policy::is_role(Some(role)));
        options.unattended = requested_by(background.as_deref(), options.role.as_deref())
            && !(options.role.is_some() && options.built_in);
        options
    }

    pub(super) fn admit(&self) -> Result<(), &'static str> {
        self.panel_decision(thrum_panel_policy::live)
    }

    fn panel_decision(&self, live: impl FnOnce(Option<&str>) -> bool) -> Result<(), &'static str> {
        if self.role.is_none() {
            return Ok(());
        }
        if !self.unattended {
            return if live(self.sitting.as_deref()) {
                Ok(())
            } else {
                Err(thrum_panel_policy::SITTING_REQUIRED)
            };
        }
        if self.lease_display.is_some()
            && self
                .selector
                .as_ref()
                .and_then(|value| value.to_str())
                .is_some_and(|text| matches!(split_selector(text), Ok((SHARED_DISPLAY, Some(_)))))
        {
            Ok(())
        } else {
            Err(LEASE_REQUIRED)
        }
    }
}

const LEASE_REQUIRED: &str = "An unattended window needs a leased run area from scripts/background_launch.py. For a run that needs no window, use an off-screen route (MCP offscreen or thrum shot).";

fn requested_by(background: Option<&str>, role: Option<&str>) -> bool {
    if thrum_panel_policy::is_role(role) {
        background != Some("0")
    } else {
        background == Some("1")
    }
}

#[derive(Default)]
pub(super) enum Placement {
    #[default]
    Interactive,
    PhysicalPanel,
    Background(Background),
}

impl Placement {
    pub(super) fn unattended(&self) -> Option<&Background> {
        match self {
            Self::Background(placement) => Some(placement),
            _ => None,
        }
    }

    pub(super) fn resolve(options: &LaunchOptions) -> Result<Self, String> {
        if options.unattended {
            Background::resolve(options).map(Self::Background)
        } else if options.built_in {
            Ok(Self::PhysicalPanel)
        } else {
            Ok(Self::Interactive)
        }
    }
}

struct Screen {
    id: u32,
    name: String,
    frame: NSRect,
    visible: NSRect,
    scale: f64,
}

fn display_id(screen: &NSScreen) -> Result<u32, String> {
    screen
        .deviceDescription()
        .objectForKey(ns_string!("NSScreenNumber"))
        .and_then(|value| value.downcast::<NSNumber>().ok())
        .map(|number| number.as_u32())
        .ok_or_else(|| "AppKit did not report a display ID".into())
}

#[link(name = "CoreGraphics", kind = "framework")]
#[expect(
    unsafe_code,
    reason = "CoreGraphics verifies the physical display identifier"
)]
unsafe extern "C" {
    fn CGDisplayIsBuiltin(display: u32) -> u32;
}

#[expect(
    unsafe_code,
    reason = "CoreGraphics receives a value-only window-server display ID"
)]
fn built_in(id: u32) -> bool {
    // SAFETY: this CoreGraphics query accepts a numeric display ID with no pointer arguments.
    unsafe { CGDisplayIsBuiltin(id) != 0 }
}

pub(super) fn place_on_built_in(window: &Window) -> Result<(), String> {
    let mtm =
        MainThreadMarker::new().ok_or("physical display selection needs the AppKit main thread")?;
    let screen = NSScreen::screens(mtm)
        .iter()
        .find(|screen| display_id(screen).is_ok_and(built_in))
        .ok_or("the attended built-in display is not active")?;
    let native = super::display::window_view(window)?
        .window()
        .ok_or("missing native window")?;
    native.setFrame_display(
        place(screen.visibleFrame(), native.frame().size, None),
        false,
    );
    verify_built_in(window)
}

pub(super) fn verify_built_in(window: &Window) -> Result<(), String> {
    let native = super::display::window_view(window)?
        .window()
        .ok_or("missing native window")?;
    let screen = native
        .screen()
        .ok_or("the attended window has no display")?;
    let id = display_id(&screen)?;
    if !built_in(id) {
        return Err(format!(
            "attended window is on display {id} ({}), not the built-in panel",
            screen.localizedName()
        ));
    }
    Ok(())
}

fn choose(screens: &[Screen], selector: Option<&str>) -> Result<usize, String> {
    let index = match selector {
        None => (!screens.is_empty()).then_some(0),
        Some(text) if text.parse::<isize>().is_ok() => text
            .parse::<usize>()
            .ok()
            .and_then(|i| i.checked_sub(1))
            .filter(|&i| i < screens.len()),
        Some(name) => {
            let mut matching = screens.iter().enumerate().filter(|(_, s)| s.name == name);
            matching
                .next()
                .filter(|_| matching.next().is_none())
                .map(|(i, _)| i)
        }
    };
    index.ok_or_else(|| {
        let choices = screens.iter().enumerate()
            .map(|(i, s)| format!("{}: {} (ID {})", i + 1, s.name, s.id))
            .collect::<Vec<_>>().join(", ");
        format!("THRUM_DISPLAY {selector:?} is unknown, ambiguous or out of range. Available displays: {choices}")
    })
}

/// The shared virtual display's name. A lease's `THRUM_DISPLAY` names it with one run area.
const SHARED_DISPLAY: &str = "Thrum Shared Display";
const AREA_MARK: &str = "#area=";

/// One run area of a display: its number and its rectangle in points, `[x, y, width, height]`
/// from the display's top-left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    number: u32,
    rect: [f64; 4],
}

/// Split a `THRUM_DISPLAY` value into its display selector and any run area it carries.
fn split_selector(text: &str) -> Result<(&str, Option<Area>), String> {
    let Some((name, area)) = text.rsplit_once(AREA_MARK) else {
        return Ok((text, None));
    };
    let malformed = || format!("THRUM_DISPLAY {text:?} carries a malformed run area");
    let (number, rect) = area.split_once(':').ok_or_else(malformed)?;
    let number = number.parse::<u32>().map_err(|_| malformed())?;
    let values = rect
        .split(',')
        .map(|value| value.parse::<f64>().map_err(|_| malformed()))
        .collect::<Result<Vec<_>, _>>()?;
    let rect: [f64; 4] = values.try_into().map_err(|_| malformed())?;
    if rect[2] <= 0.0 || rect[3] <= 0.0 {
        return Err(malformed());
    }
    Ok((name, Some(Area { number, rect })))
}

/// A window on the shared display needs its lease's run area, which a name or index alone lacks.
fn missing_area(screen: &Screen, selector: Option<&str>) -> Option<String> {
    (screen.name == SHARED_DISPLAY).then(|| {
        format!(
            "THRUM_DISPLAY {:?} selects the {SHARED_DISPLAY} without a run area. A run on the shared \
             display holds one area: lease it through scripts/background_launch.py, which sets \
             THRUM_DISPLAY to the display's name with its area",
            selector.unwrap_or_default()
        )
    })
}

/// The run area in AppKit coordinates, less any part the menu bar or Dock covers.
fn area_frame(frame: NSRect, visible: NSRect, area: Area) -> Result<NSRect, String> {
    let [x, y, width, height] = area.rect;
    if x < 0.0 || y < 0.0 || x + width > frame.size.width || y + height > frame.size.height {
        return Err(format!(
            "run area {} {:?} lies outside its display ({} x {} points)",
            area.number, area.rect, frame.size.width, frame.size.height
        ));
    }
    let left = (frame.origin.x + x).max(visible.origin.x);
    let right = (frame.origin.x + x + width).min(visible.origin.x + visible.size.width);
    // AppKit's y axis points up from the display's bottom edge.
    let top = (frame.origin.y + frame.size.height - y).min(visible.origin.y + visible.size.height);
    let bottom = (frame.origin.y + frame.size.height - y - height).max(visible.origin.y);
    if right <= left || top <= bottom {
        return Err(format!(
            "run area {} has no visible part on its display",
            area.number
        ));
    }
    Ok(NSRect::new(
        NSPoint::new(left, bottom),
        NSSize::new(right - left, top - bottom),
    ))
}

fn place(visible: NSRect, size: NSSize, offset: Option<[i32; 2]>) -> NSRect {
    let spare = [
        (visible.size.width - size.width).max(0.0),
        (visible.size.height - size.height).max(0.0),
    ];
    let [x, y] = offset.map_or(spare.map(|s| s / 2.0), |[x, y]| {
        [f64::from(x), f64::from(y)]
    });
    NSRect::new(
        NSPoint::new(
            visible.origin.x + x.clamp(0.0, spare[0]),
            visible.origin.y + spare[1] - y.clamp(0.0, spare[1]),
        ),
        size,
    )
}

fn rect(value: NSRect) -> [f64; 4] {
    [
        value.origin.x,
        value.origin.y,
        value.size.width,
        value.size.height,
    ]
}

fn receipt(window: &NSWindow, event: &str) -> Value {
    let app = NSApplication::sharedApplication(MainThreadMarker::from(window));
    let screen = window.screen();
    json!({
        "event": event, "pid": std::process::id(),
        "time": objc2_quartz_core::CACurrentMediaTime(), "number": window.windowNumber(),
        "display": screen.as_deref().and_then(|s| display_id(s).ok()),
        "screen": screen.as_ref().map(|s| rect(s.frame())), "frame": rect(window.frame()),
        "visible": window.occlusionState().contains(NSWindowOcclusionState::Visible),
        "ordered": window.isVisible(), "key": window.isKeyWindow(),
        "active": app.isActive(), "policy": app.activationPolicy().0, "level": window.level(),
    })
}

define_class!(
    // SAFETY: NSObject has no subclass invariants. AppKit posts on the main thread.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<(File, Option<String>)>]
    struct WindowJournal;

    impl WindowJournal {
        // SAFETY: NSNotificationCenter supplies a notification to the registered selector.
        #[unsafe(method(windowChanged:))]
        #[expect(unsafe_code, reason = "AppKit exports static notification names")]
        fn changed(&self, note: &NSNotification) {
            let Some(window) = note.object().and_then(|object| object.downcast::<NSWindow>().ok())
            else { return };
            let name = note.name();
            // SAFETY: these names are immutable AppKit constants.
            let event = unsafe {
                if &*name == NSWindowDidBecomeKeyNotification { "became_key" }
                else if &*name == NSWindowDidResignKeyNotification { "resigned_key" }
                else { "occlusion" }
            };
            self.record(&receipt(&window, event));
        }
    }
);

impl WindowJournal {
    fn record(&self, row: &Value) {
        let (file, error) = &mut *self.ivars().borrow_mut();
        if error.is_none()
            && let Err(failure) = writeln!(file, "{row}")
        {
            *error = Some(format!("window journal: {failure}"));
        }
    }

    #[expect(
        unsafe_code,
        reason = "AppKit selector registration and NSObject initialization"
    )]
    fn start(mtm: MainThreadMarker, file: File) -> Retained<Self> {
        let observer = Self::alloc(mtm).set_ivars(RefCell::new((file, None)));
        // SAFETY: NSObject initializes the subclass. Drop unregisters the observer while live.
        let observer: Retained<Self> = unsafe { msg_send![super(observer), init] };
        // SAFETY: the registered selector takes exactly one NSNotification argument.
        unsafe {
            for name in [
                NSWindowDidBecomeKeyNotification,
                NSWindowDidResignKeyNotification,
                NSWindowDidChangeOcclusionStateNotification,
            ] {
                NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                    &observer,
                    sel!(windowChanged:),
                    Some(name),
                    None,
                );
            }
        }
        observer
    }
}

impl Drop for WindowJournal {
    #[expect(
        unsafe_code,
        reason = "unregister the live observer on the main thread"
    )]
    fn drop(&mut self) {
        // SAFETY: the registered main-thread observer is still live.
        unsafe { NSNotificationCenter::defaultCenter().removeObserver(self) };
    }
}

#[derive(Clone, Copy)]
enum Admission {
    Idle,
    AwaitingRunLoop,
    OrderedAt(Instant),
}

pub(super) struct Background {
    pub(super) show_controls: bool,
    screen: Screen,
    journal: Option<Retained<WindowJournal>>,
    admission: Cell<Admission>,
}

impl Background {
    fn resolve(options: &LaunchOptions) -> Result<Self, String> {
        let mtm =
            MainThreadMarker::new().ok_or("display selection requires the AppKit main thread")?;
        let mut screens = NSScreen::screens(mtm)
            .iter()
            .map(|screen| {
                Ok(Screen {
                    id: display_id(&screen)?,
                    name: screen.localizedName().to_string(),
                    frame: screen.frame(),
                    visible: screen.visibleFrame(),
                    scale: screen.backingScaleFactor(),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let selector = options
            .selector
            .as_ref()
            .map(|value| {
                value
                    .to_str()
                    .ok_or("THRUM_DISPLAY must be a display name or index in Unicode")
            })
            .transpose()?;
        let (selector, area) = match selector {
            Some(text) => {
                let (selector, area) = split_selector(text)?;
                (Some(selector), area)
            }
            None => (None, None),
        };
        let index = if options.built_in && selector.is_none() {
            screens
                .iter()
                .position(|screen| built_in(screen.id))
                .ok_or("the required built-in display is not active")?
        } else {
            choose(&screens, selector)?
        };
        if options.built_in && !built_in(screens[index].id) {
            return Err("THRUM_DISPLAY does not select the required built-in display".into());
        }
        let mut screen = screens.swap_remove(index);
        if options.role.is_some()
            && (Some(screen.id) != options.lease_display || built_in(screen.id))
        {
            return Err(LEASE_REQUIRED.into());
        }
        match area {
            Some(area) => screen.visible = area_frame(screen.frame, screen.visible, area)?,
            None => {
                if let Some(error) = missing_area(&screen, selector) {
                    return Err(error);
                }
            }
        }
        let journal = options
            .journal
            .as_ref()
            .map(|path| {
                OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .map(|file| WindowJournal::start(mtm, file))
                    .map_err(|error| format!("window journal: {error}"))
            })
            .transpose()?;
        Ok(Self {
            show_controls: options.show_controls,
            screen,
            journal,
            admission: Cell::new(Admission::Idle),
        })
    }

    #[expect(
        clippy::print_stderr,
        reason = "report the selected native display for an unattended launch"
    )]
    pub(super) fn show(
        &self,
        window: &Window,
        size: Option<Size>,
        offset: Option<[i32; 2]>,
        fit: bool,
        wants_focus: bool,
        wants_top: bool,
    ) -> Result<(), String> {
        let native = super::display::window_view(window)?
            .window()
            .ok_or("missing native window")?;
        let mut size = size.map_or_else(
            || native.frame().size,
            |size| {
                let logical = size.to_logical::<f64>(self.screen.scale);
                native
                    .frameRectForContentRect(NSRect::new(
                        NSPoint::ZERO,
                        NSSize::new(logical.width, logical.height),
                    ))
                    .size
            },
        );
        if fit {
            size.width = size.width.min(self.screen.visible.size.width);
            size.height = size.height.min(self.screen.visible.size.height);
        }
        let frame = place(self.screen.visible, size, offset);
        native.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenNone);
        native.setFrame_display(frame, false);
        native.setLevel(NSNormalWindowLevel);
        native.setIgnoresMouseEvents(true);
        native.orderWindow_relativeTo(NSWindowOrderingMode::Below, 0);
        if self.journal.is_some() {
            self.admission.set(Admission::AwaitingRunLoop);
        }
        let mut row = receipt(&native, "game");
        row["selected_screen"] = json!(rect(self.screen.frame));
        row["wants_focus"] = json!(wants_focus);
        row["wants_top"] = json!(wants_top);
        if let Some(journal) = &self.journal {
            journal.record(&row);
            if let Some(error) = &journal.ivars().borrow().1 {
                return Err(error.clone());
            }
        }
        if row["display"].as_u64() != Some(u64::from(self.screen.id)) {
            return Err(format!(
                "requested display {} ({}), but AppKit reported {row}",
                self.screen.name, self.screen.id
            ));
        }
        eprintln!("THRUM_WINDOW_DISPLAY={}", self.screen.id);
        Ok(())
    }

    pub(super) fn panel_bounds(&self) -> [f64; 4] {
        rect(self.screen.visible)
    }

    pub(super) fn record_panel(&self, number: isize) -> Result<(), String> {
        if let Some(journal) = &self.journal {
            let app = NSApplication::sharedApplication(MainThreadMarker::from(&**journal));
            let panel = app
                .windowWithWindowNumber(number)
                .ok_or("missing controls panel")?;
            journal.record(&receipt(&panel, "controls"));
            if let Some(error) = &journal.ivars().borrow().1 {
                return Err(error.clone());
            }
        }
        Ok(())
    }

    // Report ordered-window admission on the main loop, not from a drawable callback.
    pub(super) fn settled(&self, window: &Window) -> Result<Option<Instant>, String> {
        match self.admission.get() {
            Admission::Idle => return Ok(None),
            Admission::AwaitingRunLoop => {
                // AppKit flushes the window-server order after returning from
                // synchronous renderer preparation to the main run loop.
                let at = Instant::now() + Duration::from_millis(250);
                self.admission.set(Admission::OrderedAt(at));
                return Ok(Some(at));
            }
            Admission::OrderedAt(at) if Instant::now() < at => return Ok(Some(at)),
            Admission::OrderedAt(_) => self.admission.set(Admission::Idle),
        }
        if let Some(journal) = &self.journal {
            let native = super::display::window_view(window)?
                .window()
                .ok_or("missing native window")?;
            journal.record(&receipt(&native, "settled"));
            if let Some(error) = &journal.ivars().borrow().1 {
                return Err(error.clone());
            }
        }
        Ok(None)
    }

    fn record_frame(&self, window: &Window) -> Result<(), String> {
        if let Some(journal) = &self.journal {
            let native = super::display::window_view(window)?
                .window()
                .ok_or("missing native window")?;
            journal.record(&receipt(&native, "first_submission"));
            if let Some(error) = &journal.ivars().borrow().1 {
                return Err(error.clone());
            }
        }
        Ok(())
    }
}

impl<G: super::WindowGame + 'static> super::App<G> {
    pub(super) fn report_background_submission(&self) -> Result<(), String> {
        if let (1, Some(placement), Some(window)) =
            (self.presented, self.placement.unattended(), &self.window)
        {
            placement.record_frame(window)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_decision_preserves_owner_launches_and_checks_role_routes() {
        let options = |vars: &[(&str, &str)]| {
            LaunchOptions::from_vars(
                "THRUM_FRAMES",
                vars.iter()
                    .map(|(key, value)| ((*key).into(), (*value).into())),
            )
        };
        let build = ("ORCHESTRATE_ROLE", "build");
        let attended = ("THRUM_BACKGROUND", "0");
        let panel = ("THRUM_REQUIRE_BUILTIN_DISPLAY", "1");
        let lease = ("THRUM_VIRTUAL_DISPLAY_ID", "7");
        for input in [vec![], vec![attended]] {
            let options = options(&input);
            assert!(!options.unattended);
            assert_eq!(
                options.panel_decision(|_| panic!("owner looked up a sitting")),
                Ok(())
            );
        }
        for selector in [None, Some("2"), Some("Other Display")] {
            let mut vars = vec![build, lease];
            if let Some(selector) = selector {
                vars.push(("THRUM_DISPLAY", selector));
            }
            assert_eq!(
                options(&vars).panel_decision(|_| false),
                Err(LEASE_REQUIRED)
            );
        }
        assert_eq!(
            options(&[
                build,
                lease,
                ("THRUM_DISPLAY", "Thrum Shared Display#area=1:0,0,1728,1117")
            ])
            .panel_decision(|_| panic!("lease looked up a sitting")),
            Ok(())
        );
        for mode in [attended, panel] {
            for reference in [
                None,
                Some("stale"),
                Some("made-up"),
                Some("owner-gone"),
                Some("live"),
            ] {
                let mut input = vec![build, mode];
                if let Some(reference) = reference {
                    input.push(("THRUM_PANEL_SITTING", reference));
                }
                let options = options(&input);
                assert!(!options.unattended);
                let result = options.panel_decision(|value| value == Some("live"));
                assert_eq!(
                    result,
                    if reference == Some("live") {
                        Ok(())
                    } else {
                        Err(thrum_panel_policy::SITTING_REQUIRED)
                    }
                );
            }
        }
    }

    #[test]
    fn automation_defaults_leave_ordinary_owner_launches_interactive() {
        assert!(!requested_by(None, None));
        assert!(requested_by(None, Some("build")));
        assert!(requested_by(None, Some("review")));
        assert!(!requested_by(Some("0"), Some("build")));
        assert!(requested_by(Some("1"), None));
    }

    #[test]
    fn exact_names_and_indices_use_appkit_screen_order() {
        let primary = NSRect::new(NSPoint::ZERO, NSSize::new(1920.0, 1000.0));
        let secondary = NSRect::new(NSPoint::new(-1440.0, 160.0), NSSize::new(1440.0, 850.0));
        let mut screens = [
            Screen {
                id: 11,
                name: "Primary".into(),
                frame: primary,
                visible: primary,
                scale: 2.0,
            },
            Screen {
                id: 22,
                name: "Extended".into(),
                frame: secondary,
                visible: secondary,
                scale: 1.0,
            },
        ];
        assert_eq!(choose(&screens, None), Ok(0));
        assert_eq!(
            choose(&screens, Some("2")),
            choose(&screens, Some("Extended"))
        );
        assert_eq!(choose(&screens, Some("Extended")), Ok(1));
        let screen = &screens[1];
        let size = winit::dpi::PhysicalSize::new(640, 360).to_logical::<f64>(screen.scale);
        let bounds = place(
            screen.frame,
            NSSize::new(size.width, size.height),
            Some([32, 24]),
        );
        assert_eq!(rect(bounds), [-1408.0, 626.0, 640.0, 360.0]);
        for selector in ["0", "3", "-1", "unknown", "extended"] {
            let error = choose(&screens, Some(selector)).unwrap_err();
            assert!(error.contains("1: Primary (ID 11), 2: Extended (ID 22)"));
        }
        screens[1].name = "Primary".into();
        assert!(
            choose(&screens, Some("Primary"))
                .unwrap_err()
                .contains("ambiguous")
        );
    }

    #[test]
    fn a_run_area_rides_in_the_selector_and_bounds_placement() {
        let value = "Thrum Shared Display#area=2:1728,0,1728,1117";
        let (name, area) = split_selector(value).unwrap();
        assert_eq!(name, SHARED_DISPLAY);
        let area = area.unwrap();
        assert_eq!(area.number, 2);
        assert_eq!(area.rect, [1728.0, 0.0, 1728.0, 1117.0]);
        assert_eq!(split_selector("Extended").unwrap(), ("Extended", None));
        assert_eq!(split_selector("2").unwrap(), ("2", None));
        for malformed in [
            "Thrum Shared Display#area=",
            "Thrum Shared Display#area=x:0,0,1,1",
            "Thrum Shared Display#area=1:0,0,1",
            "Thrum Shared Display#area=1:0,0,0,10",
        ] {
            assert!(split_selector(malformed).unwrap_err().contains("malformed"));
        }
        // The shared display sits right of a primary display; a menu bar covers its top 37 points.
        let frame = NSRect::new(NSPoint::new(1920.0, -1234.0), NSSize::new(3456.0, 2234.0));
        let visible = NSRect::new(NSPoint::new(1920.0, -1234.0), NSSize::new(3456.0, 2197.0));
        let top_right = area_frame(frame, visible, area).unwrap();
        assert_eq!(rect(top_right), [3648.0, -117.0, 1728.0, 1080.0]);
        let bottom_left = Area {
            number: 3,
            rect: [0.0, 1117.0, 1728.0, 1117.0],
        };
        assert_eq!(
            rect(area_frame(frame, visible, bottom_left).unwrap()),
            [1920.0, -1234.0, 1728.0, 1117.0]
        );
        // A top-row window stays in its area: placement never crosses into the area below.
        let window = place(top_right, NSSize::new(1280.0, 720.0), Some([32, 24]));
        let [x, y, w, h] = rect(window);
        assert!(x >= 3648.0 && x + w <= 3648.0 + 1728.0 && y >= -117.0 && y + h <= 963.0);
        let outside = Area {
            number: 5,
            rect: [3000.0, 0.0, 1728.0, 1117.0],
        };
        assert!(
            area_frame(frame, visible, outside)
                .unwrap_err()
                .contains("outside")
        );
    }

    #[test]
    fn the_shared_display_without_an_area_is_refused_by_name_and_by_index() {
        let frame = NSRect::new(NSPoint::ZERO, NSSize::new(3456.0, 2234.0));
        let screens = [Screen {
            id: 7,
            name: SHARED_DISPLAY.into(),
            frame,
            visible: frame,
            scale: 2.0,
        }];
        for selector in [SHARED_DISPLAY, "1"] {
            let (name, area) = split_selector(selector).unwrap();
            assert_eq!(area, None);
            let index = choose(&screens, Some(name)).unwrap();
            let error = missing_area(&screens[index], Some(name)).unwrap();
            assert!(error.contains("without a run area"), "{error}");
        }
        assert!(missing_area(&screens[0], None).is_some());
    }
}
