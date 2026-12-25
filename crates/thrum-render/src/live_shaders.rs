//! The engine's own shaders, reloaded in a running program.
//!
//! Present only with the `live-shaders` feature, which `./dev scene` and a game's development
//! build select. An ordinary build has none of it: [`RenderPipeline`](crate::runtime::RenderPipeline)
//! is then wgpu's own type.
//!
//! The program embeds its shaders, joined from many files. This module keeps, for each shader made
//! by [`DeviceSite`], the text it was made from, and for each pipeline the descriptor. When a
//! `.wgsl` file under the engine's `crates` or `examples` is saved, [`reload`] carries the change
//! into the joined texts that hold it, compiles those beside the running frames, and creates again
//! only the pipelines that use them. The next frame of any host installs the whole set at once, so
//! the world, the camera, the controls and every texture stay as they are. A shader or pipeline
//! that is refused installs nothing, and the picture stays as it was.
//!
//! Some shaders make a table once, when the scene is prepared, so new pipelines would never run.
//! Some pipelines take their layout from their shaders, so their bind groups fit no other pipeline.
//! For both, [`Reloaded::remake`] says when the platform has to replace the graphics device, which
//! makes everything again from the saved text while the world carries on.
//!
//! [`try_edits`] uses the same place for trials: find-and-replace edits that are applied to every
//! joined text from launch. `scripts/paired_timing.py` times them.

mod recipe;

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    fmt,
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError, Weak,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

use recipe::{Made, Recipe, Shader};

pub use crate::live_pipeline::Live;
use crate::{
    joined_text::{self as text, Carried, Edit, Files},
    live_pipeline::{IDLE_FRAMES, Usage, Versions, next_frame, this_frame},
    runtime::{DeviceSite, PipelineInput},
};

/// A host that draws only on request draws this many frames before [`reload`], which tells the
/// passes that run every frame from those that ran once by when each last ran.
pub const FRAMES_BEFORE_RELOAD: u64 = IDLE_FRAMES + 1;

/// Threads that compile at once, so the frames being drawn keep some of the processor.
const MOST_WORKERS: usize = 6;

/// Pipelines wait for the next frame.
static WAITING: AtomicBool = AtomicBool::new(false);
/// Installed pipelines have not yet shown that they still run.
static INSTALLED: AtomicBool = AtomicBool::new(false);
/// A pass that ran only while the scene was prepared has a new shader.
static REMAKE: AtomicBool = AtomicBool::new(false);

/// Run on each thread that is about to compile.
static HOOK: OnceLock<fn()> = OnceLock::new();

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Mutex::default);

/// One saved file and the text the running shaders hold. [`Registry::built`] has the file as it was
/// when the program started, which is what it was built from.
struct Source {
    path: PathBuf,
    /// The path from the checkout, as messages give it.
    name: String,
    stamp: Option<(SystemTime, u64)>,
    /// The file as last read.
    saved: String,
    /// The last look found no file, or not one of text.
    unreadable: bool,
    /// The program reads and reloads it by itself.
    own: bool,
    /// Saved after the program was built and before it first read the file, so the text that the
    /// program was built from is not known.
    late: bool,
    /// The last save that compiled.
    good: String,
}

/// A shader and the text it was made from.
type Version = (Arc<str>, PipelineInput<wgpu::ShaderModule>);

/// One shader the program made, in its newest version.
struct Module {
    site: DeviceSite,
    label: String,
    built: Arc<str>,
    /// The files it was joined from, by their places in [`Registry::sources`].
    files: Vec<usize>,
    made: Mutex<Version>,
    /// A pipeline was made with it, so it is idle once none is left.
    used: AtomicBool,
}

impl Module {
    fn newest(&self) -> wgpu::ShaderModule {
        wgpu::ShaderModule::clone(&lock(&self.made).1)
    }

    fn text(&self) -> Arc<str> {
        Arc::clone(&lock(&self.made).0)
    }
}

/// The program's own handle to a pipeline.
enum Owner {
    Render(Weak<Versions<wgpu::RenderPipeline>>),
    Compute(Weak<Versions<wgpu::ComputePipeline>>),
}

impl Owner {
    fn lives(&self) -> bool {
        match self {
            Self::Render(owner) => owner.strong_count() != 0,
            Self::Compute(owner) => owner.strong_count() != 0,
        }
    }

    fn install(&self, made: Made) {
        match (self, made) {
            (Self::Render(owner), Made::Render(pipeline)) => {
                if let Some(owner) = owner.upgrade() {
                    owner.publish(pipeline);
                }
            }
            (Self::Compute(owner), Made::Compute(pipeline)) => {
                if let Some(owner) = owner.upgrade() {
                    owner.publish(pipeline);
                }
            }
            _ => unreachable!("a recipe makes its owner's kind of pipeline"),
        }
    }
}

