# Dioxus Phase 2 MVP Shell Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `vha-core` の上にDioxus Desktopシェル（新規クレート `apps/vha-desktop`）を作り、フォークによるclose-vetoでTauri版と同等の閉じる時保存を実現したうえで、MVP画面（閲覧・取り込み・保存が通る最小パリティ）を実装する。

**Architecture:** `dioxus-desktop 0.7.10` を `third_party/dioxus-desktop/` へベンダリングし、per-window の close-veto コールバック（戻り値 `bool`）を `handle_close_requested` の冒頭で相談するパッチを入れたものを `[patch.crates-io]` で差し替える。シェルは `vha-core` のハンドラを直接呼び、イベントは `EventSink` 実装（チャンネルブリッジ→Signal）で受け、メディアは `media_resolver`（現在ハブのみ解決・正規化包含・Range対応）で配信する。終了判定の状態はSignalではなく `Arc<Mutex<CloseSnapshot>>` に置き、vetoハンドラはDioxusランタイム外からでも保存可否を決められるようにする。

**Tech Stack:** Rust（`rustc/cargo 1.100.1`、edition 2024）、Dioxus 0.7.10（`dioxus-desktop` のみベンダリング・パッチ）、`vha-core`（既存）、`rfd`（ダイアログ。既存依存と同系統）、tokio mpsc（チャンネルブリッジ。Dioxusデスクトップの非同期ランタイム上で使う）

**Spec:** docs/superpowers/specs/2026-12-13-dioxus-desktop-migration-design.md（§5〜§7）／tools/dioxus-spike/GATE_RESULTS.md（入口条件1〜11、判定: トレイ主方式から本計画でフォーク方式へ決定変更）／tools/dioxus-spike/SPIKE_RESULTS.md

## Global Constraints

- ×意味論は本計画の冒頭で確定する: **フォークによるclose-vetoを前提とし、×＝終了＋保存チェック（失敗時は開いたままエラー表示）を厳密に再現する**。hide-to-trayは採用しない（GATE入口条件11の決定。Task 1のフォーク実証が基準未達の場合は、その時点で判定を戻す）。
- Dioxusは0.7.10に固定する。`dioxus-desktop` の上流版上げは本計画のスコープ外（ベンダリングコピーのパッチ維持が前提）。
- データ互換を変えない: `.vha2`（version 3）、生成メディア配置、`faces/`、`settings.json`、保存意味論（`.bak` 単一世代）は不変。既存ハブ（コピー）をそのまま開けること。
- テスト用ビデオは指定2本のみ。空フォルダ `C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos\` のコピーだけをスキャン対象とし、`Downloads\aniota` 自体をスキャンしない。
- 既存ハブ `visual-check2` はコピー（`dioxus-spike-hub`）に対してだけ検証し、原本SHA-256（`2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`）を不変に保つ。
- save-on-changeを採用する（Phase 1A Task 10の決定記録）: 設定の変更は即時保存、ハブ情報の変更はdebounce付き即時保存を原則とし、close時の保存チェックは最終flushとして併存させる。シャットダウン時に `Destroyed` で保存を迂回される残存リスクは、debounce窓の損失を明示的に受け入れたうえで記録する。
- トレイQuitを併設する場合は通常メニュー項目（`MenuItem::with_id`、名前空間付きid）のみとし、プリデファインQuitは使わない。イベント配送は0.7.10では `use_muda_event_handler` 経由が実証済みであること（GATE条件2）。
- hide-to-trayは採用しないため、入口条件4（トレイ左クリック再表示のisolated-proof）は前提にしない（復旧はトレイQuitメニュー経由であり、左クリック再表示には依存しない）。
- 検証はWindows優先とし、macOS/Linuxのtray・起床・プロトコルURL形は未検証のまま持越しとする（GATE条件10）。

## Review Focus

1. フォークのvetoが「保存失敗時に開いたまま」を無入力でも決定的に再現できない → Task 1で20試行の合格基準を置き、未達なら方式判定に戻る。
2. vetoハンドラがDioxusランタイム外からSignalを触って壊れる／パニックする → Task 1で `Arc<Mutex<CloseSnapshot>>` 方式を最初から採用し、Signalへの書き込みをハンドラで行わない。
3. コアスレッドからのemitがUIへ届かない（チャンネルブリッジの詰まり・順序逆転）→ Task 2で順序保持を検証する。
4. メディア配信が現在ハブ以外を解決する（第2ハブ切替後の旧パス解決、Rangeの範囲外読み出し）→ Task 3のリゾルバ拡張と配信テストで固定する。
5. ディスク不足でビルドが途中で死ぬ（着手時点で空き約2GB）→ Task 1の最初に再生成可能な成果物を整理し、空きを確保してから着手する。

## File Structure

```
third_party/dioxus-desktop/          レジストリのdioxus-desktop 0.7.10コピー＋vetoパッチ（Task 1）
Cargo.toml                            [patch.crates-io] 追加、workspace membersへapps/vha-desktop追加（Task 1）
apps/vha-desktop/
  Cargo.toml                          dioxus(desktop) / vha-core / rfd / tokio系
  src/main.rs                         起動配線: state生成、LaunchBuilder、プロトコル登録、トレイ（Task 2・7）
  src/sink.rs                         EventSink実装（チャンネルブリッジ）（Task 2）
  src/close_state.rs                  CloseSnapshot（Arc<Mutex<..>>）と保存チェック（Task 1原型→Task 7本番配線）
  src/protocol.rs                     メディア配信ハンドラ（Task 3）
  src/app.rs                          画面フレームと画面切替（Task 2・4・5・6）
  src/home.rs                         グリッド＋詳細（Task 4）
  src/wizard.rs                       新規ハブ作成（Task 5）
  src/settings.rs                     設定画面と即時保存（Task 6）
  gate-regression/                    Task 1のGUI検証スクリプト保全先（Task 1で作成）
