#![doc = include_str!("../README.md")]
#![cfg_attr(docsrs, feature(doc_cfg))]
// Whether what draws may be sent to another thread is asked through every type of a device.
#![recursion_limit = "256"]
// What only 3D scenes reach is left out of a 2D game's export, and is no fault here.
#![cfg_attr(thrum_flat, allow(dead_code, unused_imports, unused_variables))]
#![cfg_attr(
    not(feature = "play"),
    expect(
        dead_code,
        reason = "a game's rules compile without the picture, which reads the rest"
    )
)]
#![expect(
    clippy::implied_bounds_in_impls,
    reason = "rustc names the parameter that is wrong when the looser bound stands first"
)]

extern crate self as thrum;

mod choice;
mod content;
mod data;
#[cfg(feature = "dev")]
mod dev;
pub mod doors3d;
mod entity;
mod error;
mod fault;
mod frame;
mod game;
mod input;
mod level;
mod level3d;
mod library;
mod list;
mod logging;
mod made;
mod names;
mod notice;
mod number;
pub mod physics;
pub mod physics3d;
mod player;
mod prefab;
mod rule;
mod runtime;
mod save;
pub use save::{Keep, Kept, Loaded, Restored, SaveStatus, SaveType, Saves, Saving, Slot};
mod scene;
mod scenery;
mod settings;
mod solid_layer;
mod sound;
/// What one submitted frame cost, for the dev link's `frame_costs` request.
#[cfg(feature = "dev")]
#[doc(hidden)]
pub use dev::costs as __frame_costs;
#[doc(hidden)]
pub use game::__verify_cooked_music;
#[cfg(all(feature = "dev", feature = "play", target_os = "macos"))]
#[doc(hidden)]
pub use game::{__dev_deliver_game, __dev_run_mac_host};
#[doc(hidden)]
pub use library::{__declarations_of, __library_load_scope};
#[cfg(feature = "sound")]
#[doc(hidden)]
pub use sound::output::Heard as __Heard;
#[cfg(feature = "sound")]
pub use sound::{Heard, HeardSound};
mod space;
mod space3d;
mod time;
mod transform;
pub mod walkers3d;
mod weather;

