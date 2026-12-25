mod echo;
mod headphones;
pub(crate) mod music;
mod restore;
pub(crate) mod snapshot;
mod voice;
#[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
mod web;

use std::sync::{Arc, atomic::Ordering};

use rtrb::Consumer;

use crate::{
    Config, DEFAULT_FORWARD, Ear, Fate, Listener, Outcome, Play, PlayNumber, Record, SoundId,
    Source, SpatialMode, VoiceSettings, Volumes,
    apart::Listening,
    record::Transport,
    samples::{Bank, Lease},
    spatial,
    tracks::TrackBank,
};

use music::{Music, MusicChange};
use voice::{Envelope, Voice, range_ramp_frames};

pub(crate) enum Command {
    Play(Play, Outcome, Lease, bool, i32),
    Stop(PlayNumber),
    State(u64, StateChange),
}

pub(crate) enum StateChange {
    Emitter(usize, Option<EmitterVoice>, Option<u64>),
    Listener(Listener, [f32; 3], SpatialMode),
    Volumes(Volumes, crate::Buses),
    Echo(Option<crate::Echo>),
    Music(MusicChange),
}

pub(crate) struct EmitterVoice {
    pub(crate) identity: u64,
    pub(crate) sound: SoundId,
    pub(crate) settings: VoiceSettings,
    pub(crate) held: bool,
    pub(crate) start_phase: Option<f64>,
    pub(crate) samples: Lease,
}

struct VoiceSlots {
    slots: Box<[Option<Voice>]>,
    // Held emitters keep their slot and phase after their last audible frame.
    active: Vec<usize>,
}

impl VoiceSlots {
    fn new(capacity: usize) -> Self {
        Self {
            slots: (0..capacity).map(|_| None).collect(),
            active: Vec::with_capacity(capacity),
        }
    }

    fn take(&mut self, index: usize) -> Option<Voice> {
        let voice = self.slots[index].take()?;
        if let Ok(offset) = self.active.binary_search(&index) {
            self.active.remove(offset);
        }
        Some(voice)
    }

    fn pop(&mut self) -> Option<Voice> {
        let index = self.active.pop()?;
        self.slots[index].take()
    }

    fn insert(&mut self, index: usize, voice: Voice) {
        debug_assert!(self.slots[index].is_none());
        let sounding = voice.sounding();
        self.slots[index] = Some(voice);
        if sounding {
            self.activate(index);
        }
    }

    fn activate(&mut self, index: usize) {
        // Preserve slot order so adding or freeing voices cannot change summation order.
        let offset = self.active.partition_point(|&active| active < index);
        self.active.insert(offset, index);
    }

    fn iter(&self) -> impl Iterator<Item = &Voice> {
        self.active
            .iter()
            .map(|&index| self.slots[index].as_ref().expect("active slot is occupied"))
    }

    fn render<E: Ear>(
        &mut self,
        config: Config,
        frame: &mut crate::buses::Sums,
        mut headphones: Option<&mut headphones::Headphones>,
        ear: &mut Listening<'_, E>,
    ) -> usize {
        let sounding = self.active.len();
        self.active.retain(|&index| {
            let slot = &mut self.slots[index];
            let voice = slot.as_mut().expect("active slot is occupied");
            let headphones = headphones.as_deref_mut().map(|h| (h, index));
            let live = heard(voice, config, frame, headphones, ear);
            let still_sounding = live && voice.sounding();
            if !live {
                *slot = None;
            }
            still_sounding
        });
        sounding
    }
}

/// Render one voice, and tell an ear what it added.
fn heard<E: Ear>(
    voice: &mut Voice,
    config: Config,
    frame: &mut crate::buses::Sums,
    headphones: Option<(&mut headphones::Headphones, usize)>,
    ear: &mut Listening<'_, E>,
) -> bool {
    if !E::APART {
        return voice.render(config, frame, headphones);
    }
    let before = frame.heard();
    let live = voice.render(config, frame, headphones);
    let after = frame.heard();
    let source = voice
        .number
        .map(Source::Play)
        .or(voice.emitter.map(Source::Emitter));
    if let Some(source) = source {
        ear.source(source, [after[0] - before[0], after[1] - before[1]]);
    }
    live
}

