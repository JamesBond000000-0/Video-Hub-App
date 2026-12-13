# Phase 3 Slice 1 — Scan Accumulation Debounced Save Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** スキャン蓄積（`new-video-meta`）を、最終蓄積から約2秒静穏後にディスクの `.vha2` へ自動保存する（GATE_RESULTS 入口条件5の「snapshot-only 例外」を閉じ、OSシャットダウン時の未flush損失窓をdebounce幅に有界化する）。

**Architecture:** 世代カウンタ方式。蓄積のたびに snapshot の世代を進めて「期限切れトークン」を無効化し、`app.rs` は各蓄積後にトークン付きタイマー（2秒）を spawn する。タイマー発火時にトークンが最新世代と一致する場合のみ、既存の snapshot lock 保持下で core `hub::save` を実行する（既存 `save_hub_object`/`run_close_save` のロック保持規約に従い、保存中の蓄積を失わない）。ハブ切替（`record_hub_opened`）は世代を進め pending を捨て、旧タイマーを stale 化する。

**Tech Stack:** Rust / Dioxus 0.7.10（`apps/vha-desktop` 独立ワークスペース）/ vha-core `hub::save`

**Spec:** `docs/HANDOVER.md`「Suggested Phase 3 order」1、`tools/dioxus-spike/GATE_RESULTS.md` 入口条件5・Phase 2 完了記録「残存リスク (b)」

## Global Constraints

- Dioxus は **0.7.10 固定**。`third_party/dioxus-desktop` のベンダリング＋close-vetoパッチを変更しない。
- データ形式（`.vha2` / `settings.json` / 生成メディア配置）を変更しない。保存は既存 core `hub::save`（`write_json_with_backup` 経路）のみ。
- `flush_previous_hub_before_open` と close-veto保存チェック（`run_close_save`）は最終権威として不変。debounce保存はその代替ではなく前倒し。
- テストビデオは指定2本のコピーのみ（`C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos\`）。`Downloads\aniota` 自体は絶対にスキャンしない。既存ハブ `visual-check2` はコピーに対してだけ検証し、原本SHA-256 `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B` を変えない。
- テスト基準: root `cargo test --workspace` 61 passed / 2 ignored、desktop `cargo test --manifest-path apps/vha-desktop/Cargo.toml` 62 passed を維持（新規分が増える場合はその分増えること）。
- ビルド前にディスク空きを確認し、必要なら再生成可能な `target/debug/build`・`incremental` 等だけ削除する。
- コミットは `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com" commit ...` で行う（identity未設定のため）。
- 範囲外: ウィザードのキー入力毎保存のdebounce、picker race、persons/顔UI、`record_hub_opened` の空パス保持（別スライス）。既存セーブ規則（設定/Play/watch は即時保存、settings-load-failed時は一切書かない）を変えない。

## Review Focus

- ハブ切替直後に旧ハブ用タイマーが発火しても、新ハブの `.vha2` を上書きしない（世代不一致で no-op になること）。
- 大量蓄積時に保存が要素毎に走らず、最終要素から2秒後に1回へ合体すること（`.bak` ローテーションが要素数に比例しない）。
- 保存先が壊れている場合にダイアログが連発せず、dirty が残り、close 時の保存チェックが従来どおり veto すること。
- debounce 保存の直前に `flush_previous_hub_before_open` が走った場合、二重保存や pending の取り残しにならないこと。
- settings-load-failed 時でも hub 保存自体は可能だが、設定ファイルに触れないこと（既存ガードの回帰なし）。

---

### Task 1: snapshot 世代カウンタと debounce flush ロジック（close_state.rs）

**Files:**
- Modify: `apps/vha-desktop/src/close_state.rs`（`CloseSnapshot` 構造体、`record_hub_opened`、`record_hub_mutation`、`flush_previous_hub`、および新規関数の追加、テストモジュール）
- Test: 同ファイル内 `#[cfg(test)]` モジュール