pub use choice::Choice;
pub use content::{Content, ContentType, Id, test_id};
pub use data::{Component, Data, Event, PhaseType, Resource, SceneType};
pub use doors3d::{Door3d, DoorUse, DoorUsed3d, Doors3d};
pub use entity::family::{Family, Part};
pub use entity::{Attach, Detach, Entities, Entity, Reparenting, Spawn};
pub use error::{Diagnostic, Error, Result};
pub use frame::SceneRequest;
pub use frame::camera::Camera2d;
pub use frame::camera3d::{Camera3d, Ray3d};
pub use frame::cloth::{ClothLook, ClothPart};
pub use frame::draw3d::{
    BurstDraw3d, DecalDraw, Draw3d, DrawnBurst3d, DrawnDecal, DrawnLine3d, DrawnLineKind3d,
    EmitDraw3d, LightDraw3d, LineDraw3d, TracerDraw, TrailDraw,
};
pub use frame::figure::{
    Figure, FigureLook, FootLook, Footstep, Footsteps, LookTarget, Socket, Stance, Underfoot,
};
pub use frame::held::HeldModel;
pub use frame::input::Key;
pub use frame::kick::{Kick, KickParts, Spring};
pub use frame::lens::Lens;
pub use frame::light::{Light2d, LightCone, LightDraw, LightLook, Lighting2d, ShownLight};
pub use frame::light3d::{Light3d, LightLook3d, ShownLight3d};
pub use frame::look::{
    BurstDraw, ClipAsset, Color, Draw2d, DrawnSprite, EffectAsset, Shape2d, Shown, ShownSprite,
    Sprite, SpriteAsset, SpriteDraw, SpriteLook, TileAsset, TilesAsset,
};
pub use frame::model::{Material, Model, ModelAsset, ModelClip, ModelLook, Play, ShownModel};
pub use frame::particle::deep::DrawnParticle3d;
pub use frame::particle::{DrawnParticle, EmitDraw};
pub use frame::rendering::{Contact, Edges, GivesWay, Look, WaterDetail};
pub use frame::shader::{ShaderInput, ShaderInputs, ShaderValue};
pub use frame::shape::{DrawnShape, DrawnShapeKind, LineDraw, RingDraw, ShapeDraw};
pub use frame::sky::{Below, Ground, Sky};
pub use frame::spot::Spot3d;
pub use frame::{
    Accessibility, Binding, Bindings, ButtonView, ChoiceView, Device, Frame, Holding, InputContext,
    LocalPlayer, LocalSeats, Me, Modal, MyInput, Options, OptionsPart, Pad, PadId, Pause,
    PauseMenu, Pointer, PointerCapture, Pose2d, Pose3d, PromptView, Request, Rumble, RumblePulse,
    Screen, SliderView, TextSize, TextView, ToggleView, Ui,
};
pub use frame::{
    Align, Anchor, BarView, BoxView, FieldView, ImageView, Map, MapPlace, MapView, MarkView,
    OverView, Panel, ShownText, Size, Skin, SlotView, Style, Theme, Words,
};
pub use game::{
    Game, LocalPlayers, NewGame, Playtest, PlaytestNumber, Recording, RulesModule, Split, TestGame,
    TestPad, TestPlayer, TestScreen, TestSetup,
};
#[cfg(feature = "multiplayer")]
pub use game::{
    HostPanel, Invite, Link, Lobby, MatchPose, Multiplayer, Pausing, Peer, Session, SessionState,
    StandardLobby, TestMatch, TestMatchSetup, TestService,
};
pub use input::aim::Aim;
pub use input::command::{Command, Commands, Delivery, Outbox};
pub use input::offer::{
    Answer, Asked, MyOffer, Offer, OfferId, OfferStatus, Offers, Pending, Tally,
};
pub use input::pull::Pull;
pub use input::zoom::Zoom;
pub use input::{Action, Actions, Axis, BotInputs, Button, Heading, Inputs, LocalActions, Stick};
pub use level::{
    Cell, FoundTiles, Level2d, LevelMut2d, LevelPiece, Mark, Placed, Tile, TileLoad, Tilemap,
    Tileset,
};
pub use level3d::{
    Bounds3d, FoundPieces3d, GroundPoint, Level3d, LevelAsset, LevelCamera, LevelFile, LevelMut3d,
    MapAsset, Noise, Plants, Soil, SoilAsset, Terrain, Touched3d, Water, WaterAt,
};
pub use list::List;
pub use number::{Num, Vec2, num, vec2};
pub use physics::{Body2d, Contact2d, ContactKind, Physics2d};
pub use physics3d::{
    Axle, Ball3d, Body3d, Broke3d, Car, Contact3d, Hinge3d, Limbs, Physics3d, Ragdoll, Slide3d,
    Tether3d, Weld3d, Wheel,
};
pub use player::{
    Away, CharacterSpawned, Joined, PerPlayer, Player, PlayerAway, PlayerBack, PlayerJoined,
    PlayerLeft, PlayerStatus, Players, PlayersMut, Text,
};
pub use prefab::{Bundle, Place, Pose, Prefab, PrefabDef, PrefabSpawn, SpawnEdits};
pub use rule::params::{Emit, Events, Random, Res, ResMut};
pub use rule::query::{
    Disabled, Filter, Iter, IterMut, Query, QueryData, Single, With, WithDisabled, Without,
};
pub use rule::{ConfiguredRules, Rules, Scheduling};
pub use scene::{
    HitStop, Phase, PhaseBlock, PhaseMut, PlayerLine, Scene, SceneCamera, Scenes, ShaderAsset,
};
pub use settings::Settings;
pub use solid_layer::SolidLayer;
pub use sound::{
    Acoustics, Audio, HEARD_WITHIN, Mix, Music, MusicAsset, MusicLayer, PlaySound, PlayedSound,
    PlayingMusic, ShownSound, Sound, SoundAsset, SoundSpot, SoundingEntity, Unheard, UnheardSound,
};
pub use space::{
    CellSize, Collider2d, Found, Hit, Layer, Layers, Motion, Move2d, Moved2d, Near, Rect, Side,
    Space2d, SpaceLoan, Swept,
};
pub use space3d::{
    Collider3d, Found3d, Hit3d, Motion3d, Move3d, Moved3d, Near3d, Space3d, Surface, Swept3d,
};
/// Derive a portable screen command.
///
/// ```
/// #[derive(thrum::Command)] struct Buy(u16);
/// assert_eq!(Buy(1).0, 1);
/// ```
pub use thrum_derive::Command;
pub use time::{Cooldown, PhaseClock, Seconds, Tick, TickNumber, Timer, seconds};
pub use transform::{Angle, Rot3, Transform2d, Transform3d, Vec3, vec3};
pub use walkers3d::{
    Goal3d, Going, Noises3d, Noticed3d, Senses3d, Walkable3d, Walker3d, Walkers3d,
};
pub use weather::{Thunderhead, Weather};

