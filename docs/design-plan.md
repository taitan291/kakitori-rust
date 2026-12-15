# kakitori 設計書（設計・実装計画書）

最終更新: 2026-12-15（画面を Leptos から web-sys で直接つくる形に書き直した）
仕様: [spec.md](./spec.md)

この文書は、仕様書をどう作っているかをまとめたものです。**技術の選択、ファイル構成、モジュール構成、開発の進め方**を書きます。コードのコメントの「設計計画書 4.2」などは、この文書の章の番号を指します（番号は前の版から変えていません）。

2026-12-09 に、Vite＋Svelte の前の版（`taitan291/kakitori`）を Rust ＋ Leptos に移しました（ユーザー指示）。画面・動き・保存の形・ログインは前の版と同じで、前の版の E2E（Playwright）をそのまま通しています。前の版の作業の記録は、前のリポジトリの git の履歴と PR を見てください。

2026-12-15 に、画面を Leptos から、web-sys で DOM を直接つくる自前の小さな仕組み（`view.rs`・`reactive.rs`）に書き直しました（ユーザー指示。最初に読む wasm を小さくして、初回の表示を前の版に近づけるため）。画面の DOM と見た目は Leptos の版と同じで、E2E もそのまま通しています。

---

## 1. 設計の方針

1. **画面とロジックを分ける。** 復習の計算、統計の集計、JSONの統合、出題の選び方、紙面の配置などは、画面にもブラウザにも依存しない Rust（`crates/core`）として書く。手元で `cargo test` でき、画面を作り直してもロジックはそのまま使える。
2. **保存するのは生データだけ。** 解答記録 `attempts` と回の記録 `sessions` だけを保存し、統計・復習リスト・苦手な漢字は毎回そこから計算する（仕様書 5.1、6.4）。
3. **依存の向きを一方通行にする。** 「画面 → 状態 → ロジック」「保存 → ロジックの型」の向きだけを許す。`kakitori-core` は画面の仕組みも web-sys も知らない（クレートを分けて、コンパイラーに守らせる）。
4. **漢字と英単語は同じ作りにする。** 画面は `screens/kanji/` と `screens/vocab/`、状態は `state/kanji.rs` と `state/vocab.rs`、計算は `core/src/kanji/` と `core/src/vocab/` に分け、両方で使う部品は `components/` に置く。
5. **前の版と同じ結果にする。** 浮動小数の計算の順番、乱数の使い方、文字の正規化（NFKC）、日付の扱いを前の版の JavaScript に合わせる。`crates/core/tests/parity.rs` で前の版の関数の出力と比べる。
6. **リファクタは「振る舞いを変えない変更」として別に行う。** 機能追加と混ぜない（第5章）。

---

## 2. 技術の選択

仕様書で決まっているもの: Tailwind CSS、flake.nix（flake-parts、treefmt、pre-commit フック）、Cloudflare Pages＋Pages Functions。2026-12-09 から Rust（仕様書 10.2。画面は 2026-12-15 から Leptos を使わない）。

