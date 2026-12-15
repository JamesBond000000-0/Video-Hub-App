# UI Polish Batch 2 Implementation Plan (Japanese copy and consistency)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the desktop UI's copy consistent Japanese: translate the persons screen and the remaining English fragments, fix the error dialog chrome, standardize the merge vocabulary, and give the wizard and no-hub empty states real examples and next steps - updating every gate script that finds elements by the renamed text.

**Architecture:** String-literal edits in the rsx blocks of `persons.rs`, `statistics.rs`, `home.rs`, `settings.rs`, `wizard.rs` and `app.rs`, paired in the same commits with UIA-literal updates in `apps/vha-desktop/gate-regression/*.ps1` (which encode Japanese as `JP @(0x...)` code-unit arrays because the scripts are ASCII).

**Tech Stack:** Rust, Dioxus 0.7.10, PowerShell gate scripts.

**Spec:** `docs/superpowers/specs/2026-12-15-ui-cross-cutting-review.md` (Batch 2 section)

## Global Constraints

- Applies to `apps/vha-desktop` only.
- Every renamed UIA-visible string: grep `gate-regression/*.ps1` for the old literal and update every hit in the same commit. Never paste raw Japanese into a `.ps1` file - use the existing `JP @(0x...)` helper.
- Keep aria-labels that gates rely on unless the task says otherwise; when changing one, update its gates too.
- Do not translate technical identifiers: file extensions, provider names (CUDA / DirectML / CoreML / CPU / auto), model pack names (quality / light / lvface), ONNX file names, or error strings coming from core or the OS.
- Copy style: concise Japanese; 「」 around quoted UI names; consistent punctuation; no trailing spaces.
- No layout changes.
- A gate whose failure is pre-existing baseline is not a regression; record it, do not hide it.

## Review Focus

1. **Gate drift after a rename** - a gate silently stops finding an element. Pinned by each task's grep step (no old literal left in gate-regression) plus the task's gate run.
2. **Over-translation** - model pack names, provider names or file extensions translated, breaking settings values. Pinned by the explicit do-not-translate list and a grep for the identifiers after each task.
- 3. **Mixed copy regressions** - half-translated sentences (English fragment inside a Japanese sentence). Pinned by the task's grep for `[A-Za-z]{2,}` in the touched rsx ranges, with the allowlist reviewed.
4. **Mojibake from script edits** - gate scripts are ASCII; Japanese must go through JP arrays. Pinned by a parse check of each edited .ps1 (`Parser::ParseFile`).

---

### Task 1: Error dialog chrome

**Files:**
- Modify: `apps/vha-desktop/src/app.rs` (error dialog title and dismiss button, ~462 and ~2375; any other "Error"/"OK" dialog chrome in the same component)
- Modify: `apps/vha-desktop/src/settings.rs` only if it renders its own error dialog title (`settings.rs:792` per the review)
- Modify: gates `task13-photo-viewer.ps1`, `task18-full-view.ps1`, `task5-wizard-smoke.ps1`, `task5-fix1-smoke.ps1`, `task7-close-trials.ps1`, `task7-flush-switch.ps1`, `task8-e2e-smoke.ps1`

**Interfaces:**
- Produces: dialog title 「エラー」, dismiss button 「閉じる」.

- [ ] **Step 1: Inventory**

Run: `Select-String -Path apps/vha-desktop/src/app.rs,apps/vha-desktop/src/settings.rs -Pattern '"Error"|"OK"'`
Expected: the dialog title and the OK button (and any others - list them; only the error-dialog chrome is in scope).

- [ ] **Step 2: Change the strings**

Title -> 「エラー」; button -> 「閉じる」. Do not touch unrelated "OK" strings.

- [ ] **Step 3: Update the gates**

Run: `Select-String -Path apps/vha-desktop/gate-regression/*.ps1 -Pattern 'Error|OK'` and update only the hits that target this dialog (known: task13:1229, task18:1613 count "Error"; task5:355, task5-fix1:324, task7-close:332, task7-flush:176, task8:455/472 click "OK"). Use JP arrays: エラー = `JP @(0x30A8,0x30E9,0x30FC)`, 閉じる = `JP @(0x9589,0x3058,0x308B)`.

