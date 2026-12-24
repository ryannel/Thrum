//! State that the world and the scene source of one hosted game both use.

#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex};

// The browser's world and scene source share state on the page thread.
#[cfg(target_arch = "wasm32")]
type SceneCell<T> = std::rc::Rc<RefCell<T>>;
#[cfg(not(target_arch = "wasm32"))]
type SceneCell<T> = Arc<Mutex<T>>;

pub(in crate::game::play) struct SceneState<T>(SceneCell<T>);

impl<T> SceneState<T> {
    pub(in crate::game::play) fn new(value: T) -> Self {
        Self(SceneCell::new(value.into()))
    }

    pub(super) fn borrow_mut(&self) -> impl std::ops::DerefMut<Target = T> + '_ {
        #[cfg(target_arch = "wasm32")]
        {
            self.0.borrow_mut()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.0.lock().expect("SDK scene state")
        }
    }
}

impl<T> Clone for SceneState<T> {
    fn clone(&self) -> Self {
        Self(SceneCell::clone(&self.0))
    }
}
