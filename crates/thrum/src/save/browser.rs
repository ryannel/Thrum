use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use js_sys::{Array, Promise, Uint8Array};
use wasm_bindgen::{JsCast as _, JsValue, prelude::wasm_bindgen};
use wasm_bindgen_futures::{JsFuture, spawn_local};

use super::{Slot, SlotBytes};
use crate::Error;

// The database is scoped to the page's origin and the game's package name.
// A write completes only when its transaction commits, not when put succeeds.
#[wasm_bindgen(inline_js = "
function open(name) {
    return new Promise((ok, fail) => {
        const request = indexedDB.open('thrum-saves:' + name, 1);
        request.onupgradeneeded = () => request.result.createObjectStore('slots');
        request.onsuccess = () => ok(request.result);
        request.onerror = () => fail(request.error);
        request.onblocked = () => fail(new Error('save database upgrade is blocked'));
    });
}
export async function readSlots(name) {
    const db = await open(name);
    try {
        return await new Promise((ok, fail) => {
            const tx = db.transaction('slots', 'readonly');
            const cursor = tx.objectStore('slots').openCursor();
            const rows = [];
            cursor.onsuccess = () => {
                const row = cursor.result;
                if (row) {
                    // A value that holds no bytes is a slot the game cannot read, like any other.
                    if (typeof row.key === 'string')
                        rows.push([row.key, row.value instanceof Uint8Array ? row.value : null]);
                    row.continue();
                }
            };
            tx.oncomplete = () => ok(rows);
            tx.onabort = tx.onerror = () => fail(tx.error || new Error('invalid saved slot'));
        });
    } finally { db.close(); }
}
export async function writeSlot(name, slot, bytes, aside) {
    const db = await open(name);
    try {
        await new Promise((ok, fail) => {
            const tx = db.transaction('slots', 'readwrite');
            const slots = tx.objectStore('slots');
            const write = () => bytes === null ? slots.delete(slot) : slots.put(bytes, slot);
            if (aside === undefined) write();
            else {
                // The old value takes its other name in the transaction that replaces it.
                const old = slots.get(slot);
                old.onsuccess = () => {
                    if (old.result !== undefined) slots.put(old.result, aside);
                    write();
                };
            }
            tx.oncomplete = ok;
            tx.onabort = tx.onerror = () => fail(tx.error || new Error('slot write aborted'));
        });
    } finally { db.close(); }
}
")]
extern "C" {
    #[wasm_bindgen(js_name = readSlots)]
    fn read_slots(game: &str) -> Promise;
    #[wasm_bindgen(js_name = writeSlot)]
    fn write_slot(game: &str, slot: &str, bytes: JsValue, aside: Option<String>) -> Promise;
}

#[wasm_bindgen]
extern "C" {
    /// Write a warning to the page's console.
    #[wasm_bindgen(js_namespace = console)]
    pub(crate) fn warn(message: &str);
}

#[derive(Clone)]
pub(crate) struct Browser {
    game: String,
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    /// Every value of the store, `None` for one that no game could have written.
    slots: BTreeMap<String, Option<SlotBytes>>,
    /// Slots whose value takes another name when they are next written, and which.
    aside: BTreeMap<String, String>,
    waiting: BTreeMap<String, Option<SlotBytes>>,
    completed: Vec<(String, Result<(), String>)>,
    writing: bool,
}

impl Browser {
    pub(crate) async fn open(game: String) -> crate::Result<Self> {
        let values = JsFuture::from(read_slots(&game))
            .await
            .map_err(|value| error(&value))?;
        let mut state = State::default();
        for row in Array::from(&values).iter() {
            let pair = Array::from(&row);
            let name = pair
                .get(0)
                .as_string()
                .ok_or_else(|| Error::invalid("save storage", "invalid slot name"))?;
            let bytes = pair
                .get(1)
                .dyn_into::<Uint8Array>()
                .ok()
                .filter(|bytes| bytes.length() as usize <= super::MAX_PAYLOAD + super::HEADER_BYTES)
                .map(|bytes| SlotBytes(bytes.to_vec()));
            state.slots.insert(name, bytes);
        }
        Ok(Self {
            game,
            state: Arc::new(Mutex::new(state)),
        })
    }

    pub(crate) fn read(&self, slot: Slot) -> crate::Result<Option<SlotBytes>> {
        match self
            .state
            .lock()
            .expect("browser slots")
            .slots
            .get(slot.name())
        {
            None => Ok(None),
            Some(Some(bytes)) => Ok(Some(bytes.clone())),
            Some(None) => Err(Error::invalid(
                slot.name(),
                "the stored value is no save, or is larger than the save limit",
            )),
        }
    }

    /// Keep the slot's value under another name when it is next written, and say which.
    pub(crate) fn keep_aside(&self, slot: Slot) -> String {
        let mut state = self.state.lock().expect("browser slots");
        if let Some(kept) = state.aside.get(slot.name()) {
            return kept.clone();
        }
        let base = format!("{}.unreadable", slot.name());
        let kept = std::iter::once(base.clone())
            .chain((2..=u32::MAX).map(|count| format!("{base}-{count}")))
            .find(|name| !state.slots.contains_key(name))
            .expect("an unused slot name");
        state.aside.insert(slot.name().to_owned(), kept.clone());
        kept
    }

    pub(crate) fn enqueue(&self, slot: Slot, bytes: Option<SlotBytes>) {
        let mut state = self.state.lock().expect("browser slots");
        // What became of the bytes before these no longer matters.
        state
            .completed
            .retain(|(written, _)| written != slot.name());
        state.waiting.insert(slot.name().into(), bytes);
        if state.writing {
            return;
        }
        state.writing = true;
        drop(state);
        let browser = self.clone();
        spawn_local(async move { browser.drain().await });
    }

    pub(crate) fn completed(&self) -> Vec<(String, Result<(), String>)> {
        std::mem::take(&mut self.state.lock().expect("browser slots").completed)
    }

    async fn drain(self) {
        loop {
            let next = {
                let mut state = self.state.lock().expect("browser slots");
                let Some(next) = state.waiting.pop_first() else {
                    state.writing = false;
                    return;
                };
                let aside = state.aside.get(&next.0).cloned();
                (next, aside)
            };
            let ((slot, bytes), aside) = next;
            let data = bytes.as_ref().map_or(JsValue::NULL, |bytes| {
                Uint8Array::from(bytes.0.as_slice()).into()
            });
            let result = JsFuture::from(write_slot(&self.game, &slot, data, aside.clone()))
                .await
                .map_err(|value| error(&value));
            let mut state = self.state.lock().expect("browser slots");
            let later = state.waiting.contains_key(&slot);
            if result.is_ok() {
                if let Some(aside) = aside {
                    state.aside.remove(&slot);
                    let old = state.slots.remove(&slot);
                    state.slots.insert(aside, old.flatten());
                }
                if let Some(bytes) = bytes {
                    state.slots.insert(slot.clone(), Some(bytes));
                } else {
                    state.slots.remove(&slot);
                }
            }
            if !later {
                let result = result.map(drop).map_err(|error| error.to_string());
                state.completed.push((slot, result));
            }
        }
    }
}

fn error(value: &JsValue) -> Error {
    Error::invalid(
        "Chrome save storage",
        js_sys::Reflect::get(value, &"message".into())
            .ok()
            .and_then(|value| value.as_string())
            .unwrap_or_else(|| format!("{value:?}")),
    )
}
