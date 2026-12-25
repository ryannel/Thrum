mod emitters;
#[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
mod web;

use std::{
    cell::Cell,
    sync::{Arc, atomic::Ordering},
};

use rtrb::{Producer, RingBuffer};
use thrum_audio_format::{MAX_MUSIC_LAYERS, MusicLayout, MusicProduct, SoundProduct, qoa::Cursor};

use crate::{
    BlockFeed, Config, DEFAULT_FORWARD, EmitterId, Error, Fate, HeadphoneFallback, Listener, Mix,
    MusicId, Outcome, Play, PlayNumber, ProgressiveStatus, Record, SoundId, SpatialMode,
    VoiceSettings, Volumes,
    mix::{
        Command, EmitterVoice, StateChange,
        music::{MusicChange, Request, Selection},
        snapshot, tail_capacity,
    },
    record::{Outcomes, Transport},
    samples::{Clip, Samples},
    spatial,
    tracks::{Data, Progressive, Track, Tracks, Transfer},
};

use emitters::Emitters;

/// The ordered layer names of a cooked track, read from its header without adding it to a mix.
///
/// # Errors
/// Returns a product format error.
pub fn music_layer_names(product: &[u8]) -> Result<Vec<String>, Error> {
    let names = MusicLayout::open(product)?.layer_names(product);
    let names = names.ok_or(thrum_audio_format::AudioProductError::LayerNames)?;
    Ok(names.map(str::to_owned).collect())
}

/// The recording in a cooked sound, left and right, read without adding it to a mix.
///
/// # Errors
/// Returns a product format error.
pub fn sound_frames(product: &[u8]) -> Result<Vec<[f32; 2]>, Error> {
    let sound = SoundProduct::open(product)?;
    let sides = usize::from(sound.channels());
    let samples: Vec<f32> = sound
        .samples()
        .map(|sample| f32::from(sample) / 32_768.0)
        .collect();
    let frames = samples.chunks_exact(sides);
    Ok(frames.map(|frame| [frame[0], frame[sides - 1]]).collect())
}

/// Half a second of a layer of cooked music on both sides of where it goes round: its last frames, and
/// those from the place it plays again from. None for a track that plays once.
///
/// # Errors
/// Returns a product format error.
pub fn music_join(product: &[u8], layer: usize) -> Result<Option<[Vec<[f32; 2]>; 2]>, Error> {
    const BESIDE: u32 = crate::SAMPLE_RATE / 2;
    let layout = MusicProduct::open(product)?.layout();
    let Some(again) = layout.loop_point() else {
        return Ok(None);
    };
    let read = |from: u32| {
        let mut cursor = Cursor::seek_layer(layout, product, layer, from);
        std::iter::from_fn(|| cursor.as_mut()?.next_layer(layout, product, layer))
            .take(BESIDE as usize)
            .map(|frame| frame.map(|sample| f32::from(sample) / 32_768.0))
            .collect()
    };
    let end = layout.frames().saturating_sub(BESIDE).max(again);
    Ok(Some([read(end), read(again)]))
}

/// Game-side state and the single writer of audio commands.
pub struct Handle {
    config: Config,
    commands: Option<Producer<Command>>,
    transport: Arc<Transport>,
    samples: Samples,
    sounds: Vec<Option<(SoundId, usize)>>,
    next_sound: u64,
    next_play: u64,
    last_queued_play: Option<Outcome>,
    listener: Listener,
    forward: [f32; 3],
    spatial_mode: SpatialMode,
    headphone_fallback: Option<HeadphoneFallback>,
    sound_speed: Option<f32>,
    selected_listener: Option<u64>,
    prev_listener_pos: Option<[f32; 3]>,
    listener_discontinuity: bool,
    volumes: Volumes,
    buses: crate::Buses,
    echo: Option<crate::Echo>,
    pending_controls: [u64; CONTROLS],
    tracks: Tracks,
    track_slots: Vec<(usize, u32)>,
    next_track_key: u32,
    music: Option<MusicChange>,
    emitters: Emitters,
    emitter_state: Vec<EmitterState>,
    blocked_state: Option<usize>,
    state_writer: snapshot::Publisher,
    state_revision: u64,
    local_outcomes: Outcomes,
    outcome_scratch: Vec<(u64, Outcome)>,
    outcomes_read: [u64; 2],
    local_record: Record,
    #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
    web_outstanding: usize,
    #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
    web_outcomes_lost: u64,
    mix_record: Cell<Record>,
}

/// The states that are no emitter: the listener, the levels, the music and the echo.
pub(crate) const CONTROLS: usize = 4;

#[derive(Clone, Copy)]
struct SentEmitter {
    value: EmitterVersion,
    epoch: u64,
}

type EmitterVersion = Option<(EmitterId, u64)>;

#[derive(Clone, Copy, Default)]
struct EmitterState {
    sent: Option<SentEmitter>,
    published: EmitterVersion,
    changed_at: u64,
}

impl Handle {
    /// Creates the game and pulling halves. Call [Mix::start_pulling] to admit plays.
    ///
    /// # Errors
    /// Returns [Error::Config] for invalid capacity or tuning.
    pub fn new(config: Config) -> Result<(Self, Mix), Error> {
        let bank_capacity = config
            .commands
            .checked_add(config.sounds)
            .and_then(|count| count.checked_add(config.one_shots))
            .and_then(|count| count.checked_add(config.emitters.checked_mul(4)?))
            .and_then(|count| count.checked_add(tail_capacity(config)?))
            .and_then(|count| count.checked_add(2))
            .filter(|&count| count <= isize::MAX as usize / 256)
            .ok_or(Error::Config)?;
        if config.spatial.is_some_and(|spatial| !spatial.valid())
            || config.commands == 0
            || config.outcomes == 0
            || config.outcomes > isize::MAX as usize / 256
            || !(1..=MAX_MUSIC_LAYERS).contains(&config.music_layers)
            || config.ramp_frames == 0
            || !(0.0 < config.glide_step && config.glide_step <= 1.0)
            || !(0.0..1.0).contains(&config.knee)
            || !config.emitter_margin.is_finite()
            || config.emitter_margin < 0.0
        {
            return Err(Error::Config);
        }
        let samples = Samples::new(bank_capacity);
        // Each version is pinned by at most the desired state, its mailbox copies,
        // the command queue, the pending request or one of the three active streams.
        let tracks = Tracks::new(config.sounds + config.commands + 10);
        let (commands, receiver) = RingBuffer::new(config.commands);
        let transport = Arc::new(Transport::new(config.outcomes, 0));
        let (state_writer, state_reader) = snapshot::channel(config.emitters);
        let mix = Mix::new(
            config,
            receiver,
            Arc::clone(&transport),
            samples.bank(),
            tracks.bank(),
            state_reader,
        );
        let (spatial_mode, headphone_fallback) = config
            .spatial
            .map_or((SpatialMode::Stereo, None), |s| s.resolve(s.mode));
        let sound_speed = config.spatial.and_then(|s| s.sound_speed);
        Ok((
            Self {
                config,
                commands: Some(commands),
                transport,
                samples,
                sounds: vec![None; config.sounds],
                next_sound: 0,
                next_play: 0,
                last_queued_play: None,
                listener: Listener::default(),
                forward: DEFAULT_FORWARD,
                spatial_mode,
                headphone_fallback,
                sound_speed,
                selected_listener: None,
                prev_listener_pos: None,
                listener_discontinuity: false,
                volumes: Volumes::default(),
                buses: crate::Buses::default(),
                echo: None,
                pending_controls: [0; CONTROLS],
                tracks,
                track_slots: Vec::with_capacity(config.sounds),
                next_track_key: 0,
                music: None,
                emitters: Emitters::new(config.emitters),
                emitter_state: vec![EmitterState::default(); config.emitters],
                blocked_state: None,
                state_writer,
                state_revision: 0,
                local_outcomes: Outcomes::new(config.outcomes),
                outcome_scratch: Vec::with_capacity(config.outcomes * 2),
                outcomes_read: [0; 2],
                local_record: Record::default(),
                #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
                web_outstanding: 0,
                #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
                web_outcomes_lost: 0,
                mix_record: Cell::default(),
            },
            mix,
        ))
    }

