//! 英単語の統計（仕様書 13.6）。漢字の統計と同じ形で、範囲はホームで選んだもの

use crate::reactive::{Callback, memo};
use std::collections::HashSet;
use std::rc::Rc;

use kakitori_core::config::{GRADUATE_STREAK, WEAK_MIN_ATTEMPTS};
use kakitori_core::format::format_rate;
use kakitori_core::progress::{nights_of, progress_of, tried_ids};
use kakitori_core::tally::tally;
use kakitori_core::test_index::{format_word_list, quiz_label, test_label};
use kakitori_core::vocab::modes::{VocabMode, mode_info};
use kakitori_core::vocab::stats::{
    VocabItem, matches_word, stats_by_block, stats_by_mode, stats_by_test, stats_by_word,
    vocab_items, vocab_sections, weak_vocab,
};
use kakitori_core::vocab::words::{Word, blank_info};

use super::parts::meaning;
use super::start::{range_of, start_exam};
use crate::components::CARD;
use crate::components::stats::{StatsView, stats_view};
use crate::state::router::{Route, go};
use crate::state::settings::vocab_settings;
use crate::state::vocab::{study, vocab_history, words};
use crate::view::{View, dyn_view, el, many};

fn label(item: &VocabItem) -> View {
    many([
        el("span")
            .class("flex items-baseline gap-2")
            .child(
                el("span")
                    .class("text-lg font-bold")
                    .attr("lang", "en")
                    .text(&item.word.en),
            )
            .child(
                el("span")
                    .class("text-xs text-stone-500")
                    .text(&item.n.to_string()),
            )
            .into(),
        el("span")
            .class("line-clamp-1 text-sm text-stone-600")
            .child(meaning(&item.word.ja, ""))
            .into(),
    ])
}

fn matches(item: &VocabItem, q: &str) -> bool {
    matches_word(Some(&item.word), q)
}

fn rate_or_dash(total: usize, rate: f64) -> String {
    if total > 0 {
        format_rate(rate)
    } else {
        "—".into()
    }
}

