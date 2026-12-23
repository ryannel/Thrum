# REVIEW-RENDER log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/REVIEW-RENDER/LOG.md`).

- 2026-11-23 Addressed Must Fix 1 of the M6 design review. M6.1 selects the stage registry cases by their
  shared prefix and fails on an empty selection. The design names the CPU and prepared-capacity coverage, and
  the item asks the reviewer to confirm that every replacement case ran.
  [Design review](../../../.orchestrate/evidence/REVIEW-RENDER/design-review.md).
- 2026-11-23 Built M6. The CPU checks all fourteen stage keys, and one prepared Metal scene verifies chart
  reads, roles, timing buckets and timestamp capacity for SDR and scene-linear targets. Both cases passed
  the focused run on the first attempt in 0.010 s and 0.354 s, down from the original test's 9.200 s.
  They passed alone in 0.008 s and 0.039 s. [Evidence](../../../.orchestrate/evidence/REVIEW-RENDER/M6/README.md).
- 2026-11-23 Addressed the M4 review. Public frame callbacks return `FrameError`, and the string-error rule scans
  public trait methods. The frame host preserves native reservation and V1 camera and provider causes.
  Bucket storage and dispatch limits and sprite row admission have distinct diagnostics. Verified the callback,
  capacity and recovery cases on the M3 Max and checked the iOS simulator target and Wasm builds.
  [Evidence](../../../.orchestrate/evidence/REVIEW-RENDER/M4/review-fix-audit.md).
- 2026-11-24 Built M5. GPU pass timings carry the recorded frame's device generation and submission order.
  The Metal checks accounted for twelve published batches, a discard and a retirement. The V1 allocator
  observed zero allocations across 120 warm timing publications. Resize and rotation compiled no
  standalone surface graph. The paired valley route retains 1,083 samples before and after under shared
  load. Exact images use the shared main-branch run. [Evidence](../../../.orchestrate/evidence/REVIEW-RENDER/M5/README.md).
- 2026-11-24 Addressed the M5 review. The host validates timestamps in submission order, using a
  counter floor for completed work and exact pairs for overlapping GPU work. Fresh pairs from a refused
  batch still prevent a later replay. Untimed SDR and EDR capture skip copy markers, and native Metal
  completion follows the same demand for timestamp reads. On the M3 Max, all ten focused tests passed,
  including real two-slot timings, five counted injected refusals and 120 warm allocation-free timing
  publications.
  [Evidence](../../../.orchestrate/evidence/REVIEW-RENDER/M5/README.md#m51-review-fixes).