/// The pulling half of an audio connection. It may be handed to an independent thread.
/// Dropping it closes the connection and expires plays that had yet to start.
pub struct Mix {
    config: Config,
    echo: Option<echo::Unit>,
    headphones: Option<headphones::Headphones>,
    shots: VoiceSlots,
    emitters: VoiceSlots,
    tails: Vec<Voice>,
    music: Music,
    started: Vec<Outcome>,
    state_reader: Option<snapshot::Subscriber>,
    state_floor: Option<u64>,
    restore: restore::Restore,
    listener: Listener,
    forward: [f32; 3],
    spatial_mode: SpatialMode,
    buses: Option<crate::buses::Processor>,
    current: Volumes,
    volumes: Volumes,
    resume: Envelope,
    record: Record,
    last_applied_play: u64,
    #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
    web_observation: Option<web::PlayObservation>,
    retired: bool,
    commands: Consumer<Command>,
    pub(crate) transport: Arc<Transport>,
    // Keeps sample storage alive when a command or voice releases its lease during a pull,
    // including when the game has already dropped its handle.
    _sample_bank: Arc<Bank>,
}

impl Mix {
    pub(crate) fn new(
        config: Config,
        commands: Consumer<Command>,
        transport: Arc<Transport>,
        bank: Arc<Bank>,
        tracks: Arc<TrackBank>,
        state_reader: snapshot::Subscriber,
    ) -> Self {
        let spatial_mode = config
            .spatial
            .map_or(SpatialMode::Stereo, |s| s.resolve(s.mode).0);
        Self {
            config,
            music: Music::new(tracks),
            echo: config.echo.then(echo::Unit::new),
            headphones: headphones::Headphones::new(config),
            shots: VoiceSlots::new(config.one_shots),
            emitters: VoiceSlots::new(config.emitters),
            tails: Vec::with_capacity(tail_capacity(config).expect("configuration was validated")),
            started: Vec::with_capacity(config.one_shots),
            state_reader: Some(state_reader),
            state_floor: None,
            restore: restore::Restore::new(config.emitters),
            listener: Listener::default(),
            forward: DEFAULT_FORWARD,
            spatial_mode,
            buses: None,
            current: Volumes::default(),
            volumes: Volumes::default(),
            resume: Envelope::default(),
            record: Record {
                epoch: transport.state().0,
                ..Record::default()
            },
            last_applied_play: 0,
            #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
            web_observation: None,
            retired: false,
            commands,
            transport,
            _sample_bank: bank,
        }
    }

    /// Permits pulls. After an interruption or rebuild, output ramps up from silence.
    pub fn start_pulling(&mut self) {
        self.start_pulling_after_snapshot(|| {});
    }

    fn start_pulling_after_snapshot(&mut self, mut after_snapshot: impl FnMut()) {
        if self.record.pulling {
            return;
        }
        let mut reader = self
            .state_reader
            .take()
            .expect("mix owns its snapshot subscriber");
        let mut changed = false;
        loop {
            self.transport.begin_start();
            changed |= reader.refresh();
            after_snapshot();
            // Accept commands only after claiming the stopped snapshot. Later game changes
            // go through the command FIFO, even while the owner is restoring that snapshot.
            if self
                .transport
                .try_start(self.record.epoch, reader.current().revision)
            {
                break;
            }
        }
        self.restore_state(changed.then(|| reader.current()));
        self.state_reader = Some(reader);
        self.record.pulling = true;
    }

    /// Stops rendering and advances the epoch if pulling had started.
    pub fn stop_pulling(&mut self) {
        if !self.record.pulling {
            return;
        }
        self.record.pulling = false;
        self.record.epoch += 1;
        self.transport.stop(self.record.epoch);
        while let Some(voice) = self.shots.pop() {
            if let Some(outcome) = voice.pending {
                self.finish(outcome, Fate::Interrupted);
            } else {
                self.record.interrupted_voices += 1;
            }
        }
        self.record.interrupted_voices += self
            .tails
            .iter()
            .filter(|voice| voice.emitter.is_none())
            .count() as u64;
        self.tails.clear();
        if let Some(echo) = &mut self.echo {
            echo.clear();
        }
        if let Some(headphones) = &mut self.headphones {
            headphones.clear();
        }
        self.resume.restart(self.config.ramp_frames);
        self.apply_waiting();
        self.publish();
    }

