use std::{cell::RefCell, collections::BTreeMap, marker::PhantomData};

use crate::{
    Data, Entity, Num, Seconds, Vec2,
    data::{DataReader, DataWriter, InvalidData, schema_id},
};

use super::{EventCursor, FrameArgument, FrameContext};

macro_rules! assets {
    ($($kind:ident, $meaning:literal);+ $(;)?) => {$(
        #[doc = $meaning]
        #[doc = concat!("```\nlet _asset = thrum::", stringify!($kind), "::new(\"hero/idle\");\n```")]
        #[derive(Clone, Copy)]
        pub struct $kind {
            pub(crate) id: u128,
            pub(crate) label: Option<&'static str>,
        }

        impl $kind {
            /// Name a product of this kind in the asset catalog.
            #[doc = concat!("```\nconst ITEM: thrum::", stringify!($kind), " = thrum::", stringify!($kind), "::new(\"hero/idle\");\n```")]
            pub const fn new(name: &'static str) -> Self {
                Self { id: schema_id(name, &[]), label: Some(name) }
            }
        }

        impl std::fmt::Debug for $kind {
            fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                if let Some(label) = self.label {
                    output.write_str(label)
                } else {
                    write!(output, "{:032x}", self.id)
                }
            }
        }

        impl PartialEq for $kind {
            fn eq(&self, other: &Self) -> bool {
                self.id == other.id
            }
        }

        impl Data for $kind {
            const SCHEMA: &'static str = concat!("thrum::", stringify!($kind));
            const MAX_ENCODED_BYTES: usize = 16;

            fn same_encoding(&self, other: &Self) -> bool {
                self == other
            }

            fn write(&self, writer: &mut DataWriter<'_, '_>) {
                self.id.write(writer);
            }

            #[cfg(feature = "dev")]
            fn dev_read(&self) -> crate::dev::FieldValue {
                // Both authored and decoded handles have the same stable identity.
                format!("0x{:032x}", self.id).into()
            }

            #[cfg(feature = "dev")]
            fn dev_decode(value: &crate::dev::FieldValue) -> crate::Result<Self> {
                let name = value.as_str().filter(|name| !name.is_empty()).ok_or_else(|| {
                    crate::Error::invalid(Self::SCHEMA, "expected an asset name or hex identity")
                })?;
                let id = if let Some(hex) = name.strip_prefix("0x") {
                    u128::from_str_radix(hex, 16).map_err(|_| {
                        crate::Error::invalid(Self::SCHEMA, "invalid asset identity")
                    })?
                } else {
                    schema_id(name, &[])
                };
                Ok(Self { id, label: None })
            }

            fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
                Ok(Self { id: u128::read(reader)?, label: None })
            }
        }
    )+};
}

assets!(
    SpriteAsset, "One named frame of a cooked sheet.";
    ClipAsset, "One named animation of a cooked sheet.";
    TileAsset, "One tile of a cooked tile sheet.";
    TilesAsset, "The name of a cooked tile sheet.";
    EffectAsset, "One screen effect.";
    SoundAsset, "One cooked sound.";
);

impl From<TilesAsset> for String {
    fn from(asset: TilesAsset) -> Self {
        asset.label.unwrap_or("").into()
    }
}

impl From<TileAsset> for String {
    fn from(asset: TileAsset) -> Self {
        asset.label.unwrap_or("").into()
    }
}

impl From<TilesAsset> for std::sync::Arc<str> {
    fn from(asset: TilesAsset) -> Self {
        asset.label.unwrap_or("").into()
    }
}

/// Straight RGBA components for a look.
///
/// ```
/// let colour = thrum::Color::rgb(0.3, 0.4, 0.5);
/// ```
#[derive(Data, Copy)]
pub struct Color(pub(crate) [Num; 4]);

impl Color {
    /// White without a colour multiplier.
    ///
    /// ```
    /// assert_eq!(thrum::Color::WHITE, thrum::Color::rgb(1.0, 1.0, 1.0));
    /// ```
    pub const WHITE: Self = Self::rgb(1.0, 1.0, 1.0);

    /// A dark blue background.
    ///
    /// ```
    /// let background = thrum::Color::NIGHT;
    /// ```
    pub const NIGHT: Self = Self::rgb(0.035, 0.055, 0.1);

    /// A neutral grey.
    ///
    /// ```
    /// assert_eq!(thrum::Color::GREY, thrum::Color::rgb(0.5, 0.5, 0.5));
    /// ```
    pub const GREY: Self = Self::rgb(0.5, 0.5, 0.5);

