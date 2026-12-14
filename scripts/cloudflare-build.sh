#!/usr/bin/env bash
# Cloudflare Pages のビルド（docs/cloudflare-setup.md）。
#   ビルドコマンド: bash scripts/cloudflare-build.sh    ビルド出力ディレクトリ: dist
# Cloudflare のビルド環境には Rust がないので、rustup と Trunk を入れてから scripts/build-release.sh でビルドする。
# 手元でも同じように動く（入っていれば入れない）。
set -euo pipefail

TRUNK_VERSION=0.22.2

if ! command -v cargo >/dev/null 2>&1; then
  if [ -x "$HOME/.cargo/bin/cargo" ]; then
    export PATH="$HOME/.cargo/bin:$PATH"
  else
    echo "Rust を入れます（rustup）"
    # sh.rustup.rs のスクリプトが取ってくるのと同じ rustup-init を、配布元から直接取る
    # （rustup-init は自分のファイル名で動きを変えるので、名前は rustup-init のままにする）
    rustup_dir="$(mktemp -d)"
    curl --proto '=https' --tlsv1.2 -sSfL -o "$rustup_dir/rustup-init" \
      https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init
    chmod +x "$rustup_dir/rustup-init"
    "$rustup_dir/rustup-init" -y --profile minimal --default-toolchain none --no-modify-path
    rm -rf "$rustup_dir"
    export PATH="$HOME/.cargo/bin:$PATH"
  fi
fi
# rust-toolchain.toml の版と wasm32-unknown-unknown を入れる
rustup show active-toolchain >/dev/null 2>&1 || rustup toolchain install
rustup target add wasm32-unknown-unknown >/dev/null

if ! command -v trunk >/dev/null 2>&1; then
  echo "Trunk ${TRUNK_VERSION} を入れます"
  # Cloudflare のビルド環境（Ubuntu 22.04、glibc 2.35）では gnu 版が GLIBC_2.39 を求めるので、静的リンクの musl 版を使う
  curl -sSfL "https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-x86_64-unknown-linux-musl.tar.gz" |
    tar -xz -C "$HOME/.cargo/bin" trunk
fi

cargo --version
trunk --version
# 問題データの取得（KANJI_DATA_TAKEN）・ログインの WebAssembly（functions/lib/）・フォント・sw.js は
# Trunk.toml のフックで作る
if ! bash scripts/build-release.sh; then
  # wasm を小さくする設定（build-std）は Rust の試験中の機能なので、Rust の版が上がって使えなくなったときは
  # いつもの設定でビルドして、デプロイは止めない（CI の scripts/build-release.sh は失敗するので気づける）
  echo "wasm を小さくする設定でビルドできなかったので、いつもの設定でビルドします"
  trunk build --release
fi
