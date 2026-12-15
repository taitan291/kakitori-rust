//! 英単語の画面（仕様書 13 章）

mod answer;
mod grading;
mod home;
mod list;
mod paper;
mod parts;
mod result;
mod sheet;
mod sheet_screen;
pub mod start;
mod stats;
mod study;

use crate::reactive::Rw;
use crate::state::quiz::vocab_quiz;
use crate::state::router::{self, Route};
use crate::state::vocab::{vocab_history, words};
use crate::view::View;

/// 英単語の画面を選ぶ
pub fn screen(r: Route) -> View {
    match r {
        Route::EnStudy => study::study_screen(),
        Route::EnWrite => answer::answer_screen(),
        Route::EnSheet => sheet_screen::sheet_screen(),
        Route::EnGrade => grading::grading_screen(),
        Route::EnResult => result::result_screen(),
        Route::EnList => list::list_screen(),
        Route::EnStats => stats::stats_screen(),
        // 英単語のホーム（Route::En）は screens/split.rs が home() で出す（ここから呼ぶと、分けた wasm の両方に入ってしまう）
        _ => View::None,
    }
}

/// 英単語のホーム（ほかの画面とは別の wasm に入れる。screens/split.rs）
pub fn home() -> View {
    home::home_screen()
}

/// 英単語のデータと記録を読む（英単語の画面を開いたとき1回だけ。screens/split.rs の vocab_load から）。
/// 途中の書き取りがあれば、英単語のホームで「再開 / 破棄」を聞く
pub async fn load(error: Rw<String>) {
    let (h, p, ()) = futures::join!(
        vocab_history().load(),
        vocab_quiz().check_pending(),
        words().load()
    );
    if let Err(e) = h.and(p) {
        error.set(e);
        return;
    }
    if vocab_quiz().pending.with_untracked(Option::is_some)
        && router::current_untracked() != Route::En
    {
        router::go(Route::En, true);
    }
}
