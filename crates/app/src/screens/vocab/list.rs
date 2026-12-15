//! 英単語の一覧（岩英語の単語一覧）。ホームで選んだ範囲の単語を番号順に並べる。
//! テストを選ぶと、小テストの回ごと（日付つき）に分けて並べる（仕様書 9.6）。
//! ホームで定期テストをいくつか選んでいるときは、テストと小テストの回ごとに分けて並べる。
//! 文字で探すときは全部の単語から探す。英単語か意味を隠して、覚えたかの確認にも使える。
//! 英単語の横に発音記号（アメリカ英語）と読み上げのボタン、開いた例文にも読み上げのボタンを出す。
//! 英単語を隠しているときは発音記号も隠すが、読み上げのボタンは残す（聞いて思い出す練習）。

use crate::reactive::{Rw, StoredValue, effect, memo, untrack};
use std::collections::{BTreeMap, HashMap, HashSet};

use kakitori_core::test_index::{format_word_list, quiz_label, test_label};
use kakitori_core::vocab::stats::{WordStats, matches_word, stats_by_word};
use kakitori_core::vocab::words::{Word, blank_info};

use super::parts::{Sentence, Show, meaning, sentence};
use super::start::start_exam;
use crate::components::{Header, PRESSED, btn, screen_header, speak_button};
use crate::state::settings::vocab_settings;
use crate::state::vocab::{vocab_history, words};
use crate::view::{View, el, event_target_value, many};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hide {
    None,
    En,
    Ja,
}

#[derive(Debug, Clone, PartialEq)]
struct Group {
    /// 回の見出し（なければ見出しなし）
    title: Option<String>,
    sub: String,
    words: Vec<Word>,
}