| 項目 | 選択 | 理由・前の版との違い |
| --- | --- | --- |
| 言語 | Rust（edition 2024、`rust-toolchain.toml` の stable） | データ形式（解答記録、バックアップJSON）の取り違えを型で防ぐ |
| 画面 | 自前の小さな仕組み（WebAssembly。`view.rs` が web-sys で DOM を直接つくり、`reactive.rs` が状態を持つ） | 前の版は Svelte 5、2026-12-09〜15 は Leptos 0.8。状態は `reactive.rs` の `Rw`（読み書きできる値）・`memo`（`Mm`、計算した値）・`effect`・`StoredValue`・`Owner`（片付け）。使い方は Leptos の `RwSignal`・`Memo`・`Effect` と同じだが、effect はその場で（同期して）動く。部品は関数で、`el("div").class(…).child(…)` のように組み、値で変わる所は `dyn_text`・`dyn_class`・`dyn_view`・`show` などにする。部品の引数は `Signal`（値を返す関数）・`Callback` |
| ビルド | Trunk（`Trunk.toml`）。Tailwind CSS v4 も Trunk が動かし、wasm は wasm-opt で小さくする。本番では JS・CSS・HTML も縮める（`minify`）。`reactive.rs` は値と関数を箱に入れて持ち、値の型ごとにコードが増えないようにしている。本番のビルド（`scripts/build-release.sh`）は標準ライブラリを panic の説明なしの形で作り直す（build-std。Rust の試験中の機能なので `RUSTC_BOOTSTRAP=1`。フックの `kakitori-build` と `crates/auth` には使わない）。そのとき Cargo のプロファイルは `wasm-release`（`release` と同じで、作り直す標準ライブラリだけ `opt-level = 3`。大きさ優先のままだと記録が多いときの統計が遅い端末で約1割遅くなる）。さらに画面の wasm を2つに分ける（下の「起動」） | 前の版は Vite。問題データ・ログイン・フォント・sw.js は Trunk のフックで `kakitori-build` を動かす |
| 画面の切り替え | 自前の小さなハッシュルーター（`#/kanji`、`#/en/list` など。`state/router.rs`） | 前の版と同じ。同じ画面への移動では画面を作り直さない |
| IndexedDB | 自前の小さな包み（`storage/idb.rs`、web-sys） | 前の版は `idb` ライブラリ。名前・版・ストアは同じ |
| 手書きの線 | perfect-freehand（MIT）の getStroke を Rust に移したもの（`core/src/freehand.rs`） | 計算の順番も元の v1.2.2 と同じで、同じ線になる |
| 紙面と PDF | 紙面は SVG、PDF は canvas に描いた画像を自前で1ページずつ貼る（`core/src/pdf.rs`） | 前の版と同じ考え（panzoom 系・pdf-lib は使わない） |
| 文字とアイコン | Noto Sans JP と Material Symbols を同梱。フォントはビルドのときに、このサイトに出る文字だけに減らす（`crates/build/src/fonts.rs`）。npm の `@fontsource-variable/noto-sans-jp` と `harfbuzzjs`（HarfBuzz の hb-subset の WebAssembly）をビルドのときに取ってきて、wasmi で動かす。woff2 は `woofwoof` | 前の版の `subset-font` と同じ HarfBuzz なので、字の形・太さの軸・縦書きの字形は元のまま。アイコンの SVG は `crates/app/icons/` に小さくしたものを置く |
| PWA | 自前の sw.js（`crates/build/src/sw.rs` が版つきで作る） | 前の版は `vite-plugin-pwa`（Workbox）。キャッシュの方針は同じ（4.2 の「PWA と Service Worker」） |
| ログイン | Pages Functions（`functions/_middleware.js`）から、Rust（`crates/auth`）を WebAssembly にしたものを呼ぶ | 前の版は TypeScript。Cookie の形は同じで、前の版でしたログインはそのまま使える |
| 単体テスト | `cargo test`（`kakitori-core`・`kakitori-build`・`kakitori-auth`） | 前の版は Vitest |
| 画面のテスト | Playwright（`e2e/`。前の版のテストをそのまま使う。iPad・iPhone・PC の大きさ） | 出題〜採点の一連の流れを自動で確認する |
| 静的チェック | clippy（`-D warnings`） | 依存の向きはクレートの分け方で守る（4.3） |
| 整形 | rustfmt、Nix は nixfmt、JS・YAML は Prettier（treefmt） | |
| Node.js | 22（`.nvmrc`。E2E だけで使う） | |

---

## 3. ファイル構成

