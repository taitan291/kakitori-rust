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
mod start;
mod stats;
mod study;

use crate::state::router::Route;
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
