//! A playtest's report as a person reads it.

use std::fmt::Write as _;

use thrum_playtest::{Change, Measured, Report, Verdict, told};

/// A number with its sign.
fn change(value: f64, goal: bool) -> String {
    // A goal is a share, and its change is told in points of a hundred.
    let value = if goal { value * 100.0 } else { value };
    let shown = rounded(value);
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
    let near = (value * 1000.0).round() / 1000.0;
    told(if near.is_finite() { near } else { value })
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

fn by(by: &Change, goal: bool) -> String {
    format!(
        "{}{} (95%: {} to {})",
        change(by.difference, goal),
        if goal { " points" } else { "" },
        change(by.low, goal),
        change(by.high, goal),
    )
}

/// Which variant is better, or why that is not settled, and the plays that broke and so could not
/// count.
fn judged(verdict: &Verdict, goal: bool) -> String {
    let Verdict { ahead, than, .. } = verdict;
    let shown = format!(
        "{} {}, over {} seeds{}",
        verdict.measure,
        by(&verdict.by, goal),
        verdict.by.pairs,
        if verdict.at_worst.is_some() {
            " that both finished"
        } else {
            ""
        }
    );
    let mut text = match &verdict.better {
        Some(better) => format!("{better} is better than {than}: {shown}"),
        None => format!(
            "No variant is shown to be better: {}. {ahead} against {than}: {shown}",
            verdict.unsettled.as_deref().unwrap_or_default()
        ),
    };
    if !verdict.broke.is_empty() {
        // The two that are judged first, whether or not they broke, then any other that did.
        let of = |name: &String| (name.clone(), verdict.broke.get(name).copied().unwrap_or(0));
        let others = verdict
            .broke
            .iter()
            .filter(|(name, plays)| **plays > 0 && *name != ahead && *name != than);
        let others = others.map(|(name, plays)| (name.clone(), *plays));
        let told: Vec<_> = [of(ahead), of(than)]
            .into_iter()
            .chain(others)
            .map(|(name, plays)| format!("{plays} with {name}"))
            .collect();
        let _ = write!(text, ". Plays that broke: {}", told.join(", "));
        if let Some(worst) = &verdict.at_worst {
            let worst = by(worst, goal);
            let _ = write!(text, ". Counting those against {ahead}: {worst}");
        }
    }
    text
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
    // A variant whose every play broke has nothing to say what its measures are.
    let goals: Vec<&str> = report
        .variants
        .iter()
        .flat_map(|variant| &variant.measures)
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
        let _ = writeln!(text, "\n{}", judged(verdict, goal));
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
                by(&found.change.by, goal),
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
        // An error of the engine names its line itself.
        let at = failed.failure.at.as_deref();
        let at = at.filter(|at| !failed.failure.message.contains(at));
        let at = at.unwrap_or_default();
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
    if let Some(printed) = &report.printed {
        let _ = writeln!(
            text,
            "\nThe game printed {} lines, which a playtest leaves out. They began with\n  {}\n  `log!` in a rule says it in the trace of its tick instead",
            printed.lines,
            printed.first.join("\n  "),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_verdict_names_the_plays_that_broke_beside_what_it_judged() {
        let mut verdict = Verdict {
            measure: "cleared".into(),
            better: Some("16".into()),
            unsettled: None,
            ahead: "16".into(),
            than: "14".into(),
            by: Change {
                pairs: 299,
                difference: 0.214,
                low: 0.189,
                high: 0.239,
            },
            at_worst: None,
            broke: std::collections::BTreeMap::new(),
        };
        let shown = "cleared +21.4 points (95%: +18.9 to +23.9), over 299 seeds";
        assert_eq!(
            judged(&verdict, true),
            format!("16 is better than 14: {shown}")
        );
        let shown = format!("{shown} that both finished");
        verdict.at_worst = Some(Change {
            pairs: 300,
            difference: 0.2,
            low: 0.175,
            high: 0.225,
        });
        verdict.broke = [("14", 0), ("15", 2), ("16", 1), ("17", 0)]
            .map(|(name, plays)| (name.to_owned(), plays))
            .into();
        let broke = "Plays that broke: 1 with 16, 0 with 14, 2 with 15. \
                     Counting those against 16: +20 points (95%: +17.5 to +22.5)";
        assert_eq!(
            judged(&verdict, true),
            format!("16 is better than 14: {shown}. {broke}")
        );
        (verdict.better, verdict.unsettled) = (None, Some("no difference shown".into()));
        assert_eq!(
            judged(&verdict, true),
            format!(
                "No variant is shown to be better: no difference shown. 16 against 14: {shown}. {broke}"
            )
        );
    }

    #[test]
    fn a_number_too_long_to_read_is_told_by_its_exponent() {
        assert_eq!(rounded(1e300), "1.00e300");
        assert_eq!(rounded(f64::MAX), "1.80e308");
        assert_eq!(rounded(2_500_000.0), "2500000");
    }
}
