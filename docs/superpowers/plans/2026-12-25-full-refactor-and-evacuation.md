# フルリファクタ（責務分離/MVC/DRY）と旧ライン退避 — 実施プラン

2026-12-25 フル監査（`docs/HANDOVER.md` 末尾セクション）に基づく実施計画。
方針の正本は `AGENTS.md`「設計方針（責務分離・MVC・DRY・テスト・作業分割）」。

## Global Constraints（全タスク共通）

- 挙動を変えないリファクタと挙動変更は別コミット。コミット文本文に「変更点」と「追加点」を明記。
- git identity は HANDOVER 記載の `-c user.name=... -c user.email=...` を使う（このworktreeに identity 設定なし）。
- push・マージはしない。ユーザーの元データ（テスト用ハブ・設定・許可動画フォルダ）には書かない。
- イベント/列挙の match に捨てる catch-all を置かない。新規依存は原則追加しない。
- 意図的な妥協は `shortcut: <限界>, <再検討条件>` コメント＋`docs/DEBT.md` 追記。
- `crates/vha-core` に UI 依存を持ち込まない。View は描画＋イベント転送のみ。シェルはアダプタのみ。
- コード・コメント・新規ドキュメントに外部ソフトウェアの名前や由来を新規に書かない（既存識別子の参照は可）。
- テスト実行: core は `cargo test -p vha-core`（root workspace 全体ビルドは重いため原則スコープ指定）。desktop は LIBTORCH 未設定環境のためコンパイル不可 — `rustfmt` による構文確認とレビューで代替し、未検証であることをレポートに明記する。
- ディスク残量が少ない（2026-12-25時点で約8.6GB）。必要なら `target/debug/incremental` 削除は安全（HANDOVER記載）。
- スコープ外の発見は触らずレポートに残す。各タスクは200kコンテキスト以内。

## Tasks

### Task 1: Phase 0: ベースライン実測と記録更新
`cargo test -p vha-core` を実行し passed/failed/ignored を記録。desktop は LIBTORCH 未設定を記録（実行しない）。
`docs/HANDOVER.md` のテスト数表記（61/62）を実測値＋未検証注記に更新。
検証: cargo 出力。コミット: docs のみ。

### Task 2: Phase 1: core 特徴づけテスト（settings＋handlers分岐）
対象: `crates/vha-core/src/settings.rs`（非オブジェクト保存Err、欠落ファイルload Ok(None)、不正JSON Err、往復保存）、
`crates/vha-core/src/handlers.rs`（rename guard :1328-1335、非メディア拒否 :1447、`split_player_args` :1268。既存 RecordingSink フィクスチャを使う。trash分岐 :1372-1376 は既存テストの流儀で安全に扱える場合のみ）。
検証: `cargo test -p vha-core`（settings/handlers分）。本番コードは原則無変更。

### Task 3: Phase 1: json_store 失敗分岐テスト
対象: `apps/vha-desktop/src/json_store.rs` 失敗分岐 :49-56（バックアップ失敗/リネーム失敗時のtemp掃除と元ファイル不変）。既存テスト :61-83 の流儀のみで書く。
検証: rustfmt 構文確認（LIBTORCH なしのため実行不可と明記）。

### Task 4: Phase 1: パネル特徴づけテスト
対象: `home/meta_editor.rs`（WIPスコープ/リネーム試行ルール）、`home/duplicates_panel.rs`（再グループ時リセット :103-109、グループ→hub写像 :124-134）。純粋導出がインラインなら最小の純粋関数抽出のみ可（挙動不変）。
検証: rustfmt＋レビュー（実行不可と明記）。

### Task 5: Phase 1: HomeView パイプラインの純粋関数化
対象: `apps/vha-desktop/src/home.rs` 描画内パイプライン :1789-2057 を純粋関数（スナップショット入力→行出力）へ抽出（同ファイル内モジュールで可）。モード別ユニットテスト追加。
検証: rustfmt＋レビュー（実行不可と明記）。既存37テストの流儀を維持。

### Task 6: Phase 2: parity-doc
新規 `docs/PARITY.md`：IPC channel表（`node/main-ipc.ts`、`node/face/main-face.ts:489-612`、`main.ts:332-510`、`node/preload.js` とrenderer送信元）、
face関数対応表（`node/face/cluster.ts` ↔ `crates/vha-core/src/face_cluster.rs`）、extract対応とffmpeg引数/タイムアウト差分チェックリスト、
設定デフォルト3箇所（`node/main-globals.ts`、`src/app/services/face.service.ts`、core `face.rs`）、settingsキーの所在、do-not-copyセキュリティ一覧（`main.ts:57,137-141`、`node/preload.js`）、未パリティ領域への参照。
検証: 記載箇所の実在を grep で確認。コード無変更。

### Task 7: Phase 3: core string_field 一本化
`hub.rs:37`、`semantic.rs:81`、`transcript.rs:145` の同一ヘルパーを core 内の共用モジュール（例 `json_util`、lib.rs に登録）へ寄せ3箇所を置換。
検証: `cargo test -p vha-core`。

