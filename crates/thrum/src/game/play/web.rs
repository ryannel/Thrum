use std::{cell::RefCell, pin::Pin, rc::Rc};

use js_sys::{Object, Reflect, Uint8Array};
use thrum_app::{
    Game as _, PointerEvent,
    web::{ControlTiming, PageGame, PageRuntime},
};
use thrum_asset::{
    AssetError, BrowserFetch, BrowserTransportError, DevClient, FetchReply, ProductBytes,
};
use thrum_asset_gpu::{CookedSource, RemoteFeed};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::HtmlCanvasElement;

use super::{Game, hosted::Hosted};
use crate::{Error, Result};

#[cfg(feature = "ui")]
mod reader;

/// A page's game on its way to its first picture.
type Starting<'a> = Pin<Box<dyn Future<Output = std::result::Result<Box<Hosted>, JsValue>> + 'a>>;

#[cfg(feature = "dev")]
pub(in crate::game) fn dev_string(key: &str) -> Option<String> {
    Reflect::get(web_sys::window()?.as_ref(), &key.into())
        .ok()?
        .as_string()
}

#[cfg(feature = "dev")]
pub(super) fn checking() -> bool {
    web_sys::window().is_some_and(|window| {
        Reflect::get(&window, &"thrumCheckOnly".into())
            .ok()
            .and_then(|v| v.as_bool())
            == Some(true)
    })
}

#[cfg(feature = "dev")]
pub(super) fn validate(game: Game) -> Result {
    let result = match game
        .__require_rules_pass()
        .and_then(|()| game.__check_play())
    {
        Ok(()) => serde_json::json!({"success":true}),
        Err(error) => serde_json::json!({"error":error.to_string(),"error_code":error.code()}),
    };
    let window =
        web_sys::window().ok_or_else(|| Error::invalid("startup", "missing validation window"))?;
    Reflect::set(
        &window,
        &"thrumCheckResult".into(),
        &result.to_string().into(),
    )
    .map_err(|_| Error::invalid("startup", "cannot publish a validation result"))?;
    Ok(())
}

/// What this browser keeps for the game. A page whose storage does not open, as in some private
/// windows, still plays: its saves last as long as the page.
async fn open_storage(package: &str) -> Option<crate::save::browser::Browser> {
    match crate::save::browser::Browser::open(package.into()).await {
        Ok(browser) => Some(browser),
        Err(error) => {
            crate::notice::say(&format!(
                "T0316: this browser keeps nothing for the game: {error}"
            ));
            None
        }
    }
}

/// A browser tells a panic as "unreachable". The page shows what this keeps instead.
fn tell_panics() {
    std::panic::set_hook(Box::new(|panic| {
        if let Some(window) = web_sys::window() {
            set(&window, "thrumPanic", &panic.to_string().into());
        }
    }));
}