crates/vha-core/src/media_resolver.rs  URL形の一般化とmp4/clips拡張（Task 3で変更）
tools/dioxus-spike/GATE_RESULTS.md     Task 8でフェーズ2完了記録を追記
```

---

### Task 1: フォークベンダリングとclose-vetoの実証【ゲート】

**Files:**
- Create: `third_party/dioxus-desktop/`（レジストリの `dioxus-desktop-0.7.10` ソースコピー。`Cargo.toml` のパッケージ情報はそのまま使える形で保持）
- Modify: `third_party/dioxus-desktop/src/desktop_context.rs`、`third_party/dioxus-desktop/src/app.rs`（vetoパッチ）
- Create: `apps/vha-desktop/Cargo.toml`、`apps/vha-desktop/src/main.rs`（最小の検証アプリ: 窓、dirty切替ボタン、保存先を壊すボタンだけを持つ）
- Modify: `Cargo.toml`（workspace membersへ `apps/vha-desktop` 追加、`[patch.crates-io] dioxus-desktop = { path = "third_party/dioxus-desktop" }`）
- Test: GUI検証手順（下記20試行）＋保全スクリプトを `apps/vha-desktop/gate-regression/` に置く

**Interfaces:**
- Produces（パッチ側）:
  - `DesktopService`（`DesktopContext`）への公開セッタ `set_on_close_handler(&self, f: impl FnMut() -> bool + 'static)`（名称は既存規約に合わせ。`set_close_behavior` の隣に置く）
  - `handle_close_requested` は behavior のmatchの前にハンドラを相談し、`false` なら可視性に触れず即戻る。ハンドラの取り出し→呼び出し→戻しを行い、借用保持中にユーザーコードが触っても再入しない形にする。
- Produces（アプリ側原型）: `Arc<Mutex<CloseSnapshot>>`（`dirty: bool`、`save_dir: PathBuf`、`last_error: Option<String>` の最小形）と、それを読むvetoハンドラ（保存成功→`true`、失敗→`false`＋エラー記録）。Signalはハンドラ内で触らない。

- [ ] **Step 1: ディスクを確保し、ブランチの現状を確認する**

再生成可能な成果物（`tools/dioxus-spike/target/`、`target/debug/build/`、`target/debug/incremental/`）を削除して空きを8GiB以上にする。`git status` がcleanであることと HEAD を記録する。

- [ ] **Step 2: dioxus-desktop 0.7.10 をベンダリングする**

レジストリソース（`~/.cargo/registry/src/index.crates.io-*/dioxus-desktop-0.7.10/`）を `third_party/dioxus-desktop/` へコピーする（`target/` 等の生成物は含めない）。ルート `Cargo.toml` の `[workspace] members` に `apps/vha-desktop` を追加し、`[patch.crates-io]` セクションで同名パッケージを差し替える。

- [ ] **Step 3: vetoパッチを入れる**

`desktop_context.rs` にハンドラスロット（`close_behaviour` の隣、初期化は `DesktopService::new`）とセッタを追加する。`app.rs` の `handle_close_requested` で、webview取得後にハンドラ有無を確認し、取り出して呼び、戻してから従来のmatchへ進む（`false` の場合は戻さずに即returnし、可視性にも終了にも触れない）。

- [ ] **Step 4: 最小検証アプリを作る**

`apps/vha-desktop` に、タイトル表示、dirty切替ボタン、保存先を壊すボタン、状態表示だけの最小アプリを作る。vetoハンドラは `close_state` のスナップショットを読み、保存にはspikeの `save_marker` 相当の最小保存関数（パッチ検証専用。本番保存はTask 7でcoreの保存関数へ差し替える）を使う。

- [ ] **Step 5: 無入力20試行で実証する**

手順: 起動 → dirty化＋保存先を壊す → ×をクリック → **何も入力せず3秒待つ** → ウィンドウ可視＋エラー表示を確認 → 保存先を直す → ×で終了し状態ファイルが更新されること。**20試行すべて合格**を合格基準とする（GATE条件1の閾値）。スクリプトと結果は `apps/vha-desktop/gate-regression/` に保全し、結果をレポートに記録する。1試行でもアプリ側の失敗があれば合格とせず、方式判定に戻す（このタスクで代替機構を繰り返さない）。

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml Cargo.lock third_party/dioxus-desktop apps/vha-desktop
git commit -m "feat(desktop): vendor dioxus-desktop and add close-veto prototype"
```

### Task 2: シェル基盤（起動配線・イベントブリッジ・画面フレーム）

**Files:**
- Modify: `apps/vha-desktop/src/main.rs`（`Arc<VhaState>` 生成、LaunchBuilder、プロトコル登録、コンテキスト供給）
- Create: `apps/vha-desktop/src/sink.rs`（`EventSink` 実装: 無制限チャンネル送信）
- Create: `apps/vha-desktop/src/app.rs`（画面フレーム: ヘッダ、画面切替Signal、エラーダイアログ表示）
- Modify: `apps/vha-desktop/Cargo.toml`（依存確定）

**Interfaces:**
- Produces:
  - `struct ChannelSink { tx: tokio::sync::mpsc::UnboundedSender<(String, Vec<Value>)> }`（`EventSink` 実装。送信失敗は `eprintln!` のみ）
  - イベント受信側: `use_future` 内で `rx.recv()` ループし、チャンネル名でSignalへ振り分ける入口関数（Task 4〜6がここに配線を増やす）
  - `struct NoopAssetAccess;`（`AssetAccess` のno-op実装。メディア許可はプロトコル側で現在ハブのみ解決するため、許可付与自体は不要）

- [ ] **Step 1: 起動配線を作る**

`main()` で `Arc<VhaState>` を生成し、`LaunchBuilder` のコンテキストとして供給する。プロトコルはTask 3のハンドラを登録する形にし、この時点では最小（404のみ）でもよいが、登録自体はここで行う。

- [ ] **Step 2: イベントブリッジを作る**

コアスレッドから `emit` されても安全な `ChannelSink` を実装し、受信ループで最低限 `show-msg-dialog`（エラー表示Signal）と進捗（`import-progress-update`）を受けられるようにする。送信順序はチャンネル順序をそのまま維持する。

- [ ] **Step 3: 画面フレームを作る**

ヘッダ（アプリ名、「ハブを開く」「新規ハブ」「設定」のボタンと現在画面の切替）、中央の画面領域、エラーダイアログ表示を持つ最小フレームを作る。各画面の中身は以降のタスクで埋める。

- [ ] **Step 4: 起動確認をする**

Run: `cargo build -p vha-desktop` およびアプリ起動
Expected: 窓が開き、フレームが表示され、閉じる×で（vetoハンドラ未配線のうちは）そのまま終了する。

- [ ] **Step 5: Commit**

```bash
git add apps/vha-desktop Cargo.toml Cargo.lock
git commit -m "feat(desktop): shell skeleton with event bridge and frame"
```

### Task 3: メディア配信（リゾルバ拡張＋プロトコルハンドラ）

**Files:**
- Modify: `crates/vha-core/src/media_resolver.rs`（URL形の一般化とmp4/clips対応）
- Create: `apps/vha-desktop/src/protocol.rs`（カスタムプロトコルハンドラ）
- Test: `crates/vha-core/src/media_resolver.rs` 内の単体テスト（追加分）

**Interfaces:**
- Produces（core変更）:
  - `parse_media_segments` を scheme 非依存にする: ホストにドットを含む場合は先頭ラベルをschemeとして落とし、含まない場合はホスト自体をkindセグメントとする（既存テストは `spikemedia` 形式でそのまま通ること）。
  - clipsのmp4に対応する: `clips` kind では `.jpg` と `.mp4` の両方を受け付け、拡張子を保持したパスを返す。サムネイル系kindは従来通り `.jpg` のみ。
- Produces（シェル）: プロトコル名 `vha-media` のハンドラ。解決は `current_hub_media` 経由のみとし、応答は拡張子で `image/jpeg` / `video/mp4` を切り替え、mp4はRange（206、`Content-Range`付き、該当範囲だけをSeekして読む）に応答する。

- [ ] **Step 1: 失敗するテストを書く**

追加分: 任意scheme名（例 `vha-media`）での両URL形が同一セグメント列になること、clipsの `.mp4` が解決できること、サムネイルkindの `.mp4` が `Err` であること。

- [ ] **Step 2: テストが失敗することを確認する**

Run: `cargo test -p vha-core media_resolver`
Expected: FAIL（新ケース未対応）

- [ ] **Step 3: リゾルバを拡張し、ハンドラを実装する**

core側の拡張（上記Interfaces）と、シェル側のプロトコルハンドラ（現在ハブのstateを捕捉し、ハブ未開時は404）を実装する。実パスのURL化は行わない。

- [ ] **Step 4: テストと起動確認をする**

Run: `cargo test --workspace` およびアプリ起動
Expected: 全テスト合格。存在しないハブ状態でメディアURLを叩いても404で落ちないこと（手動確認で可）。

- [ ] **Step 5: Commit**

```bash
git add crates/vha-core/src/media_resolver.rs apps/vha-desktop/src/protocol.rs apps/vha-desktop/src/main.rs Cargo.lock
git commit -m "feat(core,desktop): scheme-agnostic resolver and media protocol serving"
```

### Task 4: ハブを開く＋ホーム画面（グリッドと詳細）

**Files:**
- Create: `apps/vha-desktop/src/home.rs`（グリッド部品と詳細表示）
- Modify: `apps/vha-desktop/src/app.rs`、`apps/vha-desktop/src/main.rs`（配線）
- Modify: `crates/vha-core/src/handlers.rs`（必要なら最小の公開面の追加のみ。ロジック変更はしない）

**Interfaces:**
- Consumes: `handlers::open_hub_with_feedback`（core、Task 8で抽出済み。シグネチャは現在の公開面に従う）、`media_resolver::current_hub_media`、プロトコルURL生成（`http://vha-media.<kind>/<hash>.<ext>` 形）
- Produces: ハブを開くと `final-object-returning` イベントで受けたハブ情報からグリッドを描画する画面。ホバーでフィルムストリップ（無ければ動画クリップの `<video>`）へ切り替わり、クリックで詳細（名前、長さ、解像度、サイズ、パス、再生ボタン）を表示する。

- [ ] **Step 1: ハブを開く配線をする**

「ハブを開く」ボタンで `rfd` のファイル選択→coreの `open_hub_with_feedback` 相当を呼び、成功時にイベントブリッジ経由で `final-object-returning` を受けてSignalへ載せる。失敗時はcoreが送るエラーダイアログがそのまま表示される。

- [ ] **Step 2: グリッドを実装する**

仮想化グリッド（spikeの `ThumbGrid` 相当をシェル内に取り込み、本番化する）で、項目はハブ情報の `images` 配列から作る。画像URLはリゾルバ経由のプロトコルURLのみとし、実パスはUIに載せない。ホバー時はフィルムストリップ画像へ、クリップがある項目は `<video>`（autoplay/muted/loop）へ切り替える。

- [ ] **Step 3: 詳細表示と再生をする**

選択項目の詳細欄（上記項目）を表示し、「開く」ボタンでcoreの `open_media_at_timestamp` 相当を呼ぶ。詳細表示は当面読み取り専用とする（メタデータ編集は対象外）。

- [ ] **Step 4: コピー済みテストハブで確認する**

起動→ハブコピー（`dioxus-spike-hub`）を開く→サムネイル表示とホバー切替、詳細表示を確認する。原本SHA-256が不変であることも確認する（証跡スクリーンショットを残す）。

- [ ] **Step 5: Commit**

```bash
git add apps/vha-desktop/src/home.rs apps/vha-desktop/src/app.rs apps/vha-desktop/src/main.rs
git commit -m "feat(desktop): open hub and home grid with details"
```

### Task 5: 新規ハブ作成ウィザードと取り込み

**Files:**
- Create: `apps/vha-desktop/src/wizard.rs`
- Modify: `apps/vha-desktop/src/app.rs`、`apps/vha-desktop/src/home.rs`（取り込み完了後の遷移）

**Interfaces:**
- Consumes: `handlers::start_import`（core）、`handlers::cancel_current_import`（core）、進捗イベント `import-progress-update`
- Produces: ウィザード画面（ハブ名、出力先フォルダ、ソースフォルダ追加、撮影設定の最小項目）と取り込み進捗表示。完了時は自動でハブを開いた状態になる。

- [ ] **Step 1: ウィザード画面を作る**

入力項目はcoreの `start_import` が要求する引数形に合わせる（不明点は現在の `ipc.rs` アダプタとハンドラ実装から読み取る）。フォルダ選択は `rfd` を使う。検証はcore側の既存検証（ハブ名の妥当性、重複名）に委ね、エラーダイアログは既存経路で表示する。

- [ ] **Step 2: 取り込みの配線をする**

開始→進捗表示（チャンネルブリッジ経由）→完了で `final-object-returning` を受けてホームへ遷移する。キャンセルボタンを付け、coreのキャンセルを呼ぶ。

- [ ] **Step 3: テスト用空フォルダで確認する**

Step 1の検証用フォルダとして `dioxus-spike-videos`（コピー2本のみ）をソースに指定し、新規ハブを作成して取り込みが完了し、生成メディアが新ハブの `vha-<name>` 配下にできることを確認する（出力先は一時フォルダ）。証跡を残す。

- [ ] **Step 4: Commit**

```bash
git add apps/vha-desktop/src/wizard.rs apps/vha-desktop/src/app.rs apps/vha-desktop/src/home.rs
git commit -m "feat(desktop): new hub wizard and import flow"
```

### Task 6: 設定画面と save-on-change

**Files:**
- Create: `apps/vha-desktop/src/settings.rs`
- Create: `apps/vha-desktop/src/close_state.rs`（Task 1の原型を本番化: スナップショット更新ヘルパー）
- Modify: `apps/vha-desktop/src/app.rs`、`apps/vha-desktop/src/main.rs`（起動時ロードと配線）

**Interfaces:**
- Consumes: coreの `settings::load` / `settings::save`（`state.settings_file()` 経由）、`hub::save`、`handlers::close_with_save`（Task 7で使用）
- Produces: 起動時に設定を読み込む処理、設定画面（撮影設定の最小項目と表示設定）、変更の都度保存（save-on-change）。ハブ情報の変更（このフェーズでUIが提供する範囲）も同方式で即時保存する。

- [ ] **Step 1: 起動時ロードを配線する**

設定ファイルを読み、画面の初期値に反映する。言語表示は当面、既存のメッセージ埋め込み（coreの `state` 内蔵 `en.json`）の範囲でよい（多言語切替の本格対応はフェーズ3）。

- [ ] **Step 2: 設定画面と即時保存を実装する**

項目変更のたびに設定を保存し、`CloseSnapshot` の設定スナップショットも同時に更新する（保存失敗時はエラーを表示し、スナップショットは成功時のみ更新する）。

- [ ] **Step 3: ハブ情報変更時の即時保存を配線する**

このフェーズでUIが変更するハブ情報（ある場合）について、変更の都度 `hub::save` で保存し、スナップショットを更新する。debounceが要るほどの頻度変更はこのフェーズのUIには無いことを確認し、要る場合は最小のdebounceを入れる。

- [ ] **Step 4: 保存の確認をする**

設定を変更→アプリ終了→設定ファイルに反映されていること、保存先を壊した場合にエラーが表示され、設定ファイルが壊れないことを確認する。

- [ ] **Step 5: Commit**

```bash
git add apps/vha-desktop/src/settings.rs apps/vha-desktop/src/close_state.rs apps/vha-desktop/src/app.rs apps/vha-desktop/src/main.rs
git commit -m "feat(desktop): settings screen with save-on-change"
```

### Task 7: 終了経路の本番配線（veto＋トレイQuit併設）

**Files:**
- Modify: `apps/vha-desktop/src/close_state.rs`（保存チェック本体）
- Modify: `apps/vha-desktop/src/main.rs`（veto登録とトレイ初期化）
- Test: GUI検証手順（下記）

**Interfaces:**
- Consumes: `handlers::close_with_save`（coreの中核: 設定→ハブの順で保存し、成功で `allow_quit` 相当の確定、失敗でダイアログ送出）
- Produces:
  - vetoハンドラ: `CloseSnapshot` を読んで `close_with_save` 相当の保存を同期実行し、成功→`true`、失敗→`false`（エラーは既存経路で表示）。保存は `Arc<Mutex<CloseSnapshot>>` のスナップショットに対して行い、完了後にスナップショット側のdirtyを落とす。
  - トレイQuit: 通常メニュー項目（名前空間付きid）＋ `use_muda_event_handler` 経由。成功→vetoと同条件で終了、失敗→表示＋フォーカス＋エラー（隠さない）。

- [ ] **Step 1: 保存チェックを実装する**

Task 6のスナップショット更新と対になる保存関数を `close_state` に置く（設定とハブの保存はcoreの既存関数を使い、順序は `close_with_save` と同一にする）。

- [ ] **Step 2: vetoとトレイを配線する**

起動時にvetoハンドラをDesktopContextへ登録し、トレイQuitハンドラを追加する。OS closeに対してはvetoが最終決定者であり、トレイQuitは同じ保存チェックを共有する。

- [ ] **Step 3: 反復検証をする**

(a) 正常系: dirty状態で×→保存されて終了する。(b) 保存失敗系: 保存先を壊して×→無入力3秒後も開いたままでエラー表示、直して×→終了する（Task 1の20試行基準で再実行し、すべて合格すること）。(c) トレイQuitの正常/失敗の各10回反復（GATE入口条件3の閾値）。結果と証跡を残す。

- [ ] **Step 4: Commit**

```bash
git add apps/vha-desktop/src/close_state.rs apps/vha-desktop/src/main.rs apps/vha-desktop/gate-regression
git commit -m "feat(desktop): wire close-veto and tray quit through shared save check"
```

### Task 8: フェーズ2完了記録と最終検証

**Files:**
- Modify: `tools/dioxus-spike/GATE_RESULTS.md`（Phase 2完了記録を追記）
- Test: ワークスペース全体＋GUI通し確認（下記）

**Interfaces:**
- Consumes: Task 1〜7の成果物
- Produces: フェーズ2完了時の確定記録（残存リスクとフェーズ3への申し送り）

- [ ] **Step 1: 通し確認をする**

起動→ハブコピーを開く→取り込み（テスト用空フォルダ）→設定変更→終了（正常系・失敗系の両方）を通しで確認し、原本SHA-256が不変であることも確認する。

- [ ] **Step 2: テストとビルドを確認する**

Run: `cargo test --workspace`、`cargo build -p vha-desktop`、`cargo build --manifest-path src-tauri/Cargo.toml`
Expected: 全テスト合格（無視2件は従来の名前のまま）、両アプリがビルドできる。

- [ ] **Step 3: 完了記録を追記する**

GATE_RESULTS.mdにPhase 2完了記録（達成範囲、未達成/後送り項目、残存リスク、フェーズ3の入力条件）を追記する。

- [ ] **Step 4: Commit**

```bash
git add tools/dioxus-spike/GATE_RESULTS.md apps/vha-desktop/gate-regression
git commit -m "docs(spike): record phase 2 completion and remaining risks"
```
