//! Chrome's mix: AUDIO's JavaScript handle, which the page makes before the game starts.
//!
//! The page sets `window.thrumAudio` to an `AudioHandle` and opens its output at the player's first
//! key or click. With `?sound-tap=<seconds>` it opens silenced with a tap, and the game publishes its
//! mix's record as `window.thrumSoundRecord` for a proof to read beside the tap.

use std::collections::HashMap;

use js_sys::{Array, BigInt, Function, Object, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};

use super::{Answer, Backend, Ear, Echo, Heard, Product, Products, Unheard, Voice};

/// AUDIO's handle in the page.
pub(crate) struct WebMixer {
    handle: JsValue,
    sounds: Vec<JsValue>,
    tracks: Vec<JsValue>,
    emitters: Vec<Option<JsValue>>,
    /// The plays the page's handle could not take, because its module has stopped.
    lost: Vec<Answer>,
    tapped: bool,
}

fn text(error: &JsValue) -> String {
    error
        .as_string()
        .or_else(|| {
            Reflect::get(error, &"message".into())
                .ok()
                .and_then(|message| message.as_string())
        })
        .unwrap_or_else(|| format!("{error:?}"))
}

fn set(object: &Object, key: &str, value: &JsValue) {
    drop(Reflect::set(object, &key.into(), value));
}

impl WebMixer {
    /// The page's handle, if it made one.
    pub(crate) fn from_page() -> Option<Self> {
        let window = web_sys::window()?;
        let handle = Reflect::get(&window, &"thrumAudio".into()).ok()?;
        if handle.is_undefined() || handle.is_null() {
            return None;
        }
        let tapped = Reflect::get(&window, &"thrumSoundTap".into())
            .ok()
            .and_then(|tap| tap.as_f64())
            .is_some_and(|seconds| seconds > 0.0);
        Some(Self {
            handle,
            sounds: Vec::new(),
            tracks: Vec::new(),
            emitters: Vec::new(),
            lost: Vec::new(),
            tapped,
        })
    }

    fn call(&self, name: &str, arguments: &[&JsValue]) -> Result<JsValue, String> {
        let method = Reflect::get(&self.handle, &name.into())
            .map_err(|error| text(&error))?
            .dyn_into::<Function>()
            .map_err(|_| format!("the page's sound handle has no {name}"))?;
        let list = Array::new();
        for argument in arguments {
            list.push(argument);
        }
        method
            .apply(&self.handle, &list)
            .map_err(|error| text(&error))
    }

    fn voice(voice: Voice) -> Object {
        let options = Object::new();
        set(&options, "volume", &voice.volume.into());
        set(&options, "pitch", &voice.pitch.into());
        set(&options, "muffle", &voice.muffle.into());
        if let Some((position, radius)) = voice.place {
            let place = Object::new();
            set(&place, "position", &point(position));
            set(&place, "radius", &radius.max(f32::EPSILON).into());
            set(&options, "place", &place);
        }
        options
    }
}

fn point([x, y, z]: [f32; 3]) -> Array {
    Array::of3(&x.into(), &y.into(), &z.into())
}

fn number(object: &JsValue, key: &str) -> f64 {
    Reflect::get(object, &key.into())
        .ok()
        .and_then(|value| value.as_f64())
        .unwrap_or_default()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the record's counts are whole numbers below 2^53"
)]
fn whole(value: f64) -> u64 {
    value.max(0.0) as u64
}

impl Backend for WebMixer {
    fn add_sound(&mut self, product: &[u8]) -> Result<usize, String> {
        let sound = self.call("addSound", &[&Uint8Array::from(product).into()])?;
        self.sounds.push(sound);
        Ok(self.sounds.len() - 1)
    }

    fn replace_sound(&mut self, sound: usize, product: &[u8]) -> Result<(), String> {
        self.call(
            "replaceSound",
            &[&self.sounds[sound], &Uint8Array::from(product).into()],
        )
        .map(drop)
    }