/// Declare data attached to an entity.
/// ```
/// use thrum::Component;
/// #[derive(Component)] struct Health(u32);
/// let health = Health(3);
/// let copy = health;
/// assert_eq!(health, copy);
/// ```
#[doc(inline)]
pub use thrum_derive::Component;

/// Declare portable world data.
/// ```
/// use thrum::Data;
/// #[derive(Data)] struct Points(u32);
/// assert_eq!(Points(3), Points(3).clone());
/// ```
#[doc(inline)]
pub use thrum_derive::Data;

/// Declare data sent to later rules of a tick.
/// ```
/// use thrum::Event;
/// #[derive(Event)] struct Scored(u32);
/// let mut game = thrum::Game::new("Example").scene(|scene: &mut thrum::Scene| {
///     scene.rules(|mut events: thrum::Emit<Scored>| events.send(Scored(3)));
/// }).test().unwrap();
/// game.step().unwrap();
/// assert_eq!(game.events::<Scored>(), [Scored(3)]);
/// ```
#[doc(inline)]
pub use thrum_derive::Event;

/// Bundle named rule parameters into one user-defined parameter.
/// ```
/// use thrum::Params;
/// #[derive(thrum::Resource)] struct Score(u32);
/// #[derive(Params)] struct Access<'a> { score: thrum::ResMut<'a, Score> }
/// fn score(mut access: Access<'_>) { access.score.0 += 1; }
/// let mut game = thrum::Game::new("Example").resource(Score(0))
///     .scene(|scene: &mut thrum::Scene| { scene.rules(score); }).test().unwrap();
/// game.step().unwrap();
/// assert_eq!(game.resource::<Score>().unwrap().0, 1);
/// ```
#[doc(inline)]
pub use thrum_derive::Params;

/// Declare the phases of a scene.
/// ```
/// use thrum::Phase;
/// #[derive(Phase)] enum Stage { Play }
/// let game = thrum::Game::new("Example").scene(|scene: &mut thrum::Scene| {
///     scene.phases(Stage::Play);
/// }).test().unwrap();
/// assert_eq!(game.phase::<Stage>().unwrap(), Stage::Play);
/// ```
#[doc(inline)]
pub use thrum_derive::Phase;

/// Declare data shared across rules.
/// ```
/// use thrum::Resource;
/// #[derive(Resource)] struct Score(u32);
/// let game = thrum::Game::new("Example").resource(Score(3))
///     .scene(|_: &mut thrum::Scene| {}).test().unwrap();
/// assert_eq!(game.resource::<Score>().unwrap().0, 3);
/// ```
#[doc(inline)]
pub use thrum_derive::Resource;

/// Declare the data a scene is entered with.
/// ```
/// use thrum::Scene;
/// #[derive(Scene, Default)] struct Play;
/// let game = thrum::Game::new("Example")
///     .scene(|_: &mut thrum::Scene<Play>| {}).test().unwrap();
/// assert!(game.in_scene::<Play>());
/// ```
#[doc(inline)]
pub use thrum_derive::Scene;

/// Declare a map of actions shared with rules.
#[doc(inline)]
///
/// ```
/// use thrum::{Actions, Axis};
/// #[derive(Actions)] struct Driving { #[bind(Keys::A_D)] turn: Axis }
/// assert_eq!(Driving::default().turn, thrum::Num::ZERO);
/// ```
pub use thrum_derive::Actions;

/// Declare a map of actions available to the local screen.
#[doc(inline)]
///
/// ```
/// use thrum::{Button, LocalActions};
/// #[derive(LocalActions)] struct Menu { #[bind(Key::Escape)] close: Button }
/// assert!(!Menu::default().close.held);
/// ```
pub use thrum_derive::LocalActions;

/// Declare a type that a game reads from a RON record.
///
/// ```
/// use thrum::{Content, Num};
/// #[derive(Content)]
/// struct Enemy { speed: Num }
/// ```
#[doc(inline)]
pub use thrum_derive::Content;

/// Declare a shared setting with authored defaults.
///
/// ```
/// use thrum::{Num, Settings};
/// #[derive(Settings)]
/// struct Feel { #[slider(4.0..=14.0, default = 9.0)] speed: Num }
/// assert_eq!(Feel::default().speed, 9);
/// ```
#[doc(inline)]
pub use thrum_derive::Settings;

/// Declare a versioned save.
///
/// ```
/// #[derive(thrum::Save)] struct Progress(u32);
/// ```
pub use thrum_derive::Save;

