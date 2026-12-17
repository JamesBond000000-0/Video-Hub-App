# 整理系（Smart Bins / 重複の統合）実装プラン

> **For agentic workers:** サブエージェント駆動で実行する。Implementer は実装とテストまで、コントローラが差分レビュー後にコミットする。

**Goal:** 現在のフィルタ状態を Smart Bin として保存・再利用でき、重複グループを比較してメタデータを統合し不要分を削除できるようにする。

**Architecture:** `smart_bins.rs`（`playlists.rs` と同じ serde モデル + 原子的保存）と、`query.rs` の重複グループ化 + `duplicates.rs`（メタデータ統合の純粋関数）を追加し、UI はホームのサイドパネル2つ（Smart Bins / 重複）から呼ぶ。

**Tech Stack:** Rust 2021 / Dioxus 0.7.10 / serde_json。新規クレート依存なし。

**Spec:** 会話で承認済みの設計（2026-12-17）をこのプランに内包する。

## Global Constraints

- テストはリポジトリルートから `cargo test --manifest-path apps/vha-desktop/Cargo.toml`。
- 新規クレート依存なし。外部ツールや参照元アプリへの言及をコード・コメント・文書に書かない。
- 実装エージェントはコミットしない。コントローラがレビュー後にコミットする（変更点・追加点をコミット文に明記）。
- push はしない。
- `playlists.json` と同じ「破損時は上書き禁止・`.bak` 付き原子的保存」の規約を Smart Bins にも適用する。

## Review Focus（テストで固定する入力）

1. 空のフィルタ（デフォルト）の保存 → 適用で全フィルタが初期状態に戻る
2. 日本語を含む検索語・タグ集合 → JSON 往復で保持
3. 重複グループ: チェーン（a~b, b~c, a!~c）が1グループにまとまる / 単独項目は出ない
4. メタデータ統合: タグ和集合・重複なし、stars と timesPlayed は最大、notes は空を除いて連結
5. `smart_bins.json` 破損時: ロードが Err になり保存をブロックできる（既存値の上書きなし）

---

### Task 1: `smart_bins.rs`（モデル・保存・名前ヘルパー）

**Files:**
- Create: `apps/vha-desktop/src/smart_bins.rs`
- Modify: `apps/vha-desktop/src/main.rs`（`mod smart_bins;`）

**Interfaces:**
- Consumes: なし（純粋 + ファイル I/O）
- Produces:
  - `pub struct RangeSnapshot { pub left: f64, pub right: f64 }`
  - `pub struct FilterSnapshot { ... }`（フィールドは下記）
  - `pub struct SmartBin { pub id: String, pub name: String, pub pinned: bool, pub filter: FilterSnapshot }`
  - `pub struct SmartBinsFile { pub version: u32, pub bins: Vec<SmartBin> }`（`Default` は version 1・空）
  - `pub fn smart_bins_path(settings_dir: &Path) -> PathBuf`（`smart_bins.json`）
  - `pub fn load_smart_bins(path: &Path) -> Result<SmartBinsFile, String>`（無ければ Default、壊れていれば Err）
  - `pub fn save_smart_bins(path: &Path, data: &SmartBinsFile) -> Result<(), String>`（`.tmp` → `.bak` → rename）
  - `pub fn unique_name(wanted: &str, existing: &[&str]) -> String`（既定名 `スマートBin`、重複は ` (2)` 接尾）

`FilterSnapshot` は `#[serde(rename_all = "camelCase", default)]` で:
`search, magic, regex, fuzzy, starts_with: String` / `tag_union, tag_intersection, tag_exclusion, folder_union, folder_intersection, folder_exclusion, file_union, file_intersection, file_exclusion, notes_tokens: Vec<String>` / `duration_range, size_range, times_played_range, year_range, resolution_range, star_range: RangeSnapshot` / `person: String` / `sort_mode: String`（settings の `currentSort` と同じ文字列）/ `duplicate_mode: String`（`""`/`"length"`/`"size"`/`"hash"`）/ `range_enabled: RangeEnabled`（6つの bool: duration, size, timesPlayed, year, resolution, star）/ `show_only_favorites: bool` / `show_only_playlist: bool`
`RangeEnabled` も `#[serde(default)]` で全 false。

- [ ] **Step 1: 失敗するテスト**: 保存→読み込みの往復（日本語の検索語・タグ）、破損 JSON は Err、存在しないパスは Default、`unique_name` の接尾、serde の camelCase フィールド名。
- [ ] **Step 2: 失敗を確認** `cargo test --manifest-path apps/vha-desktop/Cargo.toml smart_bins`
- [ ] **Step 3: 実装**（`playlists.rs` の `load_playlists` / `save_playlists` / `unique_name` をそのまま参考にする。id 生成は playlists の id 生成と同じ流儀を grep して合わせる）
- [ ] **Step 4: パス確認** → PASS（全体テスト green）
- [ ] **Step 5: コントローラへ報告（コミットなし）**

---

### Task 2: 重複グループ化 + メタデータ統合

**Files:**
- Modify: `apps/vha-desktop/src/query.rs`（`duplicate_groups`）
- Create: `apps/vha-desktop/src/duplicates.rs`（統合ヘルパー）
- Modify: `apps/vha-desktop/src/main.rs`（`mod duplicates;`）

