# tailvision

AI エージェントに「実機の画面」を見せ、「指」を貸す装置。

> **状態 (2026-10-07):** 開発中。ビルド・単体テスト・SD イメージ生成までは
> 動くが、実機での確認(カメラ撮影、実写での画面検出、USB ガジェット、
> ホットスポット)はまだ。

Raspberry Pi Zero W(または Zero 2 W、LicheeRV Nano W)にカメラモジュールを載せて開発中のボードの液晶に向け、
そのボードの USB ポートにタッチパネルとキーボードとして挿さる
(デバッグ用に USB Ethernet とシリアルコンソールを足せる)。AI エージェント(Claude Code など MCP を話すもの)が `take_screenshot`
を呼ぶとパネルに実際に描かれているものが見え、`tap` で見たものを押せる。
描画の崩れ、色、フォント、起動直後の状態など、ホスト側のスクリーンショットでは
分からないものが分かる。HDMI 出力の無い機器向けの NanoKVM、映像はカメラ、
入力は USB、と思えばよい。

```
AI エージェント ──(Tailscale / HTTP)──▶ Pi Zero W / LicheeRV Nano W: tailvision ──(CSI)──▶ カメラモジュール ──▶ 対象の液晶
                                            │     └──(USB ケーブル 1 本)──▶ 対象機: タッチ + キーボード + 給電
PC ──(USB、同じケーブル)──▶ セットアップ: 名前、Wi-Fi、Tailscale(Chrome/Edge の設定ページ、または端末)
```

## 特徴

- Rust 製の静的バイナリ 1 本。Python も OpenCV も C ライブラリも要らない。
- MCP は Streamable HTTP の `/mcp`。アクセスキーは初回起動で自動生成され、
  カメラがネットワークに無防備になることはない。
