# PARITY — 旧シェルと現行ラインの対応資料

旧シェル（`src/` + `main.ts` / `node/`）の参照価値を、
現行ライン（`crates/vha-core` + `apps/vha-desktop`）へ
引き継ぐための対応表。旧ラインは退避（Task 30-32）で削除されるため、
残すべき情報はこの文書に集約する。各行は確認時点の `file:line` 証拠付き。

- スナップショット: 2026-12-25、ベースコミット `60bbe567`（検証時点）。改版時は再検証すること。

## 1. IPC チャンネル表

### ブリッジの仕組み（旧シェル）

- `node/preload.js:11-15` が `myElectron.sendToMain(channel, ...data)` /
  `receiveFromMain(channel, func)` を公開し、チャンネル名は文字列で自由に渡せる。
- レンダラ側は型なし `(window as any).myElectron` 経由（`src/` + `node/` の
  `.ts` 中で 100 行ヒットを確認）。送信元は全件列挙せず代表例を示す。
- メインプロセスの登録は4箇所:
  `main.ts:324` の `setUpIpcMessages`、`main.ts:326` の `setUpIpcForServer`、
  `main.ts:332` 以降の直登録、`node/main-ipc.ts:287` から呼ばれる
  `node/face/main-face.ts:489` の `registerFaceIpc`。

### チャンネル一覧（リクエスト方向）

| チャンネル | メイン側登録（receiver） | レンダラ送信元（代表例） |
|---|---|---|
| `just-started` | `main.ts:332` | `src/app/components/home.component.ts:1131` |
| `start-the-import` | `main.ts:367` | `src/app/components/home.component.ts:1153` |
| `system-open-file-through-modal` | `main.ts:438` | `src/app/components/home.component.ts:1139` |
| `load-this-vha-file` | `main.ts:459` | `src/app/components/home.component.ts:1135` |
| `cancel-current-import` | `main.ts:478` | `src/app/components/home.component.ts:1157` |
| `update-additional-extensions` | `main.ts:486` | `src/app/components/settings/settings.component.ts:191` |
| `system-messages-updated` | `main.ts:493` | （送信元は文字列リテラル参照のみ。本表では未確認） |
| `open-file` | `main.ts:500` | （レンダラ送信元は本表で未確認。なお同名の `app.on('open-file')` は `main.ts:213` に別途存在する） |
| `clear-recent-documents` | `main.ts:508` | `src/app/components/home.component.ts:1705` |
| `un-maximize-window` | `node/main-ipc.ts:28` | `src/app/components/home.component.ts:1170` |
| `minimize-window` | `node/main-ipc.ts:37` | `src/app/components/home.component.ts:1165` |
| `open-in-explorer` | `node/main-ipc.ts:46` | `src/app/components/home.component.ts:1641` |
| `please-open-url` | `node/main-ipc.ts:53` | `src/app/components/home.component.ts:1489` |
| `maximize-window` | `node/main-ipc.ts:60` | `src/app/components/home.component.ts:1173` |
| `open-media-file` | `node/main-ipc.ts:69` | `src/app/components/home.component.ts:1310`、`src/app/services/face.service.ts:414` |
| `open-media-file-at-timestamp` | `node/main-ipc.ts:82` | `src/app/components/home.component.ts:1446`、`src/app/services/face.service.ts:429` |
| `drag-video-out-of-electron` | `node/main-ipc.ts:98` | `src/app/components/home.component.ts:1010` |
| `select-default-video-player` | `node/main-ipc.ts:118` | `src/app/components/home.component.ts:1121` |
| `please-create-playlist` | `node/main-ipc.ts:146` | （レンダラ送信元は本表で未確認） |
| `delete-video-file` | `node/main-ipc.ts:171` | `src/app/components/home.component.ts:2466` |
| `replace-thumbnail` | `node/main-ipc.ts:212` | `src/app/components/home.component.ts:1097` |
| `choose-input` | `node/main-ipc.ts:236` | `src/app/components/home.component.ts:1143`、`src/app/components/statistics/statistics.component.ts:282` |
| `reconnect-this-folder` | `node/main-ipc.ts:251` | `src/app/components/statistics/statistics.component.ts:287` |
| `stop-watching-folder` | `node/main-ipc.ts:265` | `src/app/components/statistics/statistics.component.ts:317` |
| `start-watching-folder` | `node/main-ipc.ts:273` | `src/app/components/statistics/statistics.component.ts:325`、`src/app/components/statistics/statistics.component.ts:214` |
| `add-missing-thumbnails` | `node/main-ipc.ts:282` | （レンダラ送信元は本表で未確認） |
| `face-scan-request` | `node/main-ipc.ts:292` | `src/app/services/face.service.ts:225` |
| `clean-old-thumbnails` | `node/main-ipc.ts:299` | `src/app/components/statistics/statistics.component.ts:309` |
| `choose-output` | `node/main-ipc.ts:318` | `src/app/components/home.component.ts:1147` |
| `try-to-rename-this-file` | `node/main-ipc.ts:332` | （レンダラ送信元は本表で未確認） |
| `close-window` | `node/main-ipc.ts:371` | `src/app/components/home.component.ts:1182` |
| `face-get-model-status` | `node/face/main-face.ts:490` | `src/app/services/face.service.ts:202` |
| `face-get-index` | `node/face/main-face.ts:494` | `src/app/services/face.service.ts:206` |
| `face-get-person-faces` | `node/face/main-face.ts:498` | `src/app/services/face.service.ts:211` |
| `face-set-face-excluded` | `node/face/main-face.ts:502` | `src/app/services/face.service.ts:221` |
| `face-settings-updated` | `node/face/main-face.ts:527` | `src/app/services/face.service.ts:442` |
| `face-recluster` | `node/face/main-face.ts:543` | `src/app/services/face.service.ts:229` |
| `face-attributes-request` | `node/face/main-face.ts:551` | `src/app/services/face.service.ts:233` |
| `face-rename-person` | `node/face/main-face.ts:556` | `src/app/services/face.service.ts:237` |
| `face-set-person-hidden` | `node/face/main-face.ts:562` | `src/app/services/face.service.ts:241` |
| `face-merge-persons` | `node/face/main-face.ts:573` | `src/app/services/face.service.ts:246` |
| `face-split-person` | `node/face/main-face.ts:585` | `src/app/services/face.service.ts:251` |
| `face-move-groups` | `node/face/main-face.ts:597` | `src/app/services/face.service.ts:256` |
| `face-set-person-representative` | `node/face/main-face.ts:612` | `src/app/services/face.service.ts:261` |
| `face-download-models` | （旧シェルには receiver なし。現行ライン専用） | `src/app/services/face.service.ts:448` |
| `face-download-cancel` | （旧シェルには receiver なし。現行ライン専用） | `src/app/services/face.service.ts:452` |
| `latest-gallery-view` | `node/server.ts:48`（`setUpIpcForServer` `node/server.ts:46`） | `src/app/components/home.component.ts:564` |
| `start-server` | `node/server.ts:67` | `src/app/components/home.component.ts:2798` |
| `stop-server` | `node/server.ts:74` | `src/app/components/home.component.ts:2807` |

