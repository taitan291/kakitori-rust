//! 英単語の一覧（岩英語の単語一覧）。ホームで選んだ範囲の単語を番号順に並べる。
//! テストを選ぶと、小テストの回ごと（日付つき）に分けて並べる（仕様書 9.6）。
//! ホームで定期テストをいくつか選んでいるときは、テストと小テストの回ごとに分けて並べる。
//! 文字で探すときは全部の単語から探す。英単語か意味を隠して、覚えたかの確認にも使える。
//! 英単語の横に発音記号（アメリカ英語）と読み上げのボタン、開いた例文にも読み上げのボタンを出す。
//! 英単語を隠しているときは発音記号も隠すが、読み上げのボタンは残す（聞いて思い出す練習）。

use std::collections::{BTreeMap, HashMap, HashSet};

use kakitori_core::random::{MathRandom, shuffle};
use kakitori_core::test_index::{format_word_list, quiz_label, test_label};
use kakitori_core::vocab::modes::TestMode;
use kakitori_core::vocab::paper::build_paper;
use kakitori_core::vocab::records::VocabRange;
use kakitori_core::vocab::stats::{WordStats, matches_word, stats_by_word};
use kakitori_core::vocab::words::{Word, blank_info};
use leptos::prelude::*;

use super::parts::{Meaning, Sentence, Show};
use super::sheet::make_sheet;
use crate::components::{PRESSED, ScreenHeader, SpeakButton, btn};
use crate::state::launcher::launcher;
use crate::state::settings::vocab_settings;
use crate::state::spawn;
use crate::state::vocab::{vocab_history, words};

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

