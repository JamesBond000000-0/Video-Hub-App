# Desktop UI Redesign (Dioxus) Design

Date: 2026-12-15
Branch: current worktree (`crisp-planet`)
Applies to: `apps/vha-desktop` only (the Dioxus desktop app). The Angular
frontend in `src/` is untouched.

## Intent

The Dioxus desktop UI was ported from the Angular app with every style as an
inline `style:` string (~300 sites across 22k lines, zero CSS files). There is
no design system: colors, spacing and type sizes are ad-hoc per screen, almost
no interaction states exist (no hover/focus/active/disabled styling, no
transitions), and dark mode only swaps the root background/text color while
everything else is hardcoded light. The goal is a **bold visual refresh**
driven by a token-based global stylesheet: one modern palette and type scale,
consistent spacing/radii/elevation, real interaction states, and complete
dark-mode support - without changing layout structure, navigation or
behavior.

## Goals

- One global stylesheet with design tokens (CSS custom properties) and
  reusable component classes, loaded by the Dioxus app.
- A refreshed visual language: new palette, type scale, spacing rhythm,
  radii, subtle elevation, 120 ms transitions.
- First-class dark mode: every screen readable in both themes, switched by
  one attribute.
- Unified selection/accent semantics; distinct semantic colors for
  danger, favorite and star.
- Keyboard accessibility: a visible `:focus-visible` ring on every element
  that is already focusable (extending focusability to mouse-only elements
  is a separate follow-up project, see Non-goals).
- Geometry may be rescaled: fixed dimensions (virtualizer row heights,
  tile widths, thumb sizes) may follow the new spacing/type scale, with
  the virtualizer math, spacer calculations and unit tests updated
  accordingly.
- Migrate every UI screen: `app.rs`, `home.rs`, `settings.rs`,
  `persons.rs`, `tags.rs`, `statistics.rs`, `wizard.rs`, `photo_viewer.rs`.
- Keep `cargo check`/`cargo test` green and the existing gate-regression
  flows passing; screenshot-verify each slice in light and dark.

## Non-goals

- No change to layout structure, navigation, copy or interaction behavior.
- No changes to the Angular app in `src/` (its SCSS stays as is).
- No CSS framework or preprocessor (no Tailwind, no SCSS build step):
  plain CSS with custom properties.
- No restyling of native dialogs (`rfd` file pickers) or OS window chrome.
- No animations beyond simple transitions; no motion redesign.
- No Rust component extraction beyond CSS classes (e.g. a real
  `Button` component is a possible follow-up, not this project).
- The `shortcuts.rs` screen is non-UI today; it is out of scope unless it
  gains a view.
- No new keyboard focusability: elements that are mouse-only today (tag
  chips, color swatches, overlay close targets, some toolbar segments) stay
  that way. Extending `tabindex` + Enter/Space handling to them changes
  behavior and tab order, and deserves its own project with its own gates.

## Anti-goals

- A prettier UI that regresses readability: text contrast must stay at
  WCAG AA in both themes.
- A big-bang change that cannot be verified screen by screen.
- Two systems drifting apart: `app.css` must not become a dumping ground of
  per-screen overrides - screen-specific rules live only where a primitive
  genuinely cannot express the pattern.
- Breaking the desktop app's functional flows (scan, open, play, edit,
  close/save) for visual gain.

## Constraints

- Dioxus 0.7.10. Inline styles and `class:` coexist; when both set the same
  property the inline value wins, so each migrated site must drop the inline
  property it replaces (migration is otherwise safe to do incrementally).
- Rust-computed styles must stay inline: virtualizer geometry
  (`home.rs`), popover position, zoom styles (`photo_viewer.rs`), and
  data-driven colors (tag palette, person/tag colors from the hub data).
  This is about *how* the values are applied; the values themselves may
  change (see "Geometry" below).
- Offline app: system font stack only, no webfont assets.
- Windows/WebView2 is the primary target, but the CSS must stay
  cross-platform safe (no exotic selectors).
- The app currently defaults to the light theme (`settings.dark`); keep
  light as the default and make dark a complete alternative.

## Approaches considered

- **A. Stay inline-only.** Introduce Rust token constants and style helper
  functions. Smallest diff, no asset pipeline changes, but inline styles can
  never express `:hover`, `:focus`, `:disabled`, media queries or
  transitions - dark mode would remain per-element manual branching. Rejected
  as the end state.
- **B. Hybrid: one global CSS file + tokens (chosen).** Define tokens and
  primitive classes in `app.css`, keep inline only for computed geometry and
  data-driven colors. Gets real interaction states, dark mode and a design
  system with a small, incremental, screen-by-screen risk profile.
