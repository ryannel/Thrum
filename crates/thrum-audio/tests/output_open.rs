use thrum_audio::{
    Config, Fate, Handle, Outcome, Play, VoiceSettings, Volumes,
    output::{OutputError, start_output, stop_output},
};

use crate::support::{exact, mono, outcomes, pcm, pull};

#[test]
fn failed_open_preserves_the_handle_and_starts_no_epoch() {
    let (mut handle, mut mix) = Handle::new(Config::default()).expect("valid configuration");
    let sound = mono(&mut handle, vec![2048]);
    assert_eq!(
        start_output(&mut mix, || Err(OutputError::Unavailable)),
        Err(OutputError::Unavailable)
    );
    handle.update();
    let number = handle.play(Play::new(sound, 19));
    assert_eq!(handle.record().frames, 0);
    assert_eq!(
        outcomes(&mut handle),
        [Outcome {
            number,
            event: 19,
            tick: None,
            epoch: 0,
            fate: Fate::NothingPulling,
        }]
    );
}

#[test]
fn loss_closes_once_and_reopen_restores_current_emitter_and_music() {
    let config = Config::default();
    let (mut handle, mut mix) = Handle::new(config).expect("valid configuration");
    let sound = mono(&mut handle, vec![8192; 1024]);
    let emitter = handle
        .start_emitter(sound, VoiceSettings::default())
        .expect("valid emitter");
    let track = handle
        .add_music(include_bytes!("fixtures/audio/track-a.music"))
        .expect("cooked track");
    let new_track = handle
        .add_music(include_bytes!("fixtures/audio/track-b.music"))
        .expect("cooked track");
    handle.say_music(Some(track), 0.0).expect("valid request");
    handle.update();
    start_output(&mut mix, || Ok(())).expect("device opened");
    pull(&mut mix, 256);
    let play = Play {
        tick: Some(41),
        ..Play::new(sound, 31)
    };
    let pending = handle.play(play);
    stop_output(&mut mix);
    stop_output(&mut mix);
    let lost = handle.record();
    assert_eq!((lost.epoch, lost.frames, lost.pulling), (1, 256, false));
    assert_eq!(
        outcomes(&mut handle),
        [Outcome {
            number: pending,
            event: 31,
            tick: Some(41),
            epoch: 0,
            fate: Fate::Interrupted,
        }]
    );

    handle.set_emitter(
        emitter,
        VoiceSettings {
            volume: 0.5,
            ..VoiceSettings::default()
        },
    );
    handle.set_volumes(Volumes {
        music: 0.0,
        ..Volumes::default()
    });
    handle
        .say_music(Some(new_track), 0.0)
        .expect("valid request");
    handle.update();
    assert_eq!(
        start_output(&mut mix, || Err(OutputError::Unavailable)),
        Err(OutputError::Unavailable)
    );
    assert_eq!(handle.record().epoch, 1);
    start_output(&mut mix, || Ok(())).expect("replacement opened");
    let resumed = pull(&mut mix, config.ramp_frames as usize + 1);
    exact(resumed[0], [0.0; 2]);
    exact(resumed[config.ramp_frames as usize], [pcm(4096); 2]);
    let recovered = handle.record();
    assert_eq!(recovered.current_track, Some(new_track));
    assert_eq!(recovered.voices, 1);
    assert_eq!(recovered.epoch, 1);
    assert_eq!(outcomes(&mut handle), []);
}
