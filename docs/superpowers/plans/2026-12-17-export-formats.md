# 出力系（CSV / NFO / プレイリスト NLE）実装プラン

> **For agentic workers:** このプランはサブエージェント駆動で実行する。各タスクは Implementer が実装し、コントローラが差分をレビューしてからコミットする。ステップはチェックボックスで追跡する。

**Goal:** ハブのメタデータを CSV / NFO に、プレイリストを EDL / Final Cut XML / CSV / MPV EDL に書き出せるようにする。

**Architecture:** 純粋な整形関数を `apps/vha-desktop/src/export/`（`csv.rs` / `nfo.rs` / `nle.rs`）に置き、UI 配線（`app.rs` / `home.rs`）から呼ぶ。`PlaylistItem` に後方互換の `duration` を追加し、NLE 出力の尺に使う。

**Tech Stack:** Rust 2021 / Dioxus 0.7.10 / serde_json / rfd 0.18（保存ダイアログ）。新規クレート依存なし。

**Spec:** 会話で承認済みの設計（2026-12-17）をこのプランに内包する。

## Global Constraints

- テスト実行は常にリポジトリルートから `cargo test --manifest-path apps/vha-desktop/Cargo.toml`。
- 新規クレート依存を追加しない。
- 外部ツールや参照元アプリへの言及をコード・コメント・ドキュメント・コミット文に書かない。
- コメントは既存スタイル（詳細な英語コメント、`#[cfg(test)] mod tests` インライン）。
- 実装エージェントはコミットしない。コントローラがレビュー後にコミットする（コミット文には変更点と追加点を明記）。
- push はしない。

## Review Focus（実装時にテストで固定する入力）

1. クォート・カンマ・改行・日本語を含むメモやタグ → CSV が RFC 4180 で正しく往復する
2. `& < > " '` を含むタイトル/タグ → NFO が整形式 XML のまま
3. 古いハブ項目で `duration` が欠落/null/負 → NLE 出力がパニックせず 0 扱い
4. 空プレイリスト・空ハブ → 各形式が妥当な空出力（ヘッダのみ等）
5. 日本語パス → CSV/NFO/EDL/XML で UTF-8 のまま保存される（Windows パスも XML の `pathurl` でエスケープ）

---

### Task 1: export モジュールの骨組み + メタデータ CSV

**Files:**
- Create: `apps/vha-desktop/src/export/mod.rs`
- Create: `apps/vha-desktop/src/export/csv.rs`
- Create: `apps/vha-desktop/src/export/nfo.rs`（このタスクでは空）
- Create: `apps/vha-desktop/src/export/nle.rs`（このタスクでは空）
- Modify: `apps/vha-desktop/src/main.rs`（`mod export;` を追加）

**Interfaces:**
- Consumes: `vha_core::hub::video_path(source_folder: &Path, partial_path: &str, file_name: &str) -> PathBuf`（`crates/vha-core/src/hub.rs:384`）
- Produces:
  - `pub(crate) fn quote_field(value: &str) -> String`
  - `pub(crate) fn input_dir_paths(hub: &Value) -> Vec<String>`（`inputDirs` オブジェクトを数値キー順に並べた path 配列）
  - `pub(crate) fn metadata_csv(images: &[Value], input_dirs: &[String]) -> String`（先頭に BOM `\u{FEFF}`、CRLF、ヘッダ行付き）

- [ ] **Step 1: 失敗するテストを書く**（`csv.rs` の tests モジュール）

