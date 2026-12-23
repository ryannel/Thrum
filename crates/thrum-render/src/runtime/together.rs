//! Compile the pipelines of one preparation side by side.
//!
//! Metal compiles one pipeline for each thread that waits for one, and a preparation creates its
//! pipelines one after another on a single thread. Inside a [`CompileTogether`] scope each is
//! compiled by a worker instead, so a scene with sixty pipelines is ready in about the time its
//! slowest one takes. Every pipeline is finished when the scope ends, so no frame waits for one.

use crate::error::RenderError;

/// While this is held, the pipelines its thread creates compile side by side. It takes the pinned
/// Metal backend; with the released one, or where the backend compiles on its own as a browser
/// does, it does nothing.
#[must_use = "pipelines compile side by side only while this is held"]
#[derive(Debug)]
pub struct CompileTogether {
    #[cfg(all(feature = "pinned-metal", any(target_os = "macos", target_os = "ios")))]
    scope: wgpu_hal::metal::CompileTogether,
}

impl CompileTogether {
    /// Open a scope on the calling thread.
    pub fn begin() -> Self {
        Self {
            #[cfg(all(feature = "pinned-metal", any(target_os = "macos", target_os = "ios")))]
            scope: wgpu_hal::metal::CompileTogether::begin(),
        }
    }

    /// Wait for the scope's pipelines.
    ///
    /// # Errors
    /// Names each pipeline the driver could not build. Drawing with one of them panics.
    #[cfg(all(feature = "pinned-metal", any(target_os = "macos", target_os = "ios")))]
    pub fn finish(self) -> Result<(), RenderError> {
        let failures = self.scope.finish();
        if failures.is_empty() {
            return Ok(());
        }
        let description = failures
            .iter()
            .map(|failure| {
                let label = failure.label.as_deref();
                let label = label.unwrap_or("a pipeline with no label");
                format!("{label}: {}", failure.message)
            })
            .collect::<Vec<_>>()
            .join("\n");
        Err(RenderError::Gpu(wgpu::Error::Internal {
            source: description.clone().into(),
            description,
        }))
    }

    /// Nothing was started side by side, so there is nothing to wait for.
    ///
    /// # Errors
    /// None: the device reports a pipeline that fails here where it is made.
    #[cfg(not(all(feature = "pinned-metal", any(target_os = "macos", target_os = "ios"))))]
    #[expect(
        clippy::unnecessary_wraps,
        clippy::unused_self,
        reason = "the pinned Metal backend waits here and may report a failure"
    )]
    pub fn finish(self) -> Result<(), RenderError> {
        Ok(())
    }
}

/// Run `prepare` in a [`CompileTogether`] scope.
///
/// # Errors
/// Returns `prepare`'s error, or else the pipelines the driver could not build.
pub fn compile_together<T, E: From<RenderError>>(
    prepare: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    let scope = CompileTogether::begin();
    let prepared = prepare();
    let compiled = scope.finish();
    let prepared = prepared?;
    compiled?;
    Ok(prepared)
}
