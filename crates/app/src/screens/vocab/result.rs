//! 英単語の結果（岩英語の結果画面と同じ。仕様書 13.3）

use crate::reactive::{effect, memo};
use kakitori_core::random::{MathRandom, shuffle};
use kakitori_core::vocab::modes::{TestKind, TestMode, VocabMode, mode_info};
use kakitori_core::vocab::paper::build_paper;
use kakitori_core::vocab::words::Word;
use leptos::prelude::*;

use super::parts::Meaning;
use super::sheet::{make_sheet, range_subtitle};
use super::start::{candidate_words, make_paper, pick_words};
use crate::components::btn;
use crate::components::quiz::ResultScore;
use crate::screens::ui::leave;
use crate::state::launcher::launcher;
use crate::state::router::{Route, go};
use crate::state::settings::vocab_settings;
use crate::state::spawn;
use crate::state::vocab::{VocabResult, study, vocab_history, vocab_result, words};

/// 間違えた単語だけでやり直す（テストは同じ形で、前の形の書き取りは B にする）
fn run(r: &VocabResult, mode: VocabMode, list: Vec<Word>, review: bool) {
    if list.is_empty() {
        return;
    }
    let range = r.range;
    let tm = if mode == VocabMode::Write {
        Some(TestMode::Kind(TestKind::Tfill))
    } else {
        TestMode::of(mode)
    };
    if let Some(tm) = tm {
        let w = words();
        let range_words = w.in_range(range.from, range.to);
        let paper = w.list.with_untracked(|all| {
            build_paper(
                tm,
                &shuffle(&list, &mut MathRandom),
                &range_words,
                all,
                &mut MathRandom,
            )
        });
        spawn(async move {
            let sheet = if tm == TestMode::Exam {
                Some(make_sheet(&paper, &range_subtitle(&range)).await)
            } else {
                None
            };
            launcher().launch_vocab(paper, range, review, sheet);
        });
    } else {
        study().start(mode, list, range, review);
        go(Route::EnStudy, false);
    }
}

#[component]
pub fn ResultScreen() -> impl IntoView {
    let result = vocab_result();
    let total = memo(move || result.with(|r| r.as_ref().map_or(0, |r| r.numbers.len())));
    // 点数のカードの上に出す、何をしたか（モード・範囲・復習）
    let title = Signal::derive(move || {
        result.with(|r| {
            r.as_ref()
                .map(|r| {
                    format!(
                        "{}・{}〜{}{}",
                        mode_info(r.mode).title,
                        r.range.from,
                        r.range.to,
                        if r.review { "・復習" } else { "" }
                    )
                })
                .unwrap_or_default()
        })
    });
    let wrong_words = memo(move || {
        result.with(|r| {
            let mut v: Vec<Word> = r
                .as_ref()
                .map(|r| r.wrong.iter().filter_map(|n| words().get_n(*n)).collect())
                .unwrap_or_default();
            kakitori_core::sort::sort_by_key(&mut v, |w| w.n);
            v
        })
    });

    effect(move || {
        if result.with(Option::is_none) {
            leave(Route::EnResult, Route::En);
        }
    });

    // 間違えた単語だけで、同じモードをもう一度
    let retry = move || {
        let Some(r) = result.get_untracked() else {
            return;
        };
        run(&r, r.mode, wrong_words.get_untracked(), r.review);
    };
    // 同じ範囲・同じ設定で続けてやる
    let again = move || {
        let Some(r) = result.get_untracked() else {
            return;
        };
        let mode = if r.mode == VocabMode::Write {
            VocabMode::Tfill
        } else {
            r.mode
        };
        let w = words();
        let range_words = w.in_range(r.range.from, r.range.to);
        let list = vocab_history()
            .review
            .with_untracked(|rl| candidate_words(&range_words, mode, r.review.then_some(rl)));
        let count = vocab_settings().with_untracked(|s| s.count);
        if let Some(tm) = TestMode::of(mode) {
            if list.is_empty() {
                return;
            }
            let paper = w
                .list
                .with_untracked(|all| make_paper(tm, &list, count, &range_words, all));
            let range = r.range;
            let review = r.review;
            spawn(async move {
                let sheet = if tm == TestMode::Exam {
                    Some(make_sheet(&paper, &range_subtitle(&range)).await)
                } else {
                    None
                };
                launcher().launch_vocab(paper, range, review, sheet);
            });
        } else {
            run(&r, mode, pick_words(&list, count), r.review);
        }
    };

    move || {
        let r = result.get()?;
        let has_wrong = !wrong_words.with(Vec::is_empty);
        Some(view! {
            <div class="mx-auto max-w-2xl space-y-5 p-4 pb-16">
                <ResultScore title=title correct=Signal::derive(move || total.get() - wrong_words.with(Vec::len)) total=total />
                {has_wrong
                    .then(|| {
                        view! {
                            <section>
                                <h2 class="mb-2 text-lg font-bold">{format!("× の単語（{}）", wrong_words.with_untracked(Vec::len))}</h2>
                                <ul class="divide-y divide-stone-200 rounded-2xl border border-stone-200 bg-white">
                                    {wrong_words
                                        .get_untracked()
                                        .into_iter()
                                        .map(|w| {
                                            view! {
                                                <li class="flex items-baseline gap-3 p-3">
                                                    <span class="w-12 shrink-0 text-right text-sm text-stone-500">{w.n}</span>
                                                    <span class="min-w-24 text-xl font-bold" lang="en">
                                                        {w.en.clone()}
                                                    </span>
                                                    <Meaning ja=w.ja.clone() class="text-stone-700" />
                                                </li>
                                            }
                                        })
                                        .collect_view()}
                                </ul>
                            </section>
                        }
                    })}
                <div class="grid gap-3">
                    {has_wrong
                        .then(|| {
                            view! {
                                <button class=btn::PRIMARY on:click=move |_| retry()>
                                    "× だけもう一度"
                                </button>
                            }
                        })}
                    <button class=if has_wrong { btn::SECONDARY } else { btn::PRIMARY } on:click=move |_| again()>
                        {format!("続ける（{}〜{}）", r.range.from, r.range.to)}
                    </button>
                    <button
                        class=btn::SECONDARY
                        on:click=move |_| {
                            result.set(None);
                            go(Route::En, false);
                        }
                    >
                        "ホーム"
                    </button>
                </div>
            </div>
        })
    }
}
