# Dioxus Desktop Spike — 検証結果（最終判定版）

判定: **Conditional Go**（条件付きで方式1を本採用。詳細は末尾の判定セクション）。
本ファイルはフェーズ1の判断材料として使う記録であり、最終レビュー後の修正も含めて確定させた。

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
- メディア配信はカスタムプロトコル方式（`Config::with_custom_protocol("spikemedia", …)`、config.rs:226で確認したシグネチャを使用）を採用。**ハブメディア（thumbnails/filmstrips）については**、ハブを開いた時に設定される `asset_dir` 配下のみを対象とし、`resolve_media` の検証を通ったファイルだけを返す（最終レビュー後に `hubName` の単一コンポーネント検証と、存在するファイルに対する正規化後包含確認（junction/シンボリックリンク経由の逸脱拒否）を追加し、テストで固定した）。なおspikeには検証専用の別枝（生成サムネイル用 `out/` と、テストフォルダ内動画のインデックス配信 `videos/`）も存在するが、これらは本番の配信設計として流用しない。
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

## 項目4: ホバー動画プレビュー（Task 4）

- 結果: 成立（`<video>` 本体で成立。フィルムストリップ代替は不要だった）。
- 実ビデオ（取り込み済みの2件）の1件目にホバーすると `<video autoplay muted loop playsinline>` で再生が始まり、フレームが進むことをスクリーンショットで確認した。証跡: `results/04-grid-hover.png`。
- 配信はカスタムプロトコルの `videos` 種別で、URLからは実パスを渡さず「テストフォルダのスキャン結果のN件目」として解決する（URLに実パスを含めない）。Rangeリクエストには206応答（`Content-Range`付き、該当範囲だけをSeekして読み出す）で応答し、プロトコルログに再生リクエスト2件（初期取得＋続き読み）を確認した。

## 項目5: 大量一覧の仮想化（Task 4）

- 結果: 成立。
- `visible_range` の単体テスト2件合格（中央範囲 `(40, 60)`、末尾クランプ `(4996, 5000)`）。
- 実ダミー5,000件（実ビデオは使わず、メモリ上の生成データ＋既存サムネイル1枚の流用）で、描画対象が常に20件（5行×4列、表示ラベル `rendering X..Y of 5000`）であること、実スクロール（`ScrollEvent::scroll_top` で先頭行を算出）で表示範囲が `28..48 (first row 7)` へ破綻なく切り替わることを確認した。証跡: `results/04-grid-top.png`、`results/04-grid-scrolled.png`。
- 方式: スクロールコンテナの中に全行分のスペーサーを置き、表示行だけを絶対配置で描画する単純なウィンドウイング。本番移植時は行高の実測や画像遅延読み込み等の作り込みが要るが、成立性は確認できた。

## 項目6: ウィンドウ周りと閉じる時保存（Task 1調査＋Task 5）

- 閉じる時保存【必須】: 成立（データ保護の意味では必須パリティを満たす）。
  - 正常系: dirty状態で×を押すと、先に `save_marker` で `spike-state.json` が更新されてから終了することを確認した。証跡: `results/05-close-dirty.png`、保存内容 `spike-close-save`。（最終レビュー後に置換方式を、削除→renameという間隙のある方式から、一意な一時ファイルへの書き込み＋同期＋Windows `MoveFileEx`・上書き置換（失敗時は既存ファイルを壊さないことと、失敗時の既存データ保持をテストで固定）へ改善した。電源断等に対する完全な耐久性保証はフェーズ1の設計事項であり、本spikeの主張範囲外である。）
  - 異常系: 保存先を壊した（親がファイルのため作成失敗）状態で×を押すと、終了せずウィンドウにエラーメッセージ（`close error: create … (os error 183)`）を表示して開いたままになることを確認した。保存先を直して再び×を押すと保存→終了することを確認した。証跡: `results/05-close-failed-stays-open.png`、`results/05-close-restored.png`。
  - 仕組み: Dioxus 0.7.10にはclose veto用コールバックが無い。代わりに「wryイベントハンドラが `handle_close_requested` より先に走り、その時点の `WindowCloseBehaviour` セルを読む」というイベント順序を利用し、ハンドラ内で同期保存→成功時は `WindowCloses`／失敗時は `WindowHides` に切り替える。
  - 残課題（重要）: 失敗時に `WindowHides` で隠れたウィンドウの再表示は、次のイベント/描画フラッシュに依存し、無入力のままでは再表示が遅れる場合があることを観測した（データは失われないが、ユーザーが「閉じた」と誤認しうる）。本番移植では再表示を決定的にする手段（毎イベントでの再表示チェック、トレイ常駐＋明示Quit方式など）を設計で確定させること。これが唯一の要注意点である。
- 境界なし装飾＋自前タイトルバー: API上は成立見込み（装飾オフは `Config::with_window` で可能、ドラッグは `DesktopContext::drag()` をマウス押下時に呼ぶ。CSSのドラッグ領域機構はない）。spikeでは未実装（代替可のため決定打にしない）。
- OSテーマ追随: Dioxus APIは無く、taoの `WindowEvent::ThemeChanged` を `use_wry_event_handler` で受ける／`theme()` ポーリングで代替可（Windows/macOS）。未実装（代替可）。

## 結果 summary（項目1〜6）

