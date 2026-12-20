# AI タグ付け（DINOv3 / EmbeddingGemma 2 選択）実装プラン

> サブエージェント駆動。Implementer は実装とテストまで、コントローラがレビュー後にコミットする。

**Goal:** 動画サムネイルから AI タグを生成し、ユーザータグ・自動タグと区別して表示・編集でき、検索にも使えるようにする。モデルは DINOv3（既定・高速）か EmbeddingGemma 2（多言語ゼロショット）を選択できる。

**Architecture:** `vha-core` に AI タグのサイドカーと k-NN 分類の純粋ロジック、モデル実行（共有プロバイダ設定）、バッチワーカーを追加。UI はチップ表示・編集・フィルタ・設定を配線する。

**Tech Stack:** Rust 2021 / Dioxus 0.7.10 / ort（DINOv3 ONNX 82MB、EmbeddingGemma 2 は既存）+ 既存 ffmpeg。

**Spec:** 会話で承認済みの設計（2026-12-20）。

## Global Constraints
- テスト: `cargo test --manifest-path crates/vha-core/Cargo.toml`（LIBTORCH 不要）/ `cargo test --manifest-path apps/vha-desktop/Cargo.toml`（LIBTORCH 設定）。
- `.vha2` を変更しない（サイドカーのみ）。新規クレート依存なし（既存の ort / image / tokenizers）。
- 外部ソフトウェアの名前・由来をコード・コメント・文書に書かない。
- コミットはコントローラ。push は指示がある時だけ。

## Review Focus
1. `dismissed` の永続と再スキャン時の尊重（消したタグが復活しない）
2. 手動タグ昇格時の重複（既に手動タグにある名前を二重に付けない）
2. 例画像の無いタグは分類対象外（空の平均埋め込みで誤判定しない）
4. 壊れた `ai_tags` JSON → 保存ブロック、インデックス構築は当該項目スキップ
5. hash のパス検証（traversal 無害化）

### Task 1: AI タグのサイドカー + k-NN 分類（`crates/vha-core/src/ai_tags.rs`）
**Interfaces:**
- `AiTag { name: String, score: f64 }` / `AiTagEntry { model, created_at, tags: Vec<AiTag>, dismissed: Vec<String> }`（serde camelCase 手実装）
- `ai_tags_dir(asset_dir) -> PathBuf` / `ai_tag_path(asset_dir, hash) -> PathBuf`（hash 安全化）
- `load_ai_tags` / `save_ai_tags`（`.tmp` → rename）/ `build_ai_tag_index`
- `pub fn merge_dismissed(entry: &mut AiTagEntry, incoming: Vec<AiTag>)`（dismissed を除外して和集合・スコア最大）
- `pub fn classify(embedding: &[f32], examples: &HashMap<String, Vec<Vec<f32>>>, threshold: f64) -> Vec<AiTag>`（タグごとに例の平均とコサイン、しきい値以上を降順）
- `pub fn examples_from_manual_tags(images: &[Value], embeddings: &HashMap<String, Vec<f32>>) -> HashMap<String, Vec<Vec<f32>>>`（手動タグ付き動画の埋め込みをタグの例にする）
- テスト: 保存往復、壊れた JSON、dismissed の永続、classify のしきい値・平均・空例、手動タグからの例生成。

### Task 2: モデル DL + 埋め込みエンジン（`crates/vha-core/src/tagging.rs`, `model_download.rs`）
- DINOv3 ONNX（`onnx-community/dinov3-vits16-pretrain-lvd1689m-ONNX`）の固定リビジョン + SHA-256、`tagging_model_dir()`、`download_tagging_model()`（既存 ModelFileSet を再利用）。
- `TaggingEngine` enum（Dino / Gemma）: DINO は 224px 前処理（ImageNet 正規化）+ CLS 384次元 L2 化、Gemma は既存 `SemanticEngine` に委譲。`load_from_settings` でプロバイダ共有。
- 純粋関数（前処理・次元・モデル選択の正規化）はテスト必須、実モデルは `#[ignore]`。

### Task 3: バッチワーカー（`crates/vha-core/src/tagging.rs`）
- `start_tagging_job(state, sink, engine, asset_dir, items: Vec<(String, PathBuf)>)`（semantic ワーカーと同じ世代キャンセル・進捗）
- イベント `tagging-progress/done/error` を `CoreEvent` に追加（往復テスト）
- 各項目: サムネイル → 埋め込み → 例集合で classify → dismissed を尊重して保存

### Task 4: UI 配線（`apps/vha-desktop/src/home.rs`, `home/*`, `app.rs`, `settings.rs`）
- AI タグチップ（別色・スコアのツールチップ）と操作（除外・手動タグへ昇格・例に登録）
- フィルタの「手動 / 自動 / AI」トグルと AI タグ検索
- ツールバーの「AI タグ付け」実行（進捗・キャンセル）
- 設定: モデル選択、しきい値、モデル DL、プロバイダ共有の注記
- 純粋ヘルパーのテスト。

## 実行順序
1. Task 1（単独）
2. Task 2
3. Task 3
4. Task 4
5. 最終レビュー + 全体テスト + コミット
