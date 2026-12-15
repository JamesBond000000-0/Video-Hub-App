# UI Cross-Cutting Review (Dioxus Desktop)

Date: 2026-12-15
Scope: the desktop UI at `apps/vha-desktop` after the token-based redesign.
Six parallel reviews: accessibility, layout, writing, typography, color, UI polish
(skills from `.agents/skills/`, review subagents, code-level evidence).
Not verified by the reviews: live keyboard walks, window sizes other than 1920x1080,
pixel-level screenshot checks.

Approved order of work: **Batch 1 (low risk, high impact) -> Batch 2 (Japanese/copy) -> Batch 3 (structure/geometry)**.

## Batch 1 - contrast, dark mode, states, selection

### Tokens and contrast (color review)
- `--border`/`--surface` = 1.36:1 light, 1.32:1 dark; `--border-strong` 1.91:1: control
  boundaries are far below the 3:1 UI-component threshold. Add
  `--border-control: #8a909a` (light) / `#66707d` (dark) and use it on `.field`, `.btn`,
  `.tile`, `.chip`, `.person-card`, `.popover`, `.swatch`.
- `.btn-primary:hover` (`filter: brightness(1.1)`) drops white-on-accent to 4.17:1. Use
  `brightness(0.94)` or a darker `--accent-hover` (do not change `--accent`: gate-asserted).
- `--favorite` 4.16/3.88 and `--star` 3.63/3.39 on surface/bg (light). Suggested
  `--favorite: #c2185b`, `--star: #8a6000`.
- `--text-faint` 4.33 on `--bg` light. Suggested `#6a707a`.
- `--ok` has zero consumers: remove it from `app.css` and from the spec's token table.
- `--danger` and `--favorite` are ~10 degrees apart in hue; the favorite re-hue above fixes it.
- `check-token-contrast.ps1` covers 6 pairs only: extend with border-control/surface,
  favorite/surface, star/surface, text-faint/bg, and assert every gated token has an
  explicit dark override (it currently seeds dark from `:root`).

### Dark mode plumbing (UI polish review)
- `data-theme` lives on `.app`, so `html`/`body` keep light `:root` tokens and
  `color-scheme: light`: the viewport scrollbar and overscroll gutter stay light on every
  screen. Fix without JS: add `html:has([data-theme="dark"])` to the dark token block's
  selector list (it out-specifies `:root`) and set `color-scheme: dark` there.

### Typography foundation (typography review)
- Font stack has no CJK face: extend with `"Yu Gothic UI", "Hiragino Sans", "Noto Sans JP", Meiryo`.
- No `lang`: set `lang="ja"` on the root div.
- No base line-height for wrapped Japanese: `body { line-height: 1.6 }` (keep `home.rs`'s
  px line-height: it is virtualizer geometry).

### Interaction states (UI polish review)
- `.chip` has no `:disabled` (disabled chips look enabled): `opacity: .5; cursor: not-allowed`,
  hover for enabled chips, and `.chip.is-capturing { border-color: var(--accent) }`.
- `.icon-btn` has no hover/active: add them; give glyph buttons a fixed box
  (`min-width: 1.5em; text-align: center`) so the star/heart swaps cannot shift 30px rows.
- Control heights differ (`.btn` line-height 1.4, `.btn-icon` 1, `.field` normal): one
  `min-height: 28px` on `.btn, .btn-icon, .field`.
- `.photo-panel` has no elevation: `box-shadow: var(--shadow-2)`.
- `.thumb-*` have no outline/radius: `border-radius: var(--r-sm)` + a 1px inset hairline.
- `.popover` radius (8) vs nested `.swatch` (4) with 8px padding: popover -> `--r-lg`.

### Selection convention (UI polish + layout reviews)
- Selection is drawn four ways and two of them flip 1px -> 2px borders, shifting content
  (`.tile.is-selected`, `.person-card.is-selected`, `.face-tile.is-representative`).
  Unify: keep a 1px transparent border and draw the 2px accent with
  `box-shadow: inset 0 0 0 2px var(--accent)` everywhere. `.person-row.is-active` keeps its fill.

