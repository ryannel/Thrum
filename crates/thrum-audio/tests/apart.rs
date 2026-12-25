//! Hearing the sources of a mix apart changes nothing, and together they are the mix.

use thrum_audio::{
    Config, Ear, Echo, Handle, Mix, Place, Play, Source, VoiceSettings, Volumes,
    diagnostics::layered_fixture,
};

use crate::support::{audio, mono};

#[derive(Default)]
struct Parts {
    sum: [f32; 2],
    seen: Vec<Source>,
    furthest: f32,
    frames: usize,
}

impl Ear for Parts {
    fn source(&mut self, source: Source, frame: [f32; 2]) {
        self.sum = std::array::from_fn(|side| self.sum[side] + frame[side]);
        if !self.seen.contains(&source) {
            self.seen.push(source);
        }
    }

    fn whole(&mut self, frame: [f32; 2]) {
        for (sum, whole) in std::mem::take(&mut self.sum).into_iter().zip(frame) {
            self.furthest = self.furthest.max((sum - whole).abs());
        }
        self.frames += 1;
    }
}

/// A placed play, a loop, two layers of music and a hall that answers.
fn scene() -> (Handle, Mix) {
    let (mut handle, mix) = audio(Config {
        echo: true,
        ..Config::default()
    });
    handle.set_volumes(Volumes {
        master: 0.8,
        music: 0.5,
        effects: 0.9,
    });
    handle.set_echo(Some(Echo {
        size: 14.0,
        answers: 0.2,
        wash: 0.5,
        tail: 2.0,
        treble: 16_000.0,
        ragged: 0.4,
    }));
    let sound = mono(&mut handle, (0..2000).map(|at| (at % 90) * 150).collect());
    let settings = VoiceSettings {
        place: Some(Place {
            position: [3.0, 0.0, -1.0],
            radius: 50.0,
        }),
        ..VoiceSettings::default()
    };
    handle.play(Play {
        settings,
        ..Play::new(sound, 1)
    });
    handle.start_emitter(sound, settings).expect("a loop");
    let track = layered_fixture(5000, Some(0), false, &["calm", "hunt"]);
    let track = handle.add_music(&track).expect("a track");
    handle
        .say_music_layers(Some(track), &[1.0, 0.3], 0.01)
        .expect("music");
    handle.update();
    (handle, mix)
}

#[test]
fn the_sources_of_a_mix_add_up_to_it_and_listening_to_them_changes_no_bit() {
    let (_handle, mut alone) = scene();
    let (_other, mut apart) = scene();
    let mut parts = Parts::default();
    let [mut plain, mut heard] = [(); 2].map(|()| vec![0.0; 9600]);
    alone.pull(&mut plain);
    for block in heard.chunks_mut(700) {
        apart.pull_apart(block, &mut parts);
    }
    assert!(
        plain
            .iter()
            .zip(&heard)
            .all(|(a, b)| a.to_bits() == b.to_bits())
    );
    assert_eq!(parts.frames, 4800);
    assert!(parts.furthest < 1e-5, "{}", parts.furthest);
    let kinds = |kind: fn(&Source) -> bool| parts.seen.iter().filter(|own| kind(own)).count();
    assert_eq!(kinds(|own| matches!(own, Source::Play(_))), 1);
    assert_eq!(kinds(|own| matches!(own, Source::Emitter(_))), 1);
    assert_eq!(kinds(|own| matches!(own, Source::Music(..))), 2);
    assert_eq!(kinds(|own| matches!(own, Source::Echo)), 1);
    let mut keys: Vec<_> = parts.seen.iter().map(|own| own.key()).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), 5);
}