- USB ケーブル越しにセットアップできる。PC に挿すと本機はシリアルポートにも
  なり、設定ページ(<https://signal-slot.github.io/tailvision/>、Chrome か Edge)
  か任意の端末プログラムで、名前、Wi-Fi、Tailscale を設定する。PC はその間ずっと
  自分のネットワークのまま。
- `/` には同じ設定のページがあり、tailnet からはパスワードなしで開く。
- Tailscale 内蔵。どこからでも名前で届く。
- 基板の緑 LED で状態が分かる。

## MCP ツール

| Tool              | 戻り値 | 内容                                                           |
| ----------------- | ------ | -------------------------------------------------------------- |
| `take_screenshot` | image + text | フレームから液晶を見つけ、透視補正して画面だけを JPEG で返す。テキストには大きさ、四隅、フレーム中で画面が占める割合 |
| `capture_debug`   | image + text | カメラのフレームに、見つけた画面すべての枠を黄色で左から順に番号付きで描き、`take_screenshot` が使う枠を緑で描いたもの(大きい点が左上)。テキストには番号付きの画面それぞれの四隅(`screen N: TL=… BL=…`、フレームの画素で 0.1 px 単位)。`screen=N` や `manual_corners` に使える |
| `tap`             | text   | 直前の `take_screenshot` 画像の画素座標で画面を触る            |
| `swipe`           | text   | 直前のスクリーンショット上の 2 点間をドラッグ                  |
| `type_text`       | text   | USB キーボードで ASCII 文字列を打つ(US 配列。`\n` は Enter、`\t` は Tab、それ以外の文字は飛ばす) |
| `calibrate_camera`| image + text | フォーカス・露出・WB を 1 回測って固定(`lock=false` で解除)。広角モジュールではレンズ歪みも |
| `press_key`       | text   | 修飾キー付きで 1 キー。`enter`、`ctrl`+`c`、`f5` など          |
| `list_formats`    | text   | UVC カメラのピクセルフォーマットと解像度。CSI モジュールのセンサーとモード |
| `record`          | text + image | 画面を 1〜60 秒、H.264 の MP4 として撮りグリッチ検出を走らせる(CSI カメラのみ)。[録画](#録画とグリッチ検出)を参照 |

サーバーの MCP instructions には、エージェントがこれらで機器を操作する手順が
書いてある。スクリーンショット、操作、もう一度スクリーンショット。座標は直前の
スクリーンショットの画素。検出が外れるとき(暗い画面、フレームからはみ出す画面、
ベゼルのシール)の対処。キーは機器の入力メソッドを通ること。
`take_screenshot` は毎回画面を検出し直す(カメラは固定でなくてよい)。
パラメータ(`capture_debug` も `raw` 以外は同じ):
`raw=true` でカメラのフレーム全体、
`reuse_detection=true` で前回の 4 隅を使い回す(固定なら速い)、
`screen=N` で視野内の複数の画面から 1 つを選ぶ(番号は `capture_debug` の
描画と同じで 1 が最も左。すべての画面を探すので遅い)、
`region=[x0,y0,x1,y1]` は `capture_debug` のフレームの画素で指定する大まかな
枠で、その中で画面を検出する、
`manual_corners=[[x,y],...]`(4 点、順不同、`capture_debug` の画素)で検出を上書き、
`output_width`/`output_height`、
`margin_ratio`(-0.5..0.5、既定 0)、`rotation_degrees`(0、90、180、270、既定 0)、
`flip_horizontal`、`flip_vertical`、`min_area_ratio`(既定 0.05)、
および撮影側の `width`/`height`(セットで指定。既定はカメラの最大サイズ)、
`skip_frames`(既定 10)、`quality`(既定 85)。

画像はカメラから見えたままの向きで返す。カメラはどんな角度で持ってもよく、
呼び出しの間に動いてもよい。本機は上下を推定せず、保存された向きの設定も
ない。向きの判断は画像を見るエージェントが行い、文字が横や逆さなら
`rotation_degrees` を付けて撮り直す。タップとスワイプの座標は、どの回転で
あれエージェントが受け取った画像の座標なので、ずれない。

検出は「最も液晶らしい凸四角形」を探す。候補は直線エッジ、明暗マスク、明るい
UI 要素の広がりから作り、縦横比、大きさ、表示内容をどれだけ含むか、枠に沿って
本物の明るさの段差があるか、で採点する。黒い机の上の暗いパネルでベゼルが
見えない場合が難しく、そのときは表示内容の範囲になる。`capture_debug` で確認し、
外れるときは `manual_corners` を使う。

タッチの座標はエージェントが受け取った画像の画素なので、カメラのことを
何も知らなくても「見て、決めて、押す」ができる。本機が検出した 4 隅を通して
対象機のタッチ座標に変換する(`frame_coords=true` なら `capture_debug` の
生フレームの画素でも指定できる)。`tap` は `x`、`y`(直前の `take_screenshot` 画像の画素)を取り、指を `hold_ms`(既定 60、最大
10000)ミリ秒押し続ける。`hold_ms=800` で長押し。`swipe` は `x1`、`y1`、
`x2`、`y2` と `duration_ms`(既定 300、50..10000 に丸める)を取る。
`type_text` は `text`(表示可能な ASCII。`\n` は Enter、`\t` は Tab、それ以外は
飛ばす)を取る。`press_key` は `key`(1 文字、または `enter`、`esc`、`tab`、`backspace`、
`space`、`up`、`down`、`left`、`right`、`home`、`end`、`pageup`、
`pagedown`、`delete`、`f1`..`f12`)と `modifiers`(`ctrl`、`shift`、`alt`、
`gui` を `+` でつなぐ)を取る。`tap`、`swipe`、`type_text`、`press_key` は
USB ガジェットが動いていない(`--no-gadget`、または USB デバイスコントローラが
ない)と失敗する。

カメラは 2 系統。CSI カメラモジュールは libcamera(`rpicam-still`)経由で、
露出・ホワイトバランス・AF が `--csi-settle-ms`(既定 1.5 秒)で安定するのを
待つ。UVC ウェブカメラは V4L2 経由(MJPEG はハフマンテーブルを補って
そのまま、YUYV は Pi でエンコード、最初の `skip_frames` フレームは捨てる)。
`--camera auto` は libcamera がカメラを見つければ CSI を選ぶ。

## HTTP エンドポイント

| パス          | 内容                                                        |
| ------------- | ----------------------------------------------------------- |
| `/`           | 設定ページ                                                  |
| `/screen.jpg` | 検出した画面。`?ow=800&oh=600&reuse=1` と、`/shot.jpg` と同じ `w`、`h`、`skip`、`q` |
| `/debug.jpg`  | 検出した枠を描いたカメラのフレーム。クエリは `/screen.jpg` と同じ |
| `/shot.jpg`   | 生フレーム。`?w=1280&h=720&skip=10&q=85`。curl やブラウザ用 |
| `/mcp`        | MCP(Streamable HTTP)                                      |
| `/record.mp4`、`/recordings/<id>/<file>` | 録画とダウンロード。[録画](#録画とグリッチ検出)を参照 |
| `/api/state`(GET)、`/api/wifi/join`、`/api/wifi/forget`、`/api/wifi/rescan`、`/api/go-online`、`/api/cancel`、`/api/hostname`、`/api/tailscale/key`、`/api/tailscale/login`、`/api/tailscale/logout`、`/api/key/generate`(POST) | 設定ページ自身が呼ぶもの。ページと同じく、ホットスポットと tailnet からしか開かない |
| その他        | tailnet からは `/` に、ホットスポットからは `http://<hostname>.local/` にリダイレクト。それ以外のクライアントは 403(`/mcp`、`.jpg`、`/record.mp4`、`/recordings/` はアクセスキーなしだと 401)。ホットスポットでは OS の接続確認(キャプティブポータル検出)もここに来るので、つないだ時点で「ネットワークにログイン」の画面に設定ページが開く |

ポートは 80(`--bind`)。

`/api/*` の POST はすべて `Content-Type: application/json` か、ヘッダ
`X-Tailvision: 1` が必要(どちらも別サイトのフォームからは送れない)。どちらも
なければ何も実行せずに拒否される(415)。本文を取る POST(`/api/wifi/join`、`/api/wifi/forget`、
`/api/hostname`、`/api/tailscale/key`)は JSON を読むので
`Content-Type: application/json` が必要。それ以外の Content-Type は拒否される(415)。
ほかは本文を取らない。応答は JSON。

`Host` ヘッダが本機を指していない要求(本機のホスト名とその `.local`、tailnet
の名前、`localhost`、本機自身のアドレスのどれでもないもの)は、DNS
リバインディング対策として 421 で拒否される。ホットスポットのクライアントには、
名前が OS の接続確認のものか、パスが本機の扱わないものなら、代わりに設定ページへの
リダイレクトを返す。

## 録画とグリッチ検出

`record` MCP ツールは、画面を `seconds`(1..60、既定 10)秒、H.264 の MP4 として
撮り、グリッチ検出を走らせます。数秒に 1 回起き、表示 1 フレームだけの
崩れやちらつきを捕まえるためです。録画中はカメラを占有します
(`take_screenshot` などほかのカメラ系ツールは待たされる)。
オプション: `seconds`、`fps`、`crop`(検出した画面だけを録る。既定 false)、
`mode`(`auto`、`full`、`fast`。下の表を参照。モードが 1 つの基板では無視され、
その旨が応答に載る)、`full_exposure`(既定 true)、`analyse`(既定 true)、
そして `take_screenshot` と同じ画面の選び方(`screen`、`region`、
`reuse_detection`、`manual_corners`、`min_area_ratio`)。応答はテキストのレポート、
`video.mp4` と `report.json` へのリンク、スコアの高い順に並べた最悪のイベント
(最大 3 件。レポートの各イベントに `frames` と `area_box` が付く)ごとの、前・中・後の
フレームのコンタクトシート(なければ 4 分割の静止画)。
CSI カメラモジュールが必要で、UVC ウェブカメラでは録画できません。

`fps` を省略すると、LicheeRV は選ばれたモードで出せる最高のレートで録ります。
`mode` が `auto`(既定)なら、画面が視野に収まるときは `fast` の 120 fps、
収まらないときは `full` の 56.02 fps です(モードが 1 つの基板は、出せる最高の
レートで録ります)。従来の 30 fps にしたいときは `fps` に 30 を指定してください。
モードの上限を超える値は丸められ、応答にカメラが実際に出した値が載ります。

ファイルは `--record-dir`(既定 `<state-dir>/recordings`。tmpfs ではなくフラッシュか
SD に置く。RAM 上のディレクトリは断られ、空き容量か空きメモリに収まらない録画も
断られる)に入り、新しい 5 件が残ります。怪しいイベントのある録画は、6 件目に
押し出される前に取り出してください。

呼び出しの例(URL 形式は `/record.mp4?seconds=5&crop=1&reuse=1`。`crop=1` は `"crop": true`、`reuse=1` は `"reuse_detection": true` と同じ):

```json
{"method": "tools/call", "params": {"name": "record", "arguments": {"seconds": 5, "crop": true}}}
```

応答の例(形だけ。レポート本文、静止画、数値は録画ごとに変わります):

```json
{"content": [
  {"type": "text", "text": "<report> download ... MP4 http://<host>/recordings/<id>/video.mp4 , report http://<host>/recordings/<id>/report.json"},
  {"type": "resource_link", "uri": "http://<host>/recordings/<id>/video.mp4", "name": "video.mp4", "mimeType": "video/mp4", "size": <bytes>},
  {"type": "text", "text": "MP4: http://<host>/recordings/<id>/video.mp4"},
  {"type": "text", "text": "event 1 (sheet-1.jpg, http://<host>/recordings/<id>/sheet-1.jpg): ... the frames before, during and after it, each labelled with frame number and time"},
  {"type": "image", "mimeType": "image/jpeg", "data": "<sheet-1.jpg (else glitch-1.jpg: before | glitch | after | difference), up to 3 events, each after its label>"}
]}
```

保存済みのファイルは `/recordings/<id>/<file>`(動画は `video/mp4`)で返ります。
フラットな `/recordings/<name>.mp4` はありません。

| ルート | 内容 |
| --- | --- |
| `/record.mp4?seconds=N` | 録画してから MP4 を返す(GET のみ)。クエリ: `seconds`、`fps`、`crop`、`full_exposure`、`analyse`、`screen`、`region=x0,y0,x1,y1`、`mode`、`reuse` または `reuse_detection`、`min_area_ratio`。真偽値は `1`/`0` |
| `/recordings/<id>/video.mp4`、`report.json`、`video.json`、`video.scores.csv`、`glitch-<n>.jpg`、`sheet-<n>.jpg` | 保存済みの録画ファイル(`sheet-<n>.jpg`: イベント n のコンタクトシート。前・中・後のフレーム。`video.json`: 録画のメタデータ。`video.scores.csv`: 解析したときのフレームごとのグリッチスコア) |

どちらのルートも下のアクセスルールに従います。tailnet とホットスポット以外からは
`Authorization: Bearer <key>` が必要です(`?key=` は不可)。例:

```
curl -H "Authorization: Bearer <key>" -o clip.mp4 \
  "http://tailvision/record.mp4?seconds=5&crop=1"
```

応答は `video/mp4` で、数値は `x-tailvision-` ヘッダ(fps、フレーム数、落ちたフレーム、
長さ、グリッチイベント数、解像度)に、`report.json` への `link` が付きます。
tailvision-02 での 15 秒の録画は 450 フレーム、30.01 fps、落ち 0 で返り、
ファイルは本機に保存されたものと md5 が一致しました。

### モード: 解像度とフレームレート

Camera Module 3 Wide(IMX708)を付けた LicheeRV Nano での実測です。常に
`full_exposure` を有効にしており、露光はフレーム周期からセンサの 48 ライン
(wide モードで 0.64 ms、fast モードで 0.44 ms)を引いた長さです。センサと ISP は
どのレートも出せ、画のサイズを制限するのはエンコーダです。出典:
`docs/recording-check.md`(tailvision-02 と tailvision-01)と、
[lichee/README.md](lichee/README.md) の imx708-fast-mode の測定。

| モードと `fps` | 録画サイズ | レート | 露光(フレーム周期に対する割合) | カメラが落としたフレーム |
| --- | --- | --- | --- | --- |
| `full`、30(`fps` に 30 を指定) | 2304x1296 | 30.01 fps | 32.7 ms(98 %) | 450 中 0 |
| `full`、56 | 1920x1072 | 56.02 fps | 17.2 ms(96 %) | 5 〜 20 秒の録画 15 本で、どれも多くて 1 |
| `fast`、60 | 1536x864 | 59.99 fps | 16.23 ms(97 %) | 600 中 0 |
| `fast`、90 | 1392x784 | 90.04 fps | 10.66 ms(96 %) | 900 中 0 〜 15 |
| `fast`、120 | 912x512 | 120.12 fps | 7.88 ms(95 %) | tailvision-01 で 1201 中 0 〜 49。tailvision-02 のクロップ付きで 1797 中 468、3603 中 1265 |
| Pi Zero W / Zero 2 W(`rpicam-vid`) | 未測定 | 未測定 | 未測定 | 未測定: Pi では実行していない |

トレードオフ: `full` は画角全体を最大 56 fps で見ます(48 fps までは 2304x1296、
それ以上は 1920x1072 に縮小)。`fast` はセンサ中央(幅も高さも 3 分の 2)の切り出しで
見える範囲は狭くなりますが、120 fps なら時間刻みは 8.33 ms で、16.7 ms の表示
1 フレームが少なくとも 1 枚のカメラフレームをまるごと覆い、1 フレームのグリッチが
隣のフレームに薄まりません。レートが上がるほどエンコーダの画素予算は減るので、
120 fps では画が小さく(912x512、または 768x432 の `region` クロップなら
等倍の鮮明さ)、カメラがフレームを落とします(基板の限界です)。落ちたフレームは
1 フレームのグリッチが入り込める隙間なので、レポートの `dropped` とカメラの行に
数が載ります。画面が fast の視野(フルフレームの 384,216 〜 1920,1080)から出る
ときは、その理由つきで `fast` が断られ、`full` になります。フレームレートの上限は
56.02 fps(`fps` を省略したときも 56.02 fps)です。

tailvision-02 のファイルへの `ffprobe`: `h264`、High プロファイル。2304x1296、
30.01 fps、450 フレーム、14.995 秒。tailvision-01 は 1920x1072、レベル 4.2、
56.02 fps、1120 フレーム、19.992 秒。`ffmpeg -f null` はエラーなしでデコードします。
パケットのタイムスタンプは 120 fps でも単調増加です(88.64 fps と 77.95 fps という
平均は、落ちたフレームを除いた実際の配信レートです)。

本機での負荷(tailvision-02、15 秒の録画 1 本): 使用メモリは 2 〜 6 MB 増え、
空きは約 50 MB のまま、tailvision の CPU は 31 〜 40 %、`cvi-still` は 13 〜 15 %。
MP4 は RAM ではなく SD カードに書かれます。静止画は遅くなっていません:
`/shot.jpg` の中央値はインストール前 4.74 秒、後 4.61 秒(tailvision-02)、
tailvision-01 では 2.46 秒に対して 2.47 秒です。

### レポートの読み方

- **開始直後のフレーム。** tailvision-01 の明るい録画はどれも、フレーム 37(56 fps で
  0.07 秒)で約 58 % の明るさの落ち込みがあり、そのまま続きます。カメラの自動露出が
  落ち着く過程です。報告はされ、たいてい weak(6.4 〜 8.0)ですが、一度は 8.1 と
  グリッチの閾値 8 を超えました。最初の 40 フレームの持続する落ち込みは
  ウォームアップとして扱ってください。
- **カメラが動いた。** カメラや画面まわりの景色がずれて、ずれたままになると、
  応答に「camera or scene moved at frame N … and stayed moved」という警告が付き、
  `report.json` に `scene_motion` の項目が入ります。そのフレーム以降のイベントは
  ずれそのものかもしれません。カメラを固定し、`reuse_detection` なしで録り直して
  ください。元に戻るずれはイベントの側で扱います。
- **暗い部屋とノイズ。** 暗い部屋では、`full_exposure` のもとで自動露出がゲインを
  512 まで上げ、フレーム間ノイズ(画面のコントラストの 13 〜 21 %)が閾値を超えます。
  ある録画ではノイズのフレームをグリッチとして報告し(スコア 9.9)、別の録画では
  段差がノイズより小さかったため、実際に起きた 3.2 秒の画面の消灯(2 フレームで
  明るさが 46 % 落ちる)を見逃しました。`calibrate_camera` のあと
  `full_exposure` を false にして録ると、ゲインは 16 のままで露光はフレーム周期の
  95 〜 98 % を保ち、ベースラインは 13.2 から 3.0 に下がりました(15 秒のファイルは
  47.4 MB から 8.7 MB)。スコアは画面のコントラストに対する % です。イベントの前に
  ベースラインの行を読んでください。
- **1 フレームのグリッチ。** 実際の録画にあとから ffmpeg で既知のフレームを入れ、
  ホスト側の `glitch_scan` で確かめました。フレーム 300 の反転(1 フレーム)は
  transient としてスコア 66.1(5.355 秒)、フレーム 600 と 601 を 60 明るくしたものは
  flicker としてスコア 37.5(10.710 秒)で見つかり、閾値の 4.7 〜 8.3 倍でした。
  手を加えていないファイルには 2.5 を超えるものがありません。これはカメラではなく
  検出器の試験です。
- **AM62P のちらつき**(約 2 秒ごとに画面がちらつく件)は、まだ録画できていません。
  tailvision-01 を確認したとき(録画 15 本、4 分 30 秒)、カメラには AM62P の画面が
  映っておらず、点灯していない TFT だけでした。そのため、このちらつきの周期、長さ、
  見え方はここには書きません。持ち越せる点: 自動検出が失敗したり、枠がフレームから
  はみ出したとき(そのときは全フレームを解析するという警告が応答に出ます)は
  `manual_corners` か `region` を渡します。暗い場面では `capture_debug` が画面を
  見つけられなくても `manual_corners` は動きました。まずカメラを向け直し(人が行う)、
  新しい `capture_debug` で領域を求めてから:

```json
{"method": "tools/call", "params": {"name": "record", "arguments": {"seconds": 20, "fps": 56, "mode": "full", "manual_corners": [[1315, 985], [1690, 1070], [1690, 1290], [1285, 1290]]}}}
```

  この角は tailvision-01 で TFT に使った値で、形式の例です。AM62P の画面ではありません。
  実際の応答(tailvision-01、56 fps で 20 秒、暗い部屋、報告すべきものなし。
  イベントがあるときは同じ種類の数値に `looks like:` の行と静止画が付きます):

```
recorded 20.0 s: 1920x1072 H.264, 1120 frames, 56.0 fps average, 29.2 MB
camera: mode 2304x1296, 56.02 fps (frame period 17.9 ms); exposure 17.2 ms = 96% of the frame period: no gap between exposures that a one-frame event could fall into
recorder: 1120 frames, 0 dropped by the camera, 0 encoder errors
glitch analysis of the box 1268,984 460x312 (Manual screen corners):
frames 1120 (dropped 0), 56.0 fps measured
baseline frame-to-frame difference (% of screen contrast): median 26.1, p95 26.4, max 26.9
events: none (no frame stood out from its neighbours by 2 or more)
```

### ローリングシャッター、リフレッシュのバンディング、本物のグリッチ

センサはフレームを 1 ラインずつ読み(wide モードで最終ラインは先頭の 17.3 ms 後、
fast モードで 8.0 ms 後)、ディスプレイも自分のレートで 1 ラインずつ更新します。
そのためカメラの 1 フレームは 1 瞬間ではありません。画面の 1 フレームぶんの変化は、
古い内容と新しい内容の境目として写り、その位置は変化が起きた時刻で決まります。
2 つのレートが違うとき(56 fps と 60 Hz のディスプレイで約 4 Hz のうなり)は、
縞が画に走って流れます。見分け方:

- バンディングはどのフレームにもあり、カメラのラインに沿い、うなりの周期で繰り返す
  ので、フレーム間の差はほぼ一定で、数フレームごとに戻ってきます(56 fps と 60 Hz
  では 14 フレームごと)。本物のグリッチは 1 回きり、または不規則に起き、前後の
  フレームの両方と違い(その 2 つは互いに似ている)、画面自身の内容や縁に沿います。
- 検出器は定常的なずれを差し引き、各イベントに、ほかのスコアと並べてバンディング
  スコアを付けます。tailvision-02 の 9 本の録画では `banding` は none で、どの
  イベントのバンディングスコアも 0.00 でした。飽和した点灯パネルにも、タブレットの
  ロック画面にも縞は見られず、tailvision-01 の例(消灯した TFT)のイベントも
  0.00 です。レートごとの予想の強さは [lichee/README.md](lichee/README.md) にあり、
  測定したものではありません。
- 目ではなくスコアで判断します。うなりの周期で戻ってくるスコアはバンディング、
  ほかより飛び抜けた単発のスコアはグリッチです。静止した画面の録画が
  ベースラインになります。迷ったら `fast` の 60 で録り直してください。バンディングは
  そこが最も弱く、本物のイベントはそれでも写ります。

### Pi Zero W と Zero 2 W

Pi のバックエンドは `rpicam-vid` と Pi のハードウェア H.264 エンコーダを使い、
LicheeRV と同じ項目(`fps`、`frame_period_us`、`exposure_us`、`fps_clamped`、
`requested_fps`、`max_fps`、`frames`、`dropped`、`encoder_errors`)に加えて
`backend`、`route`、`encoder`、`measured_on_a_pi`(常に false)を返します。
LicheeRV Nano は `cvi-still` を使います([lichee/README.md](lichee/README.md))。
**Pi の経路は Pi では実行していません。** 代用の `rpicam-vid` でしか試して
いないので、レート、露光、負荷の数値はここにありません。`rpicam-vid` がなければ
応答がそう明言し、UVC ウェブカメラでも同じです。実機での最初の実行で確かめること:
ログ行 "recording encoder" のエンコーダドライバとレイアウト、I 周期とレベル、
`--roi` が実際に当たる場所、Zero W の 640x360 と Zero 2 W の 1280x720 での CPU 負荷と
落ちたフレーム、56 fps の要求が本当に 56 fps で動くか、`rpicam-vid` が適用する露光。

## 初回起動

1. イメージを焼き、カメラと電源をつないで起動する。Zero W の初回起動は約 7 分
   かかる(パーティションの拡張、再起動、遅い cloud-init の実行)。2 回目以降は
   1 分ほど。
2. 初回起動時に本機は自分を **`tailvision-xxxx`**(`xxxx` は Wi-Fi MAC の
   下 4 桁。ラベルに印字する)と名付ける。これで複数台あっても mDNS 名と
   Tailscale 名が重ならない。名前は基板についていく。
   カードを別の Zero W に挿すと、次の起動でその基板の下 4 桁に変わる。
   自分で付けた名前は変わらない。(LicheeRV Nano では boot
   パーティションは `/boot`、サービスのログは `/var/log/messages`、LED は
   ユーザー LED。[lichee/README.md](lichee/README.md) を参照。)
3. 本機を USB データケーブルで PC に挿し(タッチとキーボードに使うポート)、
   1 分ほど待つ。PC からはタッチパネル、キーボード、"tailvision" という名前の
   シリアルポートが見える。PC は自分のネットワークのままで、PC 側は何も変わらない。
4. その PC の Chrome か Edge で設定ページ <https://signal-slot.github.io/tailvision/>
   を開き、**Connect** を押して "tailvision" を選ぶ。(Safari、Firefox、スマホは
   USB シリアルポートと話せない。)ブラウザを使わないなら、任意の端末プログラム
   (`picocom /dev/ttyACM0`、`screen`、PuTTY)でポートを開いて Enter を押す。
   同じ手順が質問と答えの形で進む。`help` で個々の手順(`status`、`wifi`、
   `name`、`login`)が一覧できる。
   - **Name**: 本機の名前。複数台あるときに変える。`.local` 名と Tailscale 名が
     追従する。
   - **Wi-Fi**: 本機が見えているネットワークを一覧にするので、1 つ選んで
     パスワードを入れる。本機はそれに入り(最大 1 分)、インターネットに
     出られるかを知らせる。
   - **Your tailnet**: 「Add to my tailnet」で PC に Tailscale のページが開くので、
     サインインして本機を承認する。本機がネットワークに入った直後は、リンクが
     届くまで最大 1 分かかることがある。
   - **Done**: ページに本機用の `claude mcp add` コマンドが出る。
5. 本機を PC から抜き、見て操作する対象機に挿す。
6. Wi-Fi が変わったとき(別の場所、新しいパスワード)は、本機をもう一度 PC に
   挿して Wi-Fi の手順をやり直す。

未設定の本機のコンソールはパスワードを聞かない。設定済みの本機はロックする(下の「USB セットアップのロック」)。
提供するのはこれらの設定だけでシェルは決して出さず、何か打たれるまで何も
出力しないので、ポートを開いた対象機には静かな回線に見える。`--no-usb-setup`
でシリアルポートを外す。ページは [web/index.html](web/index.html) で、
`.github/workflows/pages.yml` が公開している。本機とは USB 越しにしか話さない。

本機が tailnet に入れば、`http://tailvision-xxxx/` に同じ設定に加えて、
アクセスキーとその `claude mcp add` コマンド、「Generate a new key」、
**Tailscale, log out** がある。最後のものは本機を tailnet から外し、譲渡
できるようにする(その後は USB でもう一度セットアップする)。

### USB セットアップのロック

未設定の本機のセットアップコンソールは開いていて、コードを聞かない。セットアップが
済むとケーブルの先は対象機(USB ホスト)になり、対象機に Wi-Fi、名前、tailnet を
変えられてはならない。そこで、設定済みの本機はコンソールをロックし、それらを
再び変えるには**セットアップコード**が要る。

- **コード。** セットアップが終わると、コンソールと設定ページに、`ABCD-EFGH` の
  ような 2 組 8 文字のコードが出る。紛らわしい文字(0/O、1/I/L)を除いた文字から、
  OS の安全な乱数源で作る。保管先は state ディレクトリで、root だけが読める。
  ログには出さず、ステータスファイルにも書かない。入力では大文字小文字とダッシュは
  区別しない。間違ったコードには増えていく待ち時間がつき、サービスを再起動しても
  戻らないので、電源を入れ直しても当て推量は速くならない。
- **設定済み** は永続するフラグで、Tailscale が初めて Running になったときに
  立つ。キーの期限切れ、Tailscale の停止やログイン要求、Wi-Fi の喪失でも立った
  ままで、これらでコンソールが開くことはない。
- **ロックが始まるとき。** サービスが起動するたびと、USB ケーブルがホストから
  抜かれたとき。だからセットアップ直後に PC の前にいる人は間違いを直せる。
  ロック解除はケーブルが抜かれるか本機が再起動するまで続く。抜去の検出は USB
  デバイスコントローラの状態(`/sys/class/udc/*/state`)とシリアルポートの
  ハングアップを読むもので、LicheeRV Nano でだけ実証した。Raspberry Pi の実機では
  動かしていないので、Pi ではそれを実機で実証するまで、ロックはサービスの再起動
  で始まる。起動後に数分間開けておく窓はない(対象機が USB 越しに本機の電源を
  入れ直せるため)。コンソールを完全に止めることもしない。
- **ロック中のコンソールが出すもの:** 製品名、本機の名前、バージョン、設定済みで
  ロック中であること、Wi-Fi と Tailscale がつながっているか(はい/いいえ)。
  ネットワーク名、アドレス、tailnet 名、`claude mcp add` コマンドは出さず、
  ログインのリンクも決して出さない。スキャン、Wi-Fi や名前の変更、Tailscale の
  ログインは、JSON プロトコルでもテキストのコマンドでも、はっきりした「locked」
  の答えで断る。コードで解除でき、端末では伏せ字のプロンプトを使う。
- **コードを忘れたとき。** 本機自身の設定ページ(`http://tailvision-xxxx/`)を
  tailnet 越しに開くと、コードが出て、新しく作り直せる。コードはアクセスキーと
  同じく tailnet のクライアントにだけ出る(ホットスポットや LAN など他からは
  見えない)。tailnet が使えないときは、ブート(FAT)パーティションに空のファイル
  `usb-setup` を置いて本機を再起動する。コンソールが 1 回だけ開き、サービスは
  そのファイルを削除する。削除に失敗する(パーティションが読み取り専用など)
  とファイルは残り、手で消すまで起動のたびにコンソールを開く。ほかは何も
  変えず、コードもそのまま。
- **ログアウトと期限切れ。** tailnet ページの **Tailscale, log out** は設定済み
  フラグとコードを消すので、本機を譲渡して、コードなしでセットアップし直せる。
  キーの期限切れは消さない。
- **既存の本機。** このバージョンの最初の起動で、Tailscale にログイン済みの本機は
  設定済みとみなされ、コードがつき(tailnet ページで見える)、ロックされて始まる。
  tailnet に入ったことのない本機はロックされない。
- **ブラウザには覚えさせない。** signal-slot.github.io の設定ページはコードを覚え
  ない(`localStorage` も IndexedDB も使わない)。そのストレージは組織の他の
  プロジェクトのページと共有で、どれでもコードを読めてしまうため。毎回入力し、
  入力欄のオートコンプリートは切ってある。
- **変わらないもの:** `--usb-console` と `usb-console` ファイル(ポートでのログイン)、
  `--no-usb-setup`、オプトインのホットスポットの意味は変わらない。

### セットアップ用ホットスポット(既定ではオフ)

以前の版は、本機の Wi-Fi ホットスポット越しにスマホからセットアップしていた。
それはサービスのコマンドラインに `--hotspot` を付ければ今も使える。ネットワークの
ない状態が 60 秒(`--hotspot-after`)続くと **`tailvision-xxxx-setup`**(WPA2、
パスワードは本機が自分のものを持っていなければ **`tailvision-setup`**。下を参照)
を立て、`http://10.42.0.1/` で設定ページを出し、10 分ごと(`--hotspot-retry`)に
保存済みのネットワークを試し直す。ホットスポット中は LED が速い点滅。無線が
1 本の基板はネットワークに入る間ホットスポットを 1 分ほど落とし、スマホの
「ネットワークにログイン」の画面もそれと一緒に閉じる。セットアップが USB
ケーブルに移ったのはそのため。

**更新時の注意:** ホットスポットがオプトインになる前に配備した台で、
`--hotspot-after` だけを(`--hotspot` なしで)渡しているものは、更新後に
ホットスポットを立てなくなる。`--hotspot-after` だけでは何も起きない。
取り戻すには引数(Pi では `ExecStart`、LicheeRV Nano では `TAILVISION_ARGS`)に
`--hotspot` を足す。`--no-hotspot` は引き続き `--hotspot` より優先する。

### LED(基板の緑 ACT LED)

| LED                   | 状態                                   |
| --------------------- | -------------------------------------- |
| 2 秒に 1 回短く光る   | ネットワーク探索中                     |
| 速い点滅(0.2 秒)    | セットアップ用ホットスポット稼働中     |
| ゆっくり点滅(1 秒)  | Wi-Fi 接続済み、Tailscale 未ログイン   |
| 点灯                  | Wi-Fi と Tailscale とも OK             |

### 誰が何をできるか

アクセス可否は要求が来た経路で決まる。人がパスワードを打つ場面はない。

- セットアップ用ホットスポットからは全部開いている。ホットスポットの WPA2
  パスワードを知っている人は本機のそばにいる人。
- tailnet からも全部開いている。相手は Tailscale が認証済み(`tailscale whois`)
  で、誰が本機に届くかは tailnet の ACL が決める。`claude mcp add` にヘッダは
  要らない。
- それ以外(本機が入った Wi-Fi など)からは設定ページは拒否。`/mcp`、`.jpg` 各エンドポイント、
  `/record.mp4`、`/recordings/` は `Authorization: Bearer <key>` が必要(`?key=` が使えるのは
  生フレームの `/shot.jpg` だけ)。
  キーは初回起動時に生成され、設定ページに表示される(tailnet のクライアントにだけ。
  ホットスポットやそれ以外には表示されない)。エージェントの設定に
  コピーするためのもので、人が覚えるものではない。キーがなければそれらのパスは 401、設定ページは 403 を返す。
- 「ホットスポット」は 10.42.0.0/24 のクライアント(本機自身のアドレス
  10.42.0.1 は含まない)と、ホットスポットが立っている間の、Wi-Fi
  インターフェースの IPv6 リンクローカルアドレスの相手(`tailvision-xxxx.local`
  を見つけたスマホ)。「tailnet」は Tailscale の範囲(100.64.0.0/10、
  fd7a:115c:a1e0::/48)の送信元アドレスで、`tailscale whois` がピアと確認
  したもの。
- 個体ごとのホットスポットパスワードは、boot(FAT)パーティションの
  `hotspot-password` に書いてラベルに印字する。
  8〜63 文字(WPA2)で、これより短いとサービスは起動を拒む。
- ホットスポット名は `<hostname>-setup` で、Wi-Fi 名は 32 バイトまでなので、
  自分で付けるホスト名は 26 文字以内にする。設定ページは 63 文字まで受け付けるが、
  それより長いとホットスポットの Wi-Fi 名に収まらない。

### 本機が現れないとき

カードを適当な PC に挿し、boot(FAT)パーティションの `tailvision-status.txt`
を読む。Wi-Fi の状態、ホットスポット、Tailscale の状態、最後のエラーが、
何かが変わるたびに書き直される。root パーティションの systemd ジャーナルも
永続化されている(`journalctl -D <mount>/var/log/journal -u tailvision`)。
LicheeRV Nano にはジャーナルがない。ログは `/var/log/messages`
(`logger -t tailvision`)で、boot パーティションは `/boot`。

本機が読む boot パーティション上のファイル:

| ファイル             | 内容                                                     |
| -------------------- | -------------------------------------------------------- |
| `wifi-country`       | ISO 3166-1 alpha-2 の国コード。Wi-Fi が送信してよくなる前に必要 |
| `hotspot-password`   | セットアップ用ホットスポットの個体ごとの WPA2 パスワード |
| `tailscale-authkey`  | 起動時に tailnet に入る。入ったらファイルは削除される    |
| `usb-ethernet`       | あるあいだ、デバッグ用の USB Ethernet が有効             |
| `usb-console`        | あるあいだ、USB シリアルポートにセットアップ用コンソールではなくログインが出る |

`tailvision-status.txt` 自体は本機が書く(`--status-file`)。

## Claude Code への登録

設定ページに出るコマンドをそのまま使う。

```bash
claude mcp add --transport http tailvision http://tailvision/mcp \
  --header "Authorization: Bearer <key>"
```

`.mcp.json` なら:

```json
{
  "mcpServers": {
    "tailvision": {
      "type": "http",
      "url": "http://tailvision/mcp",
      "headers": { "Authorization": "Bearer <key>" }
    }
  }
}
```

`tailvision` は Tailscale の MagicDNS でどこからでも、`tailvision-xxxx.local` は同じ LAN の
mDNS で引ける。

## ハードウェア

- Raspberry Pi Zero W(または Zero 2 W)。Pi OS Lite 32-bit、Trixie 以降。
  または Sipeed LicheeRV Nano W と Camera Module 3(または 3 Wide)を、Sipeed
  公式イメージの上で。イメージの作り方、配線、Pi との違いは
  [lichee/README.md](lichee/README.md) を参照。
- Raspberry Pi Camera Module 3(オートフォーカス、10〜25cm に向く)か
  Module 2 / OV5647(固定焦点)。Zero 用の 22 ピンカメラケーブル。
  Camera Module 3 Wide(水平 102°)も使える。libcamera が `imx708_wide` と
  報告すると樽型歪みを自動で補正する。センサーのどの範囲を写したフレームでも
  合う。補正量の初期値はデータシートの画角からの推定で、calibrate_camera が
  画面の縁がまっすぐになるように実測する(画面を大きく写し、明るい表示を
  出しておく)。`--lens-lambda` はどちらよりも優先し、0 で補正しない。
- **USB** ポートから対象機への micro-B → USB-A ケーブル(LicheeRV Nano では
  USB-C ポートで、デバイスモードへは tailvision 自身が切り替える)。この 1 本で
  給電、タッチ、キーボードが通る。対象機の電源を切っても本機を
  生かしておきたいなら **PWR IN** に別電源を入れ、対象機側ケーブルの VBUS に
  ショットキーダイオードを入れて 5V を逆流させない。
- 8GB 以上の microSD。
- 書画カメラのようなアームで、カメラをパネルの上に保持するもの。
  [case/](case/) に印刷用ケースがある。case/ には LicheeRV Nano W と
  Camera Module 3 / 3 Wide 用のバリエーションもあるが、まだ印刷も基板への
  取り付け確認もしていない
  ([case/README.md](case/README.md#licheerv-nano-w-variant-not-printed-not-fitted))。

UVC ウェブカメラを使う場合は、OTG ケーブルで **USB** ポートに挿し、電源は
**PWR IN** から取り、`config.txt` の `dtoverlay=dwc2,dr_mode=peripheral` の行を
消す(ポートがホストになり、タッチとキーボードは使えない)。

### 対象機から見えるもの

複合 USB デバイス: シングルタッチのデジタイザ(絶対座標、両軸 0〜32767、
対象機が自分の画面に割り当てる)とブートプロトコルのキーボード(USB ID 1d6b:0104、Linux Foundation の
マルチファンクションガジェット ID、製造元は "Signal Slot Inc."、シリアル番号は
ホスト名)。タッチのレポートは指 1 本分で、チップのビットと 16 ビットの X、Y
なので、マルチタッチもジェスチャもない。キーボードは標準の 6 キー
ロールオーバーのブートキーボード。既定では
それだけで、本機は対象機のネットワークアダプタにはならず、両者の間に
ネットワーク経路はない。Linux、Android、macOS、Windows、大半の RTOS の USB
スタックでどちらもドライバ不要。

デバッグ用に CDC ECM のネットワークアダプタを足せる。起動パーティションに
`usb-ethernet` というファイルを作る(`image.env` の `USB_ETHERNET=1` がそれを
やる)か、`--usb-ethernet` を付けて起動する。本機は対象機に 10.42.1.0/24 の
アドレスを配り Wi-Fi へ NAT するので、本機から対象機へ(SSH、ADB)届く。
ファイルを消せば元に戻る。Windows には RNDIS 版が要る(未実装)。

本機のシリアルポート(CDC ACM)には、既定では[初回起動](#初回起動)の
セットアップ用コンソールが出る。`usb-console` というファイル
(`USB_CONSOLE=1`)か `--usb-console` で、代わりにログインが出る
(本機側は `/dev/ttyGS0`。ログインは Pi では systemd の
`serial-getty@ttyGS0`、LicheeRV Nano ではイメージの inittab)。
PC や、対象機の代わりにつないだ
serial-over-tailnet アダプタから、ネットワークなしで本機のシェルに入れる。
ログインにはパスワードのあるアカウントが要る(`image.env` の `PASSWORD`)。
アダプタは USB のインターフェース n をポート番号 + n で出す。コンソールは
インターフェース 2(Ethernet 機能もあるときは 4)なので、serial-over-tailnet
アダプタでは 35932(または 35934)になる。

## ビルド

Linux x86_64 から musl 静的バイナリをクロスビルドする。ツールチェーン
同梱の `rust-lld` でリンクするのでクロス用 GCC は要らない(リンカは
`.cargo/config.toml` で指定してある)。Raspberry Pi Zero W / Zero 2 W は
`arm-unknown-linux-musleabihf`(ARMv6 で、どちらでも動く)、LicheeRV Nano W は
`riscv64gc-unknown-linux-musl`。

```bash
rustup target add arm-unknown-linux-musleabihf
cargo build --release --target arm-unknown-linux-musleabihf
# → target/arm-unknown-linux-musleabihf/release/tailvision
cargo test                                   # カメラ不要

rustup target add riscv64gc-unknown-linux-musl
cargo build --release --target riscv64gc-unknown-linux-musl
# → target/riscv64gc-unknown-linux-musl/release/tailvision
```

(デプロイ用スクリプトは `CARGO_TARGET_DIR` に従う。)LicheeRV Nano には
`cvi-still` も要る。`lichee/fetch-sdk.sh` と `make -C lichee/cvi-still` が
ビルドする。[lichee/README.md](lichee/README.md) を参照。

開発機で動かすなら
`cargo run -- --bind 127.0.0.1:8080 --state-dir ./state --no-led`。

## SD カードイメージの作成

```bash
deploy/build-image.sh            # → build/<hostname>.img(既定は tailvision.img)、約 1 分
TV_HOSTNAME=tv-03 deploy/build-image.sh   # 台ごとに別のホスト名にする
```

`sudo`、`xz`、`curl`、`openssl`、`losetup`、`parted`、`e2fsck`、`resize2fs` と、
`arm-unknown-linux-musleabihf` ターゲット入りの `cargo` が要る。実行のたびに
`cargo build --release` を走らせる(差分ビルドなので、古いソースのバイナリが
焼き込まれることはない)。設定は `deploy/image.env`
(または `IMAGE_ENV` で指定したファイル)から読み、足りないものは端末で聞かれる。

`BUILD_DIR` でダウンロードとイメージの置き場所を `build/` 以外にできる(相対パスは
`CARGO_TARGET_DIR` と同じくリポジトリのルートから数える)。イメージは
`<hostname>.img.part` として作り、できあがってから名前を変えるので、作り直しに
失敗しても前のイメージは残る。空でない `WIFI_PSK` は、表示可能な ASCII 8〜63 文字か、
ちょうど 64 桁の 16 進数でなければならず、それ以外ならビルド前にスクリプトが止まる。

イメージのホスト名は、コマンドラインの `TV_HOSTNAME`、なければ `image.env` の
`TV_HOSTNAME`(古い別名として `HOSTNAME` も使える)、それもなければ
`tailvision`。呼び出したシェル自身の `HOSTNAME` は無視する。1〜63 文字の英数字と
ハイフンで、先頭と末尾はハイフン不可。出力ファイル名になり、イメージ内の
cloud-init ファイルと `dnsmasq-hotspot.conf`(ホットスポットが答える `.local`
名)にも書き込まれる。`tailvision` という名前の台は初回起動で
`tailvision-xxxx` に改名する(「初回起動」参照)。それ以外の名前はそのまま使う。

公式の Raspberry Pi OS Lite(32-bit, Trixie)と Tailscale の静的バイナリを
`build/` にダウンロードし、ループマウント(sudo が要る)でバイナリとサービスを
入れ、ホスト名とユーザーの cloud-init 設定を書く。Wi-Fi(Enter で飛ばして
USB ケーブル越しに設定できる)と Tailscale の auth key(任意)を聞かれる。
それ以外は既定では何も焼き込まないので、他人に渡せるイメージになる。
`deploy/image.env.example` に、足せるもの(自分の SSH 鍵、個体ごとの
ホットスポットパスワードなど)が並んでいる。

LAN で sshd が動くのは、作る人が `image.env` に SSH 鍵を書いた
とき(開発用の個体)だけで、パスワードでの SSH ログインは常に無効。素の個体への
保守は tailnet の ACL で制御される Tailscale SSH と設定ページで行う。

Pi 用イメージは、tailvision が読み込むまで `dwc2` を結びつけないようにする。
ルート fs の modprobe ブラックリストのファイルに加え、`cmdline.txt` に
`modprobe.blacklist=dwc2` を足す(既にある `modprobe.blacklist=` にはまとめ、
`dwc2` が既に載っていれば何もしない)。ベースイメージの initramfs はそのファイルを
見ないため。tailvision 自身の `modprobe dwc2` は引き続き効く。
(スクリプトを読んだ結果で、基板では実行していない。)

Raspberry Pi Imager の「Use custom」で焼く(OS カスタマイズは「No」)。または:

```bash
sudo dd if=build/tailvision.img of=/dev/sdX bs=4M status=progress conv=fsync
```

初回起動は数分かかる(上の「初回起動」を参照)。

既存の Raspberry Pi OS に入れるなら:

```bash
deploy/install.sh pi@tailvision    # バイナリとサービス。Tailscale は別途
```

`install.sh` はバイナリ、サービスユニット、dnsmasq・journald・gadget モジュール
の各ファイルをコピーし、`/boot/firmware/config.txt` に
`dtoverlay=dwc2,dr_mode=peripheral` を足す(有効な、コメントアウトされていない
行が既にあれば足さない)。台の `/tmp` の一時ファイルは後で消し、サービスを
有効化して再起動する。サービスは root で、capability は 4 つだけ持って動く:
`CAP_NET_BIND_SERVICE`、`CAP_DAC_OVERRIDE`、`CAP_NET_ADMIN`、`CAP_SYS_MODULE`
(USB ガジェットを結びつける直前に自分で `modprobe dwc2` を実行するため)。
`/boot/firmware` は存在するときだけ書き込み可になる。

LicheeRV Nano 用は、`deploy/build-image-lichee.sh` が Sipeed の公式イメージから
`build/<HOSTNAME>-lichee.img` を作る(root 不要。SDK は自分で取得し、
`~/.cache/tailvision-lichee` に約 1 GB)。動いているボードへのインストールは
`deploy/install-lichee.sh`。詳しくは [lichee/README.md](lichee/README.md)。

tailvision が入っているボードで自分がビルドしたバイナリだけを試し、あとで元に戻す
なら `deploy/try-lichee.sh root@host`。バイナリだけをコピーし、古いものを
`/usr/bin/tailvision.orig` に(初回だけ作り、以後は上書きしない)残し、新しいものを
リネームで差し替え、`/etc/init.d/S96tailvision` を再起動する。プロセスと
`http://127.0.0.1/` の応答を最大 30 秒待ち、両ファイルとその sha256、ログの
末尾 20 行を表示する。`--restore root@host` で残しておいた元のものを戻す。

カードを [microsd-ota](https://github.com/signal-slot/microsd-ota) のブリッジに
挿したままなら、Pi の電源を切った状態で `deploy/update-via-bridge.sh` を使うと
バイナリとユニットだけを USB 越しに差し替えられる。イメージを作り直すたびに
ext4 の配置が変わるので差分書き込みでも数百 MB になり、こちらのほうが圧倒的に
速い。

## オプション

```
tailvision [--bind [::]:80] [--camera auto|csi|uvc] [--csi-settle-ms 1500]
           [--csi-args="--hflip"] [--csi-hang-limit-s 60] [--lens-lambda L] [--csi-still auto]
           [--no-gadget] [--usb-ethernet] [--usb-ethernet-file <boot>/usb-ethernet]
           [--usb-console] [--usb-console-file <boot>/usb-console] [--no-usb-setup]
           [--device /dev/video0] [--width W --height H] [--skip-frames 10]
           [--quality 85] [--frame-timeout 5] [--state-dir /var/lib/tailvision]
           [--wifi-iface wlan0] [--hotspot-after 60] [--hotspot-retry 600]
           [--hotspot-password ...] [--hotspot-password-file <boot>/hotspot-password]
           [--wifi-country CC] [--wifi-country-file <boot>/wifi-country]
           [--status-file <boot>/tailvision-status.txt] [--record-dir DIR]
           [--hotspot] [--no-hotspot] [--led DIR] [--no-led]
```

`<boot>` は `/boot/firmware`。ただし LicheeRV Nano でそのディレクトリが
ないときだけ `/boot`。それ以外のマシン(開発用ホストも)は、存在しなくても
`/boot/firmware` のまま。`--led` の既定は `/sys/class/leds/ACT`、`led0`、`led-user`
のうち最初に存在するもの。`--csi-still` は静止画撮影プログラム: `auto` は
`rpicam-still` があればそれ、なければ `cvi-still`。名前かパスでも指定できる。
`-` で始まる `--csi-args` の値は `=` の形で渡す(`--csi-args="--hflip --vflip"`)。
`--csi-args "--hflip"` は未知のオプションとして拒否される。
`--lens-lambda` に既定値はない: 指定しなければ検出したモジュールの推定値を
使う(`calibrate_camera` がそれを上書きする)。値は負でもよい。
`--hotspot-password` はファイルより優先し、どちらもなければパスワードは
`tailvision-setup`。`--wifi-country` もファイルに対して同様。空の
`--status-file` はファイルを書かない。
`--record-dir` は `record` がファイルを置く場所(既定 `<state-dir>/recordings`)。
`--device` と `--width`/`--height`/`--skip-frames`/`--quality` は UVC カメラに
効き、上のキャプチャ制御の既定値にもなる。

`RUST_LOG=debug` でログが増える。環境変数 `TAILVISION_DT_MODEL` が空でなければ、
ボード判定で `/proc/device-tree/model` の代わりに使う(ホストや CI でボードを
装うため)。判定したボードとモデルの出どころは起動時に 1 回ログに出る。

設定時間を過ぎてから `--csi-hang-limit-s`(既定 60)秒たってもフレームを
出さない rpicam-still は kill され、固まった libcamera がカメラを握り続ける
ことはない。そのとき pid、引数、stderr の最後の数十行がログに残る。固まる
原因を調べるには、サービスの環境(`systemctl edit tailvision`)に
`LIBCAMERA_LOG_LEVELS=*:DEBUG` を入れてその行に libcamera 自身のログを
載せるか、`--csi-hang-limit-s 0` で固まったものを残す。ログに出る pid に
`gdb -p` で attach できる。

## Wi-Fi に関する注意

- ホットスポットはわざと素の WPA2-PSK にしてある。NetworkManager 1.52 は AP に
  PSK-SHA256 も喋らせるが、Zero W の Wi-Fi ファームウェアはビーコンを自前で
  作り PSK しか載せないため、全クライアントがハンドシェイクを拒否する(スマホ
  は「パスワードが違う」と言う)。tailvision は AP 起動直後に WPA-PSK だけに
  固定し直す。
- Zero W は 2.4GHz のみ。5GHz 専用のネットワークは見えない。

## 液晶を撮るときのコツ

- 画角: 撮影結果に「画面がフレームの何 % か」が付く。Camera Module 3(水平
  66°)なら 10 インチで約 18cm、7 インチで約 12cm、5 インチで約 9cm で
  画面いっぱい。Wide(水平 102°)なら 10 インチで約 10cm。3〜7 割
  写っていれば十分で、残りは検出が切り出す。
- フォーカス・露出・WB: 毎回の自動と格闘せず、設置時に 1 回キャリブレーション
  して固定する。シャッターをバックライト PWM の周期より長く(10ms 以上)
  すれば横縞も消える。
- モアレが出たらカメラを数度傾けるか解像度を変える。
- バックライト PWM のちらつきは露出固定で消す。例:
  `v4l2-ctl -c exposure_auto=1 -c exposure_absolute=...`
- 映り込みは、パネルとカメラを室内灯から遮る。

## 制限

- 色は校正しない。カメラが見たままを返す。
- 指は 1 本だけで、キーボードは US 配列のみ。マルチタッチやピンチはなく、
  `type_text` は ASCII 以外を飛ばす。
- タッチとキーボードは、基板が USB デバイスであることが前提: USB ポートに UVC
  ウェブカメラを挿している場合や `--no-gadget` では、`tap`、`swipe`、
  `type_text`、`press_key` は失敗する。
- キャリブレーション(`calibrate_camera`)には CSI カメラが要り、UVC
  ウェブカメラでは使えない。
- Tailscale のログインはインターネットに出られるネットワークが要る。
- ホットスポットのパスワードは個体固定(ラベルか README の既定値)なので、
  通りすがりは防げるが、本体を手にした人は防げない。

## ライセンス

MIT. Copyright (c) 2026 Signal Slot Inc.
