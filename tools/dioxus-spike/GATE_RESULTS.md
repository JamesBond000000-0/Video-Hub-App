# Phase 1A Entry Gates — ゲート結果（実行中の記録）

ステータス: **作成中**。本ファイルは Phase 1A ゲートの実行記録であり、土台は Task 4
（本番保存方式の流用範囲の確定）で作成した。閉じる時保存方式などの最終判定は
Task 5 で確定する（本ファイルの末尾「Phase 1A ゲート判定」参照）。Task 4 の時点で
方式の合否を先取りしていない。

## 項目1: 決定的再表示プロトタイプ（Task 1）— 判定は Task 5

- 結果の要約（Task 1 報告より）: ステータスは DONE_WITH_CONCERNS。GUI 試行20回のうち
  合格17回・失敗3回であり、brief の合格条件（20回すべて合格）には該当しない。
- 方式: wry イベントハンドラ入口での `pending_reshow` による再表示＋別スレッドからの
  起床（詳細は Task 1 報告）。
- 証跡・詳細: `.superpowers\sdd\2026-12-13-dioxus-phase1a-entry-gates\task-1-report.md`、
  `task1-trial-results.jsonl`、`task1-shots\`、代表証跡
  `tools/dioxus-spike/results/06-reshow-idle.png`。コミット `30e9791c`。
- **判定（Task 5 で確定）: TBD**。本項目の記録は証跡ポインタの転記であり、方式採用の
  可否はここでは判定しない。

## 項目2: トレイ Quit 併設プロトタイプ（Task 2）— 判定は Task 5

- 結果の要約（Task 2 報告より）: ステータスは DONE_WITH_CONCERNS。最終検証は
  シナリオ3件すべて PASS（(a) 正常時の tray Quit で保存→終了、(b) 保存失敗時に留まり
  修正後に終了、(c) ×閉じ後に tray 左クリックで前面化）。
- 方式上の注記: brief 指定の `use_tray_menu_event_handler` は dioxus-desktop 0.7.10 では
  発火しないため（menubar 先行登録と muda の単一 OnceCell の衝突を crate ソースで確認）、
  `use_muda_event_handler` で代用した（詳細は Task 2 報告）。
- 証跡・詳細: `.superpowers\sdd\2026-12-13-dioxus-phase1a-entry-gates\task-2-report.md`、
  `task2-trial-results.jsonl`、`task2-shots\`、証跡
  `tools/dioxus-spike/results/07-tray-quit.png`。コミット `7ae6d1e8`。
- **判定（Task 5 で確定）: TBD**。Task 1 の方式と合わせて Task 5 で finalize する。

## 参考: ハブメディア解決の単一化（Task 3）

- spike 側でメディア解決を単一リゾルバに集約しテストを追加した記録:
  `.superpowers\sdd\2026-12-13-dioxus-phase1a-entry-gates\task-3-report.md`、
  コミット `6d04721b` および `7ac95b36`。本ファイル（Task 4）の範囲外だが、Task 5 の
  最終化時に参照する。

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
| 4 | `face.rs:880-904`（`set_video_inner` 内の追記） | 埋め込みベクトル `embeddings.bin` | `OpenOptions::create+append`（`face.rs:880-884`）で各顔分を `write_all`（`face.rs:900-902`）し、件数を進めてから（`face.rs:904`）必要なら `save_index`（`face.rs:946-947`） | fsync なし。追記とインデックス保存の間が空くため、異常終了時は未参照の末尾レコードが残りうる（読み込み側はファイル長の切り捨てで件数を数える、 `face.rs:458-460`） | **方式維持＋ fsync 追加** — バイナリ全体の原子置換は巨大ファイルには不向きなため追記のまま、append 後に `sync_all` してからインデックスを保存する順序を保証する |

#### ダウンロードして配置するモデル（検証付きで既存動作モデルを壊さない設計が既にある）

| # | 保存箇所（file:line） | 対象 | 現在の方式 | 耐久性・バックアップ | フェーズ1Bの方針と理由 |
|---|---|---|---|---|---|
| 5 | `model_download.rs:103-161`（`download_file`） | ダウンロードファイル（buffalo zip 一時ファイル、LVFace 本体等） | `.part` 拡張子の一時ファイル（`model_download.rs:103-104`）へストリーミング書き込み（`model_download.rs:131-134`）、サイズと期待 SHA-256 を検証してから（`model_download.rs:144-158`）`drop(file)` の後に `fs::rename`（`model_download.rs:159-161`）。失敗・キャンセル時は `.part` を除去（`model_download.rs:107-110,118-134`） | ハッシュ検証で内容の完全性は担保されるが、rename 前に fsync しないため「検証成功後に rename し、電源断で中身が消える」余地が残る。`.bak` はない | **方式維持＋ fsync 追加** — `.part`→検証→rename の形は正しく、大きなファイルのストリーム書き込みにも合っているため、`drop` 前に `sync_all`（必要なら親ディレクトリ同期）だけ足す |
| 6 | `model_download.rs:201-210`（`extract_zip_entries`） | zip から展開したモデルファイル群 | `.tmp-<name>` へコピーし（`model_download.rs:202-207`）、ブロックを抜けてファイルを閉じた後に `fs::rename`（`model_download.rs:209-210`） | fsync なし、`.bak` なし。ただし zip 自体は検証済み（#5）で、失敗時に既存モデルを切り捨てない意図はコメント（`model_download.rs:166-170`）に明記 | **方式維持＋ fsync 追加** — #5 と同じく、rename 前に書き込みハンドルの `sync_all` を足すだけで既存の「壊さない」性質を保てる |
| 7 | `model_download.rs:271-272`（`ensure_lvface_detector` の `fs::copy`） | lvface フォルダの検出器 `det_10g.onnx` のコピー | `fs::copy` で直接書き（`model_download.rs:269-272`）。ただし呼び出しは宛先ファイルが存在しない場合のみ（`model_download.rs:259-262` の早期 return） | 一時ファイル・fsync・`.bak` なし。ただし通常経路では上書き対象の既存ファイルがない | **そのまま流用** — 既存の正常ファイルを上書きする経路がないため、壊すリスクは形式的には小さい（コピー元も再入手可能） |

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

## Phase 1A ゲート判定（Task 5 で確定）

- **総合判定: TBD**（Task 5 で確定する）
- 項目1（決定的再表示）: TBD — 証跡は本ファイル「項目1」参照。
- 項目2（トレイ Quit 併設）: TBD — 証跡は本ファイル「項目2」参照。
- 項目3（本番保存方式の流用範囲）: Task 4 完了。本章の棚卸し表と失敗注入テスト設計を
  フェーズ1B の作業入力とする（ゲートの合否判定そのものは Task 5）。
