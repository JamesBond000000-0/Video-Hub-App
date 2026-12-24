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
| `apps/vha-desktop/src/home.rs` (グリッド行) | 選択中の行は `aria-current="true"` で伝える。`aria-selected` は `listbox`/`option` ロールでのみ有効なため、行を `button`/`group` のまま使う限りこの形 | グリッドを `listbox` + roving tabindex に作り替える時 |
| `apps/vha-desktop/src/home/meta_editor.rs` | タグチップ内の ×/色ボタンは見た目 12px のまま（24px の当たり判定拡張は未実施） | タグ操作の誤クリックが問題になったら |
| `apps/vha-desktop/src/home.rs:3589` 付近 | `rendering …` 行と `status:` 行は開発用の生文字列がそのまま画面に出る | 空状態・ステータス行を作り直す時 |
| `apps/vha-desktop/src/home.rs` ほか各ダイアログ | モーダルは `autofocus` + Esc のみ。フォーカストラップと復帰は未実装 | `<dialog>` へ移行する時 |
| `apps/vha-desktop/src/app.rs` | 進捗・件数・エラーは `role="status"`/`role="alert"` を持たない（読み上げに届かない） | ライブリージョンを入れる時 |
| `apps/vha-desktop/src/window_state.rs` | 非 Windows は実測フレーム、Windows はスタイル由来の計算値（メニュー高は別扱い） | マルチモニタ・混在 DPI の実測がずれたら |
| `crates/vha-core/src/model_download.rs` (ASR) | 小型 JSON の SHA は固定リビジョンで計算した値。上流がリビジョンを変えたら更新が必要 | モデルのリビジョンを上げる時 |
