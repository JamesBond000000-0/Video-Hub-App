# Dioxus Phase 1A Entry Gates Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** spike（フェーズ0）のConditional Go条件である入口ゲート3件（決定的な再表示、本番メディア解決の設計、保存耐久性の流用範囲確定）を、使い捨てプロトタイプと設計記録で解消し、フェーズ1B（`vha-core` 切り出し）に進める状態にする。

**Architecture:** 本番コード（`src/`・`src-tauri/`・`node/`）には触らず、`tools/dioxus-spike/` のspikeクレートを拡張してゲートを実証する。再表示は「フォークなしで公開APIのみ」を第1候補とし、失敗時の代替（トレイQuit併設、フォークによるclose-veto）を同じ計画内で順に検証できるようにする。結果は `tools/dioxus-spike/GATE_RESULTS.md` に集約し、フェーズ1Bの入力とする。

**Tech Stack:** Rust（`rustc/cargo 1.100.1`）、Dioxus 0.7.10（固定。バージョン変更は本計画のスコープ外）、dioxus-desktopのトレイ機能（`trayicon::init_tray_icon`、`use_tray_menu_event_handler`）、本番の保存方式（`atomicwrites` クレート経由の `storage::write_json_with_backup`）

**Spec:** docs/superpowers/specs/2026-12-13-dioxus-desktop-migration-design.md（§6〜§7、spike判定は tools/dioxus-spike/SPIKE_RESULTS.md）

## Global Constraints

- Dioxusは0.7.10に固定する（イベント順序への依存があるため、アップグレードは行わない）。
- 本番コード（`src/`、`src-tauri/`、`node/`）を変更しない。プロトタイプは `tools/dioxus-spike/` 内のみ。
- テスト用ビデオは指定2本のみ。空フォルダ `C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos\` のコピーだけをスキャン対象とし、`Downloads\aniota` 自体をスキャンしない。追加ビデオが必要なら事前に許可を得る。
- 既存ハブ `visual-check2` はコピー（`dioxus-spike-hub`）に対してだけ検証し、原本SHA-256（`2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`）を不変に保つ。
- URLに実ファイルパスを含めない（spikeのインデックス方式を踏襲）。メディア配信は許可ルート配下に限定する。
- トレイのプリデファインQuit（`PredefinedMenuItem::quit`）は保存チェックを迂回するため使用しない。必ず通常メニュー項目（`MenuItem::with_id`）を使う。
- 閉じる時保存が必須パリティ。境界なし装飾・OSテーマ追随は代替可のまま据え置く（本計画で実装しない）。

## Review Focus

1. 保存失敗時にウィンドウが隠れたまま無入力では戻らない → Task 1で「無入力3秒以内に可視化＋エラー表示」を20回試行の合格基準にする。
2. トレイのプリデファインQuitを選んで保存チェックが迂回される → Task 2で通常メニュー項目のみを使うことをコードと手順の両方で固定する。
3. メディア解決の逸脱（符号化トラバーサル、junction経由、ハブ切替後の旧許可残存） → Task 3のリゾルバ単体テストで固定する（本番Tauri側は許可を取り消さず蓄積する仕様だった点も設計記録に残す）。
4. 保存置換の失敗で既存ファイルを壊す → Task 4で本番保存方式の流用範囲を確定し、失敗時に旧ファイルが残ることを本番 `storage` のテストで担保する設計を残す。
5. Dioxusアップグレードでイベント順序の前提が崩れる → Dioxusを0.7.10に固定し、再表示プロトタイプのGUI検証手順を回帰テストとして再実行可能な形で残す。

## File Structure

```
tools/dioxus-spike/
  src/main.rs          close-saveフロー（Task 1で再表示方式を差し替え、Task 2でトレイを追加）
  src/hub.rs           メディアリゾルバ（Task 3で単一リゾルバへ集約）
  src/close_probe.rs   save_marker（Task 1では据え置き。本番流用可否はTask 4で判断）
  GATE_RESULTS.md      ゲート判定とフェーズ1Bへの申し送り（Task 5で作成）
  results/             GUI検証の証跡（Task 1・2で追加）
