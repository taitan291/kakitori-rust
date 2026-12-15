//! 漢字の画面
//!
//! 段 1（試作）では漢字のホームだけを移した。ほかの画面のファイル（answer.rs など）は Leptos の版のままで、
//! まだ組み込んでいない（段 3〜5 で移す）

pub(crate) mod answer;
mod home;
mod list;
mod practice;
mod range_picker;
mod result;
mod review;
mod setup;
mod stats;

use kakitori_core::kanji::split_furu;
use kakitori_core::test_index::test_label;

use crate::state::kanji::questions;
use crate::state::router::Route;
use crate::view::{El, View, dyn_view, el};

/// 漢字の画面を選ぶ
pub fn screen(r: Route) -> View {
    match r {
        Route::List => list::list_screen(),
        Route::Practice => practice::practice_screen(),
        Route::Stats => stats::stats_screen(),
        Route::Review => review::review_screen(),
        Route::Result => result::result_screen(),
        Route::Setup => setup::setup_screen(),
        Route::Answer => answer::answer_screen(),
        Route::Grading => answer::grading_screen(),
        Route::Settings => super::common::settings_screen(),
        Route::Trial => super::common::trial_screen(),
        _ => home::home_screen(),
    }
}

/// 漢字のホーム（最初に読む wasm に入れる）
pub fn home() -> View {
    home::home_screen()
}

/// 例文。yomi の部分を太字にする（仕様書 9.1）。vertical なら縦書き
pub fn furu_text(furu: &str, yomi: &str, vertical: bool, class: &str) -> El {
    let p = split_furu(furu, yomi);
    el("p")
        .class(&format!(
            "leading-relaxed break-words {} {class}",
            if vertical { "tategaki" } else { "" }
        ))
        .attr("data-testid", "furu")
        .text(&p.before)
        .child(
            el("strong")
                .class("font-black text-stone-950 underline decoration-amber-400 decoration-4 underline-offset-4")
                .text(&p.bold),
        )
        .text(&p.after)
}

/// 漢字のテストをしぼっているときに、画面の見出しの横に出す（仕様書 9.6）
pub fn test_badge() -> View {
    let q = questions();
    dyn_view(move || {
        q.selected_tests
            .get()
            .map(|ts| {
                el("span")
                    .class("rounded-full bg-stone-200 px-3 py-1 text-sm text-stone-700")
                    .attr("data-testid", "test-badge")
                    .text(
                        &ts.iter()
                            .map(|t| test_label(&t.info))
                            .collect::<Vec<_>>()
                            .join("・"),
                    )
            })
            .into()
    })
}
