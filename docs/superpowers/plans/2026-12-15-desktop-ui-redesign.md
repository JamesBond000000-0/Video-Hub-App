# Desktop UI Redesign Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the Dioxus desktop app's ad-hoc inline styling with a token-based global stylesheet, a refreshed visual language, real interaction states and complete dark mode - without changing behavior.

**Architecture:** One plain-CSS file (`apps/vha-desktop/assets/app.css`) loaded once via `document::Stylesheet { href: asset!("/assets/app.css") }`, organized tokens → base → primitives → screen sections. The root element carries `data-theme`, tokens live on `:root` (light) and are overridden under `[data-theme="dark"]`. Screens migrate one slice at a time; inline styles survive only for Rust-computed geometry and data-driven colors.

**Tech Stack:** Rust, Dioxus 0.7.10 (desktop), plain CSS custom properties, PowerShell gate-regression scripts.

**Spec:** `docs/superpowers/specs/2026-12-15-desktop-ui-redesign-design.md`

## Global Constraints

- Applies to `apps/vha-desktop` only. The Angular app in `src/` is untouched.
- Stylesheet path: `apps/vha-desktop/assets/app.css`, embedded via `include_str!` and rendered as `document::Style { "{APP_CSS}" }` (never `asset!()` - it does not load without the dx CLI).
- No CSS framework or preprocessor, no webfonts; system font stack from the spec.
- Inline styles beat classes: every migrated site must drop the inline property it replaces.
- Keep inline: virtualizer geometry, popover position, photo zoom sizes, and data-driven colors (tag palette, person colors).
- No new keyboard focusability; only `:focus-visible` styling for elements already focusable.
- Geometry changes update constants, spacer math and unit tests in the same task, and re-baseline the gate scripts that hardcode dimensions.
- Light theme is the default; dark must be complete on every migrated screen.
- Text contrast stays WCAG AA (4.5:1) in both themes.
- Do not change layout structure, navigation, copy or interaction behavior.
- stylelint is NOT part of verification: the repo's `.stylelintrc` uses rules removed in stylelint 16 and would fail on any file.

## Review Focus

1. **Dark-mode leftovers** - a screen still hardcoding light colors looks broken in dark mode. Pinned by: the per-slice hex-literal grep + dark screenshot step in every migration task.
2. **Text contrast on new surfaces** - muted/faint text drifting below AA. Pinned by: `check-token-contrast.ps1` in Task 1.
3. **Inline properties silently overriding new classes** - a class looks applied but the old inline value wins. Pinned by: the per-slice inline-style grep step + manual toggle check.
4. **Geometry drift after rescaling** - virtualizer offsets rounding wrong or rows clipping. Pinned by: Task 11's unit tests, scroll-to-end check and gate re-baseline.
5. **Native controls staying light in dark mode** - selects/checkboxes/scrollbars ignoring the theme. Pinned by: `color-scheme` in Task 1 tokens + dark screenshots in Tasks 2 and 4.

---

### Task 1: Design tokens, base layer and contrast check

**Files:**
- Create: `apps/vha-desktop/assets/app.css`
- Create: `apps/vha-desktop/gate-regression/check-token-contrast.ps1`

**Interfaces:**
- Produces (used by every later task): tokens `--bg --surface --surface-2 --border --border-strong --text --text-muted --text-faint --accent --accent-weak --on-accent --danger --danger-weak --favorite --star --ok --media-bg --sp-1..--sp-8 --r-sm --r-md --r-lg --r-pill --fs-xs --fs-sm --fs-md --fs-lg --fs-xl --fs-2xl --font-ui --font-mono --shadow-1 --shadow-2 --t-fast`.

- [ ] **Step 1: Write the failing contrast check**

Create `apps/vha-desktop/gate-regression/check-token-contrast.ps1`: parse `assets/app.css` for `--name: #rrggbb;` declarations inside `:root` and `[data-theme="dark"]` blocks (regex, per block), compute WCAG contrast ratios, and assert AA 4.5:1 for each pair in both themes: `text/bg`, `text/surface`, `text-muted/surface`, `text-faint/surface`, `on-accent/accent`, `danger/danger-weak`. Print a table `pair  ratio  theme  PASS/FAIL` and `exit 1` if any pair fails or a token is missing.

