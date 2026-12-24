//! A full screen held for a while, with every refresh that got no new picture written down.

use super::refresh_account::{Account, Place};
use std::{collections::BTreeMap, fmt::Write as _, time::Duration};
use thrum_render::{
    governor::{GivesWay, QualityState},
    runtime::FrameSample,
    synthetic::RenderScale,
    timing::SceneGpuTimings,
};

/// Time for a new scene to compile, load and find its quality before anything counts.
const SETTLE: Duration = Duration::from_secs(8);
/// Time for the last picture's report to come back.
const TAIL: Duration = Duration::from_millis(500);
/// Longest wait beyond the run itself, for a screen that never asks for a picture.
const PATIENCE: Duration = Duration::from_secs(60);

/// What the graphics chip and the governor said of one submitted picture.
struct Drawn {
    graphics_ms: Option<f64>,
    extent: [u32; 2],
    quality: Option<QualityState>,
}

pub(super) struct RateCheck {
    length: Duration,
    /// When counting starts, on the display link's clock.
    start: Option<f64>,
    drawn: BTreeMap<u64, Drawn>,
}

impl RateCheck {
    pub(super) fn new(length: Duration) -> Self {
        Self {
            length,
            start: None,
            drawn: BTreeMap::new(),
        }
    }

    /// When the window gives up on a screen that asks for no pictures.
    pub(super) fn deadline(&self) -> Duration {
        SETTLE + self.length + PATIENCE
    }

    /// One callback of the display link at `now`. True when the check is over.
    pub(super) fn step(&mut self, now: f64, presented: bool, account: &mut Account) -> bool {
        if !presented {
            return false;
        }
        let start = *self.start.get_or_insert_with(|| {
            let start = now + SETTLE.as_secs_f64();
            account.measure(start, self.length.as_secs_f64());
            start
        });
        now >= start + (self.length + TAIL).as_secs_f64()
    }

    pub(super) fn keep(&mut self, sample: &FrameSample) {
        self.drawn.insert(
            sample.submission_order,
            Drawn {
                graphics_ms: sample
                    .gpu_pass_ns
                    .as_ref()
                    .and_then(SceneGpuTimings::timed_pass_span_nanoseconds)
                    .map(|nanoseconds| nanoseconds / 1e6),
                extent: sample.render_extent,
                quality: sample.governor.as_ref().map(|governor| governor.state),
            },
        );
    }

    /// The report, as an error when any refresh of a screen of `panel_hz` went without a new
    /// picture, or when one took the graphics chip longer than a refresh.
    pub(super) fn report(
        &self,
        account: &Account,
        panel_hz: f32,
        output: [u32; 2],
    ) -> Result<String, String> {
        let start = self
            .start
            .ok_or("the full-screen check ended before a picture was shown")?;
        let refresh_ms = 1e3 / f64::from(panel_hz);
        let mut shown = 0_u32;
        let mut late = Vec::new();
        let mut before = None;
        let mut quality = String::new();
        for row in account.measured() {
            let at = row.target - start;
            if let Some(place) = row.unserved {
                late.push(format!("  {at:7.3} s  no new picture: {}", why(place)));
                continue;
            }
            shown += 1;
            let Some(drawn) = row.submission.and_then(|order| self.drawn.get(&order)) else {
                continue;
            };
            if let Some(graphics) = drawn.graphics_ms.filter(|graphics| *graphics > refresh_ms) {
                late.push(format!(
                    "  {at:7.3} s  the graphics chip took {graphics:.2} ms of {refresh_ms:.2} ms"
                ));
            }
            if let Some(state) = drawn.quality
                && before != Some(shape(&state))
            {
                let _ = write!(quality, "\n  {at:7.3} s  {}", given(&state, drawn.extent));
                before = Some(shape(&state));
            }
        }
        // A display link asked for half the panel's rate calls half as often, so the panel's own
        // refreshes are what the pictures are counted against.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a short run's whole refreshes"
        )]
        let refreshes = (self.length.as_secs_f64() * f64::from(panel_hz)).round() as u32;
        let mut graphics: Vec<_> = self
            .drawn
            .values()
            .filter_map(|drawn| drawn.graphics_ms)
            .collect();
        graphics.sort_by(f64::total_cmp);
        let of = |percent: usize| {
            graphics
                .get((graphics.len() * percent / 100).min(graphics.len().saturating_sub(1)))
                .map_or_else(|| "not timed".to_owned(), |ms| format!("{ms:.2} ms"))
        };
        let mut report = format!(
            "full screen for {} s at {panel_hz:.0} Hz, {} x {}: {shown} new pictures in {refreshes} refreshes\n\
             graphics time: median {}, 99th percentile {}\nquality:{quality}\n",
            self.length.as_secs(),
            output[0],
            output[1],
            of(50),
            of(99),
        );
        // The first and the last refresh may fall on either side of the minute's edge.
        let short = shown + 2 < refreshes;
        if late.is_empty() && !short {
            report.push_str("late pictures: none");
            return Ok(report);
        }
        let _ = write!(report, "late pictures: {}", late.len());
        for line in late {
            let _ = write!(report, "\n{line}");
        }
        if short {
            let _ = write!(
                report,
                "\nThe screen was given {} fewer pictures than it has refreshes.",
                refreshes - shown
            );
        }
        Err(report)
    }
}

