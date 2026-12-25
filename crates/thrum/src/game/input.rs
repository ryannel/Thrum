use crate::{
    Action, Actions, Aim, Angle, Axis, Button, Camera3d, Heading, Num, Player, Players, Pull,
    Stick, TestGame, Vec2,
    frame::aim::LiveLook,
    input::frame::{Maps, OfferedFrame},
    player::{Roster, SEAT_COUNT},
    vec2,
};

pub(super) struct Sampler {
    maps: Maps,
    /// The test's own controls (`hold`, `press`, `steer`), kept apart so a screen's devices add to
    /// them each tick rather than replace them.
    controls: Maps,
    losses: [Loss; SEAT_COUNT],
}

#[derive(Clone, Copy, Default)]
struct Loss {
    player: Option<Player>,
    remaining: u64,
    repeated: bool,
}

impl Sampler {
    pub(super) fn new(maps: Maps) -> Self {
        Self {
            controls: maps.clone(),
            maps,
            losses: [Loss {
                player: None,
                remaining: 0,
                repeated: false,
            }; SEAT_COUNT],
        }
    }

    pub(super) fn frames(&self, roster: &Roster) -> [OfferedFrame; SEAT_COUNT] {
        let mut frames = [OfferedFrame::Neutral; SEAT_COUNT];
        for player in Players(roster).iter() {
            let seat = player.seat();
            let loss = self.losses[seat];
            frames[seat] = if loss.player != Some(player) || loss.remaining == 0 {
                OfferedFrame::Sample(self.maps.capture(player))
            } else if loss.repeated {
                OfferedFrame::Neutral
            } else {
                OfferedFrame::Repeat
            };
        }
        frames
    }

    /// Sample one player's devices.
    pub(super) fn poll_devices(
        &mut self,
        player: Player,
        input: &crate::frame::input::ScreenInput,
    ) {
        self.maps.poll_devices(player, input, &self.controls);
    }

    /// Put a recorded frame in the place of one player's devices.
    #[cfg(feature = "dev")]
    pub(super) fn stand_in(
        &mut self,
        player: Player,
        frame: &crate::input::frame::RecordedFrame,
    ) -> crate::Result {
        self.maps.stand_in(player, frame)
    }

    #[cfg(feature = "dev")]
    pub(super) fn dev_control(
        &mut self,
        player: Player,
        action: &crate::dev::SeatAction,
        sampled: Option<&crate::frame::input::ScreenInput>,
    ) -> crate::Result {
        self.maps
            .dev_control(player, action, &action.edit, sampled)
            .map(drop)
    }

    /// Work a control as [`TestPlayer`] does, by its name: beside the screen's devices, which add
    /// to it when they are sampled.
    #[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
    pub(super) fn work_control(
        &mut self,
        player: Player,
        action: &crate::dev::SeatAction,
    ) -> crate::Result {
        for maps in [&mut self.maps, &mut self.controls] {
            maps.dev_control(player, action, &action.edit, None)?;
        }
        Ok(())
    }

    #[cfg(feature = "dev")]
    pub(super) fn neutralize_dev_control(
        &mut self,
        hold: &crate::dev::LinkedAction,
        sampled: Option<&crate::frame::input::ScreenInput>,
    ) -> crate::Result {
        self.maps
            .dev_control(
                hold.player,
                &hold.action,
                &crate::dev::ActionEdit::Release,
                sampled,
            )
            .map(drop)
    }

    #[cfg(feature = "dev")]
    pub(super) fn validate_dev_control(
        &self,
        player: Player,
        action: &crate::dev::SeatAction,
    ) -> crate::Result<(
        &'static str,
        Option<crate::InputContext>,
        crate::dev::ActionEdit,
    )> {
        self.maps
            .clone()
            .dev_control(player, action, &action.edit, None)
    }

    /// Where the test's own controls steered a player's look, if they did.
    fn steered(&self, player: Player, look: &LiveLook) -> Option<Aim> {
        self.controls
            .look(player, look.map, look.field)
            .filter(|aim| *aim != Aim::default())
    }