struct Pipeline {
    site: DeviceSite,
    recipe: Recipe,
    owner: Owner,
    usage: Arc<Usage>,
}

/// New versions of pipelines, for the next frame to install.
type Waiting = Vec<(Arc<Pipeline>, Made)>;

#[derive(Default)]
struct Registry {
    /// Whether shaders and pipelines are kept for later saves.
    watching: bool,
    sources: Vec<Source>,
    /// The sources as the program was built from them.
    built: Files,
    /// [`try_edits`] was asked, even with none.
    trial: bool,
    /// The edits, and how many shaders each changed.
    edits: Vec<(Edit, usize)>,
    modules: HashMap<wgpu::ShaderModule, Arc<Module>>,
    pipelines: Vec<Arc<Pipeline>>,
    waiting: Waiting,
    /// Pipelines that were just installed, and the frame before the first that could use them.
    installed: Vec<(Arc<Pipeline>, u64)>,
    /// The newest save was refused and is still what the files hold.
    refused: Option<ReloadError>,
    /// The newest save that compiled, until [`report`] takes it.
    unreported: Option<Reloaded>,
}

/// What a save changed in the running program.
#[derive(Clone, Debug, Default)]
pub struct Reloaded {
    /// The saved files, by their paths from the checkout.
    pub files: Vec<String>,
    /// Shaders compiled again.
    pub shaders: usize,
    /// The files hold what the picture already shows, as when a refused edit is taken back.
    pub unchanged: bool,
    /// Pipelines created again. The next frame uses them, unless `remake` names any.
    pub pipelines: usize,
    /// Pipelines that only a new graphics device can bring up to the save: passes that ran when the
    /// scene was prepared, and pipelines that made their own bind group layouts. The picture keeps
    /// the old shaders until the platform replaces the device, as [`take_remake`] asks.
    pub remake: Vec<String>,
    /// Reading the files and joining their text into the shaders.
    pub join: Duration,
    /// Compiling and checking the shaders.
    pub compile: Duration,
    /// Creating the pipelines.
    pub create: Duration,
}

impl fmt::Display for Reloaded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.files.join(", "))?;
        if self.unchanged {
            return f.write_str("the running shaders already hold this text");
        }
        if self.shaders == 0 {
            return f.write_str("no running shader holds the changed lines");
        }
        write!(
            f,
            "{} shaders joined in {:.0} ms and checked in {:.0} ms, {} pipelines made in {:.0} ms",
            self.shaders,
            self.join.as_secs_f64() * 1e3,
            self.compile.as_secs_f64() * 1e3,
            self.pipelines,
            self.create.as_secs_f64() * 1e3
        )?;
        if !self.remake.is_empty() {
            write!(
                f,
                "; replacing the graphics device to make {} again",
                self.remake.join(", ")
            )?;
        }
        Ok(())
    }
}

/// Why a save was refused. The picture keeps the last shaders that compiled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReloadError {
    /// A shader does not compile.
    Shader {
        /// The file, by its path from the checkout, and the line and column from one.
        place: Option<(String, usize, usize)>,
        /// The shader that holds the file.
        shader: String,
        /// The compiler's message.
        message: String,
    },
    /// A saved file is gone, or is not text.
    Unreadable {
        /// The file, by its path from the checkout.
        file: String,
        /// The system's message.
        message: String,
    },
    /// The program changes these lines while joining them, so only a new build can use the edit.
    Rewritten {
        /// The file, by its path from the checkout.
        file: String,
        /// The line, from one.
        line: usize,
        /// The shader that holds the file.
        shader: String,
    },
    /// The shaders compile, but a pipeline or its bindings do not accept them.
    Pipeline {
        /// The saved files, by their paths from the checkout.
        files: Vec<String>,
        /// The pipeline's label.
        pipeline: String,
        /// The graphics interface's message.
        message: String,
    },
}

impl ReloadError {
    /// The file, line and column at fault, where the error has one.
    #[must_use]
    pub fn place(&self) -> Option<(&str, usize, usize)> {
        match self {
            Self::Shader { place, .. } => place
                .as_ref()
                .map(|(file, line, column)| (file.as_str(), *line, *column)),
            Self::Unreadable { file, .. } => Some((file, 1, 1)),
            Self::Rewritten { file, line, .. } => Some((file, *line, 1)),
            Self::Pipeline { files, .. } => files.first().map(|file| (file.as_str(), 1, 1)),
        }
    }
}