    /// Make an opaque colour.
    ///
    /// ```
    /// let _red = thrum::Color::rgb(1.0, 0.0, 0.0);
    /// ```
    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self([crate::num(r), crate::num(g), crate::num(b), Num::ONE])
    }
}

/// An entity's authored sprite frame or tick-timed animation.
///
/// ```
/// let sprite = thrum::Sprite::new(thrum::SpriteAsset::new("hero/idle"));
/// ```
#[derive(crate::Component)]
pub struct Sprite {
    pub(crate) asset: SpriteAsset,
    pub(crate) clip: Option<ClipAsset>,
    pub(crate) layer: i32,
    pub(crate) tint: Color,
}

impl Sprite {
    /// Use a frame from the game's typed catalog.
    ///
    /// ```
    /// let _hero = thrum::Sprite::new(thrum::SpriteAsset::new("hero/idle"));
    /// ```
    pub const fn new(asset: SpriteAsset) -> Self {
        Self {
            asset,
            clip: None,
            layer: 0,
            tint: Color::WHITE,
        }
    }

    /// Use a frame named by its authored path.
    ///
    /// ```
    /// let _hero = thrum::Sprite::named("hero/idle");
    /// ```
    pub const fn named(name: &'static str) -> Self {
        Self::new(SpriteAsset::new(name))
    }

    /// Sort the sprite on the given layer.
    ///
    /// ```
    /// let _hero = thrum::Sprite::named("hero/idle").layer(1);
    /// ```
    #[must_use]
    pub const fn layer(mut self, layer: i32) -> Self {
        self.layer = layer;
        self
    }

    /// Multiply the frame colour.
    ///
    /// ```
    /// let _ghost = thrum::Sprite::named("hero/idle").tint(thrum::Color::GREY);
    /// ```
    #[must_use]
    pub const fn tint(mut self, tint: Color) -> Self {
        self.tint = tint;
        self
    }

    /// Loop the supplied animation on the game's tick clock.
    ///
    /// ```
    /// let _coin = thrum::Sprite::named("coin/first").looping(thrum::ClipAsset::new("coin/spin"));
    /// ```
    #[must_use]
    pub const fn looping(mut self, clip: ClipAsset) -> Self {
        self.clip = Some(clip);
        self
    }
}

#[derive(Data, Copy)]
pub(crate) enum Shape {
    Circle,
    Triangle,
    Rect,
}

/// A simple shape attached to an entity or drawn on the screen.
///
/// ```
/// let _rock = thrum::Shape2d::circle(0.5).color(thrum::Color::GREY);
/// ```
#[derive(crate::Component)]
pub struct Shape2d {
    pub(crate) shape: Shape,
    pub(crate) size: Vec2,
    pub(crate) color: Color,
}

impl Shape2d {
    /// Make a circle with a radius in world units.
    ///
    /// ```
    /// let _rock = thrum::Shape2d::circle(0.5);
    /// ```
    pub fn circle(radius: impl Into<Num>) -> Self {
        let size = radius.into();
        Self {
            shape: Shape::Circle,
            size: crate::vec2(size + size, size + size),
            color: Color::WHITE,
        }
    }

    /// Make a triangle with the given width and height.
    ///
    /// ```
    /// let _ship = thrum::Shape2d::triangle(1);
    /// ```
    pub fn triangle(size: impl Into<Num>) -> Self {
        let size = size.into();
        Self {
            shape: Shape::Triangle,
            size: crate::vec2(size, size),
            color: Color::WHITE,
        }
    }

    /// Make a rectangle with width and height in world units.
    ///
    /// ```
    /// let _wall = thrum::Shape2d::rect(4, 2);
    /// ```
    pub fn rect(width: impl Into<Num>, height: impl Into<Num>) -> Self {
        Self {
            shape: Shape::Rect,
            size: crate::vec2(width, height),
            color: Color::WHITE,
        }
    }