    /// Registers owned interleaved 48 kHz PCM with one or two channels, without copying it.
    ///
    /// # Errors
    /// Returns a typed validation error or [Error::SoundTableFull].
    pub fn add_sound(&mut self, samples: Arc<[i16]>, channels: u8) -> Result<SoundId, Error> {
        self.insert_sound(Clip::new(samples, channels)?)
    }

    /// Registers the PCM from a validated sound product.
    ///
    /// # Errors
    /// Returns a product validation error or [Error::SoundTableFull].
    pub fn add_cooked_sound(&mut self, product: &[u8]) -> Result<SoundId, Error> {
        self.insert_sound(Clip::cooked(&SoundProduct::open(product)?))
    }

    fn insert_sound(&mut self, clip: Clip) -> Result<SoundId, Error> {
        let slot = self
            .sounds
            .iter()
            .position(Option::is_none)
            .ok_or(Error::SoundTableFull)?;
        self.next_sound += 1;
        let identity = SoundId(self.next_sound);
        self.sounds[slot] = Some((identity, self.samples.add(clip)));
        Ok(identity)
    }

    /// Replaces a sound for future voices. Existing voices retain their original samples.
    ///
    /// # Errors
    /// Returns a typed validation error or [Error::UnknownSound].
    pub fn replace_sound(
        &mut self,
        sound: SoundId,
        samples: Arc<[i16]>,
        channels: u8,
    ) -> Result<(), Error> {
        self.replace_clip(sound, Clip::new(samples, channels)?)
    }

    /// Replaces a sound with a cooked product. Active voices keep their original samples.
    ///
    /// # Errors
    /// Returns a product validation error or [Error::UnknownSound].
    pub fn replace_cooked_sound(&mut self, sound: SoundId, product: &[u8]) -> Result<(), Error> {
        self.replace_clip(sound, Clip::cooked(&SoundProduct::open(product)?))
    }

    fn replace_clip(&mut self, sound: SoundId, clip: Clip) -> Result<(), Error> {
        let index = self.sound_index(sound).ok_or(Error::UnknownSound)?;
        let replacement = (sound, self.samples.add(clip));
        let (_, retired) = self.sounds[index]
            .replace(replacement)
            .ok_or(Error::UnknownSound)?;
        self.samples.retire(retired);
        // The stopped mix may open before another game update. Its first voice must
        // resolve the new registration; an existing voice keeps its original lease.
        self.publish_state();
        Ok(())
    }

    /// Removes a sound and ends its emitters. One-shots already submitted can finish.
    ///
    /// # Errors
    /// Returns [Error::UnknownSound] if it is no longer registered.
    pub fn remove_sound(&mut self, sound: SoundId) -> Result<(), Error> {
        let index = self.sound_index(sound).ok_or(Error::UnknownSound)?;
        let (_, retired) = self.sounds[index].take().ok_or(Error::UnknownSound)?;
        self.samples.retire(retired);
        self.emitters.remove_sound(sound);
        self.publish_state();
        self.flush_state();
        Ok(())
    }

    fn sound_index(&self, sound: SoundId) -> Option<usize> {
        self.sounds
            .iter()
            .position(|slot| slot.is_some_and(|(key, _)| key == sound))
    }

    fn sample_index(&self, sound: SoundId) -> Option<usize> {
        self.sounds[self.sound_index(sound)?].map(|(_, samples)| samples)
    }

    fn sound_frames(&self, sound: SoundId) -> u32 {
        self.sample_index(sound)
            .map_or(0, |slot| self.samples.get(slot).frames)
    }

    fn current_mix_frames(&self) -> u64 {
        if let Some(record) = self.transport.stats.read() {
            self.mix_record.set(record);
        }
        self.mix_record.get().frames
    }

    fn default_priority(&self) -> i32 {
        self.config.crowd.map_or(0, |c| c.default_priority)
    }

    fn default_speech_priority(&self) -> i32 {
        self.config.crowd.map_or(0, |c| c.speech_priority)
    }

    /// Requests one play and returns its number immediately.
    pub fn play(&mut self, play: Play) -> PlayNumber {
        let priority = self.default_priority();
        self.play_routed(play, false, priority)
    }

    /// Requests one play with an explicit priority for crowded-mix selection.
    pub fn play_with_priority(&mut self, play: Play, priority: i32) -> PlayNumber {
        self.play_routed(play, false, priority)
    }

    /// Requests a play on the speech bus, including its release.
    pub fn play_speech(&mut self, play: Play) -> PlayNumber {
        let priority = self.default_speech_priority();
        self.play_routed(play, true, priority)
    }

    /// Requests a play on the speech bus with an explicit priority for crowded-mix selection.
    pub fn play_speech_with_priority(&mut self, play: Play, priority: i32) -> PlayNumber {
        self.play_routed(play, true, priority)
    }

