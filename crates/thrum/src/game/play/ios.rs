use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

use thrum_app::{
    GameError, Gpu, KeyCode, OutputMetrics,
    ios::{MobileControls, MobileGame, MobileHost, MobileOptions, MobilePrepared, SceneRequest},
};

use super::{
    Game,
    hosted::{DeviceEvent, Hosted, SharedInput, Source, World},
};
use crate::{Error, Result};

#[derive(Default)]
struct IosLaunchOptions {
    scene: Option<String>,
    entry_out: Option<PathBuf>,
    entry_in: Option<PathBuf>,
    reload_handoff: Option<PathBuf>,
    dev_link: Option<String>,
    witness_path: Option<PathBuf>,
    script_path: Option<PathBuf>,
    warning_out: Option<PathBuf>,
    log: Option<String>,
    /// An invite link, invite code or match ticket the app opens at launch.
    #[cfg(feature = "multiplayer")]
    join: Option<String>,
    #[cfg(feature = "sound")]
    sound_tap: Option<PathBuf>,
    #[cfg(feature = "sound")]
    sound_tap_seconds: Option<usize>,
}

impl IosLaunchOptions {
    fn from_args() -> Self {
        let mut options = Self::default();
        let mut args = std::env::args_os().skip(1);
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--thrum-scene") => {
                    options.scene = args.next().and_then(|v| v.into_string().ok());
                }
                Some("--thrum-entry-out") => {
                    options.entry_out = args.next().map(PathBuf::from);
                }
                Some("--thrum-entry-in") => {
                    options.entry_in = args.next().map(PathBuf::from);
                }
                Some("--thrum-reload-handoff") => {
                    options.reload_handoff = args.next().map(PathBuf::from);
                }
                Some("--thrum-dev-link") => {
                    options.dev_link = args.next().and_then(|v| v.into_string().ok());
                }
                Some("--thrum-ios-witness") => {
                    options.witness_path = args.next().map(PathBuf::from);
                }
                Some("--thrum-warning-out") => {
                    options.warning_out = args.next().map(PathBuf::from);
                }
                #[cfg(feature = "sound")]
                Some("--thrum-sound-tap") => {
                    options.sound_tap = args.next().map(PathBuf::from);
                }
                #[cfg(feature = "sound")]
                Some("--thrum-sound-tap-seconds") => {
                    options.sound_tap_seconds = args
                        .next()
                        .and_then(|value| value.to_str().and_then(|value| value.parse().ok()));
                }
                #[cfg(feature = "multiplayer")]
                Some("--thrum-join") => {
                    options.join = args.next().and_then(|v| v.into_string().ok());
                }
                Some("--thrum-log") => {
                    options.log = args.next().and_then(|v| v.into_string().ok());
                }
                Some("--thrum-ios-touch-script") => {
                    options.script_path = args.next().map(PathBuf::from);
                }
                _ => {}
            }
        }
        options
    }
}

struct SdkMobile {
    hosted: Mutex<Option<Hosted>>,
    witness_path: Option<PathBuf>,
    script_path: Option<PathBuf>,
}

/// What the shell tells the game from the main thread.
struct SdkControls;

impl MobileControls for SdkControls {
    #[cfg(feature = "sound")]
    fn on_screen(&self, on: bool) {
        crate::sound::output::apple::on_screen(on);
    }
}

struct SdkPresentation {
    pending_capture: Option<PathBuf>,
    capture_session: u64,
    witness_path: Option<PathBuf>,
    script_path: Option<PathBuf>,
}

/// What the shell gives the game, and what the game's screen says to it.
struct SdkInput {
    events: SharedInput,
    #[cfg(feature = "ui")]
    reader: super::hosted::interface::reader::Reader,
}

impl MobileGame for SdkMobile {
    type World = World;
    type Scene = Source;
    type Presentation = SdkPresentation;
    type Controls = SdkControls;
    type Input = SdkInput;
    type Readback = ();

    async fn prepare(
        &self,
        gpu: Gpu<'_>,
        _origin: Instant,
        _wake: fn(),
        _request: Option<SceneRequest>,
        _qualification: bool,
    ) -> std::result::Result<MobilePrepared<Self>, GameError> {
        let mut hosted = self
            .hosted
            .lock()
            .expect("iOS hosted game")
            .take()
            .ok_or_else(|| GameError::Rejected("iOS game was already prepared".into()))?;
        let input = SdkInput {
            events: hosted.input(),
            #[cfg(feature = "ui")]
            reader: hosted.reader.clone(),
        };
        let host = Box::pin(hosted.prepare_ios(gpu)).await?;
        Ok(MobilePrepared {
            host,
            scene: SdkPresentation {
                pending_capture: None,
                capture_session: 0,
                witness_path: self.witness_path.clone(),
                script_path: self.script_path.clone(),
            },
            controls: SdkControls,
            input,
            output_metrics: true,
        })
    }

    #[cfg(feature = "ui")]
    fn output(host: &mut MobileHost<Self>, output: OutputMetrics) {
        host.continuous_source_mut().set_interface_output(output);
    }