docs/superpowers/plans/2026-12-13-dioxus-phase1a-entry-gates.md  本計画
```

---

### Task 1: 決定的再表示プロトタイプ（フォークなし）

**Files:**
- Modify: `tools/dioxus-spike/src/main.rs`（`use_effect` による再表示を削除し、ハンドラ入口での再表示＋別スレッド起床に差し替え）
- Test: GUI検証手順（下記。単体テストは既存の `close_probe` テストが継続すること）

**Interfaces:**
- Consumes: spikeの既存close-saveフロー（dirty Signal、`save_marker`、壊れた保存先ボタン）
- Produces: `DesktopContext` の `window: Arc<Window>`（公開フィールド）をクローンして保持する形。失敗時に「再表示待ち」フラグをSignalで保持する。

- [ ] **Step 1: 現行の再表示実装を差し替える**

`use_effect` の再表示を削除し、wryイベントハンドラを次の形にする（捕捉する `desktop` は `use_window()` のもの。`arc_win` は `desktop.window.clone()`）:

```rust
use_wry_event_handler(move |event, _| {
    // Entry reshow: runs on the next event (incl. scheduler Poll wake).
    if pending_reshow.take() {
        desktop.set_visible(true);
        desktop.set_focus();
        desktop.set_close_behavior(WindowCloseBehaviour::WindowCloses);
    }
    if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
        if *dirty.read() {
            match save_marker(&save_dir.read().clone(), "spike-close-save") {
                Ok(()) => {
                    dirty.set(false);
                    desktop.set_close_behavior(WindowCloseBehaviour::WindowCloses);
                }
                Err(e) => {
                    desktop.set_close_behavior(WindowCloseBehaviour::WindowHides);
                    close_error.set(Some(e));
                    pending_reshow.set(true);
                    let w = arc_win.clone();
                    std::thread::spawn(move || { let _ = w.set_visible(true); });
                }
            }
        }
    }
});
```

`pending_reshow` は `use_signal(|| false)` とする（`Signal::take` の有無はコンパイルで確認し、無ければ `read`＋`set(false)` にする）。

- [ ] **Step 2: ビルドと既存テストを確認する**

Run: `cargo test --manifest-path tools/dioxus-spike/Cargo.toml` および `cargo build --manifest-path tools/dioxus-spike/Cargo.toml`
Expected: 全テスト合格、ビルド成功。

- [ ] **Step 3: 無入力での決定的再表示を20回試行する**

検証手順（1試行）: アプリを起動 → 「未保存状態を作る」→「保存先を壊す」→×で閉じる → **何も入力せず3秒待つ** → 起動時に保持したウィンドウハンドルで `IsWindowVisible` が真であり、エラー文言が見えること（スクリーンショット時は `ShowWindow` で復元しない。フルスクリーン撮影のみ）→ 保存先を直す → ×で終了し状態ファイルが更新されること。

20回すべて合格したら証跡（代表1回のスクリーンショット `results/06-reshow-idle.png` と試行結果の記録）を残す。1回でも失敗したら、それを記録してTask 2（トレイ併設）の結果と合わせてTask 5で方式を確定する（このタスクでは方式変更を繰り返さない）。

- [ ] **Step 4: Commit**

```bash
git add tools/dioxus-spike/src/main.rs tools/dioxus-spike/results/06-reshow-idle.png
git commit -m "spike(dioxus): deterministic reshow prototype via window wake"
```

### Task 2: トレイQuit併設プロトタイプ

**Files:**
- Modify: `tools/dioxus-spike/src/main.rs`（トレイ初期化とメニューハンドラを追加）
- Test: GUI検証手順（下記）

**Interfaces:**
- Consumes: Task 1のclose-save状態（dirty Signal、`save_marker`、`save_dir` Signal）
- Produces: 通常メニュー項目 `MenuItem::with_id("quit", ...)` のみのQuit経路。プリデファインQuitは使わない。

- [ ] **Step 1: トレイを初期化する**

コンポーネント内で一度だけ（`use_hook` 内）次を実行し、戻り値（`TrayIcon` ハンドル）を保持して生存させる（毎レンダリング実行するとアイコンが重複する）:

```rust
use dioxus::desktop::trayicon::menu::{Menu, MenuItem};
let _tray = use_hook(|| {
    let menu = Menu::new();
    let quit = MenuItem::with_id("quit", "Quit", true, None);
    menu.append(&quit).unwrap();
    dioxus::desktop::trayicon::init_tray_icon(menu, None)
});
```

- [ ] **Step 2: Quitハンドラを追加する**

```rust
use_tray_menu_event_handler(move |ev| {
    if ev.id().0 == "quit" {
        if !*dirty.read() || save_marker(&save_dir.read().clone(), "spike-close-save").is_ok() {
            dirty.set(false);
            desktop.set_close_behavior(WindowCloseBehaviour::WindowCloses);
            desktop.close();
        } else {
            desktop.set_visible(true);
            desktop.set_focus();
            close_error.set(Some("save failed on tray quit".to_string()));
        }
    }
});
```

- [ ] **Step 3: ビルドと既存テストを確認する**

Run: `cargo test --manifest-path tools/dioxus-spike/Cargo.toml`
Expected: 全テスト合格。

- [ ] **Step 4: トレイ経路を手動検証する**

手順: 保存先が正常な状態でトレイのQuitを選ぶと保存→終了する。保存先を壊した状態でトレイのQuitを選ぶと、ウィンドウが表示されたままエラーが残り終了しない。あわせて、×で隠れた状態からトレイアイコンの左クリックでウィンドウが戻ることを確認する。証跡としてトレイメニュー表示中のスクリーンショットを `results/07-tray-quit.png` に保存する。

- [ ] **Step 5: Commit**

```bash
git add tools/dioxus-spike/src/main.rs tools/dioxus-spike/results/07-tray-quit.png
git commit -m "spike(dioxus): tray quit with save check prototype"
```

### Task 3: 本番向け単一メディアリゾルバ（spike側の集約とテスト）

**Files:**
- Modify: `tools/dioxus-spike/src/hub.rs`（セグメント解析と解決を単一関数に集約）
- Modify: `tools/dioxus-spike/src/main.rs`（プロトコルハンドラをその関数経由に寄せる。spike専用枝 `out/`・`videos/` は当面残すが、ハブメディア枝は必須で通す）
- Test: `tools/dioxus-spike/src/hub.rs` 内の単体テスト

**Interfaces:**
- Consumes: 既存の `parse_hub` / `resolve_media`（`hubName`検証と正規化包含は実装済み）
- Produces:
  - `fn parse_media_segments(host: Option<&str>, path: &str) -> Vec<String>`（Windows形 `spikemedia.<kind>/...` と通常形 `spikemedia://<kind>/...` の両方を受け付ける）
  - `fn resolve_hub_media(asset_dir: &Path, segments: &[String]) -> Result<PathBuf, String>`（セグメント数2、kind許可リスト、拡張子検証、`resolve_media` への委譲までを一括で行う）

