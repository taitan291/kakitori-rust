//! 統計の部品（漢字・英単語で共通。前の版の components/stats/*）

use crate::reactive::memo;
use kakitori_core::config::WEAK_MIN_ATTEMPTS;
use kakitori_core::format::format_rate;
use kakitori_core::kanji::stats::KanjiItem;
use kakitori_core::platform::now_ms;
use kakitori_core::progress::{
    GroupRow, GroupSection, ItemSortKey, ItemStatus, Night, Progress, ProgressIds, StatItem,
    night_label, sort_items,
};
use kakitori_core::tally::Tally;
use kakitori_core::vocab::stats::VocabItem;
use leptos::prelude::*;

use super::{CARD, ScreenHeader, TabBar, btn};

/// 統計の1行に出せるもの（漢字1字・英単語1語）
pub trait HasStat: Clone + PartialEq + Send + Sync + 'static {
    fn stat(&self) -> &StatItem;
}

impl HasStat for KanjiItem {
    fn stat(&self) -> &StatItem {
        &self.item
    }
}

impl HasStat for VocabItem {
    fn stat(&self) -> &StatItem {
        &self.item
    }
}

/// 状態の色（帯と同じ色）
fn status_color(s: ItemStatus) -> &'static str {
    match s {
        ItemStatus::Known => "bg-emerald-600",
        ItemStatus::Review => "bg-amber-500",
        ItemStatus::Fresh => "bg-stone-300",
    }
}

#[component]
pub fn StatusDot(status: ItemStatus, #[prop(optional)] count: Option<usize>) -> impl IntoView {
    view! {
        <span class="inline-flex items-center gap-1 whitespace-nowrap">
            <span class=format!("inline-block size-2.5 rounded-full {}", status_color(status))></span>
            {status.label()}
            {count
                .map(|c| {
                    view! {
                        "\u{a0}"
                        <span data-testid=format!("stats-{}", status.key())>{c}</span>
                    }
                })}
        </span>
    }
}

/// 「覚えた／復習中／まだ」の帯（漢字・英単語の統計で共通）
#[component]
pub fn ProgressBar(progress: Progress, #[prop(optional)] thin: bool) -> impl IntoView {
    let pct = move |n: usize| {
        if progress.total > 0 {
            format!("{}%", n as f64 / progress.total as f64 * 100.0)
        } else {
            "0%".into()
        }
    };
    view! {
        <div
            class=if thin {
                "flex w-full overflow-hidden rounded-full bg-stone-200 h-2.5"
            } else {
                "flex w-full overflow-hidden rounded-full bg-stone-200 h-3.5"
            }
            role="img"
            aria-label=format!("覚えた {}、復習中 {}、まだ {}", progress.known, progress.review, progress.fresh)
        >
            <div class="bg-emerald-600" style:width=pct(progress.known)></div>
            <div class="bg-amber-500" style:width=pct(progress.review)></div>
        </div>
    }
}

/// ○×の履歴（新しいものを右に、最後の max 個）
#[component]
pub fn HistoryMarks(history: Vec<bool>, #[prop(default = 8)] max: usize) -> impl IntoView {
    let shown: Vec<bool> = history[history.len().saturating_sub(max)..].to_vec();
    let text: String = shown.iter().map(|h| if *h { '○' } else { '×' }).collect();
    view! {
        <span class="font-mono text-sm tracking-tight whitespace-nowrap" aria-label=format!("最近の結果 {text}")>
            {shown
                .into_iter()
                .map(|h| {
                    view! { <span class=if h { "text-emerald-700" } else { "text-red-700" }>{if h { "○" } else { "×" }}</span> }
                })
                .collect_view()}
        </span>
    }
}