fn why(place: Place) -> &'static str {
    match place {
        Place::DisplayLink => "the display link did not call",
        Place::LateRequest => {
            "the request came after its refresh, because the main thread was busy"
        }
        Place::FrameSlot => "the graphics chip still held every frame slot",
        Place::Drawable => "no drawable came back from the display",
        Place::EncodeSubmit => "making the picture ran past its refresh",
    }
}

/// What a player could see of the quality. What limits the frame may change with every one.
fn shape(state: &QualityState) -> (RenderScale, [u8; GivesWay::ALL.len()], u8) {
    (
        state.scale,
        GivesWay::ALL.map(|part| state.level(part)),
        state.refreshes,
    )
}

fn given(state: &QualityState, extent: [u32; 2]) -> String {
    let mut line = format!("drawn at {} x {}", extent[0], extent[1]);
    if state.scale != RenderScale::Native {
        let _ = write!(line, " ({} %)", state.scale.percent());
    }
    for part in GivesWay::ALL {
        let level = state.level(part);
        if level > 0 {
            let _ = write!(line, ", {} down {level}", part.name());
        }
    }
    if state.refreshes > 1 {
        line.push_str(", every second refresh");
    }
    let _ = write!(line, "; limited by {}", state.limit.name());
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    const HZ: f32 = 120.0;

    /// A second of refreshes in which the pictures numbered in `missing` were never presented.
    fn second(period_refreshes: u32, missing: &[u32]) -> Result<String, String> {
        let mut check = RateCheck::new(Duration::from_secs(1));
        let mut account = Account::default();
        account.set_fixed_rate(true);
        let period = f64::from(period_refreshes) / f64::from(HZ);
        let mut number = 0_u32;
        loop {
            let target = f64::from(number + 1) * period;
            account.callback(target, period);
            account.begin(target, target - period);
            let done = check.step(target - period, number > 0, &mut account);
            if missing.contains(&number) {
                account.complete(Place::Drawable, None);
            } else {
                account.present(target - 0.001, u64::from(number));
                account.complete(
                    Place::EncodeSubmit,
                    Some((target - 0.001, u64::from(number))),
                );
            }
            if done {
                break;
            }
            number += 1;
        }
        account.finish();
        check.report(&account, HZ, [3456, 2234])
    }

    #[test]
    fn a_screen_that_got_every_picture_passes() {
        let report = second(1, &[]).expect("nothing was late");
        assert!(report.ends_with("late pictures: none"), "{report}");
        assert!(
            report.contains("120 new pictures in 120 refreshes"),
            "{report}"
        );
    }

    #[test]
    fn a_refresh_without_a_new_picture_is_named_with_its_time_and_cause() {
        // The settling time is not counted, so the first of these says nothing.
        let settled = 8 * 120 + 1;
        let report = second(1, &[40, settled + 60]).expect_err("one was late");
        assert!(report.contains("late pictures: 1"), "{report}");
        assert!(
            report.contains("0.5") && report.contains("no drawable came back"),
            "{report}"
        );
    }

    #[test]
    fn half_the_panels_rate_does_not_pass_as_the_whole() {
        let report = second(2, &[]).expect_err("every second refresh went without");
        assert!(
            report.contains("60 new pictures in 120 refreshes"),
            "{report}"
        );
        assert!(report.contains("60 fewer pictures"), "{report}");
    }
}