### 返信チャンネル（メイン → レンダラ、代表例）

| 返信チャンネル | メイン側送信 | レンダラ受信 |
|---|---|---|
| `settings-returning` | `main.ts:355` | （`just-started` 応答） |
| `file-not-found` | `node/main-ipc.ts:74`、`node/main-ipc.ts:89` | — |
| `file-deleted` | `node/main-ipc.ts:204` | — |
| `thumbnail-replaced` | `node/main-ipc.ts:225` | — |
| `input-folder-chosen` / `output-folder-chosen` / `old-folder-reconnected` | `node/main-ipc.ts:242` / `:324` / `:257` | — |
| `preferred-video-player-returning` | `node/main-ipc.ts:135` | — |
| `rename-file-response` | `node/main-ipc.ts:365` | — |
| `face-model-status-returning` | `node/face/main-face.ts:491`、`:537` | `src/app/services/face.service.ts:120` |
| `face-index-returning` | `node/face/main-face.ts:495` ほか複数 | `src/app/services/face.service.ts:139` |
| `face-person-faces-returning` | `node/face/main-face.ts:499`、`:519` | `src/app/services/face.service.ts:169` |
| `face-index-updated` | （メイン側送信は `notifyFaceIndexUpdated` 経由） | `src/app/services/face.service.ts:165` |
| `face-download-progress` | （現行ライン専用） | `src/app/services/face.service.ts:124` |
| `remote-ip-address` | `node/server.ts:234` | — |