impl fmt::Display for ReloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shader {
                place: Some((file, line, column)),
                shader,
                message,
            } => write!(f, "{file}:{line}:{column}: {message} (in `{shader}`)"),
            Self::Shader {
                place: None,
                shader,
                message,
            } => write!(f, "`{shader}`: {message}"),
            Self::Unreadable { file, message } => {
                write!(f, "{file}:1:1: cannot read the file: {message}")
            }
            Self::Rewritten { file, line, shader } => write!(
                f,
                "{file}:{line}:1: the program changes this line while it joins `{shader}`, or was built from another \
                 copy of the file; build and start it again to use this edit"
            ),
            Self::Pipeline {
                files,
                pipeline,
                message,
            } => write!(
                f,
                "{}:1:1: the pipeline `{pipeline}` does not accept the new shader: {message}",
                files.join(", ")
            ),
        }
    }
}

impl std::error::Error for ReloadError {}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn registry() -> MutexGuard<'static, Registry> {
    lock(&REGISTRY)
}

/// Follow the engine's shader files from here on. The first call reads them, and takes what it reads
/// for the text that the program was built from: make it as the program starts, and in any case
/// before the first shader is made. Returns the files, or none when the program runs away from its
/// checkout or [tries edits](try_edits), which are timed as they were at launch. `own` names files
/// that the program reads and reloads by itself, such as its material hook.
pub fn watch(own: &[PathBuf]) -> Vec<PathBuf> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent();
    crates
        .and_then(Path::parent)
        .map_or_else(Vec::new, |checkout| watch_checkout(checkout, own))
}

/// As [`watch`], for the shaders of another checkout.
pub fn watch_checkout(checkout: &Path, own: &[PathBuf]) -> Vec<PathBuf> {
    let mut registry = registry();
    if !registry.watching && !registry.trial {
        registry.sources = sources(checkout);
        let built = registry.sources.iter().map(|source| source.saved.clone());
        registry.built = Files::new(built.collect());
        registry.watching = !registry.sources.is_empty();
    }
    let own: Vec<_> = own.iter().flat_map(std::fs::canonicalize).collect();
    if !own.is_empty() {
        for source in &mut registry.sources {
            source.own |= std::fs::canonicalize(&source.path).is_ok_and(|at| own.contains(&at));
        }
    }
    let followed = registry.sources.iter().filter(|source| !source.own);
    followed.map(|source| source.path.clone()).collect()
}

/// What the program last read from one of the files that [`watch`] returned. A file that holds
/// anything else was saved since.
#[must_use]
pub fn last_read(path: &Path) -> Option<String> {
    let registry = registry();
    let source = registry.sources.iter().find(|source| source.path == path);
    source.map(|source| source.saved.clone())
}

/// Every shader file of the checkout's crates and examples, as it is now.
fn sources(checkout: &Path) -> Vec<Source> {
    let program = std::env::current_exe().and_then(std::fs::metadata);
    let built = program.and_then(|program| program.modified()).ok();
    let mut found = Vec::new();
    let mut folders = vec![checkout.join("crates"), checkout.join("examples")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                if !["tests", "assets", "target", "web"]
                    .iter()
                    .any(|name| path.ends_with(name))
                {
                    folders.push(path);
                }
                continue;
            }
            // Before the text, so that a save between the two is seen as one.
            let stamp = stamp(&path);
            if path.extension().is_some_and(|kind| kind == "wgsl")
                && let Ok(text) = std::fs::read_to_string(&path)
            {
                found.push(Source {
                    name: path
                        .strip_prefix(checkout)
                        .unwrap_or(&path)
                        .display()
                        .to_string(),
                    stamp,
                    saved: text.clone(),
                    unreadable: false,
                    own: false,
                    late: stamp.is_some_and(|(saved, _)| built.is_some_and(|built| saved > built)),
                    good: text,
                    path,
                });
            }
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

impl Registry {
    /// The text of a shader with a trial's edits.
    fn edit(&mut self, built: &str) -> String {
        let mut text = built.to_owned();
        for (edit, shaders) in &mut self.edits {
            if let Some(next) = text::exchange(&text, edit) {
                text = next;
                *shaders += 1;
            }
        }
        text
    }

    /// The text of a shader made from `files`, with the last saves that compiled.
    fn current<'a>(&self, built: &'a str, files: &[usize]) -> Cow<'a, str> {
        let mut text = Cow::Borrowed(built);
        for &file in files {
            let good = &self.sources[file].good;
            if let Carried::Placed(next) = self.built.carry(file, files, &text, good) {
                text = next.into();
            }
        }
        text
    }

    /// Say which of the files hold a save that the picture cannot show, once each.
    #[expect(
        clippy::print_stderr,
        reason = "the person who saved the file has no other sign that the save is not shown"
    )]
    fn tell_late(&mut self, files: &[usize]) {
        for &file in files {
            let source = &mut self.sources[file];
            if std::mem::take(&mut source.late) && !source.own {
                eprintln!(
                    "{}: saved after this program was built and before it started; build and start it again to see \
                     that save",
                    source.name
                );
            }
        }
    }

    /// Read the files that changed, and name those that hold other text than they did. An error for
    /// one that can no longer be read is given once.
    fn read(&mut self) -> (Vec<String>, Option<ReloadError>) {
        let mut changed = Vec::new();
        let mut unreadable = None;
        for source in self.sources.iter_mut().filter(|source| !source.own) {
            let stamp = stamp(&source.path);
            if stamp == source.stamp {
                continue;
            }
            source.stamp = stamp;
            match std::fs::read_to_string(&source.path) {
                Ok(text) => {
                    // A file that is back clears the error, whatever it holds.
                    if std::mem::take(&mut source.unreadable) || text != source.saved {
                        changed.push(source.name.clone());
                    }
                    source.saved = text;
                }
                Err(error) => {
                    source.unreadable = true;
                    unreadable.get_or_insert(ReloadError::Unreadable {
                        file: source.name.clone(),
                        message: error.to_string(),
                    });
                }
            }
        }
        (changed, unreadable)
    }
}

