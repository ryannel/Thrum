use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use js_sys::{Array, Promise, Uint8Array};
use wasm_bindgen::{JsValue, prelude::wasm_bindgen};
use wasm_bindgen_futures::{JsFuture, spawn_local};

use super::{Slot, SlotBytes};
use crate::{Error, Result};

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
                    if (typeof row.key !== 'string' || !(row.value instanceof Uint8Array)) {
                        tx.abort();
                        return;
                    }
                    rows.push([row.key, row.value]);
                    row.continue();
                }
            };
            tx.oncomplete = () => ok(rows);
            tx.onabort = tx.onerror = () => fail(tx.error || new Error('invalid saved slot'));
        });
    } finally { db.close(); }
}
export async function writeSlot(name, slot, bytes) {
    const db = await open(name);
    try {
        await new Promise((ok, fail) => {
            const tx = db.transaction('slots', 'readwrite');
            if (bytes === null) tx.objectStore('slots').delete(slot);
            else tx.objectStore('slots').put(bytes, slot);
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
    fn write_slot(game: &str, slot: &str, bytes: JsValue) -> Promise;
}

#[derive(Clone)]
pub(crate) struct Browser {
    game: String,
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    slots: BTreeMap<String, SlotBytes>,
    waiting: BTreeMap<String, Option<SlotBytes>>,
    completed: Vec<(String, Result)>,
    writing: bool,
}

impl Browser {
    pub(crate) async fn open(game: String) -> Result<Self> {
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
            let bytes = Uint8Array::new(&pair.get(1));
            if bytes.length() as usize <= super::MAX_PAYLOAD + super::HEADER_BYTES {
                state.slots.insert(name, SlotBytes(bytes.to_vec()));
            }
        }
        Ok(Self {
            game,
            state: Arc::new(Mutex::new(state)),
        })
    }

    pub(crate) fn read(&self, slot: Slot) -> Option<SlotBytes> {
        self.state
            .lock()
            .expect("browser slots")
            .slots
            .get(slot.name())
            .cloned()
    }

    pub(crate) fn enqueue(&self, slot: Slot, bytes: Option<SlotBytes>) {
        let mut state = self.state.lock().expect("browser slots");
        state.waiting.insert(slot.name().into(), bytes);
        if state.writing {
            return;
        }
        state.writing = true;
        drop(state);
        let browser = self.clone();
        spawn_local(async move { browser.drain().await });
    }

    pub(crate) fn completed(&self) -> Vec<(String, Result)> {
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
                next
            };
            let (slot, bytes) = next;
            let data = bytes.as_ref().map_or(JsValue::NULL, |bytes| {
                Uint8Array::from(bytes.0.as_slice()).into()
            });
            let result = JsFuture::from(write_slot(&self.game, &slot, data))
                .await
                .map_err(|value| error(&value));
            let mut state = self.state.lock().expect("browser slots");
            let later = state.waiting.contains_key(&slot);
            if result.is_ok() {
                if let Some(bytes) = bytes {
                    state.slots.insert(slot.clone(), bytes);
                } else {
                    state.slots.remove(&slot);
                }
            }
            if !later {
                state.completed.push((slot, result.map(drop)));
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