    /// Writes stereo frames, left then right. A trailing unpaired sample is set to zero.
    /// When stopped, writes silence without advancing the mix.
    pub fn pull(&mut self, samples: &mut [f32]) {
        self.pull_apart(samples, &mut ());
    }

    /// Writes the same frames as [`Self::pull`], and tells `ear` what each source adds to them.
    pub fn pull_apart(&mut self, samples: &mut [f32], ear: &mut impl Ear) {
        if !self.record.pulling || samples.len() < 2 {
            samples.fill(0.0);
            return;
        }
        self.apply_waiting();
        self.render(samples, ear);
        self.publish();
    }

    pub(crate) fn retire(&mut self) -> Record {
        if self.record.pulling {
            self.stop_pulling();
        } else {
            self.record.epoch += 1;
            self.transport.stop(self.record.epoch);
            self.apply_waiting();
        }
        self.retired = true;
        self.record
    }

    pub(crate) fn rebuilt(&mut self, previous: &mut Self, mut record: Record) {
        std::mem::swap(&mut self.music, &mut previous.music);
        std::mem::swap(&mut self.emitters, &mut previous.emitters);
        record.voices = 0;
        self.record = record;
        self.resume.restart(self.config.ramp_frames);
    }

    fn publish(&mut self) {
        self.record.voices = if self.record.pulling {
            self.voices().count()
        } else {
            0
        };
        self.music.publish(&mut self.record);
        self.transport.stats.publish(&self.record);
    }

    fn voices(&self) -> impl Iterator<Item = &Voice> {
        self.shots
            .iter()
            .chain(self.emitters.iter())
            .chain(&self.tails)
    }

    fn apply_waiting(&mut self) {
        // Snapshot the available commands so a concurrent producer cannot prolong this pull.
        for _ in 0..self.commands.slots() {
            let command = self
                .commands
                .pop()
                .expect("only this consumer removes commands");
            self.apply(command);
        }
    }

    pub(crate) fn apply(&mut self, command: Command) {
        match command {
            Command::Play(play, outcome, samples, speech, priority) => {
                self.last_applied_play = outcome.number.0;
                self.play(play, outcome, samples, speech, priority);
            }
            Command::Stop(number) => {
                if let Some(&index) = self.shots.active.iter().find(|&&index| {
                    self.shots.slots[index]
                        .as_ref()
                        .is_some_and(|voice| voice.number == Some(number))
                }) {
                    let voice = self.shots.slots[index]
                        .as_mut()
                        .expect("located a sounding voice");
                    if voice.pending.is_some() {
                        voice.stop_after_start = true;
                    } else {
                        self.stop_shot(index);
                    }
                }
            }
            Command::State(revision, change) => {
                if self.record.pulling && self.state_floor.is_none_or(|floor| revision > floor) {
                    self.change_state(change);
                }
            }
        }
    }

    fn change_state(&mut self, change: StateChange) {
        match change {
            StateChange::Emitter(index, new, range_exit) => {
                // Before the first resumed frame, a displaced emitter never sounded
                // in this epoch. The output ramp already covers the new occupant.
                self.emitter(index, new, range_exit, self.resume.value == 0.0);
            }
            StateChange::Listener(listener, forward, mode) => {
                let effective_mode = if self.headphones.is_some() {
                    mode
                } else {
                    SpatialMode::Stereo
                };
                let mode_switched_to_hp = self.spatial_mode != effective_mode
                    && effective_mode == SpatialMode::Headphones;
                self.listener = listener;
                self.forward = forward;
                self.spatial_mode = effective_mode;
                if let Some(echo) = &mut self.echo {
                    echo.face(listener.right);
                }
                for &index in &self.shots.active {
                    self.shots.slots[index]
                        .as_mut()
                        .expect("active slot is occupied")
                        .retarget(listener, SpatialMode::Stereo);
                }
                for (index, slot) in self.emitters.slots.iter_mut().enumerate() {
                    let Some(voice) = slot.as_mut() else {
                        continue;
                    };
                    voice.retarget(listener, effective_mode);
                    if let Some(hp) = &mut self.headphones {
                        let response = voice
                            .place()
                            .map_or_else(spatial::HeadphoneResponse::default, |place| {
                                spatial::headphone_response(place, listener, forward)
                            });
                        hp.set(
                            index,
                            response,
                            mode_switched_to_hp || voice.place().is_none(),
                        );
                    }
                }
            }
            StateChange::Volumes(volumes, buses) => {
                self.volumes = volumes;
                if buses != crate::Buses::default() || self.buses.is_some() {
                    self.processor().target = buses;
                }
            }
            StateChange::Echo(echo) => {
                if let Some(unit) = &mut self.echo {
                    unit.set(echo);
                }
            }
            StateChange::Music(change) => self.music.change(change),
        }
    }