/// 統計の1行（字・単語、○×の履歴、正答率）。スマホでも横にはみ出さない
#[component]
pub fn ItemRow<T: HasStat>(
    item: T,
    label: fn(&T) -> AnyView,
    #[prop(optional)] show_status: bool,
) -> impl IntoView {
    let s = item.stat().clone();
    view! {
        <span class="min-w-0 flex-1">{label(&item)}</span>
        {if s.total > 0 {
            view! {
                <span class="flex shrink-0 flex-col items-end gap-0.5">
                    <HistoryMarks history=s.history.clone() />
                    <span class="text-xs text-stone-500">
                        {show_status.then(|| view! { <StatusDot status=s.status />"・" })}
                        {format!("{}（{}/{}）", format_rate(s.rate), s.correct, s.total)}
                    </span>
                </span>
            }
                .into_any()
        } else if show_status {
            view! {
                <span class="shrink-0 text-xs text-stone-500">
                    <StatusDot status=s.status />
                </span>
            }
                .into_any()
        } else {
            ().into_any()
        }}
    }
}

/// 回ごと（英単語は小テストごと）の「覚えた」の帯。押すとその回で出題する
#[component]
pub fn GroupProgress(
    title: String,
    #[prop(into)] sections: Signal<Vec<GroupSection>>,
    /// 行を押したときの説明（例: 押すとその回で出題）
    hint: String,
    #[prop(into)] on_pick: Callback<GroupRow>,
) -> impl IntoView {
    view! {
        <section class=format!("{CARD} space-y-2") data-testid="stats-groups">
            <h2 class="flex items-baseline justify-between font-bold">
                {title} <span class="text-xs font-normal text-stone-500">{hint}</span>
            </h2>
            {move || {
                let secs = sections.get();
                if secs.is_empty() {
                    return view! { <p class="text-stone-500">"範囲に問題がありません"</p> }.into_any();
                }
                secs.into_iter()
                    .map(|s| {
                        view! {
                            {s.title.map(|t| view! { <h3 class="pt-1 text-sm font-bold text-stone-600">{t}</h3> })}
                            <ul>
                                {s
                                    .rows
                                    .into_iter()
                                    .map(|r| {
                                        let p = r.progress;
                                        let r2 = r.clone();
                                        view! {
                                            <li>
                                                <button
                                                    class="flex min-h-11 w-full items-center gap-3 rounded-lg px-1 text-left hover:bg-stone-50"
                                                    on:click=move |_| on_pick.run(r2.clone())
                                                    data-testid="group-row"
                                                >
                                                    <span class="w-24 shrink-0 leading-tight sm:w-36">
                                                        {r.label} {r.sub.map(|s| view! { <span class="block text-xs text-stone-500">{s}</span> })}
                                                    </span>
                                                    <span class="min-w-0 flex-1">
                                                        <ProgressBar progress=p thin=true />
                                                    </span>
                                                    <span class="w-14 shrink-0 text-right text-sm text-stone-600">
                                                        {format!("{}/{}", p.known, p.total)}
                                                    </span>
                                                </button>
                                            </li>
                                        }
                                    })
                                    .collect_view()}
                            </ul>
                        }
                    })
                    .collect_view()
                    .into_any()
            }}
        </section>
    }
}

