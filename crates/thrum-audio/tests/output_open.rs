#[cfg(target_os = "macos")]
use thrum_audio::{
    Config, Fate, Handle, Outcome, Play, VoiceSettings, Volumes,
    output::{AppleOutput, OutputError, OutputState},
};

#[cfg(target_os = "macos")]
use crate::support::{exact, mono, outcomes, pcm};

#[cfg(target_os = "macos")]
#[test]
fn failed_open_preserves_the_handle_and_starts_no_epoch() {
    let (mut handle, mix) = Handle::new(Config::default()).expect("valid configuration");
    let sound = mono(&mut handle, vec![2048]);
    let mut output = AppleOutput::stand_in(mix);
    assert_eq!(output.open(), Err(OutputError::Unavailable));
    assert_eq!(output.state(), (OutputState::WithoutDevice, 0));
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

#[cfg(target_os = "macos")]
#[test]
fn loss_closes_once_and_reopen_restores_current_emitter_and_music() {
    let config = Config::default();
    let (mut handle, mix) = Handle::new(config).expect("valid configuration");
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
    let mut output = AppleOutput::stand_in(mix);
    output.stand_in_set_device(1, true, true, false);
    output.stand_in_set_default(Some(1), false);
    output.open().expect("device opened");
    output.stand_in_pull(&mut [0.0; 512]);
    let play = Play {
        tick: Some(41),
        ..Play::new(sound, 31)
    };
    let pending = handle.play(play);
    output.stand_in_set_device(1, false, false, true);
    output.stand_in_set_default(None, true);
    assert_eq!(output.service(), Err(OutputError::Unavailable));
    for _ in 0..2 {
        assert_eq!(output.state(), (OutputState::WithoutDevice, 1));
        let mut silent = [1.0; 2];
        output.stand_in_pull(&mut silent);
        exact(silent, [0.0; 2]);
        assert_eq!(output.open(), Err(OutputError::Unavailable));
    }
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
    handle.update();
    let stopped = handle.play(play);
    assert_eq!(
        outcomes(&mut handle),
        [Outcome {
            number: stopped,
            event: 31,
            tick: Some(41),
            epoch: 1,
            fate: Fate::NothingPulling,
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
    assert_eq!(output.open(), Err(OutputError::Unavailable));
    assert_eq!(handle.record().epoch, 1);
    output.stand_in_set_device(2, true, true, false);
    output.stand_in_set_default(Some(2), true);
    output.open().expect("replacement opened");
    assert_eq!(output.state(), (OutputState::Running, 1));
    let mut resumed = vec![[0.0; 2]; config.ramp_frames as usize + 1];
    output.stand_in_pull(resumed.as_flattened_mut());
    exact(resumed[0], [0.0; 2]);
    exact(resumed[config.ramp_frames as usize], [pcm(4096); 2]);
    let recovered = handle.record();
    assert_eq!(recovered.current_track, Some(new_track));
    assert_eq!(recovered.voices, 1);
    assert_eq!(recovered.epoch, 1);

    // The replacement has a live music stream as well as the restored emitter.
    handle.set_volumes(Volumes::default());
    handle.update();
    let mut both = [[0.0; 2]; 256];
    output.stand_in_pull(both.as_flattened_mut());
    assert!(
        both.iter()
            .any(|frame| frame[0].to_bits() != pcm(4096).to_bits())
    );
    assert_eq!(outcomes(&mut handle), []);
}

#[cfg(target_os = "macos")]
#[test]
fn open_during_pending_loss_does_not_restart_a_suspended_output() {
    let (mut handle, mix) = Handle::new(Config::default()).expect("valid configuration");
    let sound = mono(&mut handle, vec![2048]);
    let mut output = AppleOutput::stand_in(mix);
    output.stand_in_set_device(1, true, true, false);
    output.stand_in_set_default(Some(1), false);
    output.open().expect("device opened");
    output.stand_in_pull(&mut [0.0; 32]);
    output.suspend().expect("owner suspended");
    output.stand_in_set_device(1, false, false, true);
    output.stand_in_set_default(None, true);
    assert_eq!(output.open(), Err(OutputError::Unavailable));
    assert_eq!(output.state(), (OutputState::WithoutDevice, 1));
    output.service().expect("loss already serviced by open");
    handle.update();
    let number = handle.play(Play {
        tick: Some(42),
        ..Play::new(sound, 32)
    });
    let record = handle.record();
    assert_eq!(
        (record.epoch, record.frames, record.pulling),
        (1, 16, false)
    );
    assert_eq!(
        outcomes(&mut handle),
        [Outcome {
            number,
            event: 32,
            tick: Some(42),
            epoch: 1,
            fate: Fate::NothingPulling,
        }]
    );
    output.stand_in_set_device(2, true, true, false);
    output.stand_in_set_default(Some(2), true);
    output.open().expect("replacement opened");
    assert_eq!(output.state(), (OutputState::Running, 1));
    output.stand_in_pull(&mut [0.0; 32]);
    assert_eq!(handle.record().frames, 32);
}
