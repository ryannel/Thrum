//! A game's `Music(..)` record plays once unless it says `loop_from` (GAME-SDK WP105.1, the swarm
//! game's E10). Each record is cooked by the cooker from a game's source tree and played through
//! AUDIO's mix rendered to a buffer, the mix a headless test's screen hears.

use thrum_asset::audio::MusicProduct;
use thrum_audio::{Config, Handle, SAMPLE_RATE};
use thrum_cook::Cooker;

use crate::music_layers::{config, save, track};
use crate::sound_support::{tone, wav};

/// Cook `theme.music.ron` beside a mono 330 Hz `theme.wav` this many half seconds long.
fn cooked(record: &str, halves: u32) -> Vec<u8> {
    let root = thrum_test_support::Scratch::new("music-plays-once");
    let config = config(&root);
    let frames = halves * SAMPLE_RATE / 2;
    save(
        &config,
        "theme.wav",
        &wav(&tone(SAMPLE_RATE, frames, &[330]), 1, SAMPLE_RATE, 1, 16),
    );
    save(&config, "theme.music.ron", record.as_bytes());
    let mut cooker = Cooker::open(config).expect("open the cooker");
    assert_eq!(cooker.cook_all().expect("cook the track").failed, []);
    track(&cooker).1
}

/// What the mix heard over one stretch: the track's position after it, and its loudest sample.
#[derive(Debug)]
struct Heard {
    position: Option<u32>,
    peak: f32,
}

/// A buffer mix playing one cooked track from its start.
struct Speaker {
    handle: Handle,
    mix: thrum_audio::Mix,
}

impl Speaker {
    fn playing(product: Vec<u8>) -> Self {
        let (mut handle, mut mix) = Handle::new(Config::default()).expect("a mix");
        mix.start_pulling();
        let track = handle
            .add_music_owned(product.into_boxed_slice())
            .expect("the mix takes the cooked track");
        handle.say_music(Some(track), 0.0).expect("play the track");
        handle.update();
        Self { handle, mix }
    }

    /// Pull this many frames, a tenth of a second at a time, as a device would.
    fn listen(&mut self, frames: u32) -> Heard {
        let mut peak = 0.0_f32;
        let mut left = frames as usize;
        while left > 0 {
            let chunk = left.min(SAMPLE_RATE as usize / 10);
            let mut samples = vec![0.0; chunk * 2];
            self.mix.pull(&mut samples);
            peak = samples
                .iter()
                .fold(peak, |peak, sample| peak.max(sample.abs()));
            self.handle.update();
            left -= chunk;
        }
        Heard {
            position: self.handle.record().music_position,
            peak,
        }
    }
}

const HALF: u32 = SAMPLE_RATE / 2;

#[test]
fn music_plays_once_with_no_loop_from() {
    let product = cooked("Music()", 1);
    let length = MusicProduct::open(&product).unwrap().layout().frames();
    assert_eq!(length, HALF, "half a second of track");
    assert_eq!(
        MusicProduct::open(&product).unwrap().layout().loop_point(),
        None,
        "a record with no loop_from cooks with no loop point"
    );
    let mut speaker = Speaker::playing(product);
    let early = speaker.listen(HALF / 2);
    assert_eq!(early.position, Some(HALF / 2), "{early:?}");
    assert!(early.peak > 0.1, "the track sounds: {early:?}");
    let end = speaker.listen(HALF / 2 - 4800);
    assert_eq!(end.position, Some(HALF - 4800), "{end:?}");
    assert!(
        end.peak > 0.1,
        "still sounding just before its end: {end:?}"
    );
    let after = speaker.listen(4800 + HALF);
    assert_eq!(after.position, None, "the track has ended: {after:?}");
    let silent = speaker.listen(SAMPLE_RATE);
    assert_eq!(silent.position, None, "{silent:?}");
    assert_eq!(
        silent.peak, 0.0,
        "and the mix is silent after it: {silent:?}"
    );
}

#[test]
fn music_plays_once_unless_loop_from_zero_loops_the_whole_track() {
    let product = cooked("Music(loop_from: 0.0)", 1);
    assert_eq!(
        MusicProduct::open(&product).unwrap().layout().loop_point(),
        Some(0)
    );
    let mut speaker = Speaker::playing(product);
    let heard = speaker.listen(3 * HALF + 4800);
    assert_eq!(
        heard.position,
        Some(4800),
        "a tenth of a second into its fourth play"
    );
    let still = speaker.listen(4800);
    assert!(
        still.peak > 0.1,
        "still playing after three times its length: {still:?}"
    );
}

#[test]
fn music_plays_once_unless_loop_from_eight_returns_to_second_eight() {
    let product = cooked("Music(loop_from: 8.0)", 18);
    let layout = MusicProduct::open(&product).unwrap().layout();
    assert_eq!(layout.frames(), 9 * SAMPLE_RATE);
    assert_eq!(layout.loop_point(), Some(8 * SAMPLE_RATE));
    let mut speaker = Speaker::playing(product);
    let heard = speaker.listen(9 * SAMPLE_RATE + HALF);
    assert_eq!(
        heard.position,
        Some(8 * SAMPLE_RATE + HALF),
        "half a second after second 8, half a second after its end"
    );
    let again = speaker.listen(SAMPLE_RATE);
    assert_eq!(again.position, Some(8 * SAMPLE_RATE + HALF), "{again:?}");
    assert!(again.peak > 0.1, "{again:?}");
}