pub(super) fn launch(game: Game) -> Result {
    let module = game.description.rules_module.expect("checked digest");
    let assets = super::super::assets::Assets::load(module)?;
    let window =
        web_sys::window().ok_or_else(|| Error::invalid("game", "missing browser window"))?;
    let canvas = window
        .document()
        .and_then(|document| document.get_element_by_id("game"))
        .and_then(|element| element.dyn_into::<HtmlCanvasElement>().ok())
        .ok_or_else(|| Error::invalid("game", "missing game canvas"))?;
    if let Some(asked) = canvas.get_attribute("data-log") {
        crate::logging::listen(&asked)?;
    }
    let scene = canvas.get_attribute("data-scene");
    let entry = Reflect::get(&window, &"thrumReportEntry".into())
        .ok()
        .and_then(|value| value.dyn_into::<js_sys::Function>().ok());
    let replay = Reflect::get(&window, &"thrumReplay".into())
        .ok()
        .and_then(|value| value.dyn_into::<Uint8Array>().ok());
    tell_panics();
    wasm_bindgen_futures::spawn_local(async move {
        // Starting the game takes hundreds of kilobytes of stack, and so does preparing its picture.
        // The first is a call of its own, so that they never lie on a page's small stack together.
        let start: Starting<'_> = Box::pin(async {
            let mut game = game;
            // The browser's saves keep the player's bindings for every game, and its save slots
            // for a game that persists them. A replay keeps nothing.
            let bindings = if replay.is_none() {
                open_storage(module.package()).await
            } else {
                None
            };
            if let Some(browser) = &bindings
                && (!game.description.persisted.is_empty() || !game.description.captures.is_empty())
            {
                game.description.save_setup.backend =
                    crate::save::Backend::Browser(browser.clone());
            }
            if let Some(browser) = &bindings {
                game.begin_with(&crate::save::file::KeptFile::browser(
                    crate::settings::SLOT,
                    browser.clone(),
                ));
            }
            #[cfg(feature = "multiplayer")]
            let match_join = canvas
                .get_attribute("data-join")
                .map(|ticket| {
                    use super::super::multiplayer::live::MatchTicket;
                    game.require_multiplayer()?;
                    MatchTicket::read(&ticket)
                })
                .transpose()
                .map_err(js)?;
            #[cfg(feature = "multiplayer")]
            if match_join.is_none() {
                game.check_multiplayer().map_err(js)?;
            }
            #[cfg(feature = "multiplayer")]
            let live = match_join.is_some();
            #[cfg(not(feature = "multiplayer"))]
            let live = false;
            let mut reload_warning: Option<String> = None;
            #[cfg(feature = "dev")]
            let mut reload_outcome = None;
            let mut game = if live {
                game.test().map_err(js)?
            } else if let Some(replay) = replay {
                let run = crate::Recording::from_bytes(&replay.to_vec()).map_err(js)?;
                if let Some(doubt) = game.doubt(&run).map_err(js)? {
                    tell_doubt(&window, &doubt).await?;
                }
                game.open_recording(run).map_err(js)?
            } else if let Some(handoff) = Reflect::get(&window, &"thrumReloadHandoff".into())
                .ok()
                .and_then(|value| value.as_string())
                .and_then(|raw| {
                    serde_json::from_str::<super::super::reload::ReloadHandoff>(&raw).ok()
                })
            {
                let (game, outcome) = game.start_for_reload(handoff).map_err(js)?;
                reload_warning = warning(&outcome);
                #[cfg(feature = "dev")]
                {
                    reload_outcome = Some(outcome);
                }
                game
            } else if entry.is_some() {
                let resume = Reflect::get(&window, &"thrumRestartRecord".into())
                    .ok()
                    .and_then(|value| value.as_string())
                    .and_then(|record| super::super::restart::Restart::read(&record));
                game.start_for_tool(scene.as_deref(), resume).map_err(js)?
            } else if let Some(scene) = scene {
                game.start_authored(&scene).map_err(js)?
            } else {
                game.test().map_err(js)?
            };
            if is_touch_viewport(&window) {
                game.screen.input.show_touch();
            }
            #[cfg(feature = "multiplayer")]
            if !live {
                open_invite(&window, &mut game);
            }
            assets.verify(&game).map_err(js)?;
            if let Some(browser) = bindings {
                use crate::save::file::KeptFile;
                game.use_bindings(KeptFile::browser(
                    super::super::bindings::SLOT,
                    browser.clone(),
                ));
                game.use_settings(KeptFile::browser(crate::settings::SLOT, browser))
                    .map_err(js)?;
            }
            #[cfg(feature = "dev")]
            let tools_url = Reflect::get(&window, &"thrumToolsUrl".into())
                .ok()
                .and_then(|value| value.as_string());
            #[cfg(feature = "dev")]
            if tools_url.is_some() {
                let paused = canvas.has_attribute("data-dev-paused");
                join_tools(&mut game, module, live, paused)?;
                if let Some(outcome) = &reload_outcome {
                    let summary = super::hosted::content::report(outcome, game.committed_tick());
                    Reflect::set(
                        &window,
                        &"thrumReloadOutcome".into(),
                        &summary.to_string().into(),
                    )?;
                }
            }

            let source = cooked_source(&window).await?;
            let mut warning = reload_warning.or_else(|| game.restart_warning.clone());
            #[cfg(feature = "multiplayer")]
            let mut hosted = if let Some(ticket) = match_join {
                use super::super::multiplayer::live::RunningGame;
                let identity = game.match_identity().map_err(js)?;
                let running = RunningGame::join(game, identity, &ticket).map_err(js)?;
                Hosted::with_game(running, assets, source).map_err(js)?
            } else {
                Hosted::new(game, assets, source).map_err(js)?
            };
            #[cfg(not(feature = "multiplayer"))]
            let mut hosted = Hosted::new(game, assets, source).map_err(js)?;
            #[cfg(feature = "dev")]
            hosted.tools_url(tools_url);
            hosted.use_pad(Box::new(WebPad::default()));
            if let Some(entry) = entry {
                hosted.report_entries(super::scene_entry::Report::new(Box::new(move |record| {
                    let _reported = entry.call2(
                        &JsValue::UNDEFINED,
                        &record.into(),
                        &warning
                            .take()
                            .as_deref()
                            .map_or(JsValue::NULL, JsValue::from_str),
                    );
                })));
            }
            Ok(Box::new(hosted))
        });
        let started = start.await;
        let page = match started {
            Ok(hosted) => Box::pin(PageGame::new(
                canvas.clone(),
                1,
                *hosted,
                ControlTiming::FrameSnapshot,
            ))
            .await
            .map_err(js),
            Err(error) => Err(error),
        };
        match page {
            Ok(page) => publish(&window, &canvas, page),
            Err(error) => set(&window, "thrumError", &error),
        }
    });
    Ok(())
}