impl Registry {
    /// Take the saves as good, and leave their pipelines for the next frame or a new device.
    fn accept(&mut self, waiting: Waiting, reloaded: &Reloaded) {
        self.refused = None;
        // Only `reload` writes `saved`, and it runs once at a time.
        for source in &mut self.sources {
            source.good.clone_from(&source.saved);
        }
        if reloaded.remake.is_empty() {
            self.waiting.extend(waiting);
            WAITING.store(true, Ordering::Release);
        } else {
            REMAKE.store(true, Ordering::Release);
        }
        self.unreported = Some(reloaded.clone());
    }

    /// Drop the pipelines whose owners are gone, and the shaders that only they used.
    fn forget_idle(&mut self) {
        // One that went and has a namesake was replaced, as on a resize. One that went without was
        // used up while the scene was prepared, and its result may still be drawn.
        let living: HashSet<String> = self
            .pipelines
            .iter()
            .filter(|pipeline| pipeline.owner.lives())
            .map(|pipeline| pipeline.recipe.label.clone())
            .collect();
        self.pipelines.retain(|pipeline| {
            pipeline.owner.lives()
                || (pipeline.usage.ever() && !living.contains(&pipeline.recipe.label))
        });
        let used: HashSet<_> = self
            .pipelines
            .iter()
            .flat_map(|pipeline| pipeline.recipe.shaders())
            .map(Arc::as_ptr)
            .collect();
        self.modules.retain(|_, module| {
            !module.used.load(Ordering::Relaxed) || used.contains(&Arc::as_ptr(module))
        });
    }
}

/// The parts of a trial's edits don't come in pairs, or an edit finds nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnpairedEdits;

impl fmt::Display for UnpairedEdits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "shader edits must be pairs of what to find and what to put there, separated by a NUL",
        )
    }
}

impl std::error::Error for UnpairedEdits {}

/// Apply edits to the whole text of every shader made from here on, to time a trial without
/// building it. `edits` holds what to find, what to put there, and so on, separated by a NUL. The
/// program then follows no files, so that it stays as it was launched.
///
/// # Errors
/// The parts are not pairs.
pub fn try_edits(edits: &str) -> Result<(), UnpairedEdits> {
    let edits = text::edits(edits).ok_or(UnpairedEdits)?;
    let mut registry = registry();
    registry.trial = true;
    registry.edits = edits.into_iter().map(|edit| (edit, 0)).collect();
    Ok(())
}

/// How many shaders each edit of [`try_edits`] changed so far, in order.
///
/// # Errors
/// The first shader that does not compile with the edits.
pub fn edited() -> Result<Vec<usize>, ReloadError> {
    let registry = registry();
    registry.refused.clone().map_or_else(
        || Ok(registry.edits.iter().map(|(_, shaders)| *shaders).collect()),
        Err,
    )
}

