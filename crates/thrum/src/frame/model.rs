//! SPIKE: the 3D looks and screen values.
use crate::{Color, Data, Num, Seconds, Vec3, vec3};

#[derive(Data, Copy)]
pub(crate) enum Solid {
    Cuboid,
    Sphere,
    Capsule,
    Cylinder,
}

/// A 3D shape an entity shows.
#[derive(crate::Component)]
pub struct Model {
    pub(crate) solid: Solid,
    pub(crate) size: Vec3,
    pub(crate) material: Material,
}

/// How a surface takes light.
#[derive(Data, Copy)]
pub struct Material {
    pub(crate) color: Color,
    pub(crate) roughness: Num,
    pub(crate) metal: Num,
}

impl Material {
    /// A matte surface.
    pub fn matte(color: Color) -> Self {
        Self {
            color,
            roughness: Num::ratio(17, 20),
            metal: Num::ZERO,
        }
    }
    /// A polished metal.
    pub fn metal(color: Color) -> Self {
        Self {
            color,
            roughness: Num::ratio(1, 4),
            metal: Num::ONE,
        }
    }
    /// Set how rough the surface is, from a mirror at 0 to chalk at 1.
    #[must_use]
    pub fn roughness(mut self, roughness: impl Into<Num>) -> Self {
        self.roughness = roughness.into();
        self
    }
}

impl Model {
    fn solid(solid: Solid, size: Vec3) -> Self {
        Self {
            solid,
            size,
            material: Material::matte(Color::WHITE),
        }
    }
    /// A box by its width, height and depth in metres.
    pub fn cuboid(x: impl Into<Num>, y: impl Into<Num>, z: impl Into<Num>) -> Self {
        Self::solid(Solid::Cuboid, vec3(x, y, z))
    }
    /// A ball by its radius in metres.
    pub fn sphere(radius: impl Into<Num>) -> Self {
        let size = radius.into() * 2;
        Self::solid(Solid::Sphere, vec3(size, size, size))
    }
    /// An upright capsule by its radius and full height in metres.
    pub fn capsule(radius: impl Into<Num>, height: impl Into<Num>) -> Self {
        let size = radius.into() * 2;
        Self::solid(Solid::Capsule, vec3(size, height, size))
    }
    /// An upright cylinder by its radius and height in metres.
    pub fn cylinder(radius: impl Into<Num>, height: impl Into<Num>) -> Self {
        let size = radius.into() * 2;
        Self::solid(Solid::Cylinder, vec3(size, height, size))
    }
    /// Give the model a material, or a colour for a matte one.
    #[must_use]
    pub fn material(mut self, material: impl Into<Material>) -> Self {
        self.material = material.into();
        self
    }
}

impl From<Color> for Material {
    fn from(color: Color) -> Self {
        Self::matte(color)
    }
}

/// The ground of a 3D scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub(crate) material: Material,
    pub(crate) layer: Option<crate::Layer>,
}

impl Ground {
    /// Level ground at height zero, out to the horizon.
    pub fn flat() -> Self {
        Self {
            material: Material::matte(Color::GREY),
            layer: None,
        }
    }
    /// Give the ground a material, or a colour for a matte one.
    #[must_use]
    pub fn material(mut self, material: impl Into<Material>) -> Self {
        self.material = material.into();
        self
    }
    /// Make the ground solid on this layer. Without a layer it is only drawn.
    #[must_use]
    pub const fn on(mut self, layer: crate::Layer) -> Self {
        self.layer = Some(layer);
        self
    }
}

/// The camera a scene starts with, which also says whether the scene is 2D or 3D.
pub struct SceneCamera(pub(crate) SceneCameraKind);

pub(crate) enum SceneCameraKind {
    Flat(crate::Camera2d),
    Deep(Camera3d),
}

impl From<crate::Camera2d> for SceneCamera {
    fn from(camera: crate::Camera2d) -> Self {
        Self(SceneCameraKind::Flat(camera))
    }
}

impl From<Camera3d> for SceneCamera {
    fn from(camera: Camera3d) -> Self {
        Self(SceneCameraKind::Deep(camera))
    }
}

/// The Sun and the air.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    /// Height of the Sun above the horizon, in degrees.
    pub sun_height: f32,
    /// Bearing of the Sun clockwise from north (-Z), in degrees.
    pub sun_bearing: f32,
}

