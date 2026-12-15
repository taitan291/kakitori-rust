//! 統計の部品（漢字・英単語で共通。前の版の components/stats/*）

use std::rc::Rc;

use crate::reactive::{Callback, Rw, Signal, memo};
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

use super::{CARD, Header, btn, screen_header, tab_bar};
use crate::view::{El, View, dyn_view, el, event_target_checked, event_target_value, many};

/// 統計の1行に出せるもの（漢字1字・英単語1語）
pub trait HasStat: Clone + PartialEq + 'static {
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

pub fn status_dot(status: ItemStatus, count: Option<usize>) -> El {
    el("span")
        .class("inline-flex items-center gap-1 whitespace-nowrap")
        .child(el("span").class(&format!(
            "inline-block size-2.5 rounded-full {}",
            status_color(status)
        )))
        .text(status.label())
        .child(count.map(|c| {
            many([
                "\u{a0}".into(),
                el("span")
                    .attr("data-testid", &format!("stats-{}", status.key()))
                    .text(&c.to_string())
                    .into(),
            ])
        }))
}

/// 「覚えた／復習中／まだ」の帯（漢字・英単語の統計で共通）
pub fn progress_bar(progress: Progress, thin: bool) -> El {
    let pct = move |n: usize| {
        if progress.total > 0 {
            format!("{}%", n as f64 / progress.total as f64 * 100.0)
        } else {
            "0%".into()
        }
    };
    el("div")
        .class(if thin {
            "flex w-full overflow-hidden rounded-full bg-stone-200 h-2.5"
        } else {
            "flex w-full overflow-hidden rounded-full bg-stone-200 h-3.5"
        })
        .attr("role", "img")
        .attr(
            "aria-label",
            &format!(
                "覚えた {}、復習中 {}、まだ {}",
                progress.known, progress.review, progress.fresh
            ),
        )
        .child(
            el("div")
                .class("bg-emerald-600")
                .style("width", &pct(progress.known)),
        )
        .child(
            el("div")
                .class("bg-amber-500")
                .style("width", &pct(progress.review)),
        )
}

/// ○×の履歴（新しいものを右に、最後の 8 個）
pub fn history_marks(history: &[bool]) -> El {
    let shown = &history[history.len().saturating_sub(8)..];
    let text: String = shown.iter().map(|h| if *h { '○' } else { '×' }).collect();
    el("span")
        .class("font-mono text-sm tracking-tight whitespace-nowrap")
        .attr("aria-label", &format!("最近の結果 {text}"))
        .children(
            shown
                .iter()
                .map(|h| {
                    el("span")
                        .class(if *h {
                            "text-emerald-700"
                        } else {
                            "text-red-700"
                        })
                        .text(if *h { "○" } else { "×" })
                        .into()
                })
                .collect(),
        )
}

/// 統計の1行（字・単語、○×の履歴、正答率）。スマホでも横にはみ出さない
pub fn item_row<T: HasStat>(item: &T, label: fn(&T) -> View, show_status: bool) -> View {
    let s = item.stat();
    many([
        el("span").class("min-w-0 flex-1").child(label(item)).into(),
        if s.total > 0 {
            el("span")
                .class("flex shrink-0 flex-col items-end gap-0.5")
                .child(history_marks(&s.history))
                .child(
                    el("span")
                        .class("text-xs text-stone-500")
                        .child(
                            show_status
                                .then(|| many([status_dot(s.status, None).into(), "・".into()])),
                        )
                        .text(&format!(
                            "{}（{}/{}）",
                            format_rate(s.rate),
                            s.correct,
                            s.total
                        )),
                )
                .into()
        } else if show_status {
            el("span")
                .class("shrink-0 text-xs text-stone-500")
                .child(status_dot(s.status, None))
                .into()
        } else {
            View::None
        },
    ])
}

