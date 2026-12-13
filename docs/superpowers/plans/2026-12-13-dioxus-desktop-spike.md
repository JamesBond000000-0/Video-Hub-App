# Dioxus Desktop Spike Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Dioxus Desktop方式（設計書の方式1）が成り立つかを、フェーズ0の使い捨てspikeで検証し、Go/No-Goを判定する。

**Architecture:** リポジトリ内の `tools/dioxus-spike/` に単独のRustバイナリcrateを作る。画面はDioxus（RSX+Signal）、バックエンドはspike内の最小モジュール（ハブ解析・取り込み・メディア解決）に限定し、`src-tauri` と `src/`（Angular）には一切触れない。検証結果を `SPIKE_RESULTS.md` に集約する。

**Tech Stack:** Rust（環境の `rustc/cargo 1.100.1`）、Dioxus（`cargo add dioxus --features desktop` で解決される当時の安定版をCargo.lockに固定。`dx` CLIは未インストールのため使わず、`cargo run` で起動する）、serde/serde_json、walkdir、rfd（ネイティブファイルダイアログ）、ffprobe/ffmpeg（PATH上のもの。探索順: `VHA_FFPROBE_PATH`/`VHA_FFMPEG_PATH` 環境変数→PATH）

**Spec:** docs/superpowers/specs/2026-12-13-dioxus-desktop-migration-design.md

## Global Constraints

- 目的はRust 1言語化の成立確認であり、パフォーマンス目標値は置かない。
- spike成果物は使い捨て。本番コード（`src/`、`src-tauri/`、`node/`）を変更しない。
- データ互換が必須の前提: `.vha2` version 3、`vha-<hubName>/` 配下の thumbnails/filmstrips/clips、`faces/`、`settings.json`。
- テスト用ビデオは指定2本のみ使用する。追加が必要になった場合は事前にユーザーの許可を得る。
  - `C:\Users\match\Downloads\aniota\ジェラードン「マジックバー」【キングオブコント決勝披露ネタ】 - ジェラードンチャンネル (1080p, h264).mp4`
  - `C:\Users\match\Downloads\aniota\Jeremy Zucker - comethru (Official Video) - JeremyZuckerVEVO (1080p, h264).mp4`
- ビデオ試験では空フォルダ `C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos\` を用意し、上記2本のコピーだけを置いてそのフォルダだけをスキャン対象にする。
- `C:\Users\match\Downloads\aniota` 自体をスキャン対象にしない。
- 既存ハブ `C:\Users\match\AppData\Local\Temp\opencode\visual-check2`（`gerrardon.vha2`）はコピーに対してだけ検証し、原本を変更しない。
- 閉じる時保存フロー（中断→保存→終了／保存失敗時は開いたまま）だけが必須パリティ。境界なし装飾・テーマ追随・ホバー動画制御は代替可。
- フェーズ0にはコード署名を含めない（配布は個人利用・未署名で確定済み。本計画のスコープ外）。

## Review Focus

1. スキャン対象を `Downloads\aniota` に誤指定し範囲が広がる → Task 3で「スキャン結果は厳密に2件、表示ルートは専用フォルダのみ」を確認する。
2. メディア配信パスが `vha-<hubName>/` の外へ出る（パストラバーサル） → Task 2の `resolve_media` テストで拒否されることを固定する。
3. 既存ハブ原本を上書きしてしまう → Task 2で検証前後の `gerrardon.vha2` のSHA-256一致を確認し、spikeが触るのはコピーのみとする。
4. 閉じる時保存ができずにデータが失われる → Task 5で「保存失敗時は閉じずに開いたまま」を必須のまま検証し、成立しなければNo-Goとする。
5. 仮想化がなく数千件のDOMで固まる → Task 4で描画ノード数が全件数より十分少ないことを、ウィンドウ計算の単体テストと画面確認で固定する。

## File Structure

```
tools/dioxus-spike/
  Cargo.toml            spikeバイナリ（dioxus desktop / serde / walkdir / rfd）
  src/main.rs           Dioxusアプリ起動、画面ルーティング（spike用単一画面）
  src/hub.rs            .vha2解析（最小構造体）とメディアパス解決
  src/import_probe.rs   フォルダスキャン、ffprobeメタデータ取得、ffmpegサムネイル生成
  src/grid.rs           サムネイル一覧のウィンドウ計算とグリッド部品
  src/close_probe.rs    閉じる時保存の検証用セーブマーカー書き込み
  SPIKE_RESULTS.md      項目1〜6の検証結果とGo/No-Go判定（Task 6で作成）
  results/              スクリーンショット等の証跡（Task 1〜5で追加）