```
kakitori-rust/                    ← GitHubリポジトリ（公開）
├── flake.nix                     ← flake-parts。devShell（Rust・Trunk・Node.js・wrangler）、treefmt、pre-commit
├── Cargo.toml、Cargo.lock        ← ワークスペース
├── rust-toolchain.toml           ← Rust の版（wasm32-unknown-unknown つき）
├── Trunk.toml                    ← ビルドの設定とフック
├── index.html                    ← Trunk の入口（CSS・wasm・コピーするファイル）。起動を速くする小さなスクリプト（下の「起動」）
├── .nvmrc                        ← E2E 用の Node.js の版
├── README.md、LICENSE
│
├── crates/
│   ├── core/                     ← kakitori-core: 画面に依存しない計算（4.2 の domain）
│   │   ├── src/                  ← types・quiz・review・picker・backup・progress・tally・ink・freehand・pdf・…
│   │   │   ├── kanji/            ← 問題データ・範囲・一覧・練習・統計
│   │   │   └── vocab/            ← 単語・モード・小テストの問題・紙面・意味・記録・統計
│   │   └── tests/parity.rs       ← 前の版と同じ結果になるか
│   ├── app/                      ← kakitori-app: 画面（web-sys。view.rs・reactive.rs）
│   │   ├── src/
│   │   │   ├── main.rs
│   │   │   ├── dom.rs            ← window・localStorage・タイマー・ダウンロードなど
│   │   │   ├── reactive.rs       ← signal（Rw・Mm）と memo・effect。値の型を消して wasm を小さくする
│   │   │   ├── storage/          ← IndexedDB（idb.rs）と記録の出し入れ（repos.rs）
│   │   │   ├── handwriting/      ← 手書きの欄（canvas.rs）・入力（input.rs）・描画（renderer.rs）
│   │   │   ├── state/            ← 状態（router・settings・data・kanji・vocab・quiz・launcher・export・pwa・speech）
│   │   │   ├── components/       ← 共通の部品（ボタン・ダイアログ・出題の上下のバー・採点の枠・統計）
│   │   │   └── screens/          ← 画面（common.rs・ui.rs・kanji/・vocab/・write.rs＝書いて答える画面の共通部分）
│   │   ├── style/app.css         ← Tailwind の入口
│   │   └── icons/                ← Material Symbols の SVG
│   ├── build/                    ← kakitori-build: ビルドの道具（問題データ・フォント・sw.js・ログインの wasm・画面の wasm を分ける）
│   └── auth/                     ← kakitori-auth: ログインの判断（WebAssembly にして functions/ から呼ぶ）
│
├── functions/                    ← Cloudflare Pages Functions
│   ├── _middleware.js            ← 要求を読んで答えるだけ（判断は crates/auth）
│   └── lib/auth.js               ← wasm との文字列の受け渡し（lib/kakitori_auth.wasm はビルドで作る）
├── public/                       ← そのまま配るもの（アイコン・manifest・_headers・robots.txt）。data/ はビルドで作る
├── example/                      ← 自作の見本データ（kakitori-data と同じ並び）
├── e2e/                          ← Playwright（package.json・playwright.config.ts・serve.mjs・tests/）
├── scripts/build-release.sh      ← 本番用のビルド（trunk build --release に wasm を小さくする設定を足したもの）
├── scripts/kakitori-build.sh     ← Trunk のフックから kakitori-build を動かす（build-std の設定を外す）
├── scripts/cloudflare-build.sh   ← Cloudflare Pages のビルド（rustup と Trunk を入れてからビルド）
├── docs/
│   ├── spec.md                   ← 仕様書（仕様の正）
│   ├── design-plan.md            ← この文書
│   ├── tech-debt.md              ← あとで直すことの一覧（第5.4）
│   └── cloudflare-setup.md       ← Cloudflare Pages の設定手順
└── .github/workflows/ci.yml      ← fmt・clippy・単体テスト・ビルド・E2E
```

### 3.1 構成についての補足

