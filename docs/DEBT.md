# 負債台帳 (DEBT)

`shortcut:` コメントで明示された意図的な妥協の一覧。解消したら行を削除し、新しく作ったら追記する（`AGENTS.md` の規約）。
ponytail-debt スキルで再収集できる。

| 場所 | 限界 | 再検討する条件 |
|---|---|---|
| `apps/vha-desktop/src/home.rs:1509` | ResizeObserver: 再マウントされずに破棄されたコンポーネントの observer は次世代開始時にしか切断されない | Eval に drop フックが付いたら |
| `apps/vha-desktop/src/home.rs:3398` | `showTags`: タイルキャプション下のタグ名表示は Thumbnail グリッドのみ、行予算は固定 | 他ビューでもタグ表示が必要になったら |
| `apps/vha-desktop/src/home.rs:5211` | 先頭トークンが `/` の時、file/notes の集合でも partialPath に対して判定される | フィルタ構文を分ける時に |
| `apps/vha-desktop/src/query.rs:716` | フォルダトークン: 先頭トークンが `/` ならモード・残りトークンに関係なく case-sensitive な接頭辞一致 | フィルタ構文を統一する時に |
| `apps/vha-desktop/src/export/nle.rs` (EDL) | EDL のソースインは常に 0（クリップのイン点を保持していない） | プレイリストにクリップのイン/アウト点を持たせたら |
| `apps/vha-desktop/src/export/nle.rs` (EDL) | イベント番号は 999 で折り返す（CMX3600 の3桁固定列を守るため） | 999 超のプレイリストが NLE で問題になったら |
| `apps/vha-desktop/src/window_state.rs` | 非 Windows は実測フレーム、Windows はスタイル由来の計算値（メニュー高は別扱い） | マルチモニタ・混在 DPI の実測がずれたら |
| `crates/vha-core/src/model_download.rs` (ASR) | 小型 JSON の SHA は固定リビジョンで計算した値。上流がリビジョンを変えたら更新が必要 | モデルのリビジョンを上げる時 |
| `crates/vha-core/src/handlers.rs` (replace_thumbnail) | サムネイル変換は60秒で打ち切られる（旧来は無制限だったがハング時にスレッドを占有した） | 巨大なドロップ画像で60秒を超える報告があったら |
| `crates/vha-core/src/face_infer.rs:265` | 到達不能な5バリアント（Cancelled/ChildStateUnavailable/Register/StdoutJoin/StdoutRead）を "ffmpeg wait failed" 1メッセージに集約 | job結合またはstdout捕捉の呼び出しが追加されたら |
| `apps/vha-desktop/src/persons_vm.rs` | VM変換の一部（BatchMode::label/help、batch_note、scan notes）がグローバル i18n カタログ（t/t_args）を読み、厳密には純粋でない | VM層を core へ移す時、または i18n を注入可能にする時 |
| `crates/vha-core/src/json_util.rs:24` | `unique_name_with_default` が desktop `helpers::unique_name_with_default`（`apps/vha-desktop/src/helpers.rs:12`、Task 10）と一時的に重複する（同一テストで固定） | Task 20 で series/smart_bins を移設し desktop helpers.rs が縮小する時（またはどちらか一方のロジックを変更する時） |
| `crates/vha-core/src/json_util.rs:64` | 保存ダンス（pretty JSON・`<path>.tmp`→`.bak`→rename、失敗時 tmp 掃除）が desktop `json_store::save_json_store`（`apps/vha-desktop/src/json_store.rs:31`）と一時的に重複する | Task 20 で series/smart_bins を移設して保存ダンスを一本化する時（またはどちらか一方のダンスを変更する時） |