```

---

### Task 1: スパイクの足場とウィンドウ基本動作の確認

**Files:**
- Create: `tools/dioxus-spike/Cargo.toml`
- Create: `tools/dioxus-spike/src/main.rs`
- Create: `tools/dioxus-spike/results/`（証跡置き場）

**Interfaces:**
- Consumes: なし
- Produces: `fn main()` がDioxus Desktopアプリを起動する。画面にはタイトル「Dioxus Spike」と、後続タスクの検証結果を表示する領域（Signalで更新可能）がある。

- [ ] **Step 1: crateを作成し、Dioxusバージョンを固定する**

`dioxus` を `--features desktop` で追加し、解決されたバージョンをCargo.lockに固定する。`dx` CLIは使わない。

- [ ] **Step 2: 最小のDioxusアプリを書く**

`main.rs` に、タイトル表示と空の状態表示だけのRSXコンポーネントを書き、`fn main()` から起動する。

- [ ] **Step 3: ビルドと起動を確認する**

Run: `cargo run --manifest-path tools/dioxus-spike/Cargo.toml`
Expected: ビルドが成功し、ウィンドウが開いてタイトルが見える。ウィンドウを閉じられることも確認する。スクリーンショットを `tools/dioxus-spike/results/01-launch.png` に保存する。

- [ ] **Step 4: ウィンドウ周りのAPIの有無を記録する（このタスクでは実装しない）**

固定したDioxusバージョンのdesktop APIをcrateソースで確認し、「境界なし装飾」「OSテーマ変更通知」「クローズ割込み（閉じる時保存）」の可否を `SPIKE_RESULTS.md` の下書きにメモする。APIの正確なシグネチャもここに記録し、Task 5ではこの記録だけを使って実装する。

- [ ] **Step 5: Commit**

```bash
git add tools/dioxus-spike/Cargo.toml tools/dioxus-spike/Cargo.lock tools/dioxus-spike/src/main.rs
git commit -m "spike(dioxus): scaffold desktop app and probe window APIs"
```

### Task 2: ハブコピーを開いてサムネイル／フィルムストリップを表示する

**Files:**
- Create: `tools/dioxus-spike/src/hub.rs`
- Modify: `tools/dioxus-spike/src/main.rs`
- Test: `tools/dioxus-spike/src/hub.rs` 内の単体テスト

**Interfaces:**
- Consumes: Task 1のアプリ起動
- Produces:
  - `struct HubEntry { hash: String, file_name: String, clean_name: String, duration: Option<f64>, width: Option<u32>, height: Option<u32> }`
  - `struct ParsedHub { hub_name: String, hub_dir: PathBuf, asset_dir: PathBuf, entries: Vec<HubEntry> }`
  - `fn parse_hub(path: &Path) -> Result<ParsedHub, String>`（`.vha2` のJSONを読み、`asset_dir` は `<hub_dir>/vha-<hub_name>` とする。`inputDirs` は読まない）
  - `fn resolve_media(asset_dir: &Path, kind: &str, hash: &str) -> Result<PathBuf, String>`（`kind` は `"thumbnails"` / `"filmstrips"`。結果が `asset_dir` 配下でないパスになる場合は `Err`）

- [ ] **Step 1: テスト用ハブのコピーを作る**

`C:\Users\match\AppData\Local\Temp\opencode\visual-check2` 全体を
`C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-hub\` にコピーする。
コピー前に原本 `gerrardon.vha2` のSHA-256を記録しておく。

- [ ] **Step 2: 失敗するテストを書く**

`hub.rs` に単体テストを書く: ①コピーの `gerrardon.vha2` を `parse_hub` すると `hub_name == "gerrardon"` かつ `entries` が1件で `hash == "c28571fe5a7d923c8e660523352b58a1"` であること。② `resolve_media` に `hash = "../settings"` のようなトラバーサル文字列を渡すと `Err` になること。

- [ ] **Step 3: テストが失敗することを確認する**

Run: `cargo test --manifest-path tools/dioxus-spike/Cargo.toml hub`
Expected: FAIL（`parse_hub` 未定義）

- [ ] **Step 4: `parse_hub` と `resolve_media` を実装する**

JSON解析はserde。`resolve_media` は `asset_dir.join(kind).join(format!("{hash}.jpg"))` を正規化し、`asset_dir` 配下でなければ `Err` を返す。

- [ ] **Step 5: テストが通ることを確認する**

Run: `cargo test --manifest-path tools/dioxus-spike/Cargo.toml hub`
Expected: PASS

- [ ] **Step 6: ダイアログでハブコピーを開く画面を追加する**

「ハブを開く」ボタンを置き、`rfd` のファイルダイアログで `.vha2` を選択させる。選択されたコピーを `parse_hub` し、エントリのサムネイルとフィルムストリップ（ホバーでフィルムストリップ画像に切り替わる）を表示する。ダイアログ初期フォルダは `dioxus-spike-hub` とする。

- [ ] **Step 7: メディア配信の方式を決めて実装する**

決定手順: ①固定したdioxus-desktopのAPIにカスタムプロトコル（例: `asset:` 相当の登録）があればそれを使い、`resolve_media` の結果だけを配信する。②なければ `127.0.0.1` のエフェメラルポートで待ち受ける最小のローカルHTTPサーバーを別スレッドで立て、`resolve_media` の結果だけをRange対応付きで配信する（動画再生検証に使うTask 4からも使う）。どちらの方式になったかと理由を `SPIKE_RESULTS.md` に記録する。配信スコープは `asset_dir` 配下のみを維持する。

- [ ] **Step 8: 起動して表示を確認し、原本不変を確認する**

Run: `cargo run --manifest-path tools/dioxus-spike/Cargo.toml`
Expected: ハブコピーを開くとJeremy Zuckerのエントリのサムネイルが表示される。スクリーンショットを `tools/dioxus-spike/results/02-hub-thumb.png` に保存する。検証後に原本 `gerrardon.vha2` のSHA-256が記録値と一致することを確認する。

- [ ] **Step 9: Commit**

```bash
git add tools/dioxus-spike/src/hub.rs tools/dioxus-spike/src/main.rs
git commit -m "spike(dioxus): open hub copy and serve scoped media"
```

### Task 3: 空フォルダの2本だけを取り込む（スキャン／メタデータ／サムネイル生成）

**Files:**
- Create: `tools/dioxus-spike/src/import_probe.rs`
- Modify: `tools/dioxus-spike/src/main.rs`
- Test: `tools/dioxus-spike/src/import_probe.rs` 内の単体テスト

**Interfaces:**
- Consumes: Task 2の画面とメディア配信
- Produces:
  - `fn scan_videos(root: &Path) -> Vec<PathBuf>`（再帰走査。拡張子 `mp4`（大文字小文字不問）のみ、`vha-` で始まるディレクトリは除外。ソート済みを返す）
  - `fn locate_ffprobe() -> Result<PathBuf, String>`（`VHA_FFPROBE_PATH` → PATH の順）
  - `fn locate_ffmpeg() -> Result<PathBuf, String>`（`VHA_FFMPEG_PATH` → PATH の順）
  - `fn probe_metadata(ffprobe: &Path, path: &Path) -> Result<VideoMeta, String>`、`struct VideoMeta { duration_sec: f64, width: u32, height: u32 }`
  - `fn make_thumbnail(ffmpeg: &Path, src: &Path, out_dir: &Path, hash: &str) -> Result<PathBuf, String>`（`<hash>.jpg` を生成）

- [ ] **Step 1: テスト用フォルダを準備する**

`C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos\` を空で作成し、指定2本のmp4を**コピー**で置く（原本は移動しない）。置いたファイルが2本だけであることを一覧で確認する。

- [ ] **Step 2: 失敗するテストを書く**

単体テストで一時フォルダに `a.mp4`、`b.MP4`、`c.txt` と `vha-x/d.mp4` を作り、`scan_videos` が `[a.mp4, b.MP4]` の2件だけを返すことを固定する（実ビデオは使わない）。

- [ ] **Step 3: テストが失敗することを確認する**

Run: `cargo test --manifest-path tools/dioxus-spike/Cargo.toml import_probe`
Expected: FAIL（`scan_videos` 未定義）

- [ ] **Step 4: `import_probe.rs` を実装する**

`scan_videos` はwalkdirで再帰し、`vha-` プレフィックスのディレクトリをスキップする。`probe_metadata` は `ffprobe -v error -select_streams v:0 -show_entries stream=width,height,duration -of json <path>` を実行し、結果を `VideoMeta` に変換する。`make_thumbnail` は `ffmpeg -y -ss 5 -i <src> -frames:v 1 <out>` 相当で1枚だけ生成する。ffprobe/ffmpegが見つからない場合は `Err` を返し、画面にその旨を出す（黙って0件にしない）。

- [ ] **Step 5: テストが通ることを確認する**

Run: `cargo test --manifest-path tools/dioxus-spike/Cargo.toml import_probe`
Expected: PASS

- [ ] **Step 6: 取り込みボタンと結果表示を追加する**

「テストフォルダを取り込む」ボタンを置き、押すと `dioxus-spike-videos` をスキャンし、各mp4についてメタデータ表示と、サムネイルを `C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-out\` へ生成して画面に表示する。画面上にスキャンルートのパスを必ず表示する。

- [ ] **Step 7: 起動して2本だけ取り込まれることを確認する**

Run: `cargo run --manifest-path tools/dioxus-spike/Cargo.toml`
Expected: 取り込み結果がちょうど2件（ジェラードンとJeremy Zucker）で、各々に幅1920・高さ1080のメタデータとサムネイル表示がある。`Downloads\aniota` の他のファイルが含まれていないことを画面表示で確認する。スクリーンショットを `tools/dioxus-spike/results/03-import.png` に保存する。

- [ ] **Step 8: Commit**

```bash
git add tools/dioxus-spike/src/import_probe.rs tools/dioxus-spike/src/main.rs
git commit -m "spike(dioxus): scan exactly two test videos and probe metadata"
```

### Task 4: 仮想化グリッドとホバー動画プレビュー（代替はフィルムストリップ）

**Files:**
- Create: `tools/dioxus-spike/src/grid.rs`
- Modify: `tools/dioxus-spike/src/main.rs`
- Test: `tools/dioxus-spike/src/grid.rs` 内の単体テスト

**Interfaces:**
- Consumes: Task 2の `ParsedHub`/`HubEntry` とメディア配信、Task 3の取り込み結果
- Produces:
  - `fn visible_range(total: usize, first_visible_row: usize, visible_rows: usize, columns: usize) -> (usize, usize)`（表示すべき行範囲から要素の `[start, end)` を返す）
  - RSXコンポーネント `ThumbGrid`（Task 2/3のエントリ一覧を表示し、ホバーしたエントリをSignalに保持する）

- [ ] **Step 1: 失敗するテストを書く**

`visible_range(5000, 10, 5, 4)` が `(40, 60)` を返し、`visible_range(5000, 1249, 5, 4)` が末尾で5000を超えないこと、を固定する。

- [ ] **Step 2: テストが失敗することを確認する**

Run: `cargo test --manifest-path tools/dioxus-spike/Cargo.toml grid`
Expected: FAIL（`visible_range` 未定義）

- [ ] **Step 3: `visible_range` を実装してテストを通す**

Run: `cargo test --manifest-path tools/dioxus-spike/Cargo.toml grid`
Expected: PASS

- [ ] **Step 4: グリッド画面を実装する**

Task 2/3のエントリに加え、ダミーデータの生成ボタンを置く（ダミーは実ビデオを使わず、メモリ上で5,000件の `HubEntry` を作り、サムネイル画像は既存の1枚を流用して表示する）。スクロール量から表示行を計算し、`visible_range` の範囲だけを描画する。ホバー時はエントリをSignalに保持し、ホバー中のみ `<video>`（Task 2の配信URL、自動再生・ミュート・ループ）でプレビューする。`<video>` の再生制御が成立しない場合は、ホバー時にフィルムストリップ画像を切り替える代替にし、その旨を `SPIKE_RESULTS.md` に記録する。

- [ ] **Step 5: 起動して仮想化とホバー動作を確認する**

Run: `cargo run --manifest-path tools/dioxus-spike/Cargo.toml`
Expected: ダミー5,000件でもスクロールが破綻せず、描画される要素数が全件より十分少ない（≒表示行×列数）。実エントリにホバーすると動画プレビュー再生またはフィルムストリップ切り替えのどちらか一方が成立する。スクリーンショットを `tools/dioxus-spike/results/04-grid-hover.png` に保存し、成立した方を `SPIKE_RESULTS.md` に記録する。

- [ ] **Step 6: Commit**

```bash
git add tools/dioxus-spike/src/grid.rs tools/dioxus-spike/src/main.rs
git commit -m "spike(dioxus): windowed grid and hover video probe"
```

### Task 5: 閉じる時保存フローの再現性検証【必須パリティ】

**Files:**
- Create: `tools/dioxus-spike/src/close_probe.rs`
- Modify: `tools/dioxus-spike/src/main.rs`

**Interfaces:**
- Consumes: Task 1 Step 4で記録したウィンドウ閉イベントAPIのシグネチャ、Task 2/3の画面状態（未保存変更の有無を表すSignal）
- Produces: `fn save_marker(dir: &Path, payload: &str) -> Result<(), String>`（一時ファイル経由で書き換えて `<dir>/spike-state.json` を更新する）

- [ ] **Step 1: 未保存状態の保持とマーカー保存を実装する**

画面に「未保存状態を作る」ボタン（Signalをdirtyにする）と、dirty時に終了しようとすると `save_marker` を呼ぶクローズ割込みを追加する。保存先は `C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-out\spike-state.json`。

- [ ] **Step 2: 正常系を確認する**

dirty状態でウィンドウの閉じる操作を行う。
Expected: 保存が走ってから終了し、`spike-state.json` が更新されている。

- [ ] **Step 3: 異常系を確認する**

保存先フォルダを書き込み不可にし（フォルダを別名に置換する等）、dirty状態で閉じる操作を行う。
Expected: 終了せずウィンドウが開いたまま画面にエラーが表示される。

- [ ] **Step 4: APIにクローズ割込みがなければNo-Goとして記録し、ここで止まる**

固定版APIに閉じる操作を中断できる手段がなければ（自前タイトルバーの閉じるボタンでしか代替できない場合を含む）、代替案で誤魔化さず、「必須パリティが成立しない」として記録し、Task 6の判定をNo-Goにする。

- [ ] **Step 5: Commit**

```bash
git add tools/dioxus-spike/src/close_probe.rs tools/dioxus-spike/src/main.rs
git commit -m "spike(dioxus): probe close-to-save interception"
```

### Task 6: 検証メモとGo/No-Go判定

**Files:**
- Create: `tools/dioxus-spike/SPIKE_RESULTS.md`

**Interfaces:**
- Consumes: Task 1〜5の記録と `results/` の証跡
- Produces: 判定文書（本計画の最終成果物）

- [ ] **Step 1: 項目1〜6の結果表を書く**

各項目について「成立／代替で成立／不成立」、根拠（スクリーンショット、テスト結果、出力ファイル）、および代替内容（メディア配信方式、ホバー方式、ウィンドウ装飾、テーマ追随）を1行で記録する。

- [ ] **Step 2: Go/No-Go判定を書く**

基準（設計書§6）: 項目1〜3が成立し、4は再生制御またはフィルムストリップ代替が確認でき、5に破綻がなく、6の閉じる時保存が成立すればGo。不成立項目がある場合は、方式2への切り替えも含めた推奨を書く。

- [ ] **Step 3: 原本不変の最終確認を行う**

`C:\Users\match\AppData\Local\Temp\opencode\visual-check2\gerrardon.vha2` のSHA-256がTask 2で記録した値と一致することを確認し、結果を判定文書に添える。

- [ ] **Step 4: Commit**

```bash
git add tools/dioxus-spike/SPIKE_RESULTS.md tools/dioxus-spike/results
git commit -m "spike(dioxus): record results and go/no-go judgement"
```
