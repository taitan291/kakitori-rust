//! 漢字の画面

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
use leptos::prelude::*;

use super::common::{SettingsScreen, TrialScreen};
use crate::state::kanji::questions;
use crate::state::router::Route;

/// 漢字の画面を選ぶ
pub fn screen(r: Route) -> AnyView {
    match r {
        Route::Setup => view! { <setup::SetupScreen /> }.into_any(),
        Route::Review => view! { <review::ReviewScreen /> }.into_any(),
        Route::Practice => view! { <practice::PracticeScreen /> }.into_any(),
        Route::Stats => view! { <stats::StatsScreen /> }.into_any(),
        Route::List => view! { <list::ListScreen /> }.into_any(),
        Route::Answer => view! { <answer::AnswerScreen /> }.into_any(),
        Route::Grading => view! { <answer::GradingScreen /> }.into_any(),
        Route::Result => view! { <result::ResultScreen /> }.into_any(),
        Route::Settings => view! { <SettingsScreen /> }.into_any(),
        Route::Trial => view! { <TrialScreen /> }.into_any(),
        _ => home(),
    }
}

/// 漢字のホーム（最初に読む wasm に入れる。screens/split.rs）
pub fn home() -> AnyView {
    view! { <home::HomeScreen /> }.into_any()
}

/// 例文。yomi の部分を太字にする（仕様書 9.1）。vertical なら縦書き
#[component]
pub fn FuruText(
    furu: String,
    yomi: String,
    #[prop(optional)] vertical: bool,
    #[prop(default = "")] class: &'static str,
) -> impl IntoView {
    let p = split_furu(&furu, &yomi);
    view! {
        <p
            class=format!("leading-relaxed break-words {} {class}", if vertical { "tategaki" } else { "" })
            data-testid="furu"
        >
            {p.before}
            <strong class="font-black text-stone-950 underline decoration-amber-400 decoration-4 underline-offset-4">
                {p.bold}
            </strong>
            {p.after}
        </p>
    }
}

/// 漢字のテストをしぼっているときに、画面の見出しの横に出す（仕様書 9.6）
#[component]
pub fn TestBadge() -> impl IntoView {
    let q = questions();
    move || {
        q.selected_tests.get().map(|ts| {
            view! {
                <span class="rounded-full bg-stone-200 px-3 py-1 text-sm text-stone-700" data-testid="test-badge">
                    {ts.iter().map(|t| test_label(&t.info)).collect::<Vec<_>>().join("・")}
                </span>
            }
        })
    }
}