### Task 8: Phase 3: core サイドカー保存一本化
`transcript.rs`（save/load/build_index）と `semantic.rs`（save_entry/load_entry/build_index）の tmp+rename 手順を `storage.rs` の汎用ヘルパー（ディレクトリ＋serdeクロージャ）へ寄せる。
現行の原子性（.bakなし）を維持する。`write_atomic` への寄せは挙動変更のためスコープ外。
検証: `cargo test -p vha-core`。

### Task 9: Phase 3: core ツール解決/実行の一本化
`media.rs`（bundled_tool/環境変数解決 :61-91、run_ffmpeg :699）、`face_infer.rs`（ffmpeg_path :203、実行 :247）、`handlers.rs:1500` の直接Commandを、core 内 `tools` 共用モジュール（解決＋タイムアウト付き実行）へ寄せる。解決順序の変更を伴う場合はレポートに明記しテストで固定する。
検証: `cargo test -p vha-core`。

### Task 10: Phase 3: desktop 小口DRY
- `unique_name`×4（bins.rs:181、series.rs:184、smart_bins.rs:134、playlists.rs:259）→ 共用ヘルパー（デフォルト名は引数化）＋各ファイルの公開関数は委譲のみ残す。
- desktop `string_field` 系（export/csv.rs:110、export/nfo.rs:260、persons、metadata_lookup）→ 共用ヘルパー。
- 時刻seed重複（home.rs:953、app.rs:255）→ 共用関数。
検証: rustfmt＋レビュー（実行不可と明記）。

### Task 11: Phase 4: パネル persist/apply 汎用化
`home/bins_panel.rs`、`home/playlists_panel.rs`、`home/series_panel.rs`、`home/smart_bins_panel.rs` の `persist_*`＋`apply_*_change`（load_failedガード・保存・エラー表示）を汎用ヘルパー（保存クロージャ＋i18nキー等）へ寄せ4パネルを移行。
検証: rustfmt＋レビュー。

### Task 12: Phase 4: PopoverShell 抽出
5パネル重複のポップオーバー様式（toggle `(0,0)→None`、backdrop z-40、Esc閉じ、`clamped_menu_origin` 起点）を `home/` 内の共用コンポーネントへ抽出し移行。
検証: rustfmt＋レビュー。

### Task 13: Phase 4: commit_* の commit_edit 統合
`settings.rs` の `commit_*` 6件（:977-1196）を既存汎用 `commit_edit:967`＋成功時クロージャへ寄せる。`commit_face_edit`/`commit_photo_edit` の hub保存ブロック（:1266/:1325）も共用ヘルパーへ。
検証: rustfmt＋レビュー。

### Task 14: Phase 5: query → core
`apps/vha-desktop/src/query.rs` の純粋述語・ソート・重複/範囲/fuzzy意味論を core の新モジュールへ移す（対象は中立DTO/トレイト経由）。desktop `query.rs` は `GridItem` アダプタ＋再exportシムのみ。既存39テストはロジックと共に移す（core側で実行可能になる）。
`dead_code` 述語（regex/duration）と本番経路の扱いは T5 抽出後の実態に合わせてブリーフで確定する。
検証: `cargo test -p vha-core` ＋ rustfmt。

### Task 15: Phase 5: metadata_lookup ドメイン半分 → core
`metadata_lookup.rs` のドメイン半分（エピソード解析 :56、検索クエリ生成 :527、メディア種別検出 :284、適用計画 :592、候補JSON解析）を core 新モジュールへ。HTTPクライアント/リトライ/キャッシュはdesktopアダプタに残す。
検証: `cargo test -p vha-core` ＋ rustfmt。

### Task 16: Phase 5: lookup_search コントローラ抽出
`home/lookup_panel.rs` 内の検索実行（tokioランタイム、スレッド＋block_on、APIキー読み、Tvdb HTTP :61-320）を desktop のコントローラモジュール（例 `lookup_search.rs`）へ移し、Viewはsignal/callbackのみにする。
検証: rustfmt＋レビュー。

### Task 17: Phase 5: persons VM分離
`persons.rs` の純粋payload→VM変換（:104〜）を `persons_vm.rs` へ分離しテストと共に移す。コンポーネントは残すファイル側に残す（ファイル名変更は最小限）。
検証: rustfmt＋レビュー。

### Task 18: Phase 5: ドメインstore → core（tags）
`tags.rs` のモデル＋load/save＋純粋操作を core `tags` モジュールへ移し、desktop側は再exportシムを残す。34テストを移す。
検証: `cargo test -p vha-core` ＋ rustfmt。

### Task 19: Phase 5: ドメインstore → core（playlists＋bins）
`playlists.rs`、`bins.rs` を同様に移行（T10後の `unique_name` 共用は呼び出し側に残置かcore側かブリーフで確定）。
検証: 同上。

