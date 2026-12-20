//! Values a game gives its sprite shader.
//!
//! A shader file may declare one struct named `Inputs` of up to sixteen `f32`, `vec2<f32>`,
//! `vec3<f32>` or `vec4<f32>` fields. The tool writes a typed [`ShaderInput`] constant for each
//! field into the game's catalog, beside the shader's own [`ShaderAsset`](crate::ShaderAsset),
//! so a misspelt field or a value of the wrong type does not compile. A frame function sets a
//! value through `Screen<ShaderInputs>`:
//!
//! ```
//! # mod art { pub mod dusk {
//! #     pub const PULSE: thrum::ShaderInput<f32> = thrum::__derive::shader_input("dusk", "pulse");
//! # } }
//! fn pulse(mut inputs: thrum::Screen<thrum::ShaderInputs>, frame: thrum::Frame) {
//!     inputs.set(art::dusk::PULSE, 0.5 + 0.5 * (frame.seconds() * 3.0).sin());
//! }
//! ```
//!
//! A value is this screen's state, never the world's. It stays until it is set again or the
//! scene is entered again, and a field never set is zero. Every shader also reads the two
//! clocks a frame function reads from [`Frame`](crate::Frame), as `thrum.time` and
//! `thrum.scene_time`, with no declaration.

use std::marker::PhantomData;

mod sealed {
    /// Only the four shader field types are shader values.
    ///
    /// ```
    /// fn takes<T: thrum::ShaderValue>(_: T) {}
    /// takes(1.0_f32);
    /// ```
    pub trait Sealed {}
    impl Sealed for f32 {}
    impl Sealed for [f32; 2] {}
    impl Sealed for [f32; 3] {}
    impl Sealed for [f32; 4] {}
}

/// The Rust type of a shader field: `f32` for an `f32`, and `[f32; N]` for a `vecN<f32>`.
///
/// ```
/// use thrum::ShaderValue;
/// assert_eq!(<[f32; 3] as ShaderValue>::COMPONENTS, 3);
/// ```
pub trait ShaderValue: Copy + sealed::Sealed + 'static {
    /// How many `f32`s the field holds.
    ///
    /// ```
    /// assert_eq!(<f32 as thrum::ShaderValue>::COMPONENTS, 1);
    /// ```
    const COMPONENTS: u8;
    /// The value as four `f32`s, the unused ones zero.
    ///
    /// ```
    /// use thrum::ShaderValue;
    /// assert_eq!([1.0_f32, 2.0].to_components(), [1.0, 2.0, 0.0, 0.0]);
    /// ```
    #[doc(hidden)]
    fn to_components(self) -> [f32; 4];
    /// The value from its first `COMPONENTS` of four `f32`s.
    ///
    /// ```
    /// use thrum::ShaderValue;
    /// assert_eq!(<[f32; 2]>::from_components([1.0, 2.0, 3.0, 4.0]), [1.0, 2.0]);
    /// ```
    #[doc(hidden)]
    fn from_components(components: [f32; 4]) -> Self;
}

impl ShaderValue for f32 {
    const COMPONENTS: u8 = 1;
    fn to_components(self) -> [f32; 4] {
        [self, 0.0, 0.0, 0.0]
    }
    fn from_components(components: [f32; 4]) -> Self {
        components[0]
    }
}

impl ShaderValue for [f32; 2] {
    const COMPONENTS: u8 = 2;
    fn to_components(self) -> [f32; 4] {
        [self[0], self[1], 0.0, 0.0]
    }
    fn from_components(components: [f32; 4]) -> Self {
        [components[0], components[1]]
    }
}

impl ShaderValue for [f32; 3] {
    const COMPONENTS: u8 = 3;
    fn to_components(self) -> [f32; 4] {
        [self[0], self[1], self[2], 0.0]
    }
    fn from_components(components: [f32; 4]) -> Self {
        [components[0], components[1], components[2]]
    }
}

impl ShaderValue for [f32; 4] {
    const COMPONENTS: u8 = 4;
    fn to_components(self) -> [f32; 4] {
        self
    }
    fn from_components(components: [f32; 4]) -> Self {
        components
    }
}

/// One field of a sprite shader's `Inputs`. Use the typed constant generated in `art`.
///
/// ```compile_fail,E0599
/// let _ = thrum::ShaderInput::<f32>::new("dusk", "levle");
/// ```
///
/// ```compile_fail,E0599
/// let _ = thrum::ShaderInput::<[f32; 2]>::new("dusk", "level");
/// ```
///
/// ```
/// # mod art { pub mod dusk { pub const LEVEL: thrum::ShaderInput<f32> = thrum::__derive::shader_input("dusk", "level"); } }
/// use art::dusk::LEVEL;
/// assert_eq!(LEVEL.field(), "level");
/// ```
#[derive(Clone, Copy)]
pub struct ShaderInput<T: ShaderValue> {
    shader: &'static str,
    field: &'static str,
    value: PhantomData<fn() -> T>,
}

impl<T: ShaderValue> std::fmt::Debug for ShaderInput<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ShaderInput({}.{})", self.shader, self.field)
    }
}

/// Construction for the generated catalog in the game crate.
///
/// ```
/// # mod art { pub mod dusk { pub const LEVEL: thrum::ShaderInput<f32> = thrum::__derive::shader_input("dusk", "level"); } }
/// assert_eq!(art::dusk::LEVEL.field(), "level");
/// ```
#[must_use]
pub const fn shader_input<T: ShaderValue>(
    shader: &'static str,
    field: &'static str,
) -> ShaderInput<T> {
    ShaderInput {
        shader,
        field,
        value: PhantomData,
    }
}

