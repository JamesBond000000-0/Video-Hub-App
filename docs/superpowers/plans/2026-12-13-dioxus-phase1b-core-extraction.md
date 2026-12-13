# Dioxus Phase 1B Core Extraction Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `src-tauri` のRustロジックをTauri非依存の `vha-core` クレートへ切り出し、現行Tauriアプリはそのまま動き続けたまま、将来のDioxusシェルが同一coreを直接呼べる形にする。

**Architecture:** ルートCargoワークスペースを新設し、`crates/vha-core`（Tauri依存なし）と既存 `src-tauri`（Tauriシェル）に分ける。移行は「そのまま移せる7モジュール → `state` → `model_download` → `media`/`face_infer` 末尾 → ipcハンドラ抽出」の順で、各段で両クレートのテストが通る状態を維持する。フロントへのイベントは `EventSink` トレイト、メディア許可は `AssetAccess` トレイト、ジョブ文脈は `JobCtx` に寄せ、Tauri側はアダプタだけを持つ形にする。

**Tech Stack:** Rust（`rustc/cargo 1.100.1`、edition 2024 / rust-version 1.94 は現行 `src-tauri/Cargo.toml` を踏襲）、serde/serde_json、dirs、notify、ort（load-dynamic）、image、reqwest、zip、trash、walkdir、atomicwrites（現行準拠）、Tauri 2（シェル側のみ）

**Spec:** docs/superpowers/specs/2026-12-13-dioxus-desktop-migration-design.md（§7フェーズ1）／tools/dioxus-spike/GATE_RESULTS.md（入口条件1〜11）／tools/dioxus-spike/SPIKE_RESULTS.md

## Global Constraints

- 本番のTauriアプリ（Angularフロントエンド含む）は全タスク終了時点でも今まで通りビルド・テストが通ること。各タスクのコミット時点で壊れた状態を残さない。
- データ互換を変えない: `.vha2`（version 3）、`vha-<hubName>/` 配下の生成メディア、`faces/`、`settings.json` の配置・形式・保存意味論（`.bak` 単一世代含む）は不変。
- Dioxusは0.7.10固定（本計画ではDioxusシェルを作らないため、ゲート条件1〜4の回帰検証は1Bのブロッカーにしない。ただし条件1の手順保全場所はワークスペース移動後も有効に保つこと）。
- テスト用ビデオは指定2本のみ。空フォルダ `C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos\` のコピーだけを対象とし、`Downloads\aniota` 自体をスキャンしない。
- 既存ハブ `visual-check2` はコピーに対してだけ検証し、原本SHA-256（`2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`）を不変に保つ。
- `src-tauri` のテストは着手前のベースライン件数を下回らないこと（Task 1で実測して記録する）。機能変更を伴う箇所は、既存テストに加えて新テストで固定する。
- ×ボタンの意味論（hide-to-tray受容か、フォークによるclose-vetoか）は本計画では決定しない。core側のclose経路は「保存してから終了を許可する」関数として切り出し、意味論の最終決定はフェーズ2のシェル設計時に行う（GATE入口条件11）。

## Review Focus

1. モジュール移動で `include_str!` や相対パスが壊れる（`state.rs` の `../../i18n/en.json`、埋め込みメッセージ、リソース探索）→ Task 2・3で実測する。
2. 生成ゲートの取りこぼし（`background_generation` による古いジョブの無効化）が `JobCtx` 化で効かなくなる → Task 5の既存mediaテストと生成ガードの保持を確認する。
3. イベントの形の変化（windowスコープemitとappブロードキャストemitの統一でチャンネル/引数形が変わる）→ Task 4・8・9で `Value::Array(args)` のワイヤ形を維持する。
4. asset許可の蓄積差分（Tauriは許可を取り消さない）と単一リゾルバの「現在ハブのみ」設計の取り違え → Task 6で設計とテストに固定する。
5. 保存の失敗注入で「バックアップ成功→本体置換失敗」の経路が固定されず、`.bak` の期待値が誤る → Task 7のシームとテストで固定する。

## File Structure

```
Cargo.toml                     新規ワークスペース定義（members: crates/vha-core, src-tauri）
Cargo.lock                     ワークスペース共用ロック（src-tauri/Cargo.lock から移行）
crates/vha-core/
  Cargo.toml                   Tauri非依存クレート定義
  src/lib.rs                   EventSink / AssetAccess / JobCtx / CorePaths 等の公開面
  src/hub.rs  storage.rs  settings.rs  photo.rs  sleep.rs  face.rs  face_cluster.rs   （Task 2で移動）
  src/state.rs                 （Task 3で移動・Arc所有へ）
  src/model_download.rs        （Task 4でEventSink化）
  src/media.rs  face_infer.rs  （Task 5でJobCtx化）
  src/media_resolver.rs        （Task 6で新規。spikeのリゾルバを本番配置）
  src/handlers.rs              （Task 8・9で ipc ハンドラ本体を抽出）
