//! A dev candidate uses the same source selection and isolated rules pass
//! as check. The new library or wasm module supplies the declaration and
//! startup check itself, so there is no second compilation of the game.
use super::{Cargo, CheckedBy, Result, check};
use crate::stages;
use serde_json::Value;
use std::{path::Path, thread, time::Instant};

pub(crate) fn pass(cargo: &Cargo<'_>, output: &Path) -> Result<Value> {
    check::Selection::read(cargo, output)?.verified()
}

pub(crate) fn dev_inputs(cargo: &Cargo<'_>, build: &mut std::process::Command, code: Option<&str>) {
    build
        .env_remove("THRUM_CHECKED_RULES_DIGEST")
        .env_remove("THRUM_SDK_CONTENT_JSON")
        .env_remove("THRUM_DEV_GAME_CODE")
        .env("THRUM_DEV_GAME_ENTRY", cargo.directory);
    if let Some(key) = code {
        build.env("THRUM_DEV_GAME_CODE", key);
    }
}

pub(crate) fn units(messages: &[Value]) -> Vec<String> {
    messages
        .iter()
        .filter(|item| item["reason"] == "compiler-artifact" && item["fresh"] == false)
        .filter_map(|item| item["target"]["name"].as_str().map(str::to_owned))
        .collect()
}

pub(crate) struct Candidate<T> {
    pub(crate) built: T,
    pub(crate) pass: Value,
    pub(crate) compile_ms: f64,
    pub(crate) check_ms: f64,
    /// What ran Clippy on the rules, if they needed it.
    pub(crate) checked_by: Option<CheckedBy>,
}

impl<T> Candidate<T> {
    /// Only a live, accepted candidate may issue a normal startup receipt.
    pub(crate) fn accepted(&self, cargo: &Cargo<'_>) -> Result<()> {
        check::publish(cargo, self.pass["digest"].as_str().expect("checked digest"))
    }
}

fn ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

/// A prebuild can end immediately after the game library is built. In
/// that case finish isolation first. Otherwise, when there is room, use
/// the same concurrent compilation and verification as for a live save.
pub(crate) fn start<T>(
    cargo: &Cargo<'_>,
    output: &Path,
    compile: impl FnOnce() -> Result<T>,
    preflight: impl FnOnce(&T, &Value) -> Result<()>,
) -> Result<T> {
    if cargo.launch_jobs.is_some() {
        let candidate = build(cargo, output, compile)?;
        preflight(&candidate.built, &candidate.pass)?;
        candidate.accepted(cargo)?;
        return Ok(candidate.built);
    }
    let selection = check::Selection::read(cargo, output)?;
    let pass = selection.candidate();
    stages::time("rules_ms", || selection.isolate(cargo, output))?;
    let built = stages::time("compile_ms", compile)?;
    verify(cargo, output, &pass)?;
    preflight(&built, &pass)?;
    check::publish(cargo, pass["digest"].as_str().expect("checked digest"))?;
    Ok(built)
}

/// Clippy, the host probe and the browser build use different Cargo
/// directories. Only compile concurrently. Run the probe and publish the
/// startup receipt after isolation, both builds and source verification.
pub(crate) fn start_web<T>(
    cargo: &Cargo<'_>,
    output: &Path,
    inputs: &super::package::Inputs,
    compile: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let candidate = build(cargo, output, || {
        thread::scope(|scope| {
            let host = scope.spawn(|| {
                super::build_probe(cargo, output, Some(inputs)).map_err(|why| why.to_string())
            });
            let browser = compile();
            let probe = host
                .join()
                .map_err(|_| "the host build did not complete")??;
            Ok((probe, browser?))
        })
    })?;
    let notes = super::validate_probe(
        cargo,
        &candidate.built.0,
        super::text(&candidate.pass, "module")?,
        super::text(&candidate.pass, "digest")?,
    )?;
    super::tell(&notes);
    candidate.accepted(cargo)?;
    Ok(candidate.built.1)
}

pub(crate) fn build<T>(
    cargo: &Cargo<'_>,
    output: &Path,
    compile: impl FnOnce() -> Result<T>,
) -> Result<Candidate<T>> {
    let started = Instant::now();
    let selection = check::Selection::read(cargo, output)?;
    let pass = selection.candidate();
    let (built, compile_ms, check_ms, checked_by) = thread::scope(|scope| -> Result<_> {
        let isolated = scope.spawn(move || {
            let checked_by = stages::time("rules_ms", || selection.isolate(cargo, output))
                .map_err(|why| why.to_string())?;
            Ok::<_, String>((ms(started), checked_by))
        });
        let start = Instant::now();
        let built = stages::time("compile_ms", compile);
        let compile_ms = ms(start);
        let (check_ms, checked_by) = isolated
            .join()
            .map_err(|_| "the rules check did not complete")??;
        Ok((built?, compile_ms, check_ms, checked_by))
    })?;
    verify(cargo, output, &pass)?;
    Ok(Candidate {
        built,
        pass,
        compile_ms,
        check_ms,
        checked_by,
    })
}

fn verify(cargo: &Cargo<'_>, output: &Path, pass: &Value) -> Result<()> {
    let graph = crate::metadata::matched_locked(cargo.directory, cargo.legacy)?;
    // A user can save again while either child is running. Never promote
    // a program against a graph or lifted source different from its proof.
    if (!std::ptr::eq(graph.as_ref(), cargo.metadata)
        && graph["resolve"] != cargo.metadata["resolve"])
        || check::Selection::read(cargo, output)?.verified()? != *pass
    {
        return Err(
            "the game's rules, art or Cargo inputs changed while building. Save again to reload."
                .into(),
        );
    }
    Ok(())
}