impl Sky {
    /// A clear day.
    pub const fn clear() -> Self {
        Self {
            sun_height: 35.0,
            sun_bearing: 140.0,
        }
    }
    /// Put the Sun at a height and a bearing, in degrees.
    #[must_use]
    pub const fn sun(mut self, height: f32, bearing: f32) -> Self {
        self.sun_height = height;
        self.sun_bearing = bearing;
        self
    }
}

impl Default for Sky {
    fn default() -> Self {
        Self::clear()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Rig {
    Fixed { eye: [f32; 3], target: [f32; 3] },
    Follow { offset: [f32; 3] },
    Behind { distance: f32, height: f32 },
    Eyes { height: f32 },
}

/// The view of a 3D scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera3d {
    pub(crate) rig: Rig,
    /// Vertical field of view, in degrees.
    pub fov: f32,
    pub(crate) damping: Seconds,
    pub(crate) shown: Option<[[f32; 3]; 2]>,
}

impl Default for Camera3d {
    fn default() -> Self {
        Self::looking_at([0.0, 3.0, 8.0], [0.0, 1.0, 0.0])
    }
}

impl Camera3d {
    const fn new(rig: Rig) -> Self {
        Self {
            rig,
            fov: 50.0,
            damping: Seconds::ZERO,
            shown: None,
        }
    }
    /// Look from one point at another.
    pub const fn looking_at(eye: [f32; 3], target: [f32; 3]) -> Self {
        Self::new(Rig::Fixed { eye, target })
    }
    /// Keep a fixed offset from this screen's character.
    pub const fn following_my_character() -> Self {
        Self::new(Rig::Follow {
            offset: [0.0, 2.0, 6.0],
        })
    }
    /// Place the camera this far from what it follows, in metres.
    #[must_use]
    pub const fn offset(mut self, x: f32, y: f32, z: f32) -> Self {
        self.rig = Rig::Follow { offset: [x, y, z] };
        self
    }
    /// Stay behind this screen's character.
    pub const fn behind_my_character(distance: f32, height: f32) -> Self {
        Self::new(Rig::Behind { distance, height })
    }
    /// See through this screen's character's eyes.
    pub const fn eyes_of_my_character(height: f32) -> Self {
        Self::new(Rig::Eyes { height })
    }
    /// Ease onto the target over about this long.
    #[must_use]
    pub const fn damping(mut self, damping: Seconds) -> Self {
        self.damping = damping;
        self
    }
    /// Set the vertical field of view, in degrees.
    #[must_use]
    pub const fn fov(mut self, degrees: f32) -> Self {
        self.fov = degrees;
        self
    }

    pub(crate) fn settle(&mut self, target: Option<crate::Pose3d>, dt: f32) -> [[f32; 3]; 2] {
        let wish = match (self.rig, target) {
            (Rig::Fixed { eye, target }, _) => Some([eye, target]),
            (_, None) => self.shown,
            (Rig::Follow { offset }, Some(pose)) => Some([
                std::array::from_fn(|axis| pose.position[axis] + offset[axis]),
                pose.position,
            ]),
            (Rig::Behind { distance, height }, Some(pose)) => {
                let forward = pose.rotation.forward();
                let forward = [forward.x.float(), 0.0, forward.z.float()];
                let mut eye: [f32; 3] =
                    std::array::from_fn(|axis| pose.position[axis] - forward[axis] * distance);
                eye[1] += height;
                Some([eye, pose.position])
            }
            (Rig::Eyes { height }, Some(pose)) => {
                let forward = pose.rotation.forward();
                let mut eye = pose.position;
                eye[1] += height;
                Some([
                    eye,
                    [
                        eye[0] + forward.x.float(),
                        eye[1] + forward.y.float(),
                        eye[2] + forward.z.float(),
                    ],
                ])
            }
        }
        .unwrap_or([[0.0, 3.0, 8.0], [0.0, 1.0, 0.0]]);
        let damping = self.damping.num().float();
        let shown = match self.shown {
            Some(from) if damping > 0.0 => {
                let ease = 1.0 - (-dt / damping).exp();
                std::array::from_fn(|end| {
                    std::array::from_fn(|axis| {
                        from[end][axis] + (wish[end][axis] - from[end][axis]) * ease
                    })
                })
            }
            _ => wish,
        };
        self.shown = Some(shown);
        shown
    }
}