/// Let whoever opened a play that was sent read what is in doubt about it before they see it. A
/// page with no place to show it goes on, and its console has the words.
async fn tell_doubt(window: &web_sys::Window, doubt: &str) -> std::result::Result<(), JsValue> {
    crate::notice::say(doubt);
    let ask = Reflect::get(window, &"thrumDoubt".into())?;
    if let Ok(ask) = ask.dyn_into::<js_sys::Function>() {
        let read: js_sys::Promise = ask
            .call1(&JsValue::UNDEFINED, &doubt.into())?
            .unchecked_into();
        wasm_bindgen_futures::JsFuture::from(read).await?;
    }
    Ok(())
}

/// What a reload changed that its maker should know.
fn warning(outcome: &super::super::reload::ReloadOutcome) -> Option<String> {
    let diagnostic = outcome.diagnostic.iter();
    let clamps = outcome.setting_clamps.iter();
    let lines: Vec<_> = diagnostic
        .map(|diagnostic| format!("code reload: {diagnostic}"))
        .chain(outcome.restart_warning.clone())
        .chain(clamps.map(super::super::reload::SettingClamp::diagnostic))
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// Let the tools that opened this page read and hold its game.
#[cfg(feature = "dev")]
fn join_tools(
    game: &mut crate::TestGame,
    module: crate::RulesModule,
    live: bool,
    paused: bool,
) -> std::result::Result<(), JsValue> {
    if game.playback.is_some() || game.replay_finished {
        #[cfg(feature = "ui")]
        if paused {
            game.park_trace(super::super::assets::Assets::load(module).map_err(js)?);
        }
        #[cfg(not(feature = "ui"))]
        let _ = module;
    } else if !live {
        game.retain_inputs().map_err(js)?;
    }
    if paused && !game.replay_finished {
        let brought = game.authority.state.paused();
        // The page before was held, and its pause came along, unless it is the player's own.
        if !brought || !game.authority.state.holds_pause(crate::Player::FIRST) {
            game.screen.tool_hold = Some(false);
        }
        if !brought {
            game.pause();
            game.step().map_err(js)?;
        }
    }
    game.dev_link = Some(Box::new(crate::dev::Connection::browser()));
    Ok(())
}

/// The page's cooked store: the dev server's, watched for changes, an exported page's folder, or
/// none.
async fn cooked_source(
    window: &web_sys::Window,
) -> std::result::Result<Option<CookedSource>, JsValue> {
    let store = Reflect::get(window, &JsValue::from_str("thrumStore"))?.as_string();
    if let Some(store) = store {
        let mut client = DevClient::new(BrowserFetch, &store).map_err(js)?;
        let first = client
            .poll()
            .await
            .map_err(js)?
            .ok_or_else(|| js("no cooked store publication"))?;
        report_proof_assets(window, first.head());
        let feed = RemoteFeed::new(first);
        poll_assets(window, client, feed.clone())?;
        return Ok(Some(CookedSource::Remote(feed)));
    }
    let exported = Reflect::get(window, &JsValue::from_str("thrumExportedStore"))?;
    match exported.dyn_into::<js_sys::Function>() {
        Ok(take) => Ok(Some(ExportedStore { take }.read().await?)),
        Err(_) => Ok(None),
    }
}

/// The cooked store of an exported web game: `store/head` and `store/cas/<hash>`, static files in
/// the folder beside the page. The page fetches them, because it shows how far they are and says
/// which one is missing.
struct ExportedStore {
    /// Gives the bytes of the file at a path in the store.
    take: js_sys::Function,
}

impl ExportedStore {
    /// The origin the store client is given. The page knows where the folder is served.
    const ORIGIN: &str = "http://exported.store";

    /// An exported page's cooked store, a folder beside it that never changes, read once.
    async fn read(self) -> std::result::Result<CookedSource, JsValue> {
        let mut client = DevClient::new(self, Self::ORIGIN).map_err(js)?;
        let first = client
            .poll()
            .await
            .map_err(|error| match error {
                // The page's own words for a file it could not have.
                AssetError::BrowserTransport(BrowserTransportError::Rejected(why)) => why,
                error => js(error),
            })?
            .ok_or_else(|| js("the exported page's cooked store has no publication"))?;
        Ok(CookedSource::Remote(RemoteFeed::new(first)))
    }
}

impl thrum_asset::Fetch for ExportedStore {
    fn get(
        &self,
        url: &str,
    ) -> impl Future<Output = std::result::Result<FetchReply, AssetError>> + use<> {
        let path = url.strip_prefix(Self::ORIGIN).unwrap_or(url);
        // The page starts the request now; the future only waits for it.
        let started = self.take.call1(&JsValue::UNDEFINED, &path.into());
        async move {
            let refused = |why| AssetError::BrowserTransport(BrowserTransportError::Rejected(why));
            let started: js_sys::Promise = started.map_err(refused)?.unchecked_into();
            let buffer = wasm_bindgen_futures::JsFuture::from(started)
                .await
                .map_err(refused)?;
            let bytes = Uint8Array::new(&buffer);
            let body = ProductBytes::fill(bytes.length() as usize, |body| bytes.copy_to(body));
            Ok(FetchReply { status: 200, body })
        }
    }
}

fn js(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}

fn is_touch_viewport(window: &web_sys::Window) -> bool {
    Reflect::get(window, &"thrumTouchDevice".into())
        .ok()
        .and_then(|value| value.dyn_into::<js_sys::Function>().ok())
        .and_then(|func| func.call0(&JsValue::UNDEFINED).ok())
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

#[cfg(feature = "ui")]
fn read_safe_area(window: &web_sys::Window) -> [f64; 4] {
    let Ok(func) = Reflect::get(window, &"thrumSafeArea".into())
        .and_then(JsCast::dyn_into::<js_sys::Function>)
    else {
        return [0.0; 4];
    };
    let Ok(result) = func.call0(&JsValue::UNDEFINED) else {
        return [0.0; 4];
    };
    let array = js_sys::Array::from(&result);
    let mut insets = [0.0; 4];
    for (i, slot) in insets.iter_mut().enumerate() {
        if let Some(v) = array.get(u32::try_from(i).unwrap_or(0)).as_f64()
            && v.is_finite()
            && v > 0.0
        {
            *slot = v;
        }
    }
    insets
}

fn set(object: &JsValue, key: &str, value: &JsValue) {
    drop(Reflect::set(object, &JsValue::from_str(key), value));
}

fn poll_assets(
    window: &web_sys::Window,
    client: DevClient<BrowserFetch>,
    feed: RemoteFeed,
) -> std::result::Result<(), JsValue> {
    let client = Rc::new(RefCell::new(Some(client)));
    let page = window.clone();
    let timer = Closure::<dyn FnMut()>::new(move || {
        let Some(mut active) = client.borrow_mut().take() else {
            return;
        };
        let client = Rc::clone(&client);
        let feed = feed.clone();
        let page = page.clone();
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok(Some(next)) = active.poll().await {
                let head = next.head();
                feed.publish(next);
                report_proof_assets(&page, head);
            }
            client.replace(Some(active));
        });
    });
    window.set_interval_with_callback_and_timeout_and_arguments_0(
        timer.as_ref().unchecked_ref(),
        200,
    )?;
    timer.forget();
    Ok(())
}