## 2. Face 関数対応表（exact-name ペア）

旧: `node/face/cluster.ts` / 現行: `crates/vha-core/src/face_cluster.rs`

| 旧シェル関数 | 現行ライン関数 | 備考 |
|---|---|---|
| `dot`（`node/face/cluster.ts:19`） | `dot`（`crates/vha-core/src/face_cluster.rs:12`） | 戻り値 `number` → `f64` |
| `groupWithinVideo`（`node/face/cluster.ts:61`） | `group_within_video`（`crates/vha-core/src/face_cluster.rs:45`） | 閾値比較 `>= threshold`（旧 `:66` / 新 `:58`） |
| `collectGroupItems`（`node/face/cluster.ts:122`） | `collect_group_items`（`crates/vha-core/src/face_cluster.rs:240`） | 新側に `collect_stored_groups`（`face_cluster.rs:165`）と `rep_item` / `rep_embedding`（`:271` / `:274`）あり |
| `clusterGlobalGroups`（`node/face/cluster.ts:177`） | `cluster_global_groups`（`crates/vha-core/src/face_cluster.rs:282`） | 閾値比較（旧 `:205` / 新 `:311`） |
| `clusterizeIndex`（`node/face/cluster.ts:279`） | `clusterize_index`（`crates/vha-core/src/face_cluster.rs:393`） | 旧 `:311` → 新 `:442` で全域クラスタを呼ぶ |
| `personGroupKeys`（`node/face/cluster.ts:571`） | `person_group_keys`（`crates/vha-core/src/face_cluster.rs:710`） | — |
| `mergePersonsInIndex`（`node/face/cluster.ts:629`） | `merge_persons_in_index`（`crates/vha-core/src/face_cluster.rs:794`） | — |
| `splitPersonInIndex`（`node/face/cluster.ts:670`） | `split_person_in_index`（`crates/vha-core/src/face_cluster.rs:858`） | — |
| `moveGroupsInIndex`（`node/face/cluster.ts:724`） | `move_groups_in_index`（`crates/vha-core/src/face_cluster.rs:918`） | — |
| `setPersonRepresentativeInIndex`（`node/face/cluster.ts:800`） | `set_person_representative_in_index`（`crates/vha-core/src/face_cluster.rs:983`） | — |

補足:
- `meanVec`（`node/face/cluster.ts:27`）と `l2normalize`（`node/face/cluster.ts:41`）は
  現行ライン側で非公開（private）の `mean_vec`（`face_cluster.rs:22`）/
  `l2normalize`（`face_cluster.rs:91`）に対応する。
- 現行ライン側のみの補助: `parse_int_prefix`（`crates/vha-core/src/face_cluster.rs:354`）。

### 閾値 0.5 の所在（2系統）

閾値 `0.5` は2系統あり、混同しないこと。両系統ともクラスタ関数の引数
（`threshold` / `threshold: f64`）として渡される（旧 `node/face/cluster.ts:61`、`:177` /
新 `face_cluster.rs:48`、`:282`）。

**A. 全域クラスタ用（設定駆動）**: 設定値 `clusterThreshold` が供給源。

| 側 | 所在 |
|---|---|
| 旧シェル（メイン） | `node/main-globals.ts:39`（`clusterThreshold: 0.5`、コメント「decision D5: T_global = 0.50」） |
| 旧シェル（レンダラ） | `src/app/services/face.service.ts:16`（`DEFAULT_FACE_SETTINGS.clusterThreshold: 0.5`） |
| 現行ライン | `crates/vha-core/src/face.rs:49`（`default_face_settings` の `"clusterThreshold": 0.5`）。読込は `crates/vha-core/src/face_infer.rs:1296`、`:1435`（フォールバック `0.5`） |

使用箇所（旧）: `node/face/main-face.ts:132`、`:312`、`:379`、`:380` ほか
`node/face/face-store.ts:253`。
現行ラインのテストでも `0.5` を使用（`crates/vha-core/src/face_cluster.rs:1024`、`:1037`）。

**B. 動画内グルーピング用（定数）**: 設定とは独立した定数。設定値では変えられない。

