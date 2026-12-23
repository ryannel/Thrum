# BASELINE-GUARD log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/BASELINE-GUARD/LOG.md`).

- 2026-12-02 WP6 built. The hourly fixture starts and lists `workspace-tests` through `main-check`.
  A one-hour gap holds the scheduled runner beyond the fixture's deadlines. The fixture releases the
  listed PID and verifies that the admitted batch refused the reverse launch and left the latest check result
  unchanged. The two checks-only orders, admitted pass and eight motion verdict cases remain covered.
  Verified on the M3 Max with orchestrate 3.5.1 outside item checks.
  [WP6.1 focused test](../../../.orchestrate/evidence/BASELINE-GUARD/WP6/quiet-dispatch.log) ·
  [WP6.2 full suite, 28 tests](../../../.orchestrate/evidence/BASELINE-GUARD/WP6/exact-baselines-suite.log)

- 2026-12-02 WP6 review repair. The scheduled exact fixture finds the bisect verdict by midpoint revision,
  preserving the legacy route and culprit assertions after orchestrate added an earlier good-revision recheck.
  The two verdict-only cases have their own timing allowance for confirmation. The timed handoff is unchanged.
  Verified on the M3 Max with orchestrate 3.6.0 outside item checks, with no failures or skips in all 28 tests.
  [WP6.1 focused test](../../../.orchestrate/evidence/BASELINE-GUARD/WP6/quiet-dispatch-final.log) ·
  [WP6.2 full suite](../../../.orchestrate/evidence/BASELINE-GUARD/WP6/exact-baselines-suite-final.log) ·
  [Source inspection](../../../.orchestrate/evidence/BASELINE-GUARD/WP6/scheduler-row-audit.md)

- 2026-12-13 WP7 planned. At `bf79042d626d`, workspace-tests passed at 18:06 CET and failed at 18:37
  under load near 100 on 14 cores. The pass case waited for retrying while the verifier reported no
  release at checkpoint 44. `bc9d87616` widened only the verdict-only cases. WP7 replaces elapsed
  waits with checkpoint and FIFO observations and checks when the retry receives its watchdog budget.

- 2026-12-13 WP7. The CPU fixture now holds checkpoint 44 and observes live FIFO tickets and command
  budgets. On Mac at `d4507b835`, both retries stayed queued through logical minute 46 and received
  2700 seconds after publication. All four verdicts, the legacy bisect, all 28 file tests and
  `./dev check` passed. Production timing and pins are unchanged.
  [WP7.1 observations](../../../.orchestrate/evidence/BASELINE-GUARD/WP7/trace.md)

- WP7.1 after review. At `96020b785` each capture reports its compared bytes. Only the final
  byte differs in the mismatch. Ignoring that byte lost confirmation and failed the test.
  The same 20-second parent stall expired checkpoint 44 on both GATE-TIME WP43 and its parent.
  Whether WP43 affected the frequency is unknown. The repair passed the stall, all 28 file tests
  and the item and project checks. [Evidence](../../../.orchestrate/evidence/BASELINE-GUARD/WP7/revision/trace.md)
