//! 結果（仕様書 6.2）

use crate::reactive::{Signal, memo};
use kakitori_core::quiz::QuizPhase;
use kakitori_core::random::{MathRandom, shuffle};
use kakitori_core::types::Mode;

use super::furu_text;
use crate::components::btn;
use crate::components::quiz::result_score;
use crate::screens::ui::guard_route;
use crate::state::kanji::{PlanKind, PracticePlan, Retry, practice_plan, questions};
use crate::state::launcher::launcher;
use crate::state::quiz::kanji_quiz;
use crate::state::router::{Route, go};
use crate::view::{View, dyn_view, el, many, untrack};

pub fn result_screen() -> View {
    let quiz = kanji_quiz();
    guard_route(quiz, Route::Result);
    let confirmed = memo(move || {
        quiz.quiz.with(|q| {
            q.as_ref()
                .filter(|q| q.phase == QuizPhase::Confirmed)
                .cloned()
        })
    });
    let wrong = memo(move || {
        confirmed.with(|q| {
            q.as_ref()
                .map(|q| q.wrong_question_ids())
                .unwrap_or_default()
        })
    });
    let total = memo(move || confirmed.with(|q| q.as_ref().map_or(0, |q| q.question_ids.len())));
    // 点数のカードの上に出す、何をしたか
    let title = Signal::derive(move || {
        confirmed
            .with(|q| {
                if q.as_ref().is_some_and(|q| q.mode == Mode::Review) {
                    "漢字・復習"
                } else {
                    "漢字・出題"
                }
            })
            .to_string()
    });

    // 間違えた問題だけで、すぐに次の回を始める（仕様書 6.2）
    let retry_wrong = move || {
        let Some(q) = confirmed.get_untracked() else {
            return;
        };
        let w = wrong.get_untracked();
        if w.is_empty() {
            return;
        }
        launcher().launch(shuffle(&w, &mut MathRandom), q.mode, q.range);
    };
    // 間違えた問題を、見ながら書いて練習してから解き直す
    let practice_then_retry = move || {
        let Some(q) = confirmed.get_untracked() else {
            return;
        };
        let w = wrong.get_untracked();
        if w.is_empty() {
            return;
        }
        practice_plan().set(Some(PracticePlan {
            kind: PlanKind::Retry,
            question_ids: w.clone(),
            retry: Retry {
                question_ids: shuffle(&w, &mut MathRandom),
                mode: q.mode,
                range: q.range,
            },
        }));
        quiz.close();
        go(Route::Practice, false);
    };
    let home = move || {
        quiz.close();
        go(Route::Home, false);
    };

    dyn_view(move || {
        if !confirmed.with(Option::is_some) {
            return View::None;
        }
        let has_wrong = !wrong.with(Vec::is_empty);
        let title = title.clone();
        untrack(move || {
            el("div")
                .class("mx-auto max-w-2xl space-y-5 p-4 pb-16")
                .child(result_score(
                    title,
                    Signal::derive(move || total.get() - wrong.with(Vec::len)),
                    total.into(),
                ))
                .child(has_wrong.then(|| {
                    el("section")
                        .child(
                            el("h2")
                                .class("mb-2 text-lg font-bold")
                                .dyn_text(move || format!("× の問題（{}）", wrong.with(Vec::len))),
                        )
                        .child(
                            el("ul")
                                .class("divide-y divide-stone-200 rounded-2xl border border-stone-200 bg-white")
                                .children(
                                    wrong
                                        .get_untracked()
                                        .into_iter()
                                        .filter_map(|id| questions().get_untracked(&id))
                                        .map(|q| {
                                            el("li")
                                                .class("flex items-center gap-4 p-3")
                                                .child(
                                                    el("span")
                                                        .class("min-w-20 font-serif text-2xl font-bold")
                                                        .text(&q.kanji),
                                                )
                                                .child(furu_text(&q.furu, &q.yomi, false, "text-base"))
                                                .into()
                                        })
                                        .collect(),
                                ),
                        )
                }))
                .child(
                    el("div")
                        .class("grid gap-3")
                        .child(has_wrong.then(|| {
                            many([
                                el("button")
                                    .class(btn::PRIMARY)
                                    .on("click", move |_| retry_wrong())
                                    .text("× だけもう一度")
                                    .into(),
                                el("button")
                                    .class(btn::SECONDARY)
                                    .on("click", move |_| practice_then_retry())
                                    .text("× を練習してから")
                                    .into(),
                            ])
                        }))
                        .child(
                            el("button")
                                .class(if has_wrong { btn::SECONDARY } else { btn::PRIMARY })
                                .on("click", move |_| home())
                                .text("ホーム"),
                        ),
                )
                .into()
        })
    })
}
