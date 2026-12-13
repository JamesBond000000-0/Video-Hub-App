# Dioxus Desktop Spike — 検証結果（途中経過）

判定はTask 6で確定する。本ファイルは各タスクの結果を追記していく作業メモである。

## 環境

- rustc/cargo: 1.100.1（この環境）
- Dioxus: 0.7.10（`cargo add dioxus --features desktop` で解決しCargo.lockに固定。`dx` CLIは未インストールのため `cargo run` で起動）
- ffmpeg/ffprobe: PATH上のWinGet版（Gyan 9.1 full build）。`src-tauri/binaries|resources` は未取得
- 容量事象: Cドライブ空き約200MBで初回ビルドが `windows` クレートのアーカイブ作成時に失敗（os error 112）。ユーザーの許可を得て別ワークツリー `brave-wolf/src-tauri/target`（約13.6GB、再生成可能な成果物）を削除し、約12.2GBを確保して再開した（ソースには未接触）。

## 項目1: ビルドと起動（Task 1）

- 結果: 成立。`cargo build` 成功（1m47s）。起動確認ではウィンドウ（814×638）が開き「Dioxus Spike」と表示され、正常に閉じられた。証跡: `results/01-launch.png`。
- 補足: 初回起動直後はWebView2初期化が遅く、タイトルが付くまで矩形が小さい状態だった。タイトル検出を待ってから取得する手順で安定した。
- 既定のメニューバー（Window/Edit/Help）が表示される。境界なし化時は `Config::with_window` がメニューを自動で外す実装になっている（下記）。

## ウィンドウ/プロトコルAPI調査（Task 1 Step 4）

出典はすべて固定済みcrateソース（`~/.cargo/registry/src/index.crates.io-*/dioxus-desktop-0.7.10` 等）で直接確認した。

| 項目 | 有無 | シグネチャ / 根拠 |
|---|---|---|
| 境界なし装飾 | あり | `Config::with_window(WindowBuilder)`（config.rs:183）。`decorations=false` 時に未設定メニューが自動除去される（config.rs:187）。`WindowBuilder` はtaoのものを再公開（lib.rs:41） |
| タイトルバードラッグ | マウスハンドラ経由で可 | CSSの `-webkit-app-region` 等の機構はなし（CSSはWebView2に無視される）。代わりに `DesktopContext::drag()`（desktop_context.rs:162）を左ボタン押下直後に呼ぶ。リサイズ端も `drag_resize_window`（tao、macOS非対応） |
| OSテーマ変更通知 | Dioxus APIなし／tao経由で可 | taoの `WindowEvent::ThemeChanged(Theme)`（Windows/macOSのみ発火、Linux非対応）。Dioxus内では `use_wry_event_handler(handler: impl FnMut(&Event<UserWindowEvent>, &EventLoopWindowTarget<UserWindowEvent>) + 'static)`（hooks.rs:19-36）で受けられる。ポーリング用に `Window::theme()` もある |
| カスタムプロトコル（実行時絶対パス配信） | あり | `Config::with_custom_protocol(name, handler)`（config.rs:226）／`with_asynchronous_custom_protocol`（config.rs:260）。ハンドラは `'static` な通常のRustクロージャで、コンパイル時アセットに制限されない（実行時パスを `fs::read` して返す用途に使える）。注意: 登録は起動時（WebView構築時）のみ。wryはRange/ストリーミングのヘルパを持たないため、`<video>` のシーク用Range応答は自前実装が必要 |
| `<video>` 要素 | あり | dioxus-html の `video` 要素（elements.rs:1133）に `autoplay/muted/loop/playsinline/src/poster` 等が揃う |
| 閉じる時保存（クローズveto） | **直接APIなし** | `on_close` 的なコールバックも `beforeunload` も存在しない。唯一の制御点は `WindowCloseBehaviour { WindowHides, WindowCloses }`（config.rs:30）の切替で、ランタイム切替は `DesktopContext::set_close_behavior`（desktop_context.rs:177）。イベント順序（launch.rs）: ①`app.tick`（wryハンドラ発火）→②カスタムイベントハンドラ→③無条件に `handle_close_requested` が**その時点の**behaviorセルを読んで閉じる/隠す。したがって `CloseRequested` を先に受け取るwryハンドラ内で同期的に保存し、成功時は `WindowCloses` のまま（そのまま閉じる）、失敗時は `WindowHides` に切り替えれば「保存してから閉じる／失敗時は閉じない」を再現できる。失敗時はウィンドウが隠れてしまうため、エラー表示後に再表示（`set_visible`）する手順が要る |