    fn frame(
        host: &mut MobileHost<Self>,
        scene: &mut Self::Presentation,
        _command: u64,
        _now: Duration,
    ) -> std::result::Result<(), GameError> {
        if let Some(path) = scene.script_path.clone() {
            apply_scripted_touches(&path, host, scene);
        }
        // The shell advances the world when it presents; remember the latest
        // submission so readback commits only a picture this frame submitted.
        let prior = host.last_submission();
        host.continuous_source_mut().begin_frame(prior);
        if scene.pending_capture.is_some() {
            let _polled = host.poll_completed();
            if let Ok(Some(image)) = host.try_submitted_image()
                && let Some(target) = scene.pending_capture.take()
            {
                let saved = image::save_buffer(
                    &target,
                    &image.rgba,
                    image.extent[0],
                    image.extent[1],
                    image::ColorType::Rgba8,
                );
                drop(saved);
                let meta = serde_json::json!({
                    "tick": image.sample.tick,
                    "presentation_alpha": image.sample.presentation_alpha,
                    "submission_order": image.sample.submission_order,
                    "extent": image.extent,
                });
                let meta_path = target.with_extension("json");
                drop(std::fs::write(
                    meta_path,
                    serde_json::to_string_pretty(&meta).unwrap_or_default(),
                ));
                host.recycle_submitted_image(image);
                host.disable_submitted_capture();
            }
        }
        if let Some(target) = scene.witness_path.as_ref() {
            let report = host.world().witness();
            if let Ok(json) = serde_json::to_string_pretty(&report) {
                let tmp = target.with_extension("writing");
                if std::fs::write(&tmp, json).is_ok() {
                    drop(std::fs::rename(tmp, target));
                }
            }
        }
        Ok(())
    }

    fn inline_world(
        world: &mut Self::World,
    ) -> Option<
        &mut dyn thrum_app::InlineWorld<
            Page = <Self::World as thrum_render::runtime::FrameWorld>::Page,
        >,
    > {
        Some(world)
    }

    fn readback(host: &mut MobileHost<Self>) -> Option<Self::Readback> {
        let latest = host.last_submission();
        let _committed = host.source().commit_latest(latest);
        None
    }

    #[cfg(feature = "ui")]
    fn wants_input(_input: &Self::Input) -> bool {
        true
    }

    #[cfg(feature = "ui")]
    fn event(input: &mut Self::Input, event: thrum_ui::Event<KeyCode>, _now: Duration) {
        let mut events = input.events.lock().expect("iOS interface input");
        events.push(DeviceEvent::Interface(event));
    }

    #[cfg(feature = "ui")]
    fn spoken(input: &mut Self::Input) -> Option<thrum_ui::Spoken> {
        input.reader.take()
    }

    #[cfg(feature = "ui")]
    fn reader_listens(input: &mut Self::Input, listens: bool) {
        input.reader.want(listens);
    }
}

fn apply_scripted_touches(
    path: &std::path::Path,
    host: &mut MobileHost<SdkMobile>,
    scene: &mut SdkPresentation,
) {
    let Ok(data) = std::fs::read_to_string(path) else {
        return;
    };
    if std::fs::remove_file(path).is_err() {
        return;
    }
    #[cfg(feature = "ui")]
    {
        use thrum_ui::{Contact, Event};
        for line in data.lines() {
            let parts: Vec<_> = line.split_whitespace().collect();
            if let ["rotate", orientation] = parts.as_slice() {
                let code = match *orientation {
                    "landscape-left" => 1,
                    "landscape-right" => 2,
                    _ => 0,
                };
                request_orientation(code);
                continue;
            }
            if let ["capture", out_path] = parts.as_slice() {
                scene.capture_session += 1;
                if host
                    .enable_submitted_capture_with_limits(
                        scene.capture_session,
                        thrum_render::runtime::CaptureLimits {
                            staging_slots: 2,
                            cpu_buffers: 4,
                            byte_allowance: 128 * 1024 * 1024,
                        },
                    )
                    .is_ok()
                {
                    scene.pending_capture = Some(PathBuf::from(out_path));
                }
                continue;
            }
            let event = match parts.as_slice() {
                ["down", id, x, y] => {
                    let (Ok(id), Ok(x), Ok(y)) = (id.parse(), x.parse(), y.parse()) else {
                        continue;
                    };
                    Event::Press {
                        contact: Contact::Touch(id),
                        position: Some([x, y]),
                        intent: None,
                    }
                }
                ["move", id, x, y] => {
                    let (Ok(id), Ok(x), Ok(y)) = (id.parse(), x.parse(), y.parse()) else {
                        continue;
                    };
                    Event::Move(Contact::Touch(id), [x, y])
                }
                ["up", id, x, y] => {
                    let (Ok(id), Ok(x), Ok(y)) = (id.parse(), x.parse(), y.parse()) else {
                        continue;
                    };
                    Event::Release(Contact::Touch(id), Some([x, y]))
                }
                ["cancel", id] => {
                    let Ok(id) = id.parse() else { continue };
                    Event::Cancel(Contact::Touch(id))
                }
                _ => continue,
            };
            host.world_mut().push_event(DeviceEvent::Interface(event));
        }
    }
    #[cfg(not(feature = "ui"))]
    let _ = (host, scene);
}