**Interfaces:**
- Consumes: `query::{GridItem, DupMode}`
- Produces:
  - `pub(crate) fn duplicate_groups(items: &[GridItem], mode: DupMode) -> Vec<Vec<usize>>`（`items` へのインデックス。`apply_duplicate_filter` と同じ閾値・同じソート順で、隣接チェーンの連続ランをグループ化。単独は除外。各項目は最大1グループ）
  - `pub struct MergeSummary { pub merged: usize, pub tags_added: usize }`
  - `pub fn merge_metadata(hub: &mut Value, keeper: usize, others: &[usize]) -> MergeSummary`（`hub["images"]` 上の操作。タグは和集合（重複なし・keeper の末尾に追加）、`stars` と `timesPlayed` は最大、`year` は keeper が無効なら他から、`notes` は空でないものを `" / "` 連結。範囲外・`deleted` の index は無視）

- [ ] **Step 1: 失敗するテスト**

```rust
// query.rs
#[test]
fn duplicate_groups_collects_chains_once() {
    // durations 10.0, 10.5, 11.2 (chain a~b~c) と 100.0（単独）
    let items = items_with_durations(&[10.0, 10.5, 11.2, 100.0]);
    let groups = duplicate_groups(&items, DupMode::Length);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].len(), 3);
}
// duplicates.rs
#[test]
fn merge_unions_tags_and_takes_maxima() {
    let mut hub = json!({"images": [
        {"fileName": "keep.mp4", "tags": ["a"], "stars": 1, "timesPlayed": 2, "notes": "n1"},
        {"fileName": "b.mp4", "tags": ["a", "b"], "stars": 5, "timesPlayed": 1, "notes": "n2"},
        {"fileName": "c.mp4", "tags": ["c"], "stars": 2, "timesPlayed": 7, "notes": ""}
    ]});
    let summary = merge_metadata(&mut hub, 0, &[1, 2]);
    assert_eq!(summary.merged, 2);
    assert_eq!(hub["images"][0]["tags"], json!(["a", "b", "c"]));
    assert_eq!(hub["images"][0]["stars"], json!(5.0));
    assert_eq!(hub["images"][0]["timesPlayed"], json!(7.0));
    assert_eq!(hub["images"][0]["notes"], json!("n1 / n2"));
}
```

（テストヘルパー `items_with_durations` は `GridItem` の必須フィールドを既存テストのものから流用して組み立てる）

- [ ] **Step 2: 失敗を確認**
- [ ] **Step 3: 実装**（`duplicate_groups` は `apply_duplicate_filter` の隣でソートと `adjacent` 判定を共通化してよい。`merge_metadata` は `as_f64`/`as_str` で安全に読み、配列・型違いでパニックしない）
- [ ] **Step 4: パス確認** → PASS
- [ ] **Step 5: コントローラへ報告（コミットなし）**

---

### Task 3: UI 配線（Smart Bins パネル + 重複パネル）

Task 1・2 に依存。**1エージェントで両パネルを実装する**（同じファイル群を触るため）。

**Files:**
- Modify: `apps/vha-desktop/src/app.rs`（Smart Bins の読み込み Signal、フィルタ状態のスナップショット/適用、`handle_event` は変更なし）
- Modify: `apps/vha-desktop/src/home.rs`（`SmartBinsPanel` と `DuplicatesPanel` コンポーネント、ツールバー/サイド配置、重複パネルでの削除・統合フロー）

**Interfaces:**
- Consumes: Task 1・2 の全関数、既存のフィルタ Signal 群、`vha_core::handlers::delete_media_file`（home.rs の既存削除フローと同じ呼び方・確認ダイアログ）、`save_hub_object`
- Produces: UI のみ（新規公開関数なし。純粋ロジックを切り出したら各ファイルの tests で固定）

- [ ] **Step 1: 失敗するテスト（純粋部分のみ）**: フィルタ Signal 状態から `FilterSnapshot` を作る/適用する純粋ヘルパーを app.rs に置けるなら、その往復テスト（`RangeState` ↔ `RangeSnapshot`、`SortMode` ↔ settings 文字列は既存の変換ヘルパーを grep して再利用）。
- [ ] **Step 2: 失敗を確認**
- [ ] **Step 3: 実装**
  - **Smart Bins パネル**: `PlaylistPanel` の隣（同じサイド領域）に一覧（ピン先頭、名前クリックで適用、ピン/リネーム/削除）。「現在のフィルタを保存」ボタン。適用は `clearAllFilters` アームと同じ Signal 群 + 6つの range トグル設定 + showOnlyFavorites/showOnlyPlaylist を snapshot から復元する。保存先は `smart_bins_path(settings_dir)`（app.rs の playlists 読み込みと同じ場所で初期ロード、変更ごとに保存、ロード失敗時は保存ブロック）。
  - **重複パネル**: ツールバーに「重複」トグルボタン。パネルにモード選択（長さ/サイズ/ハッシュ）と `duplicate_groups` の各グループを表示（サムネイル、名前、尺、サイズ、スター）。グループごとに keeper のラジオ選択（既定は先頭）、「メタデータを統合」ボタン（`merge_metadata` + `save_hub_object`）、「他を削除」ボタン（既存の削除確認ダイアログと `delete_media_file` を項目ごとに実行）。空なら「重複はありません」。
  - 文言は日本語で既存スタイル。
- [ ] **Step 4: パス確認** `cargo test --manifest-path apps/vha-desktop/Cargo.toml` → 全 PASS、`cargo check` 新規警告なし
- [ ] **Step 5: コントローラへ報告（コミットなし）**

---

## 実行順序

1. Task 1 と Task 2 を**並列**（smart_bins.rs vs query.rs + duplicates.rs でファイル非重複）
2. Task 3（UI、両方に依存・単独）
3. コントローラの最終レビュー + 全体テスト + コミット
