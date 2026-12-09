//! kakitori の画面（Leptos、ブラウザで動く）

mod components;
mod dom;
mod handwriting;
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
