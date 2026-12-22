//! What a paired timing says, for a person and for a script.

use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize};

use super::{
    Answer, Finding, OwnTime,
    run::{LaunchRecord, Record, Stopped},
};

/// What a run cannot tell, said in every report.
pub const LIMITS: &str = "This times drawing, one frame at a time with nothing else of the program in flight. It does \
     not say how steadily frames reach a display, and its memory is not a game's.";

/// One version in the report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VersionReport {
    /// The version's name.
    pub name: String,
    /// What the program was built from.
    pub build: String,
    /// Variables it was launched with.
    pub variables: BTreeMap<String, String>,
    /// Settings the program said were in force.
    pub settings: BTreeMap<String, String>,
    /// Its own median times.
    pub own: OwnTime,
    /// Median draw calls in a frame, by the program's names for them.
    pub draw_calls: BTreeMap<String, u64>,
    /// Largest memory footprint in any launch, in bytes.
    pub memory_bytes: Option<u64>,
}

/// A run's report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// The walk's name.
    pub walk: String,
    /// Output size in pixels.
    pub output: [u32; 2],
    /// Drawn size as a percentage of the output on each axis.
    pub scale_percent: u32,
    /// The Sun's hour, when one was asked for.
    pub sun_hour: Option<f32>,
    /// The answer, the gap and what the run could resolve.
    pub finding: Finding,
    /// The first version, then the second.
    pub versions: [VersionReport; 2],
    /// Frames on the walk, all drawn by each program in every launch.
    pub walk_frames: u32,
    /// Launches of the two versions, and of the first against its copy.
    pub launches: [usize; 2],
    /// Why the run stopped.
    pub stopped: Stopped,
    /// The gap the run was asked to resolve, in milliseconds.
    pub asked_ms: f64,
    /// Lowest and highest one-minute load seen.
    pub load: [f64; 2],
    /// Seconds spent in launches.
    pub seconds: f64,
    /// What this kind of run cannot tell.
    pub limits: String,
}

impl Report {
    /// Summarise a finished run.
    #[must_use]
    pub fn of(record: &Record) -> Self {
        let kind = |copy: bool| record.launches.iter().filter(move |l| l.copy == copy);
        let versions = [0, 1].map(|side| {
            let launcher = &record.plan.versions[side];
            VersionReport {
                name: launcher.name.clone(),
                build: launcher.build.clone(),
                variables: launcher.variables.clone(),
                settings: record.prepared[side].settings.clone(),
                own: record.finding.gap.own[side],
                draw_calls: draw_calls(kind(false), side),
                memory_bytes: kind(false).filter_map(|l| l.memory_bytes[side]).max(),
            }
        });
        let loads = || record.launches.iter().flat_map(|launch| launch.load);
        Self {
            walk: record.plan.walk.walk.clone(),
            output: record.plan.walk.output,
            scale_percent: record.plan.walk.scale_percent,
            sun_hour: record.plan.walk.sun_hour,
            finding: record.finding,
            versions,
            walk_frames: record.prepared[0].frames,
            launches: [kind(false).count(), kind(true).count()],
            stopped: record.stopped,
            asked_ms: record.plan.resolve_ms,
            load: [
                loads().fold(f64::INFINITY, f64::min),
                loads().fold(0.0, f64::max),
            ],
            seconds: record.launches.iter().map(|launch| launch.seconds).sum(),
            limits: LIMITS.to_owned(),
        }
    }
}