### Task 20: Phase 5: ドメインstore → core（series＋smart_bins）
`series.rs`、`smart_bins.rs` を同様に移行。
検証: 同上。

### Task 21: Phase 5: ドメインstore → core（duplicates＋statistics）
`duplicates.rs` モデルと `statistics.rs` 純粋集計を core へ。`StatisticsView` コンポーネントはdesktopに残し別ファイルへ分離する。
検証: 同上。

### Task 22: Phase 6: settings.rs 分割
`settings.rs`（4594行）を `settings/` 配下（model＝アクセサ :139-898、commit :950-、view :1347-）へ分割し、`mod.rs` 再exportで呼出側を不変に保つ。
検証: rustfmt＋レビュー。

### Task 23: Phase 6: app.rs 起動処理抽出
`app.rs` の起動時load群（:1878-1931、use_hook内IO）を `app/startup.rs` 相当へ抽出し初期状態構造体を返す形にする。
検証: rustfmt＋レビュー。

### Task 24: Phase 6: app.rs handle_event 分割
`handle_event`（:291-1153、約57 Signal引数）をドメイン別ハンドラ関数へ分割。`open_hub_item` 本体（:1650-1723）の保存＋起動をコントローラ側関数へ移し、共用 `save_hub_mutation` 相当を切り出す。
検証: rustfmt＋レビュー。

### Task 25: Phase 6: home.rs ハンドラ抽出
`home.rs` の export/delete/playlist保存ハンドラ（:2794-3007、:5177-5408）をコントローラモジュールへ抽出。export 4件のガード＋spawn＋ダイアログ様式はパラメータ化ヘルパー（`run_guarded_export` 相当）へ。
検証: rustfmt＋レビュー。

### Task 26: Phase 6: handlers Opener trait
core `handlers.rs` のOS実行（explorer/open/xdg-open :1537-1549、プレイヤー起動 :1403/:1630、trash削除 :1375、ffmpeg :1500 はT9済みを除く）を `lib.rs` の新トレイト（意図を返す/実行はシェル）へ移す。desktopとTauriの両シェルにアダプタ実装を用意し、coreテストは偽Openerで固定する（T2テストと整合）。
検証: `cargo test -p vha-core` ＋ rustfmt。両シェル同時変更のためレビュー重点。

### Task 27: Phase 6: face_infer image_ops 抽出
`face_infer.rs` の純粋画像演算（:46-202）を `image_ops.rs` へ逐語抽出しテストと共に移す。
検証: `cargo test -p vha-core`。

### Task 28: Phase 6: state の watcher/子プロセス分離
`state.rs` の `active_children`（:89）とwatcher実装（:411）をインフラ側構造体（JobCtx所有）へ抽出し、`VhaState` はドメイン状態中心に保つ。i18n `include_str!`（:109）の注入は低コストな場合のみ、不可ならレポートに残す。
検証: `cargo test -p vha-core`。

### Task 29: Phase 7a: test-all厳格化＋icon共有化
`scripts/test-all.ps1` に厳格モード（スキップ＝失敗）を追加し既定動作は互換維持。`src-tauri/icons/icon.ico` を共有配置へ移し、参照箇所（desktop `main.rs:52`、src-tauri側）を更新。grep で残存参照ゼロを確認。
検証: スクリプト実行（core分）＋grep。

### Task 30: Phase 7c: スパイク削除
事前にコントローラが退避ブランチ＋タグを作成する。`tools/dioxus-spike/` を削除し、参照箇所（ルートCargo.tomlのexclude、HANDOVER冒頭の参照）をアーカイブ参照に付け替える。
検証: `cargo test -p vha-core` ＋ grep。

### Task 31: Phase 7c: Electron旧ライン削除
`src/`、`node/`、`main.ts`、`package.json`、`package-lock.json`、`angular.json`、`electron-builder.json`、`tsconfig*.json` を削除。残存参照を grep で確認し、必要なものはアーカイブ参照に付け替える。
検証: `cargo test -p vha-core` ＋ grep。

### Task 32: Phase 7c: Tauriシェル削除
`src-tauri/` を削除し、ルートCargo workspaceと `scripts/test-all.ps1` を最終形に調整。`Cargo.lock` は cargo 実行で再生成される分のみ含める。`third_party/` フォークは残す。
検証: `cargo test -p vha-core` ＋ grep（src-tauri参照ゼロ）。

### Task 33: Phase 7d/e: 最終検証と記録
両workspaceの検証結果をT1実測と比較記録（desktopは実行不可の明記を含む）。`AGENTS.md` のリポジトリ説明文、`docs/HANDOVER.md` の現状・残課題、`docs/DEBT.md` の `shortcut:` 対応関係を最終形に更新。全体レビュー後にブランチ終了判断（push/mergeはユーザー指示があるまでしない）。
検証: テスト出力＋grep（`shortcut:` 件数とDEBT行の対応）。