    fn processor(&mut self) -> &mut crate::buses::Processor {
        self.buses
            .get_or_insert_with(|| crate::buses::Processor::new(crate::Buses::default()))
    }

    fn restore_state(&mut self, snapshot: Option<&mut snapshot::Snapshot>) {
        let buses = snapshot.as_ref().map_or_else(
            || {
                self.buses
                    .as_ref()
                    .map_or_else(crate::Buses::default, |p| p.target)
            },
            |s| s.buses,
        );
        self.buses =
            (buses != crate::Buses::default()).then(|| crate::buses::Processor::new(buses));
        if let Some(snapshot) = snapshot {
            self.state_floor = Some(snapshot.revision);
            self.listener = snapshot.listener;
            self.forward = snapshot.forward;
            self.spatial_mode = if self.headphones.is_some() {
                snapshot.spatial_mode
            } else {
                SpatialMode::Stereo
            };
            self.volumes = snapshot.volumes;
            self.current = snapshot.volumes;
            if let Some(echo) = &mut self.echo {
                echo.face(snapshot.listener.right);
                echo.settle(snapshot.echo);
            }
            if let Some(change) = snapshot.music.take() {
                self.music.change(change);
            }
            self.restore
                .reorder(&mut self.emitters.slots, &snapshot.emitters);
            self.emitters.active.clear();
            for (index, (slot, request)) in self
                .emitters
                .slots
                .iter_mut()
                .zip(&mut snapshot.emitters)
                .enumerate()
            {
                *slot = request.take().map(|request| {
                    if let Some(hp) = &mut self.headphones {
                        let response = request
                            .settings
                            .place
                            .map_or_else(spatial::HeadphoneResponse::default, |place| {
                                spatial::headphone_response(place, self.listener, self.forward)
                            });
                        hp.set(index, response, true);
                    }
                    let retained = slot
                        .take()
                        .filter(|voice| voice.emitter == Some(request.identity));
                    let fresh = retained.is_none();
                    let mut voice = retained.unwrap_or_else(|| {
                        Self::new_emitter(
                            request.identity,
                            request.sound,
                            request.samples,
                            request.settings,
                            self.listener,
                            self.spatial_mode,
                            request.start_phase,
                        )
                    });
                    voice.set(
                        request.settings,
                        self.listener,
                        self.spatial_mode,
                        request.held,
                        self.config.ramp_frames,
                    );
                    if self.resume.value == 0.0 || (fresh && request.held) {
                        voice.settle();
                    }
                    if voice.sounding() {
                        self.emitters.active.push(index);
                    }
                    voice
                });
            }
        } else if self.resume.value == 0.0 {
            self.emitters.active.clear();
            for (index, slot) in self.emitters.slots.iter_mut().enumerate() {
                if let Some(voice) = slot {
                    voice.settle();
                    if voice.sounding() {
                        self.emitters.active.push(index);
                    }
                }
            }
        }
    }

    fn finish(&mut self, mut outcome: Outcome, fate: Fate) {
        outcome.fate = fate;
        self.record.fates[fate as usize] += 1;
        let serial = self.transport.serial.fetch_add(1, Ordering::SeqCst);
        self.transport.outcomes.push(serial, outcome);
    }

    fn stop_shot(&mut self, index: usize) {
        if let Some(voice) = self.shots.take(index) {
            self.tail(voice, false);
        }
    }