src-tauri/
  Cargo.toml                   vha-core へのパス依存追加、Tauri依存はシェル側に限定
  src/lib.rs                   Tauriシェル（プラグイン配線・窓イベント・resource_dir注入）
  src/ipc.rs                   #[tauri::command] アダプタとシェル専用チャンネルのみ（Task 8・9で縮小）
  src/main.rs                  不変
tools/dioxus-spike/GATE_RESULTS.md  Task 10で1B完了記録を追記
```

---

### Task 1: ベースライン実測とワークスペース基盤

**Files:**
- Create: `Cargo.toml`（ワークスペース）
- Create: `crates/vha-core/Cargo.toml`、`crates/vha-core/src/lib.rs`（空の公開面のみ）
- Modify: `src-tauri/Cargo.toml`（`vha-core` パス依存とワークスペース参加）
- Move: `src-tauri/Cargo.lock` → `Cargo.lock`（ワークスペース共用。削除ではなく移動し、差分はロック再解決のみに抑える）

**Interfaces:**
- Produces: `cargo test --workspace` が動く形。`vha-core` はこの時点では空（モジュールなし）。

- [ ] **Step 1: バイナリ同梱物を取得し、着手前ベースラインを記録する**

Git Bashで `bash src-tauri/fetch-ort.sh` と `bash src-tauri/fetch-ffmpeg.sh` を実行する（いずれもgitignore対象の取得物）。ディスク空きが不足する場合は進めず報告する。その後 `cargo test --manifest-path src-tauri/Cargo.toml` を実行し、合格件数と失敗・無視（ignored）の内訳を記録する（後続タスクの「下回らない」基準）。

- [ ] **Step 2: ワークスペースを作成する**

ルート `Cargo.toml` に `[workspace] members = ["crates/vha-core", "src-tauri"]` とresolver（edition 2024系は `"3"`）を置く。`crates/vha-core` は最小の `lib.rs`（公開モジュール宣言のみ、最初は空）で作る。`src-tauri/Cargo.toml` に `vha-core = { path = "../crates/vha-core" }` を追加し、ロックファイルをルートへ移す。

- [ ] **Step 3: 両クレートがビルド・テストできることを確認する**

Run: `cargo test --workspace`
Expected: ベースラインと同件数が合格する（`vha-core` は0件）。

- [ ] **Step 4: Commit**

```bash
git add Cargo.toml Cargo.lock crates/vha-core src-tauri/Cargo.toml
git commit -m "refactor(core): add workspace and empty vha-core crate"
```

### Task 2: Tauri非依存の7モジュールを `vha-core` へ移動

**Files:**
- Move: `src-tauri/src/{hub,storage,settings,photo,sleep,face,face_cluster}.rs` → `crates/vha-core/src/`
- Modify: `crates/vha-core/Cargo.toml`（必要依存の移行）、`src-tauri/src/lib.rs`（再公開）、

**Interfaces:**
- Produces: `vha_core::{hub,storage,settings,photo,sleep,face,face_cluster}`。`src-tauri` 側からは `crate::{hub,storage,...}` の従来パスが再公開経由で引き続き使える。
- Consumes: Task 1のワークスペース。

- [ ] **Step 1: 移動前のテスト結果を記録する**

Run: `cargo test --workspace`
Expected: ベースラインと同件数（移動で減っていないことの対照）。

- [ ] **Step 2: ファイルを移動し、依存を移す**

`git mv` で7ファイルを移す。`crates/vha-core/Cargo.toml` に各モジュールが実際に使う依存だけを移す（`serde`、`serde_json`、`dirs`、`atomicwrites`、対象OSの `windows-sys` 等。コンパイルエラーで不足分を確定する）。モジュール間の参照（`crate::storage` 等）はcore内参照のまま動くはずだが、相対パス依存（`include_str!` 等）があればcore内の正しい相対パスへ直す。

- [ ] **Step 3: シェル側のパスを再公開で維持する**

`src-tauri/src/lib.rs` で `pub use vha_core::{face, face_cluster, hub, photo, settings, sleep, storage};` のように再公開し、残りのモジュール（`media`/`ipc`/`state`/`face_infer`/`model_download`）が `crate::storage` 等を従来通り参照できるようにする。

- [ ] **Step 4: 両クレートのテストを確認する**

Run: `cargo test --workspace`
Expected: ベースラインと同件数が合格する（移動したテストは `vha-core` 側で数える）。

- [ ] **Step 5: Commit**

```bash
git add -A crates/vha-core src-tauri
git commit -m "refactor(core): move tauri-free modules into vha-core"
```

### Task 3: `state.rs` を core へ移し、所有を `Arc<VhaState>` にする

**Files:**
- Move: `src-tauri/src/state.rs` → `crates/vha-core/src/state.rs`
- Modify: `crates/vha-core/src/state.rs`（`start_watching` のコールバック化、`include_str!` パス修正）
- Modify: `src-tauri/src/lib.rs`、`src-tauri/src/ipc.rs`（`Arc<VhaState>` の配線と監視コールバック）

**Interfaces:**
- Produces: `vha_core::state::VhaState`（`Arc` で共有）。`start_watching(&self, on_change: Arc<dyn Fn(u64) + Send + Sync>, source_idx: u64, path: &Path)`（既存の関数名と引数の意味は維持し、`AppHandle` の受け取りだけをコールバックに置換する）。

- [ ] **Step 1: 現行の使用箇所を棚卸しする**

`grep` で `state::<VhaState>()` と `VhaState` 参照箇所を列挙し、Tauriシェル側で `Arc<VhaState>` の取得に置き換える箇所を確定させる（`lib.rs` の `manage`、`ipc.rs` の受け取り方を含む）。

- [ ] **Step 2: `state.rs` を移動し、監視をコールバック化する**

ファイル移動後、`start_watching` が持つ `AppHandle` 依存を取り除き、変更通知をコールバック引数にする。`include_str!("../../i18n/en.json")` は新しい配置からの相対パスへ直し、メッセージ読込が従来通り機能することをテストで確認する。

- [ ] **Step 3: シェル側を `Arc` 配線に寄せる**

`lib.rs` で `Arc::new(VhaState::new()?)` を `manage` し、既存の取得箇所を `State<Arc<VhaState>>` 経由に置き換える。監視開始ハンドラはコールバック内で `media::spawn_scan` を呼ぶ形にする（`media` 自体はTask 5でJobCtx化されるため、この段階では現行シグネチャへの一時的な橋渡しを許容し、Task 5で外す）。

- [ ] **Step 4: テストを確認する**

Run: `cargo test --workspace`
Expected: ベースラインと同件数が合格する。

- [ ] **Step 5: Commit**

```bash
git add -A crates/vha-core src-tauri
git commit -m "refactor(core): move state into vha-core with Arc ownership"
```

### Task 4: `EventSink` を定義し `model_download` をsink依存にする

**Files:**
- Modify: `crates/vha-core/src/lib.rs`（`EventSink` トレイト定義）
- Move: `src-tauri/src/model_download.rs` → `crates/vha-core/src/model_download.rs`（sink置換込み）
- Modify: `src-tauri/src/ipc.rs`（Tauriアダプタ実装と呼び出し側の追随）
- Test: `crates/vha-core/src/model_download.rs` 内の単体テスト

**Interfaces:**
- Produces:
  - `pub trait EventSink: Send + Sync { fn emit(&self, channel: &str, args: Vec<serde_json::Value>); }`（ワイヤ形は従来の `Value::Array(args)` を維持。Tauriアダプタ側で包む）
  - `model_download` の公開関数は `&AppHandle` の代わりに `&dyn EventSink` を受け取る。

- [ ] **Step 1: 失敗するテストを書く**

`emit_progress` 相当を、収集用フェイクsink（`Vec<(String, Vec<Value>)>` に記録するテスト用構造体）で呼ぶテストを追加し、チャンネル名と引数形が従来通りであることを固定する（この時点ではシグネチャが旧形のため失敗する）。

- [ ] **Step 2: テストが失敗することを確認する**

Run: `cargo test -p vha-core model_download`
Expected: FAIL（新シグネチャ未定義）

- [ ] **Step 3: `EventSink` を定義し、`model_download` を移して置換する**

`lib.rs` にトレイトを置く。`model_download.rs` をcoreへ移し、`AppHandle`/`Emitter` 参照を `&dyn EventSink` へ置換する（emitは1箇所のみ）。`ipc.rs` にTauriアダプタ（`AppHandle` を包む `EventSink` 実装）を置き、呼び出し側を追随させる。

- [ ] **Step 4: テストが通ることを確認する**

Run: `cargo test --workspace`
Expected: ベースライン＋新テストが合格する。

- [ ] **Step 5: Commit**

```bash
git add -A crates/vha-core src-tauri
git commit -m "refactor(core): model_download depends on EventSink"
```

### Task 5: `JobCtx` で `media` と `face_infer` 末尾をcore化する

**Files:**
- Modify: `crates/vha-core/src/lib.rs`（`JobCtx` 定義）
- Move: `src-tauri/src/media.rs` → `crates/vha-core/src/media.rs`、`src-tauri/src/face_infer.rs` のTauri依存3関数（`scan_missing_pass`、`finish_face_pass`、`auto_scan_hook`）を置換
- Modify: `src-tauri/src/ipc.rs`、`src-tauri/src/lib.rs`（`JobCtx` 生成と受け渡し）
- Test: 既存の `media` / `face_infer` テスト（移動に伴う追随）

**Interfaces:**
- Produces:
  - `pub struct JobCtx { pub state: Arc<VhaState>, pub sink: Arc<dyn EventSink> }`（`Clone` 可。スレッドへ渡せる）
  - `media` の公開関数は `AppHandle` の代わりに `JobCtx`（またはその参照/`Arc`）を受け取る。生成チェック（`background_generation`）と `emit_job` のbool戻し意味論は不変。

- [ ] **Step 1: 現行の `AppHandle` 配線を棚卸しする**

`media.rs` の `AppHandle` パラメータ約20箇所と `app.state::<VhaState>()` 10箇所、`face_infer` 末尾3関数の参照先を列挙し、`JobCtx` への写像表を作る（棚卸し自体はコード変更なし）。

- [ ] **Step 2: `JobCtx` を定義し、`media` を移して置換する**

機械的な置換のみでロジックは変えない: `app.state::<...>()` は `ctx.state` 直接参照へ、`app.emit` は `ctx.sink.emit` へ、スレッドへの `AppHandle` クローンは `ctx.clone()` へ。`bundled_tool()` の環境変数/exe基準探索はそのまま移す。

- [ ] **Step 3: `face_infer` 末尾3関数を置換する**

`Option<&dyn EventSink>` と `Arc<VhaState>` の受け取りへ変え、生成チェックと設定参照をstate直接参照にする。`set_resource_dir_hint`（既にTauri非依存）はそのまま維持する。

- [ ] **Step 4: テストを確認する**

Run: `cargo test --workspace`
Expected: ベースラインと同件数が合格する（特に `media` と `face_infer` の既存テスト）。

- [ ] **Step 5: Commit**

```bash
git add -A crates/vha-core src-tauri
git commit -m "refactor(core): media and face_infer tail depend on JobCtx"
```

### Task 6: 単一メディアリゾルバを `vha-core` に本番配置する

**Files:**
- Create: `crates/vha-core/src/media_resolver.rs`
- Modify: `crates/vha-core/src/lib.rs`（公開）
- Test: `crates/vha-core/src/media_resolver.rs` 内の単体テスト

**Interfaces:**
- Produces:
  - `pub fn parse_media_segments(host: Option<&str>, path: &str) -> Vec<String>`（spikeのTask 3で確定した形と同一）
  - `pub fn resolve_hub_media(asset_dir: &Path, segments: &[String]) -> Result<PathBuf, String>`
  - `pub fn current_hub_media(state: &VhaState, segments: &[String]) -> Result<PathBuf, String>`（現在ハブの `asset_folder` に対して解決する入口。ハブ未開時は `Err`）

- [ ] **Step 1: 失敗するテストを書く**

spikeのテスト（両URL形、符号化トラバーサル、未知kind、セグメント数、正常系1件）に加え、second-hub switchの意味論を固定するテストを追加する: `current_hub_media` は「現在ハブの `asset_dir` 配下」しか解決せず、別ハブのファイル名を渡しても現在ハブ側のパス（存在しない場合は読み取り側で不存在）になること、ハブ未開時は `Err` であること。

- [ ] **Step 2: テストが失敗することを確認する**

Run: `cargo test -p vha-core media_resolver`
Expected: FAIL（モジュール未定義）

- [ ] **Step 3: リゾルバを実装する**

spikeの実装を土台に、`resolve_media` の検証（kind許可リスト、hash文字種、字句＋正規化包含、junction拒否）をcore内製の形で取り込む。存在しない候補に対する正規化チェックは字句のみでよい（読み取り側で不存在になる）こと、存在する候補は正規化包含を必須とすること（spikeのfail-open箇所は本番では閉じる: 候補が存在するのに正規化に失敗したら `Err`）を実装に反映し、テストで固定する。

- [ ] **Step 4: テストが通ることを確認する**

Run: `cargo test --workspace`
Expected: 全件合格する。

- [ ] **Step 5: Commit**

```bash
git add -A crates/vha-core
git commit -m "feat(core): production media resolver with canonical containment"
```

### Task 7: 保存箇所の寄せと失敗注入シームの実装

**Files:**
- Modify: `crates/vha-core/src/storage.rs`（置換シームとテスト）
- Modify: `crates/vha-core/src/face.rs`（インデックス保存と埋め込み同期）
- Modify: `crates/vha-core/src/model_download.rs`（`.part`/`.tmp` へのfsync、lvfaceコピーのtemp+rename化）
- Test: 上記モジュール内の単体テスト

**Interfaces:**
- Produces:
  - storage内の内部関数（例: `write_json_with_backup_with(path, value, replace: impl Fn(&Path, &[u8]) -> Result<(), String>)`）— 公開関数の意味論は不変で、テストからだけ差し替えられる。
  - 顔インデックスは `write_json_with_backup` 経由になる（`.bak` コストは下記で実測してから確定）。

- [ ] **Step 1: 失敗するテストを書く**

次を固定する: 宛先がディレクトリの場合に `write_atomic` が `Err` で既存物を壊さないこと。差し替えシームで本体置換だけを失敗させた場合に、`.bak` は現行版（v2）へ更新され、宛先はv2のまま不変で、`Err` が返ること（「バックアップ成功→本体置換失敗」の合成経路を決定的に固定する）。`.bak` パスがディレクトリの場合に本体へ触れずに中止すること。

- [ ] **Step 2: テストが失敗することを確認する**

Run: `cargo test -p vha-core storage`
Expected: FAIL（シーム未定義）

- [ ] **Step 3: シームを実装し、保存箇所を寄せる**

storageを内部関数＋公開ラッパーに分け、公開関数は現行の `write_atomic` を渡すだけにする。顔インデックス保存を `write_json_with_backup` へ寄せ（先に大きなハブ相当のコピーで保存コストを実測し、結果をレポートに記録。測って問題なければそのまま寄せる）、埋め込みappendには「インデックス保存より前に耐久である」無条件の保証（append時またはflush-before-save時の `sync_all`）を実装する。`.part`/`.tmp-<name>` のrename前に `sync_all` を追加し、lvface検出器コピーをtemp+rename化する（部分ファイル汚染対策）。

- [ ] **Step 4: テストを確認する**

Run: `cargo test --workspace`
Expected: 全件合格する（新規ストレージ単体テスト含む）。

- [ ] **Step 5: Commit**

```bash
git add -A crates/vha-core
git commit -m "refactor(core): unify save sites and add replace-failure seam"
```

### Task 8: ipcハンドラ抽出（第1部: ハブのライフサイクルと保存）

**Files:**
- Create: `crates/vha-core/src/handlers.rs`（ハブ開く/作成/別ハブを読み込む前の保存/閉じる時保存の中核）
- Modify: `crates/vha-core/src/lib.rs`（`AssetAccess` トレイト定義）
- Modify: `src-tauri/src/ipc.rs`（上記チャンネルのアダプタ化とTauri用 `AssetAccess`/`EventSink` 実装）

**Interfaces:**
- Produces:
  - `pub trait AssetAccess: Send + Sync { fn allow_directory(&self, dir: &Path) -> Result<(), String>; }`（Tauri実装はasset-scope許可。Dioxus/テストでは no-op 実装が可能）
  - ハンドラ中核関数は `(&VhaState, &dyn EventSink, &dyn AssetAccess, args: Vec<Value>)` 形で、戻りは従来の成否意味論（保存失敗時は開かない/閉じない等）を保つ。

- [ ] **Step 1: 対象チャンネルとシェル専用部分を棚卸しする**

`ipc.rs` の該当ハンドラについて、Window依存（emit、asset許可、window操作）を層ごとに分ける表を作る（変更なし）。

- [ ] **Step 2: `AssetAccess` と中核関数を実装する**

許可付与をトレイト越しにし、ハブのライフサイクル関連ハンドラ本体を `handlers.rs` へ移す。Tauri側は `#[tauri::command]` ラッパーと、`AssetAccess`/`EventSink` のTauri実装だけにする。`close_with_save` は「保存の中核（core）」と「窓を閉じる（shell）」に分け、保存失敗時に閉じない意味論は中核側で保証する。