/// 夜ごとの推移（勉強した夜だけを並べる。日の間隔は使わない）
#[component]
pub fn NightChart(#[prop(into)] nights: Signal<Vec<Night>>, unit: &'static str) -> impl IntoView {
    move || {
        let nights = nights.get();
        let max = nights.iter().map(|n| n.total).max().unwrap_or(0).max(1) as f64;
        let now = now_ms();
        let body = if let Some(last) = nights.last().cloned() {
            let gained = format!(
                "{} {}{}{unit} 覚えた",
                if nights.len() > 1 {
                    "前の夜より"
                } else {
                    "この夜で"
                },
                if last.gained >= 0 { "+" } else { "" },
                last.gained
            );
            view! {
                <div class="flex h-28 items-end gap-2">
                    {nights
                        .iter()
                        .map(|n| {
                            let label = night_label(&n.date, now);
                            view! {
                                <div
                                    class="flex h-full min-w-0 flex-1 flex-col items-center justify-end gap-1"
                                    aria-label=format!("{label} {}{unit}中 {}{unit}正解", n.total, n.correct)
                                    role="img"
                                >
                                    <span class="text-xs text-stone-500">{format!("{}/{}", n.correct, n.total)}</span>
                                    <div
                                        class="flex w-full max-w-12 flex-col justify-end overflow-hidden rounded-t-md bg-red-200"
                                        style:height=format!("{}%", n.total as f64 / max * 100.0)
                                    >
                                        <div
                                            class="bg-emerald-600"
                                            style:height=format!(
                                                "{}%",
                                                if n.total > 0 { n.correct as f64 / n.total as f64 * 100.0 } else { 0.0 },
                                            )
                                        ></div>
                                    </div>
                                    <span class="text-xs text-stone-600">{label.clone()}</span>
                                </div>
                            }
                        })
                        .collect_view()}
                </div>
                <p class="flex flex-wrap items-center gap-x-4 gap-y-1 text-sm">
                    <span class="inline-flex items-center gap-1">
                        <span class="inline-block size-2.5 rounded-full bg-emerald-600"></span>
                        "○"
                    </span>
                    <span class="inline-flex items-center gap-1">
                        <span class="inline-block size-2.5 rounded-full bg-red-200"></span>
                        "×"
                    </span>
                    <span class="text-stone-700" data-testid="stats-gained">
                        {gained}
                    </span>
                </p>
            }
                .into_any()
        } else {
            view! { <p class="text-stone-500">"まだ記録がありません"</p> }.into_any()
        };
        view! {
            <section class=format!("{CARD} space-y-2") data-testid="stats-nights">
                <h2 class="flex items-baseline justify-between font-bold">
                    "夜ごと" <span class="text-xs font-normal text-stone-500">"勉強した夜だけ・夜中の4時までは前の夜"</span>
                </h2>
                {body}
            </section>
        }
    }
}

/// 統計の一番上の要約: 範囲の中で覚えた数と「覚えた／復習中／まだ」の帯
#[component]
pub fn ProgressSummary(
    #[prop(into)] progress: Signal<Progress>,
    unit: &'static str,
    #[prop(into)] answered: Signal<Tally>,
    #[prop(optional, into)] actions: Option<ViewFn>,
) -> impl IntoView {
    view! {
        <section class=format!("{CARD} space-y-2") data-testid="stats-summary">
            {move || {
                let p = progress.get();
                let a = answered.get();
                view! {
                    <p class="text-sm text-stone-500">{format!("範囲 {}{unit}", p.total)}</p>
                    <p class="text-3xl font-bold">
                        {p.known}
                        <span class="text-base font-normal text-stone-600">
                            {format!("{unit} 覚えた")}
                            {(p.total > 0).then(|| format!("（{}）", format_rate(p.known as f64 / p.total as f64)))}
                        </span>
                    </p>
                    <ProgressBar progress=p />
                    <p class="flex flex-wrap gap-x-4 gap-y-1 text-sm">
                        <StatusDot status=ItemStatus::Known count=p.known />
                        <StatusDot status=ItemStatus::Review count=p.review />
                        <StatusDot status=ItemStatus::Fresh count=p.fresh />
                    </p>
                    <p class="text-sm text-stone-500">
                        "これまで " <span data-testid="stats-answered">{a.total}</span> " 回解答・正答率 "
                        <span data-testid="stats-rate">{if a.total > 0 { format_rate(a.rate) } else { "—".into() }}</span>
                    </p>
                }
            }}
            {actions.map(|a| view! { <div class="flex flex-col gap-2 pt-1">{move || a.run()}</div> })}
        </section>
    }
}

