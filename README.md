# kakitori

漢字の書き取りを手書きで練習するための個人用Webサイト（https://kanji.taitan.uk ）。
例文の太字の読みを見て漢字を手書きし、正しい漢字と見比べて○×で自己採点します。間違えた問題は復習リストに入り、統計で苦手な漢字がわかります。
トップで「漢字」か「英単語」を選びます。英単語（COCET英単語）は、いつもの小テストと同じ紙面に手書きする「小テスト」、A・B・C の4択の「テスト」、カード・4択・A・B・C を書く（手書きかキーボード）「練習」があります（仕様書 13章）。

- **Rust ＋ [Leptos](https://leptos.dev/)（WebAssembly）＋ Tailwind CSS** の静的サイト。Cloudflare Pages で配信し、Pages Functions で簡単なログインをかけています（ログインの判断も Rust）。
- 2026-12-09 に Vite＋Svelte の前の版（`taitan291/kakitori`）から移しました。画面・動き・保存の形・ログインは前の版と同じで、前の版の画面のテスト（Playwright）をそのまま通しています。
- 解答の記録はその端末のブラウザ（IndexedDB）にだけ保存します。サーバーには何も送りません。PWA としてオフラインでも動きます。

## リポジトリの分け方

| リポジトリ                        | 公開   | 中身                                                                                                               |
| --------------------------------- | ------ | ------------------------------------------------------------------------------------------------------------------ |
| `taitan291/kakitori-rust`（ここ） | 公開   | アプリのコード、テスト、仕様書・設計書                                                                             |
| `taitan291/kakitori-data`         | 非公開 | 定期テストごとの漢字の問題 `kanji/` と COCET の英単語 `coset/`（他人の作成物・教材をもとにしているため公開しない） |
| `taitan291/kakitori`              | 公開   | 前の版（Vite＋Svelte）                                                                                             |

このリポジトリには問題データが入っていません。ビルドのときに `kakitori-data` から取ってきます（下の「問題データの取り込み」）。手元やテストでは、同じ並びの自作の見本データ [`example/`](example)（漢字129問・英単語30語、テスト2つずつ）で動きます。

- 仕様書: [docs/spec.md](docs/spec.md)
- 設計書: [docs/design-plan.md](docs/design-plan.md)
- あとで直すこと: [docs/tech-debt.md](docs/tech-debt.md)
- Cloudflare Pages の設定: [docs/cloudflare-setup.md](docs/cloudflare-setup.md)

## 開発の始め方

```sh
nix develop      # Rust（rust-toolchain.toml の版）、Trunk、Node.js 22、wrangler、treefmt と pre-commit フック
trunk serve      # http://127.0.0.1:8080
```

Nix を使わない場合は [rustup](https://rustup.rs/) と [Trunk](https://trunkrs.dev/)（`cargo install trunk --locked`）を入れます。`rust-toolchain.toml` の版と `wasm32-unknown-unknown` は rustup が自動で入れます。

本物の問題データで動かしたいときは、`kakitori-data` を隣に clone して `KANJI_DATA_DIR=../kakitori-data trunk serve` とします。指定しなければ見本データで動きます。

| コマンド                                                                      | 内容                                         |
| ----------------------------------------------------------------------------- | -------------------------------------------- |
| `bash scripts/build-release.sh`                                               | 本番用のビルド（`dist/`）                    |
| `cargo test --workspace --exclude kakitori-app`                               | 単体テスト（計算・ビルドの道具・ログイン）   |
| `cargo clippy --workspace --exclude kakitori-app -- -D warnings`              | 静的チェック（手元で動く部分）               |
| `cargo clippy -p kakitori-app --target wasm32-unknown-unknown -- -D warnings` | 静的チェック（画面）                         |
| `cd e2e && npm ci && npx playwright test`                                     | 画面のテスト（先に本番用のビルド）           |
| `cargo run -p kakitori-build -- validate ../kakitori-data`                    | 問題データの検査                             |
| `nix fmt`                                                                     | treefmt で全体を整形（Rust・Nix・JS）        |

## ログイン（Cloudflare Pages Functions）

`functions/_middleware.js` が、`/login` 以外の全ページと問題データを守ります。判断は `crates/auth`（Rust）を WebAssembly にしたもので、ビルドが `functions/lib/kakitori_auth.wasm` に置きます。パスワードだけで入ります（利用者は本人1人なのでユーザー名はありません）。認証情報は環境変数（`AUTH_PASSWORD`、`AUTH_SECRET`）です。Cookie の形は前の版と同じなので、前の版でしたログインはそのまま使えます。

手元でログインを含めて試すとき:

```sh
bash scripts/build-release.sh
cp .dev.vars.example .dev.vars          # 値は手元用
wrangler pages dev dist --port 8788     # http://localhost:8788
```

## デプロイ（Cloudflare Pages）

- `main` に push すると本番（https://kanji.taitan.uk ）に、それ以外のブランチはプレビュー URL に自動でデプロイされます。
- Rust への移行期間は、PR なしで `main` に入れています。移行が終わったら、`develop` 向けの PR で進め、まとめて `develop` → `main` に入れる形に戻します。
- ビルドコマンドは `bash scripts/cloudflare-build.sh`（Cloudflare のビルド環境に rustup と Trunk を入れてから `scripts/build-release.sh`）、出力先は `dist`。
- Pages の変数とシークレット（本番とプレビューの両方。前の版と同じ）:

| 名前               | 用途                                                                    |
| ------------------ | ----------------------------------------------------------------------- |
| `AUTH_PASSWORD`    | ログインのパスワード                                                    |
| `AUTH_SECRET`      | ログイン Cookie の署名用の秘密の値                                      |
| `KANJI_DATA_TAKEN` | `kakitori-data` を読むための GitHub トークン（Contents の読み取りだけ） |

設定の手順は [docs/cloudflare-setup.md](docs/cloudflare-setup.md) を参照してください。

## 問題を足す・直す

問題データは教材をもとにしているため、このリポジトリには入れず、非公開リポジトリ `taitan291/kakitori-data` に定期テストごとに置いています（[docs/spec.md](docs/spec.md) の 9.6）。テストIDは「年-学年-定期テスト」（例: `2026-2-2E`。定期テストは `1M` 前期中間・`1E` 前期期末・`2M` 後期中間・`2E` 後期期末）です。

1. `kakitori-data` を編集する。
   - 漢字: `kanji/<テストID>/kanji.json`（形式は [docs/spec.md](docs/spec.md) の 9.2）。新しいテストはフォルダーを足す。
     - 回の番号と問題番号（ID `"49-1"` など）は一度決めたら変えない。直すときは中身だけを直す。回の番号はテストをまたいで重ならないようにする。
     - `yomi` は `furu` の中にちょうど1回出てくるようにする。
   - 英単語: 一覧は `coset/coset.csv`。テストに出る範囲は `coset/<テストID>.json` に、小テストの回ごとに番号を書く（`{"1": {"date": "2026-12-08", "words": "351-375"}, "2": "376-400"}`。日付は省いてよい。仕様書 9.6）。
2. 検査する: このリポジトリで `cargo run -p kakitori-build -- validate ../kakitori-data`（ビルドでも自動で検査される）。
3. `kakitori-data` の `main` に push すると、その GitHub Actions が Cloudflare Pages の Deploy Hook を呼んでサイトを作り直す。アプリは次に開いたとき（ネットにつながっていれば）新しい問題を読み込む。

### 問題データの取り込み（`kakitori-build data`）

`trunk serve` と `trunk build` の最初に自動で動き（`Trunk.toml` のフック）、`kakitori-data` の `kanji/` と `coset/` をまとめて、`public/data/` に `questions.json`・`vocab.json`・`tests.json`（git には入らない）を作ります。

| 条件                                | 使うデータ                                            |
| ----------------------------------- | ----------------------------------------------------- |
| `KANJI_DATA_DIR` がある             | そのフォルダー（手元の `kakitori-data`）              |
| `KANJI_DATA_TAKEN` がある           | GitHub から `kakitori-data` の中身を取得              |
| すでに `public/data/` に3つともある | そのまま                                              |
| どれもない                          | 見本データ（`example/`、自作の漢字129問・英単語30語） |

テストと CI は見本データで動きます。Cloudflare Pages の本番ビルド（`main`）で本物が取れないときは、ビルドを失敗させます。

## パスワードを変える

Cloudflare の Pages プロジェクト → 設定 → 変数とシークレット で `AUTH_PASSWORD` を変えて再デプロイします。
全端末のログインを一度に無効にしたいときは `AUTH_SECRET` も変えます。詳しくは [docs/cloudflare-setup.md](docs/cloudflare-setup.md)。

## 使い方のメモ

- iPad / iPhone では Safari の「ホーム画面に追加」から開いて使う（7日間開かないと記録が消える Safari の仕組みを避けるため）。
- 記録はその端末のブラウザの中だけにある。設定画面からときどき JSON を書き出しておく。
- キーボード: 解答画面は ←→ で移動、Ctrl/⌘+Z で1つ戻す、Ctrl/⌘+Shift+Z でやり直す、E でペン/消しゴム。採点画面は O / X（または 1 / 2）。英単語の紙の小テストは + − 0 で拡大・縮小・元の大きさ、H で移動の道具。

## 構成

設計書（[docs/design-plan.md](docs/design-plan.md)）の3章・4章のとおりです。

| クレート・フォルダー | 役割                                                                                           |
| -------------------- | ---------------------------------------------------------------------------------------------- |
| `crates/core`        | 画面にもブラウザにも依存しない計算（復習、統計、統合、出題、紙面、PDF など）                   |
| `crates/app`         | 画面（Leptos）。`screens/`・`components/` → `state/` → `storage/`・`handwriting/` の順に依存   |
| `crates/build`       | ビルドの道具（問題データの取得と検査、フォントを使う文字だけに減らす、sw.js、ログインの wasm） |
| `crates/auth`        | ログインの判断（WebAssembly にして `functions/` から呼ぶ）                                     |
| `functions/`         | Cloudflare Pages Functions（要求を読んで答えるだけ）                                           |
| `e2e/`               | 画面のテスト（Playwright）                                                                     |

## ライセンス

このリポジトリのコードと文書は [MIT ライセンス](LICENSE) です。問題データ（非公開リポジトリ `kakitori-data`）は含まれず、このライセンスの対象外です。

サイトに同梱しているもののライセンス:

- フォント [Noto Sans JP](https://fonts.google.com/noto/specimen/Noto+Sans+JP)（`@fontsource-variable/noto-sans-jp`。ビルドのときに取ってきて減らす）: SIL Open Font License 1.1
- アイコン [Material Symbols](https://github.com/google/material-design-icons): Apache License 2.0
- 手書きの線の輪郭: [perfect-freehand](https://github.com/steveruizok/perfect-freehand)（MIT, Copyright (c) 2021 Stephen Ruiz）を Rust に移したもの
- フォントを減らす: [HarfBuzz](https://github.com/harfbuzz/harfbuzz)（Old MIT）の hb-subset（[harfbuzzjs](https://github.com/harfbuzz/harfbuzzjs) の WebAssembly をビルドのときに使う。サイトには入らない）
- 英単語の発音記号（`kakitori-data` の `coset.csv` の `ipa` 列）: [ipa-dict](https://github.com/open-dict-data/ipa-dict) の `en_US` をもとに作成。MIT License, Copyright (c) 2016 dohliam
- そのほかの Rust のクレート（Leptos、wasm-bindgen、serde など）: それぞれのライセンス（MIT、Apache-2.0 など）
