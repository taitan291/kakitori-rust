//! 出題範囲の指定（仕様書 9.4）。回の選択と「始まり〜終わり」を足し合わせられる

use kakitori_core::kanji::questions::list_rounds;
use kakitori_core::kanji::range::resolve_range;
use kakitori_core::test_index::{RoundGroup, group_rounds_by_test, test_label};
use kakitori_core::types::{Question, QuestionRef, RangeSpec, Span};
use leptos::prelude::*;

use crate::components::btn;
use crate::state::kanji::questions as data;

const SELECT: &str = "min-h-11 rounded-lg border border-stone-300 bg-white px-2 text-base";

fn group_title(g: &RoundGroup) -> String {
    g.test
        .as_ref()
        .map(|t| test_label(&t.info))
        .unwrap_or_else(|| "その他の回".into())
}

#[component]
pub fn RangePicker(
    #[prop(into)] questions: Signal<Vec<Question>>,
    #[prop(into)] range: Signal<RangeSpec>,
    #[prop(into)] on_change: Callback<RangeSpec>,
) -> impl IntoView {
    let rounds = Memo::new(move |_| questions.with(|q| list_rounds(q)));
    // 回を定期テストごとに区切る（仕様書 9.6）。テストが1つだけなら区切らない
    let groups =
        Memo::new(move |_| rounds.with(|r| data().tests.with(|t| group_rounds_by_test(r, t))));
    let grouped = move || groups.with(|g| g.len() > 1);
    let count_in =
        move |round: i64| questions.with(|q| q.iter().filter(|x| x.round as i64 == round).count());
    let numbers_of = move |round: i64| -> Vec<i64> {
        questions.with(|q| {
            q.iter()
                .filter(|x| x.round as i64 == round)
                .map(|x| x.number as i64)
                .collect()
        })
    };

    let from_round = RwSignal::new(0_i64);
    let from_number = RwSignal::new(0_i64);
    let to_round = RwSignal::new(0_i64);
    let to_number = RwSignal::new(0_i64);
    Effect::new(move |_| {
        if from_round.get() == 0
            && let Some(first) = rounds.with(|r| r.first().copied())
        {
            from_round.set(first);
            to_round.set(first);
        }
    });
    Effect::new(move |_| {
        let ns = numbers_of(from_round.get());
        if !ns.contains(&from_number.get_untracked()) {
            from_number.set(ns.first().copied().unwrap_or(0));
        }
    });
    Effect::new(move |_| {
        let ns = numbers_of(to_round.get());
        if !ns.contains(&to_number.get_untracked()) {
            to_number.set(ns.last().copied().unwrap_or(0));
        }
    });

    let with_rounds = move |rounds: Vec<i64>| {
        let mut r = range.get_untracked();
        r.rounds = rounds;
        on_change.run(r);
    };
    let toggle_round = move |r: i64| {
        let mut cur = range.with_untracked(|x| x.rounds.clone());
        if cur.contains(&r) {
            cur.retain(|x| *x != r);
        } else {
            cur.push(r);
            kakitori_core::sort::sort(&mut cur);
        }
        with_rounds(cur);
    };
    let all_on = move || {
        range.with(|x| rounds.with(|r| !r.is_empty() && r.iter().all(|y| x.rounds.contains(y))))
    };
    let some_on = move || range.with(|x| rounds.with(|r| r.iter().any(|y| x.rounds.contains(y))));
    let set_group = move |group: Vec<i64>, on: bool| {
        let mut rest: Vec<i64> = range.with_untracked(|x| {
            x.rounds
                .iter()
                .filter(|r| !group.contains(r))
                .copied()
                .collect()
        });
        if on {
            rest.extend(group);
            kakitori_core::sort::sort(&mut rest);
        }
        with_rounds(rest);
    };
    let add_span = move || {
        let mut r = range.get_untracked();
        r.spans.push(Span {
            from: QuestionRef {
                round: from_round.get_untracked(),
                number: from_number.get_untracked(),
            },
            to: QuestionRef {
                round: to_round.get_untracked(),
                number: to_number.get_untracked(),
            },
        });
        on_change.run(r);
    };
    let remove_span = move |i: usize| {
        let mut r = range.get_untracked();
        if i < r.spans.len() {
            r.spans.remove(i);
        }
        on_change.run(r);
    };
    let span_count = move |s: Span| {
        questions.with(|q| {
            resolve_range(
                q,
                &RangeSpec {
                    spans: vec![s],
                    rounds: vec![],
                },
            )
            .len()
        })
    };

    let round_buttons = move |list: Vec<i64>| {
        view! {
            <div class="flex flex-wrap gap-2">
                {list
                    .into_iter()
                    .map(|r| {
                        let on = move || range.with(|x| x.rounds.contains(&r));
                        view! {
                            <button
                                type="button"
                                class=move || {
                                    if on() {
                                        "min-h-11 rounded-lg border px-3 border-stone-900 bg-stone-900 text-white"
                                    } else {
                                        "min-h-11 rounded-lg border px-3 border-stone-300 bg-white"
                                    }
                                }
                                aria-pressed=move || on().to_string()
                                on:click=move |_| toggle_round(r)
                            >
                                {format!("第{r}回 ")}
                                <span class="text-sm opacity-70">{format!("({}問)", count_in(r))}</span>
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
        }
    };
    let round_options = move |sel: RwSignal<i64>| {
        move || {
            let opt = move |r: i64| {
                view! {
                    <option value=r.to_string() prop:selected=move || sel.get() == r>
                        {format!("第{r}回")}
                    </option>
                }
            };
            if grouped() {
                groups
                    .get()
                    .into_iter()
                    .map(|g| {
                        let title = group_title(&g);
                        view! { <optgroup label=title>{g.rounds.iter().map(|r| opt(*r)).collect_view()}</optgroup> }.into_any()
                    })
                    .collect_view()
                    .into_any()
            } else {
                rounds.get().into_iter().map(opt).collect_view().into_any()
            }
        }
    };
    let number_options = move |round: RwSignal<i64>, sel: RwSignal<i64>| {
        move || {
            numbers_of(round.get())
                .into_iter()
                .map(|n| {
                    view! {
                        <option value=n.to_string() prop:selected=move || sel.get() == n>
                            {format!("{n}番")}
                        </option>
                    }
                })
                .collect_view()
        }
    };
    let parse = |e: &web_sys::Event| event_target_value(e).parse::<i64>().unwrap_or(0);

    view! {
        <div class="space-y-5">
            <fieldset>
                <legend class="mb-2 font-bold">"回を選ぶ"</legend>
                <label class="mb-2 flex min-h-11 w-fit items-center gap-2">
                    <input
                        type="checkbox"
                        class="size-5"
                        prop:checked=all_on
                        prop:indeterminate=move || some_on() && !all_on()
                        on:change=move |e| with_rounds(if event_target_checked(&e) { rounds.get_untracked() } else { vec![] })
                    />
                    "すべての回"
                </label>
                {move || {
                    if grouped() {
                        view! {
                            <div class="space-y-3">
                                {groups
                                    .get()
                                    .into_iter()
                                    .map(|g| {
                                        let gr = g.rounds.clone();
                                        let gr2 = g.rounds.clone();
                                        let gr3 = g.rounds.clone();
                                        let g_all = move || range.with(|x| gr.iter().all(|r| x.rounds.contains(r)));
                                        let g_some = move || range.with(|x| gr2.iter().any(|r| x.rounds.contains(r)));
                                        view! {
                                            <div class="rounded-xl border border-stone-200 p-3" data-testid="round-group">
                                                <label class="mb-2 flex min-h-11 w-fit items-center gap-2">
                                                    <input
                                                        type="checkbox"
                                                        class="size-5"
                                                        prop:checked=g_all.clone()
                                                        prop:indeterminate=move || g_some() && !g_all()
                                                        on:change=move |e| set_group(gr3.clone(), event_target_checked(&e))
                                                    />
                                                    <span class="font-bold">{group_title(&g)}</span>
                                                </label>
                                                {round_buttons(g.rounds.clone())}
                                            </div>
                                        }
                                    })
                                    .collect_view()}
                            </div>
                        }
                            .into_any()
                    } else {
                        round_buttons(rounds.get()).into_any()
                    }
                }}
            </fieldset>
            <fieldset>
                <legend class="mb-2 font-bold">"始まりと終わりを指定"</legend>
                <div class="flex flex-wrap items-center gap-2">
                    <select
                        class=SELECT
                        aria-label="始まりの回"
                        on:change=move |e| from_round.set(parse(&e))
                    >
                        {round_options(from_round)}
                    </select>
                    <select
                        class=SELECT
                        aria-label="始まりの番号"
                        on:change=move |e| from_number.set(parse(&e))
                    >
                        {number_options(from_round, from_number)}
                    </select>
                    <span>"〜"</span>
                    <select
                        class=SELECT
                        aria-label="終わりの回"
                        on:change=move |e| to_round.set(parse(&e))
                    >
                        {round_options(to_round)}
                    </select>
                    <select
                        class=SELECT
                        aria-label="終わりの番号"
                        on:change=move |e| to_number.set(parse(&e))
                    >
                        {number_options(to_round, to_number)}
                    </select>
                    <button type="button" class=btn::SMALL on:click=move |_| add_span()>
                        "範囲を足す"
                    </button>
                </div>
                {move || {
                    let spans = range.with(|r| r.spans.clone());
                    (!spans.is_empty())
                        .then(|| {
                            view! {
                                <ul class="mt-3 space-y-2">
                                    {spans
                                        .into_iter()
                                        .enumerate()
                                        .map(|(i, s)| {
                                            view! {
                                                <li class="flex items-center gap-3">
                                                    <span>
                                                        {format!(
                                                            "第{}回{}番〜第{}回{}番（{}問）",
                                                            s.from.round,
                                                            s.from.number,
                                                            s.to.round,
                                                            s.to.number,
                                                            span_count(s),
                                                        )}
                                                    </span>
                                                    <button type="button" class=format!("{} text-sm", btn::SMALL) on:click=move |_| remove_span(i)>
                                                        "外す"
                                                    </button>
                                                </li>
                                            }
                                        })
                                        .collect_view()}
                                </ul>
                            }
                        })
                }}
            </fieldset>
        </div>
    }
}