| # | 項目 | 結果 | 根拠 |
|---|---|---|---|
| 1 | ビルドと起動 | 成立 | `cargo build` 成功、起動・終了確認（`results/01-launch.png`） |
| 2 | ハブコピーを開いてサムネイル／フィルムストリップ表示 | 成立 | カスタムプロトコル配信＋スコープ検証（`results/02-hub-thumb.png`、ホバー切替ログ） |
| 3 | 空フォルダの指定2本だけを取り込む | 成立 | 2件のみ・1920×1080・秒数一致（`results/03-import.png`、`03-import-scroll.png`） |
| 4 | ホバー動画プレビュー | 成立（`<video>` 本体） | フレーム進行＋Range配信ログ（`results/04-grid-hover.png`） |
| 5 | 大量一覧の仮想化 | 成立 | 5,000件中20件のみ描画、スクロール追随（`results/04-grid-scrolled.png`） |
| 6 | ウィンドウ周り／閉じる時保存 | 条件付き成立（データ保護は成立、再表示の決定的方式は未確立） | 正常系・異常系・復旧系を確認（`results/05-close-*.png`）。境界なし/テーマはAPI上可能で未実装 |

## Go/No-Go 判定: **Conditional Go（条件付きで方式1を本採用する）**

設計書§6の基準（1〜3成立、4は再生制御または代替成立、5に破綻なし、6の閉じる時保存成立）は満たしたが、項目6は「データは失われない」ことの証明であり、「失敗時にウィンドウが確実に画面へ戻る」ことまでは証明していない。そのため無条件のGoではなく条件付きGoとする。フェーズ1に進んでよいが、下記のゲートをフェーズ1着手前に潰すことを条件とする。

条件・申し送り（フェーズ1の入口ゲート）:

- 閉じる時保存の再表示を決定的にする方式を、無入力でも再表示できるプロトタイプで実証すること（例: パッチ/フォークしたDioxus Desktopでの真实のclose-veto、またはトレイ常駐＋明示Quit方式）。あわせて、イベント順序への依存（フレームワーク内部仕様）がDioxus版アップグレードで壊れないことの回帰テストを用意すること。現行の「失敗時に隠れたウィンドウの再表示は決定的でない回避策」のまま本番化しないこと（データ保護そのものは成立している）。
- メディア配信はカスタムプロトコル（`with_custom_protocol`）を軸に、本番ではハブ単位の許可スコープ解決として設計し直すこと（spikeの `out/` ルートやインデックスURLは流用しない）。全種別を単一のリゾルバに通し、`hubName`検証・正規化包含（symlink/junction・符号化トラバーサル・2つ目のハブを開くケースを含むテスト）までを本番設計で担保すること（spikeでは `hubName`検証と存在ファイルの正規化包含を最終レビュー後に追加・テスト済み）。
- 境界なしウィンドウ＋自前タイトルバー（ドラッグは `DesktopContext::drag()`）とテーマ追随（tao `ThemeChanged` 経由）は代替可領域のため、MVPでは後回しでよい。
- 配布は個人利用・未署名で確定済み。`dx` CLIは未導入のため、バンドル手段はフェーズ1以降で改めて選定する。

## 原本不変の最終確認

`visual-check2\gerrardon.vha2` のSHA-256は検証開始時と最終確認時で一致した:
`2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`（match=True）。

## テスト結果

spike単体テスト11件すべて合格（`cargo test --manifest-path tools/dioxus-spike/Cargo.toml`、最終レビュー後の修正パスで5件追加）:
`visible_range_mid_list` / `visible_range_clamps_at_end` / `resolve_media_rejects_traversal_hash` /
`parse_hub_copy_returns_gerrardon_entry` / `scan_videos_finds_only_mp4_outside_vha_dirs` /
`save_marker_writes_and_overwrites` / `parse_hub_rejects_traversal_hub_name` /
`resolve_media_rejects_junction_escape` / `save_marker_failure_preserves_existing_destination` /
`parse_probe_json_rejects_missing_fields` / `parse_probe_json_reads_stream_fields`。

## 最終レビュー後の修正（要約）

- 判定を無条件Goから **Conditional Go** へ格下げし、再表示の決定的方式の実証をフェーズ1の入口ゲートとして明記。
- メディアスコープ: `hubName` のトラバーサルを `parse_hub` で拒否し、存在するメディアファイルについては正規化後の包含でjunction/シンボリックリンク経由の逸脱を拒否するよう修正（テスト追加）。本文のスコープ主張はハブメディア枝に限定して正確化。
- `save_marker`: 固定名一時ファイル＋削除→renameをやめ、一意な一時名＋書き込み同期＋Windows `MoveFileEx` の上書き置換（他OSはrename）へ変更。失敗時に既存宛先が保持されることをテストで固定。「原子的」という表現は取り下げ、上記の正確な範囲に留めた。
- 取り込み診断: ffprobe JSON解析を厳格化（欠落フィールドは黙って0にせずエラー）、スキャンの走査エラーを保持するレポートを追加し、画面の取り込み結果にもエラー件数と内容が残るようにした。サムネイル生成は非空ファイルであることも確認する。
- 先送り（Minorとして記録）: インデックス式動画URLの付け替え問題、実パス固定テストの非Hermetic性、Range配信の単純さ、プロトコルログのハードコードパスとmutex unwrap、kind/拡張子の不整合。これらはフェーズ1設計で扱う。