    pub(super) fn finish(&mut self) {
        for loss in &mut self.losses {
            if loss.remaining > 0 {
                loss.remaining -= 1;
                loss.repeated = true;
            }
        }
        self.maps.finish_sample();
        self.controls.finish_sample();
    }

    pub(super) fn resume(&mut self, input: &Maps) {
        self.losses.fill(Loss::default());
        self.maps.resume_samples(input);
        self.controls.resume_samples(input);
    }
}

impl TestGame {
    /// Sample the devices of everybody who plays at this machine, which is in no match.
    pub(super) fn poll_devices(&mut self) {
        let first = self.first_here();
        let input = &self.screen.input;
        if input.speaks() {
            self.sampler.poll_devices(first, input);
        }
        for friend in &input.friends {
            if friend.input.speaks() {
                self.sampler.poll_devices(friend.player, &friend.input);
            }
        }
    }

    #[cfg_attr(
        not(feature = "multiplayer"),
        expect(
            clippy::unused_self,
            reason = "only a match must refuse locally authored paused gameplay input"
        )
    )]
    fn accepts_match_action(&self) -> bool {
        #[cfg(feature = "multiplayer")]
        if self.match_screen.is_some() {
            return !self.authority.state.paused();
        }
        true
    }

    fn local_controls(&mut self) -> TestPlayer<'_> {
        #[cfg(feature = "multiplayer")]
        if self.match_screen.is_some() {
            return match self.my_player() {
                Ok(player) => self.player(player),
                Err(_) => TestPlayer {
                    sampler: None,
                    player: Player::FIRST,
                },
            };
        }
        self.player(self.first_here())
    }

    /// Whether recorded hands move this game's players, whatever this machine's devices do.
    pub(crate) fn is_playing_back(&self) -> bool {
        #[cfg(feature = "dev")]
        if self.is_carrying() {
            return true;
        }
        self.playback.is_some()
    }

    /// Where this screen's player looks now, ahead of the tick that will admit it. A camera reads
    /// it to turn in the picture the hand moves in.
    ///
    /// The mouse, stick or finger turns it, unless a test or a linked tool steers the action. A
    /// replay, whose screen has no device, shows the look its last tick admitted.
    pub(crate) fn live_look(&self, look: &LiveLook) -> Aim {
        #[cfg(feature = "multiplayer")]
        let player = self.my_player().ok();
        #[cfg(not(feature = "multiplayer"))]
        let player = Some(self.screen.player.unwrap_or(Player::FIRST));
        let on_device = || look.on_device(&self.screen.input);
        let Some(player) = player else {
            return on_device();
        };
        #[cfg(feature = "dev")]
        let linked = self.linked_look(player, look);
        #[cfg(not(feature = "dev"))]
        let linked: Option<Aim> = None;
        linked
            .or_else(|| self.sampler.steered(player, look))
            .or_else(|| {
                (!self.screen.input.speaks() || self.is_playing_back())
                    .then(|| {
                        self.authority
                            .state
                            .input
                            .look(player, look.map, look.field)
                    })
                    .flatten()
            })
            .unwrap_or_else(on_device)
            .within(look.limits)
    }

    /// How far a camera's look turns it now, in radians to the left and up, or `None` for a camera
    /// with no look and while a menu has the player's input.
    pub(super) fn camera_turn(&self, camera: Option<&Camera3d>) -> Option<[f32; 2]> {
        let look = camera?.look?;
        look.is_read(&self.screen.input).then(|| {
            let Aim { yaw, pitch } = self.live_look(&look);
            [yaw.turns_f32(), pitch.signed_turns().float()]
                .map(|turns| turns * std::f32::consts::TAU)
        })
    }

    /// Supply input for one current or joining player. Input for a departed player is ignored.
    ///
    /// ```
    /// # use thrum::prelude::*;
    /// # #[derive(Actions)] struct Controls {
    /// #     #[bind(Key::Space)] jump: Button,
    /// #     #[bind(Keys::A_D)] move_x: Axis,
    /// # }
    /// # fn read(_: Inputs<'_, Controls>) {}
    /// # let mut game = Game::new("Arena").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
    /// let mut peer = game.player(Player::FIRST);
    /// peer.press(Controls::JUMP);
    /// ```
    pub fn player(&mut self, player: Player) -> TestPlayer<'_> {
        let current = if self.inputs.roster.is_empty() {
            self.authority.state.roster.get(player).is_some()
        } else {
            self.input_roster().get(player).is_some()
        };
        TestPlayer {
            sampler: current.then_some(&mut self.sampler),
            player,
        }
    }

    /// Hold the first player's button until released.
    ///
    /// ```
    /// # use thrum::prelude::*;
    /// # #[derive(Actions)] struct Controls {
    /// #     #[bind(Key::Space)] jump: Button,
    /// #     #[bind(Keys::A_D)] move_x: Axis,
    /// # }
    /// # fn read(_: Inputs<'_, Controls>) {}
    /// # let mut game = Game::new("Arena").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
    /// game.hold(Controls::JUMP);
    /// ```
    pub fn hold<A: Actions>(&mut self, action: Action<A, Button>) {
        if self.accepts_match_action() {
            self.local_controls().hold(action);
        }
    }

    /// Release the first player's button.
    ///
    /// ```
    /// # use thrum::prelude::*;
    /// # #[derive(Actions)] struct Controls {
    /// #     #[bind(Key::Space)] jump: Button,
    /// #     #[bind(Keys::A_D)] move_x: Axis,
    /// # }
    /// # fn read(_: Inputs<'_, Controls>) {}
    /// # let mut game = Game::new("Arena").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
    /// game.release(Controls::JUMP);
    /// ```
    pub fn release<A: Actions>(&mut self, action: Action<A, Button>) {
        self.local_controls().release(action);
    }

    /// Press the first player's button for the next tick.
    ///
    /// ```
    /// # use thrum::prelude::*;
    /// # #[derive(Actions)] struct Controls {
    /// #     #[bind(Key::Space)] jump: Button,
    /// #     #[bind(Keys::A_D)] move_x: Axis,
    /// # }
    /// # fn read(_: Inputs<'_, Controls>) {}
    /// # let mut game = Game::new("Arena").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
    /// game.press(Controls::JUMP);
    /// ```
    pub fn press<A: Actions>(&mut self, action: Action<A, Button>) {
        if self.accepts_match_action() {
            self.local_controls().press(action);
        }
    }

    /// Supply the first player's direction, axis, heading or aim.
    ///
    /// An axis takes a number. A stick takes a `Stick` such as `Stick::RIGHT`, a `Vec2` or an
    /// `(x, y)` pair. A heading takes a `Heading` or an `Angle`. An aim takes an `Aim` or a
    /// `(yaw, pitch)` pair of angles, and stops at its pitch limits.
    ///
    /// ```
    /// # use thrum::prelude::*;
    /// # #[derive(Actions)] struct Controls {
    /// #     #[bind(Key::Space)] jump: Button,
    /// #     #[bind(Keys::A_D)] move_x: Axis,
    /// # }
    /// # fn read(_: Inputs<'_, Controls>) {}
    /// # let mut game = Game::new("Arena").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
    /// game.steer(Controls::MOVE_X, 1);
    /// ```
    ///
    /// ```
    /// # use thrum::prelude::*;
    /// # #[derive(Actions)] struct Pilot {
    /// #     #[bind(Keys::WASD)] walk: Stick,
    /// # }
    /// # fn read(_: Inputs<'_, Pilot>) {}
    /// # let mut game = Game::new("Arena").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
    /// game.steer(Pilot::WALK, Stick::RIGHT);
    /// game.steer(Pilot::WALK, vec2(0, 1));
    /// ```
    ///
    /// ```
    /// # use thrum::prelude::*;
    /// # #[derive(Actions)] struct Walk {
    /// #     #[bind(Mouse::look())] look: Aim,
    /// # }
    /// # fn read(_: Inputs<'_, Walk>) {}
    /// # let mut game = Game::new("Arena").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
    /// game.steer(Walk::LOOK, (Angle::degrees(90), Angle::degrees(-20)));
    /// ```
    pub fn steer<A: Actions, T: Steering<V>, V>(&mut self, action: Action<A, T>, value: V) {
        if self.accepts_match_action() {
            self.local_controls().steer(action, value);
        }
    }

    /// Lose a number of consecutive frames from the first player.
    ///
    /// ```
    /// # use thrum::prelude::*;
    /// # #[derive(Actions)] struct Controls {
    /// #     #[bind(Key::Space)] jump: Button,
    /// #     #[bind(Keys::A_D)] move_x: Axis,
    /// # }
    /// # fn read(_: Inputs<'_, Controls>) {}
    /// # let mut game = Game::new("Arena").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
    /// game.stall_input(2);
    /// ```
    pub fn stall_input(&mut self, ticks: u64) {
        self.local_controls().stall_input(ticks);
    }
}