/// Make a shader from its current text and keep it for later saves.
pub(crate) fn module(
    site: &DeviceSite,
    desc: wgpu::ShaderModuleDescriptor<'_>,
) -> PipelineInput<wgpu::ShaderModule> {
    let mut registry = registry();
    let wgpu::ShaderSource::Wgsl(built) = &desc.source else {
        drop(registry);
        return site.create_module(desc);
    };
    if !registry.edits.is_empty() {
        let text = registry.edit(built);
        drop(registry);
        return trial_module(site, desc.label, text);
    }
    if !registry.watching {
        drop(registry);
        return site.create_module(desc);
    }
    let files = registry.built.joined_into(built);
    registry.tell_late(&files);
    let mut text = registry.current(built, &files).into_owned();
    loop {
        drop(registry);
        let made = site.create_module(wgpu::ShaderModuleDescriptor {
            label: desc.label,
            source: wgpu::ShaderSource::Wgsl(text.as_str().into()),
        });
        registry = self::registry();
        // A save that was accepted meanwhile did not see this shader.
        let now = registry.current(built, &files);
        if *now != *text {
            text = now.into_owned();
            continue;
        }
        let module = Module {
            site: site.clone(),
            label: desc.label.unwrap_or("unnamed shader").to_owned(),
            built: built.as_ref().into(),
            files,
            made: Mutex::new((text.into(), made.clone())),
            used: AtomicBool::new(false),
        };
        let handle = wgpu::ShaderModule::clone(&made);
        registry.modules.insert(handle, Arc::new(module));
        return made;
    }
}

/// Make an edited shader, and keep the first refusal for [`edited`].
fn trial_module(
    site: &DeviceSite,
    label: Option<&str>,
    text: String,
) -> PipelineInput<wgpu::ShaderModule> {
    let validation = site.push_error_scope(wgpu::ErrorFilter::Validation);
    let made = site.create_module(wgpu::ShaderModuleDescriptor {
        label,
        source: wgpu::ShaderSource::Wgsl(text.into()),
    });
    if let Some(error) = pollster::block_on(validation.pop()) {
        let refusal = ReloadError::Shader {
            place: None,
            shader: label.unwrap_or("unnamed shader").to_owned(),
            message: brief(&error.to_string()),
        };
        registry().refused.get_or_insert(refusal);
    }
    made
}

/// Keep a pipeline that was just made, or make it again if one of its shaders is newer than the
/// owner's handle to it.
fn pipeline<T>(
    site: &DeviceSite,
    made: T,
    recipe: impl FnOnce(&dyn Fn(&wgpu::ShaderModule) -> Shader) -> Recipe,
    owner: impl FnOnce(&Live<T>) -> Owner,
    take: impl FnOnce(Made) -> T,
) -> Live<T> {
    let mut registry = registry();
    if !registry.watching {
        return Live::new(made);
    }
    let stale = std::cell::Cell::new(false);
    let recipe = recipe(&|shader| {
        registry.modules.get(shader).map_or_else(
            || Shader::Fixed(shader.clone()),
            |module| {
                module.used.store(true, Ordering::Relaxed);
                stale.set(stale.get() || module.newest() != *shader);
                Shader::Live(Arc::clone(module))
            },
        )
    });
    let live = Live::new(if stale.get() {
        take(recipe.make(site))
    } else {
        made
    });
    if recipe.shaders().next().is_some() {
        let pipeline = Pipeline {
            site: site.clone(),
            recipe,
            owner: owner(&live),
            usage: live.usage(),
        };
        registry.pipelines.push(Arc::new(pipeline));
    }
    live
}

pub(crate) fn render(
    site: &DeviceSite,
    desc: &wgpu::RenderPipelineDescriptor<'_>,
    made: wgpu::RenderPipeline,
) -> Live<wgpu::RenderPipeline> {
    raster(site, made, |find| Recipe::render(desc, find))
}

pub(crate) fn mesh(
    site: &DeviceSite,
    desc: &wgpu::MeshPipelineDescriptor<'_>,
    made: wgpu::RenderPipeline,
) -> Live<wgpu::RenderPipeline> {
    raster(site, made, |find| Recipe::mesh(desc, find))
}

fn raster(
    site: &DeviceSite,
    made: wgpu::RenderPipeline,
    recipe: impl FnOnce(&dyn Fn(&wgpu::ShaderModule) -> Shader) -> Recipe,
) -> Live<wgpu::RenderPipeline> {
    let owner = |live: &Live<wgpu::RenderPipeline>| Owner::Render(live.downgrade());
    pipeline(site, made, recipe, owner, |made| match made {
        Made::Render(pipeline) => pipeline,
        Made::Compute(_) => unreachable!("a raster recipe makes a render pipeline"),
    })
}

