# UI Polish Batch 1 Implementation Plan (tokens, dark mode, states, selection)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fix the Batch 1 findings of the cross-cutting UI review: control-boundary contrast, hover contrast, semantic color contrast, dark mode reaching html/body, Japanese typography foundation, interaction states, and one selection convention.

**Architecture:** Almost everything lands in `apps/vha-desktop/assets/app.css` (tokens, base, primitives, screen classes) plus the contrast gate `apps/vha-desktop/gate-regression/check-token-contrast.ps1` (extended first, so the token changes have a red->green cycle). The only Rust change is `lang="ja"` on the root div in `app.rs`.

**Tech Stack:** plain CSS tokens, PowerShell gate script, Rust (one attribute).

**Spec:** `docs/superpowers/specs/2026-12-15-ui-cross-cutting-review.md` (Batch 1 section)

**Dependency:** The context-menu plan (`docs/superpowers/plans/2026-12-15-context-menu-multiselect.md`) edits the same files; run this plan after it completes.

## Global Constraints

- Applies to `apps/vha-desktop` only.
- No JS/theme-plumbing changes: dark mode reaches html via the CSS `:has()` selector.
- Do not change gate-asserted tokens (`--accent` base, the 6 pairs the contrast gate checks today must keep passing).
- Keep `home.rs`'s px line-height inline (virtualizer geometry).
- Styling through tokens; no one-off hex values outside the token blocks.
- No layout geometry changes in this batch (row heights and tile sizes stay).

## Review Focus

1. **Contrast gate false-green** - the gate seeds dark tokens from `:root`, so a missing dark override silently passes. Pinned by Task 1's explicit-dark-override assertion.
2. **Hover composite contrast** - `:hover` filters are invisible to the gate. Pinned by Task 1's computed check step (brightness 0.94 passes; 1.1 fails).
3. **Dark scrollbar/gutter** - only visible with a scrolled page in dark mode. Pinned by Task 2's screenshot step.
4. **Selection shift** - a 2px border changes content position. Pinned by Task 4's before/after screenshot comparison and `cargo test` (row budget tests).
5. **Glyph-swap jitter** - heart/star swaps shift 30px rows. Pinned by Task 3's fixed-box rule.

---

### Task 1: Extend the contrast gate, then fix the tokens

**Files:**
- Modify: `apps/vha-desktop/gate-regression/check-token-contrast.ps1`
- Modify: `apps/vha-desktop/assets/app.css` (token blocks)
- Modify: `docs/superpowers/specs/2026-12-15-desktop-ui-redesign-design.md` (remove `--ok`)

**Interfaces:**
- Produces: tokens `--border-control` (light `#8a909a`, dark `#66707d`); changed values `--favorite: #c2185b`, `--star: #8a6000`, `--text-faint: #6a707a` (light). `.btn-primary:hover` uses `filter: brightness(0.94)`.

- [ ] **Step 1: Extend the gate first (failing)**

In `check-token-contrast.ps1`:
- Add a second pair list checked at 3:1 (UI components): `border-control/surface`, `border-control/bg`.
- Add text pairs at 4.5:1: `favorite/surface`, `star/surface`, `text-faint/bg`.
- Add an assertion: every token name present in `:root` must appear in the `[data-theme="dark"]` block (except a documented allowlist such as `--media-bg` and layout/type tokens which are theme-independent - implement as: any token starting with `--` whose light value differs from a color? Simpler: maintain an explicit list of color tokens that must have dark overrides and assert each is present).

- [ ] **Step 2: Run it to verify it fails**

Run: `pwsh -File apps/vha-desktop/gate-regression/check-token-contrast.ps1`
Expected: FAIL - `--border-control` missing; favorite/star/text-faint below threshold.

- [ ] **Step 3: Fix the tokens**

In `app.css`: add `--border-control` to both blocks; change `--favorite` (both: dark already passes - keep dark at `#ff7085`), `--star` light to `#8a6000` (dark stays), `--text-faint` light to `#6a707a`; remove `--ok` from both blocks; change `.btn-primary:hover` to `filter: brightness(0.94)`.
Then apply `--border-control` to the control boundaries: `.field`, `.btn`, `.tile`, `.chip`, `.person-card`, `.popover`, `.swatch` (border-color only; dividers keep `--border`).

- [ ] **Step 4: Run the gate to verify it passes**

Run: `pwsh -File apps/vha-desktop/gate-regression/check-token-contrast.ps1`
Expected: PASS for every pair in both themes.

- [ ] **Step 5: Verify the hover composite by hand**

Compute white on `#4765e8 * 0.94` - expected >= 4.5:1 (brightness 1.1 gives 4.17 and is the documented failure).

- [ ] **Step 6: Remove `--ok` from the spec's token table**

Edit `docs/superpowers/specs/2026-12-15-desktop-ui-redesign-design.md` section 3.

- [ ] **Step 7: Commit**

```bash
git add apps/vha-desktop/assets/app.css apps/vha-desktop/gate-regression/check-token-contrast.ps1 docs/superpowers/specs/2026-12-15-desktop-ui-redesign-design.md
git commit -m "feat(desktop-ui): control-boundary and semantic color contrast"
```