#[component]
pub fn ListScreen() -> impl IntoView {
    let w = words();
    let h = vocab_history();
    let selection = untrack(move || w.selected());
    // 表示するもの: "" はホームの範囲、テストIDならそのテストの回ごと
    let view_id = RwSignal::new(if selection.tests.len() == 1 {
        selection.tests[0].info.id.clone()
    } else {
        String::new()
    });
    // ホームで定期テストを選んでいるときの、選んだ小テスト
    let picks = vocab_settings().with_untracked(|s| s.picks.clone());
    let view_test = Memo::new(move |_| {
        let id = view_id.get();
        w.find_test((!id.is_empty()).then_some(id.as_str()))
    });
    let query = RwSignal::new(String::new());
    let hide = RwSignal::new(Hide::None);
    let opened = RwSignal::new(None::<i64>);
    let revealed = RwSignal::new(HashSet::<i64>::new());

    let records = Memo::new(move |_| {
        h.attempts.with(|a| {
            w.list.with(|l| {
                stats_by_word(a, l)
                    .into_iter()
                    .map(|s| (s.n, s))
                    .collect::<HashMap<i64, WordStats>>()
            })
        })
    });
    let searching = Memo::new(move |_| !query.with(|q| q.trim().is_empty()));
    let sel = StoredValue::new(selection);
    let groups = Memo::new(move |_| -> Vec<Group> {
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
    let count = Memo::new(move |_| {
        groups.with(|gs| {
            gs.iter()
                .flat_map(|g| g.words.iter().map(|w| w.n))
                .collect::<HashSet<_>>()
                .len()
        })
    });
    // 表示中の単語（小テストにできるもの）
    let exam_words = Memo::new(move |_| {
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
        if ws.is_empty() {
            return;
        }
        let (range_words, label) = sel.with_value(|s| (s.words.clone(), s.label.clone()));
        let paper = w.list.with_untracked(|all| {
            build_paper(
                TestMode::Exam,
                &shuffle(&ws, &mut MathRandom),
                &range_words,
                all,
                &mut MathRandom,
            )
        });
        let ns: Vec<i64> = ws.iter().map(|x| x.n).collect();
        let range = VocabRange {
            from: *ns.iter().min().unwrap_or(&0),
            to: *ns.iter().max().unwrap_or(&0),
        };
        spawn(async move {
            let sheet = make_sheet(&paper, &label).await;
            launcher().launch_vocab(paper, range, false, Some(sheet));
        });
    };

    Effect::new(move |_| {
        hide.track();
        revealed.set(HashSet::new());
    });

    let row = move |x: Word| {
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
        view! {
            <li class="p-3">
                <div class="flex items-baseline gap-3">
                    <span class="w-12 shrink-0 text-right text-sm text-stone-500">{n}</span>
                    <div class="min-w-0 flex-1">
                        <div class="flex flex-wrap items-baseline gap-x-3">
                            {move || {
                                if hidden() && hide.get() == Hide::En {
                                    view! {
                                        <button class=btn::SMALL on:click=move |_| reveal()>
                                            "英単語を見る"
                                        </button>
                                    }
                                        .into_any()
                                } else {
                                    view! {
                                        <span class="text-xl font-bold" lang="en">
                                            {en.clone()}
                                        </span>
                                        {ipa
                                            .clone()
                                            .filter(|i| !i.is_empty())
                                            .map(|ipa| {
                                                view! {
                                                    <span class="ipa text-stone-500" data-testid="ipa">
                                                        {format!("/{ipa}/")}
                                                    </span>
                                                }
                                            })}
                                    }
                                        .into_any()
                                }
                            }}
                            <SpeakButton text=x.en.clone() label="英単語を読み上げる".to_string() class="-my-2 self-center" />
                            {move || {
                                records
                                    .with(|r| r.get(&n).map(|s| (s.tally.correct, s.tally.wrong)))
                                    .map(|(c, wr)| view! { <span class="text-xs text-stone-500">{format!("○{c} ×{wr}")}</span> })
                            }}
                            {
                                let id = id.clone();
                                move || {
                                    h.review
                                        .with(|r| r.contains(&id))
                                        .then(|| {
                                            view! {
                                                <span class="rounded bg-amber-100 px-1.5 text-xs font-bold text-amber-800">"復習"</span>
                                            }
                                        })
                                }
                            }
                        </div>
                        {move || {
                            if hidden() && hide.get() == Hide::Ja {
                                view! {
                                    <button class=format!("{} mt-1", btn::SMALL) on:click=move |_| reveal()>
                                        "意味を見る"
                                    </button>
                                }
                                    .into_any()
                            } else {
                                view! { <Meaning ja=ja.clone() class="text-stone-700" /> }.into_any()
                            }
                        }}
                        <button
                            class="mt-1 block text-sm text-stone-500 underline"
                            aria-expanded=move || (opened.get() == Some(n)).to_string()
                            on:click=move |_| opened.update(|o| *o = if *o == Some(n) { None } else { Some(n) })
                        >
                            "例文"
                        </button>
                        {move || {
                            (opened.get() == Some(n))
                                .then(|| {
                                    let show = if hidden() && hide.get() == Hide::En { Show::Blank } else { Show::Mark };
                                    view! {
                                        <div class="mt-1 flex items-start gap-1 rounded-xl bg-stone-50 p-3">
                                            <Sentence word=x2.clone() show=show class="min-w-0 flex-1" />
                                            <SpeakButton text=ex.clone() label="例文を読み上げる".to_string() class="-mt-1 -mr-1" />
                                        </div>
                                    }
                                })
                        }}
                    </div>
                </div>
            </li>
        }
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

    view! {
        <div class="mx-auto max-w-3xl pb-16">
            <div class="top-0 z-10 space-y-3 border-b border-stone-200 bg-stone-50/95 p-4 pt-[max(1rem,env(safe-area-inset-top))] backdrop-blur [@media(min-height:600px)]:sticky">
                <ScreenHeader
                    title="単語一覧"
                    back="#/en"
                    actions=Box::new(move || {
                        view! {
                            <button
                                class=format!("{} ml-auto", btn::SMALL)
                                disabled=move || exam_words.with(Vec::is_empty)
                                title="例文に語がある単語から10問"
                                on:click=move |_| start_shown()
                            >
                                {move || format!("{} 語で小テスト", count.get())}
                            </button>
                        }
                            .into_any()
                    })
                >
                    <span class="text-sm text-stone-500" data-testid="list-count">
                        {count_label}
                    </span>
                </ScreenHeader>
                <div class="flex flex-wrap items-center gap-2 text-sm">
                    {move || {
                        let tests = w.tests.get();
                        (!tests.is_empty())
                            .then(|| {
                                view! {
                                    <select
                                        class="min-h-11 w-full rounded-lg border border-stone-300 bg-white px-2"
                                        aria-label="表示する範囲"
                                        data-testid="list-view"
                                        on:change=move |e| view_id.set(event_target_value(&e))
                                    >
                                        <option value="" prop:selected=move || view_id.with(String::is_empty)>
                                            "ホームで選んだ範囲"
                                        </option>
                                        {tests
                                            .into_iter()
                                            .map(|t| {
                                                let id = t.info.id.clone();
                                                let id2 = id.clone();
                                                view! {
                                                    <option value=id prop:selected=move || view_id.with(|v| *v == id2)>
                                                        {format!("{}（小テストの回ごと）", test_label(&t.info))}
                                                    </option>
                                                }
                                            })
                                            .collect_view()}
                                    </select>
                                }
                            })
                    }}
                    <input
                        type="search"
                        prop:value=query
                        on:input=move |e| query.set(event_target_value(&e))
                        placeholder="英単語・意味・番号で探す"
                        aria-label="文字で探す"
                        class="min-h-11 min-w-0 flex-1 rounded-lg border border-stone-300 bg-white px-3 text-base"
                    />
                    // 隠すのは漢字の一覧と同じ切り替えのボタン（2026-12-08 ユーザー要望「統一感」）
                    {[(Hide::En, "英単語"), (Hide::Ja, "意味")]
                        .into_iter()
                        .map(|(hd, name)| {
                            let on = move || hide.get() == hd;
                            view! {
                                <button
                                    class=move || format!("{} {}", btn::SMALL, if on() { PRESSED } else { "" })
                                    aria-pressed=move || on().to_string()
                                    on:click=move |_| hide.update(|x| *x = if *x == hd { Hide::None } else { hd })
                                >
                                    {move || format!("{name}を{}", if on() { "見る" } else { "隠す" })}
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
            </div>
            {move || {
                groups
                    .get()
                    .into_iter()
                    .map(|g| {
                        let empty = g.words.is_empty();
                        let len = g.words.len();
                        view! {
                            {g
                                .title
                                .clone()
                                .map(|t| {
                                    view! {
                                        <h2 class="flex flex-wrap items-baseline gap-x-2 bg-stone-100 px-4 py-2 font-bold" data-testid="list-group">
                                            {t}
                                            <span class="text-sm font-normal text-stone-500">{format!("{}（{len} 語）", g.sub)}</span>
                                        </h2>
                                    }
                                })}
                            <ul class="divide-y divide-stone-200 bg-white" data-testid="word-list">
                                {g.words.into_iter().map(row).collect_view()}
                                {empty.then(|| view! { <li class="p-6 text-center text-stone-500">"見つかりません"</li> })}
                            </ul>
                        }
                    })
                    .collect_view()
            }}
        </div>
    }
}