| 側 | 所在 |
|---|---|
| 旧シェル | `node/face/face-types.ts:226` の `WITHIN_VIDEO_THRESHOLD = 0.5`。使用は `node/face/face-scan.ts:232`（`groupWithinVideo(..., WITHIN_VIDEO_THRESHOLD)`） |
| 現行ライン | 定数名はなく、呼出側にリテラル `0.5` を直書き（`crates/vha-core/src/face_infer.rs:1193` の `group_within_video(&embeddings, &qualities, 0.5)`）。設定値 `clusterThreshold` は使わない |

このため「閾値を変えたい」場合は系統を確認すること。A は設定で変更可、B はコード変更が必要。

## 3. Extract / Metadata 対応と差分チェックリスト

### 対応表

| 処理 | 旧シェル | 現行ライン（`crates/vha-core/src/media.rs`） |
|---|---|---|
| メタデータ取得 | `extractMetadataAsync`（`node/main-support.ts:469`）。コマンド文字列は `node/main-support.ts:474` | `extract_metadata`（`media.rs:341`）。引数配列は `media.rs:348-360` |
| サムネイル+フィルムストリップ+クリップ一括 | `extractAll`（`node/main-extract.ts:265`） | `extract_all`（`media.rs:772`） |
| サムネイル引数生成 | `extractSingleFrameArgs`（`node/main-extract.ts:46`、使用は `:310`） | `media.rs:826-838` にインライン |
| フィルムストリップ引数生成 | `generateScreenshotStripArgs`（`node/main-extract.ts:107`、使用は `:333`） | `media.rs:848-872` にインライン |
| プレビュークリップ引数生成 | `generatePreviewClipArgs`（`node/main-extract.ts:155`、使用は `:358`） | `media.rs:879-907` にインライン |
| クリップサムネイル引数生成 | `extractFirstFrameArgs`（`node/main-extract.ts:198`、使用は `:381`） | `media.rs:914-927` |
| タイムアウト式 | `setExtractionDurations`（`node/main-extract.ts:425`、式は `:448-453`） | `extraction_timeouts`（`media.rs:721`、式は `:739-744`） |
| 実行と打ち切り | `spawn_ffmpeg_and_run`（`node/main-extract.ts:517`、キルは `:530-536`） | `run_ffmpeg`（`media.rs:699`）→ `run_process`。前置引数は `ffmpeg_args`（`media.rs:688`） |
| スケール+パッド文字列 | `scaleAndPadString`（`node/main-extract.ts:501`） | `scale_and_pad`（`media.rs:682`） |
| サムネイル置換 | `replaceThumbnailWithNewImage`（`node/main-extract.ts:476`、固定 `1000` ms は `:492`） | 写真資産抽出は `media.rs:792-794` の分岐（現行ライン拡張） |

### ハッシュ互換（重要）

現行ラインは旧シェルのハッシュ値を再現して既存資産（サムネイル等）を再利用する:
`media.rs:277`「Match VHA's existing hash so hubs can reuse thumbnails generated by Electron」
（原文ママ）。実装は `hash_file`（`media.rs:278`）で、サンプル採取・十六進文字列化・
MD5 化まで旧側 `node/main-support.ts` の `hashFileAsync` と一致させる意図が
テスト（`media.rs:1322-1339`）にも明記されている。

### 資産種別ごとの差分チェックリスト

| 資産 | 引数・処理の一致点 | 差分（現行ライン側の変更） |
|---|---|---|
| メタデータ | `-of json -show_streams -show_format -select_streams V`（旧 `node/main-support.ts:474` / 新 `media.rs:353-358`） | 新は `-v error` を追加（`media.rs:351-352`）し、30 秒タイムアウト（`media.rs:361`）を付与。旧はタイムアウトなしの文字列コマンド実行（`node/main-support.ts:474-476`）。旧は失敗時に引数なしで `reject()`（`:478`）、新は理由付きエラー文字列を返す（`media.rs:366-368`） |
| サムネイル | `-ss duration/10 -frames 1 -q:v 2 -vf scale_and_pad` は旧（`node/main-extract.ts:55-62`）と新（`media.rs:827-836`）で一致 | 新は実行前に `-nostdin -y -loglevel error` を前置（`media.rs:688-697`）し、出力存在を検証（`media.rs:843-845`）。旧は終了イベントで成功扱い（`node/main-extract.ts:550-555`） |
| フィルムストリップ | 複数入力 + `filter_complex` + `hstack=inputs=N`（旧 `node/main-extract.ts:128-139` / 新 `media.rs:853-872`） | 前置引数と出力存在検証はサムネイルと同様（`media.rs:873-876`） |
| プレビュークリップ | `-ss <t> -t <snippet> -i ...` + `concat=n=..:v=1:a=1` + `scale=-2:<clipHeight>`（旧 `node/main-extract.ts:171-186` / 新 `media.rs:884-907`） | 前置引数と出力存在検証は同様（`media.rs:908-911`）。`clipSnippets === 0` のとき生成しない条件も両側一致（旧 `node/main-extract.ts:345-346` / 新 `media.rs:879`） |
| クリップサムネイル | `-ss 0 -frames 1 -f image2`（旧 `node/main-extract.ts:203-209` / 新 `media.rs:917-926`） | 前置引数と出力存在検証は同様（`media.rs:928-934`） |
| タイムアウト式 | 係数 `500` / `350` / `350` / `400` と高さ・解像度ファクタ（旧 `node/main-extract.ts:438-453`） | 新も同一式（`media.rs:731-744`）。ただし新は最小 1ms で丸める（`media.rs:737`） |

