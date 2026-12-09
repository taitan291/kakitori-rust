//! 英単語の統計（仕様書 13.6）。漢字の統計と同じ形で、範囲はホームで選んだもの

use std::collections::HashSet;

use kakitori_core::config::{GRADUATE_STREAK, WEAK_MIN_ATTEMPTS};
use kakitori_core::format::format_rate;
use kakitori_core::progress::{nights_of, progress_of, tried_ids};
use kakitori_core::random::{MathRandom, shuffle};
use kakitori_core::tally::tally;
use kakitori_core::test_index::{format_word_list, quiz_label, test_label};
use kakitori_core::vocab::modes::{TestMode, VocabMode, mode_info};
use kakitori_core::vocab::paper::build_paper;
use kakitori_core::vocab::records::VocabRange;
use kakitori_core::vocab::stats::{
    VocabItem, matches_word, stats_by_block, stats_by_mode, stats_by_test, stats_by_word,
    vocab_items, vocab_sections, weak_vocab,
};
use kakitori_core::vocab::words::{Word, blank_info};
use leptos::prelude::*;

use super::parts::Meaning;
use super::sheet::make_sheet;
use crate::components::CARD;
use crate::components::stats::StatsView;
use crate::state::launcher::launcher;
use crate::state::router::{Route, go};
use crate::state::settings::vocab_settings;
use crate::state::spawn;
use crate::state::vocab::{study, vocab_history, words};

fn label(item: &VocabItem) -> AnyView {
    view! {
        <span class="flex items-baseline gap-2">
            <span class="text-lg font-bold" lang="en">
                {item.word.en.clone()}
            </span>
            <span class="text-xs text-stone-500">{item.n}</span>
        </span>
        <span class="line-clamp-1 text-sm text-stone-600">
            <Meaning ja=item.word.ja.clone() />
        </span>
    }
    .into_any()
}

fn matches(item: &VocabItem, q: &str) -> bool {
    matches_word(Some(&item.word), q)
}

fn range_of(ws: &[Word]) -> VocabRange {
    let ns = ws.iter().map(|w| w.n);
    VocabRange {
        from: ns.clone().min().unwrap_or(0),
        to: ns.max().unwrap_or(0),
    }
}

fn rate_or_dash(total: usize, rate: f64) -> String {
    if total > 0 {
        format_rate(rate)
    } else {
        "—".into()
    }
}

