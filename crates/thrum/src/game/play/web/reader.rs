//! What the screen says, as elements of the page: for a reader, and for the system's own keyboard.

use std::time::Duration;

use js_sys::Function;
use serde_json::json;
use thrum_ui::{Ask, Event, Spoken, SpokenRole};
use wasm_bindgen::{JsCast as _, closure::Closure, prelude::wasm_bindgen};
use web_sys::HtmlCanvasElement;

use super::{Hosted, PageGame, Rc, RefCell};
use thrum_app::Game as _;

#[wasm_bindgen(module = "/src/game/play/web/reader.js")]
extern "C" {
    fn begin(canvas: &HtmlCanvasElement, send: &Function);
    fn say(spoken: &str);
}

/// Lay the reader's elements over the canvas, and carry what is asked of them to the game.
pub(super) fn listen(canvas: &HtmlCanvasElement, page: &Rc<RefCell<PageGame<Hosted>>>) {
    page.borrow_mut().game.reader_listens(true);
    let page = Rc::clone(page);
    let send = Closure::<dyn FnMut(String, String, String, u32)>::new(
        move |what: String, id: String, text: String, caret: u32| {
            let Ok(id) = id.parse() else { return };
            let ask = match what.as_str() {
                "press" => Ask::Press(id),
                "focus" => Ask::Focus(id),
                "enter" => Ask::Enter(id),
                "write" => Ask::Write(id, text, caret as usize),
                _ => return,
            };
            let mut page = page.borrow_mut();
            drop(page.game.interface_input(Event::Ask(ask), Duration::ZERO));
        },
    );
    begin(canvas, send.into_js_value().unchecked_ref());
}

/// Tell the page what the last picture says, if it says another thing than the one before. The page
/// may answer at once, so its game is not held meanwhile.
pub(super) fn tell(page: &Rc<RefCell<PageGame<Hosted>>>) {
    let spoken = page.borrow_mut().game.spoken();
    if let Some(spoken) = spoken {
        say(&told(&spoken).to_string());
    }
}

/// A part's number is wider than a page's own numbers hold, so it goes as text.
fn told(spoken: &Spoken) -> serde_json::Value {
    let parts = spoken.parts.iter().map(|part| {
        let (role, scale) = match part.role {
            SpokenRole::Text => ("text", None),
            SpokenRole::Heading => ("heading", None),
            SpokenRole::Picture => ("picture", None),
            SpokenRole::Button => ("button", None),
            SpokenRole::Switch(on) => ("switch", Some([0.0, 1.0, f64::from(u8::from(on))])),
            SpokenRole::Slider { low, high, now } => ("slider", Some([low, high, now])),
            SpokenRole::Choice => ("choice", None),
            SpokenRole::Field => ("field", None),
            SpokenRole::Meter(full) => ("meter", Some([0.0, 1.0, full])),
        };
        json!({
            "id": part.id.to_string(),
            "role": role,
            "words": part.words,
            "value": part.value,
            "enabled": part.enabled,
            "chosen": part.chosen,
            "works": part.role.works(),
            "bounds": part.bounds,
            "low": scale.map(|[low, ..]| low),
            "high": scale.map(|[_, high, _]| high),
            "now": scale.map(|[.., now]| now),
        })
    });
    json!({
        "parts": parts.collect::<Vec<_>>(),
        "focus": spoken.focus.map(|id| id.to_string()),
        "writing": spoken.writing.map(|(id, _)| id.to_string()),
        "menu": spoken.menu,
    })
}
