# コンタクトシート / Bins 実装プラン

> **For agentic workers:** サブエージェント駆動で実行する。Implementer は実装とテストまで、コントローラが差分レビュー後にコミットする。

**Goal:** 表示中のギャラリーから PNG のコンタクトシートを生成でき、階層化した Bins にメディアを整理できるようにする。

**Architecture:** `contact_sheet.rs`（`image` クレートで合成する純粋関数 + ファイル書き出し）と `bins.rs`（`playlists.json` と同じ serde モデル・原子的保存、parentId によるツリー + 純粋ヘルパー）を追加し、UI はホームのツールバー/サイドパネルから呼ぶ。

**Tech Stack:** Rust 2021 / Dioxus 0.7.10 / serde_json / `image`（新規、JPEG デコードと PNG エンコードのみ）。

**Spec:** 会話で承認済みの設計（2026-12-17）をこのプランに内包する。v1 のコンタクトシートは画像グリッドのみでキャプションなし（フォント描画の依存を増やさないため）。Bins のアイテムはプレイリストと同じ「追加時点のスナップショット」。

## Global Constraints

- テストはリポジトリルートから `cargo test --manifest-path apps/vha-desktop/Cargo.toml`。
- 新規クレート依存は `image` のみ（`apps/vha-desktop/Cargo.toml`）。
- 外部ツールや参照元アプリへの言及をコード・コメント・文書に書かない。
- 実装エージェントはコミットしない。コントローラがレビュー後にコミットする。push しない。

## Review Focus

1. 空のギャラリー → エラーではなく明確なメッセージ（シートを作らない）
2. サムネイル欠損ファイル → スキップして残りで生成（1枚でも欠ければ全体失敗にしない）
3. 大量項目（数百）→ 列数固定でも行数が破綻しない・メモリは画像サイズ比例
4. Bins の親削除 → 子孫と所属アイテムの扱いが確認ダイアログの件数と一致
5. 循環参照（自分自身/子孫を親に指定）→ 拒否

---

### Task 1: `bins.rs`（モデル・保存・ツリー操作）

**Files:**
- Create: `apps/vha-desktop/src/bins.rs`
- Modify: `apps/vha-desktop/src/main.rs`（`mod bins;`）

**Interfaces:**
- Consumes: `playlists::PlaylistItem`（アイテムのスナップショット型を再利用）
- Produces:
  - `pub struct Bin { pub id: String, pub name: String, pub parent_id: Option<String>, pub items: Vec<PlaylistItem> }`
  - `pub struct BinsFile { pub version: u32, pub bins: Vec<Bin> }`（Default: version 1・空）
  - `pub fn bins_path(settings_dir: &Path) -> PathBuf`（`bins.json`）
  - `pub fn load_bins(path: &Path) -> Result<BinsFile, String>` / `pub fn save_bins(path: &Path, data: &BinsFile) -> Result<(), String>`（playlists と同じ原子的保存 + `.bak`）
  - `pub fn children(bins: &[Bin], parent: Option<&str>) -> Vec<usize>`（parentId 一致、並びは保存順）
  - `pub fn depth_first(bins: &[Bin]) -> Vec<(usize, usize)>`（ルートから子を再帰、深さ付き。親が見つからない孤児はルート扱い）
  - `pub fn subtree_ids(bins: &[Bin], id: &str) -> Vec<String>`（自分 + 子孫。循環データでも終了する）
  - `pub fn can_set_parent(bins: &[Bin], id: &str, new_parent: Option<&str>) -> bool`（自分自身・子孫を親にすると false）
  - `pub fn unique_name(wanted: &str, existing: &[&str]) -> String`（既定名 `Bin`）
  - `pub fn new_bin_id(existing: &[Bin]) -> String`（`bn-{nanos}` + 衝突接尾）

- [ ] **Step 1: 失敗するテスト**: 保存往復（日本語名）、破損 JSON は Err、`depth_first` が親子順（ルート2つ + 子 + 孫）、`subtree_ids`、`can_set_parent`（自分/子孫/他人）、循環データでも `depth_first` が終了、`unique_name`。
- [ ] **Step 2: 失敗を確認** `cargo test --manifest-path apps/vha-desktop/Cargo.toml bins`
- [ ] **Step 3: 実装**（`playlists.rs` の保存・名前・id 生成を参考にする）
- [ ] **Step 4: パス確認** → PASS（全体 green）
- [ ] **Step 5: コントローラへ報告（コミットなし）**

---

### Task 2: `contact_sheet.rs`（PNG 合成）

