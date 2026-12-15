# Review in Thrum

What a Thrum reviewer needs that the orchestrate reviewer skill doesn't say. The owner-graded verdicts in
`docs/design/GRADED-EXAMPLES.md` are the best guide to how strict to be.

## The bar

Rendering and visual work passes when it looks as good as a shipped high-end game against its inspection list and
runs fast (the owner, 17 November 2026, in `ORCHESTRATE.md`). A difference from a physical or `f64` reference is not
a Must Fix by itself; it becomes one when it shows as a failed inspection item, breaks a contract between modules,
or changes what a query answers a game. A deliberate change to an exact image needs its refresh record, not a
justification of the new pixels. Full rigour belongs where a failure is silent and costly: networking and
transport, simulation determinism, cooked formats and the contracts between modules.

A Must Fix is something a player, a game maker or another module would meet. Paperwork that could be tidier is a
Suggestion. A fix round is judged on what failed and what the fix touched.

## Where defects have been found

Of 21 Must Fix findings in 40 reviews, 14 came from reading code or from the reviewer's own small CPU probe, one from
the exact-image verifier and one from stills. The script has already run `./dev check` and each item's check on
the merged commit and saved the output, so read that rather than rerunning device checks, and spend the time on
the code, a CPU probe of anything you doubt, and the captures.

**A new way to do an existing job is a finding**, even when each line is clean: name the adopted shape from the
tables in this skill's `SKILL.md`. Most High findings in the 14 November 2026 code review were splits of this kind.
So is a reach across a crate boundary through `#[path]`, `include_str!` or a dev-dependency on an example.

## Visual reviews

Look at the captures yourself, and say whether you watched motion or sampled stills, at what size, and which build.
A reviewer that can't play video asks for a frame strip at 10 fps or more over the window in question. Judge each
defining cue separately: good lighting or speed doesn't make up for failed motion. Cover starts from rest, stops,
turns and camera cuts, where onset faults hide.

A timing taken while other agents used the GPU is a tripwire, labelled as taken under load. That is expected, not a
finding; a figure quoted without its load is.

## Failures this engine has already paid for

Look for these first. Each passed its author's own checks.

- **Tuning a mechanism that can't make the cue.** A wake's wave model couldn't form a Kelvin wedge at varying speed,
  and hours of gain, resolution and foam work went into it before a short CPU script showed why.
- **Correct but invisible.** True-to-scale wakes and foam were unreadable at the game camera.
- **Judged in the lab.** A cloud look judged at seconds per frame shipped as a 288 ms fog.
- **A plan that only grows.** A cloud plan reached 399 lines of amendments with no criterion that moved.
- **Trials without a governing question.** Nine cloud method families were tried with no question or stopping
  point.
- **Copying the better-looking prototype.** An earlier implementation looked better but was too heavy: a look bar,
  not a technique.
- **Attractive frames without the behaviour.** Moving texture passed for cloud growth and breakup.
- **Paperwork displacing the defect.** Notes and qualification grew while the visible defect stayed.
- **Verdicts from descriptions.** Techniques endorsed from their write-ups, and critics' passes relayed as fact,
  both proved wrong.
- **Shortcuts that pass at the demo point:** fixed domains, constant depths, hard-coded origins, wrapping
  boundaries, or a local field that replaces the module's other regimes instead of composing with them.