/// Say something from a rule or a frame function while the game is made.
///
/// It takes what `println!` takes, after the entity it is about if there is one. What it says is kept
/// with the tick, the rule and the line, for the terminal, for an agent's `log` and for the tools page.
/// It is no part of the world. A finished game leaves it out, and does not work out its values.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Component)] struct Fuel(u32);
/// fn burn(mut tanks: Query<(Entity, &mut Fuel)>) {
///     for (tank, fuel) in &mut tanks {
///         fuel.0 = fuel.0.saturating_sub(1);
///         if fuel.0 == 3 {
///             log!(tank, "nearly empty, {} left", fuel.0);
///         }
///     }
/// }
/// ```
#[macro_export]
macro_rules! log {
    ($text:literal $($values:tt)*) => {
        if $crate::__derive::SAYS {
            $crate::__derive::said(
                ::core::option::Option::None,
                ::core::format_args!($text $($values)*),
            );
        }
    };
    ($of:expr, $($text:tt)+) => {
        if $crate::__derive::SAYS {
            $crate::__derive::said(
                ::core::option::Option::Some($of),
                ::core::format_args!($($text)+),
            );
        }
    };
}

/// Game data derives and their marker traits.
/// ```
/// use thrum::prelude::*;
/// #[derive(Resource)]
/// struct Score(u32);
/// assert_eq!(Score(3).0, 3);
/// ```
pub mod prelude {
    pub use crate::log;
    pub use crate::rule::Scheduling as _;
    pub use crate::{
        Accessibility, Acoustics, Action, Actions, Aim, Align, Angle, Answer, Asked, Audio, Away,
        Axis, Below, Binding, Bindings, Body2d, BotInputs, Bundle, Button, Camera2d, Camera3d,
        CharacterSpawned, ClipAsset, Collider2d, Color, Command, Commands, Component, Contact2d,
        ContactKind, Content, Cooldown, Data, Delivery, Device, Disabled, Draw2d, Draw3d,
        EffectAsset, Emit, Entities, Entity, Error, Event, Events, Family, Figure, Footsteps,
        Frame, Game, Ground, Heading, Id, InputContext, Inputs, Joined, Key, Layer, Layers,
        Level2d, LevelMut2d, LevelPiece, Light2d, Light3d, Lighting2d, List, LocalActions,
        LocalPlayer, LocalPlayers, LocalSeats, Look, LookTarget, Map, Mark, Material, Mix, Model,
        ModelAsset, ModelClip, Music, MusicAsset, MusicLayer, MyInput, MyOffer, Num, Offer,
        OfferId, OfferStatus, Offers, Options, OptionsPart, Outbox, Pad, PadId, Panel, Params,
        Part, Pause, PauseMenu, Pending, PerPlayer, Phase, PhaseClock, PhaseMut, Physics2d, Placed,
        Plants, Player, PlayerAway, PlayerBack, PlayerJoined, PlayerLeft, PlayerStatus, Players,
        PlayersMut, Pointer, Pose2d, Pose3d, Prefab, PrefabDef, Pull, Query, Random, Ray3d, Rect,
        Request, Res, ResMut, Resource, Result, Rot3, Rules, Rumble, Scene, Scenes, Screen,
        Seconds, Settings, ShaderAsset, ShaderInput, ShaderInputs, Shape2d, Shown, Side, Single,
        Size, Skin, Sky, Socket, SolidLayer, Sound, SoundAsset, Space2d, Spawn, Split, Sprite,
        SpriteAsset, Stance, Stick, Style, Tally, Text, Theme, Tick, TickNumber, TileAsset,
        Tilemap, TilesAsset, Tileset, Timer, Transform2d, Transform3d, Ui, Unheard, Vec2, Vec3,
        Water, WaterAt, Weather, With, WithDisabled, Without, Words, Zoom, ids, num, physics,
        prefabs, rules_module, seconds, test_id, vec2, vec3,
    };
    pub use crate::{
        Axle, Ball3d, Body3d, Bounds3d, Broke3d, Car, Collider3d, Contact3d, Hinge3d, Hit3d,
        HitStop, Kick, KickParts, Lens, Level3d, LevelAsset, LevelCamera, LevelFile, LevelMut3d,
        Limbs, Me, Noise, Physics3d, Ragdoll, Slide3d, Soil, SoilAsset, Space3d, Spot3d, Spring,
        Terrain, Tether3d, Weld3d, physics3d,
    };
    pub use crate::{
        Door3d, DoorUse, DoorUsed3d, Doors3d, Goal3d, Going, Noises3d, Noticed3d, Senses3d,
        Walkable3d, Walker3d, Walkers3d, doors3d, walkers3d,
    };
    #[cfg(feature = "multiplayer")]
    pub use crate::{
        Invite, Link, Lobby, Multiplayer, Pausing, Peer, Session, SessionState, StandardLobby,
        TestMatch, TestMatchSetup, TestService,
    };
    pub use crate::{
        Keep, Kept, Loaded, Restored, Save, SaveStatus, SaveType, Saves, Saving, Slot,
    };
}

