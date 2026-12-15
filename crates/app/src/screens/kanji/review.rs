//! 復習の出題（仕様書 6.3）。連続正解の少ないもの、間違いの多いものを優先

use crate::reactive::{Callback, Rw, Signal, memo};
use std::collections::HashSet;

use kakitori_core::format::format_remaining;
use kakitori_core::kanji::range::{all_rounds_range, compact_range, resolve_range};
use kakitori_core::picker::{pick_review, resolve_count};
use kakitori_core::random::MathRandom;
use kakitori_core::review::ReviewEntry;
use kakitori_core::types::{Mode, RangeSpec};

use super::range_picker::range_picker;
use super::test_badge;
use crate::components::quiz::count_picker;
use crate::components::{CARD, Header, btn, screen_header, start_bar};
use crate::state::kanji::{PlanKind, PracticePlan, Retry, history, practice_plan, questions};
use crate::state::launcher::launcher;
use crate::state::router::{Route, go};
use crate::state::settings::settings;
use crate::view::{View, dyn_text, dyn_view, el, many, show_else};

pub fn review_screen() -> View {
    let q = questions();
    let h = history();
    let wanted = Rw::new(settings().with_untracked(|s| s.last_count));
    let all_count = memo(move || h.review.with(|r| r.len()));
    // 復習リストにある問題（範囲の選択肢はこの中の回だけ）
    let review_questions = memo(move || {
        h.review.with(|r| {
            q.list.with(|l| {
                l.iter()
                    .filter(|x| r.contains(&x.id))
                    .cloned()
                    .collect::<Vec<_>>()
            })
        })
    });
    // 範囲。None は「すべての回」
    let chosen = Rw::new(None::<RangeSpec>);
    let range = memo(move || {
        chosen
            .get()
            .unwrap_or_else(|| review_questions.with(|l| all_rounds_range(l)))
    });
    let entries = memo(move || {
        let in_range: HashSet<String> = review_questions
            .with(|l| range.with(|r| resolve_range(l, r)))
            .into_iter()
            .collect();
        h.review.with(|r| {
            r.entries()
                .filter(|e| in_range.contains(&e.question_id))
                .cloned()
                .collect::<Vec<ReviewEntry>>()
        })
    });
    let count = memo(move || resolve_count(wanted.get(), entries.with(Vec::len)));
    let breakdown = memo(move || q.scope.with(|s| h.breakdown_in(s.as_ref())));

    let start = move || {
        let c = count.get_untracked();
        if c == 0 {
            return;
        }
        let ids = entries.with_untracked(|e| pick_review(e, c, &mut MathRandom));
        launcher().launch(ids, Mode::Review, Some(range.get_untracked()));
    };
    // これから復習する問題を、見ながら書いて練習してから復習を始める。
    // 途中の回があるときは、練習を始める前に破棄してよいかを聞く（練習のあとでは遅い）
    let practice_then_start = move || {
        let c = count.get_untracked();
        if c == 0 {
            return;
        }
        let ids = entries.with_untracked(|e| pick_review(e, c, &mut MathRandom));
        let picked: HashSet<String> = ids.iter().cloned().collect();
        let snapshot = range.get_untracked();
        // 練習は問題の並び順、復習はばらばらの順で出す
        let ordered: Vec<String> = q.list.with_untracked(|l| {
            l.iter()
                .filter(|x| picked.contains(&x.id))
                .map(|x| x.id.clone())
                .collect()
        });
        launcher().before_new_quiz(Box::new(move || {
            practice_plan().set(Some(PracticePlan {
                kind: PlanKind::Review,
                question_ids: ordered,
                retry: Retry {
                    question_ids: ids,
                    mode: Mode::Review,
                    range: Some(snapshot),
                },
            }));
            go(Route::Practice, false);
        }));
    };

    el("div")
        .class("mx-auto max-w-2xl space-y-6 p-4 pb-0")
        .child(screen_header(Header {
            title: "復習する".into(),
            back: Some("#/kanji"),
            children: Some(test_badge()),
            ..Default::default()
        }))
        .child(
            el("section")
                .class(CARD)
                .child(
                    el("p")
                        .class("mb-1")
                        .text("復習リスト: ")
                        .child(el("strong").dyn_text(move || {
                            if q.selected_tests.with(Option::is_some) {
                                review_questions.with(Vec::len)
                            } else {
                                all_count.get()
                            }
                            .to_string()
                        }))
                        .text(" 件"),
                )
                .child(dyn_view(move || {
                    if breakdown.with(Vec::len) > 1 {
                        many([
                            el("p")
                                .class("text-sm break-keep text-stone-500")
                                .attr("data-testid", "review-remaining")
                                .text(&format!(
                                    "外れるまで {}",
                                    breakdown.with(|b| format_remaining(b))
                                ))
                                .into(),
                            el("p")
                                .class("mt-2 text-sm text-stone-500")
                                .text(&format!(
                                    "別々の回で {} 回続けて正解すると、リストから外れます。",
                                    breakdown.with(Vec::len)
                                ))
                                .into(),
                        ])
                    } else {
                        el("p")
                            .class("mt-2 text-sm text-stone-500")
                            .text("次に正解すると、リストから外れます。")
                            .into()
                    }
                }))
                .child(
                    el("a")
                        .attr("href", "#/practice")
                        .class("mt-3 inline-block underline")
                        .text("採点せずに、見ながら書いて練習する"),
                ),
        )
        .child(show_else(
            move || all_count.get() > 0,
            move || {
                many([
                    el("section")
                        .class(CARD)
                        .child(
                            el("h2")
                                .class("mb-3 text-lg font-bold")
                                .text("復習する範囲"),
                        )
                        .child(range_picker(
                            review_questions,
                            range,
                            Callback::new(move |r| chosen.set(Some(r))),
                        ))
                        .child(
                            el("p")
                                .class("mt-4 text-stone-600")
                                .child(dyn_text(move || {
                                    format!("範囲: {} ／ ", range.with(compact_range))
                                }))
                                .child(
                                    el("strong")
                                        .attr("data-testid", "range-count")
                                        .dyn_text(move || entries.with(Vec::len).to_string()),
                                )
                                .text(" 問"),
                        )
                        .into(),
                    el("section")
                        .class(CARD)
                        .child(el("h2").class("mb-3 text-lg font-bold").text("問題数"))
                        .child(count_picker(
                            wanted.into(),
                            Signal::derive(move || entries.with(Vec::len)),
                            Callback::new(move |n| wanted.set(n)),
                        ))
                        .into(),
                    start_bar(many([
                        el("button")
                            .class(btn::SECONDARY)
                            .dyn_bool_attr("disabled", move || count.get() == 0)
                            .on("click", move |_| practice_then_start())
                            .text("練習してから復習する")
                            .into(),
                        el("button")
                            .class(btn::PRIMARY)
                            .dyn_bool_attr("disabled", move || count.get() == 0)
                            .on("click", move |_| start())
                            .dyn_text(move || format!("{} 問で復習を始める", count.get()))
                            .into(),
                    ])),
                ])
            },
            || {
                el("p")
                    .class("pb-4 text-stone-600")
                    .text("復習する問題はありません。×が付いた問題がここに入ります。")
                    .into()
            },
        ))
        .into()
}
