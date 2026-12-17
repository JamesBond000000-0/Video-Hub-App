# 文字起こし + 全文検索 実装プラン

> **For agentic workers:** サブエージェント駆動。Implementer は実装とテストまで、コントローラが差分レビュー後にコミットする。

**Goal:** Cohere Transcribe 2 Nano で動画を文字起こしし、サイドカーに保存・全文検索・SRT/VTT 出力できるようにする。

**Architecture:** `vha-core` に「保存/インデックス」「字幕整形」「ASR エンジン+ワーカー（feature `transcribe`）」「モデル DL」を追加し、Dioxus UI は実行・進捗・ビューア・検索・書き出しを配線する。`.vha2` は変更せず、ハブフォルダ内の `transcripts/<hash>.json` に保存する（`faces/` と同じ前例）。

**Tech Stack:** Rust 2021 / Dioxus 0.7.10 / `cohere-transcribe-rs` 2（libtorch バックエンド）+ 既存の ffmpeg 呼び出し。

**Spec:** 会話で承認済みの設計（2026-12-18）。テスト動画は登録済みの `Jeremy Zucker - comethru` を指定フォルダ経由で使う（`Downloads\aniota` は直接読まない）。

## Global Constraints

- `cargo test --manifest-path apps/vha-desktop/Cargo.toml` と、コアは `cargo test --manifest-path crates/vha-core/Cargo.toml`（feature 無しで軽いまま）。
- `transcribe` feature を有効にしたビルドは `$env:LIBTORCH = C:\Users\match\AppData\Local\Temp\opencode\cohere-spike\libtorch` が必要（実行時は `libtorch\lib` を PATH に）。
- `.vha2` ハブ JSON を変更しない。外部ツールや参照元アプリへの言及を書かない。
- 実装エージェントはコミットしない。コントローラがレビュー後にコミット。push しない。

## Review Focus

1. 壊れた transcripts JSON → インデックス構築が全体停止せず、その項目だけ飛ばす
2. 日本語テキスト → SRT/VTT が UTF-8 のまま、改行・タイムスタンプが崩れない
3. 空の文字起こし・0セグメント → 空の SRT/VTT が妥当（クラッシュしない）
4. ファイル名やハッシュに特殊文字 → サイドカーのパスが安全（ハッシュ検証）
5. モデル未ダウンロード・libtorch 不在 → 実行時に明確なエラー表示でアプリは落ちない

---

### Task 1: トランスクリプトの保存・インデックス（`crates/vha-core/src/transcript.rs`）

**Files:** Create `crates/vha-core/src/transcript.rs`; Modify `crates/vha-core/src/lib.rs`（`pub mod transcript;`）

**Interfaces:**
- Produces:
  - `pub struct Word { pub text: String, pub start: f64, pub end: f64 }`
  - `pub struct Segment { pub start: f64, pub end: f64, pub text: String, pub words: Vec<Word> }`
  - `pub struct TranscriptFile { pub version: u32, pub model: String, pub language: String, pub created_at: u64, pub segments: Vec<Segment> }`（serde camelCase、`Default`）
  - `impl TranscriptFile { pub fn full_text(&self) -> String }`（segment をスペース区切り）
  - `pub fn transcripts_dir(asset_dir: &Path) -> PathBuf`
  - `pub fn transcript_path(asset_dir: &Path, hash: &str) -> PathBuf`（`<asset>/transcripts/<hash>.json`。hash は英数字と `-`/`_` のみ許可し、それ以外は `.` に置換してトラバーサルを防ぐ）
  - `pub fn load_transcript(asset_dir: &Path, hash: &str) -> Result<Option<TranscriptFile>, String>`
  - `pub fn save_transcript(asset_dir: &Path, hash: &str, data: &TranscriptFile) -> Result<(), String>`（`<name>.tmp` → rename）
  - `pub fn build_index(asset_dir: &Path) -> Result<std::collections::HashMap<String, String>, String>`（hash → `full_text().to_lowercase()`。読めないファイルは eprintln してスキップ; ディレクトリが無ければ空）