- [ ] **Step 3: テストを確認する**

Run: `cargo test --workspace` および `cargo build --manifest-path src-tauri/Cargo.toml`
Expected: 全テスト合格し、Tauri側のビルドが通る。

- [ ] **Step 4: Commit**

```bash
git add -A crates/vha-core src-tauri
git commit -m "refactor(core): extract hub lifecycle handlers behind traits"
```

### Task 9: ipcハンドラ抽出（第2部: 残りのチャンネル）

**Files:**
- Modify: `crates/vha-core/src/handlers.rs`（残りのオーケストレーション系ハンドラ）
- Modify: `src-tauri/src/ipc.rs`（残りをシェル専用チャンネルのみに縮小）

**Interfaces:**
- Produces: 残りのチャンネル中核（リネーム/削除/プレイリスト/サムネイル差し替え/顔編集/設定・写真更新/取り込み開始等）が同じシグネチャ形でcoreに揃う。ウィンドウ操作（最小化/最大化/閉じる要求）・テーマ・OS起動ファイルの各チャンネルはシェルに残る。

- [ ] **Step 1: 残りの棚卸しをする**

Task 8の表に残ったチャンネルを「中核へ移す」「シェルに残す（理由付き）」に分類する。

- [ ] **Step 2: 中核へ移し、アダプタ化する**

