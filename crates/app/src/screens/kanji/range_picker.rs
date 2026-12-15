//! 出題範囲の指定（仕様書 9.4）。回の選択と「始まり〜終わり」を足し合わせられる

use crate::reactive::{Callback, Mm, Rw, effect, memo};
use kakitori_core::kanji::questions::list_rounds;
use kakitori_core::kanji::range::resolve_range;
use kakitori_core::test_index::{RoundGroup, group_rounds_by_test, test_label};
use kakitori_core::types::{Question, QuestionRef, RangeSpec, Span};

use crate::components::btn;
use crate::state::kanji::questions as data;
use crate::view::{View, dyn_view, el, event_target_checked, event_target_value, many, untrack};

const SELECT: &str = "min-h-11 rounded-lg border border-stone-300 bg-white px-2 text-base";

fn group_title(g: &RoundGroup) -> String {
    g.test
        .as_ref()
        .map(|t| test_label(&t.info))
        .unwrap_or_else(|| "その他の回".into())
}

pub fn range_picker(
    questions: Mm<Vec<Question>>,
    range: Mm<RangeSpec>,
    on_change: Callback<RangeSpec>,
) -> View {
    let on_change = on_change.copied();
    let rounds = memo(move || questions.with(|q| list_rounds(q)));
    // 回を定期テストごとに区切る（仕様書 9.6）。テストが1つだけなら区切らない
    let groups = memo(move || rounds.with(|r| data().tests.with(|t| group_rounds_by_test(r, t))));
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

    let from_round = Rw::new(0_i64);
    let from_number = Rw::new(0_i64);
    let to_round = Rw::new(0_i64);
    let to_number = Rw::new(0_i64);
    effect(move || {
        if from_round.get() == 0
            && let Some(first) = rounds.with(|r| r.first().copied())
        {
            from_round.set(first);
            to_round.set(first);
        }
    });
    effect(move || {
        let ns = numbers_of(from_round.get());
        if !ns.contains(&from_number.get_untracked()) {
            from_number.set(ns.first().copied().unwrap_or(0));
        }
    });
    effect(move || {
        let ns = numbers_of(to_round.get());
        if !ns.contains(&to_number.get_untracked()) {
            to_number.set(ns.last().copied().unwrap_or(0));
        }
    });

    let with_rounds = move |rounds: Vec<i64>| {
        let mut r = range.get_untracked();
        r.rounds = rounds;
        on_change(r);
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
        on_change(r);
    };
    let remove_span = move |i: usize| {
        let mut r = range.get_untracked();
        if i < r.spans.len() {
            r.spans.remove(i);
        }
        on_change(r);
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

    let round_buttons = move |list: Vec<i64>| -> View {
        el("div")
            .class("flex flex-wrap gap-2")
            .children(
                list.into_iter()
                    .map(|r| {
                        let on = move || range.with(|x| x.rounds.contains(&r));
                        el("button")
                            .attr("type", "button")
                            .dyn_class(move || {
                                if on() {
                                    "min-h-11 rounded-lg border px-3 border-stone-900 bg-stone-900 text-white"
                                } else {
                                    "min-h-11 rounded-lg border px-3 border-stone-300 bg-white"
                                }
                                .to_string()
                            })
                            .dyn_attr("aria-pressed", move || Some(on().to_string()))
                            .on("click", move |_| toggle_round(r))
                            .text(&format!("第{r}回 "))
                            .child(
                                el("span")
                                    .class("text-sm opacity-70")
                                    .text(&format!("({}問)", count_in(r))),
                            )
                            .into()
                    })
                    .collect(),
            )
            .into()
    };
    let round_options = move |sel: Rw<i64>| {
        dyn_view(move || {
            let opt = move |r: i64| -> View {
                el("option")
                    .attr("value", &r.to_string())
                    .dyn_prop_bool("selected", move || sel.get() == r)
                    .text(&format!("第{r}回"))
                    .into()
            };
            if grouped() {
                many(groups.get().into_iter().map(|g| {
                    el("optgroup")
                        .attr("label", &group_title(&g))
                        .children(g.rounds.iter().map(|r| opt(*r)).collect())
                        .into()
                }))
            } else {
                many(rounds.get().into_iter().map(opt))
            }
        })
    };
    let number_options = move |round: Rw<i64>, sel: Rw<i64>| {
        dyn_view(move || {
            many(numbers_of(round.get()).into_iter().map(|n| {
                el("option")
                    .attr("value", &n.to_string())
                    .dyn_prop_bool("selected", move || sel.get() == n)
                    .text(&format!("{n}番"))
                    .into()
            }))
        })
    };
    let parse = |e: &web_sys::Event| event_target_value(e).parse::<i64>().unwrap_or(0);
    let select = move |label: &str, sel: Rw<i64>, options: View| {
        el("select")
            .class(SELECT)
            .attr("aria-label", label)
            .on("change", move |e| sel.set(parse(&e)))
            .child(options)
    };

    el("div")
        .class("space-y-5")
        .child(
            el("fieldset")
                .child(el("legend").class("mb-2 font-bold").text("回を選ぶ"))
                .child(
                    el("label")
                        .class("mb-2 flex min-h-11 w-fit items-center gap-2")
                        .child(
                            el("input")
                                .attr("type", "checkbox")
                                .class("size-5")
                                .dyn_prop_bool("checked", all_on)
                                .dyn_prop_bool("indeterminate", move || some_on() && !all_on())
                                .on("change", move |e| {
                                    with_rounds(if event_target_checked(&e) {
                                        rounds.get_untracked()
                                    } else {
                                        vec![]
                                    })
                                }),
                        )
                        .text("すべての回"),
                )
                .dyn_view(move || {
                    if grouped() {
                        let gs = groups.get();
                        untrack(|| {
                            el("div")
                                .class("space-y-3")
                                .children(
                                    gs.into_iter()
                                        .map(|g| {
                                            let gr = g.rounds.clone();
                                            let gr2 = g.rounds.clone();
                                            let gr3 = g.rounds.clone();
                                            let g_all = move || {
                                                range.with(|x| gr.iter().all(|r| x.rounds.contains(r)))
                                            };
                                            let g_all2 = g_all.clone();
                                            let g_some = move || {
                                                range.with(|x| gr2.iter().any(|r| x.rounds.contains(r)))
                                            };
                                            el("div")
                                                .class("rounded-xl border border-stone-200 p-3")
                                                .attr("data-testid", "round-group")
                                                .child(
                                                    el("label")
                                                        .class("mb-2 flex min-h-11 w-fit items-center gap-2")
                                                        .child(
                                                            el("input")
                                                                .attr("type", "checkbox")
                                                                .class("size-5")
                                                                .dyn_prop_bool("checked", g_all)
                                                                .dyn_prop_bool("indeterminate", move || {
                                                                    g_some() && !g_all2()
                                                                })
                                                                .on("change", move |e| {
                                                                    set_group(gr3.clone(), event_target_checked(&e))
                                                                }),
                                                        )
                                                        .child(
                                                            el("span").class("font-bold").text(&group_title(&g)),
                                                        ),
                                                )
                                                .child(round_buttons(g.rounds.clone()))
                                                .into()
                                        })
                                        .collect(),
                                )
                                .into()
                        })
                    } else {
                        let rs = rounds.get();
                        untrack(|| round_buttons(rs))
                    }
                }),
        )
        .child(
            el("fieldset")
                .child(el("legend").class("mb-2 font-bold").text("始まりと終わりを指定"))
                .child(
                    el("div")
                        .class("flex flex-wrap items-center gap-2")
                        .child(select("始まりの回", from_round, round_options(from_round)))
                        .child(select(
                            "始まりの番号",
                            from_number,
                            number_options(from_round, from_number),
                        ))
                        .child(el("span").text("〜"))
                        .child(select("終わりの回", to_round, round_options(to_round)))
                        .child(select(
                            "終わりの番号",
                            to_number,
                            number_options(to_round, to_number),
                        ))
                        .child(
                            el("button")
                                .attr("type", "button")
                                .class(btn::SMALL)
                                .on("click", move |_| add_span())
                                .text("範囲を足す"),
                        ),
                )
                .dyn_view(move || {
                    let spans = range.with(|r| r.spans.clone());
                    if spans.is_empty() {
                        return View::None;
                    }
                    untrack(|| {
                        el("ul")
                            .class("mt-3 space-y-2")
                            .children(
                                spans
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, s)| {
                                        el("li")
                                            .class("flex items-center gap-3")
                                            .child(el("span").text(&format!(
                                                "第{}回{}番〜第{}回{}番（{}問）",
                                                s.from.round,
                                                s.from.number,
                                                s.to.round,
                                                s.to.number,
                                                span_count(s),
                                            )))
                                            .child(
                                                el("button")
                                                    .attr("type", "button")
                                                    .class(&format!("{} text-sm", btn::SMALL))
                                                    .on("click", move |_| remove_span(i))
                                                    .text("外す"),
                                            )
                                            .into()
                                    })
                                    .collect(),
                            )
                            .into()
                    })
                }),
        )
        .into()
}
