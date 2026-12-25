use std::sync::Arc;

use crate::{Config, Echo, Error, Handle, Listener, Mix, Place, VoiceSettings};

/// Frames between two pictures.
const PICTURE: usize = 800;
const PICTURES: usize = 64;

/// A camera that turns on the spot from its right to its left, past a sound that stands still
/// ahead of it. The sound starts on the listener's left and ends on its right; a wall comes
/// between them half way. The turn is worked out without a sine, so that every target takes the
/// same steps.
pub struct TurningRun {
    mix: Mix,
    handle: Handle,
    emitter: crate::EmitterId,
    frame: usize,
    echoes: bool,
}

impl TurningRun {
    /// Prepares the run.
    ///
    /// # Errors
    /// Returns an audio setup error.
    pub fn new() -> Result<Self, Error> {
        Self::prepare(false)
    }

    /// The same in a cave, which the wall turns into a room.
    ///
    /// # Errors
    /// Returns an audio setup error.
    pub fn echoing() -> Result<Self, Error> {
        Self::prepare(true)
    }

    fn prepare(echoes: bool) -> Result<Self, Error> {
        let (mut handle, mut mix) = Handle::new(Config {
            echo: echoes,
            ..Config::default()
        })?;
        // A square wave has treble for the distance and the wall to take.
        let samples: Arc<[i16]> = (0..960)
            .map(|frame| if frame / 40 % 2 == 0 { 12_000 } else { -12_000 })
            .collect();
        let sound = handle.add_sound(samples, 1)?;
        let emitter = handle.start_emitter(sound, settings(0.0))?;
        mix.start_pulling();
        Ok(Self {
            mix,
            handle,
            emitter,
            frame: 0,
            echoes,
        })
    }

    /// Writes up to the requested stereo frames, returning the number written.
    pub fn pull(&mut self, output: &mut [f32]) -> usize {
        let count = (PICTURE * PICTURES - self.frame).min(output.len() / 2);
        let mut written = 0;
        while written < count {
            if self.frame.is_multiple_of(PICTURE) {
                self.show(self.frame / PICTURE);
            }
            let frames = (PICTURE - self.frame % PICTURE).min(count - written);
            self.mix
                .pull(&mut output[written * 2..(written + frames) * 2]);
            written += frames;
            self.frame += frames;
        }
        written
    }

    #[expect(clippy::cast_precision_loss, reason = "a run has 64 pictures")]
    fn show(&mut self, picture: usize) {
        // The tangent of half the angle, from one to minus one.
        let half = 1.0 - 2.0 * picture as f32 / (PICTURES - 1) as f32;
        let [cos, sin] = [1.0 - half * half, 2.0 * half].map(|side| side / (1.0 + half * half));
        self.handle.set_listener(Listener {
            position: [0.0; 3],
            right: [cos, 0.0, sin],
            near: 1.0,
            air: 40.0,
        });
        let behind = f32::from(u8::from(picture >= PICTURES / 2));
        self.handle.set_emitter(self.emitter, settings(behind));
        if self.echoes {
            let cave = picture < PICTURES / 2;
            self.handle.set_echo(Some(if cave { CAVE } else { ROOM }));
        }
        self.handle.update();
    }
}

const CAVE: Echo = Echo {
    size: 9.0,
    answers: 0.45,
    wash: 0.7,
    tail: 3.5,
    treble: 3_500.0,
    ragged: 0.6,
};
const ROOM: Echo = Echo {
    size: 3.0,
    answers: 0.35,
    wash: 0.5,
    tail: 0.5,
    treble: 6_000.0,
    ragged: 0.3,
};

const fn settings(muffle: f32) -> VoiceSettings {
    VoiceSettings {
        volume: 1.0,
        pitch: 1.0,
        place: Some(Place {
            position: [0.0, 0.0, -4.0],
            radius: 20.0,
        }),
        muffle,
    }
}