fn report_proof_assets(window: &web_sys::Window, head: thrum_asset::Head) {
    if Reflect::get(window, &JsValue::from_str("thrumManual"))
        .ok()
        .and_then(|value| value.as_bool())
        == Some(true)
    {
        set(
            window,
            "thrumAssetGeneration",
            &JsValue::from_str(&head.generation.to_string()),
        );
    }
}

fn publish(window: &web_sys::Window, canvas: &HtmlCanvasElement, page: PageGame<Hosted>) {
    let page = Rc::new(RefCell::new(page));
    #[cfg(feature = "ui")]
    reader::listen(canvas, &page);
    #[cfg(not(feature = "ui"))]
    let _ = canvas;
    let api = Object::new();
    let state = Rc::clone(&page);
    let frame = Closure::<dyn FnMut(f64) -> std::result::Result<bool, JsValue>>::new(move |now| {
        let mut game = state.borrow_mut();
        let before = game.shell.presented();
        #[cfg(feature = "ui")]
        if let Some(window) = web_sys::window() {
            if is_touch_viewport(&window) {
                game.shell.host().world().set_touch_visible(true);
            }
            game.shell
                .set_interface_output(window.device_pixel_ratio(), read_safe_area(&window));
        }
        PageRuntime::frame(&mut *game, now)?;
        let drew = game.shell.presented() != before;
        drop(game);
        #[cfg(feature = "ui")]
        reader::tell(&state);
        Ok(drew)
    });
    set(&api, "frame", &frame.into_js_value());
    let state = Rc::clone(&page);
    let opens = Closure::<dyn FnMut() -> bool>::new(move || {
        // An exported page keeps its own cover until the scene can be shown.
        state.borrow().shell.host().world().opens()
    });
    set(&api, "opens", &opens.into_js_value());
    let state = Rc::clone(&page);
    let key = Closure::<dyn FnMut(String, bool, f64) -> std::result::Result<bool, JsValue>>::new(
        move |code: String, pressed, now| {
            PageRuntime::key(&mut *state.borrow_mut(), &code, pressed, now)
        },
    );
    set(&api, "key", &key.into_js_value());
    let state = Rc::clone(&page);
    let release = Closure::<dyn FnMut() -> std::result::Result<(), JsValue>>::new(move || {
        PageRuntime::focus_lost(&mut *state.borrow_mut())
    });
    set(&api, "focusLost", &release.into_js_value());
    let state = Rc::clone(&page);
    let witness = Closure::<dyn FnMut() -> std::result::Result<String, JsValue>>::new(move || {
        let page = state.borrow();
        let report = page.shell.host().world().witness();
        serde_json::to_string(&report).map_err(js)
    });
    set(&api, "witness", &witness.into_js_value());
    let state = Rc::clone(&page);
    // RENDER-2D's cost record: `costs(true)` starts recording each completed picture's cost row
    // with GPU timing, and each call returns the rows since the last with the world's digest, the
    // sprites the scene's limit refused, the compiled passes and the last submission's number;
    // `costs(false)` stops.
    let costs =
        Closure::<dyn FnMut(bool) -> std::result::Result<String, JsValue>>::new(move |on| {
            let mut page = state.borrow_mut();
            let rows = page.game.record_costs(on);
            let host = page.shell.host();
            let passes: Vec<String> = host.scene_graph().map_or_else(
                |_| Vec::new(),
                |graph| graph.pass_names().map(str::to_owned).collect(),
            );
            let report = serde_json::json!({
                "rows": rows,
                "digest": format!("{:016x}", host.world().digest()),
                "dropped_drawn": host.source().dropped_drawn(),
                "passes": passes,
                "last_submission": host.last_submission(),
            });
            serde_json::to_string(&report).map_err(js)
        });
    set(&api, "costs", &costs.into_js_value());
    let state = Rc::clone(&page);
    let rewind = Closure::<dyn FnMut(u32)>::new(move |ticks| {
        state
            .borrow()
            .game
            .input()
            .lock()
            .expect("proof input")
            .push(super::hosted::DeviceEvent::Rewind(ticks as usize));
    });
    set(&api, "rewind", &rewind.into_js_value());
    let state = Rc::clone(&page);
    let capture_request = Closure::<dyn FnMut() -> bool>::new(move || {
        // A gesture can arrive right after a frame function changes context,
        // before the next browser frame transfers the game's readback.
        state.borrow().shell.host().world().wants_pointer()
    });
    set(&api, "wantsPointer", &capture_request.into_js_value());
    let state = Rc::clone(&page);
    let raw_request = Closure::<dyn FnMut() -> bool>::new(move || {
        state.borrow().shell.host().world().wants_raw_pointer()
    });
    set(&api, "wantsRawPointer", &raw_request.into_js_value());
    let pointer_button = |button| match button {
        0.0 => 0, // left
        2.0 => 1, // right
        1.0 => 2, // middle
        _ => usize::MAX,
    };
    let state = Rc::clone(&page);
    let pointer = Closure::<dyn FnMut(u32, f32, f32)>::new(move |kind, a, b| {
        let event = match kind {
            0 => PointerEvent::Position([a, b]),
            1 => PointerEvent::Motion([a, b]),
            2 => PointerEvent::Captured(a != 0.0),
            3 => PointerEvent::Button(pointer_button(a), b != 0.0),
            _ => return,
        };
        state.borrow_mut().game.pointer_event(event);
    });
    set(&api, "pointer", &pointer.into_js_value());
    #[cfg(all(feature = "ui", feature = "multiplayer"))]
    {
        let state = Rc::clone(&page);
        let paste = Closure::<dyn FnMut(String) -> bool>::new(move |text: String| {
            let ticket = text.trim();
            if !ticket.starts_with("listen/")
                && !ticket.starts_with("serve/")
                && super::super::multiplayer::service::code_in(ticket).is_none()
            {
                return false;
            }
            state
                .borrow_mut()
                .game
                .interface_input(
                    thrum_ui::Event::Text(ticket.to_owned(), thrum_ui::TextSource::Paste),
                    std::time::Duration::ZERO,
                )
                .is_ok()
        });
        set(&api, "pasteTicket", &paste.into_js_value());
    }
    #[cfg(feature = "ui")]
    {
        let state = Rc::clone(&page);
        let touch = Closure::<dyn FnMut(u32, u32, f64, f64)>::new(move |phase, id, x, y| {
            use thrum_ui::{Contact, Event};
            let contact = Contact::Touch(u64::from(id));
            let position = [x, y];
            let event = match phase {
                0 => Event::Press {
                    contact,
                    position: Some(position),
                    intent: None,
                },
                1 => Event::Move(contact, position),
                2 => Event::Release(contact, Some(position)),
                _ => Event::Cancel(contact),
            };
            drop(
                state
                    .borrow_mut()
                    .game
                    .interface_input(event, std::time::Duration::ZERO),
            );
        });
        set(&api, "touch", &touch.into_js_value());
    }
    let state = Rc::clone(&page);
    let visible = Closure::<dyn FnMut(bool, f64) -> std::result::Result<(), JsValue>>::new(
        move |visible, now| PageRuntime::set_visible(&mut *state.borrow_mut(), visible, now),
    );
    set(&api, "visible", &visible.into_js_value());
    publish_window(&api, &page);
    publish_sent(&api, &page);
    #[cfg(feature = "dev")]
    publish_controls(&api, &page);
    publish_capture(&api, &page);
    #[cfg(feature = "dev")]
    {
        let state = Rc::clone(&page);
        let is_tools_key = Closure::<dyn FnMut(String) -> bool>::new(move |code: String| {
            thrum_app::KeyCode::from_code(&code)
                .is_some_and(|code| state.borrow().game.is_tools_key(code))
        });
        set(&api, "isToolsKey", &is_tools_key.into_js_value());
        let state = Rc::clone(&page);
        let tools_pointer = Closure::<dyn FnMut(f32, bool) -> bool>::new(move |button, pressed| {
            state
                .borrow_mut()
                .game
                .tools_pointer(pointer_button(button), pressed)
        });
        set(&api, "toolsPointer", &tools_pointer.into_js_value());
        let exchange = Closure::<dyn FnMut(String) -> String>::new(move |input: String| {
            page.borrow().shell.host().world().exchange_dev(&input)
        });
        set(&api, "exchangeDev", &exchange.into_js_value());
    }
    set(window, "thrum", &api);
}

