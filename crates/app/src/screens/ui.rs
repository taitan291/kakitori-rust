//! 画面で使う小さな道具

// use_media・use_box・Toggle は Leptos の版にある（まだ移していない）
use crate::reactive::effect;
use kakitori_core::platform::local_parts;

use crate::state::quiz::HwQuiz;
use crate::state::router::{self, Route};

/// 日時を ja-JP の toLocaleString と同じ形にする（例: 2026/12/9 4:03:05）
pub fn fmt_locale(ms: f64) -> String {
    let p = local_parts(ms);
    format!(
        "{}/{}/{} {}:{:02}:{:02}",
        p.year, p.month, p.day, p.hour, p.minute, p.second
    )
}

/// 回の状態と合わない画面に来たら、合う画面へ移す
pub fn guard_route(quiz: HwQuiz, here: Route) {
    effect(move || {
        let r = quiz.route();
        if r != here {
            leave(here, r);
        }
    });
}

/// 今この画面にいるときだけ、別の画面へ移す（replace）。
/// 画面を移った直後に、消える前の画面の見張りが動いても、移った先から戻さないため
pub fn leave(here: Route, to: Route) {
    if router::current_untracked() == here {
        router::go(to, true);
    }
}

/// 押せないリンク（テストを1つも選んでいないとき）にもできるリンクの属性
pub fn link_href(disabled: bool, href: &'static str) -> Option<&'static str> {
    (!disabled).then_some(href)
}