/// 回ごと（英単語は小テストごと）の「覚えた」の帯。押すとその回で出題する
pub fn group_progress(
    title: String,
    sections: Signal<Vec<GroupSection>>,
    // 行を押したときの説明（例: 押すとその回で出題）
    hint: String,
    on_pick: Callback<GroupRow>,
) -> View {
    el("section")
        .class(&format!("{CARD} space-y-2"))
        .attr("data-testid", "stats-groups")
        .child(
            el("h2")
                .class("flex items-baseline justify-between font-bold")
                .text(&title)
                .child(el("span").class("text-xs font-normal text-stone-500").text(&hint)),
        )
        .dyn_view(move || {
            let secs = sections.get();
            if secs.is_empty() {
                return el("p").class("text-stone-500").text("範囲に問題がありません").into();
            }
            many(secs.into_iter().map(|s| {
                many([
                    s.title
                        .map(|t| el("h3").class("pt-1 text-sm font-bold text-stone-600").text(&t))
                        .into(),
                    el("ul")
                        .children(
                            s.rows
                                .into_iter()
                                .map(|r| {
                                    let p = r.progress;
                                    let r2 = r.clone();
                                    let cb = on_pick.clone();
                                    el("li")
                                        .child(
                                            el("button")
                                                .class("flex min-h-11 w-full items-center gap-3 rounded-lg px-1 text-left hover:bg-stone-50")
                                                .on("click", move |_| cb.run(r2.clone()))
                                                .attr("data-testid", "group-row")
                                                .child(
                                                    el("span")
                                                        .class("w-24 shrink-0 leading-tight sm:w-36")
                                                        .text(&r.label)
                                                        .child(r.sub.map(|s| {
                                                            el("span").class("block text-xs text-stone-500").text(&s)
                                                        })),
                                                )
                                                .child(el("span").class("min-w-0 flex-1").child(progress_bar(p, true)))
                                                .child(
                                                    el("span")
                                                        .class("w-14 shrink-0 text-right text-sm text-stone-600")
                                                        .text(&format!("{}/{}", p.known, p.total)),
                                                ),
                                        )
                                        .into()
                                })
                                .collect(),
                        )
                        .into(),
                ])
            }))
        })
        .into()
}

/// 夜ごとの推移（勉強した夜だけを並べる。日の間隔は使わない）
pub fn night_chart(nights: Signal<Vec<Night>>, unit: &'static str) -> View {
    dyn_view(move || {
        let nights = nights.get();
        let max = nights.iter().map(|n| n.total).max().unwrap_or(0).max(1) as f64;
        let now = now_ms();
        let body: View = if let Some(last) = nights.last().cloned() {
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
            many([
                el("div")
                    .class("flex h-28 items-end gap-2")
                    .children(
                        nights
                            .iter()
                            .map(|n| {
                                let label = night_label(&n.date, now);
                                el("div")
                                    .class("flex h-full min-w-0 flex-1 flex-col items-center justify-end gap-1")
                                    .attr(
                                        "aria-label",
                                        &format!("{label} {}{unit}中 {}{unit}正解", n.total, n.correct),
                                    )
                                    .attr("role", "img")
                                    .child(
                                        el("span")
                                            .class("text-xs text-stone-500")
                                            .text(&format!("{}/{}", n.correct, n.total)),
                                    )
                                    .child(
                                        el("div")
                                            .class("flex w-full max-w-12 flex-col justify-end overflow-hidden rounded-t-md bg-red-200")
                                            .style("height", &format!("{}%", n.total as f64 / max * 100.0))
                                            .child(el("div").class("bg-emerald-600").style(
                                                "height",
                                                &format!(
                                                    "{}%",
                                                    if n.total > 0 {
                                                        n.correct as f64 / n.total as f64 * 100.0
                                                    } else {
                                                        0.0
                                                    },
                                                ),
                                            )),
                                    )
                                    .child(el("span").class("text-xs text-stone-600").text(&label))
                                    .into()
                            })
                            .collect(),
                    )
                    .into(),
                el("p")
                    .class("flex flex-wrap items-center gap-x-4 gap-y-1 text-sm")
                    .child(
                        el("span")
                            .class("inline-flex items-center gap-1")
                            .child(el("span").class("inline-block size-2.5 rounded-full bg-emerald-600"))
                            .text("○"),
                    )
                    .child(
                        el("span")
                            .class("inline-flex items-center gap-1")
                            .child(el("span").class("inline-block size-2.5 rounded-full bg-red-200"))
                            .text("×"),
                    )
                    .child(
                        el("span")
                            .class("text-stone-700")
                            .attr("data-testid", "stats-gained")
                            .text(&gained),
                    )
                    .into(),
            ])
        } else {
            el("p")
                .class("text-stone-500")
                .text("まだ記録がありません")
                .into()
        };
        el("section")
            .class(&format!("{CARD} space-y-2"))
            .attr("data-testid", "stats-nights")
            .child(
                el("h2")
                    .class("flex items-baseline justify-between font-bold")
                    .text("夜ごと")
                    .child(
                        el("span")
                            .class("text-xs font-normal text-stone-500")
                            .text("勉強した夜だけ・夜中の4時までは前の夜"),
                    ),
            )
            .child(body)
            .into()
    })
}

