//! The 3D half of a renderer, which a program that only draws 2D scenes is built without.
//!
//! The export of a 2D game passes `--cfg thrum_flat`. Then no value of [`Solid`] can exist, so
//! every arm that takes one is dead, and the linker leaves out what only those arms reach: the 3D
//! passes, their shaders and what prepares them. An `async` body needs a `#[cfg]` as well, because
//! the compiler keeps the states that it could be resumed in.

/// A boxed part of what draws a 3D scene. In a program for 2D scenes alone it has no value.
#[cfg(not(thrum_flat))]
pub type Solid<T> = Box<T>;

/// A part of what draws a 3D scene, which this program for 2D scenes never has.
#[cfg(thrum_flat)]
#[derive(Debug)]
pub struct Solid<T>(std::convert::Infallible, std::marker::PhantomData<T>);

#[cfg(thrum_flat)]
impl<T> Solid<T> {
    /// Refuse to make one.
    ///
    /// # Panics
    /// Always.
    #[cold]
    pub fn new(_: T) -> Self {
        unreachable!("a program without 3D scenes made one")
    }
}

#[cfg(thrum_flat)]
impl<T> std::ops::Deref for Solid<T> {
    type Target = T;

    fn deref(&self) -> &T {
        match self.0 {}
    }
}

#[cfg(thrum_flat)]
impl<T> std::ops::DerefMut for Solid<T> {
    fn deref_mut(&mut self) -> &mut T {
        match self.0 {}
    }
}
