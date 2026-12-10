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

use leptos::prelude::*;

use crate::state::router::Route;

/// 英単語の画面を選ぶ
pub fn screen(r: Route) -> AnyView {
    match r {
        Route::EnStudy => view! { <study::StudyScreen /> }.into_any(),
        Route::EnWrite => view! { <answer::AnswerScreen /> }.into_any(),
        Route::EnSheet => view! { <sheet_screen::SheetScreen /> }.into_any(),
        Route::EnGrade => view! { <grading::GradingScreen /> }.into_any(),
        Route::EnResult => view! { <result::ResultScreen /> }.into_any(),
        Route::EnList => view! { <list::ListScreen /> }.into_any(),
        Route::EnStats => view! { <stats::StatsScreen /> }.into_any(),
        // 英単語のホーム（Route::En）は screens/split.rs が home() で出す（ここから呼ぶと、分けた wasm の両方に入ってしまう）
        _ => ().into_any(),
    }
}

/// 英単語のホーム（ほかの画面とは別の wasm に入れる。screens/split.rs）
pub fn home() -> AnyView {
    view! { <home::HomeScreen /> }.into_any()
}