- [ ] **Step 1: 失敗するテストを書く**

次を固定する（テスト名をそのまま使う）: `parse_media_segments_accepts_both_url_forms`（両URL形で同一セグメント列が得られること）、`resolve_hub_media_rejects_encoded_traversal`（`["thumbnails", "%2e%2e%2fsecret.jpg"]` が `Err`）、`resolve_hub_media_rejects_unknown_kind`（`["settings", "x.jpg"]` が `Err`）、`resolve_hub_media_rejects_wrong_segment_count`（3セグメントが `Err`）。

- [ ] **Step 2: テストが失敗することを確認する**

Run: `cargo test --manifest-path tools/dioxus-spike/Cargo.toml hub`
Expected: FAIL（`parse_media_segments` / `resolve_hub_media` 未定義）

- [ ] **Step 3: 2関数を実装し、ハンドラを寄せる**

`hub.rs` に2関数を実装する。`main.rs` のプロトコルハンドラは、ハブメディア枝で `resolve_hub_media` を使うよう差し替える（`out/`・`videos/` 枝は現状維持し、その旨をコメントに明記）。

- [ ] **Step 4: テストが通ることを確認する**

Run: `cargo test --manifest-path tools/dioxus-spike/Cargo.toml hub`
Expected: PASS（既存テスト含め全件）