/// Whether a play that was sent is shown, and whether it has come to its end.
fn publish_sent(api: &Object, page: &Rc<RefCell<PageGame<Hosted>>>) {
    let state = Rc::clone(page);
    let sent = Closure::<dyn FnMut() -> Option<String>>::new(move || {
        let page = state.borrow();
        page.shell.host().world().sent_play().map(str::to_owned)
    });
    set(api, "sentPlay", &sent.into_js_value());
}

/// What the player's menu wants of the page, how the page stands, and the wheel over it.
fn publish_window(api: &Object, page: &Rc<RefCell<PageGame<Hosted>>>) {
    let state = Rc::clone(page);
    let wants = Closure::<dyn FnMut() -> Option<bool>>::new(move || {
        thrum_app::Game::window_ask(&state.borrow().game).full_screen
    });
    set(api, "wantsFullScreen", &wants.into_js_value());
    let state = Rc::clone(page);
    let is = Closure::<dyn FnMut(Option<bool>)>::new(move |full_screen| {
        let stands = thrum_app::WindowState {
            full_screen,
            ..thrum_app::WindowState::default()
        };
        thrum_app::Game::window_is(&mut state.borrow_mut().game, stands);
    });
    set(api, "fullScreen", &is.into_js_value());
    #[cfg(feature = "ui")]
    {
        let state = Rc::clone(page);
        let wheel =
            Closure::<dyn FnMut(f64, f64, f64, f64) -> bool>::new(move |x, y, right, down| {
                let mut page = state.borrow_mut();
                let takes = page.shell.host().world().takes_wheel([x, y]);
                let event = thrum_ui::Event::Scroll([x, y], [right, down]);
                drop(page.game.interface_input(event, std::time::Duration::ZERO));
                takes
            });
        set(api, "wheel", &wheel.into_js_value());
        let state = Rc::clone(page);
        let pinch = Closure::<dyn FnMut(f64, f64, f64) -> bool>::new(move |x, y, times| {
            let mut page = state.borrow_mut();
            let takes = page.shell.host().world().takes_pinch([x, y]);
            let event = thrum_ui::Event::Pinch([x, y], times);
            drop(page.game.interface_input(event, std::time::Duration::ZERO));
            takes
        });
        set(api, "pinch", &pinch.into_js_value());
    }
}