- [ ] **Step 2: Run it to verify it fails**

Run: `pwsh -File apps/vha-desktop/gate-regression/check-token-contrast.ps1`
Expected: FAIL - `assets/app.css` not found.

- [ ] **Step 3: Create `app.css` with tokens and the base layer**

Token values exactly as the spec's table (`docs/superpowers/specs/2026-12-15-desktop-ui-redesign-design.md` §3), light under `:root`, dark overrides under `[data-theme="dark"]`, plus:

```css
:root { color-scheme: light; }
[data-theme="dark"] { color-scheme: dark; }
* { box-sizing: border-box; }
html, body { margin: 0; background: var(--bg); color: var(--text); font-family: var(--font-ui); }
:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
::selection { background: var(--accent-weak); }
::-webkit-scrollbar { width: 10px; height: 10px; }
::-webkit-scrollbar-thumb { background: var(--border-strong); border-radius: var(--r-pill); }
::-webkit-scrollbar-track { background: transparent; }
```

Nudge individual hex values only if the contrast check demands it - and keep the semantic intent (e.g. darken `--text-muted`, don't change `--accent` hue).

- [ ] **Step 4: Run the check to verify it passes**

Run: `pwsh -File apps/vha-desktop/gate-regression/check-token-contrast.ps1`
Expected: PASS for all 12 pairs, exit 0.

- [ ] **Step 5: Commit**

```bash
git add apps/vha-desktop/assets/app.css apps/vha-desktop/gate-regression/check-token-contrast.ps1
git commit -m "feat(desktop-ui): add design tokens, base layer and contrast check"
```

---

### Task 2: Load the stylesheet, theme the root, migrate the shell

**Files:**
- Modify: `apps/vha-desktop/src/app.rs` (root div ~1958-2017, header ~2253-2362)
- Modify: `apps/vha-desktop/assets/app.css` (primitives section)

**Interfaces:**
- Consumes: Task 1 tokens.
- Produces: `.app`, `.app-header`, `.toolbar`, `.toolbar-row`, `.btn`, `.btn-primary`, `.btn-ghost`, `.btn-icon`, `.btn-danger`, `.error-box`, `.meta`, `.title-lg`.

- [ ] **Step 1: Record the baseline**

Run: `Select-String -Path apps/vha-desktop/src/app.rs -Pattern 'style:' | Measure-Object | Select-Object -ExpandProperty Count`
Expected: `9` (record it; the target after migration is 0 color literals, computed styles only - here 0).

- [ ] **Step 2: Add the CSS primitives**

In `app.css`: `.app` (root surface: `min-height: 100vh; padding: var(--sp-5); background: var(--bg); color: var(--text); font-family: var(--font-ui);`), `.app-header` (flex row, gap `--sp-5`, border-bottom `1px solid var(--border)`, padding-bottom `--sp-4`), `.toolbar-row`, `.btn` family (one padding rhythm `var(--sp-2) var(--sp-5)`, radius `--r-sm`, border `1px solid var(--border)`, background `var(--surface)`, plus `:hover` `--surface-2`, `:active`, `:disabled` 0.5 opacity, `:focus-visible` ring), `.btn-primary` (`--accent`/`--on-accent`), `.btn-ghost` (transparent, no border), `.btn-icon` (compact), `.btn-danger` (`--danger`), `.error-box` (`--danger-weak` bg, `--danger` border/text, radius `--r-md`, padding `--sp-5`), `.meta` (`--text-muted`, `--fs-sm`).

- [ ] **Step 3: Migrate `app.rs`**

- Add `use dioxus::document;`, a module-level `const APP_CSS: &str = include_str!("../assets/app.css");`, and inside `rsx!` before the root div: `document::Style { "{APP_CSS}" }`.
- Delete the `root_style` variable; the root div becomes `div { class: "app", "data-theme": if dark_now { "dark" } else { "light" }, tabindex: "0", autofocus: true, ... }` keeping `onmounted`/`onkeydown` untouched.
- Header: title span → `.app-header` child with `--fs-xl` bold; unstyled nav buttons → `.btn .btn-ghost`; progress row → `.toolbar-row` + `.meta` for the progress text; Cancel → `.btn`; error banner → `.error-box`.

- [ ] **Step 4: Verify compilation and no color literals left**

Run: `cargo check --manifest-path apps/vha-desktop/Cargo.toml`
Expected: PASS.
Run: `Select-String -Path apps/vha-desktop/src/app.rs -Pattern 'style:.*#[0-9a-fA-F]{3}'`
Expected: no matches.

- [ ] **Step 5: Run the shell smoke gate**

Run: `cargo build --manifest-path apps/vha-desktop/Cargo.toml` then `pwsh -File apps/vha-desktop/gate-regression/task2-shell-smoke.ps1`
Expected: PASS (artifacts in `apps/vha-desktop/gate-regression/task2-out/` or the script's usual output; inspect the PNG).

- [ ] **Step 6: Light + dark visual check**

Run: `cargo run --manifest-path apps/vha-desktop/Cargo.toml`, capture the shell in light, toggle dark in Settings, capture again; save both to `apps/vha-desktop/gate-regression/ui-redesign/task2-shell-light.png` / `task2-shell-dark.png`. Expected: readable in both; header, progress and error styles consistent.

- [ ] **Step 7: Commit**

```bash
git add apps/vha-desktop/src/app.rs apps/vha-desktop/assets/app.css apps/vha-desktop/gate-regression/ui-redesign/task2-shell-light.png apps/vha-desktop/gate-regression/ui-redesign/task2-shell-dark.png
git commit -m "feat(desktop-ui): load global stylesheet and migrate app shell"
```

---

### Task 3: Migrate the wizard and photo viewer

**Files:**
- Modify: `apps/vha-desktop/src/wizard.rs` (UI ~369-597)
- Modify: `apps/vha-desktop/src/photo_viewer.rs` (UI ~117-252)
- Modify: `apps/vha-desktop/assets/app.css` (screen section)

**Interfaces:**
- Consumes: `.btn`, `.btn-primary`, `.toolbar`, `.meta`, tokens.
- Produces: `.screen-narrow`, `.field`, `.field--sm`, `.folder-row`, `.photo-overlay`, `.photo-panel`, `.photo-stage`.

- [ ] **Step 1: Record the baseline**

Run: `Select-String -Path apps/vha-desktop/src/wizard.rs,apps/vha-desktop/src/photo_viewer.rs -Pattern 'style:' | Measure-Object | Select-Object -ExpandProperty Count`
Expected: `22` (16 + 4 + 2 interpolated).

- [ ] **Step 2: Add the CSS**

`.screen-narrow` (max-width 640px, margin auto, text-align left), `.field` (border `1px solid var(--border)`, radius `--r-sm`, padding `var(--sp-2) var(--sp-3)`, background `var(--surface)`, focus ring), `.field--sm` (width 64px, margin `0 var(--sp-2)`), `.folder-row` (flex, gap `--sp-2`, word-break break-all path), `.photo-overlay` (fixed inset 0, background `rgba(0,0,0,.85)`), `.photo-panel` (`--surface` bg on dark via `--media-bg`? use `background: var(--surface); color: var(--text); border: 1px solid var(--border); border-radius: var(--r-lg)` - the panel is chrome, the stage is media), `.photo-stage` (`--media-bg` background).

- [ ] **Step 3: Migrate both files**

Wizard: container → `.screen-narrow`; text input → `.field`; the four number inputs → `.field .field--sm`; folder buttons → `.btn`, path spans → `.folder-row`; action buttons → `.btn` / `.btn-primary` (`font-size` from tokens, no inline). Photo viewer: overlay → `.photo-overlay`; panel → `.photo-panel`; stage → `.photo-stage`; toolbar buttons → `.btn .btn-ghost`. Keep `stage_style` / `img_style` (zoom sizes) inline.

- [ ] **Step 4: Verify**

Run: `cargo check --manifest-path apps/vha-desktop/Cargo.toml`
Run: `Select-String -Path apps/vha-desktop/src/wizard.rs,apps/vha-desktop/src/photo_viewer.rs -Pattern 'style:.*#[0-9a-fA-F]{3}'`
Expected: no matches.

- [ ] **Step 5: Gate + screenshots**

`pwsh -File apps/vha-desktop/gate-regression/task5-wizard-smoke.ps1` and `pwsh -File apps/vha-desktop/gate-regression/task13-photo-viewer.ps1`; then light+dark screenshots into `gate-regression/ui-redesign/task3-*.png`.

- [ ] **Step 6: Commit**

```bash
git add apps/vha-desktop/src/wizard.rs apps/vha-desktop/src/photo_viewer.rs apps/vha-desktop/assets/app.css apps/vha-desktop/gate-regression/ui-redesign
git commit -m "feat(desktop-ui): migrate wizard and photo viewer to classes"
```

---

### Task 4: Migrate settings

**Files:**
- Modify: `apps/vha-desktop/src/settings.rs` (UI block ~1654-2790)
- Modify: `apps/vha-desktop/assets/app.css`

**Interfaces:**
- Consumes: `.btn`, `.field`, `.error-box`, `.meta`, tokens.
- Produces: `.screen`, `.section`, `.toggle-row`, `.chip`, `.chip.is-capturing`.

- [ ] **Step 1: Baseline** - `Select-String -Path apps/vha-desktop/src/settings.rs -Pattern 'style:' | Measure-Object` (record count).

- [ ] **Step 2: CSS** - `.screen` (max-width 640, margin auto), `.section` (margin-bottom `--sp-5`), `.toggle-row` (flex, align center, gap `--sp-2`, margin-bottom `--sp-3`, cursor pointer), `.chip` (mono `--fs-sm`, radius `--r-pill`, padding `var(--sp-1) var(--sp-3)`, background `var(--surface-2)`, color `var(--text)`, min-width 28px, text-align center), `.chip.is-capturing` (`--accent` / `--on-accent`).

- [ ] **Step 3: Migrate** - all ~21 checkbox rows → `.toggle-row`; number inputs → `.field .field--sm` (unify the 72px threshold to 64px); text inputs → `.field` with `.field--md` (width 320px) - add that modifier; buttons → `.btn`; shortcut chips: replace `chip_style`/`row_style` computed strings with `.chip` + `.is-capturing` and `.toggle-row`/`.section` (delete the format! strings and the comment about the interpreter if it no longer applies); error/warning text → `.error-box` / a `.text-danger` utility (`color: var(--danger)`).

- [ ] **Step 4: Verify** - `cargo check`; hex grep on `settings.rs` → no matches.

- [ ] **Step 5: Gate + screenshots** - `pwsh -File apps/vha-desktop/gate-regression/task6-settings-smoke.ps1`, light+dark screenshots (dark matters most here - native checkboxes/selects).

- [ ] **Step 6: Commit** - `git commit -m "feat(desktop-ui): migrate settings screen"`

---

### Task 5: Migrate statistics

**Files:**
- Modify: `apps/vha-desktop/src/statistics.rs` (~363-411)
- Modify: `apps/vha-desktop/assets/app.css`

**Interfaces:**
- Consumes: `.screen`, `.section`, `.meta`.
- Produces: `.stat-grid`, `.stat-table`, `.stat-heading`.

- [ ] **Step 1: Baseline** - count `style:` in `statistics.rs`.
- [ ] **Step 2: CSS** - `.stat-grid` (flex, gap `--sp-7`, wrap, margin-top `--sp-6`), `.stat-table` (`border-collapse: collapse`, `td` padding `--sp-1 0 --sp-1 var(--sp-7)`, text-align right, tabular-nums), `.stat-heading` (padding-top `--sp-7`, font-weight 600).
- [ ] **Step 3: Migrate** - replace the inline divs/tables at 363-411; keep the existing Japanese labels and structure.
- [ ] **Step 4: Verify** - `cargo check`; hex grep → none (file has no colors today, confirm 0 styles).
- [ ] **Step 5: Gate** - `pwsh -File apps/vha-desktop/gate-regression/task12-statistics.ps1` + light/dark screenshots.
- [ ] **Step 6: Commit** - `git commit -m "feat(desktop-ui): migrate statistics screen"`

---

### Task 6: Migrate tags

**Files:**
- Modify: `apps/vha-desktop/src/tags.rs`
- Modify: `apps/vha-desktop/assets/app.css`

**Interfaces:**
- Consumes: `.btn`, `.field`.
- Produces: `.chip-tag`, `.chip-tag.is-armed`, `.tray`.

- [ ] **Step 1: Baseline** - count `style:` in `tags.rs`.
- [ ] **Step 2: CSS** - `.chip-tag` (radius `--r-pill`, padding `var(--sp-1) var(--sp-3)`, `--fs-sm`; background/color stay inline from data), `.chip-tag.is-armed` (outline 2px `--danger`), `.tray` (flex wrap gap `--sp-2`).- [ ] **Step 3: Migrate** - shape/typography to classes; keep data-driven `background`/`color` inline (allowlisted); delete-mode button → `.btn .btn-danger` + `.is-armed` toggle instead of the one-off `#ff9999`.
- [ ] **Step 4: Verify** - `cargo check`; hex grep allowlist: only tag color values.
- [ ] **Step 5: Gate** - `pwsh -File apps/vha-desktop/gate-regression/task11-tags.ps1` + screenshots.
- [ ] **Step 6: Commit** - `git commit -m "feat(desktop-ui): migrate tags tray"`

---

### Task 7: Migrate persons

**Files:**
- Modify: `apps/vha-desktop/src/persons.rs`
- Modify: `apps/vha-desktop/assets/app.css`

**Interfaces:**
- Consumes: `.btn`, `.btn-danger`, `.field`, `.title-lg`.
- Produces: `.panel`, `.panel-title`, `.group-row`, `.person-card` (+ `.is-selected`, `.is-hidden`), `.face-tile` (+ `.is-representative`, `.is-selected`, `.is-excluded`), `.merge-bar`, `.thumb-sm` (36px), `.thumb-md` (72px), `.thumb-lg` (140px).

- [ ] **Step 1: Baseline** - count `style:` in `persons.rs`.
- [ ] **Step 2: CSS** - as listed; selection uses `--accent` for border and ring (2px everywhere - the 3px face ring becomes 2px), de-emphasis opacity `0.6` for both hidden person and excluded face, `.panel` = `border: 1px solid var(--border); border-radius: var(--r-md); padding: var(--sp-4); margin-top: var(--sp-5); background: var(--surface)`.
- [ ] **Step 3: Migrate** - `card_style` / `face_style` format! strings → class lists built from bools (keep the string builder pattern: `let mut classes = "person-card"; if selected { classes.push_str(" is-selected") }`); thumb sizes → `.thumb-*`; merge bar armed buttons → `.btn-danger.is-armed`.
- [ ] **Step 4: Verify** - `cargo check`; hex grep → none (all colors become classes/tokens).
- [ ] **Step 5: Gate** - `pwsh -File apps/vha-desktop/gate-regression/task10-persons.ps1` + light/dark screenshots.
- [ ] **Step 6: Commit** - `git commit -m "feat(desktop-ui): migrate persons screen"`

---

### Task 8: Home - toolbar, sidebar, filters and search inputs

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (toolbar/chips ~1407-1429, filter panel ~3512-3600, sidebar ~3773-3920)
- Modify: `apps/vha-desktop/assets/app.css`

**Interfaces:**
- Consumes: `.btn`, `.btn-icon`, `.toolbar`, `.field`.
- Produces: `.sidebar`, `.filter-panel`, `.filter-chip`, `.search-input`, `.person-row` (+ `.is-active`).

- [ ] **Step 1: Baseline** - count `style:` in `home.rs` (expected ~144).
- [ ] **Step 2: CSS** - `.sidebar` (width 220px, border-right `1px solid var(--border)`, padding `--sp-4`, overflow-y auto), `.filter-panel` (border `1px solid var(--border)`, radius `--r-md`, padding `--sp-4`), `.filter-chip`, `.search-input` (unify the three widths and 4/6px paddings to `.field`), `.person-row` (border 1px transparent; `.is-active` → `--accent-weak` bg + `--accent` border).
- [ ] **Step 3: Migrate** - these sections only; leave tiles/details/full view for Tasks 9-10.
- [ ] **Step 4: Verify** - `cargo check`; hex grep on the touched ranges (use `Select-String -Path home.rs -Pattern ... | Where-Object LineNumber -lt 3920` style filtering, allowlist data colors).
- [ ] **Step 5: Gate** - `pwsh -File apps/vha-desktop/gate-regression/task4-home-smoke.ps1` + `task15-sorting-filters.ps1` + screenshots.
- [ ] **Step 6: Commit** - `git commit -m "feat(desktop-ui): migrate home toolbar, sidebar and filters"`

---

### Task 9: Home - grid tiles, file rows and state toggles

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (tiles ~1544-1767, ~4024-4060, ~4309-4466)
- Modify: `apps/vha-desktop/assets/app.css`

**Interfaces:**
- Consumes: `.chip`, `.meta`, `.thumb-*`.
- Produces: `.tile` (+ `.is-selected`, `.is-batch`), `.tile-caption`, `.meta-mono`, `.icon-btn`, `.heart` (+ `.is-on`), `.star` (+ `.is-lit`), `.up-glyph`.

- [ ] **Step 1: Baseline** - count `style:` in `home.rs` (record delta from Task 8).
- [ ] **Step 2: CSS** - `.tile` (border `1px solid var(--border)`, radius `--r-md`, background `var(--surface)`, padding `--sp-2`, transition `--t-fast`; `:hover` border `--border-strong`), `.tile.is-selected` (2px `--accent`), `.tile.is-batch` (2px `--accent` + badge), `.tile-caption` (overflow hidden, text-overflow ellipsis, white-space nowrap), `.meta-mono` (mono, `--fs-xs`, `--text-muted`), `.icon-btn` (border none, background transparent, padding `0 var(--sp-1)`), `.heart.is-on` (`--favorite`), `.star.is-lit` (`--star`).
- [ ] **Step 3: Migrate** - tile shells; captions; heart/star toggles (conditional colors → class toggles); selection borders → `.is-selected` / `.is-batch` (drop the green `#2e7d32` border in favor of accent); the up-tile keeps its 48px glyph via a `.up-glyph` class.
- [ ] **Step 4: Verify** - `cargo check`; hex grep allowlist (data colors only).
- [ ] **Step 5: Gate** - `task16-folders-files.ps1`, `task17-metadata.ps1` + light/dark grid screenshots.
- [ ] **Step 6: Commit** - `git commit -m "feat(desktop-ui): migrate home grid tiles and file rows"`

---

### Task 10: Home - details pane, full view and popovers

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (details ~4715-4800, full view ~4002-4608, popover ~4773-4793)
- Modify: `apps/vha-desktop/assets/app.css`

**Interfaces:**
- Consumes: `.btn`, `.chip`, `.meta`.
- Produces: `.details-pane`, `.full-view`, `.full-strip`, `.popover`, `.swatch`.

- [ ] **Step 1: Baseline** - count `style:` in `home.rs` (record; target: only computed geometry remains).
- [ ] **Step 2: CSS** - `.details-pane` (width 320px, border-left `1px solid var(--border)`, padding `--sp-4`), `.full-view` (media surfaces use `--media-bg`), `.full-strip`, `.popover` (background `var(--surface)`, border `1px solid var(--border)`, radius `--r-md`, shadow `var(--shadow-1)`), `.swatch` (16px square, radius `--r-sm`, border `1px solid var(--border)`).
- [ ] **Step 3: Migrate** - keep the virtualizer geometry strings (`FULL_*`, strip widths, click fractions) inline; everything else to classes.
- [ ] **Step 4: Verify** - `cargo check`; hex grep filtered to these ranges - only data-driven colors remain.
- [ ] **Step 5: Gate** - `task18-full-view.ps1`, `task19-details-views.ps1`, `task20-seek-scrub.ps1` + screenshots.
- [ ] **Step 6: Commit** - `git commit -m "feat(desktop-ui): migrate home details pane, full view and popovers"`

---

### Task 11: Rescale home geometry and re-baseline the gates

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (constants 1107-1187, spacer math 1197-1328 and 3282-3327, unit tests 5175-5457)
- Modify: `apps/vha-desktop/gate-regression/task16-folders-files.ps1` (866-884, 1049-1060)
- Modify: `apps/vha-desktop/gate-regression/task18-full-view.ps1` (98-102, ~620, 1375-1376, 867-878)
- Modify: `apps/vha-desktop/gate-regression/task19-details-views.ps1` (114-115, 1113)
- Modify: `apps/vha-desktop/gate-regression/task20-seek-scrub.ps1` (103-105, 1187-1190)

**Interfaces:**
- Consumes: the migrated screens from Tasks 8-10.
- Produces: final constant values recorded in `apps/vha-desktop/gate-regression/ui-redesign/geometry-notes.md`.

- [ ] **Step 1: Write down the target values**

Run the app, inspect the migrated screens, and pick the final constants. Candidates (adjust against screenshots): `GRID_ROW_H` 195→~204, `FILM_ROW_H` 185→~192, `FILES_ROW_H` 30→32, `DETAILS_ROW_H` 390→~400, `DETAILS2_ROW_H` 440→~452. `TILE_W`, `GRID_COLUMNS`, `FULL_*` stay unless a screenshot proves otherwise. Record the chosen values and the reason in `geometry-notes.md`.

- [ ] **Step 2: Run the virtualizer tests before the change**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml -p vha-desktop grid_geometry_per_mode`
Expected: PASS on the old values.

- [ ] **Step 3: Update constants and the tests that assert them**

Change each constant in `home.rs` and every test listed in the geometry report at once: `grid_geometry_per_mode` (5284-5301), `full_constants_and_per_row_derivation` (5303-5318), `full_row_height_at_screen_edges` (5320-5332), `full_prefix_heights_start_at_zero_and_sum_heights` (5334-5349), `full_visible_window_boundaries_overscan_and_clamping` (5351-5383), `full_thumb_index_at_maps_strip_row_and_fraction_with_clamping` (5385-5414), `full_mode_geometry_and_folder_stage_exclusion` (5416-5427), `full_block_height_budget_matches_prefix_sum_model` (5429-5457). Spacer math must stay exact - whole-pixel row heights only.

- [ ] **Step 4: Run the full test suite**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml`
Expected: PASS, all tests.

- [ ] **Step 5: Scroll-to-end check**

Run the app with a hub large enough to scroll, jump to the last row, confirm no gap/overlap at the bottom and that clicking the last row works.

- [ ] **Step 6: Re-baseline the gate scripts**

Update the hardcoded dimensions in the four scripts (files/lines above) and re-run each; inspect their screenshots.
Run: `pwsh -File apps/vha-desktop/gate-regression/task16-folders-files.ps1` (and 18, 19, 20)
Expected: PASS.

- [ ] **Step 7: Commit**

```bash
git add apps/vha-desktop/src/home.rs apps/vha-desktop/gate-regression
git commit -m "feat(desktop-ui): rescale home geometry and re-baseline gates"
```