    /// Set the shape's colour.
    ///
    /// ```
    /// let _rock = thrum::Shape2d::circle(1).color(thrum::Color::GREY);
    /// ```
    #[must_use]
    pub const fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Playing {
    pub(crate) clip: ClipAsset,
    pub(crate) since: f32,
}

#[derive(Default)]
pub(crate) struct Dressing {
    pub(crate) playing: Option<Playing>,
    pub(crate) flash_until: Option<f32>,
    pub(crate) scale: Option<f32>,
    pub(crate) offset: Option<[f32; 2]>,
    pub(crate) tint: Option<Color>,
    pub(crate) flip: bool,
    pub(crate) hidden: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Burst {
    #[cfg_attr(
        not(all(
            feature = "play",
            any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
        )),
        expect(dead_code, reason = "only the play host records effect identities")
    )]
    pub(crate) effect: EffectAsset,
    pub(crate) color: Color,
    pub(crate) position: Vec2,
    pub(crate) duration: f32,
    visible_since: Option<f32>,
}

#[cfg(all(
    feature = "play",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
impl Burst {
    pub(crate) fn quad(self) -> ([f32; 2], [f32; 2]) {
        (
            [self.position.x.float(), self.position.y.float()],
            [0.28, 0.14],
        )
    }
}

#[derive(Default)]
pub(crate) struct Looks {
    pub(crate) dressing: BTreeMap<Entity, Dressing>,
    pub(crate) bursts: Vec<Burst>,
}

impl Looks {
    pub(crate) fn submitted(&mut self, now: f32) {
        for burst in &mut self.bursts {
            burst.visible_since.get_or_insert(now);
        }
    }

    pub(crate) fn begin(&mut self, time: f32) {
        self.bursts.retain(|burst| {
            burst
                .visible_since
                .is_none_or(|since| since + burst.duration > time)
        });
        self.dressing.retain(|_, dressing| {
            dressing.flash_until = dressing.flash_until.filter(|&until| until > time);
            dressing.scale = None;
            dressing.offset = None;
            dressing.tint = None;
            dressing.flip = false;
            dressing.hidden = false;
            dressing.playing.is_some() || dressing.flash_until.is_some()
        });
    }
}

/// Dress one screen's views of the world's looks.
///
/// ```
/// fn dress(_: thrum::Shown<thrum::Sprite>) {}
/// ```
pub struct Shown<'a, L> {
    looks: &'a RefCell<Looks>,
    pub(crate) sounds: &'a RefCell<crate::sound::Speaker>,
    time: f32,
    kind: PhantomData<L>,
}

impl<'a, L> Shown<'a, L> {
    pub(crate) fn new(context: &'a FrameContext<'_>) -> Self {
        Shown {
            looks: context.looks,
            sounds: context.speaker,
            time: context.frame.seconds(),
            kind: PhantomData,
        }
    }
}

impl Shown<'_, Sprite> {
    /// Dress one entity's sprite on this screen.
    ///
    /// ```
    /// fn dress(mut shown: thrum::Shown<thrum::Sprite>, entity: thrum::Entity) {
    ///     shown.of(entity).flip_x(true);
    /// }
    /// ```
    pub fn of(&mut self, entity: Entity) -> ShownSprite<'_> {
        ShownSprite {
            entity,
            looks: self.looks,
            time: self.time,
        }
    }
}

impl FrameArgument for Shown<'_, Sprite> {
    type Scratch = ();
    type Item<'a> = Shown<'a, Sprite>;

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> crate::Result<Self::Item<'a>> {
        Ok(Shown::new(context))
    }
}

/// A sprite dressed on the current screen.
///
/// ```
/// fn dress(mut shown: thrum::Shown<thrum::Sprite>, entity: thrum::Entity) {
///     let _sprite = shown.of(entity);
/// }
/// ```
pub struct ShownSprite<'a> {
    entity: Entity,
    looks: &'a RefCell<Looks>,
    time: f32,
}

