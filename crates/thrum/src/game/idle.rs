//! What the running world holds or a screen does that nothing shows and nothing reads.
//!
//! An entity is spawned while the game runs, so no check before it can see one that nothing draws.
//! Its maker is told once, in the log of the game they are making; a shipped game looks for none.

use thrum_core::{
    Handle,
    sim::{ComponentKey, GameRuntime, SnapshotId, WorldRead},
};

use super::TestGame;
use crate::{
    Body2d, Body3d, Collider2d, Collider3d, Component, Entity, Ground, Light2d, Light3d, Model,
    ModelClip, Num, Shape2d, Sound, Sprite, Transform2d, Transform3d,
    data::Stored,
    frame::model::Solid,
    rule::access::{Bindings, Column},
    runtime::Authority,
    scene::{
        Program,
        check::{named, short},
    },
};

/// The line that shows a 3D world.
const CAMERA: &str = "Say scene.camera(Camera3d::looking_at([0.0, 8.0, 12.0], [0.0, 0.0, 0.0])) in the scene, in place of any Camera2d.";

/// How many metres under a ground that is only drawn a solid thing is when it fell through it.
const FALLEN: i32 = 3;

/// A solid thing that was on a ground that is only drawn, or over it.
#[derive(Clone, Copy)]
struct Above {
    who: Handle,
    /// The last tick it was seen there.
    tick: u64,
    /// Whether it was seen just under the ground since. What a rule puts far below at once is not.
    sinking: bool,
}

/// What the maker was told, and the page the world was last looked at.
#[derive(Default)]
pub(super) struct Idle {
    told: std::collections::BTreeSet<(&'static str, usize)>,
    seen: Option<(SnapshotId, u64)>,
    /// What was above the ground, by its slot in the world.
    above: std::collections::BTreeMap<u32, Above>,
    /// The input context the screen was last looked at in.
    context: Option<crate::InputContext>,
}

impl Idle {
    /// The line, if this is the first time the scene gives a reason for it.
    fn once(
        &mut self,
        what: &'static str,
        scene: usize,
        line: impl FnOnce() -> String,
    ) -> Option<String> {
        self.told.insert((what, scene)).then(line)
    }
}

/// The world as it is held against the scene that runs.
struct Watch<'a> {
    world: WorldRead<'a>,
    bindings: &'a Bindings,
    columns: &'a [Column],
    scene: usize,
    label: &'static str,
    /// Whether the game's scenes are 3D.
    deep: bool,
    /// Whether something points this scene's pictures at its world.
    aimed: bool,
    /// Whether the scene names the 2D step and the 3D one.
    steps: [bool; 2],
    /// Whether pictures of the world are drawn from the game's cooked models.
    pictured: bool,
}

impl<'a> Watch<'a> {
    fn of(
        program: &'a Program,
        runtime: &'a GameRuntime<Authority>,
        scene: usize,
        views: &[super::screen::SceneView],
        pictured: bool,
    ) -> Self {
        Self {
            world: runtime.read(),
            bindings: program.bindings(),
            columns: &program.columns,
            scene,
            label: program.scene_label(scene),
            deep: views.iter().any(|view| view.camera3d.is_some()),
            aimed: views.get(scene).is_none_or(|view| view.aimed),
            steps: program.steps(scene),
            pictured,
        }
    }

    fn has<T: Component>(&self, handle: Handle) -> bool {
        self.world
            .has_component(handle, ComponentKey::of::<Stored<T>>())
    }

    /// An entity as its maker knows it: by the components of their own that it has.
    fn who(&self, handle: Handle) -> String {
        let own: Vec<_> = self
            .columns
            .iter()
            .filter(|column| {
                !column.name.starts_with("thrum::") && self.world.has_component(handle, column.key)
            })
            .map(|column| short(column.name))
            .take(3)
            .collect();
        if own.is_empty() {
            "an entity".to_owned()
        } else {
            format!("an entity with {}", own.join(", "))
        }
    }