pub fn stats_screen() -> View {
    let w = words();
    let h = vocab_history();
    let selection = memo(move || w.selected());
    let ids = memo(move || {
        selection.with(|s| s.words.iter().map(|w| w.n.to_string()).collect::<Vec<_>>())
    });
    let id_set = memo(move || ids.with(|i| i.iter().cloned().collect::<HashSet<String>>()));
    let tried = memo(move || h.attempts.with(|a| tried_ids(a)));
    let by_word = memo(move || h.attempts.with(|a| w.list.with(|l| stats_by_word(a, l))));
    let progress =
        memo(move || ids.with(|i| tried.with(|t| h.review.with(|r| progress_of(i, t, r)))));
    let items = memo(move || {
        selection.with(|s| by_word.with(|b| h.review.with(|r| vocab_items(&s.words, b, r))))
    });
    let weak = memo(move || items.with(|i| weak_vocab(i, WEAK_MIN_ATTEMPTS)));
    let answered = memo(move || {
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
    let nights = memo(move || {
        id_set.with(|set| {
            h.attempts
                .with(|a| nights_of(a, GRADUATE_STREAK, Some(set), 7))
        })
    });
    let sections = memo(move || {
        let picks = vocab_settings().with(|s| s.picks.clone());
        selection.with(|s| {
            tried.with(|t| {
                h.review
                    .with(|r| vocab_sections(&s.words, &s.tests, picks.as_ref(), t, r))
            })
        })
    });

    // くわしく（すべての記録）
    let blocks = memo(move || {
        h.attempts.with(|a| {
            w.list.with(|l| {
                stats_by_block(a, l, 100)
                    .into_iter()
                    .filter(|b| b.tally.total > 0)
                    .collect::<Vec<_>>()
            })
        })
    });
    let modes = memo(move || h.attempts.with(|a| stats_by_mode(a)));
    let by_test = memo(move || h.attempts.with(|a| w.tests.with(|t| stats_by_test(a, t))));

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
        selection.with_untracked(|s| start_exam(&ws, &s.words, s.label.clone(), review));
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

    let th = |s: &'static str| -> View { el("th").class("p-2").text(s).into() };
    let td = |s: &str| -> View { el("td").class("p-2").text(s).into() };
    let empty_row = || -> View {
        el("tr")
            .child(
                el("td")
                    .class("p-2 text-stone-500")
                    .attr("colspan", "4")
                    .text("まだ記録がありません"),
            )
            .into()
    };
    let head_row = move |cols: [&'static str; 4]| {
        el("thead")
            .class("text-sm text-stone-500")
            .child(el("tr").children(cols.into_iter().map(th).collect()))
    };

    let extra = move || -> View {
        el("details")
            .class(&format!("{CARD} space-y-3"))
            .attr("data-testid", "stats-more")
            .child(
                el("summary")
                    .class("cursor-pointer font-bold")
                    .text("くわしく（テストごと・100語ごと・モードごと）"),
            )
            .child(dyn_view(move || {
                let bt = by_test.get();
                if bt.is_empty() {
                    return View::None;
                }
                many(
                    std::iter::once(el("h3").class("pt-3 font-bold").text("テストごと").into()).chain(
                        bt.into_iter().map(|t| {
                            el("table")
                                .class("w-full text-left")
                                .attr("data-testid", "vocab-test-stats")
                                .child(
                                    el("caption")
                                        .class("p-2 text-left text-sm font-bold text-stone-600")
                                        .text(&test_label(&t.test.info)),
                                )
                                .child(head_row(["範囲", "挑戦", "解答", "正答率"]))
                                .child(
                                    el("tbody")
                                        .children(
                                            t.quizzes
                                                .iter()
                                                .map(|(q, s)| {
                                                    el("tr")
                                                        .class("border-t border-stone-100")
                                                        .child(
                                                            el("td")
                                                                .class("p-2")
                                                                .text(&quiz_label(&q.name, q.date.as_deref()))
                                                                .child(
                                                                    el("span")
                                                                        .class("block text-xs text-stone-500")
                                                                        .text(&format_word_list(&q.words)),
                                                                ),
                                                        )
                                                        .child(td(&format!("{} / {}", s.tried, s.size)))
                                                        .child(td(&s.tally.total.to_string()))
                                                        .child(td(&rate_or_dash(s.tally.total, s.tally.rate)))
                                                        .into()
                                                })
                                                .collect(),
                                        )
                                        .child(
                                            el("tr")
                                                .class("border-t-2 border-stone-300 font-bold")
                                                .child(td("合計"))
                                                .child(td(&format!("{} / {}", t.stats.tried, t.stats.size)))
                                                .child(td(&t.stats.tally.total.to_string()))
                                                .child(td(&rate_or_dash(
                                                    t.stats.tally.total,
                                                    t.stats.tally.rate,
                                                ))),
                                        ),
                                )
                                .into()
                        }),
                    ),
                )
            }))
            .child(el("h3").class("pt-3 font-bold").text("100語ごと"))
            .child(
                el("table")
                    .class("w-full text-left")
                    .child(head_row(["番号", "挑戦", "解答", "正答率"]))
                    .child(el("tbody").dyn_view(move || {
                        let bs = blocks.get();
                        if bs.is_empty() {
                            return empty_row();
                        }
                        many(bs.into_iter().map(|b| {
                            el("tr")
                                .class("border-t border-stone-100")
                                .child(td(&format!("{}〜{}", b.from, b.to)))
                                .child(td(&format!("{} / {}", b.tried, b.size)))
                                .child(td(&b.tally.total.to_string()))
                                .child(td(&format_rate(b.tally.rate)))
                                .into()
                        }))
                    })),
            )
            .child(el("h3").class("pt-3 font-bold").text("モードごと"))
            .child(
                el("table")
                    .class("w-full text-left")
                    .child(head_row(["モード", "解答", "正答", "正答率"]))
                    .child(el("tbody").dyn_view(move || {
                        let ms = modes.get();
                        if ms.is_empty() {
                            return empty_row();
                        }
                        many(ms.into_iter().map(|m| {
                            el("tr")
                                .class("border-t border-stone-100")
                                .child(td(&mode_info(m.mode).title))
                                .child(td(&m.tally.total.to_string()))
                                .child(td(&m.tally.correct.to_string()))
                                .child(td(&format_rate(m.tally.rate)))
                                .into()
                        }))
                    })),
            )
            .into()
    };

    stats_view(StatsView {
        title: "英単語の統計",
        back: "#/en",
        badge: Some(
            el("span")
                .class("rounded-full bg-stone-200 px-3 py-1 text-sm text-stone-700")
                .attr("data-testid", "test-badge")
                .dyn_text(move || selection.with(|s| s.label.clone()))
                .into(),
        ),
        unit: "語",
        noun: "単語",
        group_noun: if selection.with_untracked(|s| s.tests.is_empty()) {
            "区切り"
        } else {
            "小テスト"
        },
        start_verb: "小テスト",
        progress: progress.into(),
        answered: answered.into(),
        nights: nights.into(),
        sections: sections.into(),
        items: items.into(),
        weak: weak.into(),
        label,
        matches,
        placeholder: "英単語・意味・番号で探す",
        on_start: Callback::new(move |list| start(list, false)),
        on_review: Callback::new(move |_| {
            start(progress.with_untracked(|p| p.review.clone()), true)
        }),
        on_practice: Callback::new(practice),
        extra: Some(Rc::new(extra)),
    })
}
