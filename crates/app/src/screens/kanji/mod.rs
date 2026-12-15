//! 漢字の画面
//!
//! 段 1（試作）では漢字のホームだけを移した。ほかの画面のファイル（answer.rs など）は Leptos の版のままで、
//! まだ組み込んでいない（段 3〜5 で移す）

mod home;

use crate::state::router::Route;
use crate::view::View;

/// 漢字の画面を選ぶ
pub fn screen(r: Route) -> View {
    match r {
        Route::Setup
        | Route::Review
        | Route::Practice
        | Route::Stats
        | Route::List
        | Route::Answer
        | Route::Grading
        | Route::Result
        | Route::Settings
        | Route::Trial => super::not_ported(r),
        _ => home::home_screen(),
    }
}
