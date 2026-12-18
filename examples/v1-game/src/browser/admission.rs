//! Frame-slot admission trace for the proving page (PLATFORM-RUNTIME-WEB WP2).

use super::BrowserGame;
use serde_json::{Value, json};
use thrum_render::runtime::{
    AdmissionEvent, CallbackOutcome, ReportStorage, ReportTiming, SlotPhase, SlotView,
};
use wasm_bindgen::prelude::*;

fn ms(duration: std::time::Duration) -> f64 {
    duration.as_secs_f64() * 1e3
}

fn slot(view: SlotView) -> Value {
    json!({
        "phase": match view.phase {
            SlotPhase::Free => "free",
            SlotPhase::Rendering => "rendering",
            SlotPhase::Completed => "completed",
            SlotPhase::HeldForReport => "held_for_report",
        },
        "submission": view.submission,
        "stored_report": view.stored_report,
    })
}

fn timing(timing: ReportTiming) -> Value {
    match timing {
        ReportTiming::NotRequested => json!({"kind": "not_requested"}),
        ReportTiming::Unsupported => json!({"kind": "unsupported"}),
        ReportTiming::Measured {
            passes,
            sum_ns,
            span_ns,
        } => {
            json!({"kind": "measured", "passes": passes, "sum_ns": sum_ns, "span_ns": span_ns})
        }
        ReportTiming::Refused(reason) => {
            json!({"kind": "refused", "reason": reason.map(|reason| format!("{reason:?}"))})
        }
    }
}

pub(super) fn event(event: AdmissionEvent) -> Value {
    match event {
        AdmissionEvent::Admission {
            at,
            generation,
            slots,
            poll_cpu,
            pending_reports,
        } => json!({
            "event": "admission", "at_ms": ms(at), "generation": generation,
            "slots": slots.map(slot), "poll_cpu_ms": ms(poll_cpu), "pending_reports": pending_reports,
        }),
        AdmissionEvent::Callback {
            at,
            generation,
            outcome,
        } => json!({
            "event": "callback", "at_ms": ms(at), "generation": generation,
            "outcome": match outcome {
                CallbackOutcome::Submitted { presented: true } => "presented",
                CallbackOutcome::Submitted { presented: false } => "submitted",
                CallbackOutcome::SlotsOccupied => "slots_occupied",
                CallbackOutcome::World => "world",
                CallbackOutcome::Surface => "surface",
                CallbackOutcome::Lifecycle => "lifecycle",
                CallbackOutcome::Declined => "declined",
            },
        }),
        AdmissionEvent::Submitted {
            at,
            generation,
            submission,
            slot,
            timed,
            draw_counts,
        } => json!({
            "event": "submitted", "at_ms": ms(at), "generation": generation, "submission": submission,
            "slot": slot, "timed": timed, "draw_counts": draw_counts,
        }),
        AdmissionEvent::Collected {
            at,
            callback_at,
            generation,
            submission,
            draw_counts,
        } => json!({
            "event": "collected", "at_ms": ms(at), "callback_ms": callback_at.map(ms),
            "generation": generation, "submission": submission,
            "draw_counts_cpu_ms": draw_counts.map(ms),
        }),
        AdmissionEvent::Reservation {
            at,
            generation,
            submission,
            storage,
            free,
            outstanding,
        } => json!({
            "event": "reservation", "at_ms": ms(at), "generation": generation, "submission": submission,
            "storage": match storage {
                ReportStorage::Stored => "stored",
                ReportStorage::HeldInSlot => "held_in_slot",
                ReportStorage::Refused => "refused",
            },
            "free": free, "outstanding": outstanding,
        }),
        AdmissionEvent::ResolveSubmitted {
            at,
            generation,
            submission,
        } => json!({
            "event": "resolve", "at_ms": ms(at), "generation": generation, "submission": submission,
        }),
        AdmissionEvent::Released {
            at,
            generation,
            submission,
            slot,
        } => json!({
            "event": "released", "at_ms": ms(at), "generation": generation, "submission": submission, "slot": slot,
        }),
        AdmissionEvent::Published {
            at,
            generation,
            submission,
            timing: outcome,
            refused_pair,
            refused_pass,
            counters,
            draw_counts,
        } => json!({
            "event": "published", "at_ms": ms(at), "generation": generation, "submission": submission,
            "timing": timing(outcome), "draw_counts": draw_counts,
            "refused_pair": refused_pair.map(|pair| pair.map(|value| value.to_string())),
            "refused_pass": refused_pass.as_deref(),
            "counters": counters.map(|pair| pair.map(|value| value.to_string())),
        }),
        AdmissionEvent::GovernorObserved {
            at,
            generation,
            submission,
            cost,
            admitted,
        } => json!({
            "event": "governor_observed", "at_ms": ms(at), "generation": generation,
            "submission": submission, "elapsed_ns": cost.elapsed.as_nanos().to_string(),
            "scale_dependent_ns": cost.scale_dependent.as_nanos().to_string(),
            "source": format!("{:?}", cost.source), "admitted": admitted,
        }),
        AdmissionEvent::CollectionHold {
            at,
            generation,
            held,
        } => json!({
            "event": "collection_hold", "at_ms": ms(at), "generation": generation, "held": held,
        }),
    }
}

#[wasm_bindgen]
impl BrowserGame {
    /// Start a bounded frame-slot admission trace of `capacity` events, or stop it with zero.
    pub fn trace_admission(&mut self, capacity: u32) {
        self.page.shell.trace_admission(capacity as usize);
    }

    /// The admission trace and profiler intake since the last call, as JSON.
    pub fn take_admission_trace(&mut self) -> Option<String> {
        let (events, dropped, intake) = self.page.shell.take_admission_trace()?;
        let stats = self.page.shell.host().timing_stats();
        Some(
            json!({
                "events": events.into_iter().map(event).collect::<Vec<_>>(),
                "dropped": dropped,
                "intake": intake.into_iter().map(|record| json!({
                    "generation": record.generation, "submission": record.submission,
                    "accepted": record.accepted, "timing_requested": record.timing_requested,
                    "timing_fault": record.timing_fault,
                    "timing": record.timing.map(|(passes, sum_ns, span_ns)| json!({"passes": passes, "sum_ns": sum_ns, "span_ns": span_ns})),
                    "timing_frame": record.timing_frame,
                })).collect::<Vec<_>>(),
                "timing_stats": {
                    "gathered": stats.gathered, "published": stats.published, "pending": stats.pending,
                    "refused": stats.total_refused(),
                },
                "dropped_reports": self.page.shell.host().dropped_reports(),
                "status": {
                    "callbacks": self.page.shell.status().callbacks,
                    "presented": self.page.shell.status().presented,
                    "unavailable": self.page.shell.status().unavailable,
                    "generation": self.page.shell.status().generation,
                },
            })
            .to_string(),
        )
    }

    /// Copy and map camera draw counts with each culled frame (draw diagnostics), or not.
    pub fn set_draw_counts(&mut self, on: bool) {
        self.page.shell.set_draw_counts_requested(on);
    }

    /// Hold or release optional timing report collection (the delayed-map control).
    pub fn hold_report_collection(&mut self, held: bool) {
        self.page.shell.hold_report_collection(held);
    }

    /// Draw at half resolution for the light render control, or at native resolution.
    /// # Errors
    /// Returns the shell's refusal of the render scale.
    pub fn set_admission_half_scale(&mut self, half: bool) -> Result<(), JsValue> {
        use thrum_render::synthetic::RenderScale;
        self.page
            .shell
            .set_render_scale(if half {
                RenderScale::Half
            } else {
                RenderScale::Native
            })
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }
}
