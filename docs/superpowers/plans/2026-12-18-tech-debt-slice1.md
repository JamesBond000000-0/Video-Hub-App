# 技術的負債スライス1: 設定ディレクトリ一本化 + 整形ヘルパー統合

> サブエージェント駆動。Implementer は実装とテストまで、コントローラがレビュー後にコミットする。

**Goal:** 設定ディレクトリ解決の3重複をコアの1実装に、長さ/サイズ整形の同値な重複を1実装に統合する（挙動は変えない）。

**Architecture:** `vha-core` に唯一の解決関数と整形モジュールを置き、`apps/vha-desktop` の各コピーを削除して呼び出すだけにする。表示が異なる整形は統合しない。

## Global Constraints
- `cargo test --manifest-path apps/vha-desktop/Cargo.toml` と `cargo test --manifest-path crates/vha-core/Cargo.toml`（LIBTORCH は desktop テスト時のみ設定）。
- 挙動不変: 統合前に各実装の出力をテストで固定し、統合後も同じ文字列になることを証明する。
- 外部ツールや参照元アプリへの言及を書かない。コミットはコントローラ。

### Task 1: 設定ディレクトリの一本化
**Files:** `crates/vha-core/src/state.rs`（公開関数を追加）、`apps/vha-desktop/src/window_state.rs`（83-92 のコピー削除）、`apps/vha-desktop/src/app.rs`（1336 のコピー削除）
**Interfaces:**
- Produces: `pub fn settings_dir(portable_executable_dir: Option<&Path>, config_dir: Option<&Path>) -> Option<PathBuf>`（純粋・テスト可能）と、実環境版 `pub fn resolved_settings_dir() -> Option<PathBuf>`（`PORTABLE_EXECUTABLE_DIR` env と `dirs::config_dir()` を使う）
- Consumes: なし
- Steps: 既存3実装の優先順位（portable env が最優先、次に config_dir/video-hub-app-2）を読み、テストで固定 → 共通関数へ → デスクトップ側は呼び出しに置換、重複テストは共通関数のテストへ移す → `cargo test` 両方 green

### Task 2: 整形ヘルパーの統合
**Files:** `crates/vha-core/src/format.rs`（新規）、`crates/vha-core/src/lib.rs`（mod 宣言）、統合対象の各ファイル
**Interfaces:**
- Produces: 同値と判明した関数のみ `pub fn duration(seconds: f64) -> String` / `pub fn file_size(bytes: u64) -> String` 等として公開
- Steps: `format_duration`/`format_file_size`（home.rs）、`format_length_folder`/`format_file_size_mb`（statistics.rs）、`duration_display`/`file_size_display`（hub.rs）、`format_time`（persons.rs / face_infer.rs）の出力を代表入力（0, 1, 59.9, 60, 3599, 3600, 3661.5, 負値, NaN / 0, 999, 1000, 1e6 バイト）で比較する小さなテストを先に書き、**完全一致したものだけ**統合。不一致の組は統合せず、コメントで用途の違いを明記
- 全テスト green

## 実行順序
Task 1 と Task 2 はファイルがほぼ重複しないが、`vha-core/src/lib.rs` を Task 2 だけが触るので並列可（mod 行の競合に注意）。1エージェントで通しで実施し、最後にコントローラがレビュー。