#[expect(
    unsafe_code,
    reason = "UIKit orientation request bridged synchronously via Swift @_cdecl"
)]
fn request_orientation(mode: i32) {
    unsafe extern "C" {
        fn thrum_ios_request_orientation(mode: i32);
    }
    // SAFETY: Swift dispatches the UIWindowScene geometry update onto the main queue.
    unsafe { thrum_ios_request_orientation(mode) };
}

pub(super) fn launch(mut game: Game) -> Result {
    let options = IosLaunchOptions::from_args();
    if let Some(asked) = &options.log {
        crate::logging::listen(asked)?;
    }
    let module = game.description.rules_module.expect("checked digest");
    #[cfg_attr(
        not(feature = "sound"),
        expect(unused_mut, reason = "only a sound build sets the tap")
    )]
    let mut assets = super::super::assets::Assets::load(module)?;
    #[cfg(feature = "sound")]
    {
        use crate::sound::output::{Hearer, Tap};
        let tap = Tap::new(options.sound_tap.clone(), options.sound_tap_seconds);
        assets.hearer = tap.map_or(Hearer::Speakers, Hearer::Tap);
    }
    let package = module.package();
    let folder = std::env::home_dir().map(|home| home.join("Documents/Thrum").join(package));
    let choices = folder.clone();
    if let Some(folder) = &folder {
        game.begin_with_choices_in(folder);
    }
    let backend = folder.map_or(crate::save::Backend::Memory, crate::save::Backend::native);
    game.description.save_setup.backend = backend;

    let mut reload_warning: Option<String> = None;
    let mut game = if let Some(handoff) = options
        .reload_handoff
        .as_ref()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|raw| serde_json::from_str::<super::super::reload::ReloadHandoff>(&raw).ok())
    {
        let (game, outcome) = game.start_for_reload(handoff)?;
        let mut lines = Vec::new();
        if let Some(diagnostic) = &outcome.diagnostic {
            lines.push(format!("code reload: {diagnostic}"));
        }
        if let Some(warning) = &outcome.restart_warning {
            lines.push(warning.clone());
        }
        for clamp in &outcome.setting_clamps {
            lines.push(clamp.diagnostic());
        }
        if !lines.is_empty() {
            reload_warning = Some(lines.join("\n"));
        }
        game
    } else if options.entry_out.is_some() {
        let resume = options
            .entry_in
            .as_ref()
            .and_then(|path| super::scene_entry::read(path.as_os_str()));
        game.start_for_tool(options.scene.as_deref(), resume)?
    } else if let Some(scene) = options.scene {
        game.start_authored(&scene)?
    } else {
        game.test()?
    };
    assets.verify(&game)?;
    if let Some(folder) = choices {
        game.use_choices_in(&folder)?;
    }
    game.screen.input.show_touch();
    // The lobby joins by what the app was opened with, as it does a pasted invite.
    #[cfg(feature = "multiplayer")]
    if let Some(join) = options.join.clone() {
        *game.screen.session.dropped_ticket.get_mut() = Some(join);
    }

    #[cfg(feature = "dev")]
    if let Some(address) = options.dev_link {
        let addr: std::net::SocketAddr = address
            .parse()
            .map_err(|error| Error::invalid("--thrum-dev-link", format!("{error}")))?;
        game.__dev_connect(addr)?;
    }

    if let Some(warning) = reload_warning
        .as_deref()
        .or(game.restart_warning.as_deref())
    {
        use std::io::Write as _;
        // A simulator app's stdio never reaches `thrum run --ios`, which
        // launched it detached; the tool reads this file and reports the line.
        if let Some(path) = &options.warning_out {
            let tmp = path.with_extension("writing");
            if std::fs::write(&tmp, format!("{warning}\n")).is_ok() {
                drop(std::fs::rename(tmp, path));
            }
        }
        let _reported = writeln!(std::io::stderr().lock(), "{warning}");
    }
    let cooked = assets.store.clone().map(Into::into);

    let mut hosted = Hosted::new(game, assets, cooked)?;
    if let Some(output) = options.entry_out {
        hosted.report_entries(super::scene_entry::Report::new(Box::new(move |record| {
            super::scene_entry::write(&output, record);
        })));
    }

    let mobile = SdkMobile {
        hosted: Mutex::new(Some(hosted)),
        witness_path: options.witness_path,
        script_path: options.script_path,
    };
    thrum_app::ios::run(
        mobile,
        MobileOptions {
            title: "Thrum",
            render_thread: "thrum-sdk-ios",
            witness: None,
        },
    )
    .map_err(|error| Error::invalid("iOS launch", error.to_string()))
}