---

### Task 2: Dark mode on html and the Japanese typography foundation

**Files:**
- Modify: `apps/vha-desktop/assets/app.css` (dark token block selector, base layer)
- Modify: `apps/vha-desktop/src/app.rs` (root div `lang`)

**Interfaces:**
- Consumes: Task 1 tokens.
- Produces: `html:has([data-theme="dark"])` in the dark selector list; `lang="ja"` on the root div.

- [ ] **Step 1: Record the current look**

Run the app, scroll a long screen in dark mode, note the light scrollbar/gutter (screenshot to `apps/vha-desktop/gate-regression/ui-redesign/batch1-scrollbar-before.png`).

- [ ] **Step 2: Apply the fixes**

- Dark token block: change `[data-theme="dark"] {` to `[data-theme="dark"], html:has([data-theme="dark"]) {` and add `color-scheme: dark;` there (keep the existing `:root { color-scheme: light }`).
- Font stack: `system-ui, "Segoe UI", "Yu Gothic UI", "Hiragino Sans", "Noto Sans JP", Meiryo, Roboto, "Helvetica Neue", Arial, sans-serif`.
- Base: `body { line-height: 1.6; }`.
- `app.rs` root div: add `lang: "ja",` beside `class: "app"`.

- [ ] **Step 3: Verify**

Run: `cargo check --manifest-path apps/vha-desktop/Cargo.toml`, then the app in dark mode - the scrollbar/gutter follow the dark theme; Japanese text uses a CJK face (compare 「あ」 rendering).

- [ ] **Step 4: Commit**

```bash
git add apps/vha-desktop/assets/app.css apps/vha-desktop/src/app.rs apps/vha-desktop/gate-regression/ui-redesign/batch1-scrollbar-before.png apps/vha-desktop/gate-regression/ui-redesign/batch1-scrollbar-after.png
git commit -m "fix(desktop-ui): dark html/body and Japanese typography foundation"
```

---

### Task 3: Interaction states

**Files:**
- Modify: `apps/vha-desktop/assets/app.css`

**Interfaces:**
- Produces: `.chip:disabled`, `.chip:hover`, `.icon-btn:hover/:active`, glyph box rule, `min-height: 28px` on `.btn, .btn-icon, .field`, `.photo-panel` shadow, `.thumb-*` hairline+radius, `.popover` `--r-lg`.

- [ ] **Step 1: Apply the rules**

```css
.chip:disabled { opacity: .5; cursor: not-allowed; }
.chip:not(:disabled):hover { background: var(--border); }
.chip.is-capturing { border-color: var(--accent); }
.icon-btn { border-radius: var(--r-sm); min-width: 1.5em; text-align: center; }
.icon-btn:hover { background: var(--surface-2); }
.icon-btn:active { background: var(--border); }
.btn, .btn-icon, .field { min-height: 28px; }
.photo-panel { box-shadow: var(--shadow-2); }
.thumb-sm, .thumb-md, .thumb-lg { border-radius: var(--r-sm); box-shadow: inset 0 0 0 1px rgba(0,0,0,.12); }
[data-theme="dark"] .thumb-sm, [data-theme="dark"] .thumb-md, [data-theme="dark"] .thumb-lg { box-shadow: inset 0 0 0 1px rgba(255,255,255,.12); }
.popover { border-radius: var(--r-lg); }
```

- [ ] **Step 2: Verify**

Run: `cargo build --manifest-path apps/vha-desktop/Cargo.toml`, then the app: hover states on icon buttons, a disabled chip in settings looks disabled, the 30px Files rows keep their height (heart/star box), light+dark screenshots.

- [ ] **Step 3: Commit**

```bash
git add apps/vha-desktop/assets/app.css
git commit -m "feat(desktop-ui): interaction states for chips, icon buttons and thumbs"
```

---

### Task 4: One selection convention

**Files:**
- Modify: `apps/vha-desktop/assets/app.css` (`.tile.is-selected`, `.person-card.is-selected`, `.face-tile.is-representative`)
- Test: `cargo test` (row budget tests in home.rs must stay green)

**Interfaces:**
- Produces: selection = `border: 1px solid transparent` + `box-shadow: inset 0 0 0 2px var(--accent)` on all three classes; `.person-row.is-active` keeps its fill.

- [ ] **Step 1: Screenshot the current selection shift**

Run the app, select a person card and a grid tile, capture `ui-redesign/batch1-selection-before.png`.

- [ ] **Step 2: Apply**

Replace the 2px borders with the inset-ring pattern on the three classes (keep the border width at 1px so nothing reflows).

- [ ] **Step 3: Verify**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml` (row budget tests pass), then capture `batch1-selection-after.png` - the content no longer shifts between states.

- [ ] **Step 4: Commit**

```bash
git add apps/vha-desktop/assets/app.css apps/vha-desktop/gate-regression/ui-redesign/batch1-selection-before.png apps/vha-desktop/gate-regression/ui-redesign/batch1-selection-after.png
git commit -m "feat(desktop-ui): unify selection as an inset accent ring"
```