```rust
#[test]
fn quote_only_when_needed_and_double_quotes() {
    assert_eq!(quote_field("plain"), "plain");
    assert_eq!(quote_field("a,b"), "\"a,b\"");
    assert_eq!(quote_field("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(quote_field("line\nbreak"), "\"line\nbreak\"");
    assert_eq!(quote_field("日本語,でも"), "\"日本語,でも\"");
}

#[test]
fn csv_has_bom_header_and_one_row_per_image() {
    let images = vec![
        json!({"fileName": "a.mp4", "partialPath": "sub", "inputSource": 0, "duration": 12.5,
               "fileSize": 100, "width": 1920, "height": 1080, "stars": 2.5, "timesPlayed": 3,
               "year": 2020, "tags": ["x", {"name": "y"}], "notes": "メモ, カンマ",
               "cleanName": "A", "kind": "video"}),
        json!({"fileName": "b.mp4", "deleted": true}),
    ];
    let dirs = vec!["C:\\videos".to_string()];
    let csv = metadata_csv(&images, &dirs);
    assert!(csv.starts_with('\u{FEFF}'));
    assert!(csv.starts_with("\u{FEFF}fileName,partialPath,fullPath,title,kind,duration,sizeBytes,width,height,stars,timesPlayed,year,tags,notes\r\n"));
    assert!(csv.contains("a.mp4,sub,C:\\videos\\sub\\a.mp4,A,video,12.5,100,1920,1080,2.5,3,2020,x|y,\"メモ, カンマ\""));
    assert!(!csv.contains("b.mp4"), "deleted rows are skipped");
    assert_eq!(csv.matches("\r\n").count(), 2); // header + 1 row (+ trailing CRLF)
}
```

- [ ] **Step 2: 失敗を確認** `cargo test --manifest-path apps/vha-desktop/Cargo.toml export` → 未定義で FAIL
- [ ] **Step 3: 実装**
  - `main.rs` の mod 宣言群に `mod export;` を追加。
  - `export/mod.rs`: `pub(crate) mod csv; pub(crate) mod nfo; pub(crate) mod nle;`（nfo/nle は空ファイル）。
  - `csv.rs`: `quote_field`（`"`, `,`, `\r`, `\n` を含むときだけダブルクォートで囲み、内側の `"` を `""` に）、`input_dir_paths`（`inputDirs` の各値の `path` を数値キー昇順で）、`metadata_csv`。
    - 行の生成: `images` のうち `deleted == true` を除外し、`fileName,partialPath,fullPath,title,kind,duration,sizeBytes,width,height,stars,timesPlayed,year,tags,notes` を出す。
    - `fullPath` = `input_dirs[inputSource]`（範囲外なら先頭、無ければ空）を base に `video_path`。`title` = `cleanName`（空なら fileName）。`tags` は文字列 or `{name|tag}` を `|` で連結。各数値は欠落時 0、`year` は整数のみ、`duration` は f64。
  - ヘッダは上記テストの文字列をそのまま使う。
- [ ] **Step 4: パスを確認** `cargo test --manifest-path apps/vha-desktop/Cargo.toml export` → PASS（全テスト green）
- [ ] **Step 5: コミットはコントローラが行う**（実装エージェントはここで停止して報告）

---

### Task 2: NFO XML 書き出し

**Files:**
- Modify: `apps/vha-desktop/src/export/nfo.rs`

**Interfaces:**
- Consumes: `export::csv::input_dir_paths` 等は不要（純粋）
- Produces:
  - `pub(crate) fn xml_escape(value: &str) -> String`
  - `pub(crate) fn nfo_for_image(image: &Value) -> String`（XML 宣言込みの完結した文書）
  - `pub(crate) fn nfo_relative_path(partial_path: &str, file_name: &str) -> std::path::PathBuf`（`<partialPath>/<basename>.nfo`、拡張子は差し替え）

- [ ] **Step 1: 失敗するテスト**

