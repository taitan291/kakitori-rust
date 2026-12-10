#!/usr/bin/env bash
# Trunk のフック（Trunk.toml）から kakitori-build を動かす。
# build-release.sh の build-std の設定はアプリの wasm のためだけのものなので、ここでは外す
# （ビルドの道具と crates/auth のログインの wasm は、いつもの標準ライブラリで作る）。
set -euo pipefail
cd "$(dirname "$0")/.."
unset RUSTC_BOOTSTRAP CARGO_UNSTABLE_BUILD_STD CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS
exec cargo run --quiet --release -p kakitori-build -- "$@"