- **C. Full CSS migration.** Every literal becomes a class. Cleanest end
  state but touches all ~300 sites at once with high regression risk, and is
  unreachable anyway because computed geometry and data colors must stay
  inline. Rejected.

## Design

### 1. Asset pipeline

- Stylesheet lives at `apps/vha-desktop/assets/app.css`.
- Embedded at compile time, not loaded by URL: `const APP_CSS: &str =
  include_str!("../assets/app.css");` in `app.rs`, rendered once in the root
  rsx as `document::Style { "{APP_CSS}" }` (`dioxus::document::Style` takes
  inline contents as a single text node).
- `document::Stylesheet { href: asset!("/assets/app.css") }` was the first
  attempt and was rejected: without the dx CLI a cargo build resolves the
  asset to its absolute Windows source path, which WebView2 does not load -
  verified by pixel sampling (the app rendered unstyled white). Embedding
  works identically in dev, in the gate-script exe, and in the packaged app.
- No other CSS files. Sections inside `app.css`, in order: tokens, base,
  primitives, screen sections.

### 2. Theme switching

- The root div (already the single wrapper in `app.rs`) carries
  `data-theme="light" | "dark"` derived from the existing `dark_now` signal,
  replacing the current `root_style` if/else.
- Tokens are defined on `:root` (light values) and overridden under
  `[data-theme="dark"]`. No `prefers-color-scheme` handling: the app's own
  setting wins.

### 3. Tokens (draft values; refine during implementation)

Colors - light:

| Token | Value | Use |
|---|---|---|
| `--bg` | `#f6f7f9` | app background |
| `--surface` | `#ffffff` | panels, tiles, dialogs |
| `--surface-2` | `#eef0f3` | chips, subtle fills, hover fill |
| `--border` | `#d9dde3` | default borders/dividers |
| `--border-strong` | `#b6bcc5` | emphasized outlines |
| `--text` | `#16181c` | primary text |
| `--text-muted` | `#5b616b` | secondary text |
| `--text-faint` | `#8a909a` | hints, placeholders |
| `--accent` | `#4c6ef5` | selection, links, primary actions |
| `--accent-weak` | `#e4e9ff` | selected/active fills |
| `--on-accent` | `#ffffff` | text on accent |
| `--danger` | `#d32f2f` | errors, destructive |
| `--danger-weak` | `#fdecea` | error banner fill |
| `--favorite` | `#e63757` | favorite heart |
| `--star` | `#b07d00` | lit star |
| `--ok` | `#2e7d32` | success/confirm |
| `--media-bg` | `#0d0f12` | video/photo letterbox (both themes) |

Dark overrides: `--bg: #14161a`, `--surface: #1c1f24`,
`--surface-2: #24282f`, `--border: #2f343c`,
`--border-strong: #454c56`, `--text: #e8eaed`,
`--text-muted: #a3a9b3`, `--text-faint: #7c828c`,
`--accent: #7b93ff`, `--accent-weak: #26304f`,
`--danger: #ff6b6b`, `--danger-weak: #3a1d1d`,
`--favorite: #ff7085`, `--star: #e0b341`, `--ok: #6fbf73`.

Other scales:

- Spacing: `--sp-1: 2px` … `--sp-2: 4px`, `--sp-3: 6px`, `--sp-4: 8px`,
  `--sp-5: 12px`, `--sp-6: 16px`, `--sp-7: 24px`, `--sp-8: 32px`.
- Radius: `--r-sm: 4px`, `--r-md: 8px`, `--r-lg: 12px`,
  `--r-pill: 999px`.
- Type: `--fs-xs: 11px`, `--fs-sm: 12px`, `--fs-md: 14px`,
  `--fs-lg: 16px`, `--fs-xl: 20px`, `--fs-2xl: 24px`; font stack
  `system-ui, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif`;
  mono `ui-monospace, "Cascadia Mono", Consolas, monospace`.
- Elevation: `--shadow-1` (popovers) and `--shadow-2` (dialogs).
- Motion: `--t-fast: 120ms ease`.

### 4. Base layer

`box-sizing: border-box` for all elements; body margin 0; token-colored
thin scrollbars (replacing the per-element scrollbar hacks);
`::selection` in accent-weak; a global
`:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }`
and `outline: none` only where a custom focus ring replaces it;
`font-variant-numeric: tabular-nums` for metadata/statistics.

### 5. Primitives

- `.app` - root surface (bg/text from tokens, `height: 100vh` layout).
- `.app-header`, `.toolbar`, `.toolbar-row` - flex rows with token gaps.
- `.btn` + modifiers `.btn-primary`, `.btn-danger`, `.btn-ghost`,
  `.btn-icon`; states `:hover`, `:active`, `:disabled`, `:focus-visible`;
  one padding rhythm and radius for every button in the app.