- **問題データは `public/data/` に置き、実行時に `fetch` する。** wasm に埋め込まない理由は、問題を足したときにアプリ本体を作り直さずに済むことと、Service Worker で別にキャッシュの更新を管理しやすいことです。ミドルウェアで守られます。データはビルドのときに非公開の `kakitori-data` から取ってきます（README の「問題データの取り込み」）。
- **英単語のデータと記録は、英単語の画面を開いたときに読み込む**（漢字だけ使うときは読まない）。英単語の記録は、JSONの書き出しのため起動時にも読む。
- **ログイン画面はアプリの外に置く。** ログイン前はアプリ本体も守られていて読み込めないため、`crates/auth` が小さなHTMLを直接返します。
- **仕様書と設計書はリポジトリの `docs/` が正。** コードと同じコミット（PR）で更新します。

---

## 4. モジュール構成

### 4.1 層の分け方

```
 screens / components   （見た目と操作。crates/app）
          │
          ▼
        state            （画面の状態、保存の呼び出し。crates/app）
       │      │
       ▼      ▼
   storage   handwriting （crates/app）
       │      │
       ▼      ▼
        core             （純粋なロジックと型。crates/core）
```

`crates/auth`（ログイン）と `crates/build`（ビルドの道具）は画面と独立しています。`crates/build` は `kakitori-core` の問題データの検査を使います。

### 4.2 各モジュールの責任と境界

#### domain（純粋なロジック。crates/core）

DOM、IndexedDB、localStorage を使いません。時刻や乱数は引数で受け取ります（`random.rs` の `Rng`。ブラウザでは `Math.random`、テストでは種つきの乱数）。ブラウザと手元で実装の違う小さな関数（NFKC の正規化・日付）は `platform.rs` に集め、ブラウザでは前の版と同じ JavaScript の関数を使います（記録の日時の形 `2026-12-09T21:05:07.123+09:00` だけは、記録が多くても速いように Rust で読む。結果は `Date.parse` と同じ）。

| モジュール | 責任 |
| --- | --- |
| `types.rs` | 全体で使うデータの型（`Question`、`Attempt`、`Session`、問題ID `"49-1"`） |
| `kanji/questions.rs` | 問題データを読み、検査し、平らな一覧にする |
| `kanji/range.rs` | 出題範囲の表現と、範囲に入る問題の計算。前回の範囲の復元 |
| `kanji/list.rs`・`kanji/practice.rs` | 漢字一覧の絞り込み、練習の対象 |
| `picker.rs` | ランダムに選んで並べる。出し方の優先（間違えた問題・まだ解いていない問題）、復習の優先順位 |
| `quiz.rs` | 1回の出題の状態遷移（下の図）と、確定した `Attempt` と `Session` |
| `review.rs` | 復習リストの計算（仕様書 6.1） |
| `tally.rs`・`progress.rs`・`kanji/stats.rs`・`vocab/stats.rs` | 集計、「覚えた／復習中／まだ」、夜ごと、苦手、統計の行 |
| `backup.rs` | 書き出し用JSONの作成（漢字・英単語で別のファイル）、読み込んだJSONの検査、統合、古い形の変換 |
| `draft.rs` | 未完了の回の保存の形 |
| `settings.rs`・`config.rs` | 端末の設定の形と初期値、調整できる値（仕様書 12章） |
| `test_index.rs`・`data_layout.rs` | 定期テストのIDと名前、テストの一覧、kakitori-data の並びから public/data を作る |
| `ink.rs`・`freehand.rs` | 手書きの操作の列（`pen` / `eraser` / `clear`、1つ戻す・やり直す）、紙面からの切り出し、線の輪郭 |
| `vocab/words.rs`・`vocab/meaning.rs` | 英単語のデータ、例文の空欄、4択、キーボードの答えの比べ方、例文の中の意味 |
| `vocab/modes.rs`・`vocab/paper.rs`・`vocab/sheet.rs`・`vocab/records.rs` | モード、小テスト形式の10問と語群、紙面の配置、英単語の記録 |
| `pdf.rs` | JPEG の画像を1ページずつ貼った PDF のバイト列 |
| `format.rs`・`text.rs`・`time.rs`・`json.rs` | 表示の形（JavaScript の `Math.round` などと同じ丸め）、かな、日付、JSON |
| `random.rs`・`platform.rs` | 乱数（`Rng`）、ブラウザと手元で実装の違う小さな関数（NFKC・日付） |
| `sort.rs` | 並べ替え（安定）。`slice::sort_by` は型と比べ方ごとにコードができて wasm が大きくなるので、並べ替えはこれを使う |