## Batch 2 - Japanese copy and consistency

Gate UIA strings must be updated in the same commits (the scripts find elements by text).

- **Persons is an English island** (`persons.rs:1029-1069` etc.): titles, "Back to Home",
  "Recluster", "Recalculate attributes", "Merge people", card/panel copy. Gates matching
  these: task10-persons, task11/13/14/15/17/18/21 (Back to Home / Persons).
- **Error dialog chrome**: "Error" title (`app.rs:462` etc.) + "OK" button (`app.rs:2375`) ->
  「エラー」/「閉じる」. Gates: task13:1229, task18:1613 count "Error";
  task5:355, task5fix1:324, task7-close:332, task7-flush:176, task8:455/472 click "OK".
- **Mixed fragments**: statistics "5 per video" etc. (`statistics.rs:242-316`; task12:472-481/554
  reimplements those formats); home "{n} selected", "Select all visible", "Clear", "Home",
  "already exists" (`home.rs:90, 3533-3800`).
- **No-hub empty state** duplicated and unhelpful (`home.rs:2818`, `persons.rs:1115`): one
  Japanese line + a 「ハブを開く」 action.
- **Settings language row** "言語 (language): " (`settings.rs:1666`): 「言語:」.
  Gates find the combo by "language" (task6-settings:186, task6-loadfail:71).
- **Merge action has four names** (`persons.rs:1067/1098/1249/1572`): standardize on 統合.
  Gate task10-persons:1201/1241-1264/1336-1381.
- **Wizard placeholder** is a rule, not an example (`wizard.rs:376`): placeholder 「例: 私のハブ」,
  helper 「英数字とスペースが使えます」.

## Batch 3 - structure and geometry

Geometry changes require updating constants, the virtualizer math and unit tests together,
then re-baselining the gate scripts (task16/18/19/20 hardcode dimensions).

- **4x240 fixed grid is clipped** (`home.rs` GRID_COLUMNS/TILE_W, `overflow-x: hidden`): at an
  800x600 window columns 2-4 are unreachable. Measure the scroller (a ResizeObserver exists
  for Filmstrip) and feed one column count to CSS + virtualizer; interim `overflow-x: auto`.
- **Toolbar rows cannot wrap** (`.toolbar-row` has no `flex-wrap`; `.btn` no `flex:none`;
  `.search-input` no `min-width:0`): search + count + 9 view buttons overflow. Same for the
  header nav and `.photo-toolbar`.
- **Grid viewport is a fixed 5 rows (840px)** (`VISIBLE_ROWS`): nested scrollbars on the
  default window, wasted height on tall windows. Measure available height.
- **Fixed rails collapse the grid** (`.sidebar` 220, `.details-pane` 320, middle
  `min-width: 0`): clamp the rails and give the middle a real min-width; collapse details
  below a container width.
- **Persons uses `calc(100vh - 170px)`** (`persons.rs:1015`): make `main` a full-height flex
  column and let persons scroll inside it.
- **`--fs-xs` is 11px** (kanji below the 12px floor): rem tokens with xs = 12px, then recheck
  `GRID_ROW_H`/`FILES_ROW_H` and re-baseline.
- **`main` centers text** (`app.rs:2380`): home inherits it, so captions and labels are
  centered; center only the empty state.
- **Headings bypass the scale**: h2/h3 raw, `.panel-title` has no size. Map to tokens.

## Smaller items carried from the task reviews
(from the redesign ledger, still open)
- `.swatch` 16px click target (fixed to 24px in the final fix wave; the white-swatch border and
  `--shadow-1` dark override remain).
- `.btn-primary:hover` contrast (batch 1 above).
- Remaining static inline styles in `home.rs` (~115 sites) - partially addressed by later tasks;
  a `filter-row` class would remove ~6 immediately.
- `settings.rs` selects and the notes textarea were left native while persons selects use `.field`.