**Files:**
- Create: `apps/vha-desktop/src/contact_sheet.rs`
- Modify: `apps/vha-desktop/src/main.rs`（`mod contact_sheet;`）
- Modify: `apps/vha-desktop/Cargo.toml`（`image = "0.25"`、features は default でよい）

**Interfaces:**
- Consumes: `image` クレート
- Produces:
  - `pub const SHEET_COLUMNS: u32 = 5` / `pub const SHEET_TILE_W: u32 = 240` / `pub const SHEET_TILE_H: u32 = 135` / `pub const SHEET_GAP: u32 = 4`
  - `pub fn sheet_dimensions(count: usize, columns: u32, tile_w: u32, tile_h: u32, gap: u32) -> (u32, u32)`（0件でも最低 1x1 を返さない: `(0,0)`）
  - `pub fn compose_sheet(tiles: &[image::RgbImage], columns: u32, tile_w: u32, tile_h: u32, gap: u32) -> image::RgbImage`（各タイルをリサイズしてグリッド配置。背景は黒。空入力は 1x1 の黒画像）
  - `pub fn load_thumbnail(path: &Path, tile_w: u32, tile_h: u32) -> Option<image::RgbImage>`（読めなければ None）
  - `pub fn save_sheet(path: &Path, sheet: &image::RgbImage) -> Result<(), String>`

- [ ] **Step 1: 失敗するテスト**: `sheet_dimensions` の数式（1件・5件・6件・0件）、`compose_sheet` に赤/青の 2x2 タイルを渡して配置座標の画素色を検証（2x2 をタイルサイズにリサイズ）、空入力の 1x1、`save_sheet` → 読み直しで寸法一致。
- [ ] **Step 2: 失敗を確認** `cargo test --manifest-path apps/vha-desktop/Cargo.toml contact_sheet`
- [ ] **Step 3: 実装**（`image::imageops::resize` は `FilterType::Triangle` など。`DynamicImage` を使わず `RgbImage` に統一してよい）
- [ ] **Step 4: パス確認** → PASS（全体 green）
- [ ] **Step 5: コントローラへ報告（コミットなし）**

---

### Task 3: UI 配線（コンタクトシート書き出し + Bins パネル）

Task 1・2 に依存。**1エージェントで両方を実装する**。

**Files:**
- Modify: `apps/vha-desktop/src/app.rs`（Bins の読み込み Signal、保存、`handle_event` は変更なし）
- Modify: `apps/vha-desktop/src/home.rs`（Bins パネル、コンタクトシートボタン、ギャラリーのサムネイルパス解決）

**Interfaces:**
- Consumes: Task 1・2 の全関数、既存のフィルタ済み `Vec<GridItem>`、ハブの thumbnails ディレクトリ（`media_resolver` か既存のサムネイルパス構築を grep して合わせる）、`PlaylistItem` 構築の既存ヘルパー
- Produces: UI のみ

- [ ] **Step 1: 純粋ロジックのテスト**: シート対象（フィルタ済み・削除済み除外・写真含む）のインデックス選択や、Bin ツリー表示行の組み立てを純粋関数に切り出したらテストを書く。
- [ ] **Step 2: 失敗を確認**
- [ ] **Step 3: 実装**
  - **コンタクトシート**: ツールバーに「コンタクトシート」ボタン → `rfd::AsyncFileDialog` で PNG 保存先 → フィルタ済み項目のハブサムネイル（`<asset>/thumbnails/<hash>.jpg`）を `load_thumbnail` で読み、`compose_sheet` → `save_sheet`。欠損はスキップし、件数を status_note に（0件なら「対象がありません」）。
  - **Bins パネル**: サイド領域にツリー（`depth_first`、インデントは深さ×12px）。操作: ルート Bin 追加、子 Bin 追加、リネーム（インライン）、削除（確認: 子孫 Bin 数とアイテム数を表示し、サブツリーごと削除）。選択中 Bin に「選択中の動画を追加」（ギャラリーの複数選択を利用。選択が無ければ何もしない）。Bin を開くとアイテム一覧（再生・削除・全再生は既存のプレイリスト詳細のヘルパーを流用）。保存は変更ごと、読み込み失敗時は保存ブロック。
- [ ] **Step 4: パス確認** `cargo test --manifest-path apps/vha-desktop/Cargo.toml` → 全 PASS、`cargo check` 新規警告なし
- [ ] **Step 5: コントローラへ報告（コミットなし）**

---

## 実行順序

1. Task 1 と Task 2 を**並列**（bins.rs vs contact_sheet.rs + Cargo.toml でファイル非重複）
2. Task 3（UI、両方に依存・単独）
3. コントローラの最終レビュー + 全体テスト + コミット