```rust
#[test]
fn escape_covers_the_five_xml_entities() {
    assert_eq!(xml_escape("a & b < c > d \" e ' f"), "a &amp; b &lt; c &gt; d &quot; e &apos; f");
}

#[test]
fn nfo_is_a_wellformed_movie_document() {
    let image = json!({"fileName": "a.mp4", "cleanName": "Title & Co", "notes": "note <b>",
        "duration": 125.0, "tags": ["tag1", {"name": "tag2"}], "stars": 3.5, "year": 2020});
    let nfo = nfo_for_image(&image);
    assert!(nfo.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>"));
    assert!(nfo.contains("<movie>"));
    assert!(nfo.contains("<title>Title &amp; Co</title>"));
    assert!(nfo.contains("<plot>note &lt;b&gt;</plot>"));
    assert!(nfo.contains("<runtime>2</runtime>")); // 125s -> 2 min (切り捨て、最低1)
    assert!(nfo.contains("<tag>tag1</tag>") && nfo.contains("<tag>tag2</tag>"));
    assert!(nfo.contains("<userrating>3.5</userrating>"));
    assert!(nfo.contains("<year>2020</year>"));
}

#[test]
fn nfo_relative_path_swaps_the_extension() {
    assert_eq!(nfo_relative_path("sub\\dir", "a.mp4"), std::path::PathBuf::from("sub\\dir").join("a.nfo"));
    assert_eq!(nfo_relative_path("", "b.mkv"), std::path::PathBuf::from("b.nfo"));
}
```

- [ ] **Step 2: 失敗を確認** `cargo test --manifest-path apps/vha-desktop/Cargo.toml nfo` → FAIL
- [ ] **Step 3: 実装**
  - `xml_escape`: `&` → `&amp;` を最初に、`<`, `>`, `"`, `'` の順。
  - `nfo_for_image`: `<movie>` 内に `title`（cleanName → 空なら fileName）、`plot`（notes、空でも要素は出す）、`runtime`（duration 秒 / 60 の切り捨て、1秒以上なら最低1、無効値は 0）、`tag`×N（tags の各要素、文字列 or `name`/`tag`）、`userrating`（stars、0 のときは省略）、`year`（整数のときだけ）。改行は `\n`、末尾に改行1つ。
  - `nfo_relative_path`: `Path::new(partial_path)` に file 名の stem + `.nfo` を join。`partial_path` のセパレータはそのまま。
- [ ] **Step 4: パスを確認** `cargo test --manifest-path apps/vha-desktop/Cargo.toml nfo` → PASS
- [ ] **Step 5: コントローラへ報告（コミットなし）**

---

### Task 3: プレイリスト NLE 形式 + `PlaylistItem.duration`

**Files:**
- Modify: `apps/vha-desktop/src/playlists.rs`（`PlaylistItem` に `duration` 追加）
- Modify: `apps/vha-desktop/src/export/nle.rs`

**Interfaces:**
- Consumes: `export::csv::quote_field`
- Produces:
  - `PlaylistItem.duration: Option<f64>`（`#[serde(default)]`、camelCase で `"duration"`、旧 JSON に無ければ `None`）
  - `pub(crate) fn timecode(seconds: f64, fps: u32) -> String`（`HH:MM:SS:FF` 非ドロップ）
  - `pub(crate) fn edl_contents(title: &str, items: &[PlaylistItem]) -> String`
  - `pub(crate) fn final_cut_xml(name: &str, items: &[PlaylistItem]) -> String`
  - `pub(crate) fn playlist_csv(items: &[PlaylistItem]) -> String`
  - `pub(crate) fn mpv_edl(items: &[PlaylistItem]) -> String`

- [ ] **Step 1: 失敗するテスト**

