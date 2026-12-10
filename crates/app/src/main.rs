//! kakitori の画面（Leptos、ブラウザで動く）

// 画面の大きさは前の版（JavaScript の Math.min・Math.max）と同じ順で決める。
// コールバックの型と view! の中のクロージャは Leptos の書き方に合わせる
#![allow(
    clippy::manual_clamp,
    clippy::type_complexity,
    clippy::redundant_closure
)]

mod components;
mod dom;
mod handwriting;
mod reactive;
mod screens;
mod state;
mod storage;

fn main() {
    console_error_panic_hook::set_once();
    state::init_root();
    state::router::listen();
    state::quiz::listen_visibility();
    state::speech::init();
    state::pwa::pwa().register();
    leptos::mount::mount_to_body(screens::App);
}