/// 苦手（最後が×のものを先に）。まとめでは上の数件だけ、苦手のタブでは全部を選んで出題・練習できる
#[component]
pub fn WeakPanel<T: HasStat>(
    #[prop(into)] items: Signal<Vec<T>>,
    label: fn(&T) -> AnyView,
    /// 何と呼ぶか（漢字・単語）
    noun: &'static str,
    /// まとめに出すときの件数。指定しなければ全部を、選べる形で出す
    #[prop(optional)]
    limit: Option<usize>,
    /// 出題のボタンの言葉（出題・小テスト）
    start_verb: &'static str,
    #[prop(into)] on_start: Callback<Vec<String>>,
    #[prop(into)] on_practice: Callback<Vec<String>>,
    #[prop(optional, into)] on_more: Option<Callback<()>>,
) -> impl IntoView {
    let selectable = limit.is_none();
    let shown = memo(move || {
        items.with(|i| match limit {
            Some(l) => i.iter().take(l).cloned().collect::<Vec<T>>(),
            None => i.clone(),
        })
    });
    let selected = RwSignal::new(Vec::<String>::new());
    let targets = memo(move || {
        if selectable {
            selected.get()
        } else {
            shown.with(|s| s.iter().map(|x| x.stat().id.clone()).collect())
        }
    });
    view! {
        <section class=format!("{CARD} space-y-2") data-testid="stats-weak">
            <h2 class="flex items-baseline justify-between font-bold">
                {format!("苦手な{noun}")}
                <span class="text-xs font-normal text-stone-500">{move || format!("{}件・最後が×を先に", items.with(Vec::len))}</span>
            </h2>
            {move || {
                if items.with(Vec::is_empty) {
                    return view! {
                        <p class="text-stone-500">
                            {format!(
                                "苦手な{noun}はまだありません。{WEAK_MIN_ATTEMPTS}回以上解いて、一度でも間違えた{noun}がここに並びます。",
                            )}
                        </p>
                    }
                        .into_any();
                }
                view! {
                    {selectable
                        .then(|| {
                            view! {
                                <div class="flex flex-wrap gap-2">
                                    <button
                                        class=btn::SMALL
                                        on:click=move |_| selected.set(items.with_untracked(|i| i.iter().map(|s| s.stat().id.clone()).collect()))
                                    >
                                        "全部選ぶ"
                                    </button>
                                    <button class=btn::SMALL on:click=move |_| selected.set(Vec::new())>
                                        "選択を外す"
                                    </button>
                                </div>
                            }
                        })}
                    <ul class="divide-y divide-stone-100" data-testid="weak-list">
                        {shown
                            .get()
                            .into_iter()
                            .map(|s| {
                                let id = s.stat().id.clone();
                                if selectable {
                                    let id2 = id.clone();
                                    view! {
                                        <li>
                                            <label class="flex min-h-12 items-center gap-3 py-1.5">
                                                <input
                                                    type="checkbox"
                                                    class="size-5 shrink-0"
                                                    value=id.clone()
                                                    prop:checked=move || selected.with(|v| v.contains(&id))
                                                    on:change=move |e| {
                                                        let on = event_target_checked(&e);
                                                        selected
                                                            .update(|v| {
                                                                v.retain(|x| *x != id2);
                                                                if on {
                                                                    v.push(id2.clone());
                                                                }
                                                            });
                                                    }
                                                />
                                                <ItemRow item=s label=label />
                                            </label>
                                        </li>
                                    }
                                        .into_any()
                                } else {
                                    view! {
                                        <li>
                                            <div class="flex min-h-12 items-center gap-3 py-1.5">
                                                <ItemRow item=s label=label />
                                            </div>
                                        </li>
                                    }
                                        .into_any()
                                }
                            })
                            .collect_view()}
                    </ul>
                    {move || {
                        let more = items.with(Vec::len).saturating_sub(shown.with(Vec::len));
                        on_more
                            .filter(|_| more > 0)
                            .map(|f| {
                                view! {
                                    <button class="text-sm underline" on:click=move |_| f.run(())>
                                        {format!("ほかの {more} 件も見る")}
                                    </button>
                                }
                            })
                    }}
                    <div class="flex flex-col gap-2 sm:flex-row-reverse sm:justify-start">
                        <button
                            class=btn::PRIMARY
                            disabled=move || targets.with(Vec::is_empty)
                            on:click=move |_| on_start.run(targets.get_untracked())
                        >
                            {move || {
                                if selectable {
                                    format!("選んだ {} 件で{start_verb}", targets.with(Vec::len))
                                } else {
                                    format!("この苦手で{start_verb}")
                                }
                            }}
                        </button>
                        <button
                            class=btn::SECONDARY
                            disabled=move || targets.with(Vec::is_empty)
                            on:click=move |_| on_practice.run(targets.get_untracked())
                        >
                            "練習する"
                        </button>
                    </div>
                }
                    .into_any()
            }}
        </section>
    }
}