**`quiz.rs` の状態**:

```
 setup ──start──▶ answering ──finish──▶ grading ──confirm──▶ confirmed
                     ▲  │                  │
                     └──┘ 前へ/次へ         └─ ○×の付け直し
 （どの状態からも discard で破棄 → 統計に記録しない）
```

#### handwriting（手書き。crates/app/src/handwriting）

| モジュール | 責任 | 境界 |
| --- | --- | --- |
| `renderer.rs` | 操作の列を canvas に描き直す。ペンは perfect-freehand の輪郭を塗る。消しゴムは `destination-out`。画素密度に合わせる。英語ノートの4本線（背景） | 入力は受けない |
| `input.rs` | Pointer Events を受けて点を集め、1画ごとに知らせる。「ペンのみ」のときは `pointerType === "pen"` 以外を無視。紙面では2本指（と「移動」の道具）で動かす | 保存はしない |
| `canvas.rs` | 手書きの欄（`HandwritingCanvas`）、表示だけの `InkView`、紙面の上に重ねる `SheetInk`（拡大縮小の途中は今の絵を引き伸ばし、止まってから描き直す） | 道具のボタンは持たない（`components/quiz.rs` の `ToolBar`） |

**キャンバスの縦横比は固定する。** 座標を割合で記録するため。漢字は正方形、英単語の1問ずつの欄は横長（高さ = 幅 × 0.4）、紙の小テストは A4 縦です。

#### storage（保存先。crates/app/src/storage）

| モジュール | 責任 |
| --- | --- |
| `idb.rs` | IndexedDB の小さな包み（読み書き・1つのトランザクションでまとめて書く）。値は JSON を通して出し入れする（書くときは `serde_json::to_string_pretty` の文字列を JSON.parse する。バックアップの書き出しと同じ書き方にして wasm を小さくするため）。全部を読むときは、いくつかのストアを1つのトランザクションで同時に読み、ストアごとに1つの JSON の文字列にしてから1回で読む（1件ずつだと記録が多いとき遅い。読めない記録があるときだけ1件ずつ読んで飛ばす） |
| `repos.rs` | 名前（`kanji-study`・`kanji-study-vocab`）。`attempts`・`sessions`・`draft` の出し入れ、統合、全削除。データベースを開くのと版・ストアを作るのは `index.html` の `__kakitoriDb.open`（下の「起動」） |

localStorage の読み書きは `dom.rs`（読めない・保存できないときも例外を出さずに動かす）。

**起動**: `index.html` の小さなスクリプトが、wasm を読み込むあいだに次を始める（wasm が届いてからだと、遅い回線でそのぶん待つ）。どれも Rust の側が1回だけ使い、ないときや失敗したときは Rust の側で取り直す。
- `/data/questions.json`・`/data/tests.json`（英単語の画面で開いたときは `/data/vocab.json` も）の取得（`window.__kakitoriData`、`state/data.rs` が使う）
- 記録のデータベースを開き（版 1 の形を作るのもここ）、`attempts`・`sessions` を読む（`window.__kakitoriDb`、`storage/repos.rs` が使う）
- トップ（`#/`）で開いたときは、トップの画面を HTML のまま出す（`<template id="top-prerender">`。遅い回線でも HTML と CSS が届けば見える）。wasm が動き出したら `view::mount_to_body` が body を空にして作り直す。中身は `screens/top.rs` が作るものと同じにしておく（`e2e/tests/prerender.spec.ts` が比べる。トップを変えたら index.html も直す）

