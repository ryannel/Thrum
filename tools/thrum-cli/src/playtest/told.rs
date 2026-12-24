//! A playtest's report as a person reads it.

use std::fmt::Write as _;

use thrum_playtest::{Comparison, Measured, Report, told};

/// A number with its sign.
fn change(value: f64, goal: bool) -> String {
    // A goal is a share, and its change is told in points of a hundred.
    let value = if goal { value * 100.0 } else { value };
    let shown = told((value * 1000.0).round() / 1000.0);
    if value >= 0.0 {
        format!("+{shown}")
    } else {
        shown
    }
}

fn cell(measured: &Measured) -> String {
    if let Some(goal) = &measured.goal {
        return format!(
            "{:.1}% ({:.0}-{:.0})",
            goal.share * 100.0,
            goal.low * 100.0,
            goal.high * 100.0
        );
    }
    measured.spread.as_ref().map_or_else(
        || "-".to_owned(),
        |spread| format!("{} ±{}", rounded(spread.mean), rounded(spread.deviation)),
    )
}

fn rounded(value: f64) -> String {
    told((value * 1000.0).round() / 1000.0)
}

/// Lay rows out in columns, the first to the left and the rest to the right.
fn columns(rows: &[Vec<String>]) -> String {
    let widest = |column: usize| {
        let cells = rows.iter().filter_map(|row| row.get(column));
        cells.map(|cell| cell.chars().count()).max().unwrap_or(0)
    };
    let mut text = String::new();
    for row in rows {
        for (column, cell) in row.iter().enumerate() {
            let width = widest(column);
            if column == 0 {
                let _ = write!(text, "{cell:<width$}");
            } else {
                let _ = write!(text, "   {cell:>width$}");
            }
        }
        text.truncate(text.trim_end().len());
        text.push('\n');
    }
    text
}

fn by(comparison: &Comparison, goal: bool) -> String {
    format!(
        "{}{} (95%: {} to {})",
        change(comparison.difference, goal),
        if goal { " points" } else { "" },
        change(comparison.low, goal),
        change(comparison.high, goal),
    )
}

/// The report in full, with the commands that open what it found.
pub(super) fn report(report: &Report, seconds: f64) -> String {
    let mut text = String::new();
    let variants = match report.variants.len() {
        1 => String::new(),
        several => format!(" x {several} variants"),
    };
    let _ = writeln!(
        text,
        "{}  {} seeds{variants}, {} ticks in {seconds:.1} s, rules {}\n",
        report.scenario,
        report.seeds,
        report.ticks,
        report.rules.get(..12).unwrap_or(&report.rules),
    );
    let goals: Vec<&str> = report.variants[0]
        .measures
        .iter()
        .filter(|measure| measure.goal.is_some())
        .map(|measure| measure.name.as_str())
        .collect();
    let mut rows = vec![vec![String::new()]];
    let broke = report.variants.iter().any(|variant| variant.failed > 0);
    rows[0].extend(report.variants[0].measures.iter().map(|m| m.name.clone()));
    if broke {
        rows[0].push("broke".to_owned());
    }
    for variant in &report.variants {
        let mut row = vec![variant.name.clone()];
        row.extend(variant.measures.iter().map(cell));
        if broke {
            row.push(variant.failed.to_string());
        }
        rows.push(row);
    }
    text.push_str(&columns(&rows));
    if let Some(verdict) = &report.verdict {
        let goal = goals.contains(&verdict.measure.as_str());
        let shown = by(&verdict.change, goal);
        let _ = match &verdict.better {
            Some(better) => writeln!(
                text,
                "\n{better} is better than {}: {} {shown}, over {} seeds",
                verdict.than, verdict.measure, verdict.change.pairs
            ),
            None => writeln!(
                text,
                "\nNo variant is shown to be better: {} {shown}, {}",
                verdict.measure,
                verdict.change.unsettled.as_deref().unwrap_or_default()
            ),
        };
    }
    if !report.comparisons.is_empty() {
        let mut rows = Vec::new();
        for found in &report.comparisons {
            let goal = goals.contains(&found.measure.as_str());
            let better = match (found.change.better, &found.change.unsettled) {
                (Some(true), _) => "better",
                (Some(false), _) => "worse",
                (None, Some(why)) if why.contains("which way") => "",
                (None, why) => why.as_deref().unwrap_or_default(),
            };
            rows.push(vec![
                format!("  {} against {}", found.variant, found.against),
                found.measure.clone(),
                by(&found.change, goal),
                better.to_owned(),
            ]);
        }
        text.push('\n');
        text.push_str(&columns(&rows));
    }
    if report.unplayed > 0 {
        let _ = writeln!(
            text,
            "\n{} plays were left out, because too many had hung",
            report.unplayed
        );
    }
    for failed in &report.failures {
        let at = failed.failure.at.as_deref().unwrap_or_default();
        let seeds: Vec<_> = failed.seeds.iter().map(u64::to_string).collect();
        let _ = writeln!(
            text,
            "\n{} plays {}, first at tick {} of seed {}  {at}\n  {}\n  seeds {}",
            failed.plays,
            failed.failure.kind.word(),
            failed.failure.tick,
            seeds.first().map_or("", String::as_str),
            failed.failure.message.replace('\n', "\n  "),
            seeds.join(", "),
        );
    }
    if !report.look_at.is_empty() {
        text.push_str("\nWorth opening\n");
        for look in &report.look_at {
            let _ = writeln!(text, "  seed {}  {}  {}", look.seed, look.variant, look.why);
            if let Some(file) = &look.recording {
                let _ = writeln!(
                    text,
                    "    thrum trace \"{}\" --tick {}",
                    file.display(),
                    look.tick.max(1)
                );
            }
            if let Some(problem) = &look.problem {
                let _ = writeln!(text, "    {problem}");
            }
        }
        text.push_str(
            "  `--watch <seed>` keeps pictures of one under each variant, for the review page\n",
        );
    }
    text
}