**Interfaces:**
- Consumes: 既存 `vha_core::hub::save(&path, &hub)`、`lock_snapshot`、既存テスト用 `sample_hub()`/`snapshot_with()`/`temp_dir()` ヘルパー。
- Produces（Task 2 が使う正確なシグネチャ）:
  - `CloseSnapshot.scan_generation: u64`（初期値 0、新規フィールド）
  - `CloseSnapshot.pending_scan_generation: Option<u64>`（未保存蓄積がある世代。初期値 `None`）
  - `pub(crate) fn record_hub_mutation(...) -> u64` — 既存シグネチャの戻り値を `()` からgeneration値へ変更し、内部で `scan_generation` を increment、`pending_scan_generation = Some(gen)`、`dirty=true`、hub記録を行う。**既存呼び出し側は戻り値を捨てるため互換（`let _ =` 不要、Rustでは戻り値の破棄は警告にならない）**。Task 2 はこの戻り値をタイマートークンとして使う。
  - `pub(crate) enum ScanSaveOutcome { Saved, Stale, Failed(String), NotDirty }`（名称はこの形に統一。`#[derive(Debug, PartialEq)]`）
  - `pub(crate) fn flush_pending_scan_save(snapshot: &Arc<Mutex<CloseSnapshot>>, token: u64) -> ScanSaveOutcome` — ロック保持下で: `pending_scan_generation != Some(token)` なら `Stale`（何も書かない）/ `dirty==false` なら `NotDirty` / hub_object・hub_path 欠落なら `Failed(...)`（dirty維持、last_error記録）/ `hub::save` 成功なら `dirty=false`、`pending_scan_generation=None`、`last_error=None` で `Saved` / 失敗なら dirty維持・pending維持・last_error記録で `Failed(error)`。**ダイアログは一切emitしない**（surfacing は Task 2 のステータス行のみ）。
  - `record_hub_opened` は `scan_generation` を increment し `pending_scan_generation=None` にする（世代は跨いで単調に進むため旧トークンは stale になる）。`dirty=false` の既存意味論は不変。
  - `flush_previous_hub` 成功時は `pending_scan_generation=None` をクリアする（失敗時は維持）。`run_close_save` の成功両分岐でも pending をクリアする（失敗時は維持）。

- [ ] **Step 1: 失敗するテストを書く**

`close_state.rs` のテストモジュールに次を追加する（既存ヘルパーの流儀に従う。保存先は一時フォルダの `<name>.vha2`）:

```rust
#[test]
fn scan_save_flush_persists_and_clears_dirty() {
    // record_hub_opened → record_hub_mutation(mutated) が token を返し
    // flush_pending_scan_save(token) == Saved、ディスク上の .vha2 に
    // mutated 内容（timesPlayed 等）が書かれ、dirty=false、pending=None。
}

#[test]
fn scan_save_stale_token_is_noop_and_never_writes() {
    // mutation1 の token1、mutation2 の token2 を発行後に
    // flush_pending_scan_save(token1) == Stale でファイル未生成/不変、
    // dirty は true のまま。続いて token2 で Saved になること。
}

#[test]
fn scan_save_failure_keeps_dirty_and_pending_without_dialog() {
    // 保存先パスを「ファイル配下」にする等で hub::save を失敗させ、
    // outcome == Failed(_)、dirty=true、pending=Some(token) 維持を確認。
    // （emit 経路を持たない設計のため、sink  assertion は不要。）
}

#[test]
fn hub_switch_invalidates_pending_scan_token() {
    // hub A で mutation→token 発行、record_hub_opened(B) 後に
    // flush_pending_scan_save(token) == Stale であり、B のファイルが
    // 作られない/上書きされないこと。A への flush_previous_hub は
    // 従来どおり A を保存すること（既存テストの回帰維持）。
}
```

- [ ] **Step 2: テストが失敗することを確認**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml -- scan_save hub_switch_invalidates`
Expected: コンパイルエラー（未定義関数・戻り値不一致）で失敗。

- [ ] **Step 3: 実装**

`close_state.rs` に上記 Interfaces のとおり実装する。ロック保持規約（既存コメント「The snapshot lock is held across the save... so a concurrent UI mutation cannot be lost」）を踏襲し、`flush_pending_scan_save` もロック保持下で save する。`record_hub_mutation` の docコメント「without saving」を「schedules a debounced save; the caller owns the timer and passes the returned generation as the token」へ更新する。

- [ ] **Step 4: テスト通過と全体回帰**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml`
Expected: 既存62件＋新規4件が PASS、新規警告なし。

- [ ] **Step 5: Commit**

```bash
git add apps/vha-desktop/src/close_state.rs
git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com" commit -m "feat(desktop): add generation-gated debounced scan save to close snapshot"
```

### Task 2: app.rs への debounce タイマー配線

**Files:**
- Modify: `apps/vha-desktop/src/app.rs`（`handle_event` の `"new-video-meta"` 腕、必要ならモジュール定数）
- Test: 既存テスト（Task 1 のユニットテストがロジックを固定し、本タスクは配線のみのため新規ユニットテストは不要。ただしビルド＋全体テストで回帰確認）