    /// Say what one entity has that this scene never uses.
    fn entity(&self, handle: Handle, idle: &mut Idle, lines: &mut Vec<String>) {
        let shown = [
            (self.has::<Sprite>(handle), "Sprite"),
            (self.has::<Shape2d>(handle), "Shape2d"),
            (self.has::<Light2d>(handle), "Light2d"),
        ];
        for (_, what) in shown.into_iter().filter(|(has, _)| *has) {
            if self.deep {
                let instead = if what == "Light2d" {
                    "Light3d"
                } else {
                    "Model"
                };
                lines.extend(idle.once(what, self.scene, || {
                    format!(
                        "{what}: {} has one, and a 3D scene shows none. Give it a {instead}.",
                        self.who(handle)
                    )
                }));
            } else if !self.has::<Transform2d>(handle) {
                self.placeless(what, "Transform2d::at(x, y)", handle, idle, lines);
            }
        }
        for (has, what, instead) in [
            (self.has::<Model>(handle), "Model", "a Sprite or a Shape2d"),
            (self.has::<Light3d>(handle), "Light3d", "a Light2d"),
        ] {
            if !has {
                continue;
            }
            if !self.deep {
                lines.extend(idle.once(what, self.scene, || {
                    format!(
                        "{what}: {} has one, and a 2D scene shows none. Give it {instead}, or make the scene 3D: {CAMERA}",
                        self.who(handle)
                    )
                }));
            } else if !self.has::<Transform3d>(handle) {
                self.placeless(what, "Transform3d::at(x, y, z)", handle, idle, lines);
            } else if !self.aimed {
                self.unaimed("a model or a lamp", idle, lines);
            }
        }
        self.clip(handle, idle, lines);
        if self.has::<Collider3d>(handle) && !self.has::<Transform3d>(handle) {
            self.placeless(
                "Collider3d",
                "Transform3d::at(x, y, z)",
                handle,
                idle,
                lines,
            );
        }
        if self.has::<Collider2d>(handle)
            && !self.has::<Transform2d>(handle)
            && !self.has::<Transform3d>(handle)
        {
            self.placeless("Collider2d", "Transform2d::at(x, y)", handle, idle, lines);
        }
    }

    /// Say that a model plays a clip it does not have. A picture says it of an asset, whose
    /// catalog it holds; a game with no pictures, and a plain shape, are told here.
    fn clip(&self, handle: Handle, idle: &mut Idle, lines: &mut Vec<String>) {
        let clip = self.bindings.try_read::<Model>().and_then(|read| {
            let look = |stored: &Stored<Model>| {
                let model = &stored.0;
                Some((model.solid, model.played.as_ref()?.clip()))
            };
            self.world.with(read, handle, look).ok()?
        });
        let Some((solid, clip)) = clip else {
            return;
        };
        match solid {
            Solid::Asset(asset) => {
                let own = clip
                    .clip
                    .label
                    .is_none_or(|label| ModelClip::id(asset.name.id, label) == clip.clip.id);
                if !own && !self.pictured {
                    let who = self.who(handle);
                    lines.extend(idle.once("ModelClip", self.scene, || {
                        super::assets::missing_model_clip(&who, asset, clip).to_string()
                    }));
                }
            }
            _ => lines.extend(idle.once("Model::play", self.scene, || {
                format!(
                    "Model: {} plays the clip {:?} on a plain shape, which has none. Give it a model that has the clip, with Model::new(..).",
                    self.who(handle),
                    clip.clip
                )
            })),
        }
    }

    /// Say that a 3D scene has something to show and no camera pointed at it.
    fn unaimed(&self, what: &str, idle: &mut Idle, lines: &mut Vec<String>) {
        lines.extend(idle.once("Camera3d", self.scene, || {
            format!(
                "Camera3d: {} has {what} to show and no camera, so its pictures look up at the sky. {CAMERA}",
                named(self.label)
            )
        }));
    }