    pub(crate) fn play_routed(
        &mut self,
        mut play: Play,
        speech: bool,
        priority: i32,
    ) -> PlayNumber {
        self.finish_closed_connection();
        self.samples.collect();
        self.tracks.collect();
        self.next_play += 1;
        let number = PlayNumber(self.next_play);
        let (epoch, pulling) = self.transport.state();
        let base = Outcome {
            number,
            event: play.event,
            tick: play.tick,
            epoch,
            fate: Fate::Started,
        };
        let failure = if let Some(index) = self.sample_index(play.sound)
            && self.validate_settings(&mut play.settings)
        {
            if !pulling {
                Fate::NothingPulling
            } else if self.send_transient(Command::Play(
                play,
                base,
                self.samples.lease(index),
                speech,
                priority,
            )) {
                self.last_queued_play = Some(base);
                return number;
            } else {
                Fate::QueueFull
            }
        } else {
            self.local_record.bad_values += 1;
            Fate::BadValue
        };
        self.finish_local(base, failure);
        debug_assert!(
            spatial::settings_finite(play.settings),
            "nonfinite audio voice settings"
        );
        number
    }

    fn finish_local(&mut self, outcome: Outcome, fate: Fate) {
        self.local_record.fates[fate as usize] += 1;
        let serial = self.transport.serial.fetch_add(1, Ordering::SeqCst);
        self.local_outcomes
            .push(serial, Outcome { fate, ..outcome });
    }

    fn unread_play(&self) -> Option<Outcome> {
        let drained = self.transport.last_drained_play()?;
        self.last_queued_play.filter(|play| play.number.0 > drained)
    }

    fn finish_closed_connection(&mut self) {
        if self.transport.last_drained_play().is_none() {
            return;
        }
        if let Some(play) = self.unread_play() {
            self.finish_local(play, Fate::Interrupted);
        }
        self.last_queued_play = None;
        // Release the producer so the abandoned ring cannot keep the last sample lease pinned.
        self.commands = None;
    }

    /// Requests a ramp to silence for a sounding one-shot. Returns whether it was queued.
    pub fn stop_play(&mut self, number: PlayNumber) -> bool {
        self.finish_closed_connection();
        self.send_transient(Command::Stop(number))
    }

    /// Adds an emitter to the scene. Its voice is selected on the next update.
    ///
    /// # Errors
    /// Returns [Error::UnknownSound] or [Error::EmitterSettings] for invalid setup.
    pub fn start_emitter(
        &mut self,
        sound: SoundId,
        settings: VoiceSettings,
    ) -> Result<EmitterId, Error> {
        let priority = self.default_priority();
        self.start_emitter_with_priority(sound, settings, priority)
    }

    /// Adds an emitter with an explicit priority for crowded-mix selection.
    ///
    /// # Errors
    /// Returns [Error::UnknownSound] or [Error::EmitterSettings] for invalid setup.
    pub fn start_emitter_with_priority(
        &mut self,
        sound: SoundId,
        mut settings: VoiceSettings,
        priority: i32,
    ) -> Result<EmitterId, Error> {
        self.sample_index(sound).ok_or(Error::UnknownSound)?;
        if !self.validate_settings(&mut settings) {
            self.local_record.bad_values += 1;
            debug_assert!(
                spatial::settings_finite(settings),
                "nonfinite audio voice settings"
            );
            return Err(Error::EmitterSettings);
        }
        let mix_frames = if self.config.crowd.is_some() {
            self.current_mix_frames()
        } else {
            0
        };
        Ok(self.emitters.start(sound, settings, priority, mix_frames))
    }

    /// Lets at most this many emitters sound together, up to [Config::emitters]. The loudest
    /// keep their voices at the next update.
    pub fn set_emitter_limit(&mut self, limit: usize) {
        self.emitters.set_limit(limit);
    }

    /// Changes an emitter's crowded-mix priority without disturbing its loop phase.
    pub fn set_emitter_priority(&mut self, emitter: EmitterId, priority: i32) {
        if let Some(entry) = self.emitters.get_mut(emitter) {
            entry.priority = priority;
        }
    }

    /// Sets the emitter's volume, pitch and place together.
    pub fn set_emitter(&mut self, emitter: EmitterId, mut settings: VoiceSettings) {
        if self.validate_settings(&mut settings) {
            let crowd = self.config.crowd.is_some();
            let mix_frames = if crowd { self.current_mix_frames() } else { 0 };
            let frames = if crowd {
                self.emitters
                    .get(emitter)
                    .map_or(0, |e| self.sound_frames(e.sound))
            } else {
                0
            };
            if let Some(entry) = self.emitters.get_mut(emitter) {
                if crowd && entry.effective_pitch.to_bits() != settings.pitch.to_bits() {
                    entry.sync_phase(mix_frames, frames);
                }
                if settings.place.is_none() {
                    entry.prev_position = None;
                }
                entry.settings = settings;
                entry.effective_pitch = settings.pitch;
                entry.revision += 1;
            }
        } else {
            self.local_record.bad_values += 1;
            debug_assert!(
                spatial::settings_finite(settings),
                "nonfinite audio voice settings"
            );
        }
    }

    /// Moves an emitter or clears its place.
    pub fn move_emitter(&mut self, emitter: EmitterId, place: Option<crate::Place>) {
        if spatial::place_valid(place) {
            let crowd = self.config.crowd.is_some();
            let mix_frames = if crowd { self.current_mix_frames() } else { 0 };
            let frames = if crowd {
                self.emitters
                    .get(emitter)
                    .map_or(0, |e| self.sound_frames(e.sound))
            } else {
                0
            };
            if let Some(entry) = self.emitters.get_mut(emitter) {
                if place.is_none() {
                    if crowd && entry.effective_pitch.to_bits() != entry.settings.pitch.to_bits() {
                        entry.sync_phase(mix_frames, frames);
                    }
                    entry.prev_position = None;
                    entry.effective_pitch = entry.settings.pitch;
                }
                entry.settings.place = place;
                entry.revision += 1;
            }
        } else {
            self.local_record.bad_values += 1;
            debug_assert!(spatial::place_finite(place), "nonfinite emitter place");
        }
    }

    /// Moves an emitter discontinuously so the next motion update discards the jump.
    pub fn teleport_emitter(&mut self, emitter: EmitterId, place: Option<crate::Place>) {
        if spatial::place_valid(place) {
            let crowd = self.config.crowd.is_some();
            let mix_frames = if crowd { self.current_mix_frames() } else { 0 };
            let frames = if crowd {
                self.emitters
                    .get(emitter)
                    .map_or(0, |e| self.sound_frames(e.sound))
            } else {
                0
            };
            if let Some(entry) = self.emitters.get_mut(emitter) {
                if place.is_none() {
                    if crowd && entry.effective_pitch.to_bits() != entry.settings.pitch.to_bits() {
                        entry.sync_phase(mix_frames, frames);
                    }
                    entry.prev_position = None;
                    entry.effective_pitch = entry.settings.pitch;
                }
                entry.settings.place = place;
                entry.discontinuity = true;
                entry.revision += 1;
            }
        } else {
            self.local_record.bad_values += 1;
            debug_assert!(spatial::place_finite(place), "nonfinite emitter place");
        }
    }