- `.panel` + `.panel-title` - bordered surface sections.
- `.chip` - pill; `.chip-tag` sets shape/typography only, background and
  text color stay inline from data.
- `.field` - text/number inputs and selects: same padding, border, radius
  and focus ring.
- `.toggle-row` - the ~21 identical checkbox rows in settings.
- `.meta` - small muted text; `.title-lg` - screen titles.
- `.tile` - grid items (`.tile.is-selected`), replacing per-tile borders.
- `.error-box` - danger-weak banner with danger border.
- `.group-row` - the repeated list rows in persons/tags panels.
- `.person-card`, `.face-tile`, `.sidebar`, `.details-pane`,
  `.popover` - screen-level classes as their slices land.
- Standard state modifiers everywhere: `.is-selected`, `.is-active`,
  `.is-armed` (destructive confirm), `.is-hidden` (de-emphasized).

### 6. Unified semantics

- Selection uses `--accent` everywhere (grid tile, person card, face,
  batch). Batch selection becomes accent + a check badge instead of the
  separate green border.
- The favorite heart keeps `--favorite`; lit stars keep `--star`;
  errors/destructive stay `--danger`. No other one-off reds/ambers.
- De-emphasis (hidden person, excluded face) uses one opacity token value
  (`0.6`) instead of 0.55/0.65.

### 7. Geometry

Fixed dimensions may follow the new scale. This covers `home.rs`'s
`TILE_W`, `GRID_ROW_H`, `FILM_ROW_H`, `DETAILS_ROW_H`, `DETAILS2_ROW_H`,
`FILES_ROW_H`, spacer math, plus thumb/card/avatar sizes in
`persons.rs` and `home.rs`. Rules:

- Row heights and tile widths stay whole pixels, and the virtualizer's
  spacer/offset math must stay exact (no accumulated rounding drift).
- Unit tests that assert these constants are updated in the same slice as
  the constant, never left failing.
- Gate-regression pixel/UIA baselines are re-baselined deliberately per
  slice (documented in the slice notes), not silently drifted.
- Each `home.rs` sub-slice verifies no clipping/overflow at the new heights,
  including at the minimum supported window size, and that virtualized
  scrolling still lands on row boundaries.
- Geometry remains computed in Rust and applied inline; only the values
  change.

### 8. Migration slices

Each slice is self-contained and verifiable:

1. **S1 Foundation + shell** (`app.rs`): `app.css` with tokens/base/primitives,
   stylesheet loading, `data-theme` root, header/progress/error/cancel
   migrated.
2. **S2 Wizard + photo viewer** (`wizard.rs`, `photo_viewer.rs`).
3. **S3 Settings** (`settings.rs`).
4. **S4 Statistics** (`statistics.rs`).
5. **S5 Tags** (`tags.rs`).
6. **S6 Persons** (`persons.rs`).
7. **S7 Home** (`home.rs`, largest - sub-slices: toolbar/sidebar/filters,
   grid tiles and file rows, details pane, full view/popovers).

Per slice: replace inline literals with classes; convert state color swaps
to class toggles where the value is static-per-state; keep computed
geometry/data colors inline; delete replaced literals; `cargo check` +
`cargo test`; run the relevant gate-regression script; capture light+dark
screenshots.

### 9. Verification

- `cargo check --manifest-path apps/vha-desktop/Cargo.toml` and
  `cargo test --manifest-path apps/vha-desktop/Cargo.toml`.
- `cargo run --manifest-path apps/vha-desktop/Cargo.toml` for manual
  walk-through and screenshots.
- Existing `apps/vha-desktop/gate-regression/*.ps1` flows where they cover
  the touched screen; screenshots committed alongside them, following the
  repo's existing convention (`gate-regression/ui-redesign/` for the new
  before/after set). Geometry changes re-baseline the affected pixel/UIA
  expectations in the same slice.
- Dark-mode pass per screen: toggle the setting and re-check the screenshot.
- The `home.rs` virtualizer unit tests must pass after every geometry change,
  and a scroll-to-end check confirms no drift at the last row.

## What is left to the builder

- Exact CSS values per primitive, refined against screenshots while
  implementing each slice.
- Exact target dimensions for the rescaled geometry, chosen against
  screenshots and locked in by the `home.rs` unit tests.
- Class naming beyond the primitives listed above (keep it BEM-ish and
  screen-prefixed).
- The internal order of the `home.rs` sub-slices and which of its state swaps
  are worth converting to classes versus keeping inline.
- Whether any repeated cluster deserves a tiny Rust helper (e.g. a style
  struct) instead of a class, when the class cannot express it.
