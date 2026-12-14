# Cloudflare Pages の設定手順（本人が行う作業）

Rust・Leptos 版（`taitan291/kakitori-rust`）を Cloudflare Pages で動かす手順です。前の版（`taitan291/kakitori`）の Pages プロジェクトの設定と、ほとんど同じです。違うのは**リポジトリ**と**ビルドコマンド**だけで、環境変数（`AUTH_PASSWORD`・`AUTH_SECRET`・`KANJI_DATA_TAKEN`）は同じものを使います。

## 0. 前の版のプロジェクトをどうするか

どちらかを選びます。

- **A. 新しい Pages プロジェクトを作る（おすすめ）**: 下の 1〜4 で `kakitori-rust` のプロジェクトを作り、`*.pages.dev` で確かめてから、`kanji.taitan.uk` のカスタムドメインを前のプロジェクトから外して新しいプロジェクトに付け替える。うまくいかなければ、ドメインを前のプロジェクトに戻すだけで元に戻せる。
- **B. 前のプロジェクトのリポジトリを付け替える**: Cloudflare の Pages プロジェクトは、つながっている Git リポジトリを後から変えられないことがあるため、A のほうが確実です。

`AUTH_SECRET` を前と同じ値にすれば、前の版でしたログインはそのまま使えます（Cookie の形は同じ）。

## 1. Pages プロジェクトを作る

> **注意**: いまのダッシュボードでは、最初に出る「アプリケーションを作成」の流れで進むと **Workers** のプロジェクトになります（「Deploy command: `npx wrangler deploy`」の欄がある画面）。このサイトは **Pages**（Pages Functions でログインを行う）なので、その画面では進めず **Back** で戻ってください。

1. Cloudflare のダッシュボード → **Workers & Pages** → **作成** → **Pages** タブ → **既存の Git リポジトリをインポート**（Git に接続）
2. GitHub の `taitan291/kakitori-rust` を選ぶ（Cloudflare の GitHub アプリにこのリポジトリへのアクセスを許可する）
3. ビルドの設定:
   - フレームワーク プリセット: なし
   - ビルドコマンド: `bash scripts/cloudflare-build.sh`
   - ビルド出力ディレクトリ: `dist`
   - 本番ブランチ: `main`
   - Cloudflare のビルド環境には Rust がないので、スクリプトが rustup と Trunk を入れてから `scripts/build-release.sh`（`trunk build --release` に wasm を小さくする設定を足したもの）でビルドします。Cloudflare は Rust のキャッシュを残さないので、毎回 Rust を入れて全部コンパイルします。Cloudflare と同じ Ubuntu 22.04 の空の環境（4 CPU）で試すと約4分でした（Cloudflare のビルドの上限は20分）。
   - 「デプロイコマンド」の欄が出たら、それは Workers の画面です（上の注意を参照）

ログインの判断は Rust（`crates/auth`）を WebAssembly にしたもので、ビルドが `functions/lib/kakitori_auth.wasm` に置きます。Pages Functions（`functions/_middleware.js`）がそれを読み込むので、Functions の設定は要りません。

## 2. ログイン用のシークレットを設定する

**設定** → **変数とシークレット** で、**本番とプレビューの両方**に次の3つを「暗号化（シークレット）」で追加します（前の版と同じ）。

| 名前               | 値                                                                                                                          |
| ------------------ | --------------------------------------------------------------------------------------------------------------------------- |
| `AUTH_PASSWORD`    | ログインのパスワード（長めのもの）                                                                                          |
| `AUTH_SECRET`      | Cookie 署名用のランダムな文字列。例: `openssl rand -base64 32` の出力。前の版と同じ値にすると、前のログインがそのまま使える |
| `KANJI_DATA_TAKEN` | 問題データ（非公開リポジトリ `taitan291/kakitori-data`）を読むための GitHub トークン。下の 2.1 を参照                       |

- ログインはパスワードだけです（ユーザー名はありません）。
- `AUTH_PASSWORD`・`AUTH_SECRET` のどちらかが無いと、誰もログインできません（安全側に倒しています）。
- 追加・変更したあとは、**デプロイをやり直す**と反映されます（**デプロイ** → 最新のもの → **再試行**）。
- パスワードを変えたいとき: `AUTH_PASSWORD` を変えて再デプロイ。
- 全端末のログインを一度に無効にしたいとき（端末をなくしたときなど）: `AUTH_SECRET` を変えて再デプロイ。

### 2.1 問題データ用のトークン（`KANJI_DATA_TAKEN`）

問題データは教材をもとにしているので、公開リポジトリには入れず `taitan291/kakitori-data`（非公開）に置いています。ビルドのとき `crates/build`（`kakitori-build data`）がこのトークンで取ってきます。前の版のトークンをそのまま使えます。

1. GitHub → Settings → Developer settings → **Personal access tokens** → **Fine-grained tokens** → **Generate new token**
2. Repository access: **Only select repositories** → `taitan291/kakitori-data`
3. Permissions: **Contents: Read-only**（ほかは付けない）
4. 期限を決めて作り、表示された値を Cloudflare の `KANJI_DATA_TAKEN` に貼る（本番とプレビューの両方）
5. 期限が切れると本番ビルドが失敗します。そのときは作り直して値を入れ替え、再デプロイします。

### 2.2 問題を足したら自動で作り直す（Deploy Hook）

1. Pages プロジェクト → **設定** → **ビルド** → **デプロイフック** → **追加**（名前は `kakitori-data`、ブランチは `main`）
2. 表示された URL を、GitHub の `taitan291/kakitori-data` → Settings → Secrets and variables → Actions の `CF_DEPLOY_HOOK_URL` に入れる（新しいプロジェクトにしたときは、前の URL と入れ替える）

## 3. 独自ドメイン `kanji.taitan.uk`

1. （A のとき）前の Pages プロジェクト → **カスタムドメイン** → `kanji.taitan.uk` を外す
2. 新しい Pages プロジェクト → **カスタムドメイン** → **カスタムドメインを設定** → `kanji.taitan.uk`
3. `taitan.uk` の DNS が Cloudflare にあれば、CNAME は自動で作られます。

## 4. 確認

- `https://kanji.taitan.uk/` を開くとログイン画面に転送される
- `https://kanji.taitan.uk/data/questions.json` をログインなしで開くと 401
- `*.pages.dev` の URL と、PR ごとのプレビュー URL でもログインが出る
- ビルドのログに「kakitori-data@main から ◯ 個のファイルを取得しました」と出る（「見本（example/）を使います」ではない）
- ビルドのログに「auth: functions/lib/kakitori_auth.wasm を作りました」と出る
- 前の版で記録した統計・復習リストがそのまま出る（同じドメインなら端末の記録はそのまま使われる）

## 5. 名前を変えずに残しているもの

- 端末に保存した記録（IndexedDB の `kanji-study`・`kanji-study-vocab`、localStorage の `kanji-study:` で始まる設定）と JSON の書き出しの形式名 `kanji-study-backup`、ログインの Cookie の名前 `kanji_session` は、記録とログインを引き継ぐためにそのままにしています。
- ビルドは `taitan291/kakitori-data` を読み、見つからない（404）ときだけ前の名前（`kanji-study-dict`）を読みます。
