# 技術的負債バッチ3 実装プラン

> サブエージェント駆動。Implementer は実装とテストまで、コントローラがレビュー後にコミットする。

**Goal:** レビュー/監査で残った性能・保存・テスト・掃除の項目を解消する（挙動は意図どおりに保つ）。

**Architecture:** 既存モジュール内の最小差分。新しい層は作らない。

**Spec:** 2026-12-17〜18 の統合レポートで指摘済みの残項目。

## Global Constraints
- `scripts/test-all.ps1` または `cargo test --manifest-path ...`（LIBTORCH は実行環境のもの）
- 新規クレート依存なし。外部ソフトウェアの名前・由来を書かない。コミットはコントローラ。push しない。

## Review Focus
1. 一括保存: 途中で保存に失敗した時、UI とディスクが食い違わない
2. スキャン蓄積: 既存スナップショットを壊さず追記する
3. スレッド化: 書き出し中のハブ切替で古いハブへ書かない
4. 依存削除: 実際に未使用であることを grep で証明してから
5. テスト: 壊れたら落ちるテスト

### Task 1: 一括操作を1回の保存に
- `apps/vha-desktop/src/home.rs` のお気に入り切替・スター一括設定: 対象ごとの `on_meta_mutate` をやめ、全 index を1つのハブクローンに適用して1回だけ `save_hub_object`。
- `apps/vha-desktop/src/app.rs` の `file-deleted` も、複数削除で保存が1回になるよう溜めて保存する（イベントは1件ずつ来るので、既存のデバウンス保存機構があればそれに乗せる）。
- テスト: 純粋な「複数 index への適用」関数を切り出してテスト。

### Task 2: スキャン蓄積の深いクローン削減
- `apps/vha-desktop/src/close_state.rs` の `record_hub_mutation` が、`new-video-meta` 1件ごとにハブ全体を複製している。既存スナップショットの `images` へ要素を追記する形に変える（他フィールドは初回のみ）。
- `apps/vha-desktop/src/app.rs` の `hub_now = hub_object.read().clone()` は必要な画面ブランチ内へ移す（Home マウント中のみ）。
- テスト: スナップショット追記の純粋関数テスト。

### Task 3: 書き出しの同期 I/O をスレッドへ
- `apps/vha-desktop/src/home/export_ui.rs` 等の SRT/VTT/NFO/CSV 書き出しを `std::thread::spawn` に移し、完了を status_note に返す。ハブのスナップショットを先に clone して渡し、切替後のハブへ書かない。
- 既存の AsyncFileDialog の流儀を保つ。

### Task 4: 非同期まわりのテスト
- 文字起こしの世代変化で進捗行が消えること（イベント列 → 状態遷移の純関数）と、エンジンロードの二重クリック防止フラグを純粋関数に切り出してテスト。

### Task 5: 小さな掃除
- `node/main-support.ts` の `parseAdditionalExtensions` に空要素除去（Rust 側と同じ規則）。
- `src-tauri/Cargo.toml` の未使用依存を grep で証明してから削除。
- dead code: `export/nle.rs` の `timecode`（`edl_contents` から使うか削除）、`single_instance.rs` の `INSTANCE_NAME`（`cfg(test)` へ）、`face_infer.rs` の未使用 import、`sleep.rs` の未構築 variant。
- 各変更後に全テスト green。

## 実行順序
1. Task 1 ∥ Task 5（ファイル: home.rs/app.rs/close_state.rs vs TS/manifest/小さな Rust 残骸 - 重なる場合は Task 5 の該当番号だけ後回し）
2. Task 2
3. Task 3 ∥ Task 4
4. コントローラの最終レビュー + 全体テスト + コミット