**Interfaces:**
- Consumes: Task 1 の `record_hub_mutation(...) -> u64` と `flush_pending_scan_save(snapshot, token) -> ScanSaveOutcome`、既存の `spawn(async move {...})` パターン（同ファイルの picker ハンドラ）および `tokio` の `time` feature（`apps/vha-desktop/Cargo.toml` に既にある）。
- Produces: 定数 `SCAN_SAVE_DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(2)`（`app.rs` モジュールレベル）。

- [ ] **Step 1: `"new-video-meta"` 腕にタイマーを配線**

蓄積成功（`append_media_element` が true かつ `record_hub_mutation` 後の分岐）で、返された token と `snapshot` の `Arc` clone、`status_note` Signal のコピーを捕捉して `spawn(async move { tokio::time::sleep(SCAN_SAVE_DEBOUNCE).await; match flush_pending_scan_save(...) { ScanSaveOutcome::Failed(e) => status_note.set(format!("scan results not saved yet: {e}")), _ => {} } })` を実行する。`Saved`/`Stale`/`NotDirty` ではステータス行を変更しない（成功時に他メッセージを上書きしない）。コメントで「no save: core writes the .vha2 later」の旧記述を「debounced save scheduled ~2s after the last accumulation; close/flush remain authoritative」へ更新する。

- [ ] **Step 2: ビルドとテスト**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml` および `cargo test --workspace`
Expected: desktop は66件（62+4）PASS、root は61 passed / 2 ignored 維持、新規警告なし。

- [ ] **Step 3: Commit**

```bash
git add apps/vha-desktop/src/app.rs
git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com" commit -m "feat(desktop): debounce-save scan accumulation after 2s quiet"
```

### Task 3: GUI検証（コピーのみ）と記録

**Files:**
- Create: `apps/vha-desktop/gate-regression/task9-scan-debounce.ps1`（既存 `task8-e2e-smoke.ps1` の起動/UIA/ハンドル保持パターンを踏襲）
- Modify: `tools/dioxus-spike/GATE_RESULTS.md`（Phase 3 スライス1完了記録を追記）

**Interfaces:**
- Consumes: Task 2 までビルド済みの `apps/vha-desktop`、検証用2本コピー（`dioxus-spike-videos\` 配下のみ。無ければ指定2本をコピーして用意）、原典ハブ `visual-check2` は読み取り専用。

- [ ] **Step 1: スクリプトを作成**

手順: `dioxus-spike-videos` のコピー2本のみをソースに新規ハブを作成（ウィザード）→ 取り込み完了後、**×を押さずに** debounce 窓（3秒以上）を超えて待機 → アプリ生存中にディスク上の `.vha2` を読み、images が2件永続化されていることを確認 → クリーンに×終了 → 再起動して新規ハブをディスクから開きグリッド2件を確認。各ステップの証跡（JSONL＋スクリーンショット）は `apps/vha-desktop/gate-regression/task9-out/` へ。実行前後に原本 `visual-check2\gerrardon.vha2` の SHA-256 が記録値と一致することも確認する。

- [ ] **Step 2: 実行**

Run: `powershell -File apps/vha-desktop/gate-regression/task9-scan-debounce.ps1`
Expected: 全ステップ PASS。`Downloads\aniota` 自体へのスキャンや書込みが一切ないこと。

- [ ] **Step 3: 記録と Commit**

`GATE_RESULTS.md` に Phase 3 スライス1の完了記録（変更概要・検証結果・残存窓がdebounce幅に有界化された旨）を追記し、スクリプトと記録をコミットする。

```bash
git add apps/vha-desktop/gate-regression/task9-scan-debounce.ps1 tools/dioxus-spike/GATE_RESULTS.md
git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com" commit -m "docs(spike): record phase 3 scan debounce save verification"
```

## Self-Review

- Spec coverage: GATE入口条件5の例外解消と HANDOVER 推奨順1を Task 1〜3 がカバー。persons/顔UI（推奨順2）は本スライス範囲外として明示済み。
- Step scan: 各 Step は単一の行動と検証コマンドを持ち、値を決めない行は置いていない（debounce 2秒、シグネチャ、outcome列挙を固定）。
- Type consistency: `record_hub_mutation -> u64`、`ScanSaveOutcome`、`flush_pending_scan_save`、`SCAN_SAVE_DEBOUNCE` の名前は全タスクで統一。
- Review Focus の5項目は、それぞれ Task 1 テスト（stale token・failure・hub switch）、Task 1 の pending クリア規約（既存flush回帰テスト）、Task 3 GUI検証に対応する。