/// 統計の一番上の要約: 範囲の中で覚えた数と「覚えた／復習中／まだ」の帯
pub fn progress_summary(
    progress: Signal<Progress>,
    unit: &'static str,
    answered: Signal<Tally>,
    actions: Option<Rc<dyn Fn() -> View>>,
) -> View {
    el("section")
        .class(&format!("{CARD} space-y-2"))
        .attr("data-testid", "stats-summary")
        .dyn_view(move || {
            let p = progress.get();
            let a = answered.get();
            many([
                el("p")
                    .class("text-sm text-stone-500")
                    .text(&format!("範囲 {}{unit}", p.total))
                    .into(),
                el("p")
                    .class("text-3xl font-bold")
                    .text(&p.known.to_string())
                    .child(
                        el("span")
                            .class("text-base font-normal text-stone-600")
                            .text(&format!("{unit} 覚えた"))
                            .child((p.total > 0).then(|| {
                                format!("（{}）", format_rate(p.known as f64 / p.total as f64))
                            })),
                    )
                    .into(),
                progress_bar(p, false).into(),
                el("p")
                    .class("flex flex-wrap gap-x-4 gap-y-1 text-sm")
                    .child(status_dot(ItemStatus::Known, Some(p.known)))
                    .child(status_dot(ItemStatus::Review, Some(p.review)))
                    .child(status_dot(ItemStatus::Fresh, Some(p.fresh)))
                    .into(),
                el("p")
                    .class("text-sm text-stone-500")
                    .text("これまで ")
                    .child(
                        el("span")
                            .attr("data-testid", "stats-answered")
                            .text(&a.total.to_string()),
                    )
                    .text(" 回解答・正答率 ")
                    .child(
                        el("span")
                            .attr("data-testid", "stats-rate")
                            .text(&if a.total > 0 {
                                format_rate(a.rate)
                            } else {
                                "—".into()
                            }),
                    )
                    .into(),
            ])
        })
        .child(actions.map(|a| {
            el("div")
                .class("flex flex-col gap-2 pt-1")
                .dyn_view(move || a())
        }))
        .into()
}

/// 苦手の一覧の設定
pub struct WeakPanel<T: HasStat> {
    pub items: Signal<Vec<T>>,
    pub label: fn(&T) -> View,
    /// 何と呼ぶか（漢字・単語）
    pub noun: &'static str,
    /// まとめに出すときの件数。指定しなければ全部を、選べる形で出す
    pub limit: Option<usize>,
    /// 出題のボタンの言葉（出題・小テスト）
    pub start_verb: &'static str,
    pub on_start: Callback<Vec<String>>,
    pub on_practice: Callback<Vec<String>>,
    pub on_more: Option<Callback<()>>,
}

