# 負債台帳 (DEBT)

`shortcut:` コメントで明示された意図的な妥協の一覧。解消したら行を削除し、新しく作ったら追記する（`AGENTS.md` の規約）。
ponytail-debt スキルで再収集できる。

| 場所 | 限界 | 再検討する条件 |
|---|---|---|
| `apps/vha-desktop/src/home.rs:1913` | ResizeObserver: 再マウントされずに破棄されたコンポーネントの observer は次世代開始時にしか切断されない | Eval に drop フックが付いたら |
| `apps/vha-desktop/src/home.rs:3715` | `showTags`: タイルキャプション下のタグ名表示は Thumbnail グリッドのみ、行予算は固定 | 他ビューでもタグ表示が必要になったら |
| `apps/vha-desktop/src/home.rs:5932` | 先頭トークンが `/` の時、file/notes の集合でも partialPath に対して判定される | フィルタ構文を分ける時に |
| `crates/vha-core/src/query.rs:755` | フォルダトークン: 先頭トークンが `/` ならモード・残りトークンに関係なく case-sensitive な接頭辞一致 | フィルタ構文を統一する時に |
| `apps/vha-desktop/src/export/nle.rs:50` (EDL) | EDL のソースインは常に 0（クリップのイン点を保持していない） | プレイリストにクリップのイン/アウト点を持たせたら |
| `apps/vha-desktop/src/export/nle.rs:68` (EDL) | イベント番号は 999 で折り返す（CMX3600 の3桁固定列を守るため） | 999 超のプレイリストが NLE で問題になったら |
| `apps/vha-desktop/src/window_state.rs:261` | 非 Windows は実測フレーム、Windows はスタイル由来の計算値（メニュー高は別扱い） | マルチモニタ・混在 DPI の実測がずれたら |
| `crates/vha-core/src/model_download.rs:399` (ASR) | 小型 JSON の SHA は固定リビジョンで計算した値。上流がリビジョンを変えたら更新が必要 | モデルのリビジョンを上げる時 |
| `crates/vha-core/src/handlers.rs:1511` (replace_thumbnail) | サムネイル変換は60秒で打ち切られる（旧来は無制限だったがハング時にスレッドを占有した） | 巨大なドロップ画像で60秒を超える報告があったら |
| `crates/vha-core/src/face_infer.rs:137` | 到達不能な5バリアント（Cancelled/ChildStateUnavailable/Register/StdoutJoin/StdoutRead）を "ffmpeg wait failed" 1メッセージに集約 | job結合またはstdout捕捉の呼び出しが追加されたら |
| `apps/vha-desktop/src/persons_vm.rs:10` | VM変換の一部（BatchMode::label/help、batch_note、scan notes）がグローバル i18n カタログ（t/t_args）を読み、厳密には純粋でない | VM層を core へ移す時、または i18n を注入可能にする時 |
| `crates/vha-core/src/json_util.rs:66` | 保存ダンス（pretty JSON・`<path>.tmp`→`.bak`→rename、失敗時 tmp 掃除）が desktop `json_store::save_json_store`（`apps/vha-desktop/src/json_store.rs:31`）と重複する。Task 20 で series/smart_bins を core 側ダンスに寄せたが、desktop 版は `extended_properties` の最後の利用者のため残存する | extended_properties が core 側ダンスへ寄せられる時（またはどちらか一方のダンスを変更する時） |
| `crates/vha-core/src/state.rs:83` (`VhaState::new`) | crate が repo レイアウト相対の `../../../i18n/en.json` を `include_str!` で埋め込む（Task 28 で注入を検討したが両 shell + テストの `VhaState::new()` 構築箇所約10件への影響で低コストでないと判断し見送り） | localization が shell/resource 側へ移る時 |
| `apps/vha-desktop/src/metadata_lookup.rs:321` | TVDB のエピソード一覧は最初の50ページのみ取得する | 50ページ超のシリーズが出てきたら |
| `apps/vha-desktop/src/single_instance.rs:345` | 2つの起動が同時に古いソケットを奪い合うと両方 bind して両方起動しうる（unlink と bind が原子的でない） | その事象が問題になったら OS レベルのロックを追加する |
| `apps/vha-desktop/src/window_state.rs:157` (`save`) | tmp+rename のアトミック保存をローカルに再実装しており、共有の保存パス（core/json_store）と重複する | 共有保存側に必要なオプション（pretty/backup variants）が付いたら |