pub(crate) fn compute(
    site: &DeviceSite,
    desc: &wgpu::ComputePipelineDescriptor<'_>,
    made: wgpu::ComputePipeline,
) -> Live<wgpu::ComputePipeline> {
    let owner = |live: &Live<wgpu::ComputePipeline>| Owner::Compute(live.downgrade());
    let recipe = |find: &dyn Fn(&wgpu::ShaderModule) -> Shader| Recipe::compute(desc, find);
    pipeline(site, made, recipe, owner, |made| match made {
        Made::Compute(pipeline) => pipeline,
        Made::Render(_) => unreachable!("a compute recipe makes a compute pipeline"),
    })
}

/// Count a frame that a host is about to record. [`FrameHost`](crate::frame::FrameHost) does.
pub fn recording() {
    next_frame();
    if INSTALLED.load(Ordering::Acquire) {
        find_finished();
    }
}

/// Ask for a new device when a pass had made its table before its new shader was installed. A save
/// can come so soon after the start that nothing told such a pass from one that runs every frame.
fn find_finished() {
    let mut registry = registry();
    let (due, waiting) = std::mem::take(&mut registry.installed)
        .into_iter()
        .partition(|(_, frame)| this_frame() - frame > IDLE_FRAMES + 1);
    registry.installed = waiting;
    INSTALLED.store(!registry.installed.is_empty(), Ordering::Release);
    drop(registry);
    let due: Vec<(Arc<Pipeline>, u64)> = due;
    if due
        .iter()
        .any(|(pipeline, frame)| pipeline.usage.finished_by(*frame))
    {
        REMAKE.store(true, Ordering::Release);
    }
}

/// Between two frames, install what a reload prepared. True when the picture's shaders changed.
/// [`FrameHost`](crate::frame::FrameHost) does.
pub fn install() -> bool {
    if !WAITING.swap(false, Ordering::AcqRel) {
        return false;
    }
    let mut registry = registry();
    let waiting = std::mem::take(&mut registry.waiting);
    let changed = !waiting.is_empty();
    for (pipeline, made) in waiting {
        pipeline.owner.install(made);
        registry.installed.push((pipeline, this_frame()));
    }
    INSTALLED.store(!registry.installed.is_empty(), Ordering::Release);
    changed
}

/// Forget what a replaced device made.
pub fn retire(device: &wgpu::Device) {
    let mut registry = registry();
    registry.modules.retain(|_, module| *module.site != *device);
    registry
        .pipelines
        .retain(|pipeline| *pipeline.site != *device);
    registry
        .waiting
        .retain(|(pipeline, _)| *pipeline.site != *device);
    registry
        .installed
        .retain(|(pipeline, _)| *pipeline.site != *device);
}

/// A shader to make again, and its new text.
struct Stale {
    module: Arc<Module>,
    text: Arc<str>,
}

/// Run `hook` on each thread that compiles, as it starts, so that a platform can ask for the
/// processor time that a person's save deserves. The first hook a program leaves stays.
pub fn before_compiling(hook: fn()) {
    let _ = HOOK.set(hook);
}

fn compiling() {
    if let Some(hook) = HOOK.get() {
        hook();
    }
}

/// Bring the running shaders up to the saved files, and return what changed. Compiling happens on
/// the calling thread and a few helpers, while frames go on elsewhere; the next frame shows the
/// result. `None` when no file changed since the last call and the last save was good.
///
/// # Errors
/// The save was refused. The same error returns until a save compiles.
pub fn reload() -> Option<Result<Reloaded, ReloadError>> {
    /// Saves are taken one at a time.
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = lock(&TURN);
    compiling();
    let started = Instant::now();
    let mut registry = registry();
    if !registry.watching {
        return None;
    }
    let (files, unreadable) = registry.read();
    if files.is_empty() {
        if unreadable.is_some() {
            registry.refused = unreadable;
        }
        return registry.refused.clone().map(Err);
    }
    let unchanged = registry.sources.iter().all(|s| s.saved == s.good);
    registry.forget_idle();
    drop(registry);
    let mut reloaded = Reloaded {
        files,
        unchanged,
        join: started.elapsed(),
        ..Reloaded::default()
    };
    let mut applied = Applied::default();
    let outcome = loop {
        let started = Instant::now();
        let mut registry = self::registry();
        let stale = match stale(&registry) {
            Ok(stale) => stale,
            Err(error) => break Err(error),
        };
        // The program may have made shaders since the last turn. The save is accepted while none
        // can be made, and only when it is in all of them.
        if stale.is_empty() {
            registry.accept(applied.waiting, &reloaded);
            return Some(Ok(reloaded));
        }
        drop(registry);
        reloaded.join += started.elapsed();
        if let Err(error) = applied.add(&stale, &mut reloaded) {
            break Err(error);
        }
    };
    Some(outcome.inspect_err(|error| {
        for (module, made) in applied.previous.into_iter().rev() {
            *lock(&module.made) = made;
        }
        self::registry().refused = Some(error.clone());
    }))
}