```rust
#[test]
fn timecode_is_non_drop_at_30fps() {
    assert_eq!(timecode(0.0, 30), "00:00:00:00");
    assert_eq!(timecode(1.5, 30), "00:00:01:15");
    assert_eq!(timecode(59.99, 30), "00:01:00:00"); // 端数フレームは四捨五入して繰り上がる
    assert_eq!(timecode(-5.0, 30), "00:00:00:00"); // 負は 0
}

#[test]
fn edl_has_title_events_and_clip_names() {
    let items = vec![item("a.mp4", "C:\\v\\a.mp4", Some(5.0)), item("b.mp4", "C:\\v\\b.mp4", None)];
    let edl = edl_contents("My List", &items);
    assert!(edl.starts_with("TITLE: My List\r\nFCM: NON-DROP FRAME\r\n\r\n"));
    assert!(edl.contains("001  AX       V     C        00:00:00:00 00:00:05:00 01:00:00:00 01:00:05:00"));
    assert!(edl.contains("* FROM CLIP NAME: a.mp4"));
    assert!(edl.contains("002  AX       V     C        00:00:00:00 00:00:00:00 01:00:05:00 01:00:05:00")); // None -> 0
}

#[test]
fn final_cut_xml_escapes_and_encodes_paths() {
    let items = vec![item("a&b.mp4", "C:\\v\\a&b.mp4", Some(2.0))];
    let xml = final_cut_xml("L", &items);
    assert!(xml.contains("<xmeml version=\"5\">"));
    assert!(xml.contains("<name>a&amp;b.mp4</name>"));
    assert!(xml.contains("<pathurl>file://localhost/C:/v/a%26b.mp4</pathurl>"));
}

#[test]
fn csv_and_mpv_keep_order_and_paths() {
    let items = vec![item("a.mp4", "C:\\v\\a.mp4", Some(1.0)), item("b.mp4", "C:\\v\\b.mp4", None)];
    let csv = playlist_csv(&items);
    assert!(csv.starts_with("order,title,kind,path,duration,addedAt\r\n"));
    assert!(csv.contains("1,a.mp4,video,C:\\v\\a.mp4,1,0\r\n"));
    assert_eq!(mpv_edl(&items), "# mpv EDL v0\r\nC:\\v\\a.mp4\r\nC:\\v\\b.mp4\r\n");
    assert_eq!(mpv_edl(&[]), "# mpv EDL v0\r\n");
}
```

（`item(name, path, duration)` はテスト用ヘルパーで `PlaylistItem` を組み立てる）

- [ ] **Step 2: 失敗を確認** `cargo test --manifest-path apps/vha-desktop/Cargo.toml nle` → FAIL
- [ ] **Step 3: 実装**
  - `playlists.rs`: `PlaylistItem` に `#[serde(default)] pub duration: Option<f64>` を追加。既存の構築箇所とテストの `PlaylistItem { ... }` リテラルすべてに `duration: None`（または値）を足す（`cargo check` のエラーが一覧になる）。serde テストに「`duration` 欠落の旧 JSON が読める」ケースを追加。
  - `nle.rs`:
    - `timecode`: fps は 30 固定で呼ばれる前提だが引数で受ける。`total_frames = (seconds.max(0) * fps as f64).round() as u64` から h/m/s/f を計算。
    - `edl_contents`: 上記テストの桁揃えをそのまま使う（`{:03}  AX       V     C        {src_in} {src_out} {rec_in} {rec_out}` 形式で、CMX3600 の列幅はテスト文字列に合わせる）。record 開始は `01:00:00:00`、各イベントの尺 = duration（None/不正は 0）。末尾にイベントごとの `* FROM CLIP NAME: {fileName}`。タイトル行の改行は CRLF。
    - `final_cut_xml`: `xmeml version="5"` → `sequence` → `name`, `duration`(フレーム), `rate`(`<timebase>30</timebase><ntsc>FALSE</ntsc>`), `media/video/track` に clipitem。`file` に `<name>`, `<pathurl>file://localhost/{path with /, percent-encoded, XML-escaped}</pathurl>`。percent-encoding は手書き（`&`→`%26` など ASCII のみ、非 ASCII は UTF-8 のまま）。XML エスケープは `nfo::xml_escape` を使う（`pub(crate)`）。
    - `playlist_csv`: ヘッダ + 1行/項目（order は 1 始まり、title, kind, path, duration（None は空でなく 0? → テストでは 1 と表示。`None` は空文字にする: テスト文字列 `...\\a.mp4,1,0` は duration=1 のケース）、addedAt）。
    - `mpv_edl`: `# mpv EDL v0` + 各 path を 1行ずつ、CRLF。