**画面の wasm を分ける**: 本番のビルドでは、最初に読む wasm にトップと漢字のホームだけを入れ、英単語のホーム（`kakitori-split-vhome-<指紋>.wasm`）と、ほかの画面（出題・採点・結果・一覧・統計・設定など。`kakitori-split-rest-<指紋>.wasm`）は別の wasm にする。2つに共通のコードは `kakitori-chunk-<番号>-<指紋>.wasm`。最初に読む量が約3分の1になり、遅い回線の初回の起動が速くなる。
- 分け目は `screens/split.rs`。`--cfg kakitori_split` のとき `wasm_split_helpers` の `wasm_split` で分け目を作り、分けないビルド（`trunk serve`・`trunk build`）ではその場で作る。トップ以外の画面を出すところは `split::screen` を通す（`kanji::screen`・`vocab::screen`・`vocab::home` を最初の wasm から直接呼ぶと、分けたほうの画面が最初の wasm に戻ってしまう。`vocab::screen` は英単語のホームを出さない）
- 最初の wasm から使うものでも、英単語でしか使わない処理は分けたほうに置く: 英単語のデータと記録を読む処理（`vocab::load`、vhome の `split::vocab_load`）、ホームから始める処理（紙面づくりなど。`vocab::start::start_from_home`、rest の `split::vocab_start`）。アイコンは名前ごとの定数（`IconName`）で、使う画面の wasm にだけ入る。タブを隠すときの保存（`state/quiz.rs`）と読み上げの準備（`state/speech.rs`）は、最初に要るときに登録する
- 分けた関数は関数ごとに読み込みの状態を持つ。画面の「読み込み済み」は画面を作る関数（`preload_vhome`・`preload_rest`）で立てる（ほかの分けた関数を先に呼んでも、画面の関数はまだ読めていない）
- 開いた画面が分けた wasm にあれば、起動のときにデータと同時に読みはじめる。英単語の画面（`#/en…`）で開いたときは、index.html が英単語のホームの wasm を最初から取りはじめる（ビルドが足す小さなスクリプト）
- 最初の画面を出したら、ページを読み終えたあと（load イベント）で残りを全部読んでおく。まだ届いていない画面を開いたときは、データの読み込みと同じ「読み込み中…」を出して待つ。読めなかったときは「画面を開けませんでした」と再読み込みのボタン
- ビルドは `scripts/build-release.sh` が `--cfg kakitori_split`・`-Clink-args=--emit-relocs`・`KAKITORI_SPLIT=1` を付け、Trunk の post_build で `crates/build/src/split.rs` が分ける（`wasm_split_cli_support` で分け、Trunk と同じ版の wasm-bindgen・wasm-opt にかけ、Trunk の js・wasm と入れかえて index.html の参照と integrity を書きかえる）。共通のコードは最初の wasm に寄せない（`CostModel::DisableMerging`）

**IndexedDB のストア**（漢字・英単語とも同じ3つ。前の版と同じ）

| ストア | キー | 中身 |
| --- | --- | --- |
| `attempts` | `id`（UUID） | 仕様書 5.2 の解答記録。`questionId` と `answeredAt` に索引 |
| `sessions` | `id`（UUID） | 回の開始日時、モード、問題数、出題範囲 |
| `draft` | 固定キー `"current"` | 未完了の回: 出題順、今の番号、各問題の手書き操作の列、付けた○× |

- 手書きは「1画書き終わるごと」に、少し待ってから（0.5秒程度）まとめて `draft` に保存します。
- 採点の確定は、**1つのトランザクションで** `attempts` と `sessions` に追加し、`draft` を消します。

#### state（状態。crates/app/src/state）

画面から呼ばれる窓口です。保存先とロジックを組み合わせます。状態はアプリ全体で1つずつ持ちます（`global!`）。