/// Implementation details used by the game SDK's derives.
/// ```
/// use thrum::Data;
/// #[derive(Data)]
/// struct Amount(u32);
/// assert_eq!(Amount(2), Amount(2));
/// ```
#[doc(hidden)]
pub mod __derive {
    #[cfg(feature = "dev")]
    pub use crate::fault::{made, said::said};
    /// Whether [`log!`](crate::log) says anything in this build.
    /// ```
    /// assert!(thrum::__derive::SAYS || !thrum::__derive::SAYS);
    /// ```
    pub const SAYS: bool = cfg!(feature = "dev");
    /// A finished game says nothing.
    /// ```
    /// thrum::__derive::said(None, format_args!("hello"));
    /// ```
    #[cfg(not(feature = "dev"))]
    pub fn said(_: Option<crate::Entity>, _: std::fmt::Arguments<'_>) {}

    // The development launcher is generated inside the game crate. Do not
    // require a separate binding-generator dependency in every game.
    pub use crate::__thrum_dev_fields as dev_fields;
    pub use crate::content::{
        Catalog as ContentCatalog, ContentField, ContentFields, ContentInput, ContentShape,
        FieldCheck, IdDeclaration, ValidateContent, written,
    };
    #[cfg(feature = "dev")]
    #[cfg_attr(docsrs, doc(cfg(feature = "dev")))]
    pub use crate::dev::{ActionEdit, FieldValue, field_unknown, fields_value, variants_shape};
    pub use crate::frame::shader::shader_input;
    pub use crate::level::{GlyphSpawn, TileSpawn};
    pub use crate::rule::{PhaseSelection, RuleShape};
    pub use crate::save::kept::Respawn;
    pub use crate::save::{SaveCheck, SaveHeader, read_save_data, read_saved};
    #[cfg(feature = "dev")]
    #[cfg_attr(docsrs, doc(cfg(feature = "dev")))]
    pub use serde_json::Value as DevValue;
    #[cfg(all(feature = "dev", feature = "play", target_arch = "wasm32"))]
    pub use wasm_bindgen as WebBinding;

    pub use crate::data::{
        DataReader, DataWriter, FrameComponent, InvalidData, WritableComponent, schema_id,
    };
    pub use crate::entity::{Changes, family::FamilyRows};
    pub use crate::frame::actions::ActionMap;
    pub use crate::frame::input::{BoundField, DeviceInput, Field, Look, ScreenActions};
    pub use crate::frame::pad::{FieldBinding, PadReading};
    pub use crate::frame::touch::TouchBinding;
    pub use crate::frame::{
        EventCursor, FrameArgument, FrameCallback, FrameContext, FrameFunction, FrameFunctions,
        FrameShape, FrameTime, MakeValue, Need,
    };
    pub use crate::game::{
        FirstScene, GamePart, Measured, Steering, link_cloths, link_figures, link_models,
    };
    pub use crate::input::aim::AimLimits;
    pub use crate::input::frame::{Admission as InputAdmission, Cursor as InputCursor};
    pub use crate::input::zoom::ZoomLimits;
    pub use crate::input::{
        ActionField,
        command::CommandRead,
        offer::{Deal, Deals, OfferScratch},
    };
    pub use crate::prefab::{Declaration, MultipleInputs, SpawnInput};
    pub use crate::rule::access::Column;
    pub use crate::rule::params::{Context, Param, ParameterList, ReadContext, ReadOnly};
    pub use crate::rule::query::Rows;
    pub use crate::rule::{
        Function, Group, Invocation, ReadFunction, Rule, RuleFunction, RuleOutput,
        ScheduledFunction,
    };
    pub use crate::scene::authored::{AuthoredField, OwnDefault, ReadSceneField, SceneField};
    pub use crate::scene::{Duration, PhaseDuration, PlayerSpawn, SceneDescription, SpawnCallback};
    pub use crate::scene::{PhaseRequests, SceneRequests, StillRequests};
    pub use crate::scenery::{NO_SCENERY, carry_scenery};
    pub use crate::settings::{
        Panel, ReadoutField, SettingFields, SettingValue, SliderField, StoredReadout,
    };
    pub use thrum_derive::{rules_dependency, rules_sources};
}
