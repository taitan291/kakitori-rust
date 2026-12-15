//! kakitori の画面（web-sys で DOM を直接つくる、ブラウザで動く）

// 画面の大きさは前の版（JavaScript の Math.min・Math.max）と同じ順で決める
#![allow(
    clippy::manual_clamp,
    clippy::type_complexity,
    clippy::redundant_closure
)]
// 段 1（試作）のあいだだけ。まだ移していない画面が使う state の関数が使われずに残るため
#![allow(dead_code)]

mod components;
mod dom;
mod handwriting;
mod reactive;
mod screens;
mod state;
mod storage;
mod view;

fn main() {
    console_error_panic_hook::set_once();
    state::init_root();
    state::router::listen();
    state::quiz::listen_visibility();
    state::speech::init();
    // オフライン用の登録は、前の版と同じくページを読み終えてから（最初の読み込みと取り合わないように）
    dom::after_load(|| state::pwa::pwa().register());
    // 画面はアプリ全体の持ち主の下で作る
    state::root().with(|| view::mount_to_body(screens::app()));
}