- [ ] **Step 4: パスを確認** `cargo test --manifest-path apps/vha-desktop/Cargo.toml` → 全 PASS（playlists の serde テスト含む）
- [ ] **Step 5: コントローラへ報告（コミットなし）**

---

### Task 4: UI 配線（ツールバー書き出し / プレイリスト詳細書き出し / duration 取得）

**Files:**
- Modify: `apps/vha-desktop/src/home.rs`（ツールバーのボタン、プレイリスト詳細の書き出し行、プレイリスト追加時の duration）
- Modify: `apps/vha-desktop/src/app.rs`（保存ダイアログの非同期処理、エラーの status_note、`handle_event` 変更なし）
- Modify: `apps/vha-desktop/src/playlists.rs`（`resolve_durations` ヘルパー）

**Interfaces:**
- Consumes: Task 1-3 の関数すべて、`rfd::AsyncFileDialog`（既存のハブを開くダイアログと同じ流儀: `app.rs` の非同期パターンを踏襲）、`save_settings_edit` は不要
- Produces:
  - `pub(crate) fn resolve_durations(items: &mut [PlaylistItem], hub: &Value)`（`hub.images[]` を `partialPath + fileName` で照合し、`duration` が None の項目を埋める）

- [ ] **Step 1: `resolve_durations` の失敗するテスト（playlists.rs）**

```rust
#[test]
fn resolve_fills_missing_durations_from_the_hub() {
    let mut items = vec![item("a.mp4", "p", None), item("b.mp4", "q", None), item("c.mp4", "r", Some(9.0))];
    let hub = json!({"images": [
        {"fileName": "a.mp4", "partialPath": "", "duration": 4.0},
        {"fileName": "b.mp4", "partialPath": "", "deleted": true, "duration": 7.0},
    ]});
    resolve_durations(&mut items, &hub);
    assert_eq!(items[0].duration, Some(4.0));
    assert_eq!(items[1].duration, None); // 削除済み・不一致は埋めない
    assert_eq!(items[2].duration, Some(9.0)); // 既存値は保持
}
```

（`item` は path と partial_path を持つテストヘルパーに拡張）

- [ ] **Step 2: 失敗を確認**
- [ ] **Step 3: 実装**
  - `resolve_durations`: 上記仕様どおり。
  - プレイリストへ追加する場所（コンテキストメニューの `PlaylistItem` 構築）で `duration: Some(画像の duration)` を入れる（0 以下は None）。
  - ツールバー（`home.rs` の toolbar-row）に「CSV書き出し」「NFO書き出し」ボタンを追加:
    - CSV: `rfd::AsyncFileDialog::new().set_file_name("video-hub-metadata.csv").add_filter("CSV", &["csv"]).save_file()` → `metadata_csv(&images, &input_dir_paths(&hub))` を UTF-8 で書き込み。
    - NFO: フォルダ選択ダイアログ → 非削除画像ごとに `nfo_relative_path(...)` を作成し、親フォルダを作り `nfo_for_image` を書き込み。件数を status_note に。
  - プレイリスト詳細（`PlaylistDetail`）に書き出しボタン行（EDL / XML / CSV / MPV）を追加:
    - 選んだ形式に応じて保存ダイアログ（既定拡張子 `.edl` / `.xml` / `.csv` / `.edl`）→ `resolve_durations` で尺を補完してから各関数で文字列を作り書き込み。
  - 失敗（ダイアログのパス無しは無視、書き込みエラー）は `status_note` にエラーを出す。
- [ ] **Step 4: パスを確認** `cargo test --manifest-path apps/vha-desktop/Cargo.toml` → 全テスト PASS。`cargo check` で新規警告なし
- [ ] **Step 5: コントローラへ報告（コミットなし）**

---

## 実行順序（並列度）

1. Task 1（骨組み + CSV）
2. Task 2 と Task 3 を**並列**（ファイルが重複しない: nfo.rs vs nle.rs + playlists.rs）
3. Task 4（UI 配線、全タスクに依存）
4. コントローラの最終レビュー + `cargo test` + コミット