/// Input controls for one player in the headless harness.
///
/// ```
/// # use thrum::prelude::*;
/// # #[derive(Actions)] struct Controls {
/// #     #[bind(Key::Space)] jump: Button,
/// #     #[bind(Keys::A_D)] move_x: Axis,
/// # }
/// # fn read(_: Inputs<'_, Controls>) {}
/// # let mut game = Game::new("Arena").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
/// let mut peer = game.player(Player::FIRST);
/// peer.hold(Controls::JUMP);
/// ```
pub struct TestPlayer<'a> {
    sampler: Option<&'a mut Sampler>,
    player: Player,
}

impl TestPlayer<'_> {
    /// Edit one field of this player's sample, and the same field of the test's own controls,
    /// which a screen's devices are added to when the screen is sampled.
    fn edit<A: Actions, T>(&mut self, action: Action<A, T>, edit: impl Fn(&mut T)) {
        if let Some(sampler) = self.sampler.as_mut() {
            let Sampler { maps, controls, .. } = &mut **sampler;
            for maps in [maps, controls] {
                if let Some(field) = maps.sample::<A>(self.player).map(action.get_mut) {
                    edit(field);
                }
            }
        }
    }

    /// Hold this button until released.
    ///
    /// ```
    /// # use thrum::prelude::*;
    /// # #[derive(Actions)] struct Controls {
    /// #     #[bind(Key::Space)] jump: Button,
    /// #     #[bind(Keys::A_D)] move_x: Axis,
    /// # }
    /// # fn read(_: Inputs<'_, Controls>) {}
    /// # let mut game = Game::new("Arena").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
    /// let mut peer = game.player(Player::FIRST);
    /// peer.hold(Controls::JUMP);
    /// ```
    pub fn hold<A: Actions>(&mut self, action: Action<A, Button>) {
        self.edit(action, |button| {
            if !button.held {
                button.presses = button.presses.wrapping_add(1) & 3;
            }
            button.held = true;
            button.released = false;
        });
    }

    /// Release this button.
    ///
    /// ```
    /// # use thrum::prelude::*;
    /// # #[derive(Actions)] struct Controls {
    /// #     #[bind(Key::Space)] jump: Button,
    /// #     #[bind(Keys::A_D)] move_x: Axis,
    /// # }
    /// # fn read(_: Inputs<'_, Controls>) {}
    /// # let mut game = Game::new("Arena").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
    /// let mut peer = game.player(Player::FIRST);
    /// peer.release(Controls::JUMP);
    /// ```
    pub fn release<A: Actions>(&mut self, action: Action<A, Button>) {
        self.edit(action, |button| {
            button.held = false;
            button.released = false;
        });
    }

    /// Press this button until the next sample, retaining the edge through lost frames.
    ///
    /// ```
    /// # use thrum::prelude::*;
    /// # #[derive(Actions)] struct Controls {
    /// #     #[bind(Key::Space)] jump: Button,
    /// #     #[bind(Keys::A_D)] move_x: Axis,
    /// # }
    /// # fn read(_: Inputs<'_, Controls>) {}
    /// # let mut game = Game::new("Arena").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
    /// let mut peer = game.player(Player::FIRST);
    /// peer.press(Controls::JUMP);
    /// ```
    pub fn press<A: Actions>(&mut self, action: Action<A, Button>) {
        self.edit(action, |button| {
            button.presses = button.presses.wrapping_add(1) & 3;
            button.held = true;
            button.released = true;
        });
    }

    /// Supply a direction, axis, heading or aim.
    ///
    /// ```
    /// # use thrum::prelude::*;
    /// # #[derive(Actions)] struct Controls {
    /// #     #[bind(Key::Space)] jump: Button,
    /// #     #[bind(Keys::A_D)] move_x: Axis,
    /// # }
    /// # fn read(_: Inputs<'_, Controls>) {}
    /// # let mut game = Game::new("Arena").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
    /// let mut peer = game.player(Player::FIRST);
    /// peer.steer(Controls::MOVE_X, 1);
    /// ```
    pub fn steer<A: Actions, T: Steering<V>, V>(&mut self, action: Action<A, T>, value: V) {
        let value = T::steering(value);
        self.edit(action, |field| *field = value);
    }

    /// Lose consecutive frames. The first repeats and later missing frames go idle.
    ///
    /// ```
    /// # use thrum::prelude::*;
    /// # #[derive(Actions)] struct Controls {
    /// #     #[bind(Key::Space)] jump: Button,
    /// #     #[bind(Keys::A_D)] move_x: Axis,
    /// # }
    /// # fn read(_: Inputs<'_, Controls>) {}
    /// # let mut game = Game::new("Arena").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
    /// let mut peer = game.player(Player::FIRST);
    /// peer.stall_input(2);
    /// ```
    pub fn stall_input(&mut self, ticks: u64) {
        if let Some(sampler) = &mut self.sampler {
            sampler.losses[self.player.seat()] = Loss {
                player: Some(self.player),
                remaining: ticks,
                repeated: false,
            };
        }
    }
}