fn draw_calls<'a>(
    launches: impl Iterator<Item = &'a LaunchRecord>,
    side: usize,
) -> BTreeMap<String, u64> {
    let mut counts = BTreeMap::<String, Vec<u64>>::new();
    for frame in launches.flat_map(|launch| &launch.launch.frames[side]) {
        for (name, count) in &frame.draw_calls {
            counts.entry(name.clone()).or_default().push(*count);
        }
    }
    counts
        .into_iter()
        .map(|(name, mut counts)| {
            counts.sort_unstable();
            (name, counts[counts.len() / 2])
        })
        .collect()
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Finding {
            answer,
            gap,
            copy,
            resolves_ms,
        } = self.finding;
        let [first, second] = &self.versions;
        match answer {
            Answer::CannotTell => writeln!(
                f,
                "# Cannot tell `{}` from `{}`: this run resolves {resolves_ms:.2} ms\n",
                second.name, first.name
            )?,
            _ => writeln!(
                f,
                "# `{}` is {answer} than `{}` by {:.2} ms\n",
                second.name,
                first.name,
                gap.interval.median.abs()
            )?,
        }
        let sun = self
            .sun_hour
            .map_or_else(String::new, |hour| format!(", Sun at {hour} h"));
        writeln!(
            f,
            "Walk `{}`, {} x {} drawn at {}%{sun}.\n",
            self.walk, self.output[0], self.output[1], self.scale_percent
        )?;
        writeln!(
            f,
            "| Whole-frame GPU time | Median | 95% interval | Pairs |"
        )?;
        writeln!(f, "| --- | ---: | ---: | ---: |")?;
        for (name, gap) in [
            (format!("`{}` minus `{}`", second.name, first.name), gap),
            (format!("`{}` against its own copy", first.name), copy),
        ] {
            writeln!(
                f,
                "| {name} | {:+.2} ms | {:+.2} to {:+.2} ms | {} |",
                gap.interval.median, gap.interval.low, gap.interval.high, gap.pairs
            )?;
        }
        writeln!(
            f,
            "\nThe run can resolve {resolves_ms:.2} ms, the end of the second row's interval that lies further \
             from zero. The answer is faster or slower only when the whole first interval lies beyond that."
        )?;
        match self.stopped {
            Stopped::Resolved => {
                writeln!(
                    f,
                    "It stopped because it could resolve {} ms.\n",
                    self.asked_ms
                )?;
            }
            Stopped::OutOfTime => writeln!(
                f,
                "It stopped because its time ran out before it could resolve {} ms.\n",
                self.asked_ms
            )?,
        }
        writeln!(f, "| | `{}` | `{}` |", first.name, second.name)?;
        writeln!(f, "| --- | --- | --- |")?;
        let mut row = |label: &str, cell: &dyn Fn(&VersionReport) -> String| {
            writeln!(f, "| {label} | {} | {} |", cell(first), cell(second))
        };
        row("Median GPU time", &|v| format!("{:.2} ms", v.own.gpu_ms))?;
        row("Median processor time", &|v| {
            format!("{:.2} ms", v.own.cpu_ms)
        })?;
        row("Draw calls", &|v| {
            if v.draw_calls.is_empty() {
                "not counted by the program".to_owned()
            } else {
                list(&v.draw_calls, " ")
            }
        })?;
        #[expect(
            clippy::cast_precision_loss,
            reason = "a footprint shown in whole megabytes"
        )]
        row("Peak memory", &|v| {
            v.memory_bytes.map_or_else(
                || "not read".to_owned(),
                |bytes| format!("{:.0} MB", bytes as f64 / 1.0e6),
            )
        })?;
        row("Build", &|v| v.build.clone())?;
        row("Launched with", &|v| list(&v.variables, "="))?;
        row("Settings", &|v| list(&v.settings, "="))?;
        writeln!(
            f,
            "\n{} frames in each launch, all counted. {} launches of the two versions and {} of the first against its \
             copy, in {:.0} s, at a load of {:.0} to {:.0}.\n\n{}",
            self.walk_frames,
            self.launches[0],
            self.launches[1],
            self.seconds,
            self.load[0],
            self.load[1],
            self.limits
        )
    }
}

fn list(values: &BTreeMap<String, impl fmt::Display>, between: &str) -> String {
    values
        .iter()
        .map(|(name, value)| format!("{name}{between}{value}"))
        .collect::<Vec<_>>()
        .join(", ")
}
