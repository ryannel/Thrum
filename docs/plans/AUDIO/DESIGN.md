# AUDIO: a game's sounds and music are heard on the Mac, in Chrome and on the iPhone simulator

27 November 2026, revised 28 November 2026 after [design review 1](../../../.orchestrate/evidence/AUDIO/design-review-1.md),
[design review 2](../../../.orchestrate/evidence/AUDIO/design-review-2.md) and the [WP3 and WP4 design review](../../../.orchestrate/evidence/AUDIO/design-review-4.md).
On 2 December 2026 [music in layers](#13-music-in-layers) and a replaced track were added, as WP5, from the first outside game's request, and revised that day after [WP5's design review](../../../.orchestrate/evidence/AUDIO/design-review-5.md) and [its second](../../../.orchestrate/evidence/AUDIO/design-review.md).
On 13 December 2026 [a lost device is found again](#a-lost-device-is-found-again) was added to mechanism 10, as WP6, from the code review of 12 December (finding AU1-1). [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-7-the-game-sdk) · [the vision and scope document](../VISION.md).
[C11 in CONTRACTS](../../design/CONTRACTS.md#c11-input-audio-and-ui-lifecycle--p1a1u1-with-f1) governs, and
[the Game SDK's audio entry](../GAME-SDK/DESIGN.md#audio) is what the first consumer expects.

## The request

The owner approved the Game SDK's design on 27 November 2026 and answered its third scope question, "Audio in
the first release?", with the planner's recommendation: yes, in the small form, behind an engine module named
`AUDIO`. [The module list](../ARCHITECTURE.md#module-planning-input-track-7) gives this module its input:

> one-shot sounds with a voice limit, looped sounds with a place, streamed music with a cross-fade and three
> volumes, with no effects and no mixing graph. Its planner chooses how each target's device is reached and
> which crates decode and play, and registers them. No agent can hear, so its items are proved on the mix
> rendered to a buffer, and how it sounds is judged by the owner

The lead's task for this plan adds: "No agent can hear, so items that judge sound wait for the owner's ear;
keep those few and clearly marked."

**2 December 2026.** The first game built on Thrum from outside the repository asked, as its ninth requirement
(`ENGINE-FEEDBACK.md` at `78d7bf6` in the swarm game's repository): "layered music (calm, hunt, horde, boss)
that the game crossfades by intensity from its rules, and audio assets cooked and hot reloaded like sprite
sheets." The owner's rule for such requests, that day: "when we miss something we'd expect a mature trend
leading game engine to provide then we give that as a requirement to thrum to support." Cross-fading between
four separate tracks does not answer it: each track would start from its first frame, so the layers of one
piece of music would never be in step. [Mechanism 13](#13-music-in-layers) is the answer, built in WP5, and
`GAME-SDK` WP18 waits for it.

**When it is built.** After V1's work: an `AUDIO` work package takes a builder only when no V1 work package is
waiting for one ([the module list](../ARCHITECTURE.md#off-the-v1-path-track-7)). It waits for no other module.
`GAME-SDK` WP18 waits for [WP4 here](#the-work-packages).

This design is not a blind study. Read for it: [the SDK's audio entry](../GAME-SDK/DESIGN.md#audio) and
[its interface request](../GAME-SDK/DESIGN.md#interfaces); C11; the earlier family design
[`docs/design/modules/AUDIO-UI.md`](../../design/modules/AUDIO-UI.md), which this design replaces for sound;
`thrum-asset` and `thrum-cook` as built; `thrum-app`'s shells; the source of `cpal` 0.18.2; and
[a planning probe](../../../.orchestrate/evidence/AUDIO/planning-probe.md) run on the Mac and in Chrome. The
probe's code was thrown away on purpose.

## Purpose and scope

A game says what should be heard, and the engine makes it heard: on the Mac's output, in a Chrome tab and in
the iPhone simulator, from one mix, without the sound ever waiting for a frame or a frame for the sound.

**First consumer.** `GAME-SDK`, in WP18: its `Audio` parameter, its `Sound` look, `Screen<Music>` and its `Mix`
setting are written over [what this module provides](#what-audio-provides). A game written on the engine's own
API may use it the same way. Track 15 adds the inputs to `GAME-SDK-3D` WP13, WP24 and WP27.

**Before WP1.** No sound code. `thrum-asset` and `thrum-cook` hold five product kinds and none is a sound.
The shells in `thrum-app` open no audio device.

**Commissioned.** The thirteen mechanisms below, for the behaviours in the next section.

**Beyond the initial release.** [Track 15](#named-buses-wp7) adds optional effects, bus gains,
headphone spatialisation and progressive playback in WP7–WP10. Existing calls keep their stereo mix,
three volumes and whole-track delivery. Outside scope are a general mixing graph, surround, multiple
listeners, scheduling for an exact future frame or beat, loudness normalisation, microphone input,
voice chat and synthesis. On Linux and Windows the crate builds and renders to a buffer only. Safari and Firefox are designed for and not run. A physical
iPhone is not run (the vision and scope document, "Where it runs").

**Limits carried from the vision and scope document.** No GPL or share-alike code or data comes in, and a
file copied or translated from elsewhere is listed in `docs/provenance/AUDIO.md`. The simulator proves
function, never speed. No time, byte count or allocation count is a budget (decision 3): costs are tripwire
records, apart from the two contracts in [Performance](#performance).

## What a game must be able to hear

Each behaviour has its range, and the wrong substitute that would look right to an agent that cannot hear.

| Behaviour | Range it must hold over | Plausible wrong substitute, and what rejects it |
|---|---|---|
| **B1 A sound that happens** plays once, from its first frame to its last | Any cooked sound, mono or stereo, from one frame long to longer than many pulls; volume 0 to 1; pitch 0.5 to 2; forty plays a second of one sound (the SDK's example) | One voice a sound, so a new play cuts the last. Rejected by two plays that overlap and must sum. A pitch snapped to a few ratios. Rejected by a ratio inside the SDK's 0.9 to 1.1, whose frames are stated |
| **B2 A limit** keeps at most `n` voices of one sound | `n` from 1 up; forty plays a second under a limit of 4 | Counting plays, not voices that are still sounding. Rejected by plays spread over longer than the sound lasts. A cap that ignores `n`. Rejected by naming exactly which of the forty plays start, for three lengths of sound. A limited sound that keeps its count right and mixes only its newest voice. Rejected by frames that must hold the sum of every play that started |
| **B3 A sound a thing makes** loops while the thing exists, follows it, and is turned up, down, held and stopped | 10,000 things with a sound of which 1,000 to 2,000 move each frame, the representative scene of decision 1; a loop from one frame long; updates every frame | Restarting the loop on each update. Rejected by position continuity across an update. A loop with a gap or a repeated frame at its wrap. Rejected by an exact comparison across three wraps |
| **B4 A place** makes a sound quieter with distance and puts it on the side it stands | From the listener's own position to the sound's radius and beyond; the place, the listener and the listener's facing all moving between pulls; a place passing through the listener | Gains worked out once, when the sound starts. Rejected by a moving thing and a turning listener. Left and right swapped. Rejected by a place on the listener's left that must be louder in the first channel |
| **B5 Music** plays from its compressed form, loops from its loop point for ever, and cross-fades to the next track | Tracks of minutes; a loop point anywhere in the track; a change made part-way through a fade; the same track asked for again; no track | The whole track decoded when it is added. Rejected by what adding a long track allocates. A cut, a fade to silence and back, or a fade squeezed into a few frames. Rejected by each track's gain at five points across the fade. A change part-way through a fade that drops the track fading out, which leaves a hole in the music. Rejected by the squares of the gains, which must sum to 1 across both fades. A restart when the same track is said again. Rejected by position continuity |
| **B6 Three volumes**, master, music and effects, each move what they govern | 0 to 1, changed at any moment | A volume applied when a voice starts. Rejected by a change while a loop sounds |
| **B7 Nothing waits.** A call from a frame returns at once, and a pull never blocks | A pull with every voice sounding; a page held for half a second; a sound added while others play; a track of minutes arriving in Chrome while a menu clicks | Mixing on the page's own thread in Chrome, which is what the usual Rust device crate does. Rejected by a held page during which the mix must keep its rate |
| **B8 The same sound everywhere, and with no device** | The Mac, Chrome and the simulator; a pull split into any sizes; no device at all | A second mixer for the browser built from Web Audio nodes. Rejected because Chrome must render [the reference script](#12-the-reference-script-and-the-handle-run) to the same digest. An output that ignores a game's calls, or hands the device silence. Rejected by a sound played through the handle and found in [the output tap](#10-sound-outputs) |
| **B9 Quiet when it should be** | Before a browser's first key or pointer press; a hidden tab; an app in the background; no device; a device that goes away | Queued sounds that all burst out when the output starts. Rejected by a count of sounds dropped while nothing was pulling. A sound queued just before the app went to the background, played on its return. Rejected by that play's outcome and by the frames after pulling starts again |
| **B10 Loud is safe** | Every voice sounding at full volume at once | A hard clamp at the device, or none. Rejected by a bound on every output sample and by sums below the knee passing unchanged |
| **B11 Nothing when unused** | A game that plays no sound | A feature inside an existing crate. Rejected by the dependency closure of a package that does not name the audio crate |
| **B12 A record of what it did** | Every count in [the record](#11-the-record), on every output | Counters on the Mac only. The record marks what an output cannot know as absent |
| **B13 Music in layers** stays in step, and each layer is brought in and out without a click | A track of one to four layers, of minutes; a layer silent from the start and brought in after a minute; every layer changed at once; the same gains said again every frame; across the loop point; while the track cross-fades to another; while a saved recording replaces the one playing; across an output closed and opened again | Four tracks cross-faded, each starting at its first frame when it is brought in. Rejected by a layer brought in late, which must sound from the frame the others have reached. Layers decoded by separate streams that are started together. Rejected by frames compared across three passes of the loop and across a stream that ran out of data. A fade that starts again each time its gain is said. Rejected by a gain said sixty times a second, which must arrive when the first say put it. A saved recording's gains given to its layers by their order alone. Rejected by a list with a layer put in before a quiet one |

## Mechanisms

### 1. One mix, pulled

**The mix** sums every sounding voice into stereo frames of 32-bit float at 48,000 frames a second. It is one
piece of Rust source and it is the only place sound is summed. It never runs by itself: something **pulls** a
number of frames from it. A sound output pulls from its device's callback, and a test pulls into a buffer.
Both platforms took 48 kHz stereo float as asked in the probe, 512 frames a pull on the Mac and 128 in Chrome.

Three rules bind the mix's code, and the rest of the design rests on them:

- **A pull does bounded work and nothing else.** It takes no lock, waits for nothing, allocates and frees
  nothing, and reads no file, clock or system call. Its work is linear in the voices sounding and the frames
  asked for. C11 asks this of an audio callback.
- **The frames depend only on the commands and the frame at which each was applied**, never on how the pull
  was split. Rendering 512 frames at once and rendering them one at a time give the same bits.
- **The frames are the same bits on every target.** The mix path uses only operations whose results are
  fixed by IEEE 754 and by integer arithmetic: add, subtract, multiply, divide, square root, compare. No
  platform maths function (`sin`, `exp`, `pow`), no fused multiply-add, no table built with one. The probe's
  mixer-shaped loop gave one digest natively, under Node and inside Chrome's audio worklet, at every pull
  size tried.

The third rule is here for proof, not for players. Every fault in sound is silent to an agent, so equal bits
are the one check of "Chrome plays what the Mac plays" that needs no ear and no tolerance.

### 2. The game side says what should be heard

A game holds **a handle**. Every call on it returns at once and never fails a frame. The handle is the one
authority for what *should* be heard: the sounds added, each emitter with its place and volume, the music
track, the three volumes and the listener. The mix is the one authority for what *is* sounding: voices, music
streams, their positions and their present gains. Neither holds world state, and nothing heard is read back
into a game's rules.

The handle turns each change into **a command**, which is plain data with a fixed layout. Commands travel one
way, from the handle to the mix, by a route that never makes either side wait:

- beside the mix in one process (the Mac, the simulator, a test), through a queue for one writer and one
  reader that neither locks nor allocates;
- in Chrome, as one message a frame to the audio worklet, where the mix lives in a WebAssembly instance of its
  own ([mechanism 10](#10-sound-outputs)).

Because commands are bytes either way, the mix that applies them is the same code in both.

A mix applies the commands that have arrived at the start of a pull, in order. A sound started by a frame is
therefore heard from the next pull: up to 512 frames later on this Mac, and 128 in Chrome.

**Nothing is in flight that the mix has no room for.** The handle sends a command only when the mix's queue
has room for it. Natively it sees the queue's room. In Chrome it learns it from the worklet's answers
([mechanism 10](#10-sound-outputs)). The rule for a full queue, in the table below, is the one rule for
pressure on every route.

**A play has a number, an identity, an epoch and one fate.** The handle gives every play call **a play
number**: a 64-bit count that is 1 for a handle's first play and rises by one with each call, so it is never
used twice, across output epochs and rebuilt mixes alike. The call returns it at once. It names that one call
and nothing else.

A play also carries **an event identity**, 64 bits that its
caller chooses, and the tick its event belongs to, or none. These are C11's durable event identity and
simulation time. The SDK gives its event's. A caller with no event, such as a menu's click, gives any number.
AUDIO carries both and gives them back, and reads no meaning into either: it never compares two plays by
identity, never refuses a repeat and never schedules by the tick. Which predicted event is heard, and that it
is heard once, stays the SDK's. Two plays made for one event share its identity and its tick, and differ by
their play numbers.

The handle stamps each play with [**the output epoch**](#10-sound-outputs) in which it was called, which is
C11's audio-device epoch. A play is given a voice only in the epoch it was called in.

Each play ends in exactly one **fate**. It is `started`, when the mix gave it a voice and rendered its first
frame, or it is the one cause it never started: `limit`, `pool`, `out of range`, `nothing pulling`,
`interrupted`, `queue full` or `bad value`. The fate is published as **an outcome**: the play's number, its
event identity, its tick, its epoch and its fate. This is the bookkeeping C11 asks of audio: the call is the event
seen, the command is the event queued, and the outcome says rendered or expired. The handle gathers outcomes,
its own and the mix's, into a list of a fixed size that the game drains when it chooses. Outcomes come from two producers, and the
order they are listed in is not promised. A reader matches each outcome to its play by the play number, and
never by its place in the list or by the event identity. If more arrive
between two drains than the list holds, the oldest are lost and the loss is counted, and
[the record](#11-the-record)'s counts by cause stay exact. An outcome says a play was mixed. It cannot say a
speaker played it.

**What a call does when it cannot be honoured.** Sound is presentation, so nothing is refused with an error
after setup ([the engineering rules](../../../.agents/skills/thrum-engineering/SKILL.md#engine-rules)):

| Case | What happens |
|---|---|
| A volume or pitch outside its range | Clamped, and counted |
| A value that is not finite | The call is dropped, and counted. A play's fate is `bad value`. A debug build asserts |
| The command queue is full | A sound that happens is dropped, with the fate `queue full`. A change of state is never lost: the handle keeps the latest value and sends it when there is room |
| Nothing is pulling ([B9](#what-a-game-must-be-able-to-hear)) | A sound that happens is dropped, with the fate `nothing pulling`. State is kept and is what sounds when pulling starts |
| Pulling stopped after the call and before the mix applied it | The play expires, with the fate `interrupted`, and is never heard ([mechanism 10](#10-sound-outputs)) |

Setup can fail, and returns a typed error with the state unchanged: adding a product that does not validate,
adding more sounds than the mix was made for, opening an output.

**The handle can rebuild a mix.** Since it holds everything that should be heard, an output that starts late,
or again after its device went away, is sent the present state: emitters and music sound, and no sound that
happened before is played. A new mix begins a new output epoch, so the rule for an interruption in
[mechanism 10](#10-sound-outputs) covers it.

### 3. Voices

**A voice** is one sounding instance of a sound. A sound that happens takes one voice, plays its frames once
and frees it. Two plays of one sound are two voices and are summed.

A cooked sound is 16-bit samples at 48 kHz, mono or stereo ([mechanism 9](#9-cooked-sounds-and-the-cook)).
A voice reads it at a **pitch**, a ratio from 0.5 to 2 that changes speed and pitch together, through a
four-point cubic between samples. At pitch 1 a voice gives the sound's own samples exactly, each divided by
32,768. The range is an octave either way because the cubic has no filter: above 2 the folding back of high
frequencies stops being slight. A voice with no place plays a mono sound equally in both channels and a
stereo sound channel for channel.

### 4. A place and the listener

**The listener** is one position, one unit vector pointing to its right, and one length, `near`. There is one
listener for a mix, as C11 asks. **A place** is a position and a **radius**, the distance at which the sound
is silent. All are three numbers, in the game's own units. A 2D game gives 0 for the third.

For a voice with a place, with `o` the place minus the listener's position, `d = |o|` and `x = o · right`:

- **gain** is `(1 - d/radius)²` inside the radius and 0 at it and beyond. It is 1 at the listener, falls all
  the way, and meets zero with no step, so a sound crossing its radius makes no click.
- **pan** is `p = x / sqrt(d² + near²)`, between -1 and 1. The channels are scaled by `sqrt(1 - p)` and
  `sqrt(1 + p)`, so the power heard does not change with pan, and a sound at the listener is as loud as the
  same sound with no place. `near` keeps the pan continuous as a place passes through the listener: it goes
  through the centre and does not flip.
- a stereo sound with a place is first summed to mono.

The curve's shape, `near`'s starting value and the glide below are tuned by ear at
[the owner's sitting](#what-only-an-ear-can-judge). The properties in the three points are not.

Gains are recomputed when a command moves a place or the listener, never once a pull, and each voice's two
channel gains then **glide** to the new values by a fixed step a frame ([mechanism 7](#7-glides-ramps-and-the-clip)).
Audibility is by radius alone. Whether a thing is on screen has no part in it, which C11 asks.

### 5. Emitters

**An emitter** is a looping sound that a thing makes: a sound, a place or none, a volume and a pitch. It
lasts until it is ended. The handle holds every emitter as plain data, and only some hold a voice in the mix.
Which do is settled once a frame, in the handle's update, by one policy. The items judge by this policy and
by nothing else.

- **Eligible.** An emitter is eligible while it is inside its radius, or has no place. A held emitter stays
  eligible.
- **Loudness.** An emitter's loudness is its volume times its distance gain from
  [mechanism 4](#4-a-place-and-the-listener), which is 1 with no place. Nothing else counts: not the sound's
  samples, the pan, a glide under way, a hold, or the three volumes. Of two equally loud emitters, the one
  started earlier ranks as the louder.
- **The margin** is a ratio in the mix's configuration. A challenger beats a holder only when its loudness is
  more than the holder's times one plus the margin.
- **The pass**, once an update, in this order:
  1. An emitter that holds a voice and is no longer eligible gives it up.
  2. While a voice of the emitters' share of the pool ([mechanism 6](#6-the-limit-and-the-pool)) is free and
     an eligible emitter has none, the loudest such emitter takes one.
  3. While the loudest eligible emitter without a voice beats the quietest emitter with one, the two change
     places.

So an eligible emitter that holds a voice keeps it until another beats it by the margin, and two emitters of
nearly equal loudness do not swap each frame. After a pass, the emitters holding voices are all eligible,
they number the smaller of the share and the eligible, and no emitter without a voice beats one with a
voice. An emitter with no place is always eligible. It holds a voice when the policy gives it one, like any
other.

An emitter given a voice starts at the loop's first frame, at zero gain, and glides up. One that gives its
voice up ramps out. The pass is arithmetic over plain arrays, with work that grows with the emitters and not
with their square, and with no command for an emitter whose state the mix need not know.

An emitter's voice wraps from its last frame to its first with no gap and no repeated frame. Setting its
volume or pitch, or moving it, glides and never restarts it. **Holding** it ramps it to silence and freezes
its position, and letting go ramps it back from that frame: a paused world's things wait this way. Ending it
ramps it out.

### 6. The limit and the pool

**A limit** belongs to a play: at most `n` voices of that sound at once. The mix counts the voices of the
sound that are still sounding when the command is applied, and drops the play if there are `n`. A voice stops
counting once its last frame has been rendered, so a play applied at the very next frame is admitted, and a
play is admitted whenever fewer than `n` are sounding. It is counted in the mix because only the mix knows
when a voice ended. A limit decides only whether a play starts. Each play it admits is a voice of its own,
summed with the others from its first frame to its last, so while four plays of a sound are sounding a frame
holds four copies of it.

**The pool** is the fixed number of voices a mix was made with, in two shares: one for emitters, which the
handle gives out by the policy above, and one for sounds that happen. When that share is full, a new play
takes the place of its quietest voice if the new one would be louder, and the displaced voice ramps out. If it
would not be louder, the new play is dropped. Both are counted.

The sizes of the pool, of each share, of the command queue, of the list of outcomes and of the table of
sounds, and the emitters' margin, are fields of the mix's configuration. Their defaults are the builder's to choose in WP1 and are recorded with the cost measured at
them. None is a limit this design states.

### 7. Glides, ramps and the clip

Nothing in the mix changes a gain in one step.

- **A glide** moves a gain towards its target by at most a fixed step each frame. Volumes, pan, distance and
  the three volumes all glide. A sound that happens starts at its gains, so its attack is its own. An
  emitter's voice starts at zero and glides up.
- **A ramp** takes a voice to silence over a fixed number of frames before it is stopped, held, displaced or
  cut, and back up when a held one is let go. The one voice that ends with no ramp is a sound that happens
  caught by an interruption ([mechanism 10](#10-sound-outputs)): nothing was pulling, so there was no frame
  to ramp over, and the new epoch rises from silence.
- **The clip** is the last thing a frame passes through. Below a knee a sample is unchanged, bit for bit.
  Above it the sample bends towards 1 and never reaches it, by a rational curve that is continuous and
  rising. Frames that reached the knee are counted, so a game that runs hot can see that it does.

Steps and lengths are counted in frames, which is what keeps the second rule of mechanism 1. Their starting
values, and the knee's, are the builder's and are tuned by ear after
[the owner's sitting](#what-only-an-ear-can-judge).

### 8. Music

A music track plays from its compressed form: what is added to the mix is the cooked bytes, and a stream
decodes only the samples each pull asks for. Nothing holds a track decoded.

- **Three stream slots.** One stream is current, and up to two are outgoing. On a change, every stream that
  is sounding becomes outgoing, and the new track starts as the current one from its first frame. The fade
  runs over the time the call gives, counted in frames, with `t` going from 0 to 1 across it. Each outgoing
  stream's gain is the gain it had at the change times `sqrt(1 - t)`, and the new stream's is `sqrt(t)`. From
  a steady track that is `sqrt(1 - t)` against `sqrt(t)`: both tracks sound all the way across the fade, each
  gain moves one way only, and the squares of the two sum to 1 at every frame. A fade time shorter than one
  ramp of [mechanism 7](#7-glides-ramps-and-the-clip) is run over one ramp.
- **A change during a fade carries the level through.** Both streams of the fade under way become outgoing.
  Each falls from the gain it had reached, by the rule above, across the whole of the new fade, while the
  third track fades in. Neither is cut short. If the squares of the gains summed to `P` at the change, they
  sum to `P × (1 - t) + t` across the new fade. That is 1 throughout when the change interrupts a cross-fade
  between two tracks, however early in it, and it rises steadily to 1 when the change interrupts a fade in
  from silence. So a change part-way never takes level out of the music, no gain steps, and no gain that was
  falling rises. The two outgoing streams reach silence together, at the end of the new fade, and their slots
  are then free.
- **A change while three streams sound waits.** It waits until fewer than three sound, which is at the latest
  the end of the fade under way, and then runs as a change like any other, with the fade time it was given.
  Only the change asked for last waits: a later one takes its place, and asking for the current track
  withdraws it. So no more than three streams ever decode together.
- **Saying the current track again does nothing** to what sounds. Saying no track is a change with nothing
  fading in: every sounding stream falls from the gain it has, by the rule above. It needs no slot, so it
  never waits, and it withdraws a change that was waiting. A track asked for while it is an outgoing stream
  is a change like any other: a new stream of it starts from its first frame.
- **A loop point.** A track that loops plays to its end and goes on from its loop point, for ever, with the
  frames of the cooked track in exactly that order. The cooked form is laid out so that going back to the
  loop point decodes nothing that is not played.
- **Music plays at pitch 1 and has no place.** The music volume and the master volume govern it. Holding
  emitters does not touch it.
- **Data that has not arrived.** In Chrome a track reaches the mix in pieces. A stream that reaches the end of
  what it has been given renders silence, counts it, and goes on from the same frame when more arrives.

**The codec is QOA**, "Quite OK Audio": 3.2 bits a sample by its specification, which is about 2.3 MB a
minute for 48 kHz stereo. Its decoder is integer arithmetic of a few operations a sample with no allocation,
so it runs inside a pull on every target, including the worklet's module, and needs no decoding thread and
no buffer between a decoder and the mix. The specification fixes the stream and the samples a decoder gives,
and leaves an encoder free to choose among valid streams. So the engine's decoder is held to the reference
decoder's samples exactly, and the cook's encoder is held to two things: its streams decode that way, and a
cooked track decodes to what its source holds, channel for channel, by a tone's frequency and level in each
channel. The second is compared with the source and not with another encoder, at margins any encoder that
follows its input meets. How close its choices come to the reference encoder's is not a pass condition. The cooked form names its codec, so another can be added without
changing what a game writes. [Techniques and evidence](#techniques-and-evidence) gives the account.

### 9. Cooked sounds and the cook

Two product kinds join the five in `thrum-asset`: **a sound** and **a music track**. Both are
content-addressed products in the store, validated when opened and before any frame is exposed, as a sprite
sheet is.

| | A sound | A music track |
|---|---|---|
| Holds | 16-bit samples at 48 kHz, one or two channels | QOA frames at 48 kHz, one or two channels, the codec's name, and the loop point or none |
| Played | Whole, from memory | From its compressed form |
| Size, by arithmetic | 5.8 MB a minute mono, 11.5 MB stereo | About 1.2 MB a minute mono, 2.3 MB stereo |

**The cook** is in `thrum-cook`, which is authoring only: no shipping package links it, its decoders or its
resampler. It reads a `.wav` (8, 16 or 24-bit integer or 32-bit float PCM) or an `.ogg` holding Vorbis, of
one or two channels at any rate, resamples to 48 kHz with a band-limited resampler, and writes one of the two
products. Band-limited has a number here, because a wrong resampler keeps the length, the pitch and the level
right and adds a tone the source does not have: a tone cooked from another rate leaves its image or its alias
at least 40 dB below itself. By arithmetic for an 8 kHz tone at 22,050 Hz, taking the nearest sample leaves
the image at 14,050 Hz about 7 dB below the tone and drawing a line between two samples about 10 dB below. A
windowed-sinc resampler leaves it past 60. A source is a sound unless the cook is told it is music, with its loop point in seconds. The cook
is told by a small file beside the source, in the form the cooker's other small files have when WP2 is built.
How a game spells that file, the SDK's `Music(..)`, and the asset catalog's entry are `GAME-SDK`'s.

The cook refuses, naming the file and the cause, and the store keeps the last good product: more than two
channels; no frames; a WAV encoding other than those above; an `.ogg` that does not hold Vorbis; a file that
is cut short or does not parse; a loop point at or past the end. Levels are left as authored.

**This settles the SDK's open question**, "which sound formats a `MusicAsset` streams from": a music track is
cooked from either source format, `.wav` or `.ogg`, into the one streamed form. A `.wav` source loses less,
since an `.ogg` has already been through one lossy codec.

### 10. Sound outputs

**A sound output** connects one mix to one device and pulls from it. There are three, and a mix has at most
one.

**Apple, for the Mac and for iOS.** An output audio unit, asked for 48 kHz stereo float, whose render
callback pulls the mix. On the Mac it is the default output unit, which follows the system's default device
when headphones are plugged in or pulled out, and which converts to the hardware's rate. On iOS it is the
remote I/O unit, with the audio session set to the ambient category, so the game's sound plays beside other
apps' and obeys the silent switch. It is reached through `objc2-audio-toolbox` and, for the session,
`objc2-avf-audio`, of the `objc2` family the shells already use.

**Chrome.** An `AudioContext` asked for 48 kHz and one `AudioWorkletNode`. The worklet's processor holds **the
mix module**: the mix built from the same source as a WebAssembly module that imports nothing, with a plain
exported-function interface and no `wasm-bindgen`. The page hands the output that module's bytes when it
opens it. Each frame the handle posts one message of commands. A sound's bytes are transferred to the worklet
before the first command that uses them, in pieces small enough that copying one does not make a pull late,
and the port keeps their order. No `SharedArrayBuffer` is used, so a page needs no cross-origin isolation. The
probe ran this shape: while the page was held for 500 ms the worklet rendered 501 ms of frames, with no pull
skipped.

**Chrome's port is bounded by answers.** Each message posted to the worklet is a task queued on the audio
thread, so only the sender can bound the work waiting there. The worklet answers every message it takes,
with the number of commands the mix has applied, the number of pieces it has copied, the record and the
outcomes. The handle posts by those answers:

- never more commands than the mix's queue has room for, by the last answer;
- never a piece of sound data while an earlier piece is unanswered, so at most one piece is in flight;
- a frame's commands ahead of the next piece, so a play or a listener update waits behind the copy of one
  piece at most, however long the track;
- no message at all while a fixed number are unanswered.

When a frame's commands cannot all be posted, the full-queue rule of
[mechanism 2](#2-the-game-side-says-what-should-be-heard) holds as it does natively: a sound that happens is
dropped with the fate `queue full`, and a change of state is kept at its latest value and posted when there
is room. So a play made while a track of minutes is arriving reaches the mix or is counted as dropped, the
listener the mix ends with is the last one set, and pulls go on throughout. The record holds the most
commands, pieces and messages that were ever in flight.

At the selected port settings, WP4 checks the tapped sample sequence across the transfer. To check delivery,
it brackets the transfer with fresh playback statistics and records the change in output underruns, or uses
a browser trace with monotonic callback timestamps
to compare elapsed time between completions with the duration of audio rendered. The comparison run keeps
the same output, plays, listener updates and duration with the track already loaded. Record machine load for
both. Investigate a gap against that control and repeat the pair once if one occurs. A reproducible loss of playback
during transfer calls for a repair. An isolated scheduling delay under load is a timing tripwire. [Web Audio playback statistics](https://www.w3.org/TR/webaudio-1.1/#AudioPlaybackStats)

**The buffer.** No device. A test, or the SDK's test harness, pulls frames when it chooses, so its time is
the frames it has pulled.

**Not pulling.** An output is in one state: starting, waiting for a press, running, suspended, or without a
device. Only `running` pulls.

- Chrome starts an `AudioContext` suspended until the page's first key or pointer press. The output listens
  for that press itself and resumes then. In the probe, commands posted before the press were delivered
  before the first pull, so music said on a title screen starts with the press.
- **Suspending is asked for, not observed.** The shell's lifecycle is `HOST`'s, as built. Whoever holds the
  output forwards "the app went to the background" and "the tab is hidden" to `suspend`, and the return to `resume`.
  The mix's clock is the frames pulled, so it stops while suspended. The iOS output also follows the audio
  session's interruptions, which are the device's and not the app's.
- If opening fails, the caller receives a typed setup error and the handle reports `without a device`.
  In Chrome this includes a rejection while setting up the worklet. Game updates continue, a play gets
  `nothing pulling`, and a working opening on the same handle restores the requested emitters and music.

**The output epoch.** An output counts its stretches of pulling. The output epoch goes up by one every time
pulling stops, by any route: a suspend, an interruption of the audio session, a device that went away, a
context the browser suspended, an output closed, or a new mix. It is the audio-device epoch C11 asks for,
and it is neither the tick nor the count of frames. The handle reads it to stamp each play. The output gives
a new epoch to the mix itself, outside the command queue and ahead of the first pull of that epoch, so no
play still on its way can get in front of it. A mix with no output is told that pulling stopped and started
by the same two calls, so a test drives an interruption with no device. At the first pull of a new epoch,
before any frame is rendered:

- every play stamped with an older epoch expires, with the fate `interrupted`, whether it was waiting in the
  queue or arrives later;
- every voice of a sound that happens is freed without another frame, and counted as cut by the
  interruption;
- emitters' voices and music streams are where they stopped. They take the handle's present state, and the
  whole output rises from silence over one ramp. An emitter ended during suspension contributes zero from
  the first resumed frame. On Mac and Chrome the regression case defers a sounding emitter's volume change
  against a full queue, ends it while stopped, then submits a silent play in the running epoch before the
  first update and performs that update before the first resumed pull. The play's numbered `started`
  outcome proves it reached the mix. With only that loop and the silent play in this case, the tap stays
  zero through the ramp and the following pull, and the ended voice is free.

That is C11's rule for an interruption: one-shots already queued are consumed and never replay, and what is
continuous goes on from current state.

#### A lost device is found again

Added 13 December 2026 for WP6. As WP3 built it, a Mac output that lost its device closed, dropped its
route listeners, and waited for a caller to open it again, and an output whose first opening found no device
never listened at all. No caller did open it again: the SDK's owner opens once and then calls only `service`.
So pulling out headphones, or starting a game before a device was there, left the game silent until it was
quit (the code review of 12 December, AU1-1).

**The output finds a device itself.** An owner says once that it wants sound, by opening, and takes that back
by closing. Between the two, the Mac output is **wanted**, and a wanted output that is without a device
tries to open on the system's present default device from inside `service`, the call its owner already makes.
No caller opens it again, and nothing else is asked of an owner.

- **What prompts a try.** The output keeps listening for the system's default output device for as long as it
  is wanted, with or without a device, so a device that arrives or becomes the default prompts a try at the
  next `service`. A notification alone is not enough, because a try can fail on a device that is the default
  and not yet ready, as a Bluetooth device is for a moment, and nothing more is then signalled. So a wanted
  output without a device also tries again after **the retry interval**, a fixed time between a quarter of a
  second and two seconds that WP6's builder chooses and records.
- **What a try costs.** `service` between tries does what it did: atomic reads, and now one read of the
  clock while the output is without a device. A try runs on the owner's thread, never in a pull and never in
  the game's frame.
- **A failed try changes nothing.** The state stays `without a device`, the epoch does not move, the handle
  goes on working and a play gets `nothing pulling`.
- **A try that works is a working opening**, as above: it restores the requested emitters and music at the
  handle's present state, rising from silence over one ramp. The loss closed the epoch once, when pulling
  stopped, and the opening does not close it again. A one-shot caught by the loss has expired under its
  number and is never heard late.
- **The owner's word wins.** An output its owner closed is not wanted and is never opened by `service`. An
  output its owner suspended makes no try until the owner resumes it. A first opening that fails still
  returns its typed error to the caller, once, and the output stays wanted.
- **A healthy change of route is not a loss.** The default unit follows a change of default device while the
  old one is alive, as it did. Only a device that went away closes the epoch.

This is the Mac's. The iPhone output keeps its audio-session path as WP3 built it, where a reset of the media
services already opens the unit again.

**The device-free stand-in replaces Core Audio and nothing else.** WP3's test of a lost device passed while
the real path failed, because its stand-in branched the owner's own decisions and signalled a change after
the output had closed, when Core Audio, with no listener left, signals nothing. From WP6 the stand-in takes
the place of the calls into Core Audio alone: whether there is a default device and whether it is alive, the
registering of a listener, and the audio unit. Whether to close, to try and to open is decided by the same
code for both. The stand-in delivers a notification only where a listener is registered at that moment, as
Core Audio does. No check unplugs a real device, so the proof of a real loss stops at that boundary, and a
reviewer traces the native side of it.

**Silenced, with a tap.** An output can be opened silenced, for proof. It does everything an audible output
does, up to and including writing the mix's frames into the device's own channel buffers in the device's
layout. **The output tap** then copies what those buffers hold into a store of a fixed size, made when the
output was opened, and only after that are the buffers zeroed. So the tap holds what the device was handed,
after the adapter's conversion, and nothing is heard. A silenced output differs from an audible one in those
two steps alone. The tap is read from the game's side after a run.

### 11. The record

The mix publishes a record that the handle reads without waiting: voices sounding and the most there have
been; emitters, how many are eligible and how many hold a voice; plays started; plays that never started, by
fate (the limit, a full pool, out of range, nothing pulling, interrupted, a full queue, a bad value); voices
displaced; voices cut by an interruption; outcomes lost; values clamped; frames that reached the clip's knee;
music streams, the current track and its position; frames a stream rendered silent for want of data; the
command queue's high-water mark; frames pulled; the output epoch; and the output's state. An output adds what
it knows and marks the rest absent: the device's rate and channels as read back, its reported latency, the
times at which a command was written and applied, and in Chrome the most commands, pieces and messages in
flight.

### 12. The reference script and the handle run

Two proofs go through every device. They show different things, and neither stands in for the other.

**The reference script** shows that the arithmetic is the same everywhere. It is one script of commands, each
with the frame at which it is applied, over sounds made by integer arithmetic and, from WP2, cooked fixtures.
It exercises mechanisms 3 to 8 as the mix sees them. Its rendered frames are folded into **a digest**, and
the digest is kept beside the crate's tests. The same script is run to a buffer natively, by the mix module
under Node, through the Mac's output, in the simulator and inside Chrome's worklet, and each must give the
kept digest.

A run through a device applies each command at its frame from inside the pull, by splitting the pull there,
which the second rule of mechanism 1 makes harmless. The output is opened
[silenced](#10-sound-outputs), and the digest is folded from the output tap: from what was written to the
device's channels, and not from the mix's own frames. An adapter that hands the device silence, or the
channels the wrong way round, gives another digest.

**The handle run** shows that a game's own calls reach the device. The script's commands never pass through
the handle, the queue or, in Chrome, the port, so the digest alone would pass an output that ignored every
call a game made. The handle run uses only [what AUDIO provides](#what-audio-provides), as a game does, and
applies nothing from inside the pull. It makes a mix, opens a silenced output, adds a stereo sound whose two
channels differ, and plays it once from the game's side with no place, at volume 1 and pitch 1. The tap must
then hold that sound's samples exactly, whole and once, with its first channel in the device's first channel
and zeros around it, and the play's outcome must be `started`. The same run with no play must tap only
zeros. Where in the tap the sound begins is not fixed, since the call is tied to no frame. WP3 runs it on the
Mac and in the simulator, and WP4 in Chrome. For the SDK's hit example, the Chrome handle also submits
a play at pitch 1.0625 with a limit of 4 through the same port. For that play number, the pitch the
worklet's production mix uses to start the voice must equal 1.0625, and the limit it uses for voice
admission must equal 4. WP1.1 and WP1.3 cover interpolation and overlapping voices in the buffer.

**The handle run for layers** is WP5's, on the Mac and in Chrome, for the same reason: the reference script's
layered section is applied inside the pull, so by itself it would pass a handle that sent the mix no layer
gain and no replaced track. Through the handle alone, on recordings and layers the test can tell apart in
the tap, a four-layer track is said with gains that are not all 1, two of its layers are moved, one to a
gain between 0 and 1, and the track is replaced while it plays. The tap must show each change, read as each
layer's gain and as which recording sounds: frames that the first recording playing on at its first gains
could not give.

Both are silent, so a check makes no noise on the owner's Mac, and a reviewer judges each from its record.

The digest changes only when the mix's arithmetic or the script is changed on purpose, such as a curve tuned
after the owner has listened. The log says so each time.

### 13. Music in layers

A music track may hold several **layers**: recordings of one piece of music, cut to the same length, that are
meant to sound together. A game turns each up and down as play changes, and the piece never loses its place.
This is what Godot's `AudioStreamSynchronized` and the multi-track instruments of FMOD and Wwise give, without
their transitions on a beat, which stay [not built](#purpose-and-scope).

- **One stream, one position, every layer.** A stream of [mechanism 8](#8-music) decodes all of its track's
  layers in step from one position. A layer is never a stream of its own, so layers cannot drift, and they
  pass the loop point together. A track of one layer is a track as built: it plays to the same frames, and
  the reference script's section for single tracks keeps its digest.
- **Up to four layers a track**, which with three stream slots is at most twelve decoders in a pull. The
  number is a capacity of the mix's configuration with that default, and a pull's work stays linear in it.
- **Each layer has a gain from 0 to 1, and the handle says them with the track.** "Say the music" takes a
  track or none, a fade time, and a gain for each of the track's layers in the track's order, all 1 when none
  is said. Saying the current track again restarts nothing, and each layer is judged by its own target:
  - **A layer whose target is unchanged is left alone.** If it is still moving, it keeps its steps and
    arrives at the frame it was going to arrive at, whatever fade time the new say gives.
  - **A layer whose target changed moves from the gain it has reached** to the new target in equal steps
    over the fade time given, counted in frames, and never in one step. A fade time shorter than one ramp of
    [mechanism 7](#7-glides-ramps-and-the-clip) is run over one ramp.

  So a game may state every layer's gain every frame, which is how the SDK's frame functions speak. A layer
  said at 1 with a fade of one second, and said so again sixty times in that second, is at 1 after 48,000
  frames. A mix that began a new fade at each say would have reached `1 - (59/60)^60`, about 0.635. Changing
  one layer never restarts another.
- **A silent layer keeps its place.** A layer at gain 0 is still decoded in step, so one brought in after a
  minute sounds from the minute's frame. The frame a stream gives is the sum of each layer's frame times its
  gain, and that sum is what the stream's cross-fade gain and the music volume then scale.
- **A change of track carries the layers with it.** When a layered track becomes outgoing, its layers hold
  the gains they had reached and the stream falls by mechanism 8's rule, so the squares of the stream gains
  sum as that mechanism says whatever the layers are doing. The new track's layers start at the gains said
  with it.
- **The cooked form holds the layers side by side in time.** A layered track is one product: its layers'
  codec frames are laid out in the order they are played, every layer's for one stretch of time before any
  layer's for the next. So what has arrived of a track in Chrome holds every layer up to one frame, and a
  stream that runs out of data falls silent in every layer at once and goes on in step when more arrives.
- **A layer has a name, and the cooked track holds the names in order.** A layer's name is its recording's
  file name without the extension, so `hunt.ogg` and a `hunt.wav` saved in its place are one layer. A track
  cooked with no layers file has one layer, with an empty name. Gains are still said by a layer's place in
  the track's order. The names are how a replaced track is told from a track with another list, below, and
  the handle gives a track's names in order to a caller that asks.
- **Every layer is validated when the track is opened**, as [mechanism 9](#9-cooked-sounds-and-the-cook)
  says of any product: the number of layers, the payload's length against the frames, channels and layers,
  and every codec frame's header in every layer, before any frame is exposed. A track given in pieces is
  checked piece by piece: each frame header that has arrived, in whichever layer, is checked when its piece
  is given. A piece that ends part-way is a transfer that is not finished, and is accepted. A piece whose
  arrived data disagrees with the track's header is refused when it is given, with a typed error, and the
  track stays as it was before that piece.
- **The cook takes one small file that names the layers' sources**, and refuses, naming the files and the
  cause: layers that differ in length after resampling by even one frame, layers that differ in their number
  of channels, more layers than four, no layer, and two layers of one name. The loop point is the track's and
  is said once. A layered track costs its layers' size: four layers of stereo are about 9.2 MB a minute,
  which a game in Chrome downloads before the track can start.
- **Every recording the file names is an input of the track**, with the small file itself. Saving any one
  of them, with the small file untouched, cooks the track again and publishes the new product under the same
  logical name, as C05's dependency-hashed products ask. A cook that keyed the track on its small file alone
  would hand a running game the old music after a recording was saved.
- **Replacing a track.** "Replace" takes a music track as it takes a sound, and takes only data whose layer
  names, in order, are those of the data it replaces. That is the common save: a recording saved over, a
  recording in another format under the same name, or another loop point. Replacing a track that is not
  sounding changes what the next "say" of it plays. Replacing the track that is current is a change to the
  new data: the new data starts from its first frame and cross-fades in over one second, with each layer at
  the gain last said for it, as a change to another track would. A stream goes on decoding the data it
  started on until it ends, so for that second the two recordings sound together under one track identity.
  The old data is released on the game side, in a call on the handle and never in a pull, once no stream
  holds it. Data no stream holds, as when the track is not sounding, may be released inside the replace call
  itself. Data a stream is decoding is kept through every pull that uses it and released in a later call on
  the handle. This is what lets a saved music file be heard in a running game.
- **Data with another list of layers is refused.** A layer added, taken away, renamed or moved makes another
  list. "Replace" then returns a typed error that says so, and nothing changes: the track keeps its data, and
  what is sounding goes on with its gains. Gains are said by place, so carrying them to another list would
  turn down the wrong recording, and no rule of AUDIO's can know which place a caller's code means. A caller
  that wants the new list adds it as a track of its own. For the SDK a changed list is a change to its asset
  catalog, so it reaches a game only with a catalog built from it
  ([its entry](../GAME-SDK/DESIGN.md#layers-and-saved-sounds)).
- **A rebuilt mix goes on from where the old one stopped.** The handle can rebuild a mix
  ([mechanism 2](#2-the-game-side-says-what-should-be-heard)), and in Chrome every output closed and opened
  again is one. For music, "where they stopped" in [mechanism 10](#10-sound-outputs) means all of this, for
  each stream that was sounding: the data it was decoding, which during a replacement is not the data its
  track identity now names; its position; its stream gain and how far its fade had run; and for each of its
  layers the gain reached, the target, and the frames its move had left. So a cross-fade or a layer's move
  cut by the rebuild ends when it would have ended, neither at once nor from its start, and a replacement
  cut part-way still has the old recording falling as the new one rises. The whole output then rises from
  silence over one ramp, as any new epoch does.

The layer gains are the game's to choose. Mapping one number, such as how hard a fight is, onto four gains is
a few lines of a game's frame function, and the SDK shows it in its guide.

## What AUDIO provides

To `GAME-SDK`, and to any game on the engine's own API. This section is the definition
[the module list's interface row](../ARCHITECTURE.md#interfaces-track-7) points to. Names of Rust items are the
builder's; the calls and their meaning are fixed here.

| Call | Meaning |
|---|---|
| Make a mix, from a configuration | Fixed capacities. Gives the handle |
| Add a sound, add a music track, from a cooked product | Validates. A typed error if it does not, or if the table is full. Gives an identity. A music track's layer names are read back in order |
| Replace or remove a sound | Voices already sounding finish on the data they started with. New plays use the new data. The old data is released on the game side, after the mix has let go of it |
| Replace a music track | [Mechanism 13](#13-music-in-layers): data with the same layer names in the same order. The next say plays the new data, and a current track changes to it with each layer at the gain last said. The old data is released on the game side once no stream holds it, at once when none does. Data with another list of layers is a typed error, and nothing changes |
| Play a sound | Volume 0 to 1, pitch 0.5 to 2, a place or none, a limit or none, an event identity, and a tick or none. One voice, [B1](#what-a-game-must-be-able-to-hear) and [B2](#what-a-game-must-be-able-to-hear). Gives the play's number at once. No result to wait for: its fate comes later, as an outcome under that number |
| Read the outcomes | Drains the outcomes gathered since the last read: for each play its play number, event identity, tick, epoch and fate, in no promised order ([mechanism 2](#2-the-game-side-says-what-should-be-heard)) |
| Start an emitter | A sound, volume, pitch, a place or none. Gives an identity |
| Set an emitter's volume or pitch; move it; hold it or let it go; end it | [Mechanism 5](#5-emitters) |
| Set the listener | Position, right, `near` |
| Update a placed emitter's [room path](#the-door-between-two-rooms-wp8) | The caller supplies committed segment queries, coverage and candidate openings. The handle reports direct, through an opening, occluded or unknown and the chosen length where known |
| Follow a [moving emitter](#a-pass-in-front-or-behind-wp9) | Supply the selected listener's forward direction, elapsed time, discontinuities and sound speed in game units per second. Request stereo or headphones and read back the active mode and any fallback reason |
| Prioritise plays and emitters, and keep [virtual loop phase](#a-crowd-wp10) | In the opt-in crowded mix: priority on plays and emitters (with speech ranked above default effects) and virtual phase continuity across eviction, range exit and hold while preserving the two pool caps |
| Stream a music track in [bounded blocks](#a-crowd-wp10) | Open a cooked single- or multi-layer track from its header with a fixed block-queue capacity, feed validated compressed blocks with non-blocking backpressure and next-offset guidance, and read block-queue occupancy and high water |
| Say the music | A track or none, a fade time in seconds, and a gain for each of the track's layers in order, all 1 when none is said. The same track said again restarts nothing: a layer whose gain is unchanged keeps the move it is making, and one whose gain changed moves from where it is ([mechanism 13](#13-music-in-layers)) |
| Set the volumes | Master, music, effects. Each is a linear gain from 0 to 1. How a slider maps to it is the SDK's |
| Update, once a frame | Settles which emitters hold a voice and sends the frame's commands |
| Read the record | The latest the mix published |
| Open an output for a mix, audible or silenced; suspend; resume; read its state and its epoch; read a silenced output's tap | [Mechanism 10](#10-sound-outputs). In Chrome, opening takes the mix module's bytes |
| Service an Apple output, from its owner's thread and often | Handles the device's and the audio session's notifications. From WP6, on the Mac it also [opens a wanted output that is without a device](#a-lost-device-is-found-again), so an owner that opens once and then only services gets sound back after a loss |
| Pull frames into a buffer; say that pulling stopped or started | For a mix with no output. Interleaved stereo float. Stopping and starting are the calls an output uses, and advance the epoch the same way |
| Cook a source | In `thrum-cook`: source bytes and "sound" or "music with this loop point" give product bytes or a named refusal. Music may be given one to four layers' sources, of one length and of different names, and each is an input of the track |

What stays the consumer's: which events make a sound, the event identity and tick each play is given, and
that a predicted event is heard once, since AUDIO plays what it is told and never chooses between plays;
keeping, under each play's number, whatever it wants to say about that play when its outcome arrives, such as
the place and volume `screen.sounds()` reports; what a pause
holds; the camera a listener is taken from and the `near` it is given; the radius of a sound played at a
place with none said; the catalog and the `Music(..)` file, and that a game is given a track only with a
catalog whose layers are that track's; forwarding the lifecycle; and the web build step
that puts the mix module beside the game's own, for which AUDIO gives one documented command.

`thrum-audio` is a crate of its own. A package that does not name it links none of it.

## Techniques and evidence

**One software mix on every target, against the platform's own mixer in the browser.** The earlier family
design proposed a Web Audio node graph for the browser and a native mixer elsewhere, with "the same cue,
scheduling, voice and bus semantics" in both. That is two mixers to keep equal by ear. One mix needs the
browser to run it off the page's thread, which the probe showed an audio worklet does with no cross-origin
isolation. It would change if a target could not run the mix module on its audio thread.

**Own outputs, against `cpal`.** `cpal` 0.18.2 is the usual Rust route to a device. Read from its source: its
default web backend refills buffers from a timer on the page's thread, so a long frame is a gap in the sound;
its worklet backend needs atomics, `-Zbuild-std` and cross-origin headers, which no Thrum page build has; and
on the Mac it sets the device's nominal sample rate to the one asked for, which changes it for every other
program. Its
coverage of Windows, Linux and Android is not wanted yet. The Apple output is a few hundred lines over one C
API that the probe drove. It would change when a desktop target beyond the Mac is commissioned: `cpal`
would then be the output there, behind the same pull.

**No audio engine crate.** `kira`, `rodio` and Bevy's audio stack bring a mixing graph, clocks and effects,
which the small form rules out, and all reach the browser through `cpal`. miniaudio, the earlier design's
candidate, reaches the browser only through Emscripten.

**QOA for music, against Vorbis and Opus.**

| | QOA | Vorbis | Opus |
|---|---|---|---|
| Size, 48 kHz stereo | About 2.3 MB a minute | About half of that or less at the usual settings | Smaller again |
| Decoder | Integer, a few operations a sample, no allocation, about 400 lines in its reference | `lewton`, pure Rust, MIT or Apache-2.0, widely used, last released in 2021; allocates as it decodes | Pure-Rust ports of libopus appeared this year (`opus-rs`, `ruopus`), all at 0.1 |
| Where it decodes | Inside the pull, on every target | A thread and a buffer natively; in Chrome, the worklet or the page | As Vorbis |
| A loop point | Exact, at any frame | Needs decoding before the point to settle | As Vorbis, with more to settle |

QOA is the one that keeps mechanism 1 whole: one path, no thread, nothing between a decoder and the mix that
can run dry. Godot took it up in 4.3 for imported sounds, and raylib plays it. It costs size, and it is lossy
in its own way: whether its noise can be heard in music is [the owner's to judge](#what-only-an-ear-can-judge).
It would change if the owner hears it, or if a published demo's download matters more than this plan
assumes. Opus would then be added as a second codec in the cooked form, with a decoder audited at that time,
and no game changes.

**Sounds as 16-bit samples.** A short sound costs little held decoded, and a voice then reads memory. A long
ambience belongs in a music track.

**`lewton`, `hound` and `rubato` in the cook only.** Each is permissively licensed and none reaches a
shipping package. `symphonia` decodes more formats and is MPL-2.0, which the project's licence rule does not
clearly admit, so it is not used.

**Equal bits across targets.** Cheap here, because a mixer is sums and products. What it forbids is small:
platform maths functions, where a square root or a rational curve does the same job.

## The system as it runs

### State and owners

| State | Owner | AUDIO's part |
|---|---|---|
| The world, and which events happened | `thrum-core`, through the game | None. AUDIO is told what should be heard |
| What should be heard | The handle | Plain data, set by the game each frame |
| What is sounding: voices, streams, positions, gains, the frames pulled | The mix | The only place sound is summed |
| The device stream and whether it is pulling | The sound output | One for a mix |
| Cooked products, the store, the manifest, live edits | `CONTENT-LOOP`, as built | Adds two product kinds with their validation and their cook |
| The app's lifecycle | `HOST`, as built | Offers `suspend` and `resume`. Observes nothing of the app itself |
| Capability status | `docs/design/maturity.json` | An entry, with implementation, correctness and device kept apart, and "heard" not judged until the owner's sitting in `GAME-SDK` WP19 |

### From a source file to the ear

A `.wav` under a game's assets is cooked to a sound product and published in the store's manifest. The game
resolves its name to the product's bytes, by mapping it natively or by fetching it in Chrome, as it does any
product. That loading is off the frame and is the game's to schedule. Adding the product to the mix validates
it and costs no decode and, natively, no copy. A play is then a command, a voice, frames in a pull, and the
device.

### A frame and a pull, walked

1. Frame functions call the handle. Each call updates the handle's own data and, where the mix must know,
   appends a command. No call waits.
2. The game calls update once. The handle runs [the emitters' pass](#5-emitters), starts and ends voices
   for those that gained or lost one, and sends the frame's commands that the mix has room for: nothing more
   natively, one message in Chrome.
3. On the audio thread, a pull first takes a new output epoch if one has begun, then frees the voices that
   rendered their last frame, then applies the commands that have arrived, in order.
4. For each sounding voice it reads the sound through the cubic at the voice's pitch, multiplies by the two
   gliding gains and adds into the stereo sum for its route.
5. Each music stream decodes the samples this pull needs, takes its fade gain and is added to music.
6. With [bus processing](#named-buses-wp7) enabled, the mix applies the bus gains, filters and ducking.
   The player volumes, resume ramp and final clip apply as before, and the record is published.
7. The frames go to the device: 512 at a time on this Mac, 128 in Chrome.

## Proof

No agent can hear. An agent proves what was mixed and what the device was handed, and
[an ear](#what-only-an-ear-can-judge) judges the rest.

| What | Proof | Where |
|---|---|---|
| B1 to B6, B10 and the record, as arithmetic | CPU tests on the buffer, each on the smallest script that shows the behaviour, comparing frames with a plain statement of what they must be | WP1, WP2. Guards in `./dev check` |
| B9 and C11's interruption: a play caught by an interruption expires under its identity, one-shots are cut, and what is continuous goes on | CPU tests on the buffer, through the calls an output uses to say pulling stopped and started | WP1 |
| B7, a pull's bounded work | A test that counts allocations in a pull with every mechanism at work; a test that watches replaced data being released on the game's side, since the test kit's counter does not count frees; and a reviewer's question on locks, frees and system calls | WP1 |
| B8, one mix | The reference script's digest: natively, and by the mix module under Node | WP1, WP2 |
| Cooked forms | Each source format cooked and compared with its source; a resampled tone's image and alias held 40 dB down; hostile products refused; the decoder exact against QOA's reference, the cook's streams decoded by the reference, and a cooked track's two channels compared with its source's | WP2 |
| Each output | [The handle run](#12-the-reference-script-and-the-handle-run): a sound played through the handle, found in the output tap. The reference script through the device, silenced, to the kept digest folded from the tap. The format read back from the device; suspend and resume, with a play caught by the suspend expired; in Chrome a held page and a first press | WP3, WP4 |
| Chrome's port stays bounded | A track of minutes transferred while a script plays sounds and moves the listener each frame: every play is in the tap or has an outcome that says why not, the listener applied last is the last one set, the most commands, pieces and messages in flight stay inside their bounds, and the tap preserves the sample sequence. Delivery during transfer is measured against the same workload with the track already loaded ([mechanism 10](#10-sound-outputs)) | WP4 |
| B11 | The dependency closure of a package without sound, and of the audio crate without the cook | WP2 |
| B13 and a replaced track | CPU tests on the buffer and of the cook, on short fixtures whose layers and recordings can be told apart in the output: a layer brought in late is shown 90,000 frames in, which shows the mechanism, and the literal minute is `GAME-SDK` WP18's, in the buffer through the SDK's calls. A gain said again every frame; a replaced track's old data released at once when no stream holds it and after its stream ends when one does; a saved recording published under the track's name; a changed list refused; hostile layered products refused. The reference script's layered section to the kept digest on the Mac's output and in Chrome's worklet. [The handle run for layers](#12-the-reference-script-and-the-handle-run) on both. In Chrome, an output closed and opened again part-way through a replacement | WP5 |
| A lost or absent Mac device is found again | Device-free tests through the stand-in, on an owner that opens once and then only services: a loss with a replacement, no device at the first opening, a device that is ready only after a failed try, and an owner's close and suspend. One run on the Mac's real output, silenced, to show a healthy device is opened once and left alone. A reviewer's question on the native path, which no check can unplug | WP6 |
| Costs | [Tripwire records](#performance) | WP1 to WP4 |

Proof stops at the device's own buffers. That a speaker played them, at the right speed and on the right
side, and that they sound right, is the owner's to hear.

## What only an ear can judge

The owner judges how the engine sounds once, in `GAME-SDK` WP19, the sitting the module list gives it, with a
2D game and a 3D game written on the SDK. That sitting is the single acceptance point for sound. No item in
this module waits for the owner, none judges sound, and no reviewer is asked to.

What an ear can find in the engine's part, for whoever writes that sitting's list:

1. Sound comes out, on the Mac and in Chrome.
2. Left is left and right is right.
3. A known sound is at its own pitch and speed.
4. Nothing crackles, drops out or clicks: in steady play, as sounds start and stop, at forty hits a second,
   and while the window is dragged or a heavy frame runs.
5. A thing moving past and away sounds natural: its loudness with distance, and its side.
6. Music is clean: no hiss or grit that its source does not have.
7. A cross-fade has no dip, and a loop has no bump.
8. A crowded loud moment gets dense, not harsh.
9. A press is heard when it is made.

A "no" to any of these comes back to this module as a work package planned from the owner's words, and is
tuned or fixed here: the curves of mechanism 4, the steps of mechanism 7, the codec of mechanism 8, or a fault
in an output. None reopens the SDK.

**The listening room** is a diagnostic and not a gate. It is the runnable example of the engine's guide to
sound, built in WP4 on the engine's own API: a few real sounds, a thing that moves past, and two music tracks
to change between. Both documented launches select audible output by default, with Chrome starting playback
on the first press. The automated run explicitly selects silenced output. WP4 traces each documented launch
to the mode passed when opening its adapter. A developer can use the room to locate a fault heard in a
game and listen again after tuning.

## Risks

1. **The worklet's instance stalls when a large sound arrives.** Copying a piece into the module's memory, or
   growing that memory, happens on the audio thread between pulls, and many small pieces can queue ahead of
   a click. [The port's bounds](#10-sound-outputs) keep one piece in flight and put commands ahead of the
   next. Early sign: the time one message takes in the worklet against the time of one pull, and the wait of
   a play made while a track arrives. WP4 measures both and sets the piece size from the result.
2. **Chrome's first press never comes**, for a demo that plays itself. The output stays waiting and the game
   runs silent. That is the browser's rule and is the SDK's to show to a player.
3. **QOA's noise is audible in quiet music.** Early sign: only the owner's ear, in `GAME-SDK` WP19. The cooked form's codec name
   is the way out.
4. **The simulator's output does not behave as a phone's.** It proves function. The audio session's category
   and its interruptions are designed for and cannot be shown there.
5. **A builder reaches for a maths function in the mix**, and the targets drift apart by a bit. Early sign:
   the mix module's digest under Node, in WP1.
6. **The digest is taken for the sound.** A wrong curve gives a stable digest too, and so does an output that
   ignores a game. The CPU tests compare frames with what they must be, the digest only carries that to the
   other targets, and the handle run shows a game's calls arrive.
8. **The stand-in passes and the Mac does not**, as happened to WP3's test of a lost device. From WP6 the
   stand-in replaces Core Audio's calls alone and signals only what a registered listener would hear
   ([mechanism 10](#a-lost-device-is-found-again)), and a reviewer traces the native side. Early sign: a
   branch on the stand-in anywhere but at a call into Core Audio.
7. **Two modules edit the cooker at once.** `GAME-SDK` WP3 and WP4 change `thrum-cook` for sheets and
   content. WP2 here adds a kind beside theirs and integrates on what has landed.

## Performance

**Two contracts**, each a guard and not a tripwire, because C11 asks them: a pull allocates nothing, and no
call from a frame waits on a pull.

**The account.** A pull is linear in sounding voices times frames, a few multiplications and one cubic for
each. A music stream adds a fixed cost a frame for each of its layers. The handle's update is linear in emitters, arithmetic only.
Adding a sound decodes nothing.

**Tripwires**, recorded with the load on the machine and investigated while building goes on. None is a pass
condition beyond a missing measurement or a collapse:

- the time to render a minute of sound with the pool full and three music streams, natively and in the mix
  module, as a share of real time. From WP5 the three streams are also timed with four layers each, which
  is twelve decoders and the most a pull can hold. A collapse is a mix slower than real time;
- the handle's update with 10,000 emitters of which 2,000 moved;
- in Chrome, the longest a message keeps the worklet from a pull, and the longest a play waits from its call
  to the pull that applies it while a track of minutes is arriving;
- the time from a play call to its first frame leaving the mix, with the device's reported latency beside it;
- cooked bytes for a second of each kind, and the cook's time for a second of source;
- about 25% over a comparable earlier record, the vision and scope document's figure.

## Rules for builders

These hold in every work package.

- **No agent judges how anything sounds.** An item that seems to need an ear is a question for the log, not a
  guess.
- **Nothing this module adds makes a sound** during `./dev check`, an item's check or a build. A run through a
  device is opened silenced, as [mechanism 10](#10-sound-outputs) says. Only the listening room, when a person
  runs it, is audible.
- **Equal bits, or stop.** If a target cannot be made to give the kept digest inside the operations
  [mechanism 1](#1-one-mix-pulled) allows, keep the first frame that differs with both values and end
  `BLOCKED`. Do not compare with a tolerance, shorten the script or drop a target.
- **The reference script's digest changes only on purpose.** Record the cause and the old and new digest in
  the log.
- **No time, byte count or allocation count stops the build** (the vision and scope document, decision 3),
  apart from the two contracts in [Performance](#performance). Record a row that trips a tripwire as
  measured, note what you found in the log, and keep building.
- **Record only runs of the commit being claimed**, with the load on the machine.
- **`thrum-asset` and `thrum-cook` are `CONTENT-LOOP`'s.** This module adds two product kinds and their cook
  there. Any other change to them is a proposal in the log and `BLOCKED needs_dependency`.
- **Chrome and the simulator start outside the Codex sandbox.** If a launch is refused, leave the item open
  and say so. Do not substitute Node or another target's result for an item whose target is Chrome or the
  simulator.

## Open questions

- **The defaults of the pool, its shares, the queue, the list of outcomes and the table of sounds.** WP1's
  builder chooses them and records the cost at them.
- **The starting values of the ramp, the glide, the knee, `near` and the emitters' margin.** WP1's builder
  chooses. They are tuned after the owner's sitting, if the owner asks.
- **The piece size for sound data in Chrome, and how many messages may be unanswered.** WP4 measures and sets
  them.
- **Whether QOA is good enough for music.** The owner's sitting in `GAME-SDK` WP19 settles it.
- **Whether headed Chrome's reported latency differs from the 32 ms headless Chrome reported.** WP4 records it.

## The work packages

The first six, in build order. WP7–WP10 extend these below. [The plan](PLAN.md) names each and [the done-when file](DONE.json) holds its items.

| Work package | Builds | Waits for |
|---|---|---|
| WP1 | Mechanisms 1 to 7 and 11 with no device, with outcomes and the output epoch driven in the buffer, the reference script, and the mix module built and run under Node | Nothing |
| WP2 | Mechanisms 8 and 9: the two product kinds, the cook, the codec, and music in the buffer | Nothing |
| WP3 | The Apple output, on the Mac and in the simulator, with the silenced opening, the output tap, the output epoch across a suspend, and the handle run on both | Nothing |
| WP4 | The Chrome output with its bounded port, the handle run in Chrome, the build command for the mix module, the engine's guide to sound with the listening room as its example, and the maturity entry. `GAME-SDK` WP18 waits for it | Nothing |
| WP5 | Mechanism 13: music in layers and a replaced track, in the buffer, in the cook and the cooked form's reader, in the reference script and the handle run for layers on the Mac's output and in Chrome's worklet, across a Chrome output opened again, with the guide's page for both. The simulator's output is the Mac's code and was proved in WP3, so it is not run again. **`GAME-SDK` WP18 waits for this too** | Nothing |
| WP6 | [A lost device is found again](#a-lost-device-is-found-again), in the Mac output's owner, with the stand-in narrowed to Core Audio's calls and the crate's guide and README saying what an owner does. From the code review of 12 December, finding AU1-1. No consumer changes | Nothing |

The owner's judgement of how it sounds is not a work package here. It is `GAME-SDK` WP19's
([what only an ear can judge](#what-only-an-ear-can-judge)).

## Named buses (WP7)

Track 15 S1, after WP1 and WP5. With two voices speaking over a change of layered music, hear both
lines, the effect at its own level and one dip in the music that ends after the last line. Route a play
once, including its release, into speech or effects (the existing default). Both streams of a transition
feed music after WP5's layer gains and cross-fade. These are three fixed stereo sums inside the existing
mix. The handle sends bounded changes through the same command queue. No new SDK setting.

Each bus has its own linear gain and optional low-pass. Scale the sum by the current gain, then advance
the gain toward its target by the [volume glide](#7-glides-ramps-and-the-clip) step for the next frame.
When filtering, update each channel's stored output toward the scaled input by `y += a * (x - y)`,
with `0 < a <= 1`. Duck the resulting music once while any admitted non-muted speech is playing. Glide its multiplier
toward the configured floor while active and back to unity afterwards, by the configured attack and release
steps per sample, stopping at the target. A second line cannot restart the envelope. Use the existing
effects volume for effects and speech, music volume for music and master, resume and clipping once on the
result. With no routing requested preserve the original arithmetic, including its order. Reset filter and
ducking history on a new output epoch. C11 still consumes interrupted one-shots.

Use two small programs in the tests before extending the interface further, one for dialogue
over a loop and one for the layered transition. Compare generated below-knee signals at each sample against
separately calculated sums, including the first silent frame after speech. With distinct changing signals
on all three buses, vary speech, effects and music in turn. Check the glide from unity to half gain,
the settled level and mute. Separately enable only that bus's low-pass at `a = 1/2`. Use a left impulse
for speech and effects and a sharp change in independently decoded music samples for music. Keep the
other two contributions in the reference, applying the speech duck to music in each case.
Split a pull across speech end and track change. Cost is constant storage
and three updates per stereo frame beyond voice work. Compare warmed pull time and heap activity on and
off with the same voices. Keep automated runs silent and listening in the existing listening room.

## Rooms, moving sources and a crowd (WP8–WP10)

### The door between two rooms (WP8)

Track 15 S2. Walk in from the rain and close the door. The sound outside loses level and treble.
Open a side door and it comes round the corner, later than it would on a clear line. This is a
two-room approximation to diffraction. A candidate is a point in an opening between the rooms.

On the game side the caller supplies the current committed room coverage and a finite list of
candidates within a configured capacity. It answers segment queries against that same revision,
as in `SIM-3D` WP3's `FixedLevel::ray` with the first hit. A miss means clear only with coverage.
AUDIO tries the direct segment first. If blocked, minimise the sum of the two leg lengths over
candidates with both legs clear. With no such opening use transmission through the closed wall.
Missing coverage, a failed query or an incomplete candidate set gives **unknown** under C11.
The handle sends the result for that emitter through the existing state queue. No scene enters the mix.

Keep mechanism 4's distance and radius. A direct path adds no loss or delay. For an open detour
delay the mono signal by the extra length divided by the configured sound speed, rounded to the
nearest mix frame and capped by the delay capacity. For transmission use the direct length.
Apply path gain and a low-pass before placement and the effects bus. For example, averaging the
current and preceding samples with weights `1-b` and `b` gives unity at DC and `1-2b` at Nyquist
for `0 <= b <= 1/2`. Increase loss and treble reduction from direct through detour to closed,
keeping the closed source audible. Unknown fades to distance-only playback with no room send.

Feed the room send into a finite sequence of diminishing, staggered reflections summed on the
same bus. Cross-fade the old and new path outputs and sends linearly over the configured ramp in mix
frames, reading the same loop history at both delays. If another change arrives during the fade,
keep the latest target for its end. Let existing reflections finish. Clear histories on epoch change.
Storage scales with active capacity times delay length, plus the shared reflection history.
Use fixed storage prepared outside the pull. Without rooms issue no queries and run no delay or
reflection work. Measure the fixture's path lengths and impulse decay first to choose and record
the delay capacity and tail span. Include distinct unsaturated detours in the comparison.

### A pass in front or behind (WP9)

Track 15 S3. Use one moving loop and one selected listener. Stereo keeps mechanism 4, which gives
the same stereo pair for matched front and rear bearings at the same lateral offset and distance.
The optional headphone path also needs a forward vector perpendicular to right. The existing
listener's right vector alone cannot tell front from back. Keep the ordinary listener call intact.

Use a short model of the head-related transfer function (HRTF) for each ear in place of stereo
pan. In the listener's frame, lateral direction delays and dulls the far ear relative to the near
one. Model the outer ear with a delayed contribution whose spectral notch changes with front versus
rear direction. For example a direct tap and a weaker copy delayed by `k` frames first cancel in
part at `48000 / (2k)` Hz. Changing the spacing changes the notch even at dead centre. Mirror the
ears for the opposite side. At coincidence use a centred response. Keep distance gain once, blend directional changes over a ramp on the
same sample history and clear it on a new epoch. The output owner declares headphone support at
setup. If unavailable, report why and use ordinary stereo. An owner can request either mode offline.

For Doppler, project source displacement minus listener displacement onto the current unit
direction from listener to source and divide by elapsed game seconds. This signed radial speed
`v` is positive going away. For positive sound speed `c` in the same units, glide the voice pitch
toward `clamp(authored_pitch * c / (c + v), 0.5, 2)`. Use the upper limit when `v <= -c`.
On first observation, coincidence, teleport of either endpoint or a change of selected listener,
use zero radial speed and start the next interval here. A second view makes no update. Compute
motion once per game update and keep the voice's phase through the pitch glide in either mode.

Measure the ear impulse responses and active filter cost before settling the model's tap span.
Keep the coefficients and history bounded per sounding voice, with work proportional to active
taps per frame and none for stereo. Both extensions use the same deterministic mix and queue rules
as WP7. Document the crossing and matched passes in the Mac listening room for the owner's click
and placement checks on actual output. Automated runs stay silent.

### A crowd (WP10)

Track 15 S4, after WP6 and WP7. In a crowded encounter, explosions and ambient loops compete for the
fixed voice pool while dialogue speaks over a long layered track arriving in blocks. Without opt-in
crowd rules or progressive tracks, existing calls keep mechanism 5's emitter pass, mechanism 6's
loudness displacement, whole-track music and the kept reference digest.

When crowded mixing is enabled in the mix's configuration, plays and emitters carry an integer
priority. Ordinary effects and emitters default to a neutral tier, and speech plays default above
that tier unless given an explicit priority. Keep the one-shot and emitter pool shares separate and
capped at their configured sizes, and apply range, epoch, validation, command-queue and per-sound
simultaneous limits before pool selection. When the one-shot share is full, find the active one-shot
with the lowest priority and, among ties, the lowest current loudness (breaking remaining victim ties
deterministically). Displace it — ramping it out and counting the displacement — only when the
incoming play has higher priority, or equal priority and strictly greater loudness; an incoming play
tied in both priority and loudness leaves the sounding voice in place and ends with `pool`. For
emitters, rank eligible emitters by priority descending, then loudness descending, then earlier start.
Free emitter slots go to the highest-ranked eligible emitters without a voice. An eligible challenger
without a voice displaces the lowest-ranked voiced holder when its priority is higher, or when its
priority is equal and its loudness exceeds the holder's times `1 + emitter_margin`. A lower-priority
challenger never displaces a higher-priority holder, and tied priorities and loudnesses never swap.

With crowded mixing enabled, a live emitter without a voice slot — whether outranked in a full
emitter share or outside its radius — stays a virtual voice and runs no per-frame work in the pull.
Its loop phase advances by elapsed pulled mix frames times its target pitch (including WP9's Doppler
target pitch when followed), wrapped to the sound's frame count. Holding an emitter freezes its
virtual phase just as holding freezes a voiced one, and stopping or suspending the output stops mix
frames so virtual phase stands still until pulling resumes. Changing volume, place or priority keeps
the accumulated phase; changing pitch advances subsequent mix frames at the new rate; ending an
emitter or removing its sound discards it. When a virtual emitter wins a voice slot, its voice starts
at that accumulated phase at zero gain and glides up; when a voiced emitter loses its slot, its
outgoing voice ramps out while its virtual phase continues from that handoff frame.

Progressive music playback uses the existing single-layer and WP5 multi-layer cooked QOA product
format, with no network service and no new content format. A caller opens a progressive track from
its validated product header (including any layer names) and a bounded block-queue capacity in
multi-layer QOA stretches of up to 5,120 frames, receiving a `MusicId` usable with `say_music` and
`say_music_layers`. Outside the pull, the handle accepts compressed chunks or blocks from a local
source, validates every layer's QOA frame header and tail padding for each stretch before admission,
and enqueues complete multi-layer stretches into fixed preallocated block storage of that capacity,
so retained storage depends on the queue bound rather than total track duration. A corrupt incoming
block is refused with a typed error outside the pull and leaves queued blocks intact. When the block
queue is full, offering further data reports backpressure immediately without waiting, blocking a
frame or growing storage; the handle reports queued blocks, the block-queue high-water mark, and the
next byte range of the product to supply (wrapping after the final stretch to the `loop_point`
stretch for a looping track, or reporting completion when non-looping). Playback begins once the
track is said and the first block is queued, before later blocks arrive. Inside the pull, the stream
decodes all WP5 layers together in step from the front block with zero allocations, frees, locks or
I/O, freeing the slot as it crosses into the next stretch. If the needed stretch (including after a
loop wrap) is not queued yet, all layers stop at that exact track frame together, contribute silence,
increment `music_underrun_frames`, and resume together in step from that frame when the block arrives.

During a simultaneous voice burst and local chunk burst above capacity, calls on the handle return
without waiting on a pull. Across an output interruption — including Mac device loss and automatic
`service` recovery on WP6's narrowed Core Audio stand-in — the output epoch advances once, sounding
speech and effects are cut, pending old-epoch plays expire once as `interrupted` without replaying,
WP7 ducking and filter histories clear, and voiced or virtual emitters and progressive layered music
resume from their stopped positions over one ramp when `service` reopens the replacement device.
Extend Chrome's handle, wire encoding and bounded port so priority, virtual-voice phase handoff and
progressive blocks reach the worklet's shared mix under bounded port credit without full-track upfront
allocation on either WebAssembly instance. Add a crowded-encounter sequence to the Mac listening room
and document it in `docs/SOUND.md` so the owner can compare speech clarity over a crowd, a returning
distant loop and progressive layered music on actual output under the `GAME-SDK` WP19 listening
policy. Automated runs stay silent.

### Far sounds outdoors (WP11, a heading)

Added 23 December 2026 for [River Gun](../ARCHITECTURE.md#the-fourth-batch-from-river-gun), and later than the first release. A shot across a river
should lose its crack before its boom, and come back off the far bank. River Gun baked both into 130 sound files, so a duck that flies
off never dulls. Godot dulls a placed sound [with distance](https://docs.godotengine.org/ko/4.x/classes/class_audiostreamplayer3d.html) by default,
and Unreal's [attenuation settings](https://dev.epicgames.com/documentation/unreal-engine/sound-attenuation-in-unreal-engine) hold both an air
absorption curve and a reverb send. Unity has a filter curve by distance and reverb zones. One package builds both, because each is a value
per voice on the way to the same mix. These choices hold:

- **Dulling follows distance, for every placed voice.** That includes a one-shot, which WP8's paths leave out. It is one low-pass per
  voice whose strength follows the voice's own distance and glides as its gain does. The game sets one curve for the mix, and a sound may opt out. A wall's
  muffling from WP8 is a second, separate loss.
- **The place has one echo, shared by the mix.** A game describes it as a few early returns, each with a delay, a gain, a side and a
  treble loss, and a tail with a length. It extends WP8's shared reflections, and its storage is fixed at setup.
- **The send is its own number,** and falls with distance more slowly than the direct sound. That is why a far shot is mostly echo.
  Speech and music send nothing unless asked.
- **The engine traces nothing.** The game knows where its banks and hills are, and glides from one place's echo to another's.
  Traced or recorded room responses are not planned.
- **Off costs nothing.** With neither set, the mix keeps its arithmetic and the reference script its digest.

What the SDK calls these is settled with `GAME-SDK-3D` WP9, the outdoor starter, their first user there.