Task 8と同じ形で移す。イベント名と引数形は従来通り維持し、生成ゲートと進捗emitの意味論は変えない。

- [ ] **Step 3: テストとビルドを確認する**

Run: `cargo test --workspace` および `cargo build --manifest-path src-tauri/Cargo.toml`
Expected: 全テスト合格し、ビルドが通る。

- [ ] **Step 4: Commit**

```bash
git add -A crates/vha-core src-tauri
git commit -m "refactor(core): extract remaining ipc handlers into vha-core"
```

### Task 10: ゲート残件の確定と最終検証

**Files:**
- Modify: `tools/dioxus-spike/GATE_RESULTS.md`（フェーズ1B完了記録を追記）
- Test: ワークスペース全体（下記）

**Interfaces:**
- Consumes: GATE入口条件5（OSシャットダウン経路の確認）、11（×意味論はフェーズ2で決定する旨の再確認）
- Produces: 1B完了時の記録（残存リスクの確定有無と、フェーズ2への申し送り）

- [ ] **Step 1: OSシャットダウン経路をcrateソースで確認する**

固定したdioxus-desktop 0.7.10のソースで、`window_destroyed` 相当の経路が `CloseRequested` ハンドラを経由するかどうかを確認し、確認結果（ファイル:行）で記録する。未確認のまま安全を主張しない。あわせて、非Windows（macOS/Linux）の tray・起床・プロトコルURL形は未検証のままであることを完了記録に残す（GATE入口条件10）。

- [ ] **Step 2: save-on-change の採用可否を決定して記録する**

Dioxusシェル（フェーズ2）で状態がRust側にあることを前提に、変更時の保存（debounce付き）採用可否と、採用しない場合のシャットダウン時データ損失の受容可否を決定し、理由とともに記録する（実装自体はフェーズ2）。

- [ ] **Step 3: 最終検証を行う**

Run: `cargo test --workspace`、`cargo build --manifest-path src-tauri/Cargo.toml`、原本ハブSHA-256の一致確認、および `tools/dioxus-spike/gate-regression/` の手順がワークスペース移動後も有効であること（パス参照の切れがないこと）の確認。
Expected: 全テスト合格、ビルド成功、SHA一致。

- [ ] **Step 4: Commit**

```bash
git add tools/dioxus-spike/GATE_RESULTS.md
git commit -m "docs(spike): record phase 1B completion and shutdown-path findings"
```