/// 苦手（最後が×のものを先に）。まとめでは上の数件だけ、苦手のタブでは全部を選んで出題・練習できる
pub fn weak_panel<T: HasStat>(p: WeakPanel<T>) -> View {
    let WeakPanel {
        items,
        label,
        noun,
        limit,
        start_verb,
        on_start,
        on_practice,
        on_more,
    } = p;
    let selectable = limit.is_none();
    let i1 = items.clone();
    let shown = memo(move || {
        i1.with(|i| match limit {
            Some(l) => i.iter().take(l).cloned().collect::<Vec<T>>(),
            None => i.clone(),
        })
    });
    let selected = Rw::new(Vec::<String>::new());
    let targets = memo(move || {
        if selectable {
            selected.get()
        } else {
            shown.with(|s| s.iter().map(|x| x.stat().id.clone()).collect())
        }
    });
    let i2 = items.clone();
    el("section")
        .class(&format!("{CARD} space-y-2"))
        .attr("data-testid", "stats-weak")
        .child(
            el("h2")
                .class("flex items-baseline justify-between font-bold")
                .text(&format!("苦手な{noun}"))
                .child(
                    el("span")
                        .class("text-xs font-normal text-stone-500")
                        .dyn_text(move || format!("{}件・最後が×を先に", i2.with(Vec::len))),
                ),
        )
        .dyn_view(move || {
            if items.with(Vec::is_empty) {
                return el("p")
                    .class("text-stone-500")
                    .text(&format!(
                        "苦手な{noun}はまだありません。{WEAK_MIN_ATTEMPTS}回以上解いて、一度でも間違えた{noun}がここに並びます。",
                    ))
                    .into();
            }
            let (i3, i4) = (items.clone(), items.clone());
            let (on_start, on_practice, on_more) = (on_start.clone(), on_practice.clone(), on_more.clone());
            many([
                selectable
                    .then(|| {
                        el("div")
                            .class("flex flex-wrap gap-2")
                            .child(
                                el("button")
                                    .class(btn::SMALL)
                                    .on("click", move |_| {
                                        selected.set(i3.with_untracked(|i| {
                                            i.iter().map(|s| s.stat().id.clone()).collect()
                                        }))
                                    })
                                    .text("全部選ぶ"),
                            )
                            .child(
                                el("button")
                                    .class(btn::SMALL)
                                    .on("click", move |_| selected.set(Vec::new()))
                                    .text("選択を外す"),
                            )
                    })
                    .into(),
                el("ul")
                    .class("divide-y divide-stone-100")
                    .attr("data-testid", "weak-list")
                    .children(
                        shown
                            .get()
                            .into_iter()
                            .map(|s| {
                                let id = s.stat().id.clone();
                                if selectable {
                                    let id2 = id.clone();
                                    el("li")
                                        .child(
                                            el("label")
                                                .class("flex min-h-12 items-center gap-3 py-1.5")
                                                .child(
                                                    el("input")
                                                        .attr("type", "checkbox")
                                                        .class("size-5 shrink-0")
                                                        .attr("value", &id)
                                                        .dyn_prop_bool("checked", move || {
                                                            selected.with(|v| v.contains(&id))
                                                        })
                                                        .on("change", move |e| {
                                                            let on = event_target_checked(&e);
                                                            selected.update(|v| {
                                                                v.retain(|x| *x != id2);
                                                                if on {
                                                                    v.push(id2.clone());
                                                                }
                                                            });
                                                        }),
                                                )
                                                .child(item_row(&s, label, false)),
                                        )
                                        .into()
                                } else {
                                    el("li")
                                        .child(
                                            el("div")
                                                .class("flex min-h-12 items-center gap-3 py-1.5")
                                                .child(item_row(&s, label, false)),
                                        )
                                        .into()
                                }
                            })
                            .collect(),
                    )
                    .into(),
                dyn_view(move || {
                    let more = i4.with(Vec::len).saturating_sub(shown.with(Vec::len));
                    on_more
                        .clone()
                        .filter(|_| more > 0)
                        .map(|f| {
                            el("button")
                                .class("text-sm underline")
                                .on("click", move |_| f.run(()))
                                .text(&format!("ほかの {more} 件も見る"))
                        })
                        .into()
                }),
                el("div")
                    .class("flex flex-col gap-2 sm:flex-row-reverse sm:justify-start")
                    .child(
                        el("button")
                            .class(btn::PRIMARY)
                            .dyn_bool_attr("disabled", move || targets.with(Vec::is_empty))
                            .on("click", move |_| on_start.run(targets.get_untracked()))
                            .dyn_text(move || {
                                if selectable {
                                    format!("選んだ {} 件で{start_verb}", targets.with(Vec::len))
                                } else {
                                    format!("この苦手で{start_verb}")
                                }
                            }),
                    )
                    .child(
                        el("button")
                            .class(btn::SECONDARY)
                            .dyn_bool_attr("disabled", move || targets.with(Vec::is_empty))
                            .on("click", move |_| on_practice.run(targets.get_untracked()))
                            .text("練習する"),
                    )
                    .into(),
            ])
        })
        .into()
}