    /// Say that a level is built for pictures that cannot show it.
    fn level(&self, shown: bool, ground: bool, idle: &mut Idle, lines: &mut Vec<String>) {
        if !self.deep && shown {
            lines.extend(idle.once("LevelMut3d", self.scene, || {
                format!(
                    "LevelMut3d: {} builds a 3D level, and no scene of the game is 3D, so none of it is drawn. {CAMERA}",
                    named(self.label)
                )
            }));
        } else if self.deep && !self.aimed && (shown || ground) {
            let what = if shown { "a 3D level" } else { "a ground" };
            self.unaimed(what, idle, lines);
        }
    }

    fn placeless(
        &self,
        what: &'static str,
        place: &str,
        handle: Handle,
        idle: &mut Idle,
        lines: &mut Vec<String>,
    ) {
        let kind = place.split("::").next().unwrap_or(place);
        lines.extend(idle.once(what, self.scene, || {
            format!(
                "{what}: {} has one and no {kind}, so it is nowhere. Spawn it with {place} too.",
                self.who(handle)
            )
        }));
    }

    /// Say that something solid fell through a ground that is only drawn: it was above, and within a
    /// second it is well below. What lives below, dives, or is put there was meant to be there.
    fn fallen(
        &self,
        handle: Handle,
        ground: &Ground,
        [tick, second]: [u64; 2],
        idle: &mut Idle,
        lines: &mut Vec<String>,
    ) -> bool {
        let place = self.bindings.try_read::<Transform3d>().and_then(|read| {
            self.world
                .with(read, handle, |stored: &Stored<Transform3d>| {
                    stored.0.position
                })
                .ok()
        });
        let Some(height) = place.and_then(|at| Some(at.y - ground.height_at(at)?)) else {
            return false;
        };
        if !self.has::<Collider3d>(handle) {
            return false;
        }
        // A thing that stands on the ground by its feet is a little under it as soon as it falls.
        if height >= -Num::ratio(1, 4) {
            let above = Above {
                who: handle,
                tick,
                sinking: false,
            };
            idle.above.insert(handle.slot, above);
            return false;
        }
        let above = idle.above.get_mut(&handle.slot);
        let Some(above) = above.filter(|above| above.who == handle) else {
            return false;
        };
        if height >= Num::from(-FALLEN) {
            above.sinking = true;
            return false;
        }
        let soon = tick
            .checked_sub(above.tick)
            .is_some_and(|ticks| ticks <= second);
        if !(above.sinking && soon) {
            return false;
        }
        lines.extend(idle.once("Ground", self.scene, || {
            format!(
                "Ground: {} fell through the ground of {}, which is only drawn. Make it solid with .on(layer): scene.ground(Ground::flat().on(GROUND)).",
                self.who(handle),
                named(self.label)
            )
        }));
        true
    }

    /// Whether an entity has a body that a step would move.
    fn moves<T: Component>(&self, handle: Handle, moves: impl Fn(&T) -> bool) -> bool {
        self.has::<T>(handle)
            && self.bindings.try_read::<T>().is_some_and(|read| {
                self.world
                    .with(read, handle, |stored| moves(&stored.0))
                    .unwrap_or(false)
            })
    }

    /// Say that a body stands still because the scene never steps it.
    fn body(&self, handle: Handle, idle: &mut Idle, lines: &mut Vec<String>) {
        let [flat, deep] = self.steps;
        for (still, what, module) in [
            (
                !flat
                    && self.moves(handle, |body: &Body2d| {
                        body.is_dynamic() || body.is_kinematic()
                    }),
                "Body2d",
                "physics",
            ),
            (
                !deep
                    && self.moves(handle, |body: &Body3d| {
                        body.is_dynamic() || body.is_kinematic()
                    }),
                "Body3d",
                "physics3d",
            ),
        ] {
            if still {
                lines.extend(idle.once(what, self.scene, || {
                    format!(
                        "{what}: {} has one, and {} never moves bodies. Add {module}::step to scene.rules(..), after the rules that push.",
                        self.who(handle),
                        named(self.label)
                    )
                }));
            }
        }
    }
}