    fn add_music(&mut self, product: &[u8]) -> Result<usize, String> {
        let track = self.call("addMusic", &[&Uint8Array::from(product).into()])?;
        self.tracks.push(track);
        Ok(self.tracks.len() - 1)
    }

    fn replace_music(&mut self, track: usize, product: &[u8]) -> Result<(), String> {
        self.call(
            "replaceMusic",
            &[&self.tracks[track], &Uint8Array::from(product).into()],
        )
        .map(drop)
    }

    fn play(&mut self, sound: usize, voice: Voice, limit: Option<u16>, event: u64) {
        let options = Self::voice(voice);
        set(&options, "event", &BigInt::from(event).into());
        set(&options, "limit", &limit.unwrap_or(0).into());
        if self
            .call("play", &[&self.sounds[sound], &options.into()])
            .is_err()
        {
            self.lost.push((event, Some(Unheard::NoDevice)));
        }
    }

    fn start_emitter(&mut self, sound: usize, voice: Voice) -> Option<usize> {
        let emitter = self
            .call(
                "startEmitter",
                &[&self.sounds[sound], &Self::voice(voice).into()],
            )
            .ok()?;
        if let Some(free) = self.emitters.iter().position(Option::is_none) {
            self.emitters[free] = Some(emitter);
            Some(free)
        } else {
            self.emitters.push(Some(emitter));
            Some(self.emitters.len() - 1)
        }
    }

    fn set_emitter(&mut self, emitter: usize, voice: Voice) {
        if let Some(Some(id)) = self.emitters.get(emitter) {
            drop(self.call("setEmitter", &[id, &Self::voice(voice).into()]));
        }
    }

    fn hold_emitter(&mut self, emitter: usize, held: bool) {
        if let Some(Some(id)) = self.emitters.get(emitter) {
            drop(self.call("holdEmitter", &[id, &held.into()]));
        }
    }

    fn end_emitter(&mut self, emitter: usize) {
        if let Some(id) = self.emitters.get_mut(emitter).and_then(Option::take) {
            drop(self.call("endEmitter", &[&id]));
        }
    }

    fn loop_limit(&mut self, limit: usize) {
        let limit = u32::try_from(limit).unwrap_or(u32::MAX);
        drop(self.call("setEmitterLimit", &[&limit.into()]));
    }

    fn listener(&mut self, ear: Ear) {
        let options = Object::new();
        set(&options, "position", &point(ear.at));
        set(&options, "right", &point(ear.right));
        set(&options, "near", &ear.near.into());
        set(&options, "air", &ear.air.into());
        drop(self.call("setListener", &[&options.into()]));
    }

    fn echo(&mut self, echo: Option<Echo>) {
        let said = echo.map_or(JsValue::NULL, |echo| {
            let options = Object::new();
            for (key, value) in [
                ("size", echo.size),
                ("answers", echo.answers),
                ("wash", echo.wash),
                ("tail", echo.tail),
                ("treble", echo.treble),
                ("ragged", echo.ragged),
            ] {
                set(&options, key, &value.into());
            }
            options.into()
        });
        drop(self.call("setEcho", &[&said]));
    }

    fn music(&mut self, track: Option<usize>, gains: &[f32], fade: f32) -> Result<(), String> {
        let list = Array::new();
        for gain in gains {
            list.push(&(*gain).into());
        }
        let track = track.map_or(JsValue::NULL, |track| self.tracks[track].clone());
        self.call("sayMusic", &[&track, &fade.into(), &list.into()])
            .map(drop)
    }

    fn volumes(&mut self, [master, music, effects]: [f32; 3]) {
        let options = Object::new();
        set(&options, "master", &master.into());
        set(&options, "music", &music.into());
        set(&options, "effects", &effects.into());
        drop(self.call("setVolumes", &[&options.into()]));
    }

    fn update(&mut self) {
        drop(self.call("update", &[]));
    }