- [ ] **Step 1: 失敗するテスト**: 日本語セグメントの保存→読み込み往復、存在しない hash は `Ok(None)`、壊れた JSON は `Err`、`build_index` が壊れたファイルをスキップして他を小文字化して返す、`transcript_path` が `../` を無害化する、`full_text` がスペース区切り。
- [ ] **Step 2: 失敗を確認** `cargo test --manifest-path crates/vha-core/Cargo.toml transcript`
- [ ] **Step 3: 実装**（`hub.rs` の serde スタイルと `media_resolver` のパス検証を参考に）
- [ ] **Step 4: パス確認** コア全体 green
- [ ] **Step 5: コントローラへ報告（コミットなし）**

---

### Task 2: SRT / VTT 整形（`crates/vha-core/src/subtitles.rs`）

**Files:** Create `crates/vha-core/src/subtitles.rs`; Modify `crates/vha-core/src/lib.rs`

**Interfaces:**
- Consumes: `transcript::{TranscriptFile, Segment}`
- Produces:
  - `pub fn srt_timestamp(seconds: f64) -> String`（`HH:MM:SS,mmm`、負値・NaN は 0）
  - `pub fn vtt_timestamp(seconds: f64) -> String`（`HH:MM:SS.mmm`）
  - `pub fn srt_contents(transcript: &TranscriptFile) -> String`（1始まりの連番、空テキストのセグメントはスキップ、CRLF、末尾空行）
  - `pub fn vtt_contents(transcript: &TranscriptFile) -> String`（`WEBVTT` ヘッダ + CRLF、キューは連番なし）

- [ ] **Step 1: 失敗するテスト**: 0秒/1.5秒/59.999秒/3600秒の時刻、日本語テキスト、空セグメントのスキップ、空トランスクリプト（SRT は空、VTT はヘッダのみ）、負値・NaN が 0。
- [ ] **Step 2: 失敗を確認** `cargo test --manifest-path crates/vha-core/Cargo.toml subtitles`
- [ ] **Step 3: 実装**（ミリ秒は `round`、繰り上がりに注意: 59.9996 → `00:01:00,000`）
- [ ] **Step 4: パス確認**
- [ ] **Step 5: コントローラへ報告（コミットなし）**

---

### Task 3: ASR エンジン + ワーカー（`crates/vha-core/src/transcription.rs`、feature `transcribe`）

**Files:** Create `crates/vha-core/src/transcription.rs`; Modify `crates/vha-core/src/lib.rs`, `crates/vha-core/Cargo.toml`（`[features] transcribe = ["dep:cohere-transcribe-rs"]` と optional dependency）、`apps/vha-desktop/Cargo.toml`（`vha-core = { path = "../../crates/vha-core", features = ["transcribe"] }`）

**Interfaces:**
- Consumes: Task 1 の `TranscriptFile`、既存の `EventSink`、ffmpeg パス解決
- Produces（feature 有効時のみコンパイル）:
  - `pub fn extract_audio_args(input: &Path, output: &Path) -> Vec<String>`（`-y -i <input> -vn -ac 1 -ar 16000 -c:a pcm_s16le <output>`。純粋でテスト可能）
  - `pub fn wav_samples(bytes: &[u8]) -> Result<Vec<f32>, String>`（16bit PCM WAV を f32 へ。純粋でテスト可能）
  - `pub struct TranscriptionEngine` + `impl TranscriptionEngine { pub fn load(model_dir: &Path) -> Result<Self, String>; pub fn transcribe(&self, samples: &[f32], language: &str) -> Result<TranscriptFile, String> }`（1プロセス1インスタンス、Mutex で共有）
  - `pub fn start_transcription_job(state: &Arc<VhaState>, sink: &Arc<dyn EventSink>, engine: &Arc<Mutex<TranscriptionEngine>>, model_dir: &Path, paths: Vec<(String, PathBuf)>) -> Result<(), String>`（`(hash, 動画フルパス)` のキューをワーカースレッドで順次処理）
  - イベント: `transcription-progress [done, total, fileName]` / `transcription-done [hash]` / `transcription-error [hash, message]`
  - `pub fn transcribe_cancel_flag(state)` は既存のキャンセル機構（顔スキャン等）を grep して合わせる