打ち切り方式の差分に注意: 旧は制限時間超過時にプロセスを kill して `false` を返し
（`node/main-extract.ts:530-536`）、終了コードにかかわらず `exit` で `true` を返す（`:550-555`）。
新は非ゼロ終了をエラーとして伝播し（`media.rs:714-718`）、出力を確認できなければ失敗とする。

## 4. Settings デフォルト 3箇所（FaceSettings）

同一の10項目が3箇所に重複定義されている:

| 項目 | 旧シェル（メイン） `node/main-globals.ts:33-44` | 旧シェル（レンダラ） `src/app/services/face.service.ts:10-21` | 現行ライン `crates/vha-core/src/face.rs:42-55` |
|---|---|---|---|
| `enabled` | `false`（`:34`） | `false`（`:11`） | `false`（`:44`） |
| `modelPack` | `'quality'`（`:35`） | `'quality'`（`:12`） | `"quality"`（`:45`） |
| `maxFramesPerVideo` | `60`（`:36`） | `60`（`:13`） | `60`（`:46`） |
| `sampleIntervalSec` | `30`（`:37`） | `30`（`:14`） | `30`（`:47`） |
| `minFaceSizePx` | `40`（`:38`） | `40`（`:15`） | `40`（`:48`） |
| `clusterThreshold` | `0.5`（`:39`） | `0.5`（`:16`） | `0.5`（`:49`） |
| `autoScanNew` | `true`（`:40`） | `true`（`:17`） | `true`（`:50`） |
| `attributesEnabled` | `false`（`:41`） | `false`（`:18`） | `false`（`:51`） |
| `attributeSamplesPerGroup` | `5`（`:42`） | `5`（`:19`） | `5`（`:52`） |
| `provider` | `'auto'`（`:43`） | `'auto'`（`:20`） | `"auto"`（`:53`） |

- レンダラ側コメント `src/app/services/face.service.ts:8-9` は
  「mirror of node/main-globals.ts」と明記。
- 現行側コメント `crates/vha-core/src/face.rs:41` は
  「Defaults identical to GLOBALS in node/main-globals.ts」と明記し、
  `face_settings_with_defaults`（`crates/vha-core/src/face.rs:59`）が
  保存値で欠けたキーを補う。今後は現行ライン側を単一の出典とする。

## 5. Settings キーの所在

### 旧シェルのカタログ

`src/app/common/settings-buttons.ts` に集中管理されていた:

- キー一覧（union 型 `SettingsButtonKey`）: `src/app/common/settings-buttons.ts:3-101`
- グループ定義 `SettingsButtonsGroups`（16グループ）: `src/app/common/settings-buttons.ts:105-237`
- タブ構成 `SettingsMetaGroup` / `SettingsMetaGroupLabels`: `:240-281`
- キーごとの表示情報・初期値 `SettingsButtons`: `:285-1033`

### 現行ラインの所在

- コア側 `crates/vha-core/src/settings.rs` は汎用の JSON 読み書きのみ
  （`load` は `settings.rs:7`、`save` は `:19`。オブジェクトでないペイロードは `:20-22` で拒否）。
  キーの意味づけは持たない。