impl ShownSprite<'_> {
    /// Play a clip, preserving its age if it is already playing.
    ///
    /// ```
    /// fn run(sprite: &mut thrum::ShownSprite) { sprite.play(thrum::ClipAsset::new("hero/run")); }
    /// ```
    pub fn play(&mut self, clip: ClipAsset) {
        let mut looks = self.looks.borrow_mut();
        let dressing = looks.dressing.entry(self.entity).or_default();
        if dressing.playing.is_none_or(|playing| playing.clip != clip) {
            dressing.playing = Some(Playing {
                clip,
                since: self.time,
            });
        }
    }

    /// Multiply the colour for this picture.
    ///
    /// ```
    /// fn light(sprite: &mut thrum::ShownSprite) { sprite.tint(thrum::Color::WHITE); }
    /// ```
    pub fn tint(&mut self, tint: Color) {
        self.looks
            .borrow_mut()
            .dressing
            .entry(self.entity)
            .or_default()
            .tint = Some(tint);
    }

    /// Light the sprite white for a duration on the screen's clock.
    ///
    /// ```
    /// fn hit(sprite: &mut thrum::ShownSprite) { sprite.flash(thrum::seconds(0.3)); }
    /// ```
    pub fn flash(&mut self, duration: Seconds) {
        self.looks
            .borrow_mut()
            .dressing
            .entry(self.entity)
            .or_default()
            .flash_until = Some(self.time + duration.num().float().max(0.0));
    }

    /// Multiply both axes about the sprite's pivot for this picture.
    ///
    /// ```
    /// fn stretch(sprite: &mut thrum::ShownSprite) { sprite.scale(2.0); }
    /// ```
    pub fn scale(&mut self, multiplier: f32) {
        self.looks
            .borrow_mut()
            .dressing
            .entry(self.entity)
            .or_default()
            .scale = Some(multiplier);
    }

    /// Displace the sprite's pivot along the world axes for this picture.
    ///
    /// ```
    /// fn lean(sprite: &mut thrum::ShownSprite) { sprite.offset([0.25, 0.0]); }
    /// ```
    pub fn offset(&mut self, displacement: [f32; 2]) {
        self.looks
            .borrow_mut()
            .dressing
            .entry(self.entity)
            .or_default()
            .offset = Some(displacement);
    }

    /// Reflect the sprite on the X axis for this picture.
    ///
    /// ```
    /// fn left(sprite: &mut thrum::ShownSprite) { sprite.flip_x(true); }
    /// ```
    pub fn flip_x(&mut self, flip: bool) {
        self.looks
            .borrow_mut()
            .dressing
            .entry(self.entity)
            .or_default()
            .flip = flip;
    }

    /// Hide the sprite for this picture.
    ///
    /// ```
    /// fn hide(sprite: &mut thrum::ShownSprite) { sprite.hide(); }
    /// ```
    pub fn hide(&mut self) {
        self.looks
            .borrow_mut()
            .dressing
            .entry(self.entity)
            .or_default()
            .hidden = true;
    }
}

/// Draw temporary marks and effects in the 2D world.
///
/// ```
/// fn draw(_: thrum::Draw2d) {}
/// ```
pub struct Draw2d<'a> {
    looks: &'a RefCell<Looks>,
}

impl Draw2d<'_> {
    /// Begin an effect at the supplied world position.
    ///
    /// ```
    /// fn dust(mut draw: thrum::Draw2d) {
    ///     draw.burst(thrum::EffectAsset::new("dust"), thrum::vec2(0, 1));
    /// }
    /// ```
    pub fn burst(&mut self, effect: EffectAsset, position: Vec2) -> BurstDraw<'_> {
        let mut looks = self.looks.borrow_mut();
        let index = looks.bursts.len();
        looks.bursts.push(Burst {
            effect,
            color: Color::rgb(0.8, 0.85, 1.0),
            position,
            duration: 0.25,
            visible_since: None,
        });
        BurstDraw {
            looks: self.looks,
            index,
        }
    }
}

/// Settings for a burst started in the current picture.
///
/// ```
/// fn dust(mut draw: thrum::Draw2d) {
///     draw.burst(thrum::EffectAsset::new("dust"), thrum::Vec2::ZERO).lasting(thrum::seconds(0.4));
/// }
/// ```
pub struct BurstDraw<'a> {
    looks: &'a RefCell<Looks>,
    index: usize,
}

impl BurstDraw<'_> {
    /// Set the color of this burst's 2D mark.
    ///
    /// ```
    /// use thrum::{BurstDraw, Color};
    /// fn warm(burst: BurstDraw<'_>) { burst.color(Color::rgb(1.0, 0.8, 0.4)); }
    /// ```
    #[must_use]
    pub fn color(self, color: Color) -> Self {
        self.looks.borrow_mut().bursts[self.index].color = color;
        self
    }

    /// Keep the effect on the screen for this duration.
    ///
    /// ```
    /// fn keep(burst: thrum::BurstDraw) { burst.lasting(thrum::seconds(0.4)); }
    /// ```
    pub fn lasting(self, duration: Seconds) {
        self.looks.borrow_mut().bursts[self.index].duration = duration.num().float();
    }
}

impl FrameArgument for Draw2d<'_> {
    type Scratch = ();
    type Item<'a> = Draw2d<'a>;

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> crate::Result<Self::Item<'a>> {
        Ok(Draw2d {
            looks: context.looks,
        })
    }
}