#[component]
pub fn StatsScreen() -> impl IntoView {
    let w = words();
    let h = vocab_history();
    let selection = Memo::new(move |_| w.selected());
    let ids = Memo::new(move |_| {
        selection.with(|s| s.words.iter().map(|w| w.n.to_string()).collect::<Vec<_>>())
    });
    let id_set = Memo::new(move |_| ids.with(|i| i.iter().cloned().collect::<HashSet<String>>()));
    let tried = Memo::new(move |_| h.attempts.with(|a| tried_ids(a)));
    let by_word = Memo::new(move |_| h.attempts.with(|a| w.list.with(|l| stats_by_word(a, l))));
    let progress =
        Memo::new(move |_| ids.with(|i| tried.with(|t| h.review.with(|r| progress_of(i, t, r)))));
    let items = Memo::new(move |_| {
        selection.with(|s| by_word.with(|b| h.review.with(|r| vocab_items(&s.words, b, r))))
    });
    let weak = Memo::new(move |_| items.with(|i| weak_vocab(i, WEAK_MIN_ATTEMPTS)));
    let answered = Memo::new(move |_| {
        id_set.with(|set| {
            h.attempts.with(|a| {
                tally(
                    a.iter()
                        .filter(|x| set.contains(&x.question_id))
                        .map(|x| x.correct),
                )
            })
        })
    });
    let nights = Memo::new(move |_| {
        id_set.with(|set| {
            h.attempts
                .with(|a| nights_of(a, GRADUATE_STREAK, Some(set), 7))
        })
    });
    let sections = Memo::new(move |_| {
        let picks = vocab_settings().with(|s| s.picks.clone());
        selection.with(|s| {
            tried.with(|t| {
                h.review
                    .with(|r| vocab_sections(&s.words, &s.tests, picks.as_ref(), t, r))
            })
        })
    });

    // くわしく（すべての記録）
    let blocks = Memo::new(move |_| {
        h.attempts.with(|a| {
            w.list.with(|l| {
                stats_by_block(a, l, 100)
                    .into_iter()
                    .filter(|b| b.tally.total > 0)
                    .collect::<Vec<_>>()
            })
        })
    });
    let modes = Memo::new(move |_| h.attempts.with(|a| stats_by_mode(a)));
    let by_test = Memo::new(move |_| h.attempts.with(|a| w.tests.with(|t| stats_by_test(a, t))));

    let to_words = move |list: &[String]| {
        list.iter()
            .filter_map(|id| w.get_untracked(id))
            .collect::<Vec<Word>>()
    };

    // 選んだ単語で小テスト形式のテストをする（例文に語がある単語から10問）
    let start = move |list: Vec<String>, review: bool| {
        let ws: Vec<Word> = to_words(&list)
            .into_iter()
            .filter(|x| blank_info(x).is_some())
            .collect();
        if ws.is_empty() {
            return;
        }
        let (range_words, lbl) = selection.with_untracked(|s| (s.words.clone(), s.label.clone()));
        let paper = w.list.with_untracked(|all| {
            build_paper(
                TestMode::Exam,
                &shuffle(&ws, &mut MathRandom),
                &range_words,
                all,
                &mut MathRandom,
            )
        });
        let range = range_of(&ws);
        spawn(async move {
            let sheet = make_sheet(&paper, &lbl).await;
            launcher().launch_vocab(paper, range, review, Some(sheet));
        });
    };
    // 選んだ単語をカードで覚える
    let practice = move |list: Vec<String>| {
        let ws = to_words(&list);
        if ws.is_empty() {
            return;
        }
        let range = range_of(&ws);
        study().start(VocabMode::Flash, ws, range, false);
        go(Route::EnStudy, false);
    };

    let th = |s: &'static str| view! { <th class="p-2">{s}</th> };
    let empty_row = || view! { <tr><td class="p-2 text-stone-500" colspan="4">"まだ記録がありません"</td></tr> };

    let extra = move || {
        view! {
            <details class=format!("{CARD} space-y-3") data-testid="stats-more">
                <summary class="cursor-pointer font-bold">"くわしく（テストごと・100語ごと・モードごと）"</summary>
                {move || {
                    let bt = by_test.get();
                    (!bt.is_empty())
                        .then(|| {
                            view! {
                                <h3 class="pt-3 font-bold">"テストごと"</h3>
                                {bt
                                    .into_iter()
                                    .map(|t| {
                                        view! {
                                            <table class="w-full text-left" data-testid="vocab-test-stats">
                                                <caption class="p-2 text-left text-sm font-bold text-stone-600">{test_label(&t.test.info)}</caption>
                                                <thead class="text-sm text-stone-500">
                                                    <tr>{th("範囲")}{th("挑戦")}{th("解答")}{th("正答率")}</tr>
                                                </thead>
                                                <tbody>
                                                    {t
                                                        .quizzes
                                                        .iter()
                                                        .map(|(q, s)| {
                                                            view! {
                                                                <tr class="border-t border-stone-100">
                                                                    <td class="p-2">
                                                                        {quiz_label(&q.name, q.date.as_deref())}
                                                                        <span class="block text-xs text-stone-500">{format_word_list(&q.words)}</span>
                                                                    </td>
                                                                    <td class="p-2">{format!("{} / {}", s.tried, s.size)}</td>
                                                                    <td class="p-2">{s.tally.total}</td>
                                                                    <td class="p-2">{rate_or_dash(s.tally.total, s.tally.rate)}</td>
                                                                </tr>
                                                            }
                                                        })
                                                        .collect_view()}
                                                    <tr class="border-t-2 border-stone-300 font-bold">
                                                        <td class="p-2">"合計"</td>
                                                        <td class="p-2">{format!("{} / {}", t.stats.tried, t.stats.size)}</td>
                                                        <td class="p-2">{t.stats.tally.total}</td>
                                                        <td class="p-2">{rate_or_dash(t.stats.tally.total, t.stats.tally.rate)}</td>
                                                    </tr>
                                                </tbody>
                                            </table>
                                        }
                                    })
                                    .collect_view()}
                            }
                        })
                }}
                <h3 class="pt-3 font-bold">"100語ごと"</h3>
                <table class="w-full text-left">
                    <thead class="text-sm text-stone-500">
                        <tr>{th("番号")}{th("挑戦")}{th("解答")}{th("正答率")}</tr>
                    </thead>
                    <tbody>
                        {move || {
                            let bs = blocks.get();
                            if bs.is_empty() {
                                return empty_row().into_any();
                            }
                            bs.into_iter()
                                .map(|b| {
                                    view! {
                                        <tr class="border-t border-stone-100">
                                            <td class="p-2">{format!("{}〜{}", b.from, b.to)}</td>
                                            <td class="p-2">{format!("{} / {}", b.tried, b.size)}</td>
                                            <td class="p-2">{b.tally.total}</td>
                                            <td class="p-2">{format_rate(b.tally.rate)}</td>
                                        </tr>
                                    }
                                })
                                .collect_view()
                                .into_any()
                        }}
                    </tbody>
                </table>
                <h3 class="pt-3 font-bold">"モードごと"</h3>
                <table class="w-full text-left">
                    <thead class="text-sm text-stone-500">
                        <tr>{th("モード")}{th("解答")}{th("正答")}{th("正答率")}</tr>
                    </thead>
                    <tbody>
                        {move || {
                            let ms = modes.get();
                            if ms.is_empty() {
                                return empty_row().into_any();
                            }
                            ms.into_iter()
                                .map(|m| {
                                    view! {
                                        <tr class="border-t border-stone-100">
                                            <td class="p-2">{mode_info(m.mode).title}</td>
                                            <td class="p-2">{m.tally.total}</td>
                                            <td class="p-2">{m.tally.correct}</td>
                                            <td class="p-2">{format_rate(m.tally.rate)}</td>
                                        </tr>
                                    }
                                })
                                .collect_view()
                                .into_any()
                        }}
                    </tbody>
                </table>
            </details>
        }
    };

    view! {
        <StatsView
            title="英単語の統計"
            back="#/en"
            badge=ViewFn::from(move || {
                view! {
                    <span class="rounded-full bg-stone-200 px-3 py-1 text-sm text-stone-700" data-testid="test-badge">
                        {move || selection.with(|s| s.label.clone())}
                    </span>
                }
            })
            unit="語"
            noun="単語"
            group_noun=if selection.with_untracked(|s| s.tests.is_empty()) { "区切り" } else { "小テスト" }
            start_verb="小テスト"
            progress=progress
            answered=answered
            nights=nights
            sections=sections
            items=items
            weak=weak
            label=label
            matches=matches
            placeholder="英単語・意味・番号で探す"
            on_start=move |list| start(list, false)
            on_review=move |_| start(progress.with_untracked(|p| p.review.clone()), true)
            on_practice=practice
            extra=ViewFn::from(extra)
        />
    }
}
