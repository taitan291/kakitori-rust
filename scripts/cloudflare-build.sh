#!/usr/bin/env bash
# Cloudflare Pages のビルド（docs/cloudflare-setup.md）。
#   ビルドコマンド: bash scripts/cloudflare-build.sh    ビルド出力ディレクトリ: dist
# Cloudflare のビルド環境には Rust がないので、rustup と Trunk を入れてから trunk build --release する。
# 手元でも同じように動く（入っていれば入れない）。
set -euo pipefail

TRUNK_VERSION=0.22.2

if ! command -v cargo >/dev/null 2>&1; then
  if [ -x "$HOME/.cargo/bin/cargo" ]; then
    export PATH="$HOME/.cargo/bin:$PATH"
  else
    echo "Rust を入れます（rustup）"
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
      sh -s -- -y --profile minimal --default-toolchain none
    export PATH="$HOME/.cargo/bin:$PATH"
  fi
fi
# rust-toolchain.toml の版と wasm32-unknown-unknown を入れる
rustup show active-toolchain >/dev/null 2>&1 || rustup toolchain install
rustup target add wasm32-unknown-unknown >/dev/null

if ! command -v trunk >/dev/null 2>&1; then
  echo "Trunk ${TRUNK_VERSION} を入れます"
  curl -sSfL "https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-x86_64-unknown-linux-gnu.tar.gz" |
    tar -xz -C "$HOME/.cargo/bin" trunk
fi

cargo --version
trunk --version
# 問題データの取得（KANJI_DATA_TAKEN）・ログインの WebAssembly（functions/lib/）・フォント・sw.js は
# Trunk.toml のフックで作る
trunk build --release
