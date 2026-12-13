# Gate regression procedures (Phase 1B entry conditions)

These scripts are the preserved Phase 1A GUI gate-trial procedures. They are the
regression procedures for the pinned dioxus-desktop 0.7.10 assumptions recorded in
`../GATE_RESULTS.md`: (a) wry `CloseRequested` event ordering / thread-wake reshow
behavior on the X path, and (b) muda tray-menu routing (`use_muda_event_handler`)
on the tray-Quit path. Re-run them on any Dioxus version change or close/tray-path
change before relying on those assumptions in production.

Provenance: copied verbatim from the Phase 1A SDD workspace (historical, uncommitted;
not part of the committed record) (`task1-gui-trials.ps1`, `task2-gui-trials.ps1`)
during Task 5 fix round 1. Only the
path references at the top of each script were adjusted (exe resolved relative to
this directory, outputs written to `task1-out\` / `task2-out\` next to the scripts
instead of the SDD workspace). Trial logic is unchanged.

## Evidence (committed summaries)

- Phase 1A trial-result summaries are committed under `evidence/`:
  `evidence/task1-trial-results.jsonl` (Task 1 GUI trials) and
  `evidence/task2-trial-results.jsonl` (Task 2 tray-Quit scenarios (a)–(c)).
- The trial screenshots (`task1-shots\`, `task2-shots\`) remain historical workspace
  artifacts in the uncommitted SDD workspace and are not copied here. The durable
  summary is the JSONL under `evidence/` together with the committed representative
  PNGs `../results/06-reshow-idle.png` and `../results/07-tray-quit.png`.

## Prerequisites

1. Build the spike app first:

   ```powershell
   cargo build --manifest-path tools/dioxus-spike/Cargo.toml
   ```

2. The scripts launch `tools/dioxus-spike/target/debug/dioxus-spike.exe`
   themselves and drive it via UI Automation on its buttons, in document order:
   0 hub, 1 import, 2 dummy-5000, 3 make-dirty (`未保存状態を作る`),
   4 break-save-dir (`保存先を壊す`), 5 fix-save-dir (`保存先を正常に戻す`).
   They use synthetic mouse input at fixed screen coordinates (Task 2 also uses
   fixed tray coordinates measured on a 1920x1080 desktop), so run them on an
   interactive, unlocked desktop with nothing covering the spike window / tray
   overflow area, and expect full-screen screenshots to be written under
   `task1-out\` / `task2-out\`.

## Scripts and thresholds

Thresholds below are the ones set in GATE_RESULTS.md「フェーズ1B 入口条件」1 and 3.
A one-shot pass is **not** sufficient for either path.

### `task1-gui-trials.ps1` — X-button reshow path (20 trials)

Per trial: launch → make dirty → break save dir → click × → idle 3 s with no input
→ assert process alive, window visible, error text rendered → fix save dir → × →
process exits and `spike-state.json` is recreated.

- **Threshold: 20/20 trials must pass** before any reliance claim is made on the
  X-path reshow mechanism. (Original Phase 1A result: 17/20 — mechanism therefore
  stays best-effort only; see GATE_RESULTS.md item 1.)

### `task2-gui-trials.ps1` — tray-Quit path, scenarios (a)(b)(c)

- (a) normal save dir + dirty → tray Quit → exits, state file updated.
- (b) dirty + broken save dir → tray Quit → stays open with error shown; fix →
  tray Quit → exits.
- (c) X-close with broken save dir → tray left-click → window visible+focused.
  Note: in the original run the window was already reshown by the Task 1
  thread-wake before the click, so (c) confirmed only the end state, not tray-click
  causation (see GATE_RESULTS.md item 2 and entry condition 4).

- **Threshold for (a)(b): each scenario repeated 10 times, all 20 runs must pass**
  (10/10 for (a) and 10/10 for (b), including the state-file and error-text
  assertions) before the tray-Quit path is relied on as the primary exit in
  production. Automation-only failures (flyout/menu not opening under synthetic
  input) may be re-run but must be recorded as such; any app-side failure blocks
  reliance. The original Phase 1A evidence is a single final-verification run per
  scenario, so the repeated-trial requirement is not yet discharged.
- For (c): isolated proof is required by entry condition 4 (window verified hidden
  before the click, thread-wake absent/disabled in that build) before hide-to-tray
  recovery via tray left-click is relied on.