| モジュール | 責任 |
| --- | --- |
| `kanji.rs`・`vocab.rs` | 問題データ（単語）を取得して検査し、保持する。選んだテスト・範囲。解答記録と、そこから計算する復習・統計。英単語の4択とカードの回（1問答えるたびに記録） |
| `quiz.rs` | 手書きで答える回（漢字・英単語の書くテスト・紙の小テスト）。`quiz` の状態、手書きの自動保存、起動時の再開・破棄、確定 |
| `launcher.rs` | 新しい回を始める。途中の回があれば破棄してよいかを聞く |
| `data.rs` | `/data/` の読み込み（ログイン切れの 401 ならログイン画面へ。`index.html` が先に取り始めたものがあればそれを使う）、テストの一覧。データとテストの一覧は同時に取る |
| `export.rs` | JSONの書き出し（共有シートかダウンロード）と読み込み |
| `settings.rs` | 端末の設定（localStorage の `kanji-study:` で始まる名前） |
| `pwa.rs`・`speech.rs` | 更新の知らせ、読み上げ |
| `router.rs` | `location.hash` と今の画面を対応させる |

#### screens / components（画面。crates/app/src/screens、components）

- 画面は state を呼ぶだけで、IndexedDB や計算の細かいところを知らない。
- 回の状態と合わない画面に来たら合う画面へ移す見張り（`screens/ui.rs` の `guard_route`・`leave`）は、**今その画面にいるときだけ**動かす。画面を移った直後に、消える前の画面の見張りが移った先から戻さないため。
- キーボード操作は各画面が window に付け、画面を離れるときに外す（`dom::on_window_keydown`）。

#### functions（ログイン。functions/ と crates/auth）

| ファイル | 責任 |
| --- | --- |
| `functions/_middleware.js` | すべての要求で `crates/auth` に判断を聞き、そのとおりに答える（静的なファイルを返す・ヘッダーを足す・待つ）。`POST /login` のフォームを読む |
| `functions/lib/auth.js` | wasm との文字列（JSON）の受け渡し。wasm-bindgen は使わない |
| `crates/auth` | `/login`・`/logout`・`/robots.txt` 以外は Cookie を検証。無効なら、ページへのアクセスは `/login?next=…` へ転送、`/data/` などのデータ取得は 401。`/login` の GET はログイン画面、POST はパスワードを `AUTH_PASSWORD` と照合（長さに依存しない比較）して Cookie を発行。`/logout` は Cookie を消す |

- Cookie は `kanji_session=v1.<発行日時ms>.<有効期限ms>.<署名>`。署名は `AUTH_SECRET` による HMAC-SHA256（base64url）。`HttpOnly; Secure; SameSite=Lax; Max-Age=1年`。前の版と同じ。
- 環境変数（Cloudflare のシークレット）: `AUTH_PASSWORD`、`AUTH_SECRET`。2つそろっていなければ誰も入れない。`AUTH_SECRET` を変えると、全端末のログインが一度に無効になります。
- 間違ったパスワードには1秒待ってから返す（総当たり対策の簡単なもの）。

#### PWA と Service Worker

- `crates/build/src/sw.rs` がビルドのたびに sw.js を作る。アプリ本体（HTML、JS、wasm、CSS、アイコン、manifest）を版つきのキャッシュに事前に入れ、古い版のキャッシュ（前の版の Workbox のものも）を消す。事前に入れるときは `cache: "no-cache"` で取る（ページがもう取ったファイルは、変わっていないかを確かめるだけで中身を取り直さない）。
- 登録は前の版と同じく、ページを読み終えてから（load イベント。最初の読み込みと取り合わないように）。
- 問題データ（`questions.json`・`vocab.json`・`tests.json`）は「まずネット（4秒）、だめならキャッシュ」。フォントは使った分だけキャッシュする。
- **`/login`・`/logout`・`/data/` はページとして扱わない。** ログイン画面への転送の応答をキャッシュしてしまうと、オフラインで開けなくなるためです。
- 新しい版が出たら、出題中は更新せず、ホーム画面に「更新があります」と出して押したら切り替える（`SKIP_WAITING`）。