/// 1つずつの一覧（範囲のすべて。回・状態・文字で絞り、並べ替える）
pub fn item_browser<T: HasStat>(
    items: Signal<Vec<T>>,
    label: fn(&T) -> View,
    // 回（小テスト）で絞るための区切り
    sections: Signal<Vec<GroupSection>>,
    // 回の呼び名（回・小テスト）
    group_noun: &'static str,
    matches: fn(&T, &str) -> bool,
    placeholder: &'static str,
) -> View {
    const PAGE: usize = 200;
    const SELECT: &str = "min-h-11 rounded-lg border border-stone-300 bg-white px-2 text-base";
    let group = Rw::new(String::new());
    let status = Rw::new(None::<ItemStatus>);
    let query = Rw::new(String::new());
    let sort_key = Rw::new(ItemSortKey::Order);
    let reverse = Rw::new(false);
    let limit = Rw::new(PAGE);

    let (s1, i1) = (sections.clone(), items.clone());
    let shown = memo(move || {
        let g = group.get();
        let ids: Option<std::collections::HashSet<String>> = (!g.is_empty()).then(|| {
            s1.with(|ss| {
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
        let filtered: Vec<T> = i1.with(|list| {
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
    let statuses = [ItemStatus::Known, ItemStatus::Review, ItemStatus::Fresh];

    el("section")
        .class(&format!("{CARD} space-y-3"))
        .attr("data-testid", "stats-items")
        .child(
            el("div")
                .class("grid grid-cols-2 gap-2 sm:grid-cols-4")
                .child(
                    el("select")
                        .class(SELECT)
                        .attr("aria-label", &format!("{group_noun}で絞り込む"))
                        .on("change", move |e| group.set(event_target_value(&e)))
                        .child(
                            el("option")
                                .attr("value", "")
                                .text(&format!("すべての{group_noun}")),
                        )
                        .dyn_view(move || {
                            many(sections.get().into_iter().map(|s| {
                                let opts = many(s.rows.iter().map(|r| {
                                    el("option").attr("value", &r.key).text(&r.label).into()
                                }));
                                match s.title {
                                    Some(t) => el("optgroup").attr("label", &t).child(opts).into(),
                                    None => opts,
                                }
                            }))
                        })
                        .dyn_prop_str("value", move || group.get()),
                )
                .child(
                    el("select")
                        .class(SELECT)
                        .attr("aria-label", "状態で絞り込む")
                        .on("change", move |e| {
                            let v = event_target_value(&e);
                            status.set(statuses.into_iter().find(|s| s.key() == v))
                        })
                        .child(el("option").attr("value", "").text("すべての状態"))
                        .children(
                            statuses
                                .into_iter()
                                .map(|k| el("option").attr("value", k.key()).text(k.label()).into())
                                .collect(),
                        )
                        .dyn_prop_str("value", move || {
                            status.get().map(|s| s.key()).unwrap_or("").to_string()
                        }),
                )
                .child(
                    el("select")
                        .class(SELECT)
                        .attr("aria-label", "並べ替え")
                        .on("change", move |e| {
                            let v = event_target_value(&e);
                            if let Some(s) = sorts.iter().find(|s| s.1 == v) {
                                sort_key.set(s.0)
                            }
                        })
                        .children(
                            sorts
                                .iter()
                                .map(|(_, k, l)| el("option").attr("value", k).text(l).into())
                                .collect(),
                        )
                        .dyn_prop_str("value", move || {
                            sorts
                                .iter()
                                .find(|s| s.0 == sort_key.get())
                                .map(|s| s.1)
                                .unwrap_or("order")
                                .to_string()
                        }),
                )
                .child(
                    el("label")
                        .class("flex min-h-11 items-center gap-2 text-sm")
                        .child(
                            el("input")
                                .attr("type", "checkbox")
                                .class("size-5")
                                .dyn_prop_bool("checked", move || reverse.get())
                                .on("change", move |e| reverse.set(event_target_checked(&e))),
                        )
                        .text("逆の順"),
                ),
        )
        .child(
            el("input")
                .attr("type", "search")
                .class("min-h-11 w-full rounded-lg border border-stone-300 bg-white px-3")
                .attr("placeholder", placeholder)
                .attr("aria-label", placeholder)
                .dyn_prop_str("value", move || query.get())
                .on("input", move |e| query.set(event_target_value(&e))),
        )
        .child(
            el("p")
                .class("flex items-center gap-3 text-sm text-stone-500")
                .child(
                    el("span")
                        .attr("data-testid", "filter-count")
                        .dyn_text(move || {
                            format!("{} / {} 件", shown.with(Vec::len), items.with(Vec::len))
                        }),
                )
                .dyn_view(move || {
                    filtered()
                        .then(|| {
                            el("button")
                                .class("underline")
                                .on("click", move |_| {
                                    group.set(String::new());
                                    status.set(None);
                                    query.set(String::new());
                                })
                                .text("絞り込みを外す")
                        })
                        .into()
                }),
        )
        .child(
            el("ul")
                .class("divide-y divide-stone-100")
                .attr("data-testid", "item-list")
                .dyn_view(move || {
                    let list = shown.get();
                    if list.is_empty() {
                        return el("li")
                            .class("py-2 text-stone-500")
                            .text("条件に合うものがありません")
                            .into();
                    }
                    many(list.into_iter().take(limit.get()).map(|s| {
                        el("li")
                            .class("flex min-h-12 items-center gap-3 py-1.5")
                            .attr("data-testid", "item-row")
                            .child(item_row(&s, label, true))
                            .into()
                    }))
                }),
        )
        .dyn_view(move || {
            let (n, l) = (shown.with(Vec::len), limit.get());
            (n > l)
                .then(|| {
                    el("button")
                        .class("text-sm underline")
                        .on("click", move |_| limit.update(|x| *x += PAGE))
                        .text(&format!("続きを見る（あと {} 件）", n - l))
                })
                .into()
        })
        .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Summary,
    Weak,
    Items,
}

/// 統計の画面の設定
pub struct StatsView<T: HasStat> {
    pub title: &'static str,
    pub back: &'static str,
    /// 題の横に出す範囲の印
    pub badge: Option<View>,
    /// 数え方（問・語）
    pub unit: &'static str,
    /// 何と呼ぶか（漢字・単語）
    pub noun: &'static str,
    /// 回の呼び名（回・小テスト・区切り）
    pub group_noun: &'static str,
    /// 出題のボタンの言葉（出題・小テスト）
    pub start_verb: &'static str,
    pub progress: Signal<ProgressIds>,
    pub answered: Signal<Tally>,
    pub nights: Signal<Vec<Night>>,
    pub sections: Signal<Vec<GroupSection>>,
    /// 範囲のすべて（問題の順）
    pub items: Signal<Vec<T>>,
    /// 苦手（並べ済み）
    pub weak: Signal<Vec<T>>,
    pub label: fn(&T) -> View,
    pub matches: fn(&T, &str) -> bool,
    pub placeholder: &'static str,
    pub on_start: Callback<Vec<String>>,
    pub on_review: Callback<()>,
    pub on_practice: Callback<Vec<String>>,
    /// まとめの最後に出すもの（英単語の100語ごと・モードごとなど）
    pub extra: Option<Rc<dyn Fn() -> View>>,
}

/// 統計の画面（漢字・英単語で共通、2026-12-08〜）。タブは「まとめ／苦手／1つずつ」。
/// まとめ: 範囲の要約（覚えた／復習中／まだ）・夜ごと・回ごと・苦手の上位。どこからでも出題できる
pub fn stats_view<T: HasStat>(p: StatsView<T>) -> View {
    let StatsView {
        title,
        back,
        badge,
        unit,
        noun,
        group_noun,
        start_verb,
        progress,
        answered,
        nights,
        sections,
        items,
        weak,
        label,
        matches,
        placeholder,
        on_start,
        on_review,
        on_practice,
        extra,
    } = p;
    let tab = Rw::new(Tab::Summary);
    let os = on_start.clone();
    let pick = Callback::new(move |row: GroupRow| os.run(row.ids));
    el("div")
        .class("mx-auto max-w-4xl space-y-4 p-4 pb-16")
        .child(screen_header(Header {
            title: title.into(),
            back: Some(back),
            children: badge,
            ..Default::default()
        }))
        .child(tab_bar(
            vec![
                (Tab::Summary, "まとめ"),
                (Tab::Weak, "苦手"),
                (Tab::Items, "1つずつ"),
            ],
            tab.into(),
            Callback::new(move |k| tab.set(k)),
        ))
        .dyn_view(move || match tab.get() {
            Tab::Summary => {
                let p1 = progress.clone();
                let prog = Signal::derive(move || p1.with(|p| p.progress));
                let (p2, os, orv) = (progress.clone(), on_start.clone(), on_review.clone());
                let actions: Rc<dyn Fn() -> View> = Rc::new(move || {
                    let p = p2.get();
                    let fresh = p.progress.fresh;
                    let review = p.progress.review;
                    let fresh_ids = p.fresh.clone();
                    let (os, orv) = (os.clone(), orv.clone());
                    many([
                        (fresh > 0)
                            .then(|| {
                                el("button")
                                    .class(btn::PRIMARY)
                                    .on("click", move |_| os.run(fresh_ids.clone()))
                                    .text(&format!("まだの {fresh}{unit}で{start_verb}"))
                            })
                            .into(),
                        (review > 0)
                            .then(|| {
                                el("button")
                                    .class(if fresh > 0 {
                                        btn::SECONDARY
                                    } else {
                                        btn::PRIMARY
                                    })
                                    .on("click", move |_| orv.run(()))
                                    .text(&format!("復習中の {review}{unit}を復習"))
                            })
                            .into(),
                    ])
                });
                many([
                    el("div")
                        .class("grid gap-4 md:grid-cols-2 md:items-start")
                        .child(
                            el("div")
                                .class("space-y-4")
                                .child(progress_summary(
                                    prog,
                                    unit,
                                    answered.clone(),
                                    Some(actions),
                                ))
                                .child(night_chart(nights.clone(), unit)),
                        )
                        .child(
                            el("div")
                                .class("space-y-4")
                                .child(group_progress(
                                    format!("{group_noun}ごと"),
                                    sections.clone(),
                                    format!("押すと{start_verb}"),
                                    pick.clone(),
                                ))
                                .child(weak_panel(WeakPanel {
                                    items: weak.clone(),
                                    label,
                                    noun,
                                    limit: Some(5),
                                    start_verb,
                                    on_start: on_start.clone(),
                                    on_practice: on_practice.clone(),
                                    on_more: Some(Callback::new(move |_| tab.set(Tab::Weak))),
                                })),
                        )
                        .into(),
                    extra.as_ref().map(|e| e()).into(),
                ])
            }
            Tab::Weak => weak_panel(WeakPanel {
                items: weak.clone(),
                label,
                noun,
                limit: None,
                start_verb,
                on_start: on_start.clone(),
                on_practice: on_practice.clone(),
                on_more: None,
            }),
            Tab::Items => item_browser(
                items.clone(),
                label,
                sections.clone(),
                group_noun,
                matches,
                placeholder,
            ),
        })
        .into()
}