impl TestGame {
    /// Look at what was born since the last look, and say what nothing shows or moves.
    pub(super) fn idle_entities(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        let Some(page) = self.runtime.latest() else {
            return lines;
        };
        let endpoint = (page.id(), page.timeline());
        let seen = self.idle.seen;
        if seen == Some(endpoint) {
            return lines;
        }
        let scene = self.authority.state.scene;
        let watch = Watch::of(
            &self.authority.program,
            &self.runtime,
            scene,
            &self.views,
            self.hosted,
        );
        let idle = &mut self.idle;
        // A program built without `play`, such as a match's own host, has no picture to miss.
        if cfg!(feature = "play") && !(watch.deep && watch.aimed) {
            let level = &self.authority.state.level3d;
            let ground = self
                .views
                .get(scene)
                .is_some_and(|view| view.ground.is_some());
            let drawn = level.drawn().next().is_some() || level.woods().next().is_some();
            watch.level(drawn, ground, idle, &mut lines);
        }
        let mut look = |handle| {
            watch.entity(handle, idle, &mut lines);
            watch.body(handle, idle, &mut lines);
        };
        // A page says which entities came since the page before it.
        if seen.is_some() && page.source_endpoint() == seen {
            for &slot in page.dirty().structural() {
                if let Some(handle) = page.handle(slot) {
                    look(handle);
                }
            }
        } else {
            page.visit(|handle, _| look(handle));
        }
        // A ground without a layer is only drawn, and what moves may fall through it.
        let drawn = self.views.get(scene).and_then(|view| view.ground.as_ref());
        if let Some(ground) = drawn.filter(|ground| ground.layer.is_none())
            && !idle.told.contains(&("Ground", scene))
        {
            let moved = page.dirty().component::<Stored<Transform3d>>();
            let now = [
                self.runtime.tick(),
                u64::from(self.authority.program.rate()),
            ];
            let _told = moved
                .iter()
                .filter_map(|&slot| page.handle(slot))
                .any(|handle| watch.fallen(handle, ground, now, idle, &mut lines));
        }
        self.idle.seen = Some(endpoint);
        lines
    }

    /// Tell the maker once what this picture dressed, sent or holds that comes to nothing.
    pub(super) fn tell_idle(&mut self) {
        // A player's copy of the game has no maker to tell.
        if self.hosted && !cfg!(feature = "dev") {
            return;
        }
        let mut lines = self.idle_entities();
        lines.extend(self.idle_dressings());
        lines.extend(self.idle_commands());
        lines.extend(self.idle_controls());
        for line in lines {
            if self.hosted {
                crate::notice::say(&line);
            }
            self.screen.diagnostics.push(line);
        }
    }

