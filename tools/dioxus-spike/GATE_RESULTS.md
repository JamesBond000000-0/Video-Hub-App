# Phase 1A Entry Gates — ゲート結果（確定版）

ステータス: **確定**。本ファイルは Phase 1A ゲートの実行記録である。土台は Task 4
（本番保存方式の流用範囲の確定）で作成し、閉じる時保存方式などの最終判定は
Task 5 で確定した（本ファイル末尾「Phase 1A ゲート判定」参照）。

- 最終検証（Task 5 Step 3）: コミット `afb753a4` / `490b7481` 時点で検証済み —
  `cargo test` 16/16 PASS、`cargo build` OK、元ハブの SHA-256 は記録値
  `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B` と一致。

## 項目1: 決定的再表示プロトタイプ（Task 1）— 主方式として不採用（best-effort に留める）

- 結果の要約（Task 1 報告より）: ステータスは DONE_WITH_CONCERNS。GUI 試行20回のうち
  合格17回・失敗3回であり、brief の合格条件（20回すべて合格）には該当しない。
- 方式: wry イベントハンドラ入口での `pending_reshow` による再表示＋別スレッドからの
  起床（詳細は Task 1 報告）。
- 証跡・詳細: Task 1 報告とスクリーンショット（`task1-shots\`）は historical /
  uncommitted な SDD ワークスペース側の記録
  （`.superpowers\sdd\2026-12-13-dioxus-phase1a-entry-gates\task-1-report.md`）であり、
  コミット対象外である。試行結果の要約（JSONL）はコミット済みの
  `tools/dioxus-spike/gate-regression/evidence/task1-trial-results.jsonl` に複写し、
  代表証跡 `tools/dioxus-spike/results/06-reshow-idle.png` と合わせて永続記録とする。
  コミット `30e9791c`。
- **判定（Task 5）: 主方式として採用しない**。brief の合格条件（20回すべて合格）を
  満たさなかった（17/20）。失敗3件の内訳と切り分けの程度は次のとおりであり、
  いずれも自動化側の都合として棄却できるものではない:
  - 試行4: プロセス生存・ウィンドウ可視は満たしたが、無入力3秒後もエラー文言が
    描画されなかった（「見えているが中身が古い」状態）。アプリ側の描画失敗と
    評価できるクリーンな失敗。
  - 試行6: 無入力アサーションはすべて合格したが、その後「保存先を正常に戻す」→×で
    10秒待っても終了しなかった。自動化側要因（非アクティブウィンドウへのクリック等）
    と切り分けられていない曖昧な失敗。
  - 試行12: ×時点で既に終了していた（dirty＋壊れた保存先という前提はボタン Invoke の
    成功から推定したもので、試行前の状態はハーネス側で直接確認されていない）。
    close-veto が効かなかった署名と一致する失敗。
- 保留されていたレビュー指摘（Important）をここで処理する: `CloseRequested` ハンドラ内
  から別スレッドで起床させる方式は、フレームワーク側の hide 処理と競合しうる上に、
  起床結果を `let _` で捨てるため失敗を検知できない。この方式では最良でも 17/18、
  最悪で 17/20 であり、機構として決定論的ではないことが示された。したがって本方式は
  **そのまま（as-is）採用してはならない**。本番では × ボタン操作に対する
  best-effort（試みるが、データ安全性をこれに依存しない）に留める。

## 項目2: トレイ Quit 併設プロトタイプ（Task 2）— 主方式として採用

- 結果の要約（Task 2 報告より）: ステータスは DONE_WITH_CONCERNS。最終検証は
  シナリオ3件すべて PASS と記録された。ただし (a)(b) が Quit 経路の実証であるのに対し、
  (c) は「tray 左クリック後に可視＋フォーカス」という終端状態の確認に留まり、
  tray 左クリックが再表示の原因であることまでは分離できていない（下記判定参照）。
- 方式上の注記: brief 指定の `use_tray_menu_event_handler` は dioxus-desktop 0.7.10 では
  発火しないため（menubar 先行登録と muda の単一 OnceCell の衝突を crate ソースで確認）、
  `use_muda_event_handler` で代用した（詳細は Task 2 報告）。
- 証跡・詳細: Task 2 報告とスクリーンショット（`task2-shots\`）は historical /
  uncommitted な SDD ワークスペース側の記録
  （`.superpowers\sdd\2026-12-13-dioxus-phase1a-entry-gates\task-2-report.md`）であり、
  コミット対象外である。試行結果の要約（JSONL）はコミット済みの
  `tools/dioxus-spike/gate-regression/evidence/task2-trial-results.jsonl` に複写し、
  代表証跡 `tools/dioxus-spike/results/07-tray-quit.png` と合わせて永続記録とする。
  コミット `7ae6d1e8`。
- **判定（Task 5）: トレイ Quit 経路を本番の主方式（primary exit design）として採用する**。
  根拠は試行結果 (a)(b) である: (a) 正常時の tray Quit で保存→終了が PASS、(b) 保存失敗時に
  留まってエラー表示し、保存先を修正後に終了できることが PASS。ただし各シナリオの証跡は
  1回の最終検証 run のみであり、反復試行による合格頻度は測られていない。Quit 経路は
  明示的操作＋保存チェックで構成されるため決定論的であることが構造上期待されるが、
  実証された性質ではない。特に配線は 0.7.10 の muda OnceCell の挙動に依存しており
  （下記フック配線の注記）、版上げ時の再確認と反復回帰（入口条件1・3）が前提である。
- 一方でシナリオ (c)（×閉じ後に tray 左クリックで前面化）は、**因果が分離できていない**:
  tray 左クリック前に既にウィンドウが再表示されていた（`visibleBeforeTray=true`。
  Task 1 の別スレッド起床が先に効いた）ため、「tray 左クリックが再表示の原因である」ことは
  isolated-proven ではない。tray 左クリック時の show+focus は、フレームワーク側の
  既定動作（`show_window_on_click` の既定 true）を crate ソースで確認した範囲の話であり、
  本試行で実証したものではない。その旨を未検証として記録する。
- フック配線の注記: brief 指定の `use_tray_menu_event_handler` は dioxus-desktop 0.7.10 では
  死んでいる（menubar の先行登録が muda の単一 OnceCell を占有するため。crate ソースで
  レビュアーが確認済み）。動作する経路は `use_muda_event_handler` である。本番でも
  0.7.10 を使う限りこちらを使い、アップグレード時に再確認すること。predefined な Quit は
  使用していない（通常の `MenuItem` のみ）。

## 参考: ハブメディア解決の単一化（Task 3）

- spike 側でメディア解決を単一リゾルバに集約しテストを追加した記録: Task 3 報告は
  historical / uncommitted な SDD ワークスペース側の記録
  （`.superpowers\sdd\2026-12-13-dioxus-phase1a-entry-gates\task-3-report.md`）であり、
  コミット対象外である。コミット `6d04721b` および `7ac95b36`。spike では単一リゾルバ
  （`parse_media_segments` / `resolve_hub_media`）が実装・テスト済みであり、
  本番（vha-core）への配置は下記「フェーズ1B 入口条件」に記録する。

## 項目3（Task 4）: 本番保存方式の流用範囲の確定

本章が Task 4 の成果物であり、フェーズ1B の作業入力として使う。本番コードは変更していない。

### 3.1 調査方法

- 対象: `src-tauri/src` 配下の全 Rust ファイル（`storage.rs`、`settings.rs`、`hub.rs`、
  `face.rs`、`face_infer.rs`、`model_download.rs`、`media.rs`、`ipc.rs`、`state.rs`、
  `lib.rs`、`main.rs`、`photo.rs`、`face_cluster.rs`、`sleep.rs`）。
- 実行した検索（いずれも `src-tauri/src` を対象）:
  - `fs::rename|fs::write|write_atomic|write_json_with_backup|sync_all|\.tmp|\.part|create\(|File::create|OpenOptions|rename\(`
  - `save|persist`
  - `fs::copy|write_all|OpenOptions|fs::write|File::create|io::copy|sync_all|AtomicFile`
  - `fs::(write|rename|copy|File::create|OpenOptions)|encode_jpeg\(`
  - `\.save\(|save_with|fs::|File::|write_all|Command::new\(&ffmpeg|run_ffmpeg|ffmpeg`（media.rs）
  - `tmp_dir|frame_path`（face_infer.rs の一時フレーム）
  - `atomicwrites`（`src-tauri` 全体。`Cargo.toml` / `Cargo.lock` の版確認用）
- `atomicwrites` クレート本体の挙動は、`Cargo.lock` で固定された版
  （`src-tauri/Cargo.lock:281-284`、0.4.4）の crate ソースで直接確認した。
- テスト専用コード（`#[cfg(test)]` 内のフィクスチャ書き込み）は本番保存箇所から除外した。
  該当例: `model_download.rs:357,366,405`、`face.rs:1095-1096,1099,1196,1250,1273,1331,1351`、
  `media.rs:1299,1333-1336,1375-1376`。一時作業ファイル（走査中に作って削除するフレーム等）も
  永続保存には数えない（3.4 参照）。

### 3.2 `storage` の現行方式（検証済み）

- 依存: `atomicwrites = "0.4"`（`src-tauri/Cargo.toml:19`）。`Cargo.lock` の解決版は 0.4.4。
- `write_atomic`（`src-tauri/src/storage.rs:19-29`）:
  - 宛先の親ディレクトリを `create_dir_all` し（`storage.rs:20-24`）、
    `AtomicFile::new(path, OverwriteBehavior::AllowOverwrite)` に `write_all` する。
  - crate 側（atomicwrites 0.4.4 `src/lib.rs:155-167`）: 宛先と同一ディレクトリ内に
    前方一致 `.atomicwrite` のランダムな一時サブディレクトリを作り、一時ファイルを
    書き終えたら `sync_all()` でファイル同期し、その後置換コミットする。
  - 置換: Windows は `MoveFileExW` に `MOVEFILE_WRITE_THROUGH | MOVEFILE_REPLACE_EXISTING`
    （crate `src/lib.rs:314-322`）／ Unix は `renameat` 後に親ディレクトリを `sync_all`
    （crate `src/lib.rs:196-203`）。
- `write_json_with_backup`（`storage.rs:32-42`）:
  - 先に JSON へシリアライズし（`storage.rs:33-34`）、失敗時は宛先に触れない。
  - 宛先が存在する場合のみ、現在の内容を読み（`storage.rs:36-38`）、
    `write_atomic` で `<宛先>.bak` へ書く（`storage.rs:39`、`backup_path` は
    `storage.rs:12-16`）。このバックアップ書き込みが失敗するとエラーで戻り、
    本体への書き込みには進まない。
  - その後 `write_atomic` で本体を置換する（`storage.rs:42`）。
  - バックアップは `.bak` の単一世代のみで、毎回の保存で前世代の `.bak` を上書きする。
    宛先が存在しない初回保存では `.bak` は作られない。

### 3.3 保存トリガー（`storage` 経由の2ファイルの保存契機）

Rust 側に自動保存はない。`settings` / `hub` の保存は次の3契機でのみ行われる。

| 契機 | 箇所 | 保存内容 |
|---|---|---|
| ウィンドウを閉じる（`close-window`） | `ipc.rs:342-374`（登録は `ipc.rs:1284`） | `settings::save` を常に実行（`ipc.rs:349`）。`hub::save` は `finalObject` 引数が存在し null でない場合のみ（`ipc.rs:346,351-356`）。失敗時はエラーを表示し、閉じずに留まる |
| 別のハブを開く直前（`load-this-vha-file`） | `ipc.rs:376-401`（登録は `ipc.rs:1286`） | `finalObject` 引数が存在し null でない場合のみ現在のハブを `hub::save`（`ipc.rs:381-386`）。失敗時は他ハブを開かずエラーで留まる（`ipc.rs:389-397`） |
| ハブを新規作成（`start-the-import`） | `ipc.rs:403-454`（登録は `ipc.rs:1288`） | 資産フォルダを作成した後（`ipc.rs:447-451`）、初期ハブを `hub::save`（`ipc.rs:454`）。既存ファイルがある場合は保存せずエラー表示（`ipc.rs:418-427`） |

### 3.4 本番保存箇所の棚卸しとフェーズ1Bの方針

凡例（方針）:

- 「そのまま流用（storage 経由）」: 現行の `storage` 方式をそのまま使う（1B で storage を
  vha-core へ移す際に一緒に移す）。
- 「`write_json_with_backup` へ寄せる」/「`write_atomic` へ寄せる」: 1B で保存経路を storage に統一する。
- 「fsync 追加」: 現在の.temp+rename 等の方式は維持し、rename 前の `sync_all` 等を追加する。
- 「そのまま流用」: storage には寄せず現行方式を維持する。

#### 権威ある状態（失うとユーザーデータが壊れる／再生成に高コストがかかるもの）

| # | 保存箇所（file:line） | 対象 | 現在の方式 | 耐久性・バックアップ | フェーズ1Bの方針と理由 |
|---|---|---|---|---|---|
| 1 | `settings.rs:19-26`（`save` → `storage::write_json_with_backup`、`settings.rs:26`） | 設定 JSON | `tagged_maps_to_objects` 後に `write_json_with_backup`（`storage.rs:32-42`） | atomicwrites による同期付き置換＋`.bak` 単一世代 | **そのまま流用（storage 経由）** — 既に同期・置換・バックアップを満たしており、寄せる先が現行実装そのものである |
| 2 | `hub.rs:374-382`（`save` → `prepare_for_save` 後に `write_json_with_backup`、`hub.rs:380-381`） | ハブ `.vha2` | `prepare_for_save`（`hub.rs:283-372`）で削除済み画像の除外・一時フィールド除去・ソート/重複除去・`numOfFolders` 再計算をしてから `write_json_with_backup` | 同上 | **そのまま流用（storage 経由）** — 保存方式は変更せず、`prepare_for_save` はドメイン整形として hub 側に残す |
| 3 | `face.rs:535-547`（`save_index`） | 顔インデックス `index.json` | 固定名 `index.json.tmp` へ `fs::write`（`face.rs:539-543`）した後 `fs::rename`（`face.rs:544-545`） | fsync なし、`.bak` なし。固定名一時ファイルのため同時書き込みで衝突しうる。rename 後の電源断耐久性は保証されない | **`write_json_with_backup` へ寄せる** — `self.index` は `Value` のためそのまま渡せ、一意な一時ファイル＋同期＋置換＋`.bak` を一挙に得られる（手動編集・クラスタリング確定結果を含むため`.bak` の価値がある） |
| 4 | `face.rs:880-904`（`set_video_inner` 内の追記） | 埋め込みベクトル `embeddings.bin` | `OpenOptions::create+append`（`face.rs:880-884`）で各顔分を `write_all`（`face.rs:900-902`）し、件数を進めてから（`face.rs:904`）必要なら `save_index`（`face.rs:946-947`） | fsync なし。追記とインデックス保存の間が空くため、異常終了時は未参照の末尾レコードが残りうる（読み込み側はファイル長の切り捨てで件数を数える、 `face.rs:458-460`） | **方式維持＋ fsync 追加** — バイナリ全体の原子置換は巨大ファイルには不向きなため追記のまま、不変条件として「埋め込みを参照するインデックスが保存される前に、その埋め込みが耐久（durable）であること」を保証する。同期時点は無条件に append 時でも、遅延経路（`set_video_inner(…, persist=false)` → 後の `flush_index()`、`face.rs:847,861-863`）での flush-before-save 時でもよいが、いずれにしてもインデックス保存より前に `sync_all` を済ませること（即時保存経路だけに結び付けない） |

#### ダウンロードして配置するモデル（検証付きで既存動作モデルを壊さない設計が既にある）

| # | 保存箇所（file:line） | 対象 | 現在の方式 | 耐久性・バックアップ | フェーズ1Bの方針と理由 |
|---|---|---|---|---|---|
| 5 | `model_download.rs:103-161`（`download_file`） | ダウンロードファイル（buffalo zip 一時ファイル、LVFace 本体等） | `.part` 拡張子の一時ファイル（`model_download.rs:103-104`）へストリーミング書き込み（`model_download.rs:131-134`）、サイズと期待 SHA-256 を検証してから（`model_download.rs:144-158`）`drop(file)` の後に `fs::rename`（`model_download.rs:159-161`）。失敗・キャンセル時は `.part` を除去（`model_download.rs:107-110,118-134`） | ハッシュ検証で内容の完全性は担保されるが、rename 前に fsync しないため「検証成功後に rename し、電源断で中身が消える」余地が残る。`.bak` はない | **方式維持＋ fsync 追加** — `.part`→検証→rename の形は正しく、大きなファイルのストリーム書き込みにも合っているため、`drop` 前に `sync_all`（必要なら親ディレクトリ同期）だけ足す |
| 6 | `model_download.rs:201-210`（`extract_zip_entries`） | zip から展開したモデルファイル群 | `.tmp-<name>` へコピーし（`model_download.rs:202-207`）、ブロックを抜けてファイルを閉じた後に `fs::rename`（`model_download.rs:209-210`） | fsync なし、`.bak` なし。ただし zip 自体は検証済み（#5）で、失敗時に既存モデルを切り捨てない意図はコメント（`model_download.rs:166-170`）に明記 | **方式維持＋ fsync 追加** — #5 と同じく、rename 前に書き込みハンドルの `sync_all` を足すだけで既存の「壊さない」性質を保てる |
| 7 | `model_download.rs:271-272`（`ensure_lvface_detector` の `fs::copy`） | lvface フォルダの検出器 `det_10g.onnx` のコピー | `fs::copy` で直接書き（`model_download.rs:269-272`）。ただし呼び出しは宛先ファイルが存在しない場合のみ（`model_download.rs:259-262` の早期 return） | 一時ファイル・fsync・`.bak` なし。コピーが中断されると部分的な `det_10g.onnx` が残り、次回以降 `is_file()`（`model_download.rs:260-262`）がそれを有効な検出器として扱って早期 return するため、再コピーされず壊れたモデルが固定される（#8 の部分ファイル汚染と同種のリスク）。既存ファイルがない経路であっても、部分コピーによる汚染は残る | **一時ファイル経由＋ rename へ寄せる** — #5/#6 と同型に一時ファイルへコピーし（必要なら rename 前に `sync_all`）、完了後に rename することで、部分コピーが宛先に残らず、中断後に再コピーできるようにする |

#### 派生キャッシュ・一時成果物（再生成可能、またはその場限りの受け渡し）

| # | 保存箇所（file:line） | 対象 | 現在の方式 | 耐久性・バックアップ | フェーズ1Bの方針と理由 |
|---|---|---|---|---|---|
| 8 | `media.rs:793-919`（`extract_video_assets`）、`media.rs:942-1008`（`extract_photo_assets`） | サムネイル／フィルムストリップ／クリップ／プレビュー等の派生メディア | ffmpeg の出力先が最終パス直書き（`-y` は `media.rs:671-679`、出力パスは `media.rs:820,854,889,909,966,1000`）。原則 `!is_file()` の時だけ生成する（例 `media.rs:806,831,954,985`）。写真のフィルムストリップのみ `fs::copy`（`media.rs:980-982`） | fsync・一時ファイル・`.bak` なし。中断で部分ファイルが残ると、`is_file()` 判定で完成品扱いになり得る点は残リスクとして記録する | **そのまま流用（優先度低）** — 元動画から再生成できる派生キャッシュであり、原子化を 1B の必須作業にはしない（部分ファイル検出の改善は別途判断） |
| 9 | `ipc.rs:1089-1104`（`replace_thumbnail`） | ユーザーがドロップした画像で差し替えたサムネイル | ffmpeg `-y` で最終パス `thumbnails/<hash>.jpg` へ直接上書き（`ipc.rs:1096-1104`） | 一時ファイル・fsync・`.bak` なし。ffmpeg 失敗時に旧サムネイルが部分ファイルで壊れうる | **一時ファイル経由＋ rename へ寄せる（低優先）** — ユーザー操作で既存の良い画像を上書きする唯一の派生系経路のため、失敗時に旧画像を保つ形へ寄せる価値がある |
| 10 | `face_infer.rs:58-74`（`encode_jpeg`、`face_infer.rs:72` の `fs::write`） | 顔の整列画像 `aligned/<id>.jpg`（呼び出し `face_infer.rs:1166-1170`）と代表顔クロップ `crops/<id>.jpg`（呼び出し `face_infer.rs:1197-1204`） | エンコード済みバイト列を `fs::write` で最終パス直書き | fsync・`.bak` なし。途中失敗で切り捨てられた JPEG が残りうる | **`write_atomic` へ寄せる（低優先）** — バイト列がメモリ上にあるため、`fs::write` を置換するだけで同期付き置換にできる（呼び出し側の変更は不要） |
| 11 | `ipc.rs:1187-1193`（`create_playlist`） | プレイヤーへ渡す一時プレイリスト `temp.pls` | 設定ファイルの親に固定名で `fs::write`（`ipc.rs:1192-1193`）し、直後にプレイヤーを起動／既定アプリで開く（`ipc.rs:1195-1204`） | 耐久性は不要（毎回生成し直す受け渡しファイル）。同一プロセス内での書き込み完了後に起動するため受け側は完成品を読む | **そのまま流用** — その場限りの受け渡しであり、原子化・fsync ともに用途に合わない |

#### 保存「内容」ではないため流用範囲から外すもの（参考として記録）

| # | 箇所（file:line） | 内容 | 扱い |
|---|---|---|---|
| 12 | `ipc.rs:990-1007`（`rename-file`） | ユーザーの動画ファイル名の変更（`fs::rename`、`ipc.rs:996`）。内容は無変更で、存在チェック（`ipc.rs:992-995`）により上書きしない | 保存方式の対象外。`write_atomic` は大容量実ファイルには使わない。1B で storage へ移行する対象にもしない |
| 13 | `face_infer.rs:1112-1124,1175,1207` および `face_infer.rs:1553-1571,1592` | 走査中の一時フレーム `faces/tmp/<hash>/frame-*.jpg` 等。ffmpeg で作り、使用後にフォルダごと削除 | 一時作業ファイルであり、永続保存ではない。対象外 |

補足: #3 の顔インデックスは走査中に頻繁に保存される（保存呼び出しは
`face.rs:637,673,806,862,947,985` 等、定期フラッシュとして `face.rs:861-863`）。
#3 を `write_json_with_backup` へ寄せると保存ごとに旧内容の読み込みと `.bak` 書き込みが
増えるため、1B でインデックスが大きいハブでの保存コストを確認すること（方針自体は変えない）。

### 3.5 失敗注入テストの設計（フェーズ1Bへ申し送り）

配置の決定:

- 本番 `storage` へのテスト追加は**フェーズ1B（storage を vha-core へ移す core crate 化と同時）**に行う。
  本タスクでは本番コードもテストコードも変更していない。
- 置き場所: 移行後の vha-core 内の `storage` モジュールに同居させる
  （現行は `storage.rs:89-107` に `tagged_maps_to_objects` のテストのみ）。
  テスト用の一時フォルダは既存の慣習どおり `std::env::temp_dir()` 配下の固有名とし
  （例: `model_download.rs:352`、`media.rs:1326`）、新しい依存は増やさない。
  各テストは使用後にフォルダを掃除し、テスト名を含む固有名で並行実行時の衝突を避ける。
- 失敗の作り方は原則としてモックではなくファイルシステムの状態で作る（宛先をディレクトリにする、
  `.bak` パスをディレクトリにする等）。プラットフォーム固有のファイルロック等には依存しない。
  例外として、バックアップ成功後に本体置換が失敗する合成経路はファイルシステム状態だけでは
  注入できないため、この経路は未固定（unpinned）として明記し、1B でのシーム設計を下に記す。

テスト設計一覧:

| ID | 目的 | セットアップ→操作 | 期待結果（アサーション） |
|---|---|---|---|
| T1 | 宛先がディレクトリの場合に既存物が壊れない | 一時フォルダに宛先パスを**ディレクトリ**として作り、中に番兵ファイルを用意する。`write_json_with_backup`（および `write_atomic` 単体でも）で保存を試みる | エラーが返る。宛先ディレクトリと番兵ファイルが無傷である。`.bak` が新たに作られていない。一時フォルダ内に `.atomicwrite*` の残骸がない |
| T2 | 読み取り失敗による早期 return（置換失敗の証明ではない） | まず正常保存を2回行い（宛先=v2、`.bak`=v1 の状態を作る）、次に宛先ファイルを消して同名のディレクトリに置き換え、3回目の保存を試みる | エラーが返る。ただしこれは置換失敗の証明ではない。宛先がディレクトリであるため `fs::read` が `storage.rs:37-38` で失敗し、`.bak` 書き込み（`storage.rs:39`）にも本体置換（`storage.rs:42`）にも進まずに戻る経路であり、`.bak`=v1 が残るのはこの早期 return の当然の結果でしかない。宛先ディレクトリは無傷である。`write_atomic` 単体については、ディレクトリ宛先への置換失敗で既存物が壊れないことだけを確認する（T1 と重なる） |
| T3 | バックアップ失敗時は本体書き込みの前に中止する | 宛先ファイル（内容=旧版）を用意し、`<宛先>.bak` のパスを**ディレクトリ**として作る。その状態で `write_json_with_backup`（新版）を試みる | エラーが返る。本体は旧版のバイト列のままである（メイン書き込みに進んでいない）。`.bak` ディレクトリも無傷で、中にファイルが作られていない |
| T4 | 通常系のベースラインと初回保存の意味論 | (a) 存在しない宛先へ保存する。(b) さらに正常保存を1回行う | (a) 宛先が作られ、`.bak` は**作られない**（`storage.rs:36` の「存在する場合のみ」）。(b) 宛先は新版、`.bak` は (a) の内容とバイト一致する |
| T5 | 一時残骸が残らないこと | T1/T2/T3 の各失敗後に、宛先ディレクトリの一覧を確認する | `.atomicwrite` で始まる一時サブディレクトリや `.tmp` 等の残骸が存在しない |
| T6（任意） | 親がファイルの場合に既存物が壊れない | 親パスとしてファイルを用意し、その配下を宛先として保存する | `create_dir_all` の失敗としてエラーが返り、親ファイルは無傷である（spike の異常系確認と同型） |

本物の置換失敗に対する正しい期待値は T2 とは異なる。`write_json_with_backup` はまず
`storage.rs:39` で現在の宛先（v2）を `.bak` へ書き込み（この時点で `.bak`=v2 になる）、
その後の本体置換（`storage.rs:42`）が失敗した場合、宛先は v2 のままでエラーが返る。
つまり本物の置換失敗では `.bak`=v2（v1 ではない）であり、宛先は不変である。

したがって「バックアップ成功→本体置換失敗」という合成経路は、ファイルシステム状態の
注入だけでは**未固定（unpinned）**である。T1 の `write_atomic` 単体の確認は、ディレクトリ
宛先への置換失敗で既存物が壊れないことの確認に留まり、この合成経路（`.bak` が既に v2 へ
更新された後の置換失敗）**を担保するものではない**。T2 も置換ステップ自体を実行しないため、
この経路の回帰は T1/T2 では検出できない。

フェーズ1B でのシーム設計（提案。本日時点では存在しない）: vha-core への移行時に、storage の
内部にコミット時点の差し替え点を用意し、この合成経路を固定できるようにする。例えば、
`write_atomic` の中核（一時ファイルへの書き込みと同期の後、`AtomicFile` のコミットで置換する
箇所）を内部関数として切り出し、置換操作をトレイトまたはクロージャで引数に取る形にする
（本番側の公開ラッパーは現行どおり atomicwrites の実置換を渡す）。テストからは本体側の
呼び出しにだけ「コミット時にエラーを返す」置換を注入し、バックアップ側は実置換で成功させる。
これにより「宛先=v2 の状態で保存→`.bak` は v2 に更新され、宛先は v2 のまま、エラーが返る」
ことを決定的にアサーションできる。シームはテスト専用の内部インターフェースに留め、本番の
公開 API と既定経路は変えないこと。atomicwrites 側の注入に頼る代替案でも、差し替え点は
コミット時点に置くこと。

なお #3（顔インデックス）を `write_json_with_backup` へ寄せる場合、上記 T1–T5 はそのまま
顔インデックス保存にも適用されるため、個別テストは原則不要である（ただし合成経路については
上記のシーム設計に従う）。

## Phase 1A ゲート判定（確定）

### 総合判定

- **ゲート結果: 判定確定（合格の宣言ではない）**。方式の決定は「主方式はトレイ Quit、
  ×は best-effort」であり、フェーズ1B への移行自体はこの決定に基づいて行う。ただし
  下記の未決定事項 — × の意味論（hide-to-tray の受容か、フォークによる × = 終了か）、
  tray 左クリック再表示の isolated-proof、OS シャットダウン時の保存方針 — が決定される
  まで、フェーズ1B の出口設計（close / tray による終了・復旧の設計）は確定しない。
  これらの決定は下記「フェーズ1B 入口条件」4・5・11 のとおり入口条件として扱う。
- 項目1（決定的再表示）: **主方式として不採用**。20/20 の合格条件に対して 17/20 であり、
  うち1件はアプリ側のクリーンな描画失敗（試行4）、1件は veto 不成立の署名（試行12）、
  1件は自動化側と切り分けられない曖昧な失敗（試行6）。「17/20 = 合格」ではない。
  本方式は × ボタン操作に対する best-effort に留め、データ安全性はこれに依存しない
  （詳細は「項目1」参照）。
- 項目2（トレイ Quit 併設）: **本番の主方式として採用**。シナリオ (a)(b) は各1回の
  最終検証 run で PASS した。明示的 Quit ＋保存チェックという構造からは決定論的である
  ことが期待されるが、反復試行による頻度の実測はなく、muda の OnceCell 衝突に
  示されるような版依存の配線の脆弱性（下記「項目2」フック配線の注記）が残るため、
  現時点では「構造上の期待」であり実証済みの性質ではない。反復回帰の要否と閾値は
  入口条件1・3 に定める。シナリオ (c) の tray 左クリック再表示は因果が分離されておらず、
  未実証として記録する（詳細は「項目2」参照）。
- 項目3（本番保存方式の流用範囲）: Task 4 完了。本章（3.4 の保存箇所棚卸し表と
  3.5 の失敗注入テスト設計）をフェーズ1B の作業入力とする。本番の `hub` / `settings` は
  既に `storage`（atomicwrites）の耐久性のある経路で保存されていることが確認済みであり、
  残りの課題は残存ギャップ（顔インデックスの `write_json_with_backup` への寄せ、
  embeddings への `sync_all` 追加、`.part` / `.tmp` 系への fsync 追加、低優先度の
  派生系保存箇所）である。
- 参考（Task 3、ハブメディア解決の単一化）: ユニファイドリゾルバは spike 側で実装・
  テスト済み。本番では単一入口のリゾルバとして vha-core に配置し、canonical な
  containment を満たすこと（詳細は「参考」と入口条件参照）。

### 判定の根拠（コントローラ裁定）

> Task 1 mechanism failed its 20/20 criterion (17/20, incl. one clean app-side render
> failure and one veto-failure signature), so per the plan's Task 5 rule the tray-Quit
> path becomes the primary production exit design and the thread-wake is retained only
> as best-effort for X attempts; if Phase 1B requires X-must-quit semantics, the forked
> close-veto is the recorded prerequisite — cost if wrong: tray-primary UX changes the
> X button's meaning (hide-to-tray), which Phase 1B must explicitly accept or override
> with the fork.

上記のとおり、plan の Task 5 判定規則（Task 1 が 20/20 でなければ Task 2 のトレイ方式を
主方式とする）を証跡に忠実に適用した。試行データが支持する範囲を超える主張はしない:
トレイ Quit の保存チェック経路は (a)(b) 各1回の最終検証 run で PASS したことまでであり、
反復試行による頻度は未測である（決定論性は構造上の期待として記録し、入口条件1・3の
反復回帰で裏付ける）。tray 左クリック再表示の因果、Task 1 方式の決定論性、および
OS シャットダウン時の `window_destroyed` バイパス（下記。コントローラ指示に基づく
未検証事項）は実証されていない。

### 採用方式と採用しなかった方式

- **採用（主方式）: トレイ Quit（明示的 Quit ＋保存チェック）**。Task 2 の
  `use_muda_event_handler` 経路（0.7.10 で実際に発火することが1回の最終検証 run で
  確認された配線）で、predefined Quit は使わず通常の `MenuItem` を用いる。Quit 時に
  保存に失敗したら、ウィンドウを表示・フォーカスしエラーを示して留まる
  （シナリオ (b) で1回 PASS。反復回帰は入口条件3）。
- **採用（best-effort に留める）: Task 1 の再表示＋別スレッド起床**。× ボタン操作時には
  試みるが、成功を前提にしない。データ安全性は「Quit 経路での保存チェック」と
  「保存時変更（save-on-change）の推奨」に置く。スレッド起床はフレームワークの
  hide 処理と競合しうるため、そのまま（as-is）採用してはならない。
- **採用しなかった: フォークなし再表示を主方式にすること**。理由は 17/20 という
  実測であり、失敗署名が単一原因で説明できない（描画なし／終了しない／即終了）。
- **保留（前提条件として記録）: フォークによる close-veto**。vendored
  dioxus-desktop 0.7.10 への変更（見込み ~2ファイル・25〜35行）によってネイティブの
  「× = 終了」意味論を実装できる見込みである、と見積もられている。ただしフォーク
  パッチ自体は試行しておらず、この実現可能性は未検証（expected / unvalidated）である。
  フェーズ1B のデザインレビューで crate ソースと照らして確認すること。本ゲートでは
  採用しないが、フェーズ1B のデザインレビューで × = 終了の意味論が必須と判断された
  場合は、これが前提作業となる。
- **採用しなかった: `use_tray_menu_event_handler`**。0.7.10 では発火しない
  （menubar 先行登録が muda の単一 OnceCell を占有）。アップグレード時に再確認する。
- **未実証として記録: tray 左クリックによる再表示**。試行ではウィンドウが既に
  再表示済みだったため因果が分離できていない。crate ソース上の既定動作
  （show+focus）の確認のみであり、試行による isolated-proof はない。hide-to-tray の
  復旧経路としてこれに依存する前に、入口条件4の isolated-proof を実施すること。

### 残存リスク（未検証）: OS シャットダウンによるバイパス

- **検証状況: 未検証（コントローラ指示に基づく記録）**。下記の `window_destroyed` 経路の
  存在と挙動は、Task 1/2/4 の報告および本タスクでの crate ソース確認・試行のいずれでも
  裏付けておらず、確定した事実としては記録しない。フェーズ1B 入口条件5 のとおり、
  crate ソースでの確認が前提である。
- 懸念の内容（未確認）: `window_destroyed` 経路では保存チェックなしに終了しうるため、
  仮にそうであれば、OS シャットダウン等でウィンドウが破棄された際に未保存の変更が
  保存されないまま終了するリスクがある。
- 緩和の方向性（未決定）: Dioxus シェル側で save-on-change を導入し、シャットダウン時点で
  dirty な状態を稀／無にすること。加えて、書き込み中の保存は atomic replace で
  保護される（進行中の書き込み自体は壊れない）。save-on-change を採用するか、
  シャットダウン時のデータ損失を明示的に受け入れるかは、入口条件5 で決定すること。

## フェーズ1B 入口条件（着手時の必須事項）

1. **Dioxus 0.7.10 固定とイベント順序の回帰手順（× 経路）**: Dioxus は 0.7.10 に固定する。
   イベント順序依存（`CloseRequested` ハンドラ、別スレッド起床、framework の hide 処理の
   相互作用）は脆いため、回帰手順はコミット済みの
   `tools/dioxus-spike/gate-regression/task1-gui-trials.ps1`（手順・前提条件は同ディレクトリの
   `README.md`）を正とし、Dioxus の版上げ時や close 経路の変更時に再実行すること。
   保持場所はリポジトリ内のこのパスであり、フェーズ1B の作業ツリーにも含まれなければならない
   （SDD ワークスペース側のスクリプトを参照してはならない）。**閾値: 20試行すべてが合格
   （無入力3秒後に可視＋エラー描画、修正後×で終了し状態ファイル再作成）して初めて、
   × 経路への依存を主張できる**。1回の合格や部分合格（例: 17/20）では依存を主張せず、
   本方式は best-effort に留まる。
2. **トレイ配線**: 0.7.10 では `use_muda_event_handler` を使い、predefined Quit は
   使わないこと（通常の `MenuItem` のみ。menubar を追加する場合は id の名前空間化を
   検討すること）。Dioxus アップグレード時は、muda の OnceCell 衝突が解消されて
   tray イベントの届き方が変わっていないかを crate ソースと実機で再確認すること。
3. **トレイ Quit (a)(b) の反復回帰**: Phase 1A の証跡は (a)(b) 各1回の最終検証 run のみであり、
   頻度は未測である。本番でトレイ Quit を主方式として依存する前に、
   `tools/dioxus-spike/gate-regression/task2-gui-trials.ps1` のシナリオ (a)(b) を反復実行し、
   **(a) 10回・(b) 10回の計20 run すべてが合格**（(a): 保存→終了＋状態ファイル更新、
   (b): 失敗時に留まりエラー表示、修正後に終了）することを閾値とすること。
   合成入力の都合による自動化側の失敗（flyout / メニューが開かない等）は記録したうえで
   再実行してよいが、アプリ側の失敗は閾値未達として扱い、主方式への依存を主張しないこと。
4. **tray 左クリック再表示の isolated-proof**: hide-to-tray を受け入れる場合、ユーザーの
   復旧経路は tray 左クリック時の show+focus 既定動作に依存するが、Phase 1A の試行 (c) は
   Task 1 の別スレッド起床が先に再表示したため因果が分離できていない。依存する前に、
   ウィンドウが非表示であることをクリック前に確認し（`IsWindowVisible == false`）、
   別スレッド起床が存在しない／無効化されたビルドで、tray 左クリックにより可視＋
   フォーカスが復旧することを **5試行以上すべて合格**で実証すること。実証できない場合は
   hide-to-tray の復旧設計に tray 左クリックを組み込まず、入口条件11の決定に織り込むこと。
5. **OS シャットダウン時のバイパスの確認と save-on-change の決定**: 上記「残存リスク
   （未検証）」のとおり、`window_destroyed` 経路の存在・挙動は未確認である。フェーズ1B の
   安全設計に入る前に、dioxus-desktop 0.7.10 の crate ソースで当該経路を確認すること。
   確認のうえで (i) Dioxus シェル側の save-on-change を採用してシャットダウン時点で
   dirty な状態を稀／無にするか、(ii) シャットダウン時のデータ損失を明示的に受け入れるかを
   決定し、記録すること。未確認のまま「save-on-change で安全」と主張しないこと。
   （1Bで確定・更新: 本ファイル末尾「Phase 1B 完了記録」Step 1・2参照）
6. **単一リゾルバの本番配置**: spike 側（Task 3）で実装・テスト済みの単一リゾルバを、
   本番では core（vha-core）内の単一入口として配置すること。canonical containment を
   満たすこと（junction / symlink 経由の脱出拒否）。テストには次のケースを含めること:
   encoded traversal、junction escape、unknown kind に加え、**second-hub switch**
   （ハブを切り替えた後に前ハブのメディアが解決されないこと）。詳細は Task 3 報告参照。
7. **保存箇所の寄せ先**: 3.4 の棚卸し表に従い、hub / settings は現行の
   `write_json_with_backup` 経路をそのまま流用し、残存ギャップ
   （顔インデックスを `write_json_with_backup` へ寄せること（#3）、埋め込みについては
   「埋め込みを参照するインデックス保存より前に耐久である」ことを無条件に保証する
   こと（#4、append 時または flush-before-save 時の `sync_all`）、`.part` / `.tmp` 系への
   fsync（#5・#6）、lvface 検出器コピーへの temp+rename 化（#7、部分ファイル汚染対策）、
   低優先度の派生系）をフェーズ1B で処置すること。顔インデックスの `.bak` 書き込み
   コストは、大きなハブで保存コストを実測してから判断すること（保存呼び出しは
   走査中に頻繁）。
8. **失敗注入テストのシーム**: 3.5 のとおり、T1–T5 は vha-core への storage 移行時に
   同居させること。「バックアップ成功→本体置換失敗」の合成経路はファイルシステム
   注入だけでは未固定（unpinned）であるため、コミット時点の差し替えシーム
   （置換操作を引数に取る内部関数化等）を設計し、本物の期待値
   （`.bak` = 現行版に更新され、宛先は不変、エラーが返る）を決定的に固定すること。
   T2 は読み取り失敗による早期 return であり、置換失敗の証明ではないことを明記する。
9. **Tauri 側の差分（許可は蓄積され取り消されない）**: Tauri の asset-scope 等の許可は
   蓄積され取り消されないため、第二ハブを開いた後も第一ハブへのアクセス許可が残る。
   Dioxus 側の単一リゾルバは「現在開いているハブのみを canonical containment で
   解決する」設計とし、この差分を前提に書くこと（詳細は Task 3 報告参照）。
10. **非 Windows 動作の未検証**: macOS / Linux における tray、別スレッド起床、
   プロトコル URL 形式（`spikemedia.<kind>` ホスト形式等）の挙動は未検証である。
   フェーズ1B で非 Windows を対象にする場合は個別に検証すること。
   （1B完了記録でも持越しとして再記録）
11. **× の意味論の決定**: トレイ主方式では × ボタンの意味が「終了」から
    「トレイへ隠す（hide-to-tray）」方向に変わる。この UX をフェーズ1B が明示的に
    受け入れるか、フォークによる close-veto（前提作業として上記に記録）で
    × = 終了を強制するかを、フェーズ1B の設計レビューで決定すること。この決定がなされる
    まで、フェーズ1B の出口設計は確定しない（総合判定参照）。hide-to-tray を受け入れる
    場合は入口条件4の isolated-proof が復旧経路の前提となる。
  （1Bでは決定せず、Phase 2へ先送りのまま。下記 Phase 1B 完了記録参照）

## Phase 1B 完了記録（2026-12-13）

本章はフェーズ1B（core抽出）完了時点の確定記録である。検証はコミット
`f1a826e0`（core抽出の最終状態）および `b38fc2f2`（下記 workspace exclude 修正）時点で
実施した。上記入口条件のうち本章で確定するものは入口条件5のみであり、残りは
「持越し」として明記する。

### core抽出の完了状態（最終状態）

- ワークスペース: ルート `Cargo.toml` の members は `crates/vha-core` と `src-tauri`。
  spike はメンバーではなく、下記 Step 3 のとおり `exclude` で明示的に除外する。
- vha-core のモジュール（`crates/vha-core/src/lib.rs`）: `face`、`face_cluster`、
  `face_infer`、`handlers`、`hub`、`media`、`media_resolver`、`model_download`、
  `photo`、`settings`、`sleep`、`state`、`storage` の13モジュール。シェル境界は
  同 `lib.rs` の `EventSink` / `AssetAccess` / `JobCtx` が担う。
- シェル（`src-tauri/src`）に残るのは `lib.rs` / `ipc.rs` / `main.rs` のみであり、
  モジュール宣言は `mod ipc;` のみである（ipcはcoreのハンドラへのアダプタ）。
  ドメインロジックとipcハンドラの実体はすべてcoreへ移行済みである。
- 入口条件6（単一リゾルバの本番配置）: 単一入口リゾルバは `media_resolver` として
  core に配置済み。入口条件7（保存箇所の寄せ先の処置）も3.4の方針どおり完了済み
  （顔インデックスの `write_json_with_backup` 化、fsync追加、temp+rename化等）。

### Step 1: OSシャットダウン経路のcrateソース確認（入口条件5）

対象は固定した dioxus-desktop 0.7.10 であり、依存する tao は spike の
`Cargo.lock` 解決版 0.34.8 である。

(a) Destroyed経路はユーザーcloseハンドラ／保存チェックを経由しない:

- イベントディスパッチは互いに素なmatch腕である（dioxus-desktop
  `src/launch.rs:27-37`）: `CloseRequested => app.handle_close_requested(window_id)`
  （`launch.rs:33`）と `Destroyed => app.window_destroyed(window_id)`（`launch.rs:34`）。
- `window_destroyed`（`src/app.rs:222-228`）は `WindowCloseBehaviour` を参照せず、
  `handle_close_requested` を呼ばず、ユーザコールバックを一切参照しない。
- そもそも `handle_close_requested`（`src/app.rs:195-220`）自体にもユーザー保存チェック
  や veto のフックは存在しない。参照するのは設定enum `WindowCloseBehaviour`
  （`src/config.rs:30-36`、`WindowHides`/`WindowCloses`）のみである。すなわち0.7.10では
  「保存チェックをしてから閉じる」機構はフレームワーク契約としては提供されない。
- 観測専用フックは存在しDestroyedも観測できるが、vetoはできない:
  `Config::with_custom_event_handler`（`src/config.rs:215-223`）は全イベントの
  ディスパッチ前に呼ばれる（`src/launch.rs:21-25`）が `FnMut(&Event, target)` で
  戻り値を持たない。`use_wry_event_handler`（`src/hooks.rs:19-36`）も
  `tick`→`apply_event`（`src/app.rs:116-121`、`src/event_handlers.rs:50-69`）の
  観測のみである。Destroyed時点ではウィンドウは既に破棄済みであり、ここで保存を
  阻止することはできない。

(b) Destroyed経路の実際の動作: `src/app.rs:222-228` のとおり
`self.webviews.remove(&id)` のみを行い、`exit_on_last_window_close` が有効で
webviewが空になれば `ControlFlow::Exit` を設定して終了する。`WindowHides`
（非表示化して存続させる分岐）は無視される。対照として `handle_close_requested` の
`WindowCloses`（`src/app.rs:209-218`）も同じ除去＋終了条件であり、
`WindowHides`（`src/app.rs:203-205`）だけが `set_visible(false)` で存続させる。

(c) tao側でDestroyed/CloseRequestedがいつ発火するか（ソースが支持する範囲）:

- ドキュメント（tao-0.34.8 `src/event.rs:270-279`）: CloseRequestedは
  「The window has been requested to close」、Destroyedは「The window has been
  destroyed. Windows/Linux: Only fired if the `Window` is dropped. macOS: Fired if
  the `Window` is dropped or the dock `Quit` item is clicked.」
- Windows実装（`src/platform_impl/windows/event_loop.rs`）: `WM_CLOSE` →
  CloseRequestedを送りプロシージャ結果を握り潰すためウィンドウはtao側では破棄されない
  （`event_loop.rs:1061-1068`）。`WM_DESTROY` → Destroyed（`event_loop.rs:1070-1079`）。
  `WM_QUERYENDSESSION` は意図的に未処理（`event_loop.rs:2382-2383`）。
  `WM_ENDSESSION`（セッション終了、wparam=TRUE）では `loop_destroyed()` が呼ばれ
  （`event_loop.rs:2384-2392`）、ランナーの状態遷移により `Event::LoopDestroyed` が
  発火する（`src/platform_impl/windows/event_loop/runner.rs:238-240`）。
  ウィンドウ単位のDestroyed/CloseRequestedはこの経路では送出されない。
  dioxus側の `handle_loop_destroyed`（`src/app.rs:481-484`）もdebug時の
  ウィンドウ状態保存のみで、ユーザー向けフックはない。
- macOS実装: `windowWillClose:` でDestroyedを送出する
  （`src/platform_impl/macos/window_delegate.rs:333-344`）。
- Linux(GTK)実装: delete-eventでCloseRequested（`src/platform_impl/linux/event_loop.rs:589-597`）、
  destroyシグナルでDestroyed（`event_loop.rs:660-670`）。

未検証として残す事項（crateソースは決着させていない）:

- Windowsのセッション終了（シャットダウン／ログオフ）時に実OSがどの順序で
  `WM_CLOSE`/`WM_DESTROY`/`WM_ENDSESSION` を送出するか、プロセスが実際に強制終了されるまでの
  猶予時間、キュー済みCloseRequestedがLoopDestroyed前にディスパッチされるかは、
  taoソースからは確定できない。上記は「受け取ったメッセージをどう変換するか」の
  確認であり、OSの送出順序・タイミングの実証ではない。
- `WM_ENDSESSION` 処理中のLoopDestroyedの同期観測はソースから支持されるが、
  OSの猶予時間内に保存が完了することを保証するものではないため、主緩和策としては
  採用しない（Phase 2設計時の副次フック候補としてのみ記録する）。
- 非Windows（macOS/Linux）のtray・起床・プロトコルURL形は引き続き未検証であり、
  入口条件10のとおり持越す（下記参照）。

### Step 2: save-on-change採用決定（入口条件5の決定部）

**決定: Phase 2 Dioxusシェルで save-on-change を採用する（主緩和策）。**
hub/settingsの変更をトリガーに、debounce後にcoreの保存関数
（`write_json_with_backup`、atomic replace保護）で保存する。残存するdebounce窓内の
損失は明示的に受容し、本記録をもってその受容を確定する。tray-Quit（アプリ所有の
終了経路）の保存チェックは最終flushとして併存させ、失敗時は終了を止められる。
一方、OSのclose／destroy（ウィンドウ破棄・セッション終了等）はStep 1のとおり
0.7.10では観測専用でvetoできず、保存チェックは最善努力（best-effort）の
最終flushにすぎない。faceインデックスは3.4補足の保存コスト
実測が必要なため当面の対象外とする。

理由: Step 1のとおりDestroyed/LoopDestroyed経路にveto可能なユーザーフックはなく、
観測専用フックでは終了を止められない。save-on-changeは終了経路に依存せず
dirtyな窓をdebounce幅まで縮小でき、進行中の書き込みはatomic replaceで保護される。

今決定すること: 採用可否（採用）、対象（hub/settings）、debounce窓内の残存損失の受容。
Phase 2へ先送りすること: debounce間隔、トリガー対象の正確な範囲、flush機構、
LoopDestroyed観測フックの副次利用可否。×の意味論（入口条件11）は本決定には含まれず、
不変のまま先送りする。

### Step 3: 最終検証結果（2026-12-13実施）

- `cargo test --workspace`: **53 passed / 0 failed / 2 ignored**。ignoredは
  `face_infer::tests::manual_probe_with_downloaded_sample` と
  `model_download::tests::download_light_pack_end_to_end` であり回帰フロアと一致する。
  警告は既存の2件（`unused import: ort::ep::ExecutionProvider`、
  未使用variant `Child`/`None`）のみ。
- `cargo build --manifest-path src-tauri/Cargo.toml`: 成功。
- 原本ハブSHA-256: `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`
  と一致（`Get-FileHash` で確認）。
- gate-regression手順の有効性: 両スクリプトともPowerShellパースエラー0件。
  スクリプトが計算するパス（`tools/dioxus-spike/target/debug/dioxus-spike.exe`、
  `$PSScriptRoot` 配下の出力、絶対tempパス）はワークスペース再編後も解決し、
  ワークスペースやSDDワークスペースへの参照は残っていない。READMEの閾値は
  入口条件1（20/20）、入口条件3（各10回・計20すべて合格）、入口条件4
  （isolated-proofの必須要求）と一致する。GUI試行自体は本検証では再実行していないため、
  閾値の達成判定はPhase 2で依存する前に実施する課題として残る。
- 発見と修正（workspace exclude問題）: 初回検証で、ルートワークスペース化
  （フェーズ1Bの導入）により `tools/dioxus-spike` が暗黙にワークスペースへ
  取り込まれ、README前提手順1のspikeビルドが
  「current package believes it's in a workspace when it's not」で失敗することを
  発見した。ルート `Cargo.toml` へ `exclude = ["tools/dioxus-spike"]` を追加
  （コミット `b38fc2f2`）し、`cargo build --manifest-path tools/dioxus-spike/Cargo.toml`
  の成功（所要3分56秒、exe生成）で修復を確認した。`Cargo.lock` は不変だった。

### 持越しとPhase 2に残る条件

- 入口条件10（非Windows動作の未検証）: そのまま持越す。Phase 2で非Windowsを
  対象にする場合は、tray・起床・プロトコルURL形について個別検証が必要である。
- 入口条件11（×の意味論）: 未決定のまま先送りする。hide-to-trayの受容か、
  フォークによるclose-vetoで× = 終了を強制するかはPhase 2の設計レビューで決定し、
  hide-to-trayを受容する場合は入口条件4のisolated-proofが復旧経路の前提となる。
- 入口条件1・3（×経路／トレイQuitの反復回帰）: 手順の有効性は上記のとおり確認したが、
  閾値自体は未達成のままである（Phase 1Aの証跡は各1回の最終検証runのみ）。
  各経路を本番の主方式として依存する前に、Phase 2で実施することが前提となる。
- 入口条件5: 本章Step 1・2により確定した（crateソースでの確認結果と
  save-on-change採用決定）。実装自体はPhase 2シェル設計に含まれる。

## Phase 2 完了記録（2026-12-14）

本章はフェーズ2（Dioxus MVPシェル）完了時点の確定記録である。検証の土台は
コミット `ee8ae265`（Task 7 fix round 1 の最終状態）であり、Task 8 の最終検証
（本章末尾「最終検証」）を加えて確定する。入口条件1〜11の最終状態を下表に
記録し、各行はTask報告の節とコミットSHAを証跡ポインタとして引く。

### 入口条件1〜11の最終状態

| 条件 | 最終状態 | 証跡 |
|---|---|---|
| 1. ×経路の回帰手順と20/20閾値 | **達成**。本番×経路で20/20を満たした（Task 7）。手順は `apps/vha-desktop/gate-regression/task7-close-trials.ps1`（Xモード）に保全し、結果JSONLは `apps/vha-desktop/gate-regression/task7-out/task7-X-results.jsonl`。1Aの手順 `tools/dioxus-spike/gate-regression/task1-gui-trials.ps1` も併せて保全する。Task 8の強制失敗close1回は別途ラベルした単発確認であり、20試行の再実行ではない | Task 1（`5ef9a5f7`、フォークprototype 20/20）、Task 7報告§3（`a23c57c4`＋`ee8ae265`、本番配線20/20） |
| 2. トレイ配線の規範 | **達成**。本番は `use_muda_event_handler`（`apps/vha-desktop/src/app.rs`）で、Quitは名前空間付きid `"vha.quit"` の通常 `MenuItem`（predefined Quitは不使用）。`use_tray_menu_event_handler` は不使用 | Task 7報告§2（`a23c57c4`） |
| 3. トレイQuit (a)(b) 反復回帰10+10 | **達成**。TrayNormal 10/10、TrayBroken 10/10（計20 runすべて合格）。結果JSONLは `task7-out/task7-TrayNormal-results.jsonl` / `task7-TrayBroken-results.jsonl` | Task 7報告§3（`a23c57c4`） |
| 4. tray左クリック再表示のisolated-proof | **不要（決定により）**。入口条件11でhide-to-trayを採用しなかったため、復旧経路はtray左クリックの既定動作ではなくトレイQuitメニュー（表示＋フォーカス→`close()`→vetoの単一経路）である。**tray左クリック再表示は実証しておらず、本記録で主張しない**。crate既定 `show_window_on_click` の存在は1Aでソース確認した範囲の話であり、試行による証明はない | Task 7報告§2（統一設計）、本章入口条件11 |
| 5. OSシャットダウン確認とsave-on-change決定 | **確定（範囲を限定して記録）**。crateソース確認は1B完了記録Step 1で完了し、save-on-change採用を決定済み（同Step 2）。即時保存が実装済みのトリガーは、設定編集（Task 6）、Play増分（Task 4）、watchトグル（Task 6）の3系統であり、いずれも変更時にcoreの保存関数でディスクへ書く。**例外として、スキャン蓄積（`new-video-meta`）は保存しない**: シェルは発見要素をメモリ上のハブオブジェクトへ蓄積し、closeスナップショットへ保存せずミラーするのみである（`app.rs:246-250`「no save: core writes the .vha2 later」、`close_state.rs:135-137`「in the snapshot without saving」、core側も「the .vha2 on disk is only written later」`media.rs:1171-1173`）。したがって蓄積中のOSシャットダウンでは、未flushのスキャン結果はclose/flushまでディスクへ残らず、その損失はdebounce窓では有界化されない。Phase 2ではこの例外を受容する（ディスク上の `.vha2` は取り込み前の初期オブジェクトのままであり、蓄積結果は再スキャンで復旧可能）。スキャン蓄積へのdebounced-save導入はPhase 3候補として持越し、debounce窓の有界性は即時保存トリガー3系統にのみ適用する。faceインデックスは保存コスト実測が必要なため当面対象外のままである | 1B Step 1・2、Task 4（`9aeca3bc`）、Task 6（`5bf4a1df`）、`app.rs:236-250`、`close_state.rs:135-146`、`media.rs:1171-1173` |
| 6. 単一リゾルバの本番配置 | **達成**。単一入口リゾルバは1Bでcore `media_resolver` に配置され、canonical containment（junction escape拒否を含む）を満たす。second-hubセマンティクスはcoreテスト（`current_hub_media_resolves_only_under_current_hub` 等、1B）で固定済み。シェル側の消費はTask 3のプロトコル（`vha-media`、Range対応）とTask 4のホームで実施した | 1B、Task 3（`2e32aab9`）、Task 4（`9aeca3bc`） |
| 7. 保存箇所の寄せ先 | **達成**。3.4棚卸しの処置は1Bで完了（顔インデックスの `write_json_with_backup` 化、fsync追加、temp+rename化等。修正済みT2の限界を含む）。Phase 2ではTask 6のsave-on-changeがsettings/hubの保存契機を補完した（即時保存トリガーの範囲とスキャン蓄積の例外は入口条件5参照） | 1B完了記録、Task 6（`5bf4a1df`） |
| 8. 失敗注入テストのシーム | **達成**。T1–T5とコミット時点シームは1Bで固定済み（「バックアップ成功→本体置換失敗」の合成経路を含む） | 3.5節、1B完了記録 |
| 9. Tauri側の差分（許可の蓄積） | **設計どおりの差分として確定**。Tauriのasset-scope許可は蓄積され取り消されない一方、Dioxus側の単一リゾルバは「現在開いているハブのみをcanonical containmentで解決する」設計（`current_hub_media`）であり、この差分を前提とする | Task 3（`2e32aab9`） |
| 10. 非Windows動作の未検証 | **未検証のまま持越し**。macOS/Linuxのtray・起床・プロトコルURL形式は引き続き未検証。Phase 3で非Windowsを対象にする場合は個別検証が必要である | 1B完了記録、Phase 3申し送り |
| 11. ×の意味論の決定 | **決定済み: フォークによるclose-vetoを採用し、hide-to-trayは不採用**。×は「保存して終了」（保存失敗時はvetoで留まりエラー表示）であり、トレイQuitも同一の保存チェック経路を通る。hide-to-trayを受容しないため入口条件4のisolated-proofは不要となった | Task 1（`5ef9a5f7`、決定の根拠となるprototype 20/20）、Task 7（`a23c57c4`、本番配線） |

### Phase 2の達成範囲（コミット別）

- `5ef9a5f7` — vendored dioxus-desktop 0.7.10とclose-vetoフォークprototype
  （20/20）。vetoハンドラの `catch_unwind` 堅牢化（panic時もveto＋ハンドラ復元）は
  Task 7で実施した。
- `e6b8199d` — シェル骨格＋イベントブリッジ（coreハンドラへの接続、設定ロード）。
- `2e32aab9` — スキーム非依存リゾルバとメディアプロトコル（Range対応）。
- `9aeca3bc` — ハブを開く／ホームグリッド／詳細／Play（再生時の即時ハブ保存）。
- `6df68952`＋`be274489` — 新規ハブウィザードと取り込み（Tauriラッパーの複製、
  please-fix-hub-nameのルーティング、スキャン中要素の蓄積、キャンセル到達性）。
- `69204044` — ファイル/フォルダピッカーのasync化（cancel→openのpanic修正、Task 5b）。
- `5bf4a1df` — 設定画面とsave-on-change（マージ保存で未変更キーを保持、
  ロード失敗時は一切上書きしないガード）。
- `a23c57c4`＋`ee8ae265` — 終了経路の本番配線（vetoとトレイQuitの共有保存チェック、
  ハブ切替前のflush-before-switchと失敗時拒否）。

### フォーク維持義務（Phase 3への申し送り）

- Phase 2の終了経路は vendored dioxus-desktop 0.7.10へのフォークパッチ
  （`third_party/dioxus-desktop`、close-veto＋catch_unwind堅牢化）に依存する。
  Dioxusを版上げする場合は、イベント順序（CloseRequestedハンドラとフレームワーク
  処理の相互作用）、muda配線（`use_muda_event_handler` の単一OnceCell前提）、
  およびgate-regression手順の再実行（入口条件1・3の閾値）を必須の再確認とする。
- prototype由来の残骸は本番 `apps/vha-desktop/src` には残っていないことを
  Task 8で確認した（200msステータスwatcher、`save_marker`、Make dirty/Break/Fix
  ボタン、blocker生成はTask 7で撤去済み。残る「200」はHTTPステータス、
  「blocker」はテストフィクスチャ名のみ）。ステータス行自体は残置する。

### 残存リスク

- **AV残存（未再現）**: Task 5で観測された元のAVシグネチャ
  （muda `MenuTheme` borrowでの `0xc0000005`、オフセット `0x572754`）は、
  原因確定したpanic形式（同期ピッカーのモーダル再入、`RefCell already borrowed`）
  とは別マニフェステーションの可能性が残るため未確定である。panic形式は
  Task 5bで修正・検証済み（esc 5/5・confirm 4/4生存、正常終了code 0）。
  元のAVシグネチャは、5bの同形式9ジャーニー＋Task 7再確認の保管済みログ
  4ジャーニー（confirm 2・esc 2、いずれも `hex=0x00000000` のクリーン終了）
  では再現しなかった。なおTask 7報告は5ジャーニー（confirm 3・esc 2）と
  記すが保管済みログ `task7-out/task5b-av-recheck3.log` に含まれるのは
  4ジャーニーであり、本記録では保管済み証跡の4を保守的な数として扱う
  （同ログの `SUMMARY CRASHED` 表示はスクリプト側の分類アーティファクトで、
  AV再現の証拠ではない）。**AVが修正済みであることは主張しない**
  （「同形式Nジャーニーで未再現」の範囲まで）。
- **debounce窓とスキャン蓄積の例外**: 受容する残存損失は2系統に分けて記録する。
  (a) 即時保存トリガー（設定編集・Play増分・watchトグル。入口条件5参照）については、
  debounce窓内に未保存変更が残る損失を1Bの決定どおり受容する。
  (b) スキャン蓄積（`new-video-meta`）は保存なしでメモリ上＋closeスナップショットにのみ
  蓄積される例外であり（`app.rs:246-250`、`close_state.rs:135-146`）、
  OSシャットダウンによる未flush蓄積の損失はdebounce窓では有界化されず、
  close/flushまで持続する。Phase 2では、ディスク上の `.vha2` が取り込み前の
  初期オブジェクトのままで蓄積結果は再スキャンにより復旧可能であることを根拠に
  受容し、スキャン蓄積へのdebounced-save導入をPhase 3候補として持越す
  （入口条件5）。
- **load-failed時のfail-open分岐**（Task 7レビューで記録されたminor）:
  dirtyかつhubが無い分岐は現行の本番変異経路からは到達不能であり、
  実害は確認されていないが、fail-closed化は後続課題として残る。
- **ウィザード永続化のキー入力毎保存**（Task 6 minor）: ウィザードのフォーム
  変更はキー入力毎にtinyな設定ファイルへ保存される（`.bak` ローテーションを
  伴う）。MVPとして受容済みであり、スケール時の課題として残る。
- **非Windows未検証**（入口条件10のとおり持越し）。

### 後送り項目（Phase 3以降）

- ビュー: Full／Files／Details2相当のビュー、フォルダ合成表示、ソートUI。
- 編集機能: メタデータ編集、好みプレイヤーでのタイムスタンプseek、
  フィルムストリップ行のスクラブ。
- 設定編集の残り: face／photo／shortcuts設定の編集 UI、i18nの適用
  （言語コードの選択はTask 6で保存済みだが翻訳は未適用）、およびTask 6で
  Deferredとして記録したremote server設定・resetSettings・vhaFileHistory編集・
  残りのbuttonSettingsトグル群。

### Phase 3への入力条件（提案）

- **Persons／顔UIを仕様§7に従い最初に実装する**（Phase 2で後送りとした
  face設定編集UIを含む）。顔インデックス保存（1Bで `write_json_with_backup` 化済み）の
  コスト実測は、大きなハブでの顔走査を伴う作業の前に実施すること
  （3.4補足の申し送り）。
- hide-to-trayを将来再検討する場合は入口条件4のisolated-proofを実施すること
  （現行決定は入口条件11参照）。trayメニューの自動操作座標は本機固有の
  証跡であり、レイアウト変更時は再実測が必要である。
- cancel→openジャーニー周辺を変更する場合はAV残存（上記）の再確認を
  併せて実施し、AVが再現した場合はダンプ駆動の修正タスクをPhase 3完了前に置くこと。
- 非WindowsをPhase 3の対象に含める場合は、tray・プロトコルURL形式・
  close経路についてOS毎の検証を入口条件として追加すること。

### 最終検証（Task 8、2026-12-14実施）

- **通し確認（fresh run）**: `apps/vha-desktop/gate-regression/task8-e2e-smoke.ps1`
  を1回実施し、全ステップPASS（結果JSONLとスクリーンショットは
  `apps/vha-desktop/gate-regression/task8-out/`）。内容: 起動→spikeハブコピー
  （`dioxus-spike-hub`）を開きグリッド＋詳細を確認→ウィザードで新規ハブを
  作成（ソースは検証済み2本のmp4のみ、出力はfreshなtempディレクトリ）→
  取り込み完了しグリッド2件＋サムネイル2件→設定変更（ダークモード）が
  temp設定コピーへ永続化→クリーン終了（ディスク上の `.vha2` に2件が
  永続化済みを確認）→再起動して新規ハブをディスクから開き直しグリッド
  2件を再確認→保存先を壊して強制失敗close1回（3秒アイドルでも生存・
  可視・エラー文言表示を確認。入口条件1の20試行とは別に数える単発確認）
  →直して×で終了し再生増分が永続化。原本ハブSHA-256は前後とも
  `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`
  （spikeコピー・visual-check2原本の両方）、visual-check2の
  `portable/settings.json` も不変（実行はtempコピーに対してのみ）。
- **テスト**: `cargo test --workspace`（ルート）**61 passed / 0 failed /
  2 ignored**。ignoredは従来どおり
  `face_infer::tests::manual_probe_with_downloaded_sample` と
  `model_download::tests::download_light_pack_end_to_end`。
  `cargo test --manifest-path apps/vha-desktop/Cargo.toml`（desktop単独
  ワークスペース）**57 passed / 0 failed**。
- **ビルド**: `cargo build --manifest-path apps/vha-desktop/Cargo.toml` 成功。
  `cargo build --manifest-path src-tauri/Cargo.toml` 成功。
- **警告**: 既存の2件のみ（`crates/vha-core/src/face_infer.rs:352` の
  unused import `ort::ep::ExecutionProvider`、`crates/vha-core/src/sleep.rs:16` の
  dead_code variant `Child`/`None`）。新規警告なし。

## Phase 3 スライス1完了記録（スキャン蓄積のdebounced save、2026-12-14）

Phase 2完了記録の入口条件5で例外として受容した「スキャン蓄積
（`new-video-meta`）は保存せず、close/flushまでディスクに残らない」
状態を解消するスライスである。persons／顔UI（推奨順2）は本スライスの
範囲外として明示済みであり、本記録はスキャン保存のみを対象とする。

### 変更概要

- `262fe6b6`（`apps/vha-desktop/src/close_state.rs`）: スナップショットに
  世代カウンタ（`scan_generation` / `pending_scan_generation`）を追加し、
  `record_hub_mutation` の戻り値を `u64`（世代トークン）に変更した。
  `flush_pending_scan_save(snapshot, token) -> ScanSaveOutcome`
  （`Saved` / `Stale` / `NotDirty` / `Failed(String)`）を新設し、スナップショット
  ロックを保持したままcoreの `hub::save` で保存する。pendingは成功経路
  （debounced flush、ハブ切替前flush、close保存の両成功分岐）でのみクリアされ、
  ハブを開く際に世代を進めるため、切替前のトークンは再び一致しない
  （`Stale`）。保存失敗時は `dirty` とpendingを維持し、ダイアログは出さない。
- `30b217b4`（`apps/vha-desktop/src/app.rs`）: `SCAN_SAVE_DEBOUNCE`（2秒）を
  新設し、`new-video-meta` の蓄積成功ごとにトークン付きタイマーを起動する。
  蓄積が続く間は古いトークンが `Stale` となり、保存は最後の蓄積から約2秒
  の静寂後に1回だけ行われる（burstの合体）。失敗時のみステータス行へ
  `scan results not saved yet: {e}` を表示し、close/flush経路を権威のまま残す。

### 残存窓の有界化（入口条件5の例外の解消）

スキャン蓄積の未保存窓は、Phase 2の「close/flushまで無制限」から
「最後の蓄積からdebounce幅（2秒）」に有界化された。保存が失敗した
場合も `dirty`／pendingが維持されるため、未保存状態は握り潰されず、
次回のflush／closeで再試行される（権威は従来どおりclose/flush）。
faceインデックス保存、当面対象外の範囲、非Windows未検証はPhase 2記録の
まま不変である。

### 検証結果

- **ユニットテスト**（Task 1・2報告）: `cargo test --manifest-path
  apps/vha-desktop/Cargo.toml` 66 passed / 0 failed（新規4件を含む:
  debounce flushの永続化とクリア、stale tokenの無効、失敗時の
  dirty／pending維持、ハブ切替でのトークン無効化）、
  `cargo test --workspace` 61 passed / 0 failed / 2 ignored。
  警告は既存の2件のみで新規警告なし。
- **GUI検証（Task 3）**: `apps/vha-desktop/gate-regression/
  task9-scan-debounce.ps1` を実行し全ステップPASS（結果JSONLと
  スクリーンショットは `apps/vha-desktop/gate-regression/task9-out/`）。
  内容: 再ビルドした `vha-desktop.exe` でウィザード新規ハブを作成
  （ソースは検証済みコピー2本のみ `dioxus-spike-videos`、出力は
  freshなtempディレクトリ。`Downloads\aniota` 自体へのスキャン・
  書込みは一切なし）→取り込み完了（グリッド2件、サムネイル2件）→
  **×を押さず・追加の変異操作（Play／設定変更）も行わずに5秒待機**
  （実測5.01秒。アプリのdebounce 2秒と要件の3秒を上回る）→
  **アプリ生存中（生存＋可視を確認）にディスク上の `.vha2` を読み
  images=2件が永続化済みであることを確認**（`inputDirs` は
  `dioxus-spike-videos` のみ）→クリーンに×終了（exit code 0、
  ディスク上も2件）→再起動して新規ハブをディスクから開き直し
  グリッド2件を確認→クリーン終了。
  初回実行は自動化側でフォルダ選択ダイアログの出現を待たずに
  キーを送る `dialog-stuck` で失敗したため、スクリプトに
  ダイアログ出現待ち＋前面化を追加して再実行しPASSした
  （アプリ側の失敗ではない。初回・再実行の両レコードは
  `task9-out/` のJSONLに残す）。
- **原本の保護**: 検証前後とも原本ハブSHA-256は
  `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`
  と一致し、原本の `portable/settings.json` も不変だった
  （実行はtemp設定コピーに対してのみ）。なお本実行環境には
  `C:\Users\match\Downloads\visual-check2\gerrardon.vha2` が存在せず
  （`Test-Path` でFalse）、Task 8と同様に
  `%TEMP%\opencode\visual-check2\gerrardon.vha2` を原本として
  使用した（スクリプトはDownloads側が存在すればそちらを優先し、
  実際に使用したパスをJSONLに記録する）。

## Phase 3 スライス2完了記録（Persons／顔UI、2026-12-14）

Phase 2完了記録で後送りとしたpersons／顔UI（サイドバー＋人物
フィルター、Persons画面、検出顔ビューア、顔設定＋モデルダウン
ロード）をDioxusデスクトップへ移植したスライスである。コアの
ハンドラ／ペイロード／保存形式は変更していない（Task 1–6の
コミット: `1c871b8e` メディアプロトコルへのfacecrops／
facealigned追加、`86b51f88` 5チャネルの配線とview-model、
`256a19af` サイドバーとHome人物フィルター、`be1b70b9`
Persons画面（rename／hide／groups／split／move／merge）、
`a5702fa5` 検出顔ビューア（pin／exclude／restore）、
`9d9dba6e` 設定画面の顔セクション＋モデルダウンロード）。

### GUI検証（Task 7）

- **スクリプト**: `apps/vha-desktop/gate-regression/
  task10-persons.ps1`（再ビルドした `vha-desktop.exe` に対して
  実行。証跡JSONL＋スクリーンショット＋UIAダンプは
  `apps/vha-desktop/gate-regression/task10-out/`、secretは
  コミット対象外）。確定runは全ステップPASS（`pass=true /
  corePass=true`、task4・optionalもPASS）。
- **フィクスチャの扱い**: `%TEMP%\opencode\visual-check2` の
  freshなtempコピーに対してのみ実行。コピーの `.vha2` は
  起動前にコピー上でのみ書き換え、`inputDirs` を
  `C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos`
  の1件のみにし（起動前に再読して文字列をassert）、
  `faceSettings.modelPack` をコピーのindex `modelId`
  `buffalo_l-r50` に対応する `quality`（`crates/vha-core/src/
  face.rs` の `pack_info` 対応表）へ揃えた。アプリはfreshな
  temp設定コピーに対して `PORTABLE_EXECUTABLE_DIR` で起動。
  `Downloads\aniota` を指すハブは一度も開いていない。
- **コアジャーニー（各ステップでコピーの `faces/index.json` /
  `.vha2` をディスクから再読して検証）**: ハブを開くとサイド
  バーに2人物（`Person 4`＝p000004／`Person 1`＝p000001、代表
  クロップ付き）が表示→サイドバー行クリックでグリッドが
  `0..0 of 0` へ狭まり、ツールバーのクリアチップ
  （`人物フィルターをクリア: Person 4 ✕`）が表示され、クリックで
  `0..1 of 1` へ復帰→Persons画面に2カード（`1 videos · 11 faces` /
  `1 videos · 10 faces`）→p000001のrename（`Task10 Renamed` が
  indexへ永続化）→hide→unhide（`hidden` の遷移が両方向とも
  永続化）→検出顔ビューア（p000001=10顔＋p000004=11顔＝計21顔）
  →素クリックで代表顔pin（p000004の
  `representativeFaceId` が `gerrardon001-0001` へ永続化）→
  2顔のbulk exclude→bulk restore（pinで選択済みの
  `gerrardon001-0001` にCtrl+クリックで `gerrardon001-0004` を
  追加して `Selected: 2` とし、`Mark false detection (2)` で
  両顔が `excludedFaces` へ入ることをディスクで確認。restoreも
  Ctrl+クリックで2顔を選択し直し、両顔が戻ることをディスクで
  確認。なお初回の確定runにはスクリプトのoracle誤りがあった
  （選択1件の状態でCtrl追加後に `Selected: 1` を待ったため、
  正しい `Selected: 2` を棄却して素クリックへフォールバックし、
  ディスク実証は単顔だった）。fix roundでoracleを修正して
  再runし、bulkを検証した。アプリ側の欠陥なし。カード側の
  Ctrl／Metaクリックは下記のとおりPASSした）→p000004のグループ#2（8顔）を新人物
  p000005へsplit（11顔の真部分集合として永続化）→別グループを
  未割当へmove（2顔）→未割当パネルからp000004へ戻す（両方
  永続化）→最後に破壊的操作としてp000005をp000001へmerge
  （生存者はp000001、18顔。p000004は3顔のまま）。
- **Task 4ランタイムゲート**: Ctrl+クリックでカードのmerge
  選択がトグルされ（画面遷移なし、`Merge (1)` 表示）**PASS**。
  Meta（Winキー）+クリックも同様に選択トグルされ**PASS**
  （Dioxus 0.7.10の修飾子配線は実機で動作した）。ヘッダーの
  Merge peopleトグル＋カード上チェックボックス経由のmerge選択
  も**PASS**（二重トグルで選択が入る／戻ることも確認）。
  ペイロード変更時のarmリセットも**PASS**（merge選択2件→
  `Confirm merge` までarm→人物hideでindex更新→arm＋選択が
  クリアされ `Merge (0)` に戻り、ディスク上のmergeは未実行
  （人物数3→3不変））。Persons画面でのEsc→Homeも**PASS**
  （Backボタン経路も併存）。
- **設定**: 実行中に顔 `enabled` をトグルし、コピー `.vha2` の
  `faceSettings.enabled` へ永続化されることを確認（true→
  false→true）。`showPersonsSidebar` のoff→onもtemp設定コピー
  へ永続化され、サイドバーが戻ることを確認。
- **ハブ切替**: 人物フィルターが有効な状態で第2のfreshコピー
  へ切り替え、サイドバーが新ハブの2人物（`Person 1` /
  `Person 4`）のみを表示し、旧名（`Task10 Renamed`）もクリア
  チップも残らないことを確認。最後にクリーン×終了。
- **任意ステップ（ライトパックのダウンロード＋Scan now）**:
  設定UIでmodel packをlightへ変更（コピー `.vha2` へ永続化）
  し、`Download models` から実ダウンロードを実行。実機の
  `%APPDATA%\Video Hub App 3\face-models\light\` へ
  `det_500m.onnx`（2,524,817 B）と `w600k_mbf.onnx`
  （13,616,099 B）が到着した。その後、別freshコピー（コピー側
  の `faces/` のみ除去したfresh-scan用）×lightパック＋enabledで
  `Scan faces now` を実行し、indexが `modelId=buffalo_sc-mbf`・
  3人物・11顔で生成されることを確認した（確定runでは「既に
  ダウンロード済み」としてダウンロードをスキップし、Scanを
  再度PASSで確認）。ネットワークは正常に動作した。
- **自動化側の反復**: 確定runまでの各runの失敗はすべて
  スクリプト側の要因だった（PS変数の大文字小文字衝突、ビュー
  ア顔ボタンの画面下端配置に対するInvoke化、除外顔ボタンの
  名前変化（`False detection …`）への追随、ネイティブ
  `<select>` 選択の複数ストラテジ化、renameのEnter／blur
  リトライ、修飾子クリックの対象をrename用name-divからカード
  画像へ変更）。アプリ側の欠陥は確定runでは検出されなかった。
  全runのJSONLは `task10-out/` に残置する。

### テスト／ビルド

- `cargo test --manifest-path apps/vha-desktop/Cargo.toml`:
  **96 passed / 0 failed**。
- `cargo test --workspace`（ルート）: **65 passed / 0 failed /
  2 ignored**。
- `cargo build --manifest-path apps/vha-desktop/Cargo.toml` 成功。
  警告は既存の2件のみ（`ort::ep::ExecutionProvider` のunused
  import、`sleep.rs` のdead_code variant）で新規なし。

### 残存・後送り

- **カードのホバー時クロップ循環は未実装**（仕様のsub-choice
  どおり後送り。カードは固定代表クロップ表示）。
- 顔インデックス保存コストの本番規模での実測は未実施
  （フィクスチャは4.4KBで自明に安価。大きなハブの指定が前提）。
- i18n適用、非Windows動作は従来どおり未検証。
- ビューア内Ctrl多重選択: 初回確定runでの失敗記録はスクリプト
  のoracle誤りによるもので、修正後再runでbulk exclude／
  bulk restore（各2顔）をディスクまで検証済み。アプリ側の
  欠陥なし。

### 原本の保護

検証前後とも原本ハブSHA-256は
`2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`
と一致し、原本の `portable/settings.json` も不変だった
（SHA-256 `49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F`）。
本実行環境には `C:\Users\match\Downloads\visual-check2\
gerrardon.vha2` は存在せず（`Test-Path` でFalse）、スライス1
と同様に `%TEMP%\opencode\visual-check2\gerrardon.vha2` を
原本（保護対象）として使用した（スクリプトはDownloads側が
存在すればそちらを優先し、使用したパスとSHAをJSONLへ記録
する）。

## Phase 3 スライス3完了記録（タグエディタ、2026-12-14）

タグの表示・手動タグ付け＋色付け（詳細ペイン）、チップクリック
によるフィルター（union/intersection/exclusion）、バッチモード、
タグ関連のSettingsトグルをDioxusデスクトップへ移植した
スライスである（本記録はTask 5のGUI検証＋記録）。

### GUI検証（Task 5）

- **スクリプト**: `apps/vha-desktop/gate-regression/
  task11-tags.ps1`（再ビルドした `vha-desktop.exe` に対して
  実行。証跡JSONL＋スクリーンショット＋UIAダンプは
  `apps/vha-desktop/gate-regression/task11-out/`、secretは
  コミット対象外）。確定runはコアジャーニー全ステップPASS
  （`pass=true / corePass=true / guardOk=true`）。
- **フィクスチャの扱い**: `%TEMP%\opencode\visual-check2` の
  freshなtempコピーに対してのみ実行。コピーの `.vha2` は
  起動前にコピー上でのみ書き換え、`inputDirs` を
  `C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos`
  の1件のみにし（起動前に再読して文字列をassert）、アプリは
  freshなtemp設定コピーに対して `PORTABLE_EXECUTABLE_DIR` で
  起動。2件ハブは指定コピー2本のみからウィザードでfreshな
  temp出力へ新規作成した。`Downloads\aniota` を指すハブは
  一度も開いていない（guarded原本はTEMP側コピー。Downloads側
  `visual-check2` は本環境に存在しない）。
- **コアジャーニー（各ステップでコピー `.vha2` / 設定コピーを
  ディスクから再読して検証）**: 詳細ペインで手動タグ
  `task11test` を追加（画像hash `c28571fe…58a1` の `tags` へ
  永続化）→色ピッカーで `#FFADAD` を設定（ディスク `tagColors`
  へ永続化）→Reset（キーが消える）→チップShift+クリックで
  除外が自動有効化され（設定コピー `tagExclusion.toggled=true`
  へ永続化）、グリッドが0件→除外をクリアして復帰→素クリックで
  intersectionが自動有効化され（`tagIntersection=true`）、
  グリッド1件→Settingsで `tagIntersection` をOFFにすると
  設定され（永続化）、そのセットがクリアされる（トークン消失）
  →`tagUnion` をON→union入力に `nomatchtag` を入力してEnter
  （グリッド0件）→Backspaceでポップして復帰→Settingsで
  `manualTags` をOFF（詳細ペインの手動チップ／編集入力が消える）→
  ONで復帰→クリーン×終了後もディスク上に `task11test` が残り、
  再度開いてもチップが見えることを確認。バッチ: 2件ハブで
  バッチモードON→両タイル選択（`2 selected`）→詳細入力から
  `batchtag` を追加（ディスクで両画像hashが持つことを確認）→
  `batchtag` チップのAlt+クリックで両方から除去（ディスクで
  確認）。
- **ランタイムゲート（レビュー指摘分。最終runの結果）**:
  (a) 右クリックで色ピッカーが開き、チップの `onclick` は
  発火しない（intersection の自動有効化なし、余分なトークン
  なし）**PASS**。(b) Shift+クリック／Alt+クリックの修飾子は
  実際に届き、除外追加／バッチ除去が動作した **PASS**。
  (c) ピッカーのEscで閉じる **PASS**（ただし中間runで一度
  不発火があり、フォーカス再取得付きの再試行を入れた。最終runは
  1回目で成功）。(d) union入力のBackspaceポップ自体は成功
  したが、Enter後にUIAのキーボードフォーカス要素は入力では
  なくPaneであり「フォーカス保持」は満たさなかった
  **FAIL**（ポップは再フォーカスなしで成功したため、DOM側の
  フォーカスは残っていた可能性が高い。UIA上の観測としては
  FAILとして記録する）。(e) チップの自動有効化がSettingsの
  トグル状態（On）に反映される **PASS**。(f) IME: UIA
  ValuePatternで日本語タグ `テストタグ` をunion入力へ入れ
  Enterでトークン化でき、グリッドが0件になった **PASS**
  （ValuePattern経由のため合成入力そのものの検証ではない。
  composition guard不在の既知の軽微な問題はそのまま）。
- **チップの「色」ボタンの扱い**: (a)がPASSしたため、右クリック
  が正規の入口としてクリーンに動作する。したがってチップ内の
  `色` ボタンは冗長であり、**削除を推奨**する（本タスクでは
  コードを変更せず記録のみ。削除はフォローアップのコード変更
  で行う）。
- **自動化側の反復**: 確定runまでの失敗はすべてスクリプト側の
  要因だった（既定ウィンドウサイズで詳細入力が折り目以下に
  ありクリックが背後のウィンドウへ行った→可視確認後に最大化、
  高速SendKeysで1文字落ちた→低速入力＋ValuePattern検証、
  タイル画像がUIAツリーから間欠的に欠落→タイトルテキストへの
  フォールバックとタイトル名指定、Settings往復でHomeViewが
  再マウントされ選択が消える→再選択、インデックス指定の
  タイルクリックがスクロール後にずれ→タイトル名指定）。
  アプリ側の欠陥として残ったのはゲート(d)のフォーカス保持
  のみで、機能（ポップ）は動作した。全runのJSONLは
  `task11-out/` に残置する。

### テスト／ビルド

- `cargo build --manifest-path apps/vha-desktop/Cargo.toml`
  成功（Task 5で再ビルドしてから検証。警告は既存の2件のみ）。

### 原本の保護

検証前後とも原本ハブSHA-256は
`2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`
と一致し、原本の `portable/settings.json` も不変だった
（SHA-256 `49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F`）。
本実行環境には `C:\Users\match\Downloads\visual-check2\
gerrardon.vha2` は存在せず（`Test-Path` でFalse）、スライス1・2
と同様に `%TEMP%\opencode\visual-check2\gerrardon.vha2` を
原本（保護対象）として使用した（スクリプトはDownloads側が
存在すればそちらを優先し、使用したパスとSHAをJSONLへ記録
する）。

## Phase 3 スライス4完了記録（Statistics 画面、2026-12-14）

統計画面（ソースフォルダ一覧、一般／抽出設定／動画の長さ／
ファイルサイズの表）をDioxusデスクトップへ移植したスライスで
ある（本記録はTask 2のGUI検証＋記録）。

### GUI検証（Task 2）

- **スクリプト**: `apps/vha-desktop/gate-regression/
  task12-statistics.ps1`（再ビルドした `vha-desktop.exe` に
  対して実行。ビルド時の空き容量は約44.6GB。証跡JSONL＋
  スクリーンショット＋UIAダンプは
  `apps/vha-desktop/gate-regression/task12-out/`、secretのため
  コミット対象外）。確定runは `pass=true / corePass=true /
  guardOk=true`（ただし下記のフォルダ数ゲート1件がFAIL）。
- **フィクスチャの扱い**: `%TEMP%\opencode\visual-check2` の
  freshなtempコピーに対してのみ実行。コピーの `.vha2` は
  起動前にコピー上でのみ書き換え、`inputDirs` を
  `C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos`
  の1件のみにし（起動前に再読して文字列をassert）、アプリは
  freshなtemp設定コピーに対して `PORTABLE_EXECUTABLE_DIR` で
  起動。2件ハブは指定コピー2本のみからウィザードでfreshな
  temp出力へ新規作成した。`Downloads\aniota` を指すハブは
  一度も開いていない（guarded原本はTEMP側コピー。Downloads側
  `visual-check2` は本環境に存在しない）。
- **期待値の算出**: 期待値はハードコードせず、スクリプトが各
  コピーのディスク上の `.vha2`（`durations`、`fileSizes`、
  `numOfFolders`、`screenshotSettings`）から `statistics.rs`
  と同じ丸め規則（長さはfolderフォーマッタ、サイズはWindows
  MBフォーマッタ、平均は半分切り上げ丸め）でその都度計算した。
  各行はUIAの1スナップショット内でラベルセルと値セルが同一行に
  並ぶペアとして主張（count）し、見出し・ソースフォルダパス・
  監視マーカーの有無、クリップ行の出し分けも検証した。
- **コピー1（1件）**: 統計ナビ（`統計`）から画面を開き、一般
  （フォルダ数1／ファイル数1）、抽出設定（`288px`、
  fixedのため `5 per video`、`clipSnippets=0` のため
  `do not extract` でクリップサイズ／長さ行は非表示）、
  長さ（最短／最長／合計／平均がすべて単一値 `3 min`）、
  サイズ（すべて `50 MB`）がスクリプト計算値と一致した。
  スクリーンショット `task12-01-copy1-statistics.png` に
  表が実際に描画されていることを確認した（新規の
  `table > tr` rsx パターンの描画ゲートはPASS）。
- **2件ハブ（ウィザード作成）**: ディスク上の `.vha2` から
  計算した期待値は、長さ 最小180秒／最大411秒／合計591秒／
  平均296秒（表示 `3 min`／`6 min`／`9 min`／`4 min`）、
  サイズ 最小51291272／最大52518988／合計103810260／
  平均51905130（表示 `49 MB`／`50 MB`／`99 MB`／`50 MB`）、
  抽出設定は `288px`／`10 per video`／`do not extract`
  （クリップ行なし）であり、これらはすべて画面と一致した。
- **欠陥1件（フォルダ数、ウィザード作成直後）**: ウィザード
  作成直後の統計画面では「フォルダ数」が **0** と表示された
  （スクリプト期待値＝ディスク値 `1`。スクリーンショット
  `task12-05-hub2-statistics.png`）。原因は、ウィザードの
  テンプレートオブジェクトが `numOfFolders: 0`
  （`crates/vha-core/src/handlers.rs` の `final_object`）の
  ままシェルのインメモリハブとなり、ディスクへの保存時には
  `hub::prepare_for_save` が再計算して1を書き込む一方、
  `statistics.rs` が保存済みフィールドを優先するため0が
  表示される、という不整合である。クローズしてハブを
  ディスクから開き直した再起動レグでは **1** と正しく表示
  され（スクリーンショット `task12-06-hub2-reopen-statistics.png`）、
  全行が一致した。本タスクではアプリのコードは変更せず、
  ゲート `hub2-folders-after-wizard` をFAILとして記録する
  （Angularパリティ追記：ウィザード直後のフォルダ数0はAngularと
  一致する。Angularは `home.component.ts:783` で
  `appState.numOfFolders` を `finalObject` から初期化し、
  インポート蓄積中にインメモリ更新しないため、再オープンまで
  0を表示し、`statistics.rs` が仕様どおり保存済みハブ
  フィールドを優先するのは意図的であり、本スライスでの
  コード修正は行わない。変更する場合はバグ修正ではなく
  パリティ判断に属する）。
- **自動化側の反復**: 中間runの失敗はスクリプト側の要因
  だった（`動画フォルダの場所:` 見出しの構築で末尾コロンが
  落ちていた、診断用観測値の取得が誤った要素を拾っていた）。
  アプリ側の残存問題は上記のフォルダ数1件のみである。
  全runのJSONLは `task12-out/` に残置する。

### テスト／ビルド

- `cargo build --manifest-path apps/vha-desktop/Cargo.toml`
  成功（Task 2で再ビルドしてから検証。警告は既存の2件のみ）。

### 原本の保護

検証前後とも原本ハブSHA-256は
`2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`
と一致し、原本の `portable/settings.json` も不変だった
（SHA-256 `49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F`）。
本実行環境には `C:\Users\match\Downloads\visual-check2\
gerrardon.vha2` は存在せず（`Test-Path` でFalse）、スライス1〜3
と同様に `%TEMP%\opencode\visual-check2\gerrardon.vha2` を
原本（保護対象）として使用した（スクリプトはDownloads側が
存在すればそちらを優先し、使用したパスとSHAをJSONLへ記録
する）。

## Phase 3 スライス5（写真ビューア、2026-12-14）

本章は写真ビューア（`kind:"photo"` 要素のグリッド表示・ライトボックス・
設定トグル）のGUI検証結果である。検証スクリプトは
`apps/vha-desktop/gate-regression/task13-photo-viewer.ps1` で、フレームから
生成した静止画2枚と動画2本を新規ハブへ取り込む旅程を、使い捨てコピー上で
実行する。最終runは `pass=true / corePass=true / guardOk=true` で全ゲート
PASSだった（証跡JSONL・スクリーンショット・UIAダンプは
`apps/vha-desktop/gate-regression/task13-out/` に未コミットで残置）。

### 静止画の生成と原本フォルダの保護

- 静止画は指定コピー（`dioxus-spike-videos` 内の Jeremy Zucker
  comethru のコピー）から `ffmpeg -y -ss 5 -i <copy> -frames:v 1
  photo-test.jpg`（および2枚目検証用に `-ss 12` で `photo-test2.jpg`）を
  別のfreshなtempソースフォルダへ生成した。`dioxus-spike-videos` 自体へは
  一切書き込まず、生成前・生成直後・最終確認の3時点でフォルダ一覧を検証し
  （mp4ちょうど2件・jpg 0件を維持）、指定コピーmp4自体のSHA-256
  `DC12F600298057F0991E2990D2BCC83A1F164010FB753F58050060D7884F7F1B`
  も生成前後で不変だったことをassertした。動画2本はtempソースフォルダへ
  コピーしてからウィザードで取り込んだ（単一ソースのウィザード仕様のため）。

### 写真の取り込み経路（UIのみ。手作業シードは使わなかった）

- ウィザード作成ハブには `photoSettings` が無く、core既定の
  `enabled=false` により、初回取り込みでは写真2枚は取り込まれず動画2本のみ
  が入ること（ディスク `.vha2` で確認）をゲートとして記録した。
- 次に設定画面の「写真を取り込む」チェックボックスをUIでONにし、コピー
  `.vha2` の `photoSettings.enabled=true` がディスクへ保存されることを確認した。
- その後、設定画面の既存フローである監視開始（`start_watching_folder`）で
  ソースの再スキャンを起動し、写真2枚が `kind:"photo"` 要素として
  preview/thumbnail/filmstrip資産付きで取り込まれることをディスクで確認した。
  ゲート `ui-photo-entry-rescan` がPASSしたため、手作業シードへのフォール
  バック（コピー内要素のクローン＋ffmpeg資産生成。スクリプトには明示ラベル
  付きで実装済み）は使用していない。なお、この監視開始（watch-toggle）に
  よる再スキャンの結果、コピーハブは `inputDirs[0].watch=true` の状態で
  終わる（設計どおりの挙動であり、tempコピーは破棄される）。

### 画面上の検証（全てPASS）

- グリッド：動画2件＋写真2件のタイルがサムネイル付きで描画される
  （スクリーンショット `task13-05-grid4-photos.png`）。
- 詳細ペイン：写真選択時は長さ行が無く `0:00` を含む要素がUIAに0件である
  こと、動画選択時の対照として長さ `3:00 (180.0 秒)` が表示されることを確認した。
- Clipsモードhover：写真タイルへのhoverではポスター画像のみが保たれ
  （UIAタイル画像数が4のまま［最終run [4,4,4］、`.mp4` 名の要素や
  エラー表示なし）、動画タイルの対照では `<img>` が `<video>` へ交換される
  （タイル画像数4→3［最終run [3,3,3］）ことを確認した。壊れた動画は
  描画されないという結論は、このUIA画像数の対照（写真は4のまま保たれ、
  動画は `<img>`→`<video>` 交換で4→3へ下がる）によって裏付けられる。
  タイル領域のピクセル差分0%は補助的な証拠であり、`clipSnippets=0` のため
  ポスター画像がどちらの分岐でも表示される点では判別的ではない。
- ライトボックス：詳細ペインの「写真を表示」ボタンで開き、位置 `1 / 2`・
  ファイル名 `photo-test.jpg`・寸法 `1920 × 1080` が表示される。画像クリックで
  ズームが切り替わり（要素矩形1251×704→2401×1351、スクリーンショット差分
  94.7%）、次／前ボタンと左右キーで2枚間を循環し、Esc・背景クリック・
  タイルのダブルクリック開閉も確認した（写真2枚での循環検証のため位置は
  `1 / 1` ではなく `1 / 2`・`2 / 2` である）。
- 閲覧後のディスク状態：写真要素の `timesPlayed`/`lastPlayed` は表示後も
  0のままで（動画プレイヤーは起動しない）、設定トグルの永続化も含め
  コピー `.vha2` を再読して確認した。ディスクからハブを開き直す再起動レグでも
  グリッド・詳細・ライトボックスが同じく動作した。両起動ともクリーンな
  ×終了だった。
- 自動化側の反復：中間run3件はスクリプト側要因だった（UIAが描画済みタイル
  画像を一時的に欠落させる既知の癖へのスロット補完、タイトル指定への
  切り替えで解消した対象ずれ、再起動レグでのEscフォーカス）。アプリ側の
  FAILゲートは無く、最終runが全PASSである（全runのJSONLは `task13-out/` に残置）。

### テスト／ビルド

- `cargo build --manifest-path apps/vha-desktop/Cargo.toml`
  成功（Task 3で再ビルドしてから検証。警告は既存の2件のみ。空き容量は約44GB）。

### 原本の保護

検証前後とも原本ハブSHA-256は
`2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`
と一致し、原本の `portable/settings.json` も不変だった
（SHA-256 `49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F`）。
本実行環境には `C:\Users\match\Downloads\visual-check2\
gerrardon.vha2` は存在せず（`Test-Path` でFalse）、スライス1〜4
と同様に `%TEMP%\opencode\visual-check2\gerrardon.vha2` を
原本（保護対象）として使用した（スクリプトはDownloads側が
存在すればそちらを優先し、使用したパスとSHAをJSONLへ記録
する）。

## Phase 3 スライス6（ショートカット、2026-12-14）

本章はグローバルショートカット配信（`app.rs` のroot dispatcher）と
設定画面ショートカットエディタ（`settings.rs` のcapture）のGUI検証結果である。
検証スクリプトは `apps/vha-desktop/gate-regression/task14-shortcuts.ps1`。
フィクスチャハブコピー2個（原本 `.vha2`＋資産をコピーし、コピーの
`inputDirs` のみ指定の `dioxus-spike-videos` へ書き換えて起動前にassert）と、
原本 `settings.json` から作ったfreshなportable設定コピー
（`PORTABLE_EXECUTABLE_DIR`）上で、1起動の旅程（途中で2個目のコピーハブを
開くP6を含む）を実行した。最終run（3run目、JSONL最終行）は
`pass=false / corePass=false / guardOk=true`。コア旅程のレグの大半はPASSしたが、
Ctrl+Oで設定画面から戻るレグが全runでFAILした（P1参照）ためコアもFAILと記録する。
アプリ側のFAILを発見したため、本タスクではアプリコードを修正していない
（修正は後続のfix wave）。
証跡JSONL・スクリーンショット・UIAダンプは
`apps/vha-desktop/gate-regression/task14-out/` に未コミットで残置する。
実行は3回のフルrun＋1回のミニプローブ（ビュー切替の対照）からなる。
1〜2run目はスクリプト側の検出器バグ（後述）でビュー系ゲートが誤判定だったため、
検出器を修正して3run目を最終runとした（全runのJSONLを残置）。

### コア旅程の結果（最終run＋ミニプローブ対照）

- ビュー切替 Ctrl+2→Ctrl+1：**PASS（ただし注記あり）**。判別器はビュー
  ボタンの太字（bold比）である。タイル画像幅は判別器として無効だった
  （フィルムストリップモードでもタイル画像は約288pxでサムネイルの約290pxと
  ほぼ同じ［ボタンクリック対照で確認］ため、幅による判定は棄却した）。
  Ctrl+2は、検索欄へのマウスクリックフォーカスから発火し、フィルムボタンの
  bold比が0.1207→0.1675へ上昇してモードが切り替わったことを確認した
  （最終runおよびミニプローブのスクリーンショット）。Ctrl+1での復帰は
  ミニプローブで確認したが、最終runの1インスタンスでは切り替わらなかった
  （bold比がピクセル同一のまま不変）。数字コードの配信の揺らぎとして
  P2に併せて記録する。なお最終runのJSONLの `view-switch` ゲートは
  タイル幅条件を含む緩い判定でPASSと出力されているが、上記の太字証跡と
  ミニプローブ対照をもってPASSとする（判定ロジックの不備をここに明記する）。
- Ctrl+Dのダークモード：**PASS**。設定コピーの `buttonSettings.darkMode.toggled` が
  False→Trueへ永続化された（ディスク再読）。
- Ctrl+Oの設定開閉：開く方は**PASS**（検索欄フォーカスからCtrl+Oで設定画面が
  開く）。戻る方は**FAIL**（P1参照。クリックなしのCtrl+Oで戻れず、フォールバックの
  Persons→Back to Homeで復帰した）。
- 検索クエリとCtrl+0：**PASS**。クエリ `zzzqqq` でグリッドが `0..0 of 0` になり、
  Ctrl+0で値が空に戻りグリッドが `0..1 of 1` へ復帰した（ズーム倍率の変化なし）。
- エディタでの再バインド：**PASS**。`darkMode` チップをクリックして `e` を押すと、
  設定コピーの `shortcuts` に即座に `e→darkMode` が入り `d` エントリが消えた
  （25件中1件移動、他は保持）。
- Ctrl+E発火／Ctrl+D inert：**PASS**。再バインド後、Ctrl+Eでダークが反転し、
  Ctrl+Dでは反転しなかった。
- `q` 再バインド拒否：**PASS**。チップをarmedして `q` を押しても
  `e→darkMode`・`q→quit` が不変だった。
- 同一キー（`e`）での削除：**PASS**。チップをarmedして `e` を押すと
  `darkMode` のバインディングが完全に消えた（24件）。
- Ctrl+W（最後に実行）：**PASS**。veto経路で終了（exitCode 0、25秒以内）。
  終了後の設定コピーには完全な `shortcuts` オブジェクト（24件、
  `q`/`w→quit` と `0→clearAllFilters` を含み、`darkMode` は無い）が残った。

### プローブ P1〜P6（Task 2/3レビューからの必須プローブ）

- **P1 フォーカス保持：FAIL**。検索欄にフォーカスした状態からCtrl+Oで設定画面は
  開くが、その後クリックせずにCtrl+Dを押してもダークは反転せず、Ctrl+Oでも
  戻れなかった（全runで再現）。画面切替後にフォーカスがPane/Documentへ落ちて
  root handlerへ届かないことをUIAダンプで確認した（Task 2レビュー懸念#1の
  実証）。スクリーンショット `task14-06/07/08` 参照。
- **P2 prevent_default／WebView2アクセラレータ：FAIL（一部PASS）**。
  ズーム副作用は無かった：Ctrl+0〜7の系列を通じて検索欄の幅が544pxで安定し、
  Ctrl+0のクリアも正常だった。一方、数字コードのアクション発火は不揃いだった：
  Ctrl+2／Ctrl+1の太字切り替わりは観測したが（上記）、最終runのCtrl+1の
  1インスタンスでは切り替わらず、**Ctrl+7（クリップ表示）は3runすべてで
  発火が観測できなかった**（太字が切り替わらなかった）。Ctrl+3〜6は
  dispatcher上no-op腕であるため不発でも設計どおり。なお最終run JSONLの
  `p2-prevent-default` ゲートは `ctrl7Ok` を判定条件に含めずPASSと出力して
  いるが、本章ではCtrl+7未発火をもってP2をFAILと訂正する。
- **P3 capture漏れ：FAIL**。`toggleSettings` チップをarmed（青ハイライト確認）
  してCtrl+Dを押すと、キャプチャ側でbindされず（ディスクを300ms間隔で10回
  監視しても `d→toggleSettings` は一度も現れなかった）、ダークモードが反転し、
  チップはarmedのままだった（スクリーンショット `task14-13`）。単独文字キー
  （`e`/`q`/`d`）ではキャプチャが正しくbind／拒否されるのに対し、
  Ctrl修飾のキーだけroot dispatcherが処理してしまう。機構
  （section handler未到達か、`stop_propagation` 無効＋陳腐化上書きか）は
  本プローブでは分離できていない。
- **P4 Space／Enter：FAIL-space／FAIL-enter（予測バグ再現）**。
  `darkMode` チップをarmedしてSpace（およびEnter）を押してもキャプチャは
  終了せず、ハイライト（青）がarmed時と同じ強さ（B−R=156）のまま残り、
  続けて押した文字キー `e` が実際にbindした（`d→e` へ移動）。すなわち
  Space／Enterではcaptureが終わらない。対照としてEscでのdisarmも
  同様に失敗した（ハイライトが残存）ため、機構（ボタン活性化による
  再armか、非文字キーでhandlerへ届かないか）は分離できていないが、
  「Space／Enterでcaptureが終わらない」機能的事実は確認した。
  修正（`prevent_default` 等）は後続のfix waveに委ねる。
- **P5 フォーカス脱出：FAIL（文字は黙って失われる）**。
  `darkMode` チップをarmedした後、非フォーカス要素である見出し
  「キーボードショートカット」をクリックして `e` を押したが、ディスクは
  不変（`darkMode` は `d` のまま）で、capture handlerに届かなかった。
- **P6 ハブを開く際のクエリ保持：INFO-PERSISTS（情報提供）**。
  クエリ `zzzqqq` を設定してグリッドを0件にした状態で、ヘッダー経路から
  2個目のフィクスチャハブコピーを開くと、検索値がそのまま残り
  グリッドも `0..0 of 0` のままだった（App所有のSignalにリフトされたため、
  ハブ切替でもクエリは保持される）。

### テスト／ビルド

- `cargo build --manifest-path apps/vha-desktop/Cargo.toml`
  成功（検証前に再ビルド。警告は既存の2件のみ。空き容量は約44GB）。

### 原本の保護

検証前後とも原本ハブSHA-256は
`2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`
と一致し、原本の `portable/settings.json` も不変だった
（SHA-256 `49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F`）。
本実行環境には `C:\Users\match\Downloads\visual-check2\
gerrardon.vha2` は存在せず（`Test-Path` でFalse）、スライス1〜5
と同様に `%TEMP%\opencode\visual-check2\gerrardon.vha2` を
原本（保護対象）として使用した（スクリプトはDownloads側が
存在すればそちらを優先し、使用したパスとSHAをJSONLへ記録
する）。指定動画フォルダ（`dioxus-spike-videos`）の一覧も前後で
mp4ちょうど2件のまま不変だった。

### Fix wave（round 1）再検証 — 上記FAIL記録をsupersedeする

上記のTask 4最終run（`pass=false / corePass=false`）のFAIL記録は履歴として
保持したまま、fix waveの修正コードで再実行した結果によりsupersedeする。
最終runは修正後バイナリでのフル旅程＋P1〜P6プローブで
`pass=true / corePass=true / guardOk=true`、プローブは
`P1=PASS P2=PASS P3=PASS P4space=PASS P4enter=PASS P4esc=PASS P5=PASS P6=INFO-PERSISTS`
（証跡は未コミットの `apps/vha-desktop/gate-regression/task14-out/` の
最終行JSONL・スクリーンショット・`key-trace.log`、および中間runの
`fixwave-run1.log` / `key-trace-run1.log`）。判定はコミット済みスクリプト
`task14-shortcuts.ps1` のレグのみに基づき、初回検証時のミニプローブは
荷重証拠として使用しない。

修正内容（アプリ側）:

- **P1（フォーカス保持）**: 画面変更時にrootコンテナへ再フォーカスする
  effect（`onmounted`で保持したMountedDataへの`set_focus`、画面Signalの
  変化時のみ発火）。検索欄フォーカス→Ctrl+Oで設定画面→クリックなしで
  Ctrl+D（ダーク反転・永続化）とCtrl+O（Home復帰）が両方動作することを確認。
- **P3/P4（capture）**: sectionローカルcaptureを廃止し、App所有の
  `shortcut_capture` Signalをroot dispatcherが全ゲートより前に消費する
  方式へ変更（純粋なmodifierキー（Ctrl/Meta/Shift/Alt単独）は消費しない。
  Characterキーは既存のsettings commit経路でbindし、非Characterキー
  （Space/Enter/Esc）はprevent_default＋stop_propagation付きでcancelする）。
  P3はCtrl+Dで `d→toggleSettings` がbindしダークは不変、P4 Space/Enter/Escの
  3レグともハイライト消去（青スコア156→0）＋後続文字キーinertを確認。
- **P2（数字コード）**: 解決したコードへの`prevent_default`を追加し、
  環境変数ゲート付きトレース（`VHA_KEY_TRACE`、root handlerの決定を1行ずつ
  ファイルへ記録。既定ではinert）で配信を分離した。トレースでは
  Ctrl+1/Ctrl+2/Ctrl+7を含む全数字コードがrootへ届き解決されていたため、
  未発火の原因は配信ではなく表示側だった: Dioxus interpreterのstyle設定は
  省略されたinlineプロパティを旧値から復元するため、「太字を外す」表現が
  空文字列では無効でビュー切替ボタンが一度太字になると太字のまま残り、
  captureチップの青背景も同様に消えなかった。home.rsのビュー/バッチボタンは
  非アクティブ側で `font-weight: normal;` を明示し、settings.rsのチップは
  両分岐でbackground/colorを明示するよう修正した（fork・vha-coreは無変更）。
  スクリプト側もゲート不備を修正した（`p2` ゲートへ `ctrl7Ok` を含める、
  ビュー切替ゲートをタイル幅ではなく太字一致のみで判定、ハードコードPASSの
  ログ行を実結果表示へ、Ctrl+1/2/7を各3回以上試行するサイクルを追加）。
  最終runではCtrl+2×3・Ctrl+1×6・Ctrl+7×3の試行がすべて太字の切り替わりで
  確認でき、ズーム幅は544pxで安定した（Ctrl+3〜6はno-op腕で太字不変）。
- **P5（フォーカス脱出）**: 初回検証ではFAILだったが、fix waveの再実行
  （2回連続）ではスクリプトゲートPASSとなった。機構はroot-first captureへの
  変更によるもので、見出しクリック時のフォーカスはtabindexを持つroot
  コンテナ側へフォーカス修正され、キー押下がroot dispatcherのcapture消費に届く
  （トレースに `capture=darkMode -> capture-consume` を確認、後続の `e` が
  bindした）。初回runのFAIL記録は上記のとおり履歴として保持する。
- **P6**: `INFO-PERSISTS` のまま変更なし（情報提供レグ）。

単体テストは desktop 190 passed（+1: 純modifier判定）、workspace
65 passed / 2 ignored で、警告は既存の2件のみ。原本SHA-256は検証前後とも
不変（ハブ `2BBF4B…04B`、設定 `49386F…24F`、実行後に独立して再確認済み）。

## Phase 3 スライス7（並び替え・フィルター、2026-12-14）

本章は並び替えドロップダウン・検索バリアント（regex／fuzzy）・
フォルダトークン・お気に入りのみ・長さレンジ・重複ハッシュ・
設定トグル（`durationFilter`／`sortOptionSize`）・Ctrl+0クリアの
GUI検証結果である。検証スクリプトは
`apps/vha-desktop/gate-regression/task15-sorting-filters.ps1` で、
最終run（3run目）は `pass=true / corePass=true / guardOk=true`、
全15ゲートPASS。証跡（JSONL＋スクリーンショット20件＋UIAダンプ）は
`apps/vha-desktop/gate-regression/task15-out/` に未コミットで残置する。
アプリ側の欠陥は検出されず、本タスクではアプリコードを変更していない。

### フィクスチャの扱い

- ウィザードで新規ハブを作成した。ソースは指定コピー2本をfreshな
  tempソースフォルダへ複製したレイアウト（root＝Jeremy Zucker
  comethruのコピー52,518,888B、sub/＝もう1本51,291,272B）であり、
  出力はfreshなtempディレクトリ。`dioxus-spike-videos` 自体へは
  一切書き込まず、一覧（mp4ちょうど2件・jpg 0件）と各ファイルの
  SHA-256をコピー前後・最終確認でassertし、不変だった。
- 取り込み後、コピー `.vha2` をディスク再読し、`inputDirs` が
  シナリオ用tempソースフォルダの文字列ちょうど1件であることを
  全レグ前にassertした（ゲート `hub-inputdirs-exact` PASS）。
  ディスク上の `partialPath` は root側 `/`、sub側 `/sub` だった。
- アプリは原本 `settings.json` から作ったfreshなtemp設定コピーに
  対して `PORTABLE_EXECUTABLE_DIR` で起動した。
  `Downloads\aniota` を指すハブは一度も開いていない。

### レグ結果（最終run）

- 並び替え：`sizeAsc` でグリッド順がディスクの `fileSize` 昇順
  （sub側→comethru側）と一致し、`sizeDesc` でその逆順になることを
  タイルタイトルで確認（選択はドロップダウン展開＋項目選択で実施し、
  設定コピーの `appState.currentSort` への永続化も各回確認）。
  `default`（常に先頭項目）へ戻すと既定順に戻った（両ゲートPASS）。
- お気に入りのみ：HomeチェックボックスONでグリッド0件・設定コピーへ
  永続化、OFFで2件へ復帰（PASS）。
- 設定トグル：設定画面で `regex` ON（前提作業）・`durationFilter` ON・
  `sortOptionSize` OFF を切り替え、3件とも設定コピーへ永続化された
  （PASS）。その後ドロップダウンを展開して項目一覧を読み取り、
  サイズ項目が消えていること（残り8項目）を確認した（PASS）。
- Regex：`comethru` で1件（comethru側のみ）。不正パターン `[` では
  全件パス（2件）のまま `regex error: invalid pattern` の注記が
  入力横に表示されることを確認した（PASS×2）。
- Fuzzy：`jrmy` で1件に絞られた（PASS）。
- 長さレンジ：`durationFilter` 有効化後、minに1000を入れてグリッド
  0件、クリアで2件へ復帰（PASS）。max側は入力値が空で無制限表示と
  なり、UIAのHelpTextに `∞` が露出していることを確認した
  （プレースホルダの描画はスクリーンショットでも確認。PASS）。
- 重複ハッシュ：ONでグリッド0件（2件のhashはディスク上で相違：
  `c28571fe…58a1`／`0d640034…311b`）、その間ソートドロップダウンは
  無効化され、OFFで有効化と2件復帰を確認した（PASS）。
- 件数表示：ツールバー `2 items` ＝ グリッド `rendering` 総数2 ＝
  可視タイルタイトル2件が一致した（PASS）。
- Ctrl+0：検索クエリ `zzzqqq` とフォルダトークン `/sub` を設定した
  状態（グリッド0件・トークンチップ表示）からCtrl+0で、検索値が
  空に戻りトークンチップが消えグリッドが2件へ復帰した。なお初回の
  キーコードは作用せず、再試行（2回目）で成功したため、その旨を
  記録する（最終判定はPASS）。
- フォルダトークン：`/sub` をフォルダ検索（AND）へ入れるとsub側
  ファイル1件のみに絞られ（タイトルで確認）、クリアで2件へ復帰した
  （PASS）。
- 終了：全レグ後にクリーンな×終了（exit 0）を確認した。

### 自動化側の反復

確定runまでの2runはすべてスクリプト側のoracle要因だった
（1run目：新しいフィルタパネルのラベルがタイルタイトル抽出へ
混入し順序判定が誤FAIL、数値入力が `ControlType.Edit` ではなく
`Spinner` であるため長さ入力が見つからず例外終了、デフォルト
項目のラベルは `default` ではなく日本語名である点の見落とし、
ポップアップ探索が他アプリのウィンドウ一覧まで拾っていた点。
2run目：max入力の再検索でEditのみを対象にしInfinityゲートが
誤FAIL——証拠自体はHelpText `∞` を示していた）。
いずれもアプリ側の欠陥ではなく、oracleを修正して再実行した。
全runのJSONLは `task15-out/` に残置する。

### テスト／ビルド

- `cargo build --manifest-path apps/vha-desktop/Cargo.toml`
  成功（検証前に再ビルド。警告は既存の2件のみ。空き容量は約43GB）。

### 原本の保護

検証前後とも原本ハブSHA-256は
`2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`
と一致し、原本の `portable/settings.json` も不変だった
（SHA-256 `49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F`）。
本実行環境には `C:\Users\match\Downloads\visual-check2\
gerrardon.vha2` は存在せず（`Test-Path` でFalse）、スライス1〜6
と同様に `%TEMP%\opencode\visual-check2\gerrardon.vha2` を
原本（保護対象）として使用した（スクリプトはDownloads側が
存在すればそちらを優先し、使用したパスとSHAをJSONLへ記録
する）。指定動画フォルダ（`dioxus-spike-videos`）の一覧と
各mp4のSHA-256も前後で不変だった。

## Phase 3 スライス8（フォルダ合成・Files表示、2026-12-14）

本章はフォルダ合成行（Thumbnailタイル／Files行）、パンくずナビ、
`folderSizeDesc` 並び替え、`showFolders` トグルのGUI検証結果である。
検証スクリプトは
`apps/vha-desktop/gate-regression/task16-folders-files.ps1` で、
最終run（2run目）は `pass=false / corePass=false / guardOk=true`、
全10ゲート中9件PASS・1件FAIL。唯一のFAILは意味論ではなく描画の
レイアウト欠陥（`files-row-layout`、下記「検出された欠陥」）であり、
本タスクではアプリ側コードを変更していない（修正はfix wave送り）。
証跡（JSONL＋スクリーンショット9件＋UIAダンプ）は
`apps/vha-desktop/gate-regression/task16-out/` に未コミットで残置する。

### フィクスチャの扱い

- ウィザードで新規ハブを作成した。ソースは指定コピー2本をfreshな
  tempソースフォルダへ複製したレイアウト（root/`A.mp4`＝Jeremy Zucker
  comethruのコピー52,518,888B、sub/`B.mp4`＝もう1本51,291,272B、
  sub/inner/`A-copy.mp4`＝comethruのコピー）であり、出力はfreshな
  tempディレクトリ。`dioxus-spike-videos` 自体へは一切書き込まず、
  一覧（mp4ちょうど2件・jpg 0件）と各ファイルのSHA-256を
  コピー前後・最終確認でassertし、不変だった。
- 取り込み後、コピー `.vha2` をディスク再読し、画像3件
  （partialPath `/`・`/sub`・`/sub/inner`、cleanName
  `A`・`B`・`A-copy`）と、`inputDirs` がスクリプト作成のtemp
  ソースフォルダ（`%TEMP%\opencode\dioxus-task16-src`）の文字列
  ちょうど1件であることを全レグ前にassertした
  （ゲート `hub-inputdirs-exact` PASS）。
- アプリは原本 `settings.json` から作ったfreshなtemp設定コピーに
  対して `PORTABLE_EXECUTABLE_DIR` で起動した。コピー側のみへの
  スクリプト編集として、起動前に `buttonSettings.showFolders.toggled`
  を `true`、`appState.currentSort` を `folderSizeDesc` へseedした
  （記録はスクリプト冒頭と各ゲート詳細に明記）。`currentSort` の
  seedが必要な理由は、このビルドの並び替えドロップダウンに
  `folderSize*` 専用項目がなく、現行モードに項目がない場合にのみ
  生の条件文字列で末尾へ追加されるためである（`home.rs` の
  `sort_entries` 構築。ポップアップ末尾の `folderSizeDesc` ラベルを
  最終runで確認した）。永続化されたAngular条件値が実装上の
  有効化経路であり、その条件での行順序を本検証で確認した。
- `Downloads\aniota` を指すハブは一度も開いていない。

### レグ結果（最終run）

- Files表示rootレグ：ツールバーのテキスト表示ボタンでFiles表示へ
  遷移し、Aのファイル行（タイトル `A`、解像度 `(50 MB)`・`03:00` 併記）と
  `sub` フォルダ行（件数 `2`、合計サイズ `99 MB`、合計長 `9 min`。
  期待値はディスクのfileSize／durationからスクリプトが導出）が同一行帯に
  並ぶことを確認。`rendering` 総数2・ツールバー件数 `3 items`
  はフィルタ後件数3と整合した（PASS）。
- sub内レグ：`sub` 行をクリックして潜ると、UP行（`⌃` グリフ）が
  先頭で、Bファイル行と `inner` フォルダ行（件数 `1`、合計
  `50 MB`・`3 min`）が続き、`rendering` 総数3、パンくずの
  Home／subチップが表示されることを確認した（PASS）。
  UP先頭は行順序（下記レイアウト欠陥のため画面上は左→右順）で判定した。
- パンくずHome：HomeチップのInvokeでrootレグへ復帰し、
  `rendering` 総数2へ戻ることを確認した（PASS）。
- Thumbnail表示：`sub` タイルが2分割プレビュー＋件数バッジ `2`＋
  キャプション `sub`／`9:51 · 99.0 MiB` 付きで可視であることを
  スクリーンショットでも確認した（PASS、証跡 task16-06）。
- `folderSizeDesc` 並び替え：永続化された `currentSort` が
  `folderSizeDesc` のままであること、ポップアップ末尾に同名ラベルが
  現れること、そしてrootで `sub`（件数キー2）がAファイル行
  （キー `-Infinity`）より前に来る行順序を確認した
  （降順でフォルダ先頭。Angular `sorting.pipe.ts` の
  folderSizeケースの意味論と一致。PASS。ただし有効化経路は上記の
  とおり永続化条件値のseedであり、ドロップダウンからの選択ではない）。
- `showFolders` OFF：ツールバーのフォルダトグルでOFFにすると
  設定コピーへ永続化され（ディスクで確認）、行が3ファイル
  （A／B／A-copy）のフラットリストとなり、フォルダ行名が消え、
  `rendering` 総数3へ戻ることを確認した（PASS）。
- 終了・ディスク再読：全レグ後にクリーンな×終了（exit 0）を確認し、
  終了後にコピー `.vha2` を再読すると画像3件のままで、
  cleanNameが `*FOLDER*` に一致する要素は0件だった
  （合成行は表示専用であり永続化されない。PASS）。

### 検出された欠陥（files-row-layout、FAIL）

Files表示の行がAngularの縦積み全幅行にならず、各行が内容幅に
縮小されて1行に横並びにタイル表示されることを、スクリーンショット
（task16-03/04/07）とUIA矩形の双方で確認した（rootでは `sub` とAの
アンカー中心Yが同一で、中心Xが184／476。sub内でもUP→inner→Bの
順に同一帯へ横並び）。行の意味論（存在・内容・順序）は上記のとおり
全て確認できたため、順序ゲートは画面上の左→右順で判定し、
レイアウト自体のゲートをFAILとして記録する。該当箇所は
Filmstrip／Files共通の絶対配置コンテナ（`home.rs:2163-2166`。
Thumbnail／Clipsのようなgrid表示を持たず、行ラッパーが
shrink-wrapして横流れに入る）であり、修正はfix waveで扱う。
本タスクの範囲（アプリソース無変更）に従い、修正は行っていない。

### 自動化側の反復

確定runまでの1run目はすべてスクリプト側のoracle要因だった
（行順序を縦Y順で判定したため3ゲート誤FAIL——実際は横並び
レイアウトのため左→右順が正しい、サムネイルのキャプション条件が
`MB` を要求し `MiB` 表記（99.0 MiB）で誤FAIL）。
いずれもアプリ側の欠陥ではなく、oracleを修正して再実行した。
全runのJSONLは `task16-out/` に残置する。

### テスト／ビルド

- `cargo build --manifest-path apps/vha-desktop/Cargo.toml`
  成功（検証前に再ビルド。警告は既存の2件のみ。空き容量は約42GB）。

### 原本の保護

検証前後とも原本ハブSHA-256は
`2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`
と一致し、原本の `portable/settings.json` も不変だった
（SHA-256 `49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F`）。
本実行環境には `C:\Users\match\Downloads\visual-check2\
gerrardon.vha2` は存在せず（`Test-Path` でFalse）、スライス1〜7
と同様に `%TEMP%\opencode\visual-check2\gerrardon.vha2` を
原本（保護対象）として使用した（スクリプトはDownloads側が
存在すればそちらを優先し、使用したパスとSHAをJSONLへ記録
する）。指定動画フォルダ（`dioxus-spike-videos`）の一覧と
各mp4のSHA-256も前後で不変だった。

### Fix wave（round 1、2026-12-14）— 上記FAILをsupersedeする再実行結果

上記の初回検証（`f958a79b` 時点、`pass=false`、10ゲート中9 PASS・
`files-row-layout` FAIL）は履歴としてそのまま残置し、本節で
supersedeする。アプリ修正コミット `c30c4b29`
（`fix(desktop): stack files/filmstrip rows and wire folderSize sort dropdown`）:

- レイアウト: Filmstrip/Files共通コンテナへ
  `display:flex; flex-direction:column` を追加し、行ラッパー
  （ファイル行・`FolderFilesRow`・`UpFilesRow`）へ `width:100%` と
  仮想化ジオメトリと整合する行高（Files 30px／Filmstrip 185px）を付与
  した（`home.rs`）。
- `folderSize` ドロップダウン: `app.rs` で
  `sortOptionFolderSize`（既定false）を読み `HomeView` へ渡し、
  `home.rs` の `sort_entries` へ Angular順（AspectRatio直後・FPS直前、
  `sort-order.component.html` 141-150行）でゲート付き
  `動画数 ▲`（`folderSizeAsc`）／`動画数 ▼`（`folderSizeDesc`）
  項目を追加した。旧「folder-viewスライスへdefer」のコメントは
  退役・更新した。

oracle更新（`task16-folders-files.ps1`）: 順序ゲートをCy主軸の
積み上げ順アサーションへ変更（UPのCy最小、`folderSizeDesc` で
subのCy < AのCy）、`folderSizeAsc` 反転レグを追加し、両モードとも
設定seedではなく実際のドロップダウン選択（ポップアップListItemの
`SelectionItem.Select()`、フォールバックあり）で有効化する
（コピー側へseedするのは `showFolders` と項目ゲート
`sortOptionFolderSize` のみ）。レイアウトゲートは dy ≥ 25
（約30px行高）と左揃い（|dxLeft| ≤ 48）をPASS条件とし、
同一コンテナ分岐を使うFilmstrip積み上げレグを回帰として追加した。

再実行結果（fixed build、exit 0）: **`pass=true / corePass=true /
guardOk=true / spikeFinalOk=true`、12ゲート全PASS**（初回9/10から
AscレグとFilmstripレグが加わり12ゲート）。前後対比:

- `files-row-layout`: 前 = FAIL（sub/Aアンカーが同一Cy帯で横並び、
  dy≈0・Cxは184/476）。後 = PASS
  （`subCy=653 aCy=616 dy=37 subX=699 aX=698 dxLeft=1`）。
- `files-sub-leg`: 後 = PASS、UP先頭をCyで確認
  （`UP Cy=617 < B Cy=653 < inner Cy=690`）。
- `foldersize-desc-order`: 前 = seedした永続値でのみ有効化・Cx順。
  後 = PASS、実際のドロップダウン選択
  （`how=popup tried=expand-selectitem`、開始時
  `currentSort=default` からGUI選択で `folderSizeDesc` へ永続化）
  により `sub Cy=616 < A Cy=653` をCy主軸で確認。ポップアップ
  ラベル一覧に `動画数 ▲|動画数 ▼` が現れることも確認した。
- `foldersize-asc-order`（新規）: PASS、同じく実際のドロップダウン
  選択で `folderSizeAsc` へ永続化され、Descレグに対して順序が反転
  （`A Cy=616 < sub Cy=653`）。
- `filmstrip-stacked-rows`（新規・同一コンテナ分岐の回帰）: PASS
  （タイトル3件が縦積み、`top1=[A]@734,759 top2=[B]@734,990 dy=231
  dxLeft=0`、185px行高からのテキスト中心の実測）。
- その他レグ（root／パンくずHome／Thumbnailタイル／showFolders OFF
  フラット／終了後ディスク再読で`*FOLDER*`永続化なし）も全てPASS。
  守衛SHA・spike一覧/SHA・`inputDirs`厳密一致は前回と同様に全てPASS。

ユニットテスト: デスクトップ242 passed（ベースライン不変）、
ワークスペース65 passed / 2 ignored、警告は既存2件のみ。
証跡は `apps/vha-desktop/gate-regression/task16-out/` に未コミット
で残置する（JSONL 3run目が本fix wave再実行行、スクリーンショット
`task16-00`〜`task16-10`）。

## Phase 3 スライス9: メタデータ編集（スター／年／メモ／リネーム／defaultScreen／サムネイル置換／メタ表示トグル）GUI検証（2026-12-14）

対象コミット `6b1201cc`（Task 1 `e65e7e62` + Task 2 `d812db8f` +
Task 3 `6b1201cc`）のビルドで検証した。スクリプトは
`apps/vha-desktop/gate-regression/task17-metadata.ps1`、証跡は同
`task17-out/`（未コミット）。最終runは
**`pass=true / corePass=true / guardOk=true / spikeFinalOk=true`、
15ゲート全PASS（exit 0）**。永続化の主張はすべてコピー`.vha2`を
ディスクから再読し、ハッシュでマッチさせて確認した。

### フィクスチャ

- ウィザードで新規ハブを作成した。ソースは指定コピー2本をfreshな
  tempソースフォルダ（`%TEMP%\opencode\dioxus-task17-src`）へ
  フラットに複製したレイアウト（A＝Jeremy Zucker comethruコピー
  52,518,888B、B＝もう1本51,291,272B）。フラットに置くことで
  リネームレグがtempコピーにしか触れ得ず、衝突相手も同フォルダに
  置ける。出力はfreshなtempディレクトリ。
  `dioxus-spike-videos`自体へは書き込まず、一覧（mp4ちょうど2件・
  jpg 0件）と各ファイルのSHA-256をコピー前後・最終確認でassertし、
  不変だった（A `DC12F600…F1B`、B `7A873A7F…237`）。
- 取り込み後、コピー`.vha2`をディスク再読し、画像2件
  （A hash `c28571fe…58a1`、B hash `0d640034…31b`、`screens` とも
  10、初期`stars`は両方とも`0.5`、`year`/`notes`/`defaultScreen`
  は両方ともABSENT）と、`inputDirs`がtempソースフォルダ文字列
  ちょうど1件であることを全レグ前にassertした
  （ゲート`hub-inputdirs-exact` PASS。このassertによりリネームが
  tempコピーにしか届かないことが保証される）。
- アプリは原本`settings.json`から作ったfreshなtemp設定コピーに
  対して`PORTABLE_EXECUTABLE_DIR`で起動した（コピーの初期値:
  `metaShowBitrate=false`、`showVideoNotes=false`）。
- `Downloads\aniota`を指すハブは一度も開いていない。

### レグ結果（最終run）

- スター: Aを選択し詳細ペインの「スター 4.5」ボタンをクリック →
  ディスク再読で`stars=4.5`（PASS）。同じ4.5ボタンを再度クリック →
  `stars=0.5`（クリックで現在値に戻す規則、PASS）。
- 年: 空の年入力をクリックすると入力欄に`2000`が埋まることを
  ValuePatternで観測（PASS、Task 2チェックリスト項目。埋めるのは
  入力表示のみでコミットはされなかった）。クリアして`1999`を入力し
  Enter → ディスク`year=1999`（PASS）。クリアしてEnterでコミット →
  フィールド自体がディスク上ABSENT（PASS）。
- メモ: 事前に設定画面で`showVideoNotes`をONにし（設定コピーへ
  永続化をディスク確認）、textareaへ`task17 note alpha`を入力して
  Tabでblur → ディスク`notes`がその文字列（PASS）。
- textareaシーディング（Task 2チェックリスト）: 選択をBへ切り替える
  とtextareaは空（Bのディスク`notes`ABSENTと一致）、Aへ戻すと
  `task17 note alpha`を表示した（PASS）。
- リネーム: Aの名前入力へ`RenamedMeta`を入力しEnter →
  tempソースで旧ファイルが消え`RenamedMeta.mp4`が現れ（内容SHAは
  コピー前と同一`DC12F600…F1B`）、ハブJSONの`fileName`/
  `cleanName`も更新された（PASS）。衝突: Bを同じ
  `RenamedMeta`へリネーム → 友好なエラーメッセージ
  （「同じ名前のファイルが既に存在します。」を含むテキスト）が
  名前入力直下に表示され、Bのファイル名・temp上のファイルは
  不変だった（PASS）。
- Ctrl+Shift+クリック: Aのタイル画像上（タイトルから導出した
  スクリーン位置）をCtrl+Shift押下中のマウスクリック →
  ディスク`defaultScreen=4`が設定された（PASS。修飾キー配送は
  実際に効いたことがディスクで立証された。Task 2チェックリスト
  項目）。同一コードの2回目のコードで`defaultScreen`が
  ディスク上ABSENTへ戻った（トグル意味論PASS）。
- サムネイル置換: Aの詳細ペイン「サムネイルを置き換える」ボタン →
  ネイティブピッカー（#32770「開く」）でファイル名欄へBの
  サムネイルコピー（コピーハブ資産フォルダ内の
  `thumbnails/<Bのhash>.jpg`）のパスを入力し、WM_COMMAND IDOKで
  確認 → AのサムネイルファイルのSHAが
  `4BD925F5…8383`→`B055C919…01944CA`へ変わり（mtimeも更新）、
  タイル画像のピクセル差分も90.372%を記録した（PASS）。
  ファイル名欄はPane型（aid 1148, class ComboBox/Edit）で
  ValuePattern読戻しが効かないため、パス受理の証跡は
  スクリーンショット（`task17-17`に入力パスが視認できる）＋
  IDOK後のダイアログ閉鎖＋ディスクSHA変化の3点で担保した。
- メタトグル: `metaShowBitrate`初期OFFでは詳細ペインにビットレート
  行が無く、設定でON（ディスク永続化確認）→HomeでAを選択すると
  行が現れ、OFFに戻すと消えた（PASS）。`showVideoNotes`は
  ONでtextarea可視 → OFFで不可視 → 再ONで可視かつ値が
  `task17 note alpha`へ再シーディングされることを確認した（PASS）。
- 終了: 全レグ後クリーンな×終了（exit 0）。終了後のコピー`.vha2`
  再読でも画像2件のままで、Aの最終状態は
  `fileName=RenamedMeta.mp4`、`stars=0.5`、`notes`保持だった。

### 自動化側の反復

確定run（10run目）までの失敗はいずれも自動化側の要因であり、
アプリ側の欠陥は検出されなかった。

- 1run目: 詳細ペイン操作でページがスクロールされ、タイル矩形が
  負のY座標になってタイル選択が失敗 → ScrollIntoView＋
  ホイールフォールバックを追加した。
- 2run目: B（日本語ファイル名）のタイトルが一致せず選択失敗 →
  原因はBOM無しRust JSONをPowerShell既定コーディングで読み
  文字化けしていたこと。すべてのハブ/設定読取へ
  `-Encoding UTF8`を追加した（この修正でB選択・詳細照合が成立）。
- 3–9run目: ピッカー自動化の試行錯誤（間違ったEdit要素の
  クリックでリスト選択や検索欄への入力が発生、フォアグラウンド
  未検証、Pane型フィールドのValuePattern読戻し不能、
  PostMessageのUIntPtr変換例外で1run中断など）。最終形は
  「ラベル右のaid 1148 Paneを特定→左側を実クリックして
  フォアグラウンド検証→パス貼付/入力→WM_COMMAND IDOK」。
  年・メモ入力の単発フレーク（キー紛失）に対しては
  ValuePattern検証付きリトライループを追加した。
  全runのJSONL・スクリーンショットは`task17-out/`に残置する。

### テスト／ビルド

- `cargo build --manifest-path apps/vha-desktop/Cargo.toml`
  成功（検証前に再ビルド。警告は既存の2件のみ。空き容量は約42GB）。

### 原本の保護

検証前後とも原本ハブSHA-256は
`2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`
と一致し、原本の`portable/settings.json`も不変だった
（SHA-256 `49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F`）。
本実行環境には `C:\Users\match\Downloads\visual-check2\
gerrardon.vha2` は存在せず（`Test-Path`でFalse）、スライス1〜8
と同様に`%TEMP%\opencode\visual-check2\gerrardon.vha2`を
原本（保護対象）として使用した（スクリプトはDownloads側が
存在すればそちらを優先し、使用したパスとSHAをJSONLへ記録する）。
指定動画フォルダ（`dioxus-spike-videos`）の一覧と各mp4の
SHA-256も前後で不変だった。リネーム・置換レグが触れたのは
tempコピー側のファイルのみであり（最終確認でもspike側の
ファイル名・SHAは元の2本のまま）、アプリソースへの変更は無い。

## Phase 3 スライス10: フルビュー（全画面モードのストリップ行・Ctrl+Shift defaultScreen・GUI検証）（2026-12-14）

コミット `cb0a0b3d`（Task 1: ジオメトリ＋可変仮想化）+
`70693fb4`（Task 2: 行レンダリング＋ツールバー/ディスパッチ配線）+
Task 3（本コミット: GUI検証＋記録）のビルドで検証した。スクリプトは
`apps/vha-desktop/gate-regression/task18-full-view.ps1`、証跡は同
`task18-out/`（未コミット）。最終run（6run目）は
**`pass=true / corePass=true / guardOk=true / spikeFinalOk=true`、
コア12ゲート＋観察2件すべてPASS（exit 0）**。永続化の主張はすべて
コピー`.vha2`のディスク再読で確認した。

### フィクスチャ

- ウィザード作成ハブ ×2（`dioxus task18 hub`）。ソースは指定コピー2本を
  flat 配置した fresh temp ソース（`%TEMP%\opencode\dioxus-task18-src`。
  A=Jeremy Zucker comethru コピー 52,518,888B、B=日本語名コピー
  51,291,272B）。spike フォルダは一覧＋SHAのみで前後不変を assert
  （A `DC12F600…F1B`、B `7A873A7F…237`）。
- コピー`.vha2`ディスク実測: 画像2件（A hash `c28571fe…58a1`、B hash
  `0d640034…31b`）、両方 `screens=10`、`inputDirs` は temp ソースと
  完全一致（exact assert PASS）。設定コピーの wizardOptions は
  `isFixed=true / ssConstant=10` だったが、期待行数はハードコード
  せずコピー`.vha2`の `screens` から home.rs 定数
  （`FULL_GALLERY_W=1000, FULL_IMG_H=140, FULL_ROW_PAD=30,
  per_row=floor(1000/(140*16/9))=4`）で導出した:
  `rows=ceil(max(screens,1)/4)=3`、`height=3*140+30=450`（CSS px）。
- アプリは `settings.json` の fresh temp コピー（`PORTABLE_EXECUTABLE_DIR`）で
  起動。コピー側 settings の実測: `showMoreInfo=true`（タイトル表示）。
- `Downloads\aniota` は未参照。

### レグ結果（最終run）

- フルビュー起動（ツールバー）: 「全画面」ボタン Invoke → bold 比率は
  full が最大（0.3298、thumb 0.1214）、両アイテムのタイトルを UIA で確認（PASS）。
  なおボールド判定はボタン跨ぎの単純 argmax が不成立だったため
  （非アクティブな全画面ラベルの比率 0.2038 ≒ アクティブなサムネイル
  0.2043）、既知状態（初期 Thumbnail / ツールバー後 Full）から
  非アクティブ基準値を実行時較正し、基準超過分で判定する方式に切り替えた。
- Ctrl+3 ディスパッチ: Thumbnail に戻してからタイルをクリックし
  Ctrl+3（keybd_event 0x33）→ bold が full に遷移（PASS）。
- ストリップ行数 ×2: ストリップ div は AX ツリーに現れない（dump で確認）
  ため、UIA 高さで証明した — heart→title 距離が item0 `420.04` CSS /
  item1 `421.64` CSS（期待 `3*140=420`、DPI 125% スケール 1.2499 で
  物理px→CSS換算）、title→title 増分は item0 が `451.24`（期待 `450`、
  差 1.24 CSS）。スクリーンショットでも両アイテムとも 3 行
  （4+4+2 サムネイル、その右は空き黒）を確認した（PASS ×2）。
- スクロール: 初期位置では item1 タイトルはクライアント外
  （Cy=1668、クライアント下限 1021）。AX ScrollIntoView（title）で
  Cy=858 まで到達し、スクリーンショットで item1 の全ストリップ行と
  タイトルが視認できた（PASS）。注記: 内側コンテナの最大スクロールは
  50 CSS px しかなく、ページ自体もウィンドウより高いため、
  item0 への再到達には外側ドキュメントのスクロール併用が必要だった
  （自動化側の point-mode Ensure で処理）。
- クリック選択 ×2: 各アイテムの strip0 を実クリック → 詳細ペインの
  ファイル名が切り替わることを確認（item1→item0 の順に実施し、
  事前選択による偽PASSを排除）（PASS ×2）。
- Ctrl+Shift+click（2行目）: item0（screens=10>per_row）の strip_row=1、
  column=1（frac_x=0.375、クリック物理座標 530,254 = stripLeft 63 +
  373.33 CSS px）を keybd で Ctrl+Shift を保持して実クリック →
  コピー`.vha2` の `defaultScreen=5`（期待値 `1*4+1=5` と完全一致）（PASS）。
- dblclick open: item0 strip0 を dblclick → デフォルトプレイヤー VLC が
  指定コピーで起動（ウィンドウ標題・03:00長さで確認、スクリーンショット
  `task18-10`）→ WM_CLOSE で閉鎖、ディスク `timesPlayed 0→1` を確認（PASS）。
- Thumbnail 回帰: ツールバーで戻るとグリッド2件・タイル画像2枚・両タイトルが
  復帰し、較正済み bold 判定も thumb（scoreThumb=0.06 > scoreFull=0）（PASS）。
- 終了: 全レグ後クリーンな×終了（exit 0）。終了後のコピー`.vha2`は
  item0 `defaultScreen=5, timesPlayed=1`、item1 変更なしだった。

### 観察（非致命的・コスメティック）

- 固定幅クリッピング: **PASS（クリッピング無し）**。物理pxで stripRight=1307
  < コンテナ右端推定 1430（詳細ペイン左端 1445 − flex gap 12 CSS、clipPx=-123）。
  スクリーンショットでも4つ目のサムネイルが完全に収まり、右に白い余白と
  スクロールバーが見えた。狭いウィンドウでは右サムネイルが切れる点は
  Task 2 の記録どおり仕様上の既知の deviation で、本ウィンドウサイズ
  （1920物理px / 1536 CSS クライアント）では発現しなかった。
- 選択時タイトルのクリッピング: **PASS（切れ無し）**。選択中 item0 の
  タイトルは 18 CSS px の行ボックスに 17.6 CSS のテキストランが収まり、
  3倍ズーム crop（`task18-08b`）で「1080p」の descender（p）や「Jeremy」の
  y が 2px 選択ボーダーの手前で完全に収まっていることを目視確認した
  （ピクセル heuristic の darkBottom2Rows=8 も閾値内）。

### 自動化側の反復

6run の失敗はいずれも自動化側の要因であり、アプリ側の欠陥は検出されなかった。

- 1run目: 保護対象ハブのファイル名を `gerrandon.vha2` とタイプミス
  （正しくは `gerrardon.vha2`。SHA 一致で同一性を特定しスクリプトを修正）。
- 2run目: ホイール delta の `[uint16](-120)` キャスト例外。
  ストリップ div が AX に無いことと、UIA 座標が物理px（DPI 125%）である
  こともこのrunで判明した。
- 3–5run目: DPI スケール測定（プロセス非 DPI-aware のためスクリーンショット
  起動直後は 96、最大化・前面化後に撮影した PNG の DPI 120 で 1.25 を取得）、
  画面外 heart のフィルタ除外、Ensure のホイール往復振動
  （heart+title 同時可視条件が粗いホイールで収束しないため point-mode に変更）、
  詳細見出し「詳細」のコードポイント誤り（U+8A30→U+8A73）。
- 3run目には誤狙いの Ctrl+Shift+click で `defaultScreen=6` が記録されたが、
  実際のクリック座標が column 2 を指しておりアプリ挙動は座標どおりで
  正常だった（最終runでは狙いどおり 5 を確認）。

### テスト／ビルド

- `cargo build --manifest-path apps/vha-desktop/Cargo.toml` は検証前に実施済み
  （警告は既存の2件のみ。空き容量は約42GB）。

### 原本の保護

検証前後とも原本ハブSHA-256は
`2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`
と一致し、原本の`portable/settings.json`も不変だった
（SHA-256 `49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F`）。
本実行環境には `C:\Users\match\Downloads\visual-check2\
gerrardon.vha2` は存在せず（`Test-Path`でFalse）、スライス1〜9と同様に
`%TEMP%\opencode\visual-check2\gerrardon.vha2`を原本（保護対象）として
使用した（スクリプトはDownloads側が存在すればそちらを優先し、
使用したパスとSHAをJSONLへ記録する）。
指定動画フォルダ（`dioxus-spike-videos`）の一覧と各mp4の
SHA-256も前後で不変だった。dblclick が開いたのは temp コピー側の
ファイルのみであり、アプリソースへの変更は無い。

## Phase 3 スライス11: 詳細表示／詳細表示（2列）（Details/Details2ビュー＋MetaEditor抽出のGUI検証）（2026-12-15）

コミット `5847d513`（Task 1: MetaEditor抽出＋ジオメトリ）+
`2a018699`（Task 2: 行レンダリング＋ツールバー/ディスパッチ配線）+
Task 3（本コミット: GUI検証＋記録）のビルドで検証した。スクリプトは
`apps/vha-desktop/gate-regression/task19-details-views.ps1`、証跡は同
`task19-out/`（未コミット）。最終run（2run目）は
**`pass=true / corePass=true / guardOk=true / spikeFinalOk=true`、
コア10ゲート全PASS（exit 0）**。観察プローブ3件のうち (c) はPASS、
(b) 300pxフィットと (d) ペインへのノート鏡映しはFAILとして正直に記録する
（観察プローブは corePass の定義から除外されるが、欠陥として本節に明記する）。
永続化の主張はすべてコピー`.vha2`をディスクから再読し、ハッシュで
マッチさせて確認した。

### フィクスチャ

- ウィザード作成ハブ ×2（`dioxus task19 hub`）。ソースは指定コピー2本を
  flat 配置した fresh temp ソース（`%TEMP%\opencode\dioxus-task19-src`。
  A=Jeremy Zucker comethru コピー 52,518,888B、B=日本語名コピー
  51,291,272B）。spike フォルダは一覧＋SHAのみで前後不変を assert
  （A `DC12F600…F1B`、B `7A873A7F…237`）。
- コピー`.vha2`ディスク実測: 画像2件（A hash `c28571fe…58a1`、
  B hash `0d640034…31b`）、両方 `screens=10`、初期 `stars=0.5`、
  `year`/`tags` はABSENT。`inputDirs` は temp ソースと完全一致
  （exact assert PASS。全リネームレグ前にassertしたためリネームは
  tempコピーにしか触れ得ない）。
- アプリは `settings.json` の fresh temp コピー（`PORTABLE_EXECUTABLE_DIR`）
  で起動。コピー側 settings の実測: `metaShowBitrate=false`、
  `showVideoNotes=false`、`manualTags=true`。
- セットアップ（記録付き）: (1) ペイン側リネームでAを `RenamedDetails`
  へ改名（tempコピーのみ。旧ファイル消滅・新ファイル出現・内容SHA
  不変をディスク確認。probe (d) の短い衝突先として）。(2) 設定画面で
  `showVideoNotes` をON（設定コピーへ永続化をディスク確認）し、
  行エディタにもメモtextareaが存在する状態にした。
- `Downloads\aniota` は未参照。

### レグ結果（最終run）

- 詳細表示（ツールバー）: 「詳細表示」ボタン（完全一致Invoke）→
  両行ともサムネイル画像（グリッド内 `<img>` 2件）と行 `MetaEditor`
  （グリッド内rename/year/tag/notes各2件、ファイル名アンカーで
  アイテムを特定）が表示されることを確認（PASS。スクリーンショット
  `task19-05`、dump-details-toolbar）。
- Ctrl+4: Thumbnailへ戻しタイルクリック後 Ctrl+4（keybd_event 0x34）
  → 詳細表示へ遷移（PASS、1回目で成立）。
- 行エディタのスター: 詳細表示で行Aの行エディタ「スター 4.5」ボタン
  （実マウス、座標527,809）をクリック → コピー`.vha2`再読で
  A `stars 0.5→4.5`（PASS）、Bは `0.5` のまま不変だった。
- Ctrl+5＋詳細表示（2列）: Ctrl+5（keybd_event 0x35、1回目で成立）→
  UIA矩形で2列を確認（PASS）: 両アンカーが同一行帯
  （anchor dy=29物理px ≒ 23 CSS px、許容31物理px内、dx=541）、
  rename同士も dy=29 / dx=676。スクリーンショット `task19-14` でも
  左A・右Bの2列表示を目視確認した。
- Thumbnail復帰: ツールバーで戻ると `rendering` 総数2・タイル画像2枚・
  両タイトル（`RenamedDetails`／Bの長題）が復帰したことを確認（PASS）。
- 詳細ペインのスポットチェック（抽出リグレッション）: ThumbnailでAを
  選択し、ペイン（抽出後の `MetaEditor`）の年入力へ `2001` を入力＋
  Enter → ディスク再読で A `year=2001`（PASS）。
- 終了: 全レグ後クリーンな×終了（プロセス終了を確認し終了後ディスク
  再読まで到達）。最終ディスク状態は A=`RenamedDetails.mp4`、
  `stars=4.5`、`year=2001`、tagsなし。B=ファイル名不変、`stars=0.5`、
  tags=`[tagBonly19]`（probe (a) のみ）。

### プローブ結果（観察）

- (a) 行→行のタグ下書き移動: **PASS（コアゲート）**。行Aのタグ入力へ
  `draftAonly19` を入力（Enterせず、値が入ることを確認）→ 行Bの
  タグ入力を操作（実クリック＋SetFocusフォールバック）して
  `tagBonly19` と入力すると、行Aの下書きは空へ置き換わった
  （単一スロットWIPの移動先意味論どおり。B操作前のB欄は空だった）。
  BでEnter提交後、ディスクではBだけが `tagBonly19` を得て、Aは
  どちらの文字列も得ず、Bも `draftAonly19` を得なかった
  （誤アイテム提交なし。スクリーンショット `task19-10/11/12`）。
- (b) 300pxフィット: **FAIL（観察）**。UIA矩形（要素底辺 vs
  300 CSS px行帯、DPI 125%換算）とスクリーンショットの双方で確認した。
  詳細表示では行Aはスター／年／タグ入力が収まるがメモtextareaが帯を
  はみ出す（底辺マージン −46物理px ≒ −37 CSS px。スクリーンショット
  `task19-05` ではメモ欄の上端スライバーのみが視認できた）。
  行Bはスターが収まる（+57）一方でタグ入力（−21）とメモ（−104）が
  帯の外。詳細表示（2列）ではさらに悪化し、左列Aはタグ入力（−21）・
  メモ（−104）が切れ、右列Bはファイル名／パスの折返しで内容が押し下げられ、
  年（−83）・スター（−117）・タグ入力（−259）・メモ（−342）がすべて
  帯の外になった（スクリーンショット `task19-14`: 右列はサイズ行までしか
  帯内に収まらず、解像度／年／スターは視認できなかった）。
  行内の開く／置換ボタンはTask 2の設計どおりコンパクト行では非表示
  （クリッピングとしては数えない）。固定300px行高 vs Angularの
  自動高という記録済みdeviation（spec Goal 3）の範囲内だが、上記の
  とおり2列右列では主要コントロールが画面上到達不能になるため欠陥として
  記録する。本タスクの範囲（アプリソース無変更）に従い修正は行っていない。
  なお上記数値は `showVideoNotes` ON（セットアップ）の条件での実測である。
- (c) エディタ半分上でのスクラブ: **PASS（観察、記録どおり）**。
  行Aのエディタ半分（ファイル名行の右側）をクリックせずにホバーすると
  サムネイル `<img>` がフィルムストリップのスクラブdivに置換された
  （グリッド画像数 2→1、タイル領域のピクセル差分87.104%。
  スクリーンショット `task19-07/08`: ポスターの着席フレームから
  立位のフィルムストリップフレームへ変化）。マウスを離すと `<img>`
  へ戻った（2→復帰）。ラッパーの `onmousemove`（x / TILE_W）が
  エディタhalfでは1.0へクランプされるというTask 2記録と一致する
  コスメティック挙動として記録する。
- (d) 同一アイテムのペインへのノート鏡映し: **FAIL（観察）**。
  Bを選択し行Bのrename入力へ衝突名 `RenamedDetails` を入力＋Enterすると、
  友好なエラー文「同じ名前のファイルが既に存在します。」が**行エディタ内
  だけでなく同一アイテムの詳細ペイン内にも**表示されたことをUIA位置
  カウント（行側1件・ペイン側1件、ペイン左端1459）とスクリーンショット
  `task19-15`（両エディタ下に赤字ノートが視認できる）の双方で確認した。
  Task 2報告の意図は「試行したエディタのみに表示しペイン／兄弟行は
  無言」だったが、実装のスコープ付けはアイテムindex単位
  （`rename_error_display_for`: attempt == item）であり、同一アイテムの
  2つの `MetaEditor` 実例（行＋ペイン）が同じノートを導出する。
  ディスク安全性は保たれた（Bのファイル名・temp上のファイルは不変）ため
  データ欠陥ではなく表示deviationとして記録する。修正は行っていない。

### 自動化側の反復

- 1run目もコア10ゲート全PASSだったが、probe (b) の詳細表示（2列）の
  数値について、列間の (Y,X) インデックス対応付けが2列を取り違えている
  ことをスクリーンショットとの照合で発見した（結論のFAIL自体は同じ）。
  列X範囲で要素を割り当てるようスクリプトを修正し、2run目を最終runとした
  （上記の数値は2run目のもの。1run目との結論差はない）。
- アプリ側の新規の自動化起因の失敗は無かった。

### テスト／ビルド

- `cargo build --manifest-path apps/vha-desktop/Cargo.toml` は検証前に実施済み
  （警告は既存の2件のみ。空き容量は検証開始時点で約41.7GB）。
  ユニットテストはTask 2時点でデスクトップ267 passed／
  ワークスペース65 passed・2 ignored（本タスクでは再実行していない）。

### 原本の保護

検証前後とも原本ハブSHA-256は
`2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`
と一致し、原本の`portable/settings.json`も不変だった
（SHA-256 `49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F`）。
本実行環境には `C:\Users\match\Downloads\visual-check2\
gerrardon.vha2` は存在せず（`Test-Path`でFalse）、スライス1〜10と同様に
`%TEMP%\opencode\visual-check2\gerrardon.vha2`を原本（保護対象）として
使用した（スクリプトはDownloads側が存在すればそちらを優先し、
使用したパスとSHAをJSONLへ記録する）。
指定動画フォルダ（`dioxus-spike-videos`）の一覧と各mp4の
SHA-256も前後で不変だった。リネーム・タグ・スター・年が触れたのは
tempコピー側のみであり、アプリソースへの変更は無い。

### フィクスウェーブ第1ラウンド（run 2 FAIL への是正、2026-12-15）

上記 run 2 の記録（probe (b) FAIL / (d) FAIL）はそのまま保持し、本節で
是正結果に置き換える（supersede）。修正はアプリ側2点＋検証スクリプト同期。

- **行高のパーモード化＋折返し上限（probe (b) 是正）**: 共有
  `DETAILS_ROW_H=300` を廃し `grid_geometry` 経由で詳細表示=390 /
  詳細表示（2列）=440 CSS px に分離した。根拠は run 2 実測の再計算
  （125% DPI でテキスト行ピッチ29物理px≒23 CSS px、renameピッチ31、
  年ピッチ31、星ピッチ27、タグピッチは全幅32／半幅83（チップ7個が
  3行に折返し）、メモ67、枠10、安全マージン各≥1行。小計364→390／
  415→440。run 2 の必要高さ383／574からは、ファイル名・パスの
  省略上限（後述）で詳細表示（2列）は7行分（161 CSS px）を節約して
  整合する。同時に compact 行ではファイル名／パス行を
  `white-space:nowrap; overflow:hidden; text-overflow:ellipsis` で
  単一行に上限化し、予算をパス長から独立させた（ペインは従来の折返しのまま）。
  予算外（クリッピングを明記）: bitrate/fps任意行、renameエラー一時ノート、
  詳細表示（2列）で3行を超えるチップ折返し。
- **renameノートのインスタンススコープ（probe (d) 是正）**:
  試行状態を `(hub index, is_row)` に拡張し、表示は「同アイテム＋
  同一ソース（行／ペイン）」のエディタインスタンスに限定した
  （`rename_error_display_for`）。行エディタでの衝突ノートは同一
  アイテムのペインには鏡映しされない。
- **スクリプト同期**: 定数をアプリ値（390/440）へ同期し、フィット計測を
  行ラッパー矩形ベース（サムネイル画像上端−5 CSS pxを帯上端とする
  wrapper-derived方式、画像が得られない場合はrename基準へフォールバック）
  に変更。probe (a) の判定式に変位条件（`valAAfterB == ""`）を組み込み。
  詳細表示（2列）右列の操作性レグ（コーレゲート2件）を追加:
  右列Bの行エディタでスター3.5クリック／年1999入力→ハッシュ一致で
  ディスクへ反映されAは不変であること。要素対応付けを列対応方式
  （列側＋最近傍Y）に修正し、マウス待避位置をペイン上へ変更
  （旧待避位置が最大化時に左上サムネイル上に乗り、ホバースクラブで
  画像要素が消えていたことが run 3 の probe (d) 例外原因だった）。
- **列上端オフセット（約23 CSS px）の調査結果**: アプリ側のレイアウト
  オフセットではない。run 2 の dump では両列のサムネイル画像上端が
  Δ1物理pxで一致する一方、右列のrename矩形だけが自身のサムネイル
  上端より上にあり（レイアウト上不可能）、WebViewのAX矩形の陳腐化と
  判断した。是正run（run 4）では アンカー dy=0、rename dy=0、
  画像上端 dy=1物理px（丸め誤差）で再現しなかったため、アプリ変更は
  なし。スクリプトは今後も画像上端dyとrename dyの双方を記録する。

検証runは3回行った（証跡は `task19-out/run3-console.txt` /
`run4-console.txt`、JSONLは追記式）:

- **run 3（中間）**: probe (b) PASS、probe (a) PASS（変位条件込み）、
  右列スター／年レグ PASS（B `stars=3.5`／`year=1999`、A不変を
  ハッシュ一致で確認）。probe (d) はアプリではなくスクリプト側の
  例外（待避マウスが左上サムネイル上に乗り画像要素が消滅）でFAILと
  なったため、待避位置と対象取得を修正して再runした。
- **run 4（最終）**: **`pass=true / corePass=true / guardOk=true /
  spikeFinalOk=true`（exit 0）**。コア12ゲート全PASS
  （従来10＋詳細表示（2列）右列スター／年レグ2件）。観察プローブは
  (a) PASS（変位を判定式に組み込んだ上でのPASS）、
  **(b) PASS**（詳細表示: 全要素帯内、マージンはメモ底で+66物理px。
  詳細表示（2列）左列: メモ+128、右列: 年+324／スター+290／
  タグ入力+148／メモ+65物理px。スクリーンショット `task19-14` でも
  右列が年・スター・3行チップ・タグ入力・メモまで帯内に収まることを
  目視確認。帯上端は詳細表示（2列）では両行とも画像上端から導出、
  詳細表示では画像がその瞬間得られずrename基準へフォールバックした
  が結果は同一）、(c) PASS、
  **(d) PASS**（行エディタのノート1件のみ、ペイン0件。
  スクリーンショット `task19-15` でも行側のみ赤字ノートを確認）。
  最終ディスク状態: A=`RenamedDetails.mp4`、`stars=4.5`、`year=2001`、
  tagsなし。B=ファイル名不変、`stars=3.5`、`year=1999`、
  tags=`[tagBonly19]`。原本SHA／設定SHA／spike一覧・SHAは前後不変で
  スクリプト内でも assert 済み（`Downloads\aniota` 未参照）。
  ユニットテストはアプリ修正後に再実行: デスクトップ267 passed／
  ワークスペース65 passed・2 ignored、警告は既存2件のみ。

### フィクスウェーブ第2ラウンド（最終レビュー指摘への是正、2026-12-15）

上記 run 4 の記録はそのまま保持し、本節で是正を追記する（supersede）。
最終レビューの Important 指摘「行エディタのテキスト欄がクリック／
ダブルクリックを行ラッパーへ漏らす」への是正:

- **アプリ（`home.rs` のみ）**: `MetaEditor` の全テキストコントロール
  （rename／年／タグ入力、メモtextarea）に click と dblclick の
  `stop_propagation` を付け、星ボタンとチップ（内側の×／色ボタン含む）
  にも dblclick ストップを追加した。従来はダブルクリックで単語選択を
  すると行ラッパーの dblclick→開く が発火して編集中にプレイヤーが
  開き（rename下書きはblurで戻る）、バッチモードではタグ入力への
  単クリックで行の選択トグルが走って Enter 提交先が変わっていた。
  サムネイル領域とコントロール外の行テキストのクリック／
  ダブルクリック（選択／バッチトグル／開く）は従来どおり。
  ペイン側はラッパー祖先がないため無影響。
- **検証レグ追加（コアゲート2件）**: (E1) 詳細表示で行Bの rename 入力と
  メモ欄を実マウスでダブルクリック → アイテムを開かないこと
  （新規プロセス0件＝プレイヤー未起動、詳細行が存続、ディスク上の
  B `fileName`／`timesPlayed` 不変）を記録。(E2) バッチモードで
  行AサムネイルクリックでAのみ選択（「1 selected」）→ 行Bのタグ入力へ
  クリックしても選択数が1のまま（Bが混入しない）→ 行Bエディタから
  `batchTag19` を入力＋Enter → ハッシュ一致でAのみタグ獲得、
  Bは獲得しないことを確認。いずれも実マウス／実キーボード。
- **結果（run 5、最終）**: **`pass=true / corePass=true / guardOk=true /
  spikeFinalOk=true`（exit 0）**。コア14ゲート全PASS
  （従来12＋E1/E2の2件）。観察プローブ (a) PASS／(b) PASS／(c) PASS／
  (d) PASS は全て維持。最終ディスク状態: A=`RenamedDetails.mp4`、
  `stars=4.5`、`year=2001`、tags=`[batchTag19]`（E2のバッチ適用分のみ）。
  B=ファイル名不変、`stars=3.5`、`year=1999`、tags=`[tagBonly19]`
  （batchTagは付いていない）。E1証跡: dblclick後も詳細行存続・
  グリッド総数2・新規プロセス0件・B `timesPlayed` 0のまま
  （スクリーンショット `task19-18` でも編集中の行がそのまま視認できた）。
  原本SHA／設定SHA／spike一覧・SHAは前後不変（スクリプト内 assert 済み）。
  ユニットテスト再実行: デスクトップ267 passed／ワークスペース65 passed・
  2 ignored、警告は既存2件のみ。なお face strip 省略の記録は
  `MetaEditor` のコードコメントのみにあり、本行が GATE_RESULTS での
  唯一の言及である。

## Phase 3 スライス12: フィルムストリップホバースクラブ＋再生位置シーク（Filmstrip pan／defaultScreen／openAtTimestampのGUI検証）（2026-12-15）

コミット `25240bb4`（Task 1: シーク計算＋ゲーティング）+
`88ef1de6`（Task 2: フィルムストリップホバースクラブ＋切替行）+
Task 3（本コミット: GUI検証＋記録）のビルドで検証した。スクリプトは
`apps/vha-desktop/gate-regression/task20-seek-scrub.ps1`、証跡は同
`task20-out/`（未コミット）。最終run（3run目）は
**`pass=false / corePass=false / guardOk=true / spikeFinalOk=true`、
コア10ゲート中8 PASS・2 FAIL（exit 1）**。FAIL 2件は正直に記録する欠陥であり、
（1）フレームアスペクト: `background-size: {screens*100}%` により各フレームが
コンテナ幅へ引き伸ばされて表示されることをピクセルと目視の双方で確認
（Task 2レビューの Important を **FAIL として確定**）、
（2）Ctrl+Shift+click の `defaultScreen`: 実測行幅ではなく 1000px フォール
バック分母で計算された値がディスクに記録され、行幅測定
（`get_client_rect`）が解決していないと推定される結果だった。
永続化の主張はすべてコピー`.vha2`／設定コピーをディスクから再読して確認した。

### フィクスチャ

- ウィザード作成ハブ ×2（`dioxus task20 hub`）。ソースは指定コピー2本を
  flat 配置した fresh temp ソース（`%TEMP%\opencode\dioxus-task20-src`。
  spike フォルダは一覧＋SHAのみで前後不変を assert: 2 mp4s + 0 jpg、
  A=Jeremy Zucker コピー `DC12F600…F1B` 52,518,888B、
  B=日本語名コピー `7A873A7F…237` 51,291,272B）。
- コピー`.vha2`ディスク実測: 画像2件（A hash `c28571fe…58a1`、`screens=10`、
  `duration=180`、B hash `0d640034…31b`、`screens=10`、`duration=411`）。
  `inputDirs` は temp ソースと完全一致（exact assert PASS。全レグ前に
  assert したため開く操作は temp コピーにしか触れ得ない）。
- アプリは `settings.json` の fresh temp コピー（`PORTABLE_EXECUTABLE_DIR`）
  で起動。コピー側のみをシードした: `appState.preferredVideoPlayer` =
  ロケートした `C:\Program Files\VideoLAN\VLC\vlc.exe`、
  `buttonSettings.openAtTimestamp.toggled=true`、
  `buttonSettings.hoverScrub.toggled=true`（いずれもコピー内のみで
  ディスク再読により確認。`videoPlayerArgs` はコピー元の空文字のまま）。
  元の設定ファイルには触れていない（前後SHA不変で assert）。
- `Downloads\aniota` は未参照。ガード対象ハブは Downloads 側が不在のため
  `%TEMP%\opencode\visual-check2\gerrardon.vha2` を使用（スクリプトが
  パスを記録）。

### レグ結果（最終run）

- フィルムストリップ起動: ツールバー「フィルムストリップ」ボタン
  （Invoke）→ 両アイテムのタイトル行が表示されることを確認（PASS。
  スクリーンショット `task20-03`、dump-filmstrip-initial）。
- ホバーパン: アイテム0行の左側（x=131，概ね frac 0.06）から右側
  （x=1329，概ね frac 0.94）へホバーするとストリップがパンする
  ことをストリップ領域のピクセル差分 **84.098%** で確認（PASS、
  閾値3%。スクリーンショット `task20-04`／`task20-05`、crop `04b`／`05b`）。
- フレームアスペクト: **FAIL（確定した欠陥）**。左ホバー crop では
  1フレームがコンテナ幅（スキャン幅1350物理px ≒ 1080 CSS px）へ
  引き伸ばされて表示され、パンの途中位置では隣接フレームの
  半分同士が1本の継ぎ目でつながる「ストラドル」が見えた。
  右ホバー crop では1フレーム全体が画面幅いっぱいに横引き伸ばし
  されて表示された（パーカーフードの人物の胴体が不自然に横長で、
  建物も横に伸びている）。アスペクト正常な期待値（高さ140px行から
  1フレーム ≒ 249 CSS px、コンテナ内に複数フレームが並ぶ）とは
  明らかに異なる。継ぎ目の定量計測（ストリップ内の持続する
  縦エッジ、端部のアーティファクトを除外した内部継ぎ目）でも、
  左ホバーで内部継ぎ目1件（relX=686, score=71.4＝ストラドル継ぎ目）、
  右ホバーで0件と、周期的な複数フレーム継ぎ目の存在は否定された。
  つまり `background-size: {screens*100}% 100%`（`home.rs`
  `filmstrip_bg_size_pct`）はパンの動き自体は実現するが、各フレームを
  コンテナ幅（≒1089 CSS px）まで横引き伸ばしするものであり、
  Angular の `auto {imgHeight}px` アスペクト保存サイジングとは
  異なる。本タスクの範囲（アプリソース無変更）に従い修正は行っていない。
  修正波は `auto 140px`＋実測幅によるピクセルパン（下記の分母問題と
  合わせて）である。
- Ctrl+Shift+click → `defaultScreen`: **FAIL（確定した欠陥）**。
  スクリプト実測の行幅 `rowWcssEst=1089.29` CSS
  （スクリーンショット走査によるストリップ端: 左55・右1404物理px、
  ラッパー左49、DPI scale 1.2499）に対し frac=0.59 の位置
  （x=852,y=664）を Ctrl+Shift+click した。実測幅分母での期待値
  `floor(0.59*10)=5`、1000pxフォールバック分母での期待値
  `floor(0.59*1089.29/1000*10)=6`（frac=0.6427）の**双方を記録した上で**、
  コピー`.vha2`のディスク値は **`defaultScreen=6`** となり、
  フォールバック仮説と一致し、実測幅仮説と食い違った。
  3runすべてでこの推論と整合する結果が得られており（1run目は
  スクリプト側の左端推定誤りがあったが、その誤った左端でも
  フォールバック計算と一致した）、`get_client_rect` による行幅測定が
  利用可能な幅を解決していない（`FILM_ROW_FALLBACK_W=1000` が
  実際に使われている）と推定される。幅が1000pxに近いウィンドウ
  サイズではこの偏差は最大1インデックスに留まるが、ウィンドウを
  広くした場合に偏差が拡大する点に注意（スクリーンショット
  `task20-06` でクリック位置がストリップ内であることも確認済み）。
- シークON（`openAtTimestamp=true`）: **PASS**。設定コピーで
  `preferredVideoPlayer`＝VLCパス＋`openAtTimestamp` ON の状態で
  サムネイルタイル0の右側（aim=308,663、帳簿上 frac=0.8409 →
  thumb 8）をダブルクリックすると VLC が起動し、ウィンドウタイトルは
  指定コピーのファイル名を含み、プロセスのコマンドラインは
  `"C:\Program Files\VideoLAN\VLC\vlc.exe" "<tempコピーへの絶対パス>" --start-time=147.272727`
  だった（期待値 `180/11*9=147.272727` と完全一致。スクリーンショット
  `task20-08-seek-on-window`）。WM_CLOSE で VLC を閉じ、
  ディスクの `timesPlayed` が 0→1 へ増分したことを確認した。
- トグルOFF切替: **PASS**。設定画面の新規「プレビューと再生」行
  チェックボックス `[openAtTimestamp]` を GUI 操作で ON→OFF
  （TogglePattern、1回目で成立）し、設定コピーのディスク値が
  `toggled=false` へ永続化されることを確認した
  （スクリーンショット `task20-09`／`task20-10`）。
- シークOFF（`openAtTimestamp=false`）: **PASS**。同じタイル右側の
  ダブルクリック（aim=308,653）で VLC が再び起動し、タイトル／
  コマンドラインとも指定コピーと一致、コマンドラインに
  `--start-time` は**無く**（テンプレートのみの経路。コピーの
  `videoPlayerArgs` は空のため引数なし）、ディスクの
  `timesPlayed` が 1→2 へ増分した（スクリーンショット
  `task20-12-seek-off-window`）。WM_CLOSE で閉じた。
- サムネイル回帰: 全レグ後もグリッド総数2・タイル画像2枚が復帰
  （PASS、スクリーンショット `task20-13`）。クリーンな×終了を確認し、
  終了後のコピー`.vha2`最終状態は A=`timesPlayed=2`,
  `defaultScreen=6`、B=`timesPlayed=0`、`defaultScreen` なし。
  設定コピー最終状態は `openAtTimestamp=false`、
  `preferredVideoPlayer`＝VLCパス。

### 自動化側の反復

- 1run目: パン・シーク両レグ・回帰は最終runと同結論だったが、
  スクリプト側でストリップ左端を「タイトル文字X」から推定しており、
  キャプションが中央寄せであるため左端が約400物理pxずれていた
  （Ctrl+Shift の照準位置のみに影響。結論の方向は不変）。
  スクリーンショット走査による端部検出へ修正して2run目とした。
- 2run目: 走査端部は正しくなったが、継ぎ目計測がストリップ端部の
  エッジ（画像端そのもの）を「継ぎ目」として数え、アスペクト判定を
  誤ってPASSとした。目視（人物の横引き伸ばし）との矛盾を確認し、
  内部継ぎ目のみを数えるよう修正して3run目を最終runとした
  （上記の数値は3run目のもの。パン／シーク等の結論は3runとも不変）。
- アプリ側の新規の自動化起因の失敗は無かった。

### テスト／ビルド

- `cargo build --manifest-path apps/vha-desktop/Cargo.toml` は検証前に
  実施済み（警告は既存の2件のみ。空き容量は検証開始時点で約41.2GB）。
  ユニットテストはTask 2時点でデスクトップ273 passed／
  ワークスペース65 passed・2 ignored（本タスクでは再実行していない）。

### 原本の保護

- ガード対象ハブ `gerrardon.vha2` の SHA-256 は実行前後とも
  `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`、
  その `portable/settings.json` は前後とも
  `49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F`
  （スクリプト内 assert 済み。実行後の独立再計算でも一致を確認）。
  spike フォルダの一覧（2 mp4s + 0 jpg）と各ファイルSHAも前後不変。

## Phase 3 スライス12 フィクスウェーブ第1ラウンド（2026-12-15）

上記スライス12節の記録（`pass=false`、フレーム単伸 FAIL・
Ctrl+Shift 測定 FAIL）はそのまま保持し、本節でその2件の FAIL を
supersede する。修正コミット `1354f845`（`home.rs` のみ）＋
検証スクリプト（`task20-seek-scrub.ps1`）のゲート締め付け。
`vha-core`／フォークは無変更。

### 修正内容

- **アスペクト是正**: Filmstrip 行を `background-size: auto 140px`
  （合成画像のアスペクト保持。1フレームは `140*16/9 ≒ 248.9 CSS px`）
  ＋ピクセルパン `background-position-x = -clamp(frac,0,1) *
  max(0, totalW - containerW)`（`totalW = screens * 140*16/9`、
  `filmstrip_bg_pos_x_px`）へ変更。frac=1 で最終フレーム右端が
  コンテナ右端に揃い、空白のオーバースクロールは無い。
  単位テストで両端クランプ・screens 0/1・`totalW ≤ containerW ⇒ 0`
  を固定（`filmstrip_pan_fraction_and_thumb_index`）。
- **測定是正**: 前回の mount 時 `get_client_rect` はこのスタックでは
  解決しなかった（Task 3 記録どおり 1000px フォールバックが支配）。
  フィクスウェーブで根本原因を特定: 行ラッパーの `onmounted` が
  dioxus-desktop 0.7.10 では一切発火しない（環境変数ゲート付き
  トレース `VHA_FILM_TRACE` で実証 — run 2 のトレースに
  `handler onmounted` は0件、全 hover/click ハンドラで
  `elSome=false`。要素ハンドルが存在しないため await 型クエリは
  到達不能であり、到達不能コードは撤去した。なおインタプリタの
  返却形式自体のデシリアライズは単体テストで正常を確認済み）。
  代替として行ラッパー自身の `onresize`（ResizeObserver）が押す
  border-box 幅を継続測定する形へ変更（有効化時とリサイズ時に
  更新）。実測幅 **1084 CSS px**（スクリプト推定 1089.29 との差
  5.29px）が全導出に使われたことがトレースで確認できる
  （`resize-push width=1084`、`derive gesture x=632
  widthUsed=1084 frac=0.5830 thumb=5`、`x=915 frac=0.8441 thumb=8`）。
  1000px フォールバックは初回 push 前の一時的ガードとしてのみ残置。
- **ゲート締め付け**（スクリプト側）: シーク ON はトークン存在かつ
  期待値との差 ≤0.01 秒を必須化、OFF はトークン不在（読取可能な
  コマンドライン前提）を必須化。パン／アスペクトは AND 意味論へ:
  左・中・右ホバーの全域ピクセル差分 ≥3% に加え、両端ホバー＋中点の
  内部シーム ≥3 本（フレーム間隔 ≒311物理px、間隔中央値の許容
  [0.6,1.4]倍）、端点シーム位置（左端の初回シーム／右端の最終シーム）、
  および端点 crop とアセット窓（左端窓／右端窓）の内容一致
  （正窓が逆窓を5pt超で上回る）を必須化。

### 再検証結果（最終 run = run 3、exit 0）

- **最終結果: `pass=true / corePass=true / guardOk=true /
  spikeFinalOk=true`**（コア10ゲート全 PASS）。run 1 はスクリプト側の
  アセット窓計算の1px丸めバグ（左端比較が `-1`）でパンゲートのみ
  FAIL（アスペクト／Ctrl+Shift は PASS）だったものを記録し、窓
  クランプ修正後の run 2 以降が全 PASS。run 3 は到達不能コード撤去後の
  最終バイナリで、数値は run 2 と同一。
- パン: 左（frac≈0.06）・中（0.50）・右（0.94）ホバーのピクセル差分
  L-R=87.514%／L-M=86.87%／M-R=88.881%。端点アセット窓: 左 正窓
  62.998% vs 逆窓 93.439%、右 正窓 54.731% vs 逆窓 92.599%、中点正窓
  59.827%。
- アスペクト: 内部シーム 左=4（relX 228|539|851|1162）・中=5
  （69|380|691|1002|1313）・右=4（219|530|841|1153）、中央値間隔
  312物理px（期待 311.1）、端点位置チェック PASS。crop の目視でも
  両端とも複数フレームが正アスペクトで並ぶことを確認
  （スクリーンショット `task20-04b/04mb/05b`）。
- Ctrl+Shift+click（2点）
  : frac 0.59 → ディスク `defaultScreen=5`（測定幅期待5／フォール
  バック期待6）、frac 0.85 → `8`（測定8／フォールバック9）。
  アプリトレースの使用幅は両点とも 1084（上記）。
- シーク ON: `--start-time=147.272727`（期待 180/11×9 と一致、
  差 ≤0.01）で PASS。OFF（GUI でトグル切替後）: トークン不在で
  PASS。タイムスプレイは両レグとも増加、閉処理済み。
- サムネイル回帰: 全レグ後も総数2・タイル画像2枚で PASS。
  最終ディスク: A `timesPlayed=2, defaultScreen=8`、B 変化なし。

### テスト／ビルド

- デスクトップ: **274 passed**（修正前273＋インタプリタ矩形形式の
  契約固定テスト1件）、ワークスペース: **65 passed / 2 ignored**、
  警告は既存の `vha-core` 2件のみ。`cargo build` OK、空き容量は
  検証開始時点で約41GB。原本ハブ／設定の SHA は前後不変、spike
  一覧・SHA も不変（スクリプト内 assert 済み）。

## Phase 4 完了記録（配布検証、2026-12-15、Task 21）

検証対象はコミット `dfd61878`（window state 永続化）時点のペイロード
である。`packaging/build-payload.ps1` で release ペイロードを再構築
（合計 378,415,216 bytes / 360.88 MiB: `vha-desktop.exe` 14,988,800
bytes SHA-256 `11F7118E…4650F2`、`ffmpeg.exe`、`ffprobe.exe`、
`onnxruntime.dll`、`onnxruntime_providers_shared.dll`）。検証スクリプト
`apps/vha-desktop/gate-regression/task21-distribution.ps1` はペイロードを
`%TEMP%\opencode\task21-dist\payload\` へ複写し、`portable` マーカーを
exe 横に置き、ガード済み portable 設定の複写を `settings.json` として
exe 横に種付けする（複写側のみ `appState.currentVhaFile` を `""` に
消去し、起動時に原本ハブが開かないようにする）。`PORTABLE_EXECUTABLE_DIR`
はスクリプト環境から除去され、子プロセスにも渡らない（検出自体が
検証対象のため）。証跡（スクリーンショット／UIA ダンプ／JSONL）は
`task21-out/`（uncommitted）。実行は2回で、run 1 の観測手段の修正
（下記 (b)(c) のステータス行→設定ポインタ、(e) の検査リテラル、
(d) へのクライアント矩形追加）を経て同一の最終結果を得た。
スクリプトの `SUMMARY pass=false` は (d) の FAIL 1件のみによる。

- **(a) portable ペイロード: PASS**（3ゲート全 PASS）。設定画面の
  dark mode チェックボックスを UI でトグルすると、実行中にも
  save-on-change で複写側 `settings.json` の
  `buttonSettings.darkMode.toggled` が `false→true` になり、クリーン
  終了後も保持された。`%APPDATA%\video-hub-app-2\settings.json` の
  SHA-256（`D6B2427C…81A5F`）は実行中・終了後とも不変。ウィザードで
  指定コピー1件（Jeremy Zucker の mp4 複写、フラットな一時ソース
  レイアウト）をインポートし、グリッド `rendering 0..1 of 1` を確認。
  複写ハブは images=1（screens=10）で `inputDirs` は一時ソースと
  正確に一致し、アセットフォルダに `thumbnails\*.jpg` 1件（34,222
  bytes）と `filmstrips\*.jpg` 1件（111,870 bytes）が同梱 ffmpeg で
  生成された。顔設定画面は `Active provider: not started yet
  (requested: auto). …` を表示し、失敗プロバイダ試行（ORT 解決
  エラー行）は0件。ORT の2 DLL は exe 横に存在する。なおモデル
  ファイル（`det_10g.onnx` / `w600k_r50.onnx`）は配置されておらず
  ✗ 表示である（本検証ではモデル配置は対象外）。
- **(b) コールドオープン: PASS**。設定がハブ A を指した状態から
  argv に別の一時複写ハブ B を付けて起動すると、ハブ B が開いた
  （設定ハブポインタが保存時変更で A→B へ移動、グリッドあり、
  ハブ A のファイル名は UI のどこにも現れない）。「hub opened:」
  のステータス行は直後の別ステータス更新で上書きされる過渡行の
  ため観測できず（run 1 の UIA ダンプに `directory connected:` 行
  を確認）、ポインタを主観測手段とした。
- **(c) 単一インスタンス: PASS**。.vha2 argv 付きの第2起動は
  pid 待機で exit 0 し、ペイロードプロセス数は1のまま、先行
  プロセスが第1プロセス内でハブ A を開いた（設定ポインタ B→A）。
  引数なしの第2起動も exit 0 し、先行プロセスは無影響
  （生存・ポインタ A のまま・プロセス数1）。
- **(d) ウィンドウ状態: FAIL（アプリ側の欠陥として記録）**。
  `SetWindowPos` で外形 140,100 の 1280×800 へ移動・リサイズし
  （クライアント 1262×728）、クリーン終了で
  `window-state.json` に `{width:1262, height:728, x:140, y:100,
  maximized:false}` が正確に保存された（取得側は
  `GetClientRect` と一致）。再起動後の外形は
  140,100-1420,875、クライアントは 1262×703 で、左・上・右は
  差0だが下辺が **25px 短い**（許容 4px を超過）。復元側
  （WindowBuilder の inner size）がクライアント高さを再現なく
  25px 短くする振る舞いであり、通常サイズの往復を繰り返すと
  高さが累積で失われる様子もノートに記録された（連続する復元で
  外形高 797→772→747）。本タスクではアプリを変更せず欠陥として
  記録する。最大化往復（非コア観測）は PASS（`IsZoomed` も外形も
  完全に復元）。
- **(e) インストーラ: SKIP-ENV（未検証・検査のみ）**。makensis は
  PATH にも通常の NSIS 配置場所にも存在しないため、インストール
  は一切行っていない（Task 2 の確認と一致）。代わりに
  `packaging/VideoHubApp.nsi` の検査を行い、全項目 True を確認
  した: `PAYLOAD_DIR` が `..\dist\payload` を指すこと、5ファイルの
  `File` 行が Task 1 ペイロード配置と一致すること、ProgID 定義
  `VideoHubApp3.vha2`、`.vha2`→ProgID の登録形、open コマンドの
  キーと `"%1"` 引数、DefaultIcon、アンインストール時のレジストリ
  キー／ファイル削除。`HKCU\Software\Classes\.vha2` は前後とも
  不存在（未登録のまま）。
- **ガード: PASS**。原本ハブ SHA `2BBF4BD6…04B`、原本 portable 設定
  SHA `49386FF0…24F`、`%APPDATA%\video-hub-app-2\settings.json` の
  SHA は前後不変で、APPDATA 側に `window-state.json` は作成され
  なかった。spike フォルダの一覧（mp4 2件・jpg 0件）と各 SHA も
  不変。Downloads 版のガード対象は存在せず一時コピー側を
  使用（パスはログ済み）。全レグともクリーンな × 終了
  （exit 0）であり、意図的な複製起動の2件も exit 0。検証終了後に
  残存する `vha-desktop` プロセスはない。

総合: 配布レイアウト（portable 局所性・同梱 ffmpeg/ORT・コールド
オープン・単一インスタンス転送）は GUI で実証された。未解決は
(d) の通常サイズ復元における高さ -25px の欠陥（保存は正確、
復元側の問題、往復で累積）と、(e) の実インストール未検証
（makensis 不在のため。検査による形式確認のみ）である。

---

## Fix wave (round 1) — leg (d) superseded: PASS

The FAIL recorded above for leg (d) is superseded by this section
(the original text is preserved verbatim). Fix commit series on
`dioxus-migration-wip` after `e497cbe3`; evidence in
`task21-out/` (rerun) and the Task 5 report's Fix Wave section.

**Root cause (instrumented, `VHA_WINDOW_TRACE` env-gated trace +
external Win32 measures, 2 heights × 2 positions):** the fork
attaches its default menubar AFTER tao window creation
(`muda::Menu::init_for_hwnd`), while tao's creation-time
`AdjustWindowRectEx` never accounts for a menu (the fork never
passes one to the builder). Trace stages: builder-request inner
1262x728 → mount inner 1262x703 (menuPresent=true,
menuHeight=25 at scale 1.25, settled identical) — the full −25px
client-height loss occurs between creation and mount, outer rect
unchanged; width/position exact. A second latent defect was
found by the same trace: at builder-request time the process is
still DPI-unaware (tao sets awareness only at EventLoop
creation), so launch-time monitor queries returned virtualized
1536x864 @ scale 1 instead of physical 1920x1080 @ 1.25 —
clamping physical geometry against virtualized rects. The
reported one-off first-restore Y offset did not reproduce at
either probed geometry (top/client-origin exact pre- and
post-fix); the extended gate below measures client edges on
every trip regardless.

**Fix (app-side only, no fork/core changes):** the sidecar now
persists the canonical OUTER rect plus inner size, the
creation-time frame delta (outer − inner − menubar height,
menubar height measured live via `GetMenu` + `SM_CYMENU`, not a
constant), and the capture scale factor. Restore requests
builder inner = outer − frame (rescaled to the target monitor's
scale), so tao creation reproduces the outer rect and the
post-creation menubar loss lands back on the captured client
rect. Clamping now uses OUTER dims against the work area
(`rcWork`). `main` sets PER_MONITOR_AWARE_V2 before any monitor
query so launch clamping runs in physical coordinates. Legacy
five-field sidecars still load (outer := inner, frame := 0) and
restore with the old derivation once, then upgrade on capture.

**Rerun (full task21 on rebuilt payload, `SUMMARY pass=True`):**

- (a) portable payload: PASS (settings locality live/after close,
  wizard thumbnails). Face gate renamed/downgraded to
  `a-face-provider-prescan-info`: pre-scan info only (provider
  text present, zero failed attempts, ORT DLLs beside exe) —
  ORT provider resolution explicitly uncovered (no scan run, no
  model packs placed).
- (b) cold open: PASS. (c) single instance: PASS.
- (d) window state: PASS. Trip 1 (SetWindowPos 140,100 1280x800):
  outer 140,100-1420,900 and client screen 149,163-1411,891
  restored with **0px diff on all four edges of both rects**
  (was B=25). Trip 2 and trip 3 (untouched close→relaunch): 0px
  on all edges again (sidecar byte-stable; no compounding).
  Maximized is now a core gate `d-window-maximized`: PASS —
  IsZoomed true before/after, outer −9,−9-1929,1029 and client
  0,54-1920,1020 restored at 0px.
- (e) installer: SKIP-ENV — NOT verified (inspection only, makensis
  absent; no tools installed). Controller waiver recorded:
  **installer never exercised on this machine; NSIS script
  inspection-only** — Phase 4 known gap.
- Guards: PASS — guarded hub/settings SHAs and APPDATA settings
  SHA unchanged, no APPDATA sidecar created, spike folder
  listing/SHAs unchanged, zero leftover processes.

Baselines after the fix: desktop tests 311 passed (306 + 5 new
clamp/builder/legacy tests), workspace 65 passed / 2 ignored,
exactly the 2 pre-existing warnings.

**Known gaps (recorded in fix wave round 2, final review):**

- **Exe icon resource absent.** The ProgID `DefaultIcon`, the
  Start-menu shortcut icon, and the uninstall `DisplayIcon` all
  point at `"<exe>",0`, but the payload `vha-desktop.exe` carries
  no icon resource, so Explorer / file-association / shortcut /
  Add-Remove-Programs views show generic icons. The shipped
  `src-tauri/icons/icon.ico` is not included in the payload; it
  feeds only the NSIS installer wizard icons (build-time
  `MUI_ICON`) and, via the embedded copy, the working runtime
  window/tray icons.
- **Portable `portable` marker is a manual zip step.** No script
  in the branch writes the marker into the portable zip:
  `packaging/build-payload.ps1`'s header asserts "the zip step
  adds the marker", but no zip step exists (no `Compress-Archive`
  anywhere under `apps/vha-desktop`); the task21 gate added the
  marker only to its throwaway test copy. Without the marker a
  fresh zip (no beside-exe `settings.json` either) does not
  trigger portable detection and falls back to installed mode
  (APPDATA settings); portable locality for the zip edition
  depends on that manual marker step or on a seeded beside-exe
  `settings.json`.
- **Installer never verified** (SKIP-ENV above): makensis absent;
  the NSIS build/install/uninstall path has never been exercised
  on this machine. The waiver above stands.
- **Single-instance exit-code change (fix wave round 2) is
  unit-covered only.** The duplicate branch's hard-failure and
  failed-forward paths (exit 1, logged) changed after GUI
  verification; no GUI rerun was done in that wave — the Task 5
  GUI evidence stands for the happy-path forward (exit 0). The
  decision logic is covered by unit tests
  (`classify_mutex_outcome` / `duplicate_exit_code`).