/// As [`reload`], but a save that a watching thread already took is still told, once.
///
/// # Errors
/// As [`reload`].
pub fn report() -> Option<Result<Reloaded, ReloadError>> {
    match reload() {
        Some(Err(error)) => Some(Err(error)),
        _ => registry().unreported.take().map(Ok),
    }
}

/// Whether the platform must now replace the graphics device, so that passes which run only while
/// a scene is prepared run with their new shaders. Asked at a frame boundary, and answered once.
#[must_use]
pub fn take_remake() -> bool {
    REMAKE.swap(false, Ordering::AcqRel)
}

/// The shaders whose text the saved files change.
fn stale(registry: &Registry) -> Result<Vec<Stale>, ReloadError> {
    let mut stale = Vec::new();
    let mut seen = HashSet::new();
    for module in registry.modules.values() {
        // A reloaded shader has an entry for each version its owners may hold.
        if !seen.insert(Arc::as_ptr(module)) {
            continue;
        }
        let mut text = Cow::Borrowed(module.built.as_ref());
        for &file in &module.files {
            let source = &registry.sources[file];
            match registry
                .built
                .carry(file, &module.files, &text, &source.saved)
            {
                Carried::Absent => {}
                Carried::Placed(next) => text = next.into(),
                Carried::Rewritten(line) => {
                    return Err(ReloadError::Rewritten {
                        file: source.name.clone(),
                        line,
                        shader: module.label.clone(),
                    });
                }
            }
        }
        if *text != *module.text() {
            stale.push(Stale {
                module: Arc::clone(module),
                text: text.into(),
            });
        }
    }
    Ok(stale)
}

/// The new shaders and pipelines of a save that is not accepted yet.
#[derive(Default)]
struct Applied {
    waiting: Waiting,
    /// What the shaders were, to put back if the save is refused.
    previous: Vec<(Arc<Module>, Version)>,
}

impl Applied {
    /// Compile the stale shaders and the pipelines that use them.
    fn add(&mut self, stale: &[Stale], reloaded: &mut Reloaded) -> Result<(), ReloadError> {
        let started = Instant::now();
        let compiled = compile(stale)?;
        reloaded.compile += started.elapsed();
        reloaded.shaders += stale.len();
        let started = Instant::now();
        // From here the newest shaders are the new ones.
        for (stale, made) in stale.iter().zip(compiled) {
            let handle = wgpu::ShaderModule::clone(&made);
            registry().modules.insert(handle, Arc::clone(&stale.module));
            let version = (Arc::clone(&stale.text), made);
            let previous = std::mem::replace(&mut *lock(&stale.module.made), version);
            self.previous.push((Arc::clone(&stale.module), previous));
        }
        let affected = affected(stale, &mut reloaded.remake);
        reloaded.remake.sort_unstable();
        reloaded.remake.dedup();
        let made = work(&affected, |pipeline| {
            let _region = pipeline.site.transition("reloaded shaders");
            checked(&pipeline.site, || pipeline.recipe.make(&pipeline.site)).map_err(|message| {
                ReloadError::Pipeline {
                    files: reloaded.files.clone(),
                    pipeline: pipeline.recipe.label.clone(),
                    message,
                }
            })
        });
        let made: Vec<Made> = made.into_iter().collect::<Result<_, _>>()?;
        reloaded.pipelines += made.len();
        self.waiting.extend(affected.into_iter().zip(made));
        reloaded.create += started.elapsed();
        Ok(())
    }
}

/// The living pipelines that use a stale shader. `remake` takes the names of those that a new
/// version can't help: their work is over, or their bind groups fit only the old one.
fn affected(stale: &[Stale], remake: &mut Vec<String>) -> Vec<Arc<Pipeline>> {
    let stale: HashSet<_> = stale.iter().map(|s| Arc::as_ptr(&s.module)).collect();
    let affected: Vec<_> = registry()
        .pipelines
        .iter()
        .filter(|pipeline| {
            let mut shaders = pipeline.recipe.shaders();
            shaders.any(|shader| stale.contains(&Arc::as_ptr(shader)))
        })
        .cloned()
        .collect();
    remake.extend(
        affected
            .iter()
            .filter(|pipeline| {
                !pipeline.owner.lives()
                    || pipeline.usage.finished()
                    || pipeline.recipe.has_its_own_layout()
            })
            .map(|pipeline| pipeline.recipe.label.clone()),
    );
    affected
        .into_iter()
        .filter(|pipeline| pipeline.owner.lives())
        .collect()
}

