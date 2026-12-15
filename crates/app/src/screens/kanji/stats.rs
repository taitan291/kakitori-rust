//! 漢字の統計（仕様書 5.3）。範囲はホームで選んだテスト

use crate::reactive::{Callback, Signal, memo};
use std::collections::HashSet;

use kakitori_core::config::{GRADUATE_STREAK, WEAK_MIN_ATTEMPTS};
use kakitori_core::kanji::stats::{
    KanjiItem, kanji_items, kanji_sections, matches_kanji, weak_kanji,
};
use kakitori_core::progress::{nights_of, progress_of, tried_ids};
use kakitori_core::random::{MathRandom, shuffle};
use kakitori_core::types::Mode;

use super::test_badge;
use crate::components::stats::{StatsView, stats_view};
use crate::state::kanji::{PlanKind, PracticePlan, Retry, history, practice_plan, questions};
use crate::state::launcher::launcher;
use crate::state::router::{Route, go};
use crate::view::{View, el};

fn label(item: &KanjiItem) -> View {
    el("span")
        .class("flex items-baseline gap-2")
        .child(
            el("span")
                .class("font-serif text-xl font-bold")
                .text(&item.question.kanji),
        )
        .child(
            el("span")
                .class("text-xs text-stone-500")
                .text(&item.item.id),
        )
        .into()
}

pub fn stats_screen() -> View {
    let q = questions();
    let h = history();
    let s = memo(move || q.list.with(|l| q.scope.with(|sc| h.stats(l, sc.as_ref()))));
    let ids = memo(move || {
        q.list
            .with(|l| l.iter().map(|x| x.id.clone()).collect::<Vec<_>>())
    });
    let tried = memo(move || h.attempts.with(|a| tried_ids(a)));
    let progress =
        memo(move || ids.with(|i| tried.with(|t| h.review.with(|r| progress_of(i, t, r)))));
    let items = memo(move || {
        q.list
            .with(|l| s.with(|s| h.review.with(|r| kanji_items(l, &s.by_question, r))))
    });
    let weak = memo(move || items.with(|i| weak_kanji(i, WEAK_MIN_ATTEMPTS)));
    let nights = memo(move || {
        let set: HashSet<String> = ids.get().into_iter().collect();
        h.attempts
            .with(|a| nights_of(a, GRADUATE_STREAK, Some(&set), 7))
    });
    let sections = memo(move || {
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

    stats_view(StatsView {
        title: "統計",
        back: "#/kanji",
        badge: Some(test_badge()),
        unit: "問",
        noun: "漢字",
        group_noun: "回",
        start_verb: "出題",
        progress: progress.into(),
        answered: Signal::derive(move || s.with(|s| s.overall.tally)),
        nights: nights.into(),
        sections: sections.into(),
        items: items.into(),
        weak: weak.into(),
        label,
        matches: matches_kanji,
        placeholder: "漢字・読みで探す",
        on_start: Callback::new(start),
        on_review: Callback::new(move |_| go(Route::Review, false)),
        on_practice: Callback::new(practice),
        extra: None,
    })
}
