//! 漢字の統計（仕様書 5.3）。範囲はホームで選んだテスト

use std::collections::HashSet;

use kakitori_core::config::{GRADUATE_STREAK, WEAK_MIN_ATTEMPTS};
use kakitori_core::kanji::stats::{
    KanjiItem, kanji_items, kanji_sections, matches_kanji, weak_kanji,
};
use kakitori_core::progress::{nights_of, progress_of, tried_ids};
use kakitori_core::random::{MathRandom, shuffle};
use kakitori_core::types::Mode;
use leptos::prelude::*;

use super::TestBadge;
use crate::components::stats::StatsView;
use crate::state::kanji::{PlanKind, PracticePlan, Retry, history, practice_plan, questions};
use crate::state::launcher::launcher;
use crate::state::router::{Route, go};

fn label(item: &KanjiItem) -> AnyView {
    view! {
        <span class="flex items-baseline gap-2">
            <span class="font-serif text-xl font-bold">{item.question.kanji.clone()}</span>
            <span class="text-xs text-stone-500">{item.item.id.clone()}</span>
        </span>
    }
    .into_any()
}

#[component]
pub fn StatsScreen() -> impl IntoView {
    let q = questions();
    let h = history();
    let s = Memo::new(move |_| q.list.with(|l| q.scope.with(|sc| h.stats(l, sc.as_ref()))));
    let ids = Memo::new(move |_| {
        q.list
            .with(|l| l.iter().map(|x| x.id.clone()).collect::<Vec<_>>())
    });
    let tried = Memo::new(move |_| h.attempts.with(|a| tried_ids(a)));
    let progress =
        Memo::new(move |_| ids.with(|i| tried.with(|t| h.review.with(|r| progress_of(i, t, r)))));
    let items = Memo::new(move |_| {
        q.list
            .with(|l| s.with(|s| h.review.with(|r| kanji_items(l, &s.by_question, r))))
    });
    let weak = Memo::new(move |_| items.with(|i| weak_kanji(i, WEAK_MIN_ATTEMPTS)));
    let nights = Memo::new(move |_| {
        let set: HashSet<String> = ids.get().into_iter().collect();
        h.attempts
            .with(|a| nights_of(a, GRADUATE_STREAK, Some(&set), 7))
    });
    let sections = Memo::new(move |_| {
        q.list.with(|l| {
            q.tests
                .with(|t| tried.with(|tr| h.review.with(|r| kanji_sections(l, t, tr, r))))
        })
    });

    // 選んだ漢字だけで出題（仕様書 5.3）
    let start = move |list: Vec<String>| {
        launcher().launch(shuffle(&list, &mut MathRandom), Mode::Normal, None);
    };
    // 練習してから、その漢字で出題する
    let practice = move |list: Vec<String>| {
        if list.is_empty() {
            return;
        }
        launcher().before_new_quiz(Box::new(move || {
            let retry = shuffle(&list, &mut MathRandom);
            practice_plan().set(Some(PracticePlan {
                kind: PlanKind::Weak,
                question_ids: list,
                retry: Retry {
                    question_ids: retry,
                    mode: Mode::Normal,
                    range: None,
                },
            }));
            go(Route::Practice, false);
        }));
    };

    view! {
        <StatsView
            title="統計"
            back="#/kanji"
            badge=ViewFn::from(|| view! { <TestBadge /> })
            unit="問"
            noun="漢字"
            group_noun="回"
            start_verb="出題"
            progress=progress
            answered=Signal::derive(move || s.with(|s| s.overall.tally.clone()))
            nights=nights
            sections=sections
            items=items
            weak=weak
            label=label
            matches=matches_kanji
            placeholder="漢字・読みで探す"
            on_start=start
            on_review=move |_| go(Route::Review, false)
            on_practice=practice
        />
    }
}