/// The controls of a page that the tools opened, for its maker.
#[cfg(feature = "dev")]
fn publish_controls(api: &Object, page: &Rc<RefCell<PageGame<Hosted>>>) {
    let state = Rc::clone(page);
    let controls =
        Closure::<dyn FnMut() -> String>::new(move || state.borrow_mut().controls_json());
    set(api, "controls_json", &controls.into_js_value());
    let state = Rc::clone(page);
    let changes =
        Closure::<dyn FnMut() -> Option<String>>::new(move || state.borrow_mut().control_changes());
    set(api, "control_changes", &changes.into_js_value());
    let state = Rc::clone(page);
    let edit =
        Closure::<dyn FnMut(String, JsValue, f64) -> std::result::Result<bool, JsValue>>::new(
            move |key: String, value, now| state.borrow_mut().edit_control(&key, &value, now),
        );
    set(api, "edit_control", &edit.into_js_value());
    set(
        api,
        "controlsView",
        &JsValue::from_str(thrum_controls::WEB_VIEW_JS),
    );
}

#[expect(
    clippy::cast_precision_loss,
    reason = "proof counters are below the JS exact integer range"
)]
fn publish_capture(api: &Object, page: &Rc<RefCell<PageGame<Hosted>>>) {
    let state = Rc::clone(page);
    let begin = Closure::<dyn FnMut() -> std::result::Result<(), JsValue>>::new(move || {
        state
            .borrow_mut()
            .shell
            .begin_submitted_capture(1)
            .map_err(js)
    });
    set(api, "capture", &begin.into_js_value());
    let state = Rc::clone(page);
    let end = Closure::<dyn FnMut()>::new(move || state.borrow_mut().shell.end_submitted_capture());
    set(api, "endCapture", &end.into_js_value());
    let state = Rc::clone(page);
    let poll = Closure::<dyn FnMut() -> std::result::Result<JsValue, JsValue>>::new(move || {
        let mut page = state.borrow_mut();
        page.shell.poll_completed().map_err(js)?;
        let Some(image) = page.shell.next_submitted_image().map_err(js)? else {
            return Ok(JsValue::NULL);
        };
        let result = Object::new();
        for (name, value) in [
            ("tick", image.sample.tick as f64),
            ("alpha", f64::from(image.sample.presentation_alpha)),
            ("submission", image.sample.submission_order as f64),
            ("observed_seconds", image.sample.observation.as_secs_f64()),
            ("tick_cpu_ms", image.sample.tick_cpu.as_secs_f64() * 1e3),
            (
                "extract_cpu_ms",
                image.sample.extract_cpu.as_secs_f64() * 1e3,
            ),
            ("upload_cpu_ms", image.sample.upload_cpu.as_secs_f64() * 1e3),
            ("encode_cpu_ms", image.sample.encode_cpu.as_secs_f64() * 1e3),
            ("width", f64::from(image.extent[0])),
            ("height", f64::from(image.extent[1])),
        ] {
            set(&result, name, &JsValue::from_f64(value));
        }
        set(
            &result,
            "timing_requested",
            &JsValue::from_bool(image.sample.timing_requested),
        );
        set(&result, "pixels", &Uint8Array::from(&*image.rgba));
        page.shell.recycle_submitted_image(image);
        Ok(result.into())
    });
    set(api, "poll", &poll.into_js_value());
}