    fn answers(&mut self) -> Vec<Answer> {
        let mut answers = std::mem::take(&mut self.lost);
        let Ok(outcomes) = self.call("outcomes", &[]) else {
            return answers;
        };
        let answer = |outcome: JsValue| {
            let event = Reflect::get(&outcome, &"event".into()).ok()?;
            let event = u64::try_from(event.dyn_into::<BigInt>().ok()?).ok()?;
            let fate = Reflect::get(&outcome, &"fate".into()).ok()?.as_string()?;
            let why = match fate.as_str() {
                "started" => None,
                "limit" | "pool" | "queue full" => Some(Unheard::TooMany),
                "nothing pulling" | "interrupted" => Some(Unheard::NoDevice),
                _ => Some(Unheard::OutOfRange),
            };
            Some((event, why))
        };
        answers.extend(Array::from(&outcomes).iter().filter_map(answer));
        answers
    }

    fn loops(&mut self) -> (usize, usize) {
        let heard = self.heard();
        (heard.loops_in_range, heard.voiced_emitters)
    }

    fn heard(&mut self) -> Heard {
        let Ok(record) = self.call("record", &[]) else {
            return Heard::default();
        };
        let fates = Reflect::get(&record, &"fates".into()).unwrap_or(JsValue::NULL);
        let position = Reflect::get(&record, &"musicPosition".into())
            .ok()
            .and_then(|position| position.as_f64());
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a frame of a track and voice counts are small whole numbers"
        )]
        Heard {
            started: whole(number(&fates, "started")),
            limited: whole(number(&fates, "limit")),
            voices: number(&record, "voices") as usize,
            peak_voices: number(&record, "peakVoices") as usize,
            voiced_emitters: number(&record, "voicedEmitters") as usize,
            music_position: position.map(|position| position as u32),
            frames: whole(number(&record, "frames")),
            clipped_frames: whole(number(&record, "clippedFrames")),
            loops_in_range: number(&record, "eligibleEmitters") as usize,
            playing: Reflect::get(&record, &"pulling".into()).is_ok_and(|on| on.is_truthy()),
            ..Heard::default()
        }
    }

    fn wants_record(&self) -> bool {
        self.tapped
    }

    fn set_record(&mut self, record: String) {
        if let Some(window) = web_sys::window() {
            drop(Reflect::set(
                &window,
                &"thrumSoundRecord".into(),
                &record.into(),
            ));
        }
    }
}

/// The catalog's products from the page's cooked store, as each publication arrives.
pub(crate) struct Feed {
    remote: thrum_asset_gpu::RemoteFeed,
    names: Vec<(String, bool)>,
    sent: HashMap<String, thrum_asset::ContentHash>,
    seen: Option<thrum_asset::Head>,
}

impl Feed {
    pub(crate) fn new(feed: thrum_asset_gpu::RemoteFeed) -> Self {
        Self {
            remote: feed,
            names: Vec::new(),
            sent: HashMap::new(),
            seen: None,
        }
    }
}

impl Products for Feed {
    fn watch(&mut self, names: Vec<(String, bool)>) {
        self.names = names;
        self.seen = None;
    }

    fn poll(&mut self) -> Vec<Product> {
        let Some(generation) = self.remote.generation() else {
            return Vec::new();
        };
        let head = generation.head();
        if self.seen == Some(head) {
            return Vec::new();
        }
        self.seen = Some(head);
        let mut products = Vec::new();
        for (name, music) in &self.names {
            let Some(entry) = generation.resolve(name, &[thrum_asset::Profile::Portable]) else {
                continue;
            };
            if self.sent.get(name) == Some(&entry.product) {
                continue;
            }
            let Some(bytes) = generation.product(&entry.product) else {
                continue;
            };
            self.sent.insert(name.clone(), entry.product);
            products.push(Product {
                name: name.clone(),
                music: *music,
                bytes: bytes[..].into(),
            });
        }
        products
    }
}