/// Converts a plain harness value to a steerable action.
#[doc(hidden)]
///
/// ```
/// use thrum::{Axis, Num, __derive::Steering};
/// assert_eq!(Axis::steering(-2), -Num::ONE);
/// ```
pub trait Steering<V>: Copy {
    /// Interpret a fixture value in the action's range.
    ///
    /// ```
    /// use thrum::{Axis, Num, __derive::Steering};
    /// assert_eq!(Axis::steering(2), Num::ONE);
    /// ```
    fn steering(value: V) -> Self;
}

impl<V: Into<Num>> Steering<V> for Axis {
    fn steering(value: V) -> Self {
        Self::of(value)
    }
}

impl<V: Into<Num>> Steering<V> for Pull {
    fn steering(value: V) -> Self {
        Self::of(value)
    }
}

impl Steering<Vec2> for Stick {
    fn steering(value: Vec2) -> Self {
        Self::toward(value)
    }
}

impl Steering<Self> for Stick {
    fn steering(value: Self) -> Self {
        value
    }
}

impl<X: Into<Num>, Y: Into<Num>> Steering<(X, Y)> for Stick {
    fn steering((x, y): (X, Y)) -> Self {
        Self::toward(vec2(x, y))
    }
}

impl Steering<Angle> for Heading {
    fn steering(value: Angle) -> Self {
        Self::of(value)
    }
}

impl Steering<Self> for Heading {
    fn steering(value: Self) -> Self {
        value
    }
}

impl Steering<(Angle, Angle)> for Aim {
    fn steering((yaw, pitch): (Angle, Angle)) -> Self {
        Self::of(yaw, pitch)
    }
}

impl<V: Into<Num>> Steering<V> for crate::Zoom {
    fn steering(value: V) -> Self {
        Self::of(value)
    }
}

impl Steering<Self> for Aim {
    fn steering(value: Self) -> Self {
        value
    }
}