    fn tail(&mut self, mut voice: Voice, leaving_radius: bool) {
        if voice.audible() {
            voice.ramp_out(self.config, leaving_radius);
            debug_assert!(self.tails.len() < self.tails.capacity());
            self.tails.push(voice);
        }
    }

    fn play(&mut self, play: Play, outcome: Outcome, samples: Lease, speech: bool, priority: i32) {
        if outcome.epoch != self.record.epoch || !self.record.pulling {
            self.finish(outcome, Fate::Interrupted);
            return;
        }
        let Some(loudness) = spatial::loudness(play.settings, self.listener) else {
            self.finish(outcome, Fate::OutOfRange);
            return;
        };
        #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
        if let Some(observation) = &mut self.web_observation {
            observation.record(
                outcome.number,
                self.record.frames,
                play.settings.pitch,
                play.limit,
            );
        }
        if play.limit.is_some_and(|limit| {
            self.voices().filter(|v| v.sound == play.sound).count() >= limit.get()
        }) {
            self.finish(outcome, Fate::Limit);
            return;
        }

        let crowd = self.config.crowd.is_some();
        let effective_priority = if crowd { priority } else { 0 };
        let slot = self
            .shots
            .slots
            .iter()
            .position(Option::is_none)
            .or_else(|| {
                if crowd {
                    self.shots
                        .active
                        .iter()
                        .zip(self.shots.iter())
                        .map(|(&i, voice)| (i, voice.priority, voice.loudness(self.listener)))
                        .min_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.total_cmp(&b.2)))
                        .filter(|&(_, victim_prio, victim_loudness)| {
                            effective_priority > victim_prio
                                || (effective_priority == victim_prio && loudness > victim_loudness)
                        })
                        .map(|(i, _, _)| i)
                } else {
                    self.shots
                        .active
                        .iter()
                        .zip(self.shots.iter())
                        .map(|(&i, voice)| (i, voice.loudness(self.listener)))
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .filter(|(_, quietest)| loudness > *quietest)
                        .map(|(i, _)| i)
                }
            });
        let Some(index) = slot else {
            self.finish(outcome, Fate::Pool);
            return;
        };

        if let Some(voice) = self.shots.take(index) {
            if let Some(pending) = voice.pending {
                self.finish(pending, Fate::Pool);
            } else {
                self.record.displaced += 1;
                self.tail(voice, false);
            }
        }
        let mut voice = Voice::new(
            play.sound,
            samples,
            play.settings,
            self.listener,
            SpatialMode::Stereo,
            Some(outcome),
            None,
            effective_priority,
            None,
        );
        voice.route = if speech {
            voice::Route::Speech
        } else {
            voice::Route::Effects
        };
        if speech {
            self.processor();
        }
        self.shots.insert(index, voice);
    }

    fn emitter(
        &mut self,
        index: usize,
        new: Option<EmitterVoice>,
        range_exit: Option<u64>,
        restoring: bool,
    ) {
        if let (Some(voice), Some(next)) = (&mut self.emitters.slots[index], &new)
            && voice.emitter == Some(next.identity)
        {
            if let Some(hp) = &mut self.headphones {
                let response = next
                    .settings
                    .place
                    .map_or_else(spatial::HeadphoneResponse::default, |place| {
                        spatial::headphone_response(place, self.listener, self.forward)
                    });
                hp.set(index, response, restoring || next.settings.place.is_none());
            }
            let was_sounding = voice.sounding();
            voice.set(
                next.settings,
                self.listener,
                self.spatial_mode,
                next.held,
                self.config.ramp_frames,
            );
            if restoring {
                voice.settle();
            }
            if was_sounding && !voice.sounding() {
                let _ = self
                    .emitters
                    .active
                    .binary_search(&index)
                    .map(|at| self.emitters.active.remove(at));
            }
            if !was_sounding && voice.sounding() {
                self.emitters.activate(index);
            }
            return;
        }
        if let Some(voice) = self.emitters.take(index)
            && !restoring
        {
            let leaving_radius = range_exit.is_some() && voice.emitter == range_exit;
            self.tail(voice, leaving_radius);
        }
        if let Some(next) = new {
            if let Some(hp) = &mut self.headphones {
                let response = next
                    .settings
                    .place
                    .map_or_else(spatial::HeadphoneResponse::default, |place| {
                        spatial::headphone_response(place, self.listener, self.forward)
                    });
                hp.set(index, response, true);
            }
            let mut voice = Self::new_emitter(
                next.identity,
                next.sound,
                next.samples,
                next.settings,
                self.listener,
                self.spatial_mode,
                next.start_phase,
            );
            voice.set(
                next.settings,
                self.listener,
                self.spatial_mode,
                next.held,
                self.config.ramp_frames,
            );
            if restoring || next.held {
                voice.settle();
            }
            self.emitters.insert(index, voice);
        }
    }

    fn new_emitter(
        identity: u64,
        sound: SoundId,
        samples: Lease,
        settings: VoiceSettings,
        listener: Listener,
        mode: SpatialMode,
        start_phase: Option<f64>,
    ) -> Voice {
        Voice::new(
            sound,
            samples,
            settings,
            listener,
            mode,
            None,
            Some(identity),
            0,
            start_phase,
        )
    }

    /// Bytes retained by the optional headphone filter bank, or zero when unavailable.
    pub fn headphone_retained_bytes(&self) -> usize {
        self.headphones
            .as_ref()
            .map_or(0, headphones::Headphones::retained_bytes)
    }

    pub(crate) fn render(&mut self, samples: &mut [f32], ear: &mut impl Ear) {
        let (frames, unpaired) = samples.as_chunks_mut::<2>();
        unpaired.fill(0.0);
        let Some((first, rest)) = frames.split_first_mut() else {
            return;
        };
        for &index in &self.shots.active {
            if let Some(outcome) = self.shots.slots[index]
                .as_mut()
                .expect("active slot is occupied")
                .pending
                .take()
            {
                self.started.push(outcome);
            }
        }
        self.render_frame(first, ear);
        for index in 0..self.started.len() {
            self.finish(self.started[index], Fate::Started);
        }
        if !self.started.is_empty() {
            let mut active = 0;
            while let Some(&slot) = self.shots.active.get(active) {
                if self.shots.slots[slot]
                    .as_ref()
                    .is_some_and(|voice| voice.stop_after_start)
                {
                    self.stop_shot(slot);
                } else {
                    active += 1;
                }
            }
            self.started.clear();
        }
        for output in &mut *rest {
            self.render_frame(output, ear);
        }
        self.record.frames += 1 + rest.len() as u64;
    }

    fn render_frame<E: Ear>(&mut self, output: &mut [f32; 2], ear: &mut E) {
        let mut frame = crate::buses::Sums {
            sent: self.echo.as_ref().filter(|echo| echo.on()).map(|_| 0.0),
            ..Default::default()
        };
        let headphones = if self.spatial_mode == SpatialMode::Headphones {
            self.headphones.as_mut()
        } else {
            None
        };
        let effects_scale = (self.current.effects * self.current.master) * self.resume.value;
        let music_scale = (self.current.music * self.current.master) * self.resume.value;
        let mut apart = Listening {
            ear,
            scale: effects_scale,
        };
        let sounding = self.shots.render(self.config, &mut frame, None, &mut apart)
            + self
                .emitters
                .render(self.config, &mut frame, headphones, &mut apart)
            + self.tails.len();
        self.record.peak_voices = self.record.peak_voices.max(sounding);
        self.tails.retain_mut(|voice| {
            heard(voice, self.config, &mut frame, None, &mut apart) && !voice.tail_done()
        });
        if let Some(echo) = &mut self.echo {
            let before = frame.effects;
            echo.answer(frame.sent.unwrap_or_default(), &mut frame.effects);
            if E::APART && frame.effects.map(f32::to_bits) != before.map(f32::to_bits) {
                let answer = std::array::from_fn(|side| frame.effects[side] - before[side]);
                apart.source(Source::Echo, answer);
            }
        }
        apart.scale = music_scale;
        let music = self.music.render(&mut apart);
        let (frame, music) = if let Some(processor) = &mut self.buses {
            processor.process(
                &frame,
                music,
                self.config.glide_step,
                self.current.effects > 0.0,
            )
        } else {
            (frame.effects, music)
        };
        let mut scaled = frame.map(|sample| sample * effects_scale);
        if let Some(music) = music {
            for (output, sample) in scaled.iter_mut().zip(music) {
                *output += sample * music_scale;
            }
        }
        ear.whole(scaled);
        self.record.clipped_frames += u64::from(scaled.iter().any(|s| s.abs() >= self.config.knee));
        *output = scaled.map(|sample| clip(sample, self.config.knee));
        self.glide_volumes();
        self.resume.advance();
    }

    fn glide_volumes(&mut self) {
        let step = self.config.glide_step;
        self.current.master = spatial::glide(self.current.master, self.volumes.master, step);
        self.current.music = spatial::glide(self.current.music, self.volumes.music, step);
        self.current.effects = spatial::glide(self.current.effects, self.volumes.effects, step);
    }
}

