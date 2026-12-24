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
    digest: Option<&'static str>,
    pass_digest: Option<&'static str>,
    #[cfg(all(
        feature = "dev",
        feature = "play",
        any(target_os = "macos", target_arch = "wasm32")
    ))]
    pub(super) entry: Option<fn() -> super::Game>,
    packaged_pass: Option<&'static str>,
    build: (
        Option<&'static str>,
        Option<&'static str>,
        &'static str,
        Option<&'static str>,
    ),
}

impl RulesModule {
    /// Construct the declaration emitted by [`crate::rules_module!`].
    ///
    /// ```
    /// let _module = thrum::RulesModule::declared(module_path!(), "crate::rules", None, None, (None, None, "example", None));
    /// ```
    #[doc(hidden)]
    pub const fn declared(
        caller: &'static str,
        path: &'static str,
        digest: Option<&'static str>,
        packaged_pass: Option<&'static str>,
        build: (
            Option<&'static str>,
            Option<&'static str>,
            &'static str,
            Option<&'static str>,
        ),
    ) -> Self {
        Self {
            caller,
            path,
            defining_crate: None,
            digest,
            pass_digest: digest,
            #[cfg(all(
                feature = "dev",
                feature = "play",
                any(target_os = "macos", target_arch = "wasm32")
            ))]
            entry: None,
            packaged_pass,
            build,
        }
    }

    /// Construct a dependency declaration after resolving its library target.
    ///
    /// ```
    /// let _module = thrum::RulesModule::dependency("combat", ("arena_rules", None), None, (None, None, "example", None));
    /// ```
    #[doc(hidden)]
    pub const fn dependency(
        path: &'static str,
        (defining_crate, digest): (&'static str, Option<&'static str>),
        packaged_pass: Option<&'static str>,
        build: (
            Option<&'static str>,
            Option<&'static str>,
            &'static str,
            Option<&'static str>,
        ),
    ) -> Self {
        Self {
            caller: "",
            path,
            defining_crate: Some(defining_crate),
            digest,
            pass_digest: digest,
            #[cfg(all(
                feature = "dev",
                feature = "play",
                any(target_os = "macos", target_arch = "wasm32")
            ))]
            entry: None,
            packaged_pass,
            build,
        }
    }

    /// Attach the canonical token digest emitted alongside the D1 source identity.
    ///
    /// ```
    /// let module = thrum::RulesModule::declared(module_path!(), "crate::rules", None, None, (None, None, "example", None));
    /// let _declaration = module.__with_pass_digest(None,None);
    /// ```
    #[doc(hidden)]
    #[must_use]
    pub const fn __with_pass_digest(
        mut self,
        digest: Option<&'static str>,
        entry: Option<fn() -> super::Game>,
    ) -> Self {
        #[cfg(all(
            feature = "dev",
            feature = "play",
            any(target_os = "macos", target_arch = "wasm32")
        ))]
        {
            self.entry = entry;
        }
        #[cfg(not(all(
            feature = "dev",
            feature = "play",
            any(target_os = "macos", target_arch = "wasm32")
        )))]
        let _ = entry;
        self.pass_digest = digest;
        self
    }

    pub(super) const fn pass_digest(self) -> Option<&'static str> {
        self.pass_digest
    }

    pub(super) const fn path(self) -> &'static str {
        self.path
    }

    pub(super) const fn digest(self) -> Option<&'static str> {
        self.digest
    }

    pub(super) const fn packaged_pass(self) -> Option<&'static str> {
        self.packaged_pass
    }

    pub(super) const fn assets(self) -> Option<&'static str> {
        self.build.0
    }

    pub(super) const fn content(self) -> Option<&'static str> {
        self.build.1
    }

    pub(super) const fn package(self) -> &'static str {
        self.build.2
    }

    pub(super) const fn store(self) -> Option<&'static str> {
        self.build.3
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
        let module = crate::names::as_reached(module);
        let object = format!("{route} {name}, declared rules module {path}");
        if !named {
            return Err(Error::refused(
                "T0207",
                object,
                "a function pointer or closure has no named rules-module identity",
                "Register the function by name.",
            ));
        }
        // The rigid-body steps are rules of the SDK's own, admitted by name.
        if crate::physics::is_step(name) {
            return Ok(());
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
    (crate::rules) => {{
        use crate::rules as _;
        let (source, tokens, entry) = $crate::__derive::rules_sources!(rules);
        $crate::RulesModule::declared(
            module_path!(),
            "crate::rules",
            source,
            option_env!("THRUM_CHECKED_RULES_DIGEST"),
            (option_env!("THRUM_SDK_CATALOG_JSON"), option_env!("THRUM_SDK_CONTENT_JSON"), match option_env!("CARGO_PKG_NAME") { Some(name) => name, None => "" }, option_env!("THRUM_SDK_STORE")),
        ).__with_pass_digest(tokens,entry)
    }};
    (crate::$($module:ident)::+) => {{
        use crate::$($module)::+ as _;
        $crate::RulesModule::declared(module_path!(), stringify!(crate::$($module)::+), None, None, (None, None, match option_env!("CARGO_PKG_NAME") { Some(name) => name, None => "" }, option_env!("THRUM_SDK_STORE")))
    }};
    ($dependency:ident) => {{
        use ::$dependency as _;
        let (name, (source,tokens,entry)) = $crate::__derive::rules_dependency!($dependency);
        $crate::RulesModule::dependency(
            stringify!($dependency),
            (name,source),
            option_env!("THRUM_CHECKED_RULES_DIGEST"),
            (option_env!("THRUM_SDK_CATALOG_JSON"), option_env!("THRUM_SDK_CONTENT_JSON"), match option_env!("CARGO_PKG_NAME") { Some(name) => name, None => "" }, option_env!("THRUM_SDK_STORE")),
        ).__with_pass_digest(tokens,entry)
    }};
}
