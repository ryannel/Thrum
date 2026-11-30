use crate::{Error, Result};

/// The module whose named functions a checked game may register.
///
/// ```standalone_crate
/// use thrum::{Game, Scene, rules_module};
/// mod rules { pub fn step() {} }
/// fn main() {
/// let _game = Game::new("Checked").add(rules_module!(crate::rules))
///     .scene(|scene: &mut Scene| scene.rules(rules::step));
/// }
/// ```
#[derive(Clone, Copy)]
pub struct RulesModule {
    caller: &'static str,
    path: &'static str,
    defining_crate: Option<&'static str>,
}

impl RulesModule {
    /// Construct the declaration emitted by [`crate::rules_module!`].
    ///
    /// ```
    /// let _module = thrum::RulesModule::declared(module_path!(), "crate::rules");
    /// ```
    #[doc(hidden)]
    pub const fn declared(caller: &'static str, path: &'static str) -> Self {
        Self {
            caller,
            path,
            defining_crate: None,
        }
    }

    /// Construct a dependency declaration after resolving its library target.
    ///
    /// ```
    /// let _module = thrum::RulesModule::dependency("combat", "arena_rules");
    /// ```
    #[doc(hidden)]
    pub const fn dependency(path: &'static str, defining_crate: &'static str) -> Self {
        Self {
            caller: "",
            path,
            defining_crate: Some(defining_crate),
        }
    }

    pub(super) const fn path(self) -> &'static str {
        self.path
    }

    pub(crate) fn check(self, name: &str, named: bool, route: &str) -> Result {
        let path: String = self.path.chars().filter(|c| !c.is_whitespace()).collect();
        let root = self.caller.split("::").next().unwrap_or(self.caller);
        let module = if let Some(defining_crate) = self.defining_crate {
            defining_crate.to_owned()
        } else if let Some(path) = path.strip_prefix("crate::") {
            format!("{root}::{path}")
        } else {
            path.trim_start_matches("::").to_owned()
        };
        let object = format!("{route} {name}, declared rules module {path}");
        if !named {
            return Err(Error::refused(
                "T0207",
                object,
                "a function pointer or closure has no named rules-module identity",
                "Register the function by name.",
            ));
        }
        if name
            .strip_prefix(&module)
            .is_none_or(|suffix| !suffix.starts_with("::"))
        {
            return Err(Error::refused(
                "T0208",
                object,
                "the function is defined outside the declared rules module",
                "Define the function in the declared rules module and register it by name.",
            ));
        }
        Ok(())
    }
}

/// Declare the rules module of a checked game at its entry point.
///
/// ```standalone_crate
/// mod rules { pub fn advance() {} }
/// fn main() {
/// let _game = thrum::Game::new("Rockfall").add(thrum::rules_module!(crate::rules))
///     .scene(|scene: &mut thrum::Scene| scene.rules(rules::advance));
/// }
/// ```
#[macro_export]
#[expect(
    clippy::crate_in_macro_def,
    reason = "a local rules module belongs to the game invoking the macro"
)]
macro_rules! rules_module {
    (crate::$($module:ident)::+) => {{
        use crate::$($module)::+ as _;
        $crate::RulesModule::declared(module_path!(), stringify!(crate::$($module)::+))
    }};
    ($dependency:ident) => {{
        use ::$dependency as _;
        $crate::RulesModule::dependency(
            stringify!($dependency),
            $crate::__derive::rules_dependency!($dependency),
        )
    }};
}