/// The browser's pad route: every pad `navigator.getGamepads()` lists with the standard mapping,
/// read each frame, and rumble through its `vibrationActuator`.
#[derive(Default)]
struct WebPad {
    /// The number of the pad at each index of the browser's list, while it is plugged in. A browser
    /// gives an index again to the next pad that comes.
    known: std::collections::BTreeMap<u32, u64>,
    made: u64,
}

/// The standard mapping's button index for each SDK button bit, in `PadReading` order.
const STANDARD_BUTTONS: [u32; 14] = [0, 1, 2, 3, 4, 5, 6, 7, 9, 8, 12, 13, 14, 15];

/// The browser's list, in which a pad that has gone leaves its place empty.
fn gamepads() -> Option<js_sys::Array> {
    let navigator = Reflect::get(&web_sys::window()?.into(), &"navigator".into()).ok()?;
    let list = Reflect::get(&navigator, &"getGamepads".into())
        .ok()?
        .dyn_into::<js_sys::Function>()
        .ok()?
        .call0(&navigator)
        .ok()?;
    Some(js_sys::Array::from(&list))
}

/// Whether this place of the list has a pad whose buttons are where the SDK takes them to be.
fn is_played(pad: &JsValue) -> bool {
    let says = |key: &str| Reflect::get(pad, &key.into()).ok();
    !pad.is_null()
        && !pad.is_undefined()
        && says("connected").is_some_and(|connected| connected.is_truthy())
        && says("mapping").and_then(|name| name.as_string()).as_deref() == Some("standard")
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "pad axes and button values lie between -1 and 1"
)]
fn number(value: &JsValue, key: &str) -> f32 {
    Reflect::get(value, &key.into())
        .ok()
        .and_then(|value| value.as_f64())
        .unwrap_or_default() as f32
}

