#!/usr/bin/env bash
# 本番用のビルド（dist/）。trunk build --release に、wasm を小さくする設定を足したもの。
#   bash scripts/build-release.sh
#
# 標準ライブラリ（std）を、panic のときに説明を作らずすぐ止まる形で作り直す（build-std）。
# panic の文言・ソースの場所・書式化の仕組みが wasm から消えて約6%小さくなる。
# build-std は Rust の安定版ではまだ試験中の機能なので、RUSTC_BOOTSTRAP=1 で使う
# （rust-toolchain.toml の rust-src が要る）。手元の確認用なら trunk build --release だけでも動く。
set -euo pipefail
cd "$(dirname "$0")/.."

export RUSTC_BOOTSTRAP=1
export CARGO_UNSTABLE_BUILD_STD=std,panic_abort
# .cargo/config.toml の erase_components もここに書く（環境変数のほうが優先されるため）
export CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="--cfg erase_components --cfg kakitori_split -Clink-args=--emit-relocs -Zunstable-options -Cpanic=immediate-abort -Zlocation-detail=none"

# 画面の wasm を2つに分ける（トップ・ホームだけを先に読む）。アプリには --cfg kakitori_split を付け
# （上の RUSTFLAGS。分けるのに要る --emit-relocs も）、Trunk の post_build で分ける（crates/build/src/split.rs）
export KAKITORI_SPLIT=1

# Cargo.toml の wasm-release（release ＋ 標準ライブラリだけ速さ優先）で作る
exec trunk build --release --cargo-profile wasm-release "$@"