    /// Holds or releases a loop at its current sample position.
    pub fn hold_emitter(&mut self, emitter: EmitterId, held: bool) {
        let crowd = self.config.crowd.is_some();
        let mix_frames = if crowd { self.current_mix_frames() } else { 0 };
        let frames = if crowd {
            self.emitters
                .get(emitter)
                .map_or(0, |e| self.sound_frames(e.sound))
        } else {
            0
        };
        if let Some(entry) = self.emitters.get_mut(emitter)
            && entry.held != held
        {
            if crowd {
                entry.sync_phase(mix_frames, frames);
            }
            entry.held = held;
            entry.revision += 1;
        }
    }

    /// Ends an emitter, ramping out its voice if one was present.
    pub fn end_emitter(&mut self, emitter: EmitterId) {
        if self.emitters.end(emitter) && !self.transport.state().1 {
            // An ended emitter must be absent even if no frame update ran while stopped.
            self.publish_state();
        }
    }

    /// Sets the spatial reference frame for all voices.
    pub fn set_listener(&mut self, listener: Listener) {
        if let Some(listener) = spatial::normalized(listener) {
            self.listener = listener;
            self.forward = spatial::default_forward_for(listener.right, self.forward);
            self.publish_state();
            self.try_control(
                0,
                StateChange::Listener(listener, self.forward, self.spatial_mode),
            );
        } else {
            self.local_record.bad_values += 1;
            debug_assert!(
                spatial::listener_finite(listener),
                "nonfinite audio listener"
            );
        }
    }

    /// Sets the listener with an explicit forward direction perpendicular to right.
    pub fn set_listener_oriented(&mut self, listener: Listener, forward: [f32; 3]) {
        if let Some(listener) = spatial::normalized(listener)
            && let Some(forward) = spatial::normalize_forward(listener.right, forward)
        {
            self.listener = listener;
            self.forward = forward;
            self.publish_state();
            self.try_control(
                0,
                StateChange::Listener(listener, forward, self.spatial_mode),
            );
        } else {
            self.local_record.bad_values += 1;
            debug_assert!(
                spatial::listener_finite(listener) && forward.into_iter().all(f32::is_finite),
                "nonfinite audio listener or forward"
            );
        }
    }

    /// Teleports the listener so the next motion update discards the jump.
    pub fn teleport_listener(&mut self, listener: Listener, forward: [f32; 3]) {
        if let Some(listener) = spatial::normalized(listener)
            && let Some(forward) = spatial::normalize_forward(listener.right, forward)
        {
            self.listener = listener;
            self.forward = forward;
            self.listener_discontinuity = true;
            self.publish_state();
            self.try_control(
                0,
                StateChange::Listener(listener, forward, self.spatial_mode),
            );
        } else {
            self.local_record.bad_values += 1;
            debug_assert!(
                spatial::listener_finite(listener) && forward.into_iter().all(f32::is_finite),
                "nonfinite audio listener or forward"
            );
        }
    }

    /// Selects the one active listener by identity. Switching identities discards the jump.
    pub fn select_listener(&mut self, id: u64, listener: Listener, forward: [f32; 3]) {
        if let Some(listener) = spatial::normalized(listener)
            && let Some(forward) = spatial::normalize_forward(listener.right, forward)
        {
            if self.selected_listener != Some(id) {
                self.selected_listener = Some(id);
                self.listener_discontinuity = true;
            }
            self.listener = listener;
            self.forward = forward;
            self.publish_state();
            self.try_control(
                0,
                StateChange::Listener(listener, forward, self.spatial_mode),
            );
        } else {
            self.local_record.bad_values += 1;
            debug_assert!(
                spatial::listener_finite(listener) && forward.into_iter().all(f32::is_finite),
                "nonfinite audio listener or forward"
            );
        }
    }

    /// Updates the listener only when `id` is the selected listener (or none is selected yet).
    /// Returns false without changing state for a second view.
    pub fn update_listener_view(&mut self, id: u64, listener: Listener, forward: [f32; 3]) -> bool {
        if self
            .selected_listener
            .is_some_and(|selected| selected != id)
        {
            return false;
        }
        self.select_listener(id, listener, forward);
        true
    }

    /// Requests stereo or headphone spatialisation and returns the active mode.
    pub fn set_spatial_mode(&mut self, requested: SpatialMode) -> SpatialMode {
        let (active, fallback) = if let Some(spatial) = self.config.spatial {
            spatial.resolve(requested)
        } else {
            (
                SpatialMode::Stereo,
                (requested == SpatialMode::Headphones).then_some(HeadphoneFallback::Disabled),
            )
        };
        self.headphone_fallback = fallback;
        if self.spatial_mode != active {
            self.spatial_mode = active;
            self.publish_state();
            self.try_control(
                0,
                StateChange::Listener(self.listener, self.forward, self.spatial_mode),
            );
        }
        active
    }

    /// Returns the active spatial output mode.
    pub fn spatial_mode(&self) -> SpatialMode {
        self.spatial_mode
    }

    /// Returns why the last headphone request fell back to stereo, if it did.
    pub fn headphone_fallback(&self) -> Option<HeadphoneFallback> {
        self.headphone_fallback
    }

    /// Returns the latest normalized listener forward direction.
    pub fn listener_forward(&self) -> [f32; 3] {
        self.forward
    }

    /// Sets the speed of sound in game units per second for Doppler, or None to disable Doppler.
    pub fn set_sound_speed(&mut self, speed: Option<f32>) {
        if speed.is_some_and(|c| !c.is_finite() || c <= 0.0) {
            self.local_record.bad_values += 1;
            debug_assert!(
                speed.is_none_or(f32::is_finite),
                "nonfinite audio sound speed"
            );
            return;
        }
        self.sound_speed = speed;
    }

    /// Registers a complete cooked track without decoding it into memory.
    ///
    /// # Errors
    /// Returns a product validation error or [Error::MusicTableFull].
    pub fn add_music(&mut self, product: &[u8]) -> Result<MusicId, Error> {
        self.check_track_capacity()?;
        let layout = MusicProduct::open(product)?.layout();
        self.check_layer_capacity(layout)?;
        self.insert_track(
            Data::Complete {
                layout,
                bytes: product.into(),
            },
            0,
        )
    }

    /// Registers owned compressed bytes without making a second copy.
    ///
    /// # Errors
    /// Returns a product validation error or [Error::MusicTableFull].
    pub fn add_music_owned(&mut self, product: Box<[u8]>) -> Result<MusicId, Error> {
        self.check_track_capacity()?;
        let layout = MusicProduct::open(&product)?.layout();
        self.check_layer_capacity(layout)?;
        self.insert_track(
            Data::Complete {
                layout,
                bytes: product,
            },
            0,
        )
    }

