//! 復習の出題（仕様書 6.3）。連続正解の少ないもの、間違いの多いものを優先

use std::collections::HashSet;

use kakitori_core::format::format_remaining;
use kakitori_core::kanji::range::{all_rounds_range, compact_range, resolve_range};
use kakitori_core::picker::{pick_review, resolve_count};
use kakitori_core::random::MathRandom;
use kakitori_core::review::ReviewEntry;
use kakitori_core::types::{Mode, RangeSpec};
use leptos::prelude::*;

use super::TestBadge;
use super::range_picker::RangePicker;
use crate::components::quiz::CountPicker;
use crate::components::{CARD, ScreenHeader, StartBar, btn};
use crate::state::kanji::{PlanKind, PracticePlan, Retry, history, practice_plan, questions};
use crate::state::launcher::launcher;
use crate::state::router::{Route, go};
use crate::state::settings::settings;

#[component]
pub fn ReviewScreen() -> impl IntoView {
    let q = questions();
    let h = history();
    let wanted = RwSignal::new(settings().with_untracked(|s| s.last_count));
    let all_count = Memo::new(move |_| h.review.with(|r| r.len()));
    // 復習リストにある問題（範囲の選択肢はこの中の回だけ）
    let review_questions = Memo::new(move |_| {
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
    let chosen = RwSignal::new(None::<RangeSpec>);
    let range = Memo::new(move |_| {
        chosen
            .get()
            .unwrap_or_else(|| review_questions.with(|l| all_rounds_range(l)))
    });
    let entries = Memo::new(move |_| {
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
    let count = Memo::new(move |_| resolve_count(wanted.get(), entries.with(Vec::len)));
    let breakdown = Memo::new(move |_| q.scope.with(|s| h.breakdown_in(s.as_ref())));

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

    view! {
        <div class="mx-auto max-w-2xl space-y-6 p-4 pb-0">
            <ScreenHeader title="復習する" back="#/kanji">
                <TestBadge />
            </ScreenHeader>
            <section class=CARD>
                <p class="mb-1">
                    "復習リスト: "
                    <strong>
                        {move || if q.selected_tests.with(Option::is_some) { review_questions.with(Vec::len) } else { all_count.get() }}
                    </strong> " 件"
                </p>
                {move || {
                    if breakdown.with(Vec::len) > 1 {
                        view! {
                            <p class="text-sm break-keep text-stone-500" data-testid="review-remaining">
                                {format!("外れるまで {}", breakdown.with(|b| format_remaining(b)))}
                            </p>
                            <p class="mt-2 text-sm text-stone-500">
                                {format!("別々の回で {} 回続けて正解すると、リストから外れます。", breakdown.with(Vec::len))}
                            </p>
                        }
                            .into_any()
                    } else {
                        view! { <p class="mt-2 text-sm text-stone-500">"次に正解すると、リストから外れます。"</p> }.into_any()
                    }
                }}
                <a href="#/practice" class="mt-3 inline-block underline">
                    "採点せずに、見ながら書いて練習する"
                </a>
            </section>
            <Show
                when=move || { all_count.get() > 0 }
                fallback=|| view! { <p class="pb-4 text-stone-600">"復習する問題はありません。×が付いた問題がここに入ります。"</p> }
            >
                <section class=CARD>
                    <h2 class="mb-3 text-lg font-bold">"復習する範囲"</h2>
                    <RangePicker questions=review_questions range=range on_change=move |r| chosen.set(Some(r)) />
                    <p class="mt-4 text-stone-600">
                        {move || format!("範囲: {} ／ ", range.with(compact_range))} <strong data-testid="range-count">
                            {move || entries.with(Vec::len)}
                        </strong> " 問"
                    </p>
                </section>
                <section class=CARD>
                    <h2 class="mb-3 text-lg font-bold">"問題数"</h2>
                    <CountPicker value=wanted max=Signal::derive(move || entries.with(Vec::len)) on_change=move |n| wanted.set(n) />
                </section>
                <StartBar>
                    <button class=btn::SECONDARY disabled=move || count.get() == 0 on:click=move |_| practice_then_start()>
                        "練習してから復習する"
                    </button>
                    <button class=btn::PRIMARY disabled=move || count.get() == 0 on:click=move |_| start()>
                        {move || format!("{} 問で復習を始める", count.get())}
                    </button>
                </StartBar>
            </Show>
        </div>
    }
}
