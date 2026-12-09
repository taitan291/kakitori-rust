//! 漢字一覧。問題データの漢字を回ごとに並べる。カードを押すと例文と意味が開く。
//! 「漢字を隠す」で、読みから漢字を思い出す確認にも使える（記録はしない）。

use std::collections::{HashMap, HashSet};

use kakitori_core::kanji::list::{KanjiListFilter, filter_kanji_list, group_by_round};
use kakitori_core::kanji::questions::list_rounds;
use kakitori_core::random::{MathRandom, shuffle};
use kakitori_core::test_index::{group_rounds_by_test, test_label};
use kakitori_core::types::{Mode, Question};
use leptos::prelude::*;

use super::{FuruText, TestBadge};
use crate::components::{PRESSED, ScreenHeader, btn};
use crate::state::kanji::{history, questions};
use crate::state::launcher::launcher;

#[component]
pub fn ListScreen() -> impl IntoView {
    let q = questions();
    let h = history();
    let round = RwSignal::new(None::<u32>);
    let query = RwSignal::new(String::new());
    let hide_kanji = RwSignal::new(false);
    let show_all = RwSignal::new(false);
    let opened = RwSignal::new(HashSet::<String>::new());

    let rounds = Memo::new(move |_| q.list.with(|l| list_rounds(l)));
    // 回の選択肢を定期テストごとに区切る（テストが1つだけなら区切らない）
    let round_groups =
        Memo::new(move |_| rounds.with(|r| q.tests.with(|t| group_rounds_by_test(r, t))));
    // 回 → その回のテストの名前（テストが2つ以上あるときだけ、見出しに使う）
    let test_of_round = Memo::new(move |_| {
        round_groups.with(|gs| {
            let mut m: HashMap<i64, String> = HashMap::new();
            if gs.len() > 1 {
                for g in gs {
                    let name = g
                        .test
                        .as_ref()
                        .map(|t| test_label(&t.info))
                        .unwrap_or_else(|| "その他の回".into());
                    for r in &g.rounds {
                        m.insert(*r, name.clone());
                    }
                }
            }
            m
        })
    });
    let shown = Memo::new(move |_| {
        let f = KanjiListFilter {
            round: round.get(),
            query: query.get(),
        };
        q.list.with(|l| filter_kanji_list(l, &f))
    });
    let groups = Memo::new(move |_| shown.with(|s| group_by_round(s)));
    let filtered = move || round.with(Option::is_some) || !query.with(|s| s.trim().is_empty());

    let toggle = move |id: &str| {
        opened.update(|o| {
            if !o.remove(id) {
                o.insert(id.to_string());
            }
        })
    };
    let toggle_all = move || {
        show_all.update(|v| *v = !*v);
        opened.update(HashSet::clear);
    };
    // show_all のときは押したカードを閉じる、そうでなければ開く
    let is_open = move |id: &str| show_all.get() != opened.with(|o| o.contains(id));
    let start_shown = move || {
        let ids: Vec<String> = shown.with_untracked(|s| s.iter().map(|x| x.id.clone()).collect());
        if ids.is_empty() {
            return;
        }
        launcher().launch(shuffle(&ids, &mut MathRandom), Mode::Normal, None);
    };

    let card = move |x: Question| {
        let id = x.id.clone();
        let id2 = id.clone();
        let id3 = id.clone();
        let open = Memo::new(move |_| is_open(&id));
        let in_review = Memo::new(move |_| h.review.with(|r| r.contains(&id2)));
        let detail_id = format!("detail-{}", x.id);
        let (kanji, yomi, furu, imi) = (
            x.kanji.clone(),
            x.yomi.clone(),
            x.furu.clone(),
            x.imi.clone(),
        );
        view! {
            <li
                class=move || {
                    format!(
                        "{} rounded-2xl border bg-white {}",
                        if open.get() { "col-span-full" } else { "" },
                        if in_review.get() { "border-amber-300" } else { "border-stone-200" },
                    )
                }
                data-testid="kanji-card"
            >
                <button
                    class="flex w-full items-start gap-3 p-3 text-left"
                    aria-expanded=move || open.get().to_string()
                    aria-controls=detail_id.clone()
                    on:click=move |_| toggle(&id3)
                >
                    <span class="flex min-w-0 flex-1 flex-col gap-1">
                        <span class="flex items-center gap-2 text-xs text-stone-500">
                            {x.id.clone()}
                            {move || in_review.get().then(|| view! { <span class="rounded bg-amber-100 px-1.5 py-0.5 text-amber-800">"復習"</span> })}
                        </span>
                        {
                            let kanji = kanji.clone();
                            move || {
                                if hide_kanji.get() && !open.get() {
                                    view! {
                                        <span
                                            class="font-serif text-3xl leading-tight font-bold text-stone-300"
                                            data-testid="kanji-hidden"
                                            aria-label="漢字（隠しています）"
                                        >
                                            "？"
                                        </span>
                                    }
                                        .into_any()
                                } else {
                                    view! {
                                        <span class="font-serif text-3xl leading-tight font-bold break-all" data-testid="kanji">
                                            {kanji.clone()}
                                        </span>
                                    }
                                        .into_any()
                                }
                            }
                        }
                        <span class="text-sm text-stone-600">{yomi.clone()}</span>
                    </span>
                    <span class="text-stone-400" aria-hidden="true">
                        {move || if open.get() { "▲" } else { "▼" }}
                    </span>
                </button>
                {move || {
                    open.get()
                        .then(|| {
                            view! {
                                <div
                                    id=detail_id.clone()
                                    class="space-y-2 border-t border-stone-100 px-3 pt-2 pb-3"
                                    data-testid="kanji-detail"
                                >
                                    <div>
                                        <p class="text-xs text-stone-500">"例文"</p>
                                        <FuruText furu=furu.clone() yomi=yomi.clone() class="text-lg" />
                                    </div>
                                    <div>
                                        <p class="text-xs text-stone-500">"意味"</p>
                                        <p data-testid="imi">{imi.clone()}</p>
                                    </div>
                                </div>
                            }
                        })
                }}
            </li>
        }
    };

    view! {
        <div class="mx-auto max-w-5xl pb-16">
            <div class="top-0 z-10 space-y-3 border-b border-stone-200 bg-stone-50/95 p-4 pt-[max(1rem,env(safe-area-inset-top))] backdrop-blur [@media(min-height:600px)]:sticky">
                <ScreenHeader
                    title="漢字一覧"
                    back="#/kanji"
                    actions=Box::new(move || {
                        view! {
                            <button
                                class=format!("{} ml-auto", btn::SMALL)
                                disabled=move || shown.with(Vec::is_empty)
                                on:click=move |_| start_shown()
                            >
                                {move || format!("{} 問で出題する", shown.with(Vec::len))}
                            </button>
                        }
                            .into_any()
                    })
                >
                    <TestBadge />
                    <span class="text-sm text-stone-500" data-testid="list-count">
                        {move || {
                            let all = q.list.with(Vec::len);
                            if filtered() { format!("{} / {all} 問", shown.with(Vec::len)) } else { format!("{all} 問") }
                        }}
                    </span>
                </ScreenHeader>
                <div class="flex flex-wrap items-center gap-2 text-sm">
                    <select
                        class="min-h-11 rounded-lg border border-stone-300 bg-white px-2"
                        aria-label="回で絞り込む"
                        on:change=move |e| round.set(event_target_value(&e).parse::<u32>().ok())
                    >
                        <option value="" prop:selected=move || round.with(Option::is_none)>
                            "すべての回"
                        </option>
                        {move || {
                            let opt = move |r: i64| {
                                view! {
                                    <option value=r.to_string() prop:selected=move || round.get() == Some(r as u32)>
                                        {format!("第{r}回")}
                                    </option>
                                }
                            };
                            let gs = round_groups.get();
                            if gs.len() > 1 {
                                gs.into_iter()
                                    .map(|g| {
                                        let label = g.test.as_ref().map(|t| test_label(&t.info)).unwrap_or_else(|| "その他の回".into());
                                        view! { <optgroup label=label>{g.rounds.into_iter().map(opt).collect_view()}</optgroup> }
                                    })
                                    .collect_view()
                                    .into_any()
                            } else {
                                rounds.get().into_iter().map(opt).collect_view().into_any()
                            }
                        }}
                    </select>
                    <input
                        type="search"
                        class="min-h-11 min-w-0 flex-1 basis-48 rounded-lg border border-stone-300 bg-white px-3 sm:max-w-xs"
                        placeholder="漢字・読みなどで探す"
                        aria-label="漢字・読み・例文・意味で探す"
                        prop:value=move || query.get()
                        on:input=move |e| query.set(event_target_value(&e))
                    />
                    {move || {
                        filtered()
                            .then(|| {
                                view! {
                                    <button
                                        class="min-h-11 px-1 underline"
                                        on:click=move |_| {
                                            round.set(None);
                                            query.set(String::new());
                                        }
                                    >
                                        "絞り込みを外す"
                                    </button>
                                }
                            })
                    }}
                    <button
                        class=move || format!("{} {}", btn::SMALL, if hide_kanji.get() { PRESSED } else { "" })
                        aria-pressed=move || hide_kanji.get().to_string()
                        on:click=move |_| hide_kanji.update(|v| *v = !*v)
                    >
                        {move || if hide_kanji.get() { "漢字を見る" } else { "漢字を隠す" }}
                    </button>
                    <button class=btn::SMALL aria-pressed=move || show_all.get().to_string() on:click=move |_| toggle_all()>
                        {move || if show_all.get() { "例文と意味を閉じる" } else { "例文と意味をすべて開く" }}
                    </button>
                </div>
            </div>
            <div class="space-y-8 p-4">
                {move || {
                    let gs = groups.get();
                    if gs.is_empty() {
                        return view! {
                            <p class="text-stone-500">
                                {if q.list.with(Vec::is_empty) { "問題データがありません" } else { "条件に合う漢字がありません" }}
                            </p>
                        }
                            .into_any();
                    }
                    let heads = test_of_round.get();
                    let mut prev: Option<String> = None;
                    gs.into_iter()
                        .map(|g| {
                            let head = heads.get(&(g.round as i64)).cloned();
                            let show_head = head.is_some() && head != prev;
                            prev = head.clone();
                            let rid = format!("round-{}", g.round);
                            let rid2 = rid.clone();
                            let n = g.questions.len();
                            view! {
                                {show_head
                                    .then(|| {
                                        view! {
                                            <h2 class="border-b-2 border-stone-300 pb-1 text-xl font-bold" data-testid="list-test-head">
                                                {head.clone()}
                                            </h2>
                                        }
                                    })}
                                <section aria-labelledby=rid2>
                                    <h2 id=rid class="mb-3 flex items-baseline gap-2 text-lg font-bold">
                                        {format!("第{}回", g.round)}
                                        <span class="text-sm font-normal text-stone-500">{format!("{n} 問")}</span>
                                    </h2>
                                    <ul class="grid grid-cols-2 gap-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5">
                                        {g.questions.into_iter().map(card).collect_view()}
                                    </ul>
                                </section>
                            }
                        })
                        .collect_view()
                        .into_any()
                }}
            </div>
        </div>
    }
}