    /// Say what a frame function dresses that shows nothing to dress.
    fn idle_dressings(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        let state = &self.authority.state;
        let program = &self.authority.program;
        let watch = Watch::of(
            program,
            &self.runtime,
            state.scene,
            &self.views,
            self.hosted,
        );
        let world = self.runtime.read();
        let looks = self.screen.looks.borrow();
        let speaker = self.screen.speaker.borrow();
        let idle = &mut self.idle;
        let mut tell = |what: &'static str,
                        kind: &str,
                        entity: Entity,
                        serves: &dyn Fn(Handle) -> bool| {
            if let Some(handle) = world.handle(entity.stable())
                && !serves(handle)
            {
                lines.extend(idle.once(what, state.scene, || {
                    format!(
                        "{what}: {} has no {kind}, so dressing it shows nothing. Give it a {kind}, or dress the entity that has one.",
                        watch.who(handle)
                    )
                }));
            }
        };
        // What an entity carries is shown where its dressing puts it, and so are a lamp and a sound.
        let carries =
            |handle, entity| !state.tree.children(entity).is_empty() || watch.has::<Sound>(handle);
        for (entity, dressing) in looks.dressing.iter() {
            tell("Shown<Sprite>", "Sprite", entity, &|handle| {
                watch.has::<Sprite>(handle)
                    || dressing.carries()
                        && (carries(handle, entity) || watch.has::<Light2d>(handle))
            });
        }
        for (entity, dressing) in looks.models.iter() {
            tell("Shown<Model>", "Model", entity, &|handle| {
                watch.has::<Model>(handle)
                    || (dressing.moves() || dressing.hides())
                        && (carries(handle, entity) || watch.has::<Light3d>(handle))
            });
        }
        for entity in looks.lights.dressed() {
            tell("Shown<Light2d>", "Light2d", entity, &|handle| {
                watch.has::<Light2d>(handle)
            });
        }
        for entity in looks.lamps.dressed() {
            tell("Shown<Light3d>", "Light3d", entity, &|handle| {
                watch.has::<Light3d>(handle)
            });
        }
        for entity in speaker.dressed() {
            tell("Shown<Sound>", "Sound", entity, &|handle| {
                watch.has::<Sound>(handle)
            });
        }
        lines
    }

    /// Say which prompts name a key that nothing reads, and that a screen went to an input context
    /// with nearly the name of one that has controls.
    fn idle_controls(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        let scene = self.authority.state.scene;
        let program = &self.authority.program;
        let frames = || {
            let frames = self.frames.iter().flatten();
            frames.flat_map(|frame| &frame.needs)
        };
        for &(map, name) in &self.screen.interface.borrow().prompted {
            let read = program
                .input
                .read_by_rules()
                .any(|known| known.kind() == map)
                || frames().any(|need| {
                    need.id == map && matches!(need.kind, crate::frame::NeedKind::Actions(_))
                });
            if !read {
                lines.extend(self.idle.once(name, scene, || {
                    let name = short(name);
                    format!(
                        "{name}: a screen shows the player a key of this action map, and no rule or frame function reads the map, so the key does nothing. Read it with Inputs<{name}> in a rule or MyInput<{name}> in a frame function."
                    )
                }));
            }
        }
        let Some(context) = self.screen.value::<crate::InputContext>() else {
            return lines;
        };
        if self.idle.context == Some(context) {
            return lines;
        }
        self.idle.context = Some(context);
        let rules = program
            .input
            .read_by_rules()
            .map(crate::input::frame::Map::context);
        let screens = frames().map(|need| match need.kind {
            crate::frame::NeedKind::Actions(context) => context,
            _ => None,
        });
        let known: Vec<_> = rules.chain(screens).flatten().collect();
        let meant = known
            .iter()
            .find(|known| crate::scene::check::unread::near(context, **known));
        if let Some(meant) = meant.filter(|_| !known.contains(&context)) {
            lines.extend(self.idle.once(context.0, scene, || {
                format!(
                    "InputContext: a screen entered {:?}, and no action map works in it. {:?} is nearly the same name.",
                    context.0, meant.0
                )
            }));
        }
        lines
    }

    /// Say which commands this screen sent that no rule of the scene ever reads.
    fn idle_commands(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        let scene = self.authority.state.scene;
        let program = &self.authority.program;
        for command in self.screen.outbox.borrow().iter() {
            if !program.reads_command(scene, command.kind()) {
                lines.extend(self.idle.once(command.name(), scene, || {
                    let name = short(command.name());
                    format!(
                        "{name}: a screen sent this command, and no rule of {} reads it. Read it in a rule with Commands<{name}>.",
                        named(program.scene_label(scene))
                    )
                }));
            }
        }
        lines
    }
}