## Task 5への申し送り

- 閉じる時保存は上記イベント順序の性質を利用する。dirty時はwryハンドラ内で `save_marker` を同期的に実行し、成功→`WindowCloses`／失敗→`WindowHides`＋エラーSignal→再表示、の順で実装する。
- カスタムタイトルバーの閉じるボタンだけで代替する実装は、ネイティブの×ボタン経由のデータ消失を防げないため採用しない。

## 項目2: ハブコピーを開いてサムネイル表示（Task 2）

- 結果: 成立。
- `parse_hub` / `resolve_media` の単体テスト2件合格（コピー読み込み、トラバーサル拒否）。
- メディア配信はカスタムプロトコル方式（`Config::with_custom_protocol("spikemedia", …)`、config.rs:226で確認したシグネチャを使用）を採用。配信スコープは、ハブを開いた時に設定される `asset_dir` 配下のみとし、`resolve_media` の検証（kind許可リスト＋hash文字検証＋正規化後プレフィックス確認）を通ったファイルだけを返す。
- WindowsでのURL変換の実測: `<img src="http://spikemedia.thumbnails/<hash>.jpg">` に対するリクエストはハンドラ内で `spikemedia://thumbnails/<hash>.jpg` として届いた（ホスト部にkindが来る）。初回実装はこの形を取りこぼして404になったため、ホスト断片とパス断片を両方セグメントとして連結するよう修正した（実測ログ: `uri=spikemedia://thumbnails/c28571fe…jpg`）。
- ダイアログでハブコピー（`dioxus-spike-hub\gerrardon.vha2`）を開き、Jeremy Zuckerエントリのサムネイル表示を確認。証跡: `results/02-hub-thumb.png`。ホバーではフィルムストリップ画像への切替リクエストと配信も確認した（証跡: `results/02-hub-hover.png`、プロトコルログの2行目）。
- 原本不変: 検証前後で `visual-check2\gerrardon.vha2` のSHA-256は `2BBF4BD6…AB04B` のまま一致。
- 運用上の注意: rfdのファイルダイアログは主ウィンドウの背面（画面左上）に開くことがあり、自動操作時は前面化/移動が必要だった（製品コードの不具合ではなく検証手順側の留意点）。

## 項目3: 空フォルダの2本だけを取り込む（Task 3）

- 結果: 成立。
- テスト専用フォルダ `dioxus-spike-videos`（空から作成し、指定2本をコピー。件数2のみを一覧確認してから実施）に `Downloads\aniota` 自体はスキャン対象にしていない。画面にもスキャンルートパスを表示した。
- `scan_videos` の単体テスト合格（`a.mp4`/`b.MP4` のみ拾い、`c.txt` と `vha-x/d.mp4` を除外）。
- GUI取り込み結果はちょうど2件で、両方とも 1920×1080、Jeremy Zucker 180.6秒、ジェラードン 411.3秒。サムネイル2枚（`spike001.jpg`/`spike002.jpg`）が生成され画面表示された。ffprobeの直接実行との突き合わせでも同値（180.647秒／411.286秒）。証跡: `results/03-import.png`、`results/03-import-scroll.png`。
- 生成サムネイルの配信は、ハブの `asset_dir` とは別に spike専用ルート `dioxus-spike-out` をプロトコルで許可する形にした（ファイル名検証付き）。本番移植時はハブ側の `vha-<hubName>/thumbnails` へ生成する設計に寄せる。

## 項目4〜6

未実施（Task 4〜6で追記する）。
