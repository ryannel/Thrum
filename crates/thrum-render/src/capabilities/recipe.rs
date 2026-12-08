//! Generation-level recipe admission. Display facts stay with the platform.

/// Prepared hardware recipe. Portable remains the default until measured promotion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Recipe {
    /// Ordinary stored wgpu attachments.
    Portable,
    /// Graph-qualified transient attachments on unified-memory Metal.
    AppleTile,
}

/// A diagnostic request could not be admitted before preparation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecipeError {
    /// Expected `portable` or `apple-tile`.
    InvalidOverride,
    /// Required backend, unified memory or transient storage support is absent/unknown.
    UnsupportedAppleTile,
}

impl std::fmt::Display for RecipeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidOverride => {
                f.write_str("Expected the portable or apple-tile hardware recipe")
            }
            Self::UnsupportedAppleTile => f.write_str(
                "The apple-tile recipe requires Metal, unified memory and transient storage",
            ),
        }
    }
}

impl std::error::Error for RecipeError {}

pub(super) fn resolve_with_preference(
    backend: wgpu::Backend,
    unified: Option<bool>,
    transient: Option<bool>,
    requested: Option<&str>,
    preferred: Option<Recipe>,
) -> (Result<Recipe, RecipeError>, Option<RecipeError>) {
    let apple_tile_admitted =
        backend == wgpu::Backend::Metal && unified == Some(true) && transient == Some(true);
    match requested {
        Some("portable") => (Ok(Recipe::Portable), None),
        Some("apple-tile") if apple_tile_admitted => (Ok(Recipe::AppleTile), None),
        Some("apple-tile") => (Err(RecipeError::UnsupportedAppleTile), None),
        Some(_) => (Err(RecipeError::InvalidOverride), None),
        None => match preferred {
            Some(Recipe::AppleTile) if apple_tile_admitted => (Ok(Recipe::AppleTile), None),
            Some(Recipe::AppleTile) => (
                Ok(Recipe::Portable),
                Some(RecipeError::UnsupportedAppleTile),
            ),
            None | Some(Recipe::Portable) => (Ok(Recipe::Portable), None),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipe_requires_known_backend_facts_and_explicit_request() {
        for backend in [
            wgpu::Backend::Metal,
            wgpu::Backend::BrowserWebGpu,
            wgpu::Backend::Vulkan,
        ] {
            for unified in [None, Some(false), Some(true)] {
                for transient in [None, Some(false), Some(true)] {
                    let apple_ok = backend == wgpu::Backend::Metal
                        && unified == Some(true)
                        && transient == Some(true);
                    assert_eq!(
                        resolve_with_preference(backend, unified, transient, None, None),
                        (Ok(Recipe::Portable), None)
                    );
                    assert_eq!(
                        resolve_with_preference(
                            backend,
                            unified,
                            transient,
                            None,
                            Some(Recipe::Portable)
                        ),
                        (Ok(Recipe::Portable), None)
                    );
                    let expected_preferred = if apple_ok {
                        (Ok(Recipe::AppleTile), None)
                    } else {
                        (
                            Ok(Recipe::Portable),
                            Some(RecipeError::UnsupportedAppleTile),
                        )
                    };
                    assert_eq!(
                        resolve_with_preference(
                            backend,
                            unified,
                            transient,
                            None,
                            Some(Recipe::AppleTile)
                        ),
                        expected_preferred
                    );
                    for preferred in [None, Some(Recipe::Portable), Some(Recipe::AppleTile)] {
                        assert_eq!(
                            resolve_with_preference(
                                backend,
                                unified,
                                transient,
                                Some("portable"),
                                preferred
                            ),
                            (Ok(Recipe::Portable), None)
                        );
                        let expected_named = if apple_ok {
                            Ok(Recipe::AppleTile)
                        } else {
                            Err(RecipeError::UnsupportedAppleTile)
                        };
                        assert_eq!(
                            resolve_with_preference(
                                backend,
                                unified,
                                transient,
                                Some("apple-tile"),
                                preferred
                            ),
                            (expected_named, None)
                        );
                        assert_eq!(
                            resolve_with_preference(
                                backend,
                                unified,
                                transient,
                                Some("invalid"),
                                preferred
                            ),
                            (Err(RecipeError::InvalidOverride), None)
                        );
                    }
                }
            }
        }
    }
}