- モデルは `model.safetensors` 等4ファイルが model_dir に揃っているか load 時に検証し、不足なら日本語の明確なエラー。

- [ ] **Step 1: 失敗するテスト（モデル不要の純粋分のみ）**: `extract_audio_args` の完全な引数列、`wav_samples` が 16bit PCM を正しく f32 へ（既知バイト列）、奇数長/非 WAV は Err。
- [ ] **Step 2: 失敗を確認**（`$env:LIBTORCH` を設定して `cargo test -p vha-core --features transcribe`）
- [ ] **Step 3: 実装**（顔スキャンのワーカー・イベント・キャンセルの流儀を `face_infer.rs` から踏襲）
- [ ] **Step 4: パス確認** feature 有り/無し両方 green
- [ ] **Step 5: コントローラへ報告（コミットなし）**

---

### Task 4: ASR モデルのダウンロード（`crates/vha-core/src/model_download.rs` 拡張）

**Files:** Modify `crates/vha-core/src/model_download.rs`

**Interfaces:**
- Consumes: 既存のダウンロード・進捗イベントの仕組み
- Produces:
  - `pub fn asr_model_dir() -> Result<PathBuf, String>`（`<userData>/asr-models/cohere-transcribe-2.0-nano/`）
  - `pub fn asr_model_files() -> &'static [(&'static str, &'static str)]`（ファイル名と HF URL。`config.json`, `processor_config.json`, `tokenizer.json`, `model.safetensors`）
  - `pub fn download_asr_model(state: &Arc<VhaState>, sink: &Arc<dyn EventSink>) -> Result<(), String>`（既存の DL と同じ進捗イベント形式、残りバイトの検証付き）

- [ ] **Step 1: 失敗するテスト**: `asr_model_dir` の解決（ポータブル含む）、ファイル一覧の URL 形式、既存ファイルをスキップする判定（ネットワーク無しで動く部分のみ）。
- [ ] **Step 2: 失敗を確認**
- [ ] **Step 3: 実装**（実 DL のテストは `#[ignore]`、既存の `download_light_pack_end_to_end` と同じ扱い）
- [ ] **Step 4: パス確認**
- [ ] **Step 5: コントローラへ報告（コミットなし）**

---

### Task 5: UI 配線（`apps/vha-desktop/src/app.rs`, `home.rs`, `settings.rs`）

- ツールバー「文字起こし」: フィルタ済み全件をキュー投入（または選択中のみ）。進捗表示とキャンセル
- 詳細ペインの文字起こしビューア: セグメント一覧、タイムスタンプクリックで `open_hub_item` のシーク付き再生
- フィルタ行に「文字起こし」入力（タグ行と同じスタイル、AND トークン）
- 設定画面: 言語（auto / ja など14言語）、有効化、モデル DL 状況 + ダウンロードボタン
- イベント `transcription-*` を `handle_event` に追加（`face-*` のパターン）

---

### Task 6: 検索統合 + SRT/VTT 書き出し

- `query.rs` パイプラインに transcript トークン（AND、大文字小文字無視）を追加し、Magic 検索の対象に含める
- `home.rs` の書き出しメニューに「SRT」「VTT」を追加（選択中または全フィルタ結果、保存ダイアログ、`subtitles.rs` を利用）

---

### Task 7: 配布とドキュメント

- `apps/vha-desktop/packaging/build-payload.ps1`: libtorch の `lib\*.dll` を payload に含める
- 起動時に DLL ディレクトリを `add_dll_directory`（Windows）で登録
- `README.md` / `docs/HANDOVER.md`: `LIBTORCH` の要求、モデルの入手方法、テスト動画の扱い

---

## 実行順序

1. Task 1 ∥ Task 2（ファイル非重複）
2. Task 3 ∥ Task 4
3. Task 5 ∥ Task 7（app.rs/home.rs vs packaging/main.rs）
4. Task 6（Task 5 に依存）
5. 最終レビュー + 全体テスト + コミット
