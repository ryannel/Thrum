//! A mix that a device plays and one beside it that is kept, so that whoever asks what was heard in
//! a window or a page is answered from the same calls.

use thrum_hearing::Fact;

use super::{Answer, Backend, Ear, Echo, Heard, Mixer, Voice, kept::Kept};

/// The device's mix, whose answers count, and the kept one, which is told the same.
pub(super) struct Twin {
    device: Box<dyn Backend>,
    beside: Mixer,
    /// The kept mix's own number for each of the device's sounds, tracks and emitters.
    sounds: Vec<Option<usize>>,
    tracks: Vec<Option<usize>>,
    emitters: Vec<Option<usize>>,
}

fn of(numbers: &[Option<usize>], own: usize) -> Option<usize> {
    numbers.get(own).copied().flatten()
}

fn set(numbers: &mut Vec<Option<usize>>, own: usize, number: Option<usize>) {
    if numbers.len() <= own {
        numbers.resize(own + 1, None);
    }
    numbers[own] = number;
}

impl Twin {
    pub(super) fn new(device: Box<dyn Backend>, beside: Mixer) -> Self {
        Self {
            device,
            beside,
            sounds: Vec::new(),
            tracks: Vec::new(),
            emitters: Vec::new(),
        }
    }
}

impl Backend for Twin {
    fn add_sound(&mut self, product: &[u8]) -> Result<usize, String> {
        let own = self.device.add_sound(product)?;
        let number = self.beside.add_sound(product).ok();
        set(&mut self.sounds, own, number);
        Ok(own)
    }

    fn replace_sound(&mut self, sound: usize, product: &[u8]) -> Result<(), String> {
        if let Some(number) = of(&self.sounds, sound) {
            let _said_by_the_device = self.beside.replace_sound(number, product);
        }
        self.device.replace_sound(sound, product)
    }

    fn add_music(&mut self, product: &[u8]) -> Result<usize, String> {
        let own = self.device.add_music(product)?;
        let number = self.beside.add_music(product).ok();
        set(&mut self.tracks, own, number);
        Ok(own)
    }

    fn replace_music(&mut self, track: usize, product: &[u8]) -> Result<(), String> {
        if let Some(number) = of(&self.tracks, track) {
            let _said_by_the_device = self.beside.replace_music(number, product);
        }
        self.device.replace_music(track, product)
    }

    fn play(&mut self, sound: usize, voice: Voice, limit: Option<u16>, event: u64) {
        self.device.play(sound, voice, limit, event);
        if let Some(number) = of(&self.sounds, sound) {
            self.beside.play(number, voice, limit, event);
        }
    }

    fn start_emitter(&mut self, sound: usize, voice: Voice) -> Option<usize> {
        let own = self.device.start_emitter(sound, voice)?;
        let number = of(&self.sounds, sound);
        let number = number.and_then(|number| self.beside.start_emitter(number, voice));
        set(&mut self.emitters, own, number);
        Some(own)
    }

    fn set_emitter(&mut self, emitter: usize, voice: Voice) {
        self.device.set_emitter(emitter, voice);
        if let Some(number) = of(&self.emitters, emitter) {
            self.beside.set_emitter(number, voice);
        }
    }

    fn hold_emitter(&mut self, emitter: usize, held: bool) {
        self.device.hold_emitter(emitter, held);
        if let Some(number) = of(&self.emitters, emitter) {
            self.beside.hold_emitter(number, held);
        }
    }

    fn end_emitter(&mut self, emitter: usize) {
        self.device.end_emitter(emitter);
        if let Some(number) = of(&self.emitters, emitter) {
            self.beside.end_emitter(number);
        }
        set(&mut self.emitters, emitter, None);
    }

    fn loop_limit(&mut self, limit: usize) {
        self.device.loop_limit(limit);
        self.beside.loop_limit(limit);
    }

    fn listener(&mut self, ear: Ear) {
        self.device.listener(ear);
        self.beside.listener(ear);
    }

    fn echo(&mut self, echo: Option<Echo>) {
        self.device.echo(echo);
        self.beside.echo(echo);
    }

    fn music(&mut self, track: Option<usize>, gains: &[f32], fade: f32) -> Result<(), String> {
        match track {
            Some(track) => {
                if let Some(number) = of(&self.tracks, track) {
                    let _said_by_the_device = self.beside.music(Some(number), gains, fade);
                }
            }
            None => {
                let _said_by_the_device = self.beside.music(None, gains, fade);
            }
        }
        self.device.music(track, gains, fade)
    }

    fn volumes(&mut self, volumes: [f32; 3]) {
        self.device.volumes(volumes);
        self.beside.volumes(volumes);
    }

    fn update(&mut self) {
        self.device.update();
        self.beside.update();
        // The device's answers are the game's.
        drop(self.beside.answers());
    }

    fn run_to(&mut self, seconds: f64) {
        self.device.run_to(seconds);
        self.beside.run_to(seconds);
    }

    fn is_unheard(&self) -> bool {
        self.device.is_unheard()
    }

    fn answers(&mut self) -> Vec<Answer> {
        self.device.answers()
    }

    fn heard(&mut self) -> Heard {
        self.device.heard()
    }

    fn loops(&mut self) -> (usize, usize) {
        self.device.loops()
    }

    fn wants_record(&self) -> bool {
        self.device.wants_record()
    }

    fn set_record(&mut self, record: String) {
        self.device.set_record(record);
    }

    fn pull(&mut self, frames: usize) -> Option<Vec<[f32; 2]>> {
        self.device.pull(frames)
    }

    fn kept(&mut self) -> Option<&mut Kept> {
        self.beside.kept()
    }

    fn tell_play(&mut self, event: u64, fact: Fact) {
        self.beside.tell_play(event, fact);
    }

    fn tell_emitter(&mut self, emitter: usize, fact: Fact) {
        if let Some(number) = of(&self.emitters, emitter) {
            self.beside.tell_emitter(number, fact);
        }
    }

    fn tell_layer(&mut self, track: usize, layer: usize, fact: Fact) {
        if let Some(number) = of(&self.tracks, track) {
            self.beside.tell_layer(number, layer, fact);
        }
    }
}