    /// The registered track's layer names in order. A legacy track has one empty name.
    ///
    /// # Errors
    /// Returns [Error::UnknownMusic] for an unregistered track.
    pub fn music_layers(
        &self,
        track: MusicId,
    ) -> Result<impl ExactSizeIterator<Item = &str>, Error> {
        let data = &self.tracks.get(self.track_slot(track)?).data;
        data.layout()
            .layer_names(data.bytes())
            .ok_or(thrum_audio_format::AudioProductError::LayerNames.into())
    }

    /// Replaces a recording without changing its track identity. If it is current,
    /// the new recording starts from its beginning with a one-second cross-fade.
    ///
    /// # Errors
    /// Refuses an unknown identity, invalid product or a different ordered list of names.
    pub fn replace_music(&mut self, track: MusicId, product: &[u8]) -> Result<(), Error> {
        let old_slot = self.track_slot(track)?;
        let layout = MusicProduct::open(product)?.layout();
        if self.music_layers(track)?.ne(layout
            .layer_names(product)
            .ok_or(thrum_audio_format::AudioProductError::LayerNames)?)
        {
            return Err(Error::MusicLayerNames);
        }
        self.check_layer_capacity(layout)?;
        let slot = self.store_track(Data::Complete {
            layout,
            bytes: product.into(),
        })?;
        self.track_slots[track.index()] = (slot, 0);
        if let Some(previous) = &self.music
            && previous
                .request
                .selection
                .as_ref()
                .is_some_and(|s| s.id == track)
        {
            let gains = previous.request.gains;
            let say = previous.replaces_say.unwrap_or(previous.number);
            self.send_music(Some(track), gains, crate::SAMPLE_RATE, Some(say));
        }
        self.tracks.retire(old_slot);
        Ok(())
    }

    /// Starts an ordered transfer. The first piece must contain the complete headers and layer names.
    /// PCM becomes available when the next slice of every layer has arrived.
    ///
    /// # Errors
    /// Returns a format or storage error, or [Error::MusicTableFull].
    pub fn begin_music(&mut self, first_piece: &[u8]) -> Result<MusicId, Error> {
        self.check_track_capacity()?;
        let (track, next) = Self::music_transfer(first_piece, self.config.music_layers)?;
        self.insert_track(track, next)
    }

    pub(crate) fn music_transfer(
        first_piece: &[u8],
        capacity: usize,
    ) -> Result<(Data, u32), Error> {
        let layout = MusicLayout::open(first_piece)?;
        if layout.layers() > capacity {
            return Err(Error::MusicLayerCapacity);
        }
        layout.validate_prefix(first_piece, 0)?;
        let mut next = 0;
        let transfer = Transfer::new(layout)?;
        transfer.append(first_piece, &mut next)?;
        Ok((Data::Arriving(transfer), next))
    }

    /// Appends the next bytes of a track opened by [Self::begin_music].
    ///
    /// # Errors
    /// Returns an unknown track, complete track, or product format error. A rejected
    /// piece leaves the published prefix and append position unchanged.
    pub fn append_music(&mut self, track: MusicId, piece: &[u8]) -> Result<(), Error> {
        let (slot, next) = self
            .track_slots
            .get_mut(track.index())
            .ok_or(Error::UnknownMusic)?;
        let Data::Arriving(transfer) = &self.tracks.get(*slot).data else {
            return Err(Error::CompleteMusic);
        };
        transfer.append(piece, next)?;
        Ok(())
    }

    /// Opens a cooked single- or multi-layer track for bounded-block progressive playback from its
    /// validated header alone. Retained queue storage is bounded by `block_capacity` stretches.
    ///
    /// # Errors
    /// Returns a format, layer-capacity, block-capacity, or table-full error.
    pub fn open_progressive_music(
        &mut self,
        header: &[u8],
        block_capacity: usize,
    ) -> Result<MusicId, Error> {
        self.check_track_capacity()?;
        let layout = MusicLayout::open(header)?;
        self.check_layer_capacity(layout)?;
        let queue = Progressive::new(layout, header, block_capacity)?;
        self.insert_track(Data::Progressive(queue), 0)
    }

    /// Validates and enqueues the next multi-layer QOA stretch block for a progressive track.
    /// Returns [BlockFeed::Full] immediately without blocking when the bounded queue is full.
    ///
    /// # Errors
    /// Returns [Error::UnknownMusic], [Error::NotProgressiveMusic], or a product validation error.
    /// A corrupt block leaves previously queued blocks intact.
    pub fn feed_music_block(&mut self, track: MusicId, block: &[u8]) -> Result<BlockFeed, Error> {
        let (feed, _) = self.feed_music_block_inner(track, block)?;
        Ok(feed)
    }

    pub(crate) fn feed_music_block_inner(
        &mut self,
        track: MusicId,
        block: &[u8],
    ) -> Result<(BlockFeed, u32), Error> {
        let slot = self.track_slot(track)?;
        let Data::Progressive(queue) = &self.tracks.get(slot).data else {
            return Err(Error::NotProgressiveMusic);
        };
        let result = queue.push(block)?;
        self.local_record.music_block_high_water = self
            .local_record
            .music_block_high_water
            .max(queue.high_water());
        Ok(result)
    }

    /// Reports occupancy, high-water mark, retained block storage and the next byte range to feed.
    ///
    /// # Errors
    /// Returns [Error::UnknownMusic] or [Error::NotProgressiveMusic].
    pub fn progressive_music_status(&self, track: MusicId) -> Result<ProgressiveStatus, Error> {
        let slot = self.track_slot(track)?;
        let Data::Progressive(queue) = &self.tracks.get(slot).data else {
            return Err(Error::NotProgressiveMusic);
        };
        Ok(queue.status())
    }

    fn track_slot(&self, track: MusicId) -> Result<usize, Error> {
        self.track_slots
            .get(track.index())
            .map(|&(slot, _)| slot)
            .ok_or(Error::UnknownMusic)
    }

    fn store_track(&mut self, data: Data) -> Result<usize, Error> {
        let key = self
            .next_track_key
            .checked_add(1)
            .ok_or(Error::MusicTableFull)?;
        let slot = self
            .tracks
            .try_add(Track { key, data })
            .ok_or(Error::MusicTableFull)?;
        self.next_track_key = key;
        Ok(slot)
    }

    fn check_layer_capacity(&self, layout: MusicLayout) -> Result<(), Error> {
        if layout.layers() > self.config.music_layers {
            return Err(Error::MusicLayerCapacity);
        }
        Ok(())
    }