impl Drop for Mix {
    fn drop(&mut self) {
        if !self.retired {
            self.stop_pulling();
            // There may be a command crossing the stopped-state publication. The handle
            // resolves any play still in flight after this final bounded drain.
            self.apply_waiting();
            self.publish();
            self.transport.close(self.last_applied_play);
        }
    }
}

pub(crate) fn tail_capacity(config: Config) -> Option<usize> {
    let shots = config.one_shots.checked_mul(config.ramp_frames as usize)?;
    let emitters = if config.emitters == 0 {
        0
    } else {
        // Equal-power pan can exceed unit gain. Reserve enough frames to leave the
        // radius at the glide step even from the highest channel gain.
        let frames = range_ramp_frames(config, std::f32::consts::SQRT_2)?;
        config.emitters.checked_mul(frames as usize)?
    };
    shots.checked_add(emitters)
}

fn clip(sample: f32, knee: f32) -> f32 {
    let magnitude = sample.abs();
    if magnitude <= knee {
        return sample;
    }
    let width = 1.0 - knee;
    let excess = magnitude - knee;
    (knee + width * (excess / (width + excess)))
        .min(f32::from_bits(1.0f32.to_bits() - 1))
        .copysign(sample)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Handle, Place};

    #[test]
    fn resume_includes_state_published_after_the_first_snapshot_read() {
        let config = Config {
            ramp_frames: 8,
            ..Config::default()
        };
        let (mut handle, mut mix) = Handle::new(config).unwrap();
        let sound = handle.add_sound(vec![8192; 32].into(), 1).unwrap();
        handle
            .start_emitter(sound, VoiceSettings::default())
            .unwrap();
        handle.update();
        mix.start_pulling();
        mix.pull(&mut [0.0; 16]);
        mix.stop_pulling();
        handle.update();

        let mut first_read = true;
        mix.start_pulling_after_snapshot(|| {
            if std::mem::take(&mut first_read) {
                handle.set_listener(Listener {
                    position: [20.0, 0.0, 0.0],
                    ..Listener::default()
                });
                handle.set_volumes(Volumes {
                    master: 0.5,
                    ..Volumes::default()
                });
                assert!(!handle.record().pulling);
            }
        });
        let number = handle.play(Play {
            tick: Some(17),
            settings: VoiceSettings {
                place: Some(Place {
                    position: [0.0; 3],
                    radius: 2.0,
                }),
                ..VoiceSettings::default()
            },
            ..Play::new(sound, 77)
        });
        // This later listener write must stay behind the play in the command queue.
        handle.set_listener(Listener::default());
        let mut frames = [[0.0; 2]; 12];
        mix.pull(frames.as_flattened_mut());
        for (index, frame) in frames.into_iter().enumerate() {
            let gain = index.min(8) as f32 / 8.0;
            assert_eq!(frame.map(f32::to_bits), [f32::to_bits(gain * 0.125); 2]);
        }
        let mut outcomes = Vec::new();
        handle.read_outcomes(|outcome| outcomes.push(outcome));
        assert_eq!(
            outcomes,
            [Outcome {
                number,
                event: 77,
                tick: Some(17),
                epoch: 1,
                fate: Fate::OutOfRange,
            }]
        );
    }
}