- [ ] **Step 4: Verify**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml` (321 expected).
Run the parse check on each edited script:
`foreach ($f in @(...)) { $t=$null; $e=$null; [System.Management.Automation.Language.Parser]::ParseFile((Resolve-Path $f).Path, [ref]$t, [ref]$e) | Out-Null; "$f: $($e.Count)" }` -> all 0.
Run: `pwsh -File apps/vha-desktop/gate-regression/task5-wizard-smoke.ps1` - record the before/after status (it has pre-existing baseline failures; the dialog legs must not newly fail).

- [ ] **Step 5: Commit**

```bash
git add apps/vha-desktop/src/app.rs apps/vha-desktop/src/settings.rs apps/vha-desktop/gate-regression
git commit -m "feat(desktop-ui): japanese error dialog chrome"
```

---

### Task 2: Persons screen copy

**Files:**
- Modify: `apps/vha-desktop/src/persons.rs` (all rsx string literals)
- Modify: gates `task10-persons.ps1`, `task11-tags.ps1`, `task13-photo-viewer.ps1`, `task14-shortcuts.ps1`, `task15-sorting-filters.ps1`, `task17-metadata.ps1`, `task18-full-view.ps1`, `task21-distribution.ps1`

**Interfaces:**
- Consumes: the Task 1 dialog strings.
- Produces: a fully Japanese persons screen; these specific terms: 人物 / ホームに戻る / 再クラスタリング / 属性を再計算 / 人物を統合 / 統合を確定 / 統合する人物を選択 / 移動を確定.

- [ ] **Step 1: Inventory every English literal**

Run: `Select-String -Path apps/vha-desktop/src/persons.rs -Pattern '"\s*[A-Z][A-Za-z]|\{.*\} (faces|videos|groups)'`
Expected: the h2/header, Back to Home, Recluster, Recalculate attributes, Merge people, Merge/Merge select/Confirm merge, card and panel copy, the debug counter. Write the full list in your report.

- [ ] **Step 2: Translate**

One idiom: same term for the same concept across the screen. Suggested:
- Persons -> 人物; Back to Home -> ホームに戻る; Recluster -> 再クラスタリング; Recalculate attributes -> 属性を再計算; Merge people -> 人物を統合; Merge select -> 統合する人物を選択; Confirm merge -> 統合を確定; group Confirm -> 移動を確定.
- Card/panel copy: translate each literally but readably (e.g. "{n} videos · {m} faces" -> 「動画 {n} 本 · 顔 {m} 個」).
- The debug counter ("rendering 1..20 of ...") -> 「{n} 件中 {a}〜{b} 件を表示」.
Keep technical ids (provider names, onnx file names, model packs) in Latin.

- [ ] **Step 3: Update the gates**

For each renamed string, grep `apps/vha-desktop/gate-regression/*.ps1` for the old literal and replace with the JP array. Known dependencies: task10 matches Back to Home / Persons / Detected faces / Groups / Merge people / Cancel / Select at least 2 people; task11/13/14/15/17/18/21 match Back to Home / Persons. Encode each term with `JP @(...)`; e.g. 人物 = `JP @(0x4EBA,0x7269)`, ホームに戻る = `JP @(0x30DB,0x30FC,0x30E0,0x306B,0x623B,0x308B)`.

- [ ] **Step 4: Verify**

- `cargo test --manifest-path apps/vha-desktop/Cargo.toml` -> 321 pass.
- `Select-String -Path apps/vha-desktop/src/persons.rs -Pattern 'Back to Home|Merge people|Recalculate|Recluster|"Persons"'` -> no matches.
- Parse check of every edited .ps1 -> 0 errors.
- `pwsh -File apps/vha-desktop/gate-regression/task10-persons.ps1`: compare to its baseline (it fails at the sidebar UIA step today - `sidebar Person 4 text not found`). Record the new status; the translation must not add failures before that step.
- Screenshots light+dark into `ui-redesign/batch2-persons-light.png` / `-dark.png`.

- [ ] **Step 5: Commit**

```bash
git add apps/vha-desktop/src/persons.rs apps/vha-desktop/gate-regression
git commit -m "feat(desktop-ui): japanese persons screen copy"
```

---

### Task 3: Mixed language fragments

**Files:**
- Modify: `apps/vha-desktop/src/statistics.rs` (242-316)
- Modify: `apps/vha-desktop/src/home.rs` (90, 3533-3800)
- Modify: `apps/vha-desktop/src/settings.rs` (language label ~1666)
- Modify: gate `task12-statistics.ps1` (472-481, 554)

**Interfaces:**
- Produces: 統計 fragments 「1本あたり {n}」/「{n} 分ごとに1枚」/「抽出しない」/「{n} 秒」; home 「{n} 件選択中」/「表示中をすべて選択」/「クリア」/「ホーム」/「既に存在します」; settings 「言語: 」 with the aria-label `language` unchanged.

- [ ] **Step 1: Read the current strings and the gate's format expectations**

Read `statistics.rs:230-320`, the gate's reimplemented formats at `task12-statistics.ps1:460-560`, `home.rs:80-95` and `home.rs:3520-3810`, `settings.rs:1660-1675`.

- [ ] **Step 2: Translate the visible text only**

Replace each English fragment with the Japanese forms above. Keep `{n}` placeholders and the numeric formatting identical. Do NOT change the aria-label `language` (gates look it up) - only the visible label text.

- [ ] **Step 3: Update the statistics gate formats**

The gate re-implements the expected strings; update them to the new Japanese forms using the file's JP helper.

- [ ] **Step 4: Verify**

- `cargo test --manifest-path apps/vha-desktop/Cargo.toml` -> 321 pass.
- `Select-String -Path apps/vha-desktop/src/statistics.rs -Pattern 'per video|every 10 minutes|do not extract|seconds'` -> no matches.
- Parse check the edited gate -> 0 errors.
- `pwsh -File apps/vha-desktop/gate-regression/task12-statistics.ps1` - record status vs baseline (it has a pre-existing folders-wizard data failure that is not part of its pass verdict).
- Light+dark statistics screenshots.

- [ ] **Step 5: Commit**

```bash
git add apps/vha-desktop/src/statistics.rs apps/vha-desktop/src/home.rs apps/vha-desktop/src/settings.rs apps/vha-desktop/gate-regression/task12-statistics.ps1
git commit -m "feat(desktop-ui): japanese ui fragments in statistics, home and settings"
```

---

### Task 4: Wizard placeholder and the no-hub empty state

**Files:**
- Modify: `apps/vha-desktop/src/wizard.rs` (~376)
- Modify: `apps/vha-desktop/src/home.rs` (~2818)
- Modify: `apps/vha-desktop/src/persons.rs` (~1115)
- Modify: `apps/vha-desktop/assets/app.css` only if an empty-state action row needs a class (expected: none, reuse `.toolbar-row`)

**Interfaces:**
- Consumes: the persons copy from Task 2.
- Produces: wizard placeholder 「例: 私のハブ」 + helper 「英数字とスペースが使えます」; one shared no-hub line 「ハブが開かれていません。「ハブを開く」から .vha2 ハブを開いてください。」 with a 「ハブを開く」 button beside it.

- [ ] **Step 1: Wizard**

`wizard.rs:376`: the placeholder becomes 「例: 私のハブ」 and the rule text becomes helper text under the input (`.meta`).

- [ ] **Step 2: Empty state**

`home.rs:2818` and `persons.rs:1115` currently hold two variants of the same English line. Use the same Japanese line in both and place one 「ハブを開く」 button beside it (`class: "btn"`, the existing open-hub handler; in home.rs use the handler already wired to the top-bar button).

- [ ] **Step 3: Verify**

- `cargo test --manifest-path apps/vha-desktop/Cargo.toml` -> 321 pass.
- Run the app without a hub: both screens show the same line and the button opens the hub dialog. Screenshots into `ui-redesign/batch2-nohub-light.png`.

- [ ] **Step 4: Commit**

```bash
git add apps/vha-desktop/src/wizard.rs apps/vha-desktop/src/home.rs apps/vha-desktop/src/persons.rs
git commit -m "feat(desktop-ui): example placeholder and actionable no-hub state"
```