- [ ] **Step 5: Commit**

```bash
git add tools/dioxus-spike/src/hub.rs tools/dioxus-spike/src/main.rs
git commit -m "spike(dioxus): unify hub media resolution behind one resolver"
```

### Task 4: 本番保存方式の流用範囲の確定（設計記録）

**Files:**
- Create: `tools/dioxus-spike/GATE_RESULTS.md`（本タスクで土台を作り、Task 5で判定を確定する）
- Test: なし（調査と記録のタスク。本番コードは変更しない）

**Interfaces:**
- Consumes: 本番 `src-tauri/src/storage.rs` の方式（`atomicwrites` クレート: 同一ディレクトリ内の一時ファイル＋`sync_all`＋Windows `MoveFileExW`（置換＋書き込みスルー）/ Unix `renameat`＋親ディレクトリ同期、`.bak` 単一世代）
- Produces: 保存箇所ごとの流用可否表（フェーズ1Bの作業入力）

- [ ] **Step 1: 本番の全保存箇所を棚卸しする**

`storage::write_json_with_backup` を使う箇所（settings/hub）と、使わない箇所（顔インデックスの `index.json.tmp` → rename、モデルダウンロードの `.part`/`.tmp-` → rename 等）を列挙し、それぞれに「そのまま流用」「`write_atomic` へ寄せる」「fsync追加」等の方針を書く。

- [ ] **Step 2: 失敗注入テストの置き場を決める**

本番 `storage` へのテスト追加はフェーズ1B（core crate化と同時）に行うことを明記し、テスト内容（宛先がディレクトリの場合に既存物が壊れない、置換失敗時に `.bak` が残る）を設計として記録する。本タスクでは本番コードを変更しない。

- [ ] **Step 3: Commit**

```bash
git add tools/dioxus-spike/GATE_RESULTS.md
git commit -m "docs(spike): map production save sites for phase 1B reuse"
```

### Task 5: ゲート判定とフェーズ1Bへの申し送り

**Files:**
- Modify: `tools/dioxus-spike/GATE_RESULTS.md`
- Test: 全テストスイートの最終確認

**Interfaces:**
- Consumes: Task 1〜4の結果と証跡
- Produces: 本番close方式の採用決定と、フェーズ1Bの入口条件

- [ ] **Step 1: 方式を確定する**

判定規則: Task 1が20回すべて合格すれば第1案（フォークなし再表示＋別スレッド起床）を本番方式として採用する。合格しなければTask 2のトレイ方式を主方式とし、それでも不足する場合はフォークによるclose-veto（2ファイル・約25〜35行の変更見込み）をフェーズ1Bの前提作業として記録する。採用しなかった方式と理由も残す。

- [ ] **Step 2: 入口条件を記録する**

`GATE_RESULTS.md` に、フェーズ1B着手時の必須事項（Dioxus 0.7.10固定とイベント順序依存の回帰手順、単一リゾルバの本番配置、保存箇所の寄せ先、Tauri側に存在する「許可は蓄積され取り消されない」差分の扱い）を列挙する。

- [ ] **Step 3: 最終確認を行う**

Run: `cargo test --manifest-path tools/dioxus-spike/Cargo.toml`
Expected: 全テスト合格（11件以上）。原本ハブSHA-256が記録値と一致することも確認する。

- [ ] **Step 4: Commit**

```bash
git add tools/dioxus-spike/GATE_RESULTS.md
git commit -m "spike(dioxus): record entry-gate verdict for phase 1B"
```