/// 1つずつの一覧（範囲のすべて。回・状態・文字で絞り、並べ替える）
#[component]
pub fn ItemBrowser<T: HasStat>(
    #[prop(into)] items: Signal<Vec<T>>,
    label: fn(&T) -> AnyView,
    /// 回（小テスト）で絞るための区切り
    #[prop(into)]
    sections: Signal<Vec<GroupSection>>,
    /// 回の呼び名（回・小テスト）
    group_noun: &'static str,
    matches: fn(&T, &str) -> bool,
    placeholder: &'static str,
) -> impl IntoView {
    const PAGE: usize = 200;
    const SELECT: &str = "min-h-11 rounded-lg border border-stone-300 bg-white px-2 text-base";
    let group = RwSignal::new(String::new());
    let status = RwSignal::new(None::<ItemStatus>);
    let query = RwSignal::new(String::new());
    let sort_key = RwSignal::new(ItemSortKey::Order);
    let reverse = RwSignal::new(false);
    let limit = RwSignal::new(PAGE);

    let shown = memo(move || {
        let g = group.get();
        let ids: Option<std::collections::HashSet<String>> = (!g.is_empty()).then(|| {
            sections.with(|ss| {
                ss.iter()
                    .flat_map(|s| &s.rows)
                    .find(|r| r.key == g)
                    .map(|r| r.ids.iter().cloned().collect())
                    .unwrap_or_default()
            })
        });
        let st = status.get();
        let q = query.get();
        let q = q.trim();
        let filtered: Vec<T> = items.with(|list| {
            list.iter()
                .filter(|s| {
                    ids.as_ref().is_none_or(|ids| ids.contains(&s.stat().id))
                        && st.is_none_or(|st| s.stat().status == st)
                        && matches(s, q)
                })
                .cloned()
                .collect()
        });
        sort_items(&filtered, |x| x.stat(), sort_key.get(), reverse.get())
    });
    let filtered =
        move || !group.get().is_empty() || status.get().is_some() || !query.get().is_empty();
    let sorts = [
        (ItemSortKey::Order, "order", "問題の順"),
        (ItemSortKey::Rate, "rate", "正答率の低い順"),
        (ItemSortKey::Wrong, "wrong", "×の多い順"),
        (ItemSortKey::Total, "total", "解いた回数の多い順"),
    ];

    view! {
        <section class=format!("{CARD} space-y-3") data-testid="stats-items">
            <div class="grid grid-cols-2 gap-2 sm:grid-cols-4">
                <select
                    class=SELECT
                    aria-label=format!("{group_noun}で絞り込む")
                    prop:value=move || group.get()
                    on:change=move |e| group.set(event_target_value(&e))
                >
                    <option value="">{format!("すべての{group_noun}")}</option>
                    {move || {
                        sections
                            .get()
                            .into_iter()
                            .map(|s| {
                                let opts = s
                                    .rows
                                    .iter()
                                    .map(|r| view! { <option value=r.key.clone()>{r.label.clone()}</option> })
                                    .collect_view();
                                match s.title {
                                    Some(t) => view! { <optgroup label=t>{opts}</optgroup> }.into_any(),
                                    None => opts.into_any(),
                                }
                            })
                            .collect_view()
                    }}
                </select>
                <select
                    class=SELECT
                    aria-label="状態で絞り込む"
                    prop:value=move || status.get().map(|s| s.key()).unwrap_or("")
                    on:change=move |e| {
                        let v = event_target_value(&e);
                        status
                            .set(
                                [ItemStatus::Known, ItemStatus::Review, ItemStatus::Fresh].into_iter().find(|s| s.key() == v),
                            )
                    }
                >
                    <option value="">"すべての状態"</option>
                    {[ItemStatus::Known, ItemStatus::Review, ItemStatus::Fresh]
                        .into_iter()
                        .map(|k| view! { <option value=k.key()>{k.label()}</option> })
                        .collect_view()}
                </select>
                <select
                    class=SELECT
                    aria-label="並べ替え"
                    prop:value=move || sorts.iter().find(|s| s.0 == sort_key.get()).map(|s| s.1).unwrap_or("order")
                    on:change=move |e| {
                        let v = event_target_value(&e);
                        if let Some(s) = sorts.iter().find(|s| s.1 == v) {
                            sort_key.set(s.0)
                        }
                    }
                >
                    {sorts.iter().map(|(_, k, l)| view! { <option value=*k>{*l}</option> }).collect_view()}
                </select>
                <label class="flex min-h-11 items-center gap-2 text-sm">
                    <input
                        type="checkbox"
                        class="size-5"
                        prop:checked=move || reverse.get()
                        on:change=move |e| reverse.set(event_target_checked(&e))
                    />
                    "逆の順"
                </label>
            </div>
            <input
                type="search"
                class="min-h-11 w-full rounded-lg border border-stone-300 bg-white px-3"
                placeholder=placeholder
                aria-label=placeholder
                prop:value=move || query.get()
                on:input=move |e| query.set(event_target_value(&e))
            />
            <p class="flex items-center gap-3 text-sm text-stone-500">
                <span data-testid="filter-count">{move || format!("{} / {} 件", shown.with(Vec::len), items.with(Vec::len))}</span>
                {move || {
                    filtered()
                        .then(|| {
                            view! {
                                <button
                                    class="underline"
                                    on:click=move |_| {
                                        group.set(String::new());
                                        status.set(None);
                                        query.set(String::new());
                                    }
                                >
                                    "絞り込みを外す"
                                </button>
                            }
                        })
                }}
            </p>
            <ul class="divide-y divide-stone-100" data-testid="item-list">
                {move || {
                    let list = shown.get();
                    if list.is_empty() {
                        return view! { <li class="py-2 text-stone-500">"条件に合うものがありません"</li> }.into_any();
                    }
                    list.into_iter()
                        .take(limit.get())
                        .map(|s| {
                            view! {
                                <li class="flex min-h-12 items-center gap-3 py-1.5" data-testid="item-row">
                                    <ItemRow item=s label=label show_status=true />
                                </li>
                            }
                        })
                        .collect_view()
                        .into_any()
                }}
            </ul>
            {move || {
                let (n, l) = (shown.with(Vec::len), limit.get());
                (n > l)
                    .then(|| {
                        view! {
                            <button class="text-sm underline" on:click=move |_| limit.update(|x| *x += PAGE)>
                                {format!("続きを見る（あと {} 件）", n - l)}
                            </button>
                        }
                    })
            }}
        </section>
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Summary,
    Weak,
    Items,
}

/// 統計の画面（漢字・英単語で共通、2026-12-08〜）。タブは「まとめ／苦手／1つずつ」。
/// まとめ: 範囲の要約（覚えた／復習中／まだ）・夜ごと・回ごと・苦手の上位。どこからでも出題できる
#[component]
pub fn StatsView<T: HasStat>(
    title: &'static str,
    back: &'static str,
    /// 題の横に出す範囲の印
    #[prop(optional)]
    badge: Option<ViewFn>,
    /// 数え方（問・語）
    unit: &'static str,
    /// 何と呼ぶか（漢字・単語）
    noun: &'static str,
    /// 回の呼び名（回・小テスト・区切り）
    group_noun: &'static str,
    /// 出題のボタンの言葉（出題・小テスト）
    start_verb: &'static str,
    #[prop(into)] progress: Signal<ProgressIds>,
    #[prop(into)] answered: Signal<Tally>,
    #[prop(into)] nights: Signal<Vec<Night>>,
    #[prop(into)] sections: Signal<Vec<GroupSection>>,
    /// 範囲のすべて（問題の順）
    #[prop(into)]
    items: Signal<Vec<T>>,
    /// 苦手（並べ済み）
    #[prop(into)]
    weak: Signal<Vec<T>>,
    label: fn(&T) -> AnyView,
    matches: fn(&T, &str) -> bool,
    placeholder: &'static str,
    #[prop(into)] on_start: Callback<Vec<String>>,
    #[prop(into)] on_review: Callback<()>,
    #[prop(into)] on_practice: Callback<Vec<String>>,
    /// まとめの最後に出すもの（英単語の100語ごと・モードごとなど）
    #[prop(optional)]
    extra: Option<ViewFn>,
) -> impl IntoView {
    let tab = RwSignal::new(Tab::Summary);
    let badge = StoredValue::new(badge);
    let extra = StoredValue::new(extra);
    let pick = Callback::new(move |row: GroupRow| on_start.run(row.ids));
    view! {
        <div class="mx-auto max-w-4xl space-y-4 p-4 pb-16">
            <ScreenHeader title=title.to_string() back=back>
                {badge.with_value(|b| b.as_ref().map(|b| b.run()))}
            </ScreenHeader>
            <TabBar
                tabs=vec![(Tab::Summary, "まとめ"), (Tab::Weak, "苦手"), (Tab::Items, "1つずつ")]
                value=tab
                on_change=move |k| tab.set(k)
            />
            {move || match tab.get() {
                Tab::Summary => {
                    let prog = Signal::derive(move || progress.with(|p| p.progress));
                    view! {
                        <div class="grid gap-4 md:grid-cols-2 md:items-start">
                            <div class="space-y-4">
                                <ProgressSummary
                                    progress=prog
                                    unit=unit
                                    answered=answered
                                    actions=move || {
                                        let p = progress.get();
                                        let fresh = p.progress.fresh;
                                        let review = p.progress.review;
                                        let fresh_ids = p.fresh.clone();
                                        view! {
                                            {(fresh > 0)
                                                .then(|| {
                                                    view! {
                                                        <button
                                                            class=btn::PRIMARY
                                                            on:click=move |_| on_start.run(fresh_ids.clone())
                                                        >
                                                            {format!("まだの {fresh}{unit}で{start_verb}")}
                                                        </button>
                                                    }
                                                })}
                                            {(review > 0)
                                                .then(|| {
                                                    view! {
                                                        <button
                                                            class={if fresh > 0 { btn::SECONDARY } else { btn::PRIMARY }}
                                                            on:click=move |_| on_review.run(())
                                                        >
                                                            {format!("復習中の {review}{unit}を復習")}
                                                        </button>
                                                    }
                                                })}
                                        }
                                    }
                                />
                                <NightChart nights=nights unit=unit />
                            </div>
                            <div class="space-y-4">
                                <GroupProgress
                                    title=format!("{group_noun}ごと")
                                    sections=sections
                                    hint=format!("押すと{start_verb}")
                                    on_pick=pick
                                />
                                <WeakPanel
                                    items=weak
                                    label=label
                                    noun=noun
                                    limit=5
                                    start_verb=start_verb
                                    on_start=on_start
                                    on_practice=on_practice
                                    on_more=move |_| tab.set(Tab::Weak)
                                />
                            </div>
                        </div>
                        {extra.with_value(|e| e.as_ref().map(|e| e.run()))}
                    }
                        .into_any()
                }
                Tab::Weak => {
                    view! {
                        <WeakPanel
                            items=weak
                            label=label
                            noun=noun
                            start_verb=start_verb
                            on_start=on_start
                            on_practice=on_practice
                        />
                    }
                        .into_any()
                }
                Tab::Items => {
                    view! {
                        <ItemBrowser
                            items=items
                            label=label
                            sections=sections
                            group_noun=group_noun
                            matches=matches
                            placeholder=placeholder
                        />
                    }
                        .into_any()
                }
            }}
        </div>
    }
}