- 実際のキーはデスクトップ UI 層（`apps/vha-desktop`）側で解釈される。例:
  `wizardOptions` は `apps/vha-desktop/src/wizard.rs:127-129`（`WizardOptions::from_settings`）、
  ウィンドウ状態の sidecar は `apps/vha-desktop/src/window_state.rs`、
  画面表示用スクリーンショット設定は `apps/vha-desktop/src/statistics.rs:219` 付近。
- 棚卸し方法: `apps/vha-desktop/src` と `crates/vha-core/src` で
  `settings.get("` / `"wizardOptions"` 等のキー文字列リテラルを検索する。
  旧カタログとのキー単位の対応表は本資料では作らない（移行時に個別確認）。

## 6. Do-not-copy セキュリティ一覧（旧シェルの負債）

現行ラインへ持ち込んではならない既知の弱点:

| 項目 | 所在 | 内容 |
|---|---|---|
| 警告の無効化 | `main.ts:57` | `ELECTRON_DISABLE_SECURITY_WARNINGS = 'true'` |
| `nodeIntegration: true` | `main.ts:137` | レンダラから Node へ直接到達可能だった |
| `allowRunningInsecureContent: true` | `main.ts:138` | 混在コンテンツ許可 |
| `webSecurity: false` | `main.ts:139` | ローカルファイル表示のために無効化（コメント原文あり） |
| `process` 全体の公開 | `node/preload.js:3` | `contextBridge.exposeInMainWorld('process', process)` |
| 任意チャンネルのブリッジ | `node/preload.js:13-15` | `sendToMain(channel, ...)` / `receiveFromMain(channel, func)` が文字列チャンネルを無検証で通す |
| 型なしレンダラ参照 | `src/` 全体（例 `src/app/services/face.service.ts:120` ほか） | `(window as any).myElectron` を約100行で使用。チャンネル名・引数形の検証なし |

なお `main.ts:141` の `contextIsolation: true` はブリッジ動作に必要な設定として
併記されていたが、上記と組み合わせても安全とは言えない。現行ラインでは
型付きブリッジ（`src/typings.d.ts:21` の `DesktopIpcBridge`）と
許可リスト方式に置き換わっている。

## 7. 未テスト領域と現行ラインのテスト所在

### 旧シェル

- `*.spec.ts` / `*.test.*` はリポジトリ内に 0 件（glob で確認）。
  中でも次はテストなしの参照実装であり、特性テスト（characterization test）の
  出典としてのみ使うこと:

| 領域 | 出典（純粋関数中心） |
|---|---|
| 抽出（引数生成・タイムアウト式） | `node/main-extract.ts:46`、`node/main-extract.ts:107`、`node/main-extract.ts:155`、`node/main-extract.ts:198`、`node/main-extract.ts:425`、`node/main-extract.ts:501` |
| メタデータ・ハッシュ | `node/main-support.ts:469`（および同ファイルのハッシュ処理） |
| Face クラスタ | `node/face/cluster.ts:19`、`node/face/cluster.ts:61`、`node/face/cluster.ts:177`、`node/face/cluster.ts:279` ほか第2節の各関数 |

### 現行ラインの既存テスト（特性の固定先）

| 領域 | テスト | 内容 |
|---|---|---|
| メディア全般 | `crates/vha-core/src/media.rs:1301`（`mod tests`） | ファイル名整形とスケール文字列（`:1304`）、ハッシュ互換（`:1322`）、スキャン（`:1341`）、対応拡張子（`:1377`）、開けるパスの許可リスト（`:1384`）、写真スキャン（`:1408`） |
| Face クラスタ | `crates/vha-core/src/face_cluster.rs:1011-1012`（`#[cfg(test)] mod tests`） | `clusterize_keeps_attributes_when_a_persons_group_set_is_unchanged`（`:1019`）1件のみ。関数ペアごとの網羅は今後の課題 |
| Settings 保存 | `crates/vha-core/src/settings.rs:29-30`（`#[cfg(test)] mod tests`） | 非オブジェクト拒否（`:42`）、欠落ファイル（`:57`）、不正 JSON（`:66`）、往復保存（`:80`） |

## 使い方

- 旧ラインの挙動を現行ラインへ寄せ直すときは、まず本表で両側の `file:line` を確認し、
  差分が「意図した改善」か「偶発的なずれ」かを切り分ける。
- 旧ライン削除後も本資料は残る。`file:line` は削除時点のスナップショットであり、
  改版時は再確認すること。