impl<T: ShaderValue> ShaderInput<T> {
    /// The shader's name, as its [`ShaderAsset`](crate::ShaderAsset) names it.
    ///
    /// ```
    /// # mod art { pub mod dusk { pub const LEVEL: thrum::ShaderInput<f32> = thrum::__derive::shader_input("dusk", "level"); } }
    /// use art::dusk::LEVEL;
    /// assert_eq!(LEVEL.shader(), "dusk");
    /// ```
    #[must_use]
    pub const fn shader(self) -> &'static str {
        self.shader
    }

    /// The field's name in the shader.
    ///
    /// ```
    /// # mod art { pub mod dusk { pub const LEVEL: thrum::ShaderInput<f32> = thrum::__derive::shader_input("dusk", "level"); } }
    /// use art::dusk::LEVEL;
    /// assert_eq!(LEVEL.field(), "level");
    /// ```
    #[must_use]
    pub const fn field(self) -> &'static str {
        self.field
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ShaderEntry {
    pub(crate) shader: &'static str,
    pub(crate) field: &'static str,
    pub(crate) components: u8,
    pub(crate) value: [f32; 4],
}

/// This screen's values for its sprite shaders, set by frame functions through
/// `Screen<ShaderInputs>`. The values a picture's frame functions leave are the values that
/// picture is drawn with.
///
/// ```
/// # mod art { pub mod dusk { pub const LEVEL: thrum::ShaderInput<f32> = thrum::__derive::shader_input("dusk", "level"); } }
/// use art::dusk::LEVEL;
/// fn dim(mut inputs: thrum::Screen<thrum::ShaderInputs>) {
///     inputs.set(LEVEL, 0.5);
/// }
/// ```
#[derive(Clone, Debug, Default)]
pub struct ShaderInputs {
    entries: Vec<ShaderEntry>,
}

impl ShaderInputs {
    /// Set a field's value. It stays until it is set again or the scene is entered again.
    ///
    /// ```
    /// # mod art { pub mod dusk { pub const GLOW: thrum::ShaderInput<[f32; 3]> = thrum::__derive::shader_input("dusk", "glow"); } }
    /// use art::dusk::GLOW;
    /// let mut inputs = thrum::ShaderInputs::default();
    /// inputs.set(GLOW, [1.0, 0.5, 0.2]);
    /// assert_eq!(inputs.get(GLOW), [1.0, 0.5, 0.2]);
    /// ```
    ///
    /// A value of another type than the field's does not compile: a `vec2` for an `f32`, an
    /// `f32` for a `vec4`, or an integer for an `f32`.
    ///
    /// ```compile_fail,E0308
    /// # mod art { pub mod dusk { pub const LEVEL: thrum::ShaderInput<f32> = thrum::__derive::shader_input("dusk", "level"); } }
    /// use art::dusk::LEVEL;
    /// thrum::ShaderInputs::default().set(LEVEL, [0.5, 0.5]);
    /// ```
    ///
    /// ```compile_fail,E0308
    /// # mod art { pub mod dusk { pub const TINT: thrum::ShaderInput<[f32; 4]> = thrum::__derive::shader_input("dusk", "tint"); } }
    /// use art::dusk::TINT;
    /// thrum::ShaderInputs::default().set(TINT, 1.0);
    /// ```
    ///
    /// ```compile_fail,E0308
    /// # mod art { pub mod dusk { pub const LEVEL: thrum::ShaderInput<f32> = thrum::__derive::shader_input("dusk", "level"); } }
    /// use art::dusk::LEVEL;
    /// thrum::ShaderInputs::default().set(LEVEL, 1);
    /// ```
    ///
    /// Nor does a field the shader lacks, because the catalog writes no constant for it:
    ///
    /// ```compile_fail,E0425
    /// # mod art { pub mod dusk {
    /// #     pub const LEVEL: thrum::ShaderInput<f32> = thrum::__derive::shader_input("dusk", "level");
    /// # } }
    /// thrum::ShaderInputs::default().set(art::dusk::LEVLE, 0.5);
    /// ```
    pub fn set<T: ShaderValue>(&mut self, input: ShaderInput<T>, value: T) {
        let entry = ShaderEntry {
            shader: input.shader,
            field: input.field,
            components: T::COMPONENTS,
            value: value.to_components(),
        };
        if let Some(kept) = self
            .entries
            .iter_mut()
            .find(|kept| kept.shader == input.shader && kept.field == input.field)
        {
            *kept = entry;
        } else {
            self.entries.push(entry);
        }
    }

    /// A field's value: the last one set, or zero when it was never set.
    ///
    /// ```
    /// # mod art { pub mod dusk { pub const LEVEL: thrum::ShaderInput<f32> = thrum::__derive::shader_input("dusk", "level"); } }
    /// use art::dusk::LEVEL;
    /// assert_eq!(thrum::ShaderInputs::default().get(LEVEL), 0.0);
    /// ```
    #[must_use]
    pub fn get<T: ShaderValue>(&self, input: ShaderInput<T>) -> T {
        T::from_components(
            self.entries
                .iter()
                .find(|kept| {
                    kept.shader == input.shader
                        && kept.field == input.field
                        && kept.components == T::COMPONENTS
                })
                .map_or([0.0; 4], |kept| kept.value),
        )
    }

    /// The values set for one shader.
    #[cfg_attr(
        not(all(
            feature = "play",
            any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
        )),
        expect(dead_code, reason = "only a playing host draws with the values")
    )]
    pub(crate) fn of(&self, shader: &str) -> impl Iterator<Item = &ShaderEntry> {
        self.entries
            .iter()
            .filter(move |entry| entry.shader == shader)
    }
}