pub fn list_screen() -> View {
    let w = words();
    let h = vocab_history();
    let selection = untrack(move || w.selected());
    // 表示するもの: "" はホームの範囲、テストIDならそのテストの回ごと
    let view_id = Rw::new(if selection.tests.len() == 1 {
        selection.tests[0].info.id.clone()
    } else {
        String::new()
    });
    // ホームで定期テストを選んでいるときの、選んだ小テスト
    let picks = vocab_settings().with_untracked(|s| s.picks.clone());
    let view_test = memo(move || {
        let id = view_id.get();
        w.find_test((!id.is_empty()).then_some(id.as_str()))
    });
    let query = Rw::new(String::new());
    let hide = Rw::new(Hide::None);
    let opened = Rw::new(None::<i64>);
    let revealed = Rw::new(HashSet::<i64>::new());

    let records = memo(move || {
        h.attempts.with(|a| {
            w.list.with(|l| {
                stats_by_word(a, l)
                    .into_iter()
                    .map(|s| (s.n, s))
                    .collect::<HashMap<i64, WordStats>>()
            })
        })
    });
    let searching = memo(move || !query.with(|q| q.trim().is_empty()));
    let sel = StoredValue::new(selection);
    let groups = memo(move || -> Vec<Group> {
        if searching.get() {
            let q = query.get();
            return vec![Group {
                title: None,
                sub: String::new(),
                words: w.list.with(|l| {
                    l.iter()
                        .filter(|x| matches_word(Some(x), &q))
                        .cloned()
                        .collect()
                }),
            }];
        }
        if let Some(t) = view_test.get() {
            return t
                .quizzes
                .iter()
                .map(|q| Group {
                    title: Some(quiz_label(&q.name, q.date.as_deref())),
                    sub: format_word_list(&q.words),
                    words: w.in_test(&t, Some(std::slice::from_ref(&q.name))),
                })
                .collect();
        }
        sel.with_value(|s| {
            // ホームでいくつかのテストを選んでいるときは、テストと小テストの回ごとに分ける
            if let Some(p) = &picks
                && !s.tests.is_empty()
            {
                return s
                    .tests
                    .iter()
                    .flat_map(|t| {
                        let on = p.get(&t.info.id).cloned().flatten();
                        t.quizzes
                            .iter()
                            .filter(move |q| on.as_ref().is_none_or(|on| on.contains(&q.name)))
                            .map(move |q| Group {
                                title: Some(format!(
                                    "{} {}",
                                    test_label(&t.info),
                                    quiz_label(&q.name, q.date.as_deref())
                                )),
                                sub: format_word_list(&q.words),
                                words: w.in_test(t, Some(std::slice::from_ref(&q.name))),
                            })
                    })
                    .collect();
            }
            vec![Group {
                title: None,
                sub: String::new(),
                words: s.words.clone(),
            }]
        })
    });
    let count = memo(move || {
        groups.with(|gs| {
            gs.iter()
                .flat_map(|g| g.words.iter().map(|w| w.n))
                .collect::<HashSet<_>>()
                .len()
        })
    });
    // 表示中の単語（小テストにできるもの）
    let exam_words = memo(move || {
        groups.with(|gs| {
            let mut m: BTreeMap<i64, (usize, Word)> = BTreeMap::new();
            let mut order = 0;
            for x in gs.iter().flat_map(|g| g.words.iter()) {
                m.entry(x.n).or_insert_with(|| {
                    order += 1;
                    (order, x.clone())
                });
            }
            let mut v: Vec<(usize, Word)> = m
                .into_values()
                .filter(|(_, x)| blank_info(x).is_some())
                .collect();
            kakitori_core::sort::sort_by_key(&mut v, |(o, _)| *o);
            v.into_iter().map(|(_, x)| x).collect::<Vec<Word>>()
        })
    });

    // 表示中の単語で小テストをする（漢字の一覧の「N 問で出題する」と同じ場所。統計の出題と同じ形）
    let start_shown = move || {
        let ws = exam_words.get_untracked();
        sel.with_value(|s| start_exam(&ws, &s.words, s.label.clone(), false));
    };

    effect(move || {
        hide.track();
        revealed.set(HashSet::new());
    });

    let row = move |x: Word| -> View {
        let n = x.n;
        let hidden = move || hide.get() != Hide::None && !revealed.with(|r| r.contains(&n));
        let reveal = move || {
            revealed.update(|r| {
                r.insert(n);
            })
        };
        let id = x.id();
        let (en, ipa, ja, ex) = (x.en.clone(), x.ipa.clone(), x.ja.clone(), x.ex.clone());
        let x2 = x.clone();
        el("li")
            .class("p-3")
            .child(
                el("div")
                    .class("flex items-baseline gap-3")
                    .child(
                        el("span")
                            .class("w-12 shrink-0 text-right text-sm text-stone-500")
                            .text(&n.to_string()),
                    )
                    .child(
                        el("div")
                            .class("min-w-0 flex-1")
                            .child(
                                el("div")
                                    .class("flex flex-wrap items-baseline gap-x-3")
                                    .dyn_view(move || {
                                        if hidden() && hide.get() == Hide::En {
                                            el("button")
                                                .class(btn::SMALL)
                                                .on("click", move |_| reveal())
                                                .text("英単語を見る")
                                                .into()
                                        } else {
                                            many([
                                                el("span")
                                                    .class("text-xl font-bold")
                                                    .attr("lang", "en")
                                                    .text(&en)
                                                    .into(),
                                                ipa.clone()
                                                    .filter(|i| !i.is_empty())
                                                    .map(|ipa| {
                                                        el("span")
                                                            .class("ipa text-stone-500")
                                                            .attr("data-testid", "ipa")
                                                            .text(&format!("/{ipa}/"))
                                                    })
                                                    .into(),
                                            ])
                                        }
                                    })
                                    .child(speak_button(
                                        x.en.clone().into(),
                                        "英単語を読み上げる".into(),
                                        "-my-2 self-center",
                                    ))
                                    .dyn_view(move || {
                                        records
                                            .with(|r| r.get(&n).map(|s| (s.tally.correct, s.tally.wrong)))
                                            .map(|(c, wr)| {
                                                el("span")
                                                    .class("text-xs text-stone-500")
                                                    .text(&format!("○{c} ×{wr}"))
                                            })
                                            .into()
                                    })
                                    .dyn_view(move || {
                                        h.review
                                            .with(|r| r.contains(&id))
                                            .then(|| {
                                                el("span")
                                                    .class("rounded bg-amber-100 px-1.5 text-xs font-bold text-amber-800")
                                                    .text("復習")
                                            })
                                            .into()
                                    }),
                            )
                            .dyn_view(move || {
                                if hidden() && hide.get() == Hide::Ja {
                                    el("button")
                                        .class(&format!("{} mt-1", btn::SMALL))
                                        .on("click", move |_| reveal())
                                        .text("意味を見る")
                                        .into()
                                } else {
                                    meaning(&ja, "text-stone-700")
                                }
                            })
                            .child(
                                el("button")
                                    .class("mt-1 block text-sm text-stone-500 underline")
                                    .dyn_attr("aria-expanded", move || {
                                        Some((opened.get() == Some(n)).to_string())
                                    })
                                    .on("click", move |_| {
                                        opened.update(|o| *o = if *o == Some(n) { None } else { Some(n) })
                                    })
                                    .text("例文"),
                            )
                            .dyn_view(move || {
                                if opened.get() != Some(n) {
                                    return View::None;
                                }
                                let show = if hidden() && hide.get() == Hide::En {
                                    Show::Blank
                                } else {
                                    Show::Mark
                                };
                                let (x2, ex) = (x2.clone(), ex.clone());
                                untrack(move || {
                                    el("div")
                                        .class("mt-1 flex items-start gap-1 rounded-xl bg-stone-50 p-3")
                                        .child(sentence(
                                            &x2,
                                            Sentence {
                                                show,
                                                class: "min-w-0 flex-1",
                                                ..Default::default()
                                            },
                                        ))
                                        .child(speak_button(
                                            ex.into(),
                                            "例文を読み上げる".into(),
                                            "-mt-1 -mr-1",
                                        ))
                                        .into()
                                })
                            }),
                    ),
            )
            .into()
    };

    let count_label = move || {
        let c = count.get();
        if searching.get() {
            format!("{c} 語（全体から）")
        } else if let Some(t) = view_test.get() {
            format!("{}（{c} 語）", test_label(&t.info))
        } else {
            format!("{}（{c} 語）", sel.with_value(|s| s.label.clone()))
        }
    };

    el("div")
        .class("mx-auto max-w-3xl pb-16")
        .child(
            el("div")
                .class("top-0 z-10 space-y-3 border-b border-stone-200 bg-stone-50/95 p-4 pt-[max(1rem,env(safe-area-inset-top))] backdrop-blur [@media(min-height:600px)]:sticky")
                .child(screen_header(Header {
                    title: "単語一覧".into(),
                    back: Some("#/en"),
                    children: Some(
                        el("span")
                            .class("text-sm text-stone-500")
                            .attr("data-testid", "list-count")
                            .dyn_text(count_label)
                            .into(),
                    ),
                    actions: Some(
                        el("button")
                            .class(&format!("{} ml-auto", btn::SMALL))
                            .dyn_bool_attr("disabled", move || exam_words.with(Vec::is_empty))
                            .attr("title", "例文に語がある単語から10問")
                            .on("click", move |_| start_shown())
                            .dyn_text(move || format!("{} 語で小テスト", count.get()))
                            .into(),
                    ),
                    ..Default::default()
                }))
                .child(
                    el("div")
                        .class("flex flex-wrap items-center gap-2 text-sm")
                        .dyn_view(move || {
                            let tests = w.tests.get();
                            if tests.is_empty() {
                                return View::None;
                            }
                            untrack(|| {
                                el("select")
                                    .class("min-h-11 w-full rounded-lg border border-stone-300 bg-white px-2")
                                    .attr("aria-label", "表示する範囲")
                                    .attr("data-testid", "list-view")
                                    .on("change", move |e| view_id.set(event_target_value(&e)))
                                    .child(
                                        el("option")
                                            .attr("value", "")
                                            .dyn_prop_bool("selected", move || view_id.with(String::is_empty))
                                            .text("ホームで選んだ範囲"),
                                    )
                                    .children(
                                        tests
                                            .into_iter()
                                            .map(|t| {
                                                let id = t.info.id.clone();
                                                let id2 = id.clone();
                                                el("option")
                                                    .attr("value", &id)
                                                    .dyn_prop_bool("selected", move || view_id.with(|v| *v == id2))
                                                    .text(&format!("{}（小テストの回ごと）", test_label(&t.info)))
                                                    .into()
                                            })
                                            .collect(),
                                    )
                                    .into()
                            })
                        })
                        .child(
                            el("input")
                                .attr("type", "search")
                                .dyn_prop_str("value", move || query.get())
                                .on("input", move |e| query.set(event_target_value(&e)))
                                .attr("placeholder", "英単語・意味・番号で探す")
                                .attr("aria-label", "文字で探す")
                                .class("min-h-11 min-w-0 flex-1 rounded-lg border border-stone-300 bg-white px-3 text-base"),
                        )
                        // 隠すのは漢字の一覧と同じ切り替えのボタン（2026-12-08 ユーザー要望「統一感」）
                        .children(
                            [(Hide::En, "英単語"), (Hide::Ja, "意味")]
                                .into_iter()
                                .map(|(hd, name)| {
                                    let on = move || hide.get() == hd;
                                    el("button")
                                        .dyn_class(move || {
                                            format!("{} {}", btn::SMALL, if on() { PRESSED } else { "" })
                                        })
                                        .dyn_attr("aria-pressed", move || Some(on().to_string()))
                                        .on("click", move |_| {
                                            hide.update(|x| *x = if *x == hd { Hide::None } else { hd })
                                        })
                                        .dyn_text(move || {
                                            format!("{name}を{}", if on() { "見る" } else { "隠す" })
                                        })
                                        .into()
                                })
                                .collect(),
                        ),
                ),
        )
        .dyn_view(move || {
            let gs = groups.get();
            untrack(|| {
                many(gs.into_iter().map(|g| {
                    let empty = g.words.is_empty();
                    let len = g.words.len();
                    many([
                        g.title
                            .clone()
                            .map(|t| {
                                el("h2")
                                    .class("flex flex-wrap items-baseline gap-x-2 bg-stone-100 px-4 py-2 font-bold")
                                    .attr("data-testid", "list-group")
                                    .text(&t)
                                    .child(
                                        el("span")
                                            .class("text-sm font-normal text-stone-500")
                                            .text(&format!("{}（{len} 語）", g.sub)),
                                    )
                            })
                            .into(),
                        el("ul")
                            .class("divide-y divide-stone-200 bg-white")
                            .attr("data-testid", "word-list")
                            .children(g.words.into_iter().map(row).collect())
                            .child(empty.then(|| {
                                el("li")
                                    .class("p-6 text-center text-stone-500")
                                    .text("見つかりません")
                            }))
                            .into(),
                    ])
                }))
            })
        })
        .into()
}