/// Make the new shaders, or say which file and line is wrong.
fn compile(stale: &[Stale]) -> Result<Vec<PipelineInput<wgpu::ShaderModule>>, ReloadError> {
    // A device keeps one shader for each text: many pipelines hold the same one.
    let mut texts: Vec<&Stale> = Vec::new();
    let slots: Vec<usize> = stale
        .iter()
        .map(|stale| {
            let same = |other: &&Stale| {
                other.text == stale.text && *other.module.site == *stale.module.site
            };
            texts.iter().position(same).unwrap_or_else(|| {
                texts.push(stale);
                texts.len() - 1
            })
        })
        .collect();
    let made: Vec<_> = work(&texts, |stale| {
        let site = &stale.module.site;
        let written = || wgpu::ShaderModuleDescriptor {
            label: Some(&stale.module.label),
            source: wgpu::ShaderSource::Wgsl(stale.text.as_ref().into()),
        };
        let mut module = None;
        let message = checked(site, || module = Some(site.create_module(written())));
        let module = module.expect("the shader was made");
        let Err(message) = message else {
            return Ok(module);
        };
        // What the renderer makes of a shader may have no lines, so ask again about the text.
        let mut plain = None;
        let again = checked(site, || plain = Some(site.written_module(written())));
        let plain = plain.expect("the shader was made");
        Err(refusal(stale, &plain, again.err().unwrap_or(message)))
    })
    .into_iter()
    .collect::<Result<_, _>>()?;
    Ok(slots.into_iter().map(|slot| made[slot].clone()).collect())
}

/// Turn a refused shader into the file and line at fault.
fn refusal(stale: &Stale, module: &wgpu::ShaderModule, message: String) -> ReloadError {
    let info = pollster::block_on(module.get_compilation_info());
    let first = info
        .messages
        .into_iter()
        .find(|message| message.message_type == wgpu::CompilationMessageType::Error);
    let mut place = None;
    let mut said = message;
    if let Some(first) = first {
        if let Some(at) = first.location {
            let registry = registry();
            let files = stale.module.files.iter().map(|&file| {
                let source = &registry.sources[file];
                (source.name.as_str(), source.saved.as_str())
            });
            place = text::origin(&stale.text, at.line_number as usize, files)
                .map(|(file, line)| (file.to_owned(), line, at.line_position as usize));
        }
        said = first.message;
    }
    ReloadError::Shader {
        place,
        shader: stale.module.label.clone(),
        message: brief(&said),
    }
}

/// The compiler's own words on one line, without its picture of the joined text, whose line
/// numbers belong to no file.
fn brief(message: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for line in message.lines().map(str::trim) {
        let drawing = line.starts_with(|c: char| c.is_ascii_digit() || "│┌═|".contains(c));
        let line = line.strip_prefix("error: ").unwrap_or(line);
        if !drawing && !line.is_empty() && !parts.contains(&line) {
            parts.push(line);
        }
    }
    parts.truncate(4);
    parts.join(": ")
}

/// Run `make` and collect the errors the device reports for it on this thread.
fn checked<T>(site: &DeviceSite, make: impl FnOnce() -> T) -> Result<T, String> {
    let internal = site.push_error_scope(wgpu::ErrorFilter::Internal);
    let memory = site.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let validation = site.push_error_scope(wgpu::ErrorFilter::Validation);
    let made = make();
    let errors = [validation.pop(), memory.pop(), internal.pop()].map(pollster::block_on);
    match errors.into_iter().flatten().next() {
        None => Ok(made),
        Some(error) => Err(error.to_string()),
    }
}

/// Do `task` for every item on a few threads, in the items' order.
fn work<I: Sync, T: Send>(items: &[I], task: impl Fn(&I) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::with_capacity(items.len()));
    let run = || {
        while let Some((index, item)) = {
            let index = next.fetch_add(1, Ordering::Relaxed);
            items.get(index).map(|item| (index, item))
        } {
            let made = task(item);
            lock(&done).push((index, made));
        }
    };
    let helpers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MOST_WORKERS)
        .min(items.len());
    std::thread::scope(|scope| {
        for _ in 1..helpers {
            scope.spawn(|| {
                compiling();
                run();
            });
        }
        run();
    });
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_unstable_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, made)| made).collect()
}