    fn check_track_capacity(&self) -> Result<(), Error> {
        if self.track_slots.len() == self.config.sounds {
            return Err(Error::MusicTableFull);
        }
        Ok(())
    }

    fn insert_track(&mut self, track: Data, next: u32) -> Result<MusicId, Error> {
        let id = MusicId(self.track_slots.len());
        let slot = self.store_track(track)?;
        self.track_slots.push((slot, next));
        Ok(id)
    }

    /// Sets the current music track, or fades to silence, with all layer gains at one.
    ///
    /// # Panics
    /// A nonfinite fade time asserts in a debug build after recording the bad value.
    ///
    /// # Errors
    /// Returns [Error::UnknownMusic] for an unregistered track or [Error::FadeTime].
    pub fn say_music(&mut self, track: Option<MusicId>, fade_seconds: f64) -> Result<(), Error> {
        self.say_music_layers(track, &[], fade_seconds)
    }

    /// Sets the music with one gain per layer, or all ones for an empty slice.
    /// Finite gains are clamped to 0 through 1. Unchanged targets keep their existing moves.
    ///
    /// # Panics
    /// A nonfinite gain or fade time asserts in a debug build after recording the bad value.
    ///
    /// # Errors
    /// Refuses an unknown track, a malformed gain list or an invalid fade time.
    pub fn say_music_layers(
        &mut self,
        track: Option<MusicId>,
        layer_gains: &[f32],
        fade_seconds: f64,
    ) -> Result<(), Error> {
        if !fade_seconds.is_finite() {
            self.local_record.bad_values += 1;
            debug_assert!(false, "nonfinite music fade time");
            return Err(Error::FadeTime);
        }
        if layer_gains.iter().any(|gain| !gain.is_finite()) {
            self.local_record.bad_values += 1;
            debug_assert!(false, "nonfinite music layer gain");
            return Err(Error::MusicLayerGains);
        }
        let layers = track
            .map(|id| {
                self.track_slot(id)
                    .map(|slot| self.tracks.get(slot).data.layout().layers())
            })
            .transpose()?
            .unwrap_or(0);
        if !layer_gains.is_empty() && layer_gains.len() != layers {
            return Err(Error::MusicLayerGains);
        }
        let frames = (fade_seconds * f64::from(crate::SAMPLE_RATE)).round();
        if fade_seconds < 0.0 || frames > f64::from(u32::MAX) {
            return Err(Error::FadeTime);
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "rounded frame count was validated"
        )]
        let frames = (frames as u32).max(self.config.ramp_frames);
        let mut gains = [1.0; MAX_MUSIC_LAYERS];
        for (out, gain) in gains.iter_mut().zip(layer_gains) {
            let bounded = self.clamp(*gain, 0.0, 1.0);
            *out = if bounded <= 0.0 { 0.0 } else { bounded };
        }
        if let Some(track) = track {
            self.restart_progressive(track)?;
        }
        self.send_music(track, gains, frames, None);
        self.tracks.collect();
        Ok(())
    }

    /// Gives a progressive track that has been chosen before an empty queue, so that it plays
    /// from its beginning. [Self::progressive_music_status] then asks for the first block.
    fn restart_progressive(&mut self, track: MusicId) -> Result<(), Error> {
        let playing = self
            .music
            .as_ref()
            .and_then(|change| change.request.selection.as_ref())
            .is_some_and(|selection| selection.id == track);
        let old_slot = self.track_slot(track)?;
        let Data::Progressive(queue) = &self.tracks.get(old_slot).data else {
            return Ok(());
        };
        if playing || !queue.choose() {
            return Ok(());
        }
        let queue = queue.restarted()?;
        queue.choose();
        self.track_slots[track.index()].0 = self.store_track(Data::Progressive(queue))?;
        self.tracks.retire(old_slot);
        Ok(())
    }

    pub(crate) fn music_selection(&self, id: MusicId) -> Option<Selection> {
        Some(Selection {
            id,
            track: self.tracks.lease(self.track_slot(id).ok()?),
        })
    }

    fn send_music(
        &mut self,
        track: Option<MusicId>,
        gains: [f32; MAX_MUSIC_LAYERS],
        frames: u32,
        replaces_say: Option<u64>,
    ) {
        let change = MusicChange {
            request: Request {
                selection: track.and_then(|id| self.music_selection(id)),
                frames,
                gains,
            },
            number: self
                .music
                .as_ref()
                .map_or(1, |previous| previous.number + 1),
            replaces_say,
        };
        self.music = Some(change.clone());
        self.publish_state();
        self.try_control(2, StateChange::Music(change));
    }

    /// Sets the three linear volumes. Values outside 0 to 1 are clamped.
    pub fn set_volumes(&mut self, mut volumes: Volumes) {
        if ![volumes.master, volumes.music, volumes.effects]
            .into_iter()
            .all(f32::is_finite)
        {
            self.local_record.bad_values += 1;
            debug_assert!(false, "nonfinite audio volumes");
            return;
        }
        volumes.master = self.clamp(volumes.master, 0.0, 1.0);
        volumes.music = self.clamp(volumes.music, 0.0, 1.0);
        volumes.effects = self.clamp(volumes.effects, 0.0, 1.0);
        self.volumes = volumes;
        self.send_levels();
    }

    /// Sets all bus targets together. Invalid settings are counted and ignored.
    pub fn set_buses(&mut self, buses: crate::Buses) {
        if !buses.valid() {
            self.local_record.bad_values += 1;
            debug_assert!(false, "invalid audio buses");
            return;
        }
        self.buses = buses;
        self.send_levels();
    }

    /// Gives every placed voice the echo of a place, or open air with `None`. A change takes half a
    /// second. An invalid echo is counted and ignored, and a mix made without
    /// [`Config::echo`] stays dry.
    pub fn set_echo(&mut self, echo: Option<crate::Echo>) {
        if echo.is_some_and(|echo| !echo.valid()) {
            self.local_record.bad_values += 1;
            debug_assert!(false, "invalid audio echo");
            return;
        }
        if self.config.echo && self.echo != echo {
            self.echo = echo;
            self.publish_state();
            self.try_control(3, StateChange::Echo(echo));
        }
    }

    fn send_levels(&mut self) {
        self.publish_state();
        self.try_control(1, StateChange::Volumes(self.volumes, self.buses));
    }

    /// Returns the desired volumes, including updates still waiting for queue space.
    pub fn volumes(&self) -> Volumes {
        self.volumes
    }

    /// Returns the latest valid listener.
    pub fn listener(&self) -> Listener {
        self.listener
    }

    /// Selects emitter voices and sends any pending state that the mix has room for.
    pub fn update(&mut self) {
        self.finish_closed_connection();
        self.samples.collect();
        self.tracks.collect();
        let crowd = self.config.crowd.is_some();
        let mix_frames = if crowd { self.current_mix_frames() } else { 0 };
        let sounds = &self.sounds;
        let samples = &self.samples;
        self.emitters.update(
            self.listener,
            self.config.emitter_margin,
            crowd,
            mix_frames,
            |sound| {
                sounds
                    .iter()
                    .flatten()
                    .find_map(|&(key, slot)| (key == sound).then(|| samples.get(slot).frames))
                    .unwrap_or(0)
            },
        );
        self.publish_state();
        self.flush_state();
    }

    /// Computes radial Doppler once for the elapsed game seconds and then updates the mix.
    pub fn update_with_dt(&mut self, dt_seconds: f32) {
        if !dt_seconds.is_finite() || dt_seconds < 0.0 {
            self.local_record.bad_values += 1;
            debug_assert!(dt_seconds.is_finite(), "nonfinite audio update dt");
        } else if dt_seconds > 0.0 {
            let crowd = self.config.crowd.is_some();
            let mix_frames = if crowd { self.current_mix_frames() } else { 0 };
            let sounds = &self.sounds;
            let samples = &self.samples;
            self.emitters.update_motion(
                self.listener.position,
                self.prev_listener_pos,
                self.listener_discontinuity,
                dt_seconds,
                self.sound_speed,
                crowd,
                mix_frames,
                |sound| {
                    sounds
                        .iter()
                        .flatten()
                        .find_map(|&(key, slot)| (key == sound).then(|| samples.get(slot).frames))
                        .unwrap_or(0)
                },
            );
            self.prev_listener_pos = Some(self.listener.position);
            self.listener_discontinuity = false;
        }
        self.update();
    }

    /// Returns whether an emitter was selected for a voice at the last update.
    pub fn emitter_voiced(&self, identity: EmitterId) -> bool {
        (0..self.config.emitters).any(|slot| {
            self.emitters
                .get_slot(slot)
                .is_some_and(|entry| entry.identity == identity)
        })
    }

    fn emitter_voice(
        emitters: &Emitters,
        sounds: &[Option<(SoundId, usize)>],
        samples: &Samples,
        index: usize,
        crowd: bool,
    ) -> Option<EmitterVoice> {
        let entry = emitters.get_slot(index)?;
        let slot = sounds
            .iter()
            .flatten()
            .find_map(|&(key, slot)| (key == entry.sound).then_some(slot))
            .expect("a selected emitter has a registered sound");
        Some(EmitterVoice {
            identity: entry.identity.1,
            sound: entry.sound,
            settings: VoiceSettings {
                pitch: entry.effective_pitch,
                ..entry.settings
            },
            held: entry.held,
            start_phase: crowd.then_some(entry.phase),
            samples: samples.lease(slot),
        })
    }

    fn publish_state(&mut self) {
        self.state_revision += 1;
        let snapshot = self.state_writer.back_mut();
        snapshot.listener = self.listener;
        snapshot.forward = self.forward;
        snapshot.spatial_mode = self.spatial_mode;
        snapshot.volumes = self.volumes;
        snapshot.buses = self.buses;
        snapshot.echo = self.echo;
        snapshot.music.clone_from(&self.music);
        snapshot.revision = self.state_revision;
        for (index, voice) in snapshot.emitters.iter_mut().enumerate() {
            let state = &mut self.emitter_state[index];
            let version = self
                .emitters
                .get_slot(index)
                .map(|entry| (entry.identity, entry.revision));
            if version != state.published {
                state.published = version;
                state.changed_at = self.state_revision;
            }
            *voice = Self::emitter_voice(
                &self.emitters,
                &self.sounds,
                &self.samples,
                index,
                self.config.crowd.is_some(),
            );
        }
        self.state_writer.publish();
        // Signal after publishing, before deciding whether state needs a running-epoch command.
        self.transport.snapshot_published();
    }

    fn send_state(&mut self, change: StateChange) -> bool {
        self.transport.state().1 && self.send(Command::State(self.state_revision, change))
    }

    fn try_control(&mut self, state: usize, change: StateChange) {
        self.pending_controls[state] = self.state_revision;
        let Some((_, restored)) = self.transport.running_snapshot() else {
            return;
        };
        if self.state_revision <= restored {
            self.pending_controls[state] = 0;
            return;
        }
        // A frame's immediate listener or volume write must leave room for a state
        // that was already blocked in the previous update.
        if self.blocked_state.is_some_and(|blocked| blocked != state) {
            return;
        }
        if self.send_state(change) {
            self.pending_controls[state] = 0;
            if self.blocked_state.is_some() {
                self.blocked_state = Some((state + 1) % (self.emitter_state.len() + CONTROLS));
            }
        } else if self.transport.state().1 {
            self.blocked_state = Some(state);
        }
    }

    fn flush_state(&mut self) {
        let Some((epoch, restored)) = self.transport.running_snapshot() else {
            return;
        };
        let count = self.emitter_state.len() + CONTROLS;
        for pending in &mut self.pending_controls {
            if *pending <= restored {
                *pending = 0;
            }
        }
        // Continue where the last full queue stopped, even when a setter supplied new state.
        for offset in 0..count {
            let state = (self.blocked_state.unwrap_or(0) + offset) % count;
            let applied = match state {
                0 => self.flush_control(
                    state,
                    StateChange::Listener(self.listener, self.forward, self.spatial_mode),
                ),
                1 => self.flush_control(state, StateChange::Volumes(self.volumes, self.buses)),
                2 => self
                    .music
                    .clone()
                    .is_none_or(|change| self.flush_control(state, StateChange::Music(change))),
                3 => self.flush_control(state, StateChange::Echo(self.echo)),
                _ => self.flush_emitter(state - CONTROLS, epoch, restored),
            };
            if !applied {
                self.blocked_state = Some(state);
                return;
            }
        }
        self.blocked_state = None;
    }

    fn flush_control(&mut self, state: usize, change: StateChange) -> bool {
        if self.pending_controls[state] == 0 {
            return true;
        }
        if !self.send_state(change) {
            return false;
        }
        self.pending_controls[state] = 0;
        true
    }

    fn flush_emitter(&mut self, index: usize, epoch: u64, restored: u64) -> bool {
        let EmitterState {
            sent,
            published: current,
            changed_at,
        } = self.emitter_state[index];
        let current_epoch = sent.filter(|sent| sent.epoch == epoch);
        if let Some(sent) = current_epoch {
            if current == sent.value {
                return true;
            }
        } else if changed_at <= restored {
            // The snapshot already installed this slot, including any removal.
            self.emitters.range_exits[index] = None;
            self.emitter_state[index].sent = Some(SentEmitter {
                value: current,
                epoch,
            });
            return true;
        }
        let range_exit = sent
            .and_then(|sent| sent.value)
            .map(|(id, _)| id)
            .into_iter()
            .chain(self.emitters.range_exits[index])
            .filter_map(|id| self.emitters.get(id))
            .find(|e| spatial::loudness(e.settings, self.listener).is_none())
            .map(|e| e.identity.1);
        let voice = Self::emitter_voice(
            &self.emitters,
            &self.sounds,
            &self.samples,
            index,
            self.config.crowd.is_some(),
        );
        if !self.send_state(StateChange::Emitter(index, voice, range_exit)) {
            return false;
        }
        self.emitters.range_exits[index] = None;
        self.emitter_state[index].sent = Some(SentEmitter {
            value: current,
            epoch,
        });
        true
    }

    /// Replaces the pulling half and restores the handle's desired state. The new mix is stopped
    /// until [Mix::start_pulling] is called.
    ///
    /// # Errors
    /// Returns [Error::ForeignMix] if the supplied mix belongs to another handle.
    pub fn rebuild_mix(&mut self, mix: &mut Mix) -> Result<(), Error> {
        if !Arc::ptr_eq(&self.transport, &mix.transport) {
            return Err(Error::ForeignMix);
        }
        let record = mix.retire();
        self.last_queued_play = None;
        let (sender, receiver) = RingBuffer::new(self.config.commands);
        self.commands = Some(sender);
        let (state_writer, state_reader) = snapshot::channel(self.config.emitters);
        self.state_writer = state_writer;
        let mut replacement = Mix::new(
            self.config,
            receiver,
            Arc::clone(&self.transport),
            self.samples.bank(),
            self.tracks.bank(),
            state_reader,
        );
        replacement.rebuilt(mix, record);
        let crowd = self.config.crowd.is_some();
        let mix_frames = if crowd { self.current_mix_frames() } else { 0 };
        let sounds = &self.sounds;
        let samples = &self.samples;
        self.emitters.update(
            self.listener,
            self.config.emitter_margin,
            crowd,
            mix_frames,
            |sound| {
                sounds
                    .iter()
                    .flatten()
                    .find_map(|&(key, slot)| (key == sound).then(|| samples.get(slot).frames))
                    .unwrap_or(0)
            },
        );
        self.publish_state();
        self.pending_controls = [0; CONTROLS];
        self.blocked_state = None;
        *mix = replacement;
        self.samples.collect();
        self.tracks.collect();
        Ok(())
    }

    /// Drains the retained outcomes without allocating. The callback receives each outcome once.
    pub fn read_outcomes(&mut self, mut read: impl FnMut(Outcome)) {
        self.finish_closed_connection();
        self.samples.collect();
        self.tracks.collect();
        let rings = [&self.local_outcomes, &self.transport.outcomes];
        let mut arrivals = 0;
        self.outcome_scratch.clear();
        for (ring, consumed) in rings.into_iter().zip(&mut self.outcomes_read) {
            let end = ring.total();
            arrivals += end - *consumed;
            let start = (*consumed).max(end.saturating_sub(self.config.outcomes as u64));
            self.outcome_scratch
                .extend((start + 1..=end).filter_map(|number| ring.read(number)));
            *consumed = end;
        }
        self.outcome_scratch
            .sort_unstable_by_key(|&(serial, _)| serial);
        let start = self
            .outcome_scratch
            .len()
            .saturating_sub(self.config.outcomes);
        let kept = &self.outcome_scratch[start..];
        self.local_record.outcomes_lost += arrivals - kept.len() as u64;
        for &(_, outcome) in kept {
            read(outcome);
        }
    }

    /// Reads the latest published mix counters together with game-side counters.
    pub fn record(&self) -> Record {
        if let Some(record) = self.transport.stats.read() {
            self.mix_record.set(record);
        }
        let mut record = self.mix_record.get();
        for (mix, local) in record.fates.iter_mut().zip(self.local_record.fates) {
            *mix += local;
        }
        let (epoch, pulling) = self.transport.state();
        record.epoch = epoch;
        record.pulling = pulling;
        record.emitters = self.emitters.count;
        record.eligible_emitters = self.emitters.eligible;
        record.voiced_emitters = self.emitters.voiced();
        record.clamped = self.local_record.clamped;
        record.bad_values = self.local_record.bad_values;
        record.queue_high_water = self.local_record.queue_high_water;
        record.music_block_high_water = self.local_record.music_block_high_water;
        let unread = u64::from(self.unread_play().is_some());
        record.fates[Fate::Interrupted as usize] += unread;
        let pending = self.local_outcomes.total() + self.transport.outcomes.total()
            - self.outcomes_read.iter().sum::<u64>()
            + unread;
        record.outcomes_lost =
            self.local_record.outcomes_lost + pending.saturating_sub(self.config.outcomes as u64);
        #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
        {
            record.outcomes_lost += self.web_outcomes_lost;
        }
        record
    }

    fn send_transient(&mut self, command: Command) -> bool {
        // A producer that submits a play every frame must give deferred state a turn.
        if self.blocked_state.is_some() && self.transport.state().1 {
            if self
                .commands
                .as_ref()
                .is_none_or(|queue| queue.slots() == 0)
            {
                return false;
            }
            // An emitter can change between updates. Publish before retrying so the
            // command and its revision describe state that a resume can actually restore.
            self.publish_state();
            self.flush_state();
        }
        self.send(command)
    }

    fn send(&mut self, command: Command) -> bool {
        let Some(commands) = &mut self.commands else {
            return false;
        };
        let slots = commands.slots();
        #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
        let slots = slots.saturating_sub(self.web_outstanding);
        if slots == 0 {
            return false;
        }
        commands
            .push(command)
            .expect("only this producer occupies free slots");
        self.local_record.queue_high_water = self
            .local_record
            .queue_high_water
            .max(self.config.commands - slots + 1);
        true
    }

    fn validate_settings(&mut self, settings: &mut VoiceSettings) -> bool {
        if !spatial::settings_valid(*settings) {
            return false;
        }
        settings.volume = self.clamp(settings.volume, 0.0, 1.0);
        settings.pitch = self.clamp(settings.pitch, 0.5, 2.0);
        settings.muffle = self.clamp(settings.muffle, 0.0, 1.0);
        true
    }

    fn clamp(&mut self, value: f32, min: f32, max: f32) -> f32 {
        self.local_record.clamped += u64::from(value < min || value > max);
        value.clamp(min, max)
    }

    pub(crate) fn diagnostic_samples(&self, sound: SoundId) -> crate::samples::Lease {
        self.samples.lease(
            self.sample_index(sound)
                .expect("diagnostic registered its sound"),
        )
    }
}