### 4.3 境界の守り方

- `kakitori-core` は画面の仕組み・web-sys に依存しない（ブラウザの関数は `platform.rs` の中だけで、wasm のときだけ `js-sys` を使う）。依存の向きはクレートの分け方でコンパイラーが守る。
- `kakitori-core` の計算は `cargo test` で確かめ、前の版と同じ結果になるかを `tests/parity.rs` で比べる。画面は E2E（`e2e/`）で確かめる。

---

## 5. リファクタの進め方

### 5.1 基本のルール

1. **リファクタは振る舞いを変えない。** 先にテストがあること、リファクタ前後でテストが全部通ることを条件にする。
2. **機能追加とリファクタを同じコミット・同じPRに混ぜない。**
3. **気づいたことはすぐ直さずに `docs/tech-debt.md` に書く。**
4. 保存の形式（IndexedDB・localStorage・JSON の書き出し）とログインの Cookie は変えない。変えるときは 5.5 の手順にする。

### 5.2 リファクタを始める目安

| 目安 | 例 |
| --- | --- |
| 同じ処理が3か所に出てきた | 問題IDの分解、日付の表示、○×の色付け |
| 1ファイルが600行を超えた、または画面の部品に計算が入り込んだ | 採点画面の中で正答率を計算している |
| 依存の向きのルールに例外を作りたくなった | ロジックから設定を直接読みたくなった → 引数で渡す |
| テストが書きにくい | 時刻や乱数を直接使っている → 引数にする |
| 名前が仕様書の言葉とずれた | 仕様書が「回」なのにコードが `round` と `session` で混ざる |

### 5.3 計算の速さの目安

統計・復習は生データから毎回計算する（1.2）。解答記録1万件で、復習と統計を合わせて 0.2 秒以内を目安にする。超えるようになったら、確定ごとに差分で更新する形を考える。

### 5.4 tech-debt.md の書き方

```
- [ ] 2026-12-01 漢字と英単語の解答画面で例文の表示が重複（目安: 3か所目で直す）
- [x] 2026-12-05 問題IDの分解を questions.rs に集約
```

直し終わった項目は、次に一覧を整理するときに消す（記録は git の履歴に残る）。

### 5.5 データ形式を変えるとき

- IndexedDB の形を変える: `index.html` の `__kakitoriDb.open` の版を上げ、古い版からの変換を書き、変換のテストを足す。
- バックアップJSONの形を変える: `schemaVersion` を上げ、`core/src/backup.rs` に変換を足す。古い形のファイルをいつでも読み込めることをテストで確認する。
- 問題データ: IDは変えない（仕様書 9.3）。`kakitori-build validate` でIDの重複、回の番号がテストをまたいで重ならないこと、`yomi` が `furu` にちょうど1回出ることなどを検査する。

---

## 6. ブランチと確かめ方

- `main` へのpushで本番（`kanji.taitan.uk`）にデプロイされる（Cloudflare Pages の設定は [cloudflare-setup.md](cloudflare-setup.md)）。
- **Rust への移行期間（2026-12-09〜）は、PR なしで `main` に入れてよい**（ユーザー指示）。push は大きな区切りでだけ行い、それまではコミットだけにする。移行が終わったら、前の版と同じく `develop` 向けの PR → まとめて `develop` → `main`（merge commit）に戻す。
- PR ごとに Cloudflare Pages のプレビューURLができる（ログインもかかる）ので、マージ前に iPad で確認できる。
- CI（GitHub Actions）で、rustfmt・clippy・単体テスト・ビルド・E2E（iPad・iPhone・PC）を通す。
- 動きを変えたら、同じコミットで `docs/spec.md`（と必要ならこの文書）を直す。