fn read_gamepad(pad: &JsValue) -> crate::__derive::PadReading {
    let mut reading = crate::__derive::PadReading {
        connected: true,
        ..Default::default()
    };
    let buttons = Reflect::get(pad, &"buttons".into())
        .map_or_default(|buttons| js_sys::Array::from(&buttons));
    for (bit, index) in STANDARD_BUTTONS.into_iter().enumerate() {
        let button = buttons.get(index);
        let pressed = Reflect::get(&button, &"pressed".into()).is_ok_and(|held| held.is_truthy());
        reading.set(bit, pressed);
    }
    let axes = Reflect::get(pad, &"axes".into()).map_or_default(|axes| js_sys::Array::from(&axes));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "pad axes lie between -1 and 1"
    )]
    let axis = |index: u32| axes.get(index).as_f64().unwrap_or_default() as f32;
    // The standard mapping's stick y grows downward; the SDK's grows upward.
    reading.axes = [
        axis(0),
        -axis(1),
        axis(2),
        -axis(3),
        number(&buttons.get(6), "value"),
        number(&buttons.get(7), "value"),
    ];
    reading
}

impl super::hosted::PadRoute for WebPad {
    fn read(&mut self) -> Vec<(crate::PadId, crate::__derive::PadReading)> {
        let list = gamepads().unwrap_or_default();
        let here: Vec<_> = (0..list.length())
            .map(|index| (index, list.get(index)))
            .filter(|(_, pad)| is_played(pad))
            .collect();
        self.known
            .retain(|known, _| here.iter().any(|(index, _)| index == known));
        here.into_iter()
            .map(|(index, pad)| {
                let id = *self.known.entry(index).or_insert_with(|| {
                    self.made += 1;
                    self.made
                });
                (crate::PadId::new(id), read_gamepad(&pad))
            })
            .collect()
    }

    fn rumble(&mut self, pad: crate::PadId, pulse: crate::frame::RumblePulse) {
        let index = self.known.iter().find(|(_, id)| **id == pad.number());
        let Some((index, list)) = index.map(|(index, _)| *index).zip(gamepads()) else {
            return;
        };
        let pad = list.get(index);
        let Ok(actuator) = Reflect::get(&pad, &"vibrationActuator".into()) else {
            return;
        };
        let Some(play) = Reflect::get(&actuator, &"playEffect".into())
            .ok()
            .and_then(|play| play.dyn_into::<js_sys::Function>().ok())
        else {
            return;
        };
        let effect = Object::new();
        set(
            &effect,
            "duration",
            &JsValue::from(f64::from(pulse.seconds) * 1000.0),
        );
        set(&effect, "startDelay", &JsValue::from(0.0));
        set(&effect, "strongMagnitude", &JsValue::from(pulse.strength));
        set(&effect, "weakMagnitude", &JsValue::from(pulse.strength));
        let _played = play.call2(&actuator, &"dual-rumble".into(), &effect);
    }
}

#[cfg(all(feature = "ui", feature = "multiplayer"))]
thread_local! {
    static COPIED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether the last copy reached the browser's clipboard, once it has finished.
#[cfg(all(feature = "ui", feature = "multiplayer"))]
pub(super) fn take_copy_result() -> Option<bool> {
    COPIED.with(std::cell::Cell::take)
}

/// Write text to the browser's clipboard through `navigator.clipboard.writeText`.
#[cfg(all(feature = "ui", feature = "multiplayer"))]
pub(super) fn copy_text(text: &str) {
    use wasm_bindgen::JsCast as _;
    let write = || -> Option<js_sys::Promise> {
        let window = web_sys::window()?;
        let clipboard = Reflect::get(
            &Reflect::get(&window, &"navigator".into()).ok()?,
            &"clipboard".into(),
        )
        .ok()?;
        let write = Reflect::get(&clipboard, &"writeText".into())
            .ok()?
            .dyn_into::<js_sys::Function>()
            .ok()?;
        write
            .call1(&clipboard, &JsValue::from_str(text))
            .ok()?
            .dyn_into::<js_sys::Promise>()
            .ok()
    };
    let Some(promise) = write() else {
        COPIED.with(|copied| copied.set(Some(false)));
        return;
    };
    wasm_bindgen_futures::spawn_local(async move {
        let written = wasm_bindgen_futures::JsFuture::from(promise).await.is_ok();
        COPIED.with(|copied| copied.set(Some(written)));
    });
}

/// An invite link opens the game's page with the code as its fragment. A reload keeps
/// the fragment, so the page asks for the same match again and returns to its kept seat
/// within the grace.
#[cfg(feature = "multiplayer")]
fn open_invite(window: &web_sys::Window, game: &mut crate::TestGame) {
    if game.screen.session.service.is_some()
        && let Ok(fragment) = window.location().hash()
        && super::super::multiplayer::service::code_in(&fragment).is_some()
    {
        *game.screen.session.dropped_ticket.get_mut() = Some(fragment);
    }
}
