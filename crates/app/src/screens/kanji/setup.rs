//! 出題の設定（仕様書 9.4）

use crate::reactive::{Callback, Rw, Signal, memo};
use std::collections::HashSet;

use kakitori_core::kanji::questions::list_rounds;
use kakitori_core::kanji::range::{compact_range, resolve_range, restore_range};
use kakitori_core::picker::{pick_prioritized, pick_random, priority_ids, resolve_count};
use kakitori_core::random::MathRandom;
use kakitori_core::review::latest_results;
use kakitori_core::types::{Mode, RangeSpec};

use super::range_picker::range_picker;
use super::test_badge;
use crate::components::quiz::count_picker;
use crate::components::{CARD, Header, btn, screen_header, start_bar};
use crate::screens::ui::toggle;
use crate::state::kanji::{history, questions};
use crate::state::launcher::launcher;
use crate::state::settings::{settings, update_settings};
use crate::view::{View, dyn_text, el};

pub fn setup_screen() -> View {
    let q = questions();
    let s = settings();
    // 前回始めたときの範囲から始める（初めてなら、すべての回）。None はまだ変えていない
    let chosen = Rw::new(None::<RangeSpec>);
    let range = memo(move || {
        chosen.get().unwrap_or_else(|| {
            q.list.with(|l| {
                s.with_untracked(|s| {
                    restore_range(l, s.last_range.as_ref(), s.last_known_rounds.as_deref())
                })
            })
        })
    });
    let wanted = Rw::new(s.with_untracked(|s| s.last_count));
    let ids = memo(move || range.with(|r| q.list.with(|l| resolve_range(l, r))));
    let count = memo(move || resolve_count(wanted.get(), ids.with(Vec::len)));

    // 最後の解答が × の問題・まだ解いていない問題を、それぞれ優先できる
    let prioritize_wrong = Rw::new(s.with_untracked(|s| s.prioritize_wrong));
    let prioritize_unanswered = Rw::new(s.with_untracked(|s| s.prioritize_unanswered));
    let latest = memo(move || history().attempts.with(|a| latest_results(a)));
    let priority = memo(move || ids.with(|i| latest.with(|l| priority_ids(i, l))));
    let any_priority = move || prioritize_wrong.get() || prioritize_unanswered.get();

    let start = move || {
        let c = count.get_untracked();
        if c == 0 {
            return;
        }
        let snapshot = range.get_untracked();
        let (pw, pu) = (
            prioritize_wrong.get_untracked(),
            prioritize_unanswered.get_untracked(),
        );
        let known = q.list.with_untracked(|l| list_rounds(l));
        let w = wanted.get_untracked();
        let snap2 = snapshot.clone();
        update_settings(move |s| {
            s.last_range = Some(snap2);
            s.last_known_rounds = Some(known);
            s.last_count = w;
            s.prioritize_wrong = pw;
            s.prioritize_unanswered = pu;
        });
        let ids = ids.get_untracked();
        let picked = if pw || pu {
            let (wrong, unanswered) = priority.get_untracked();
            let mut set: HashSet<String> = HashSet::new();
            if pw {
                set.extend(wrong);
            }
            if pu {
                set.extend(unanswered);
            }
            pick_prioritized(&ids, c, &set, &mut MathRandom)
        } else {
            pick_random(&ids, c, &mut MathRandom)
        };
        launcher().launch(picked, Mode::Normal, Some(snapshot));
    };

    el("div")
        .class("mx-auto max-w-3xl space-y-6 p-4 pb-0")
        .child(screen_header(Header {
            title: "出題の設定".into(),
            back: Some("#/kanji"),
            children: Some(test_badge()),
            ..Default::default()
        }))
        .child(
            el("section")
                .class(CARD)
                .child(el("h2").class("mb-3 text-lg font-bold").text("出題範囲"))
                .child(range_picker(
                    q.list,
                    range,
                    Callback::new(move |r| chosen.set(Some(r))),
                ))
                .child(
                    el("p")
                        .class("mt-4 text-stone-600")
                        .child(dyn_text(move || {
                            format!("範囲: {} ／ ", range.with(compact_range))
                        }))
                        .child(
                            el("strong")
                                .attr("data-testid", "range-count")
                                .dyn_text(move || ids.with(Vec::len).to_string()),
                        )
                        .text(" 問"),
                ),
        )
        .child(
            el("section")
                .class(CARD)
                .child(el("h2").class("mb-3 text-lg font-bold").text("問題数"))
                .child(count_picker(
                    wanted.into(),
                    Signal::derive(move || ids.with(Vec::len)),
                    Callback::new(move |n| wanted.set(n)),
                )),
        )
        .child(
            el("section")
                .class(CARD)
                .child(el("h2").class("mb-3 text-lg font-bold").text("出し方"))
                .child(
                    el("div")
                        .class("space-y-1")
                        .child(toggle(
                            prioritize_wrong.into(),
                            "間違えた問題を優先",
                            Callback::new(move |_| prioritize_wrong.update(|v| *v = !*v)),
                        ))
                        .child(toggle(
                            prioritize_unanswered.into(),
                            "まだ解いていない問題を優先",
                            Callback::new(move |_| prioritize_unanswered.update(|v| *v = !*v)),
                        )),
                )
                .child(
                    el("p")
                        .class("mt-2 text-sm text-stone-500")
                        .attr("data-testid", "priority-count")
                        .dyn_text(move || {
                            let (w, u) = priority.with(|p| (p.0.len(), p.1.len()));
                            format!(
                                "範囲の中で、最後に間違えた問題 {w} 問・まだ解いていない問題 {u} 問。{}",
                                if any_priority() {
                                    "オンにした問題から先に選び、足りない分は残りから選びます。"
                                } else {
                                    "オフのときは範囲の中から均等に選びます。"
                                },
                            )
                        }),
                )
                .child(
                    el("div")
                        .class("mt-4 border-t border-stone-200 pt-3")
                        .child(toggle(
                            Signal::derive(move || s.with(|s| s.grade_each)),
                            "1問ずつ採点する",
                            Callback::new(move |_| update_settings(|s| s.grade_each = !s.grade_each)),
                        ))
                        .child(el("p").class("mt-1 text-sm text-stone-500").dyn_text(move || {
                            if s.with(|s| s.grade_each) {
                                "1問書くたびに「答え合わせ」で正しい漢字を見て、その場で○×を付けます。"
                            } else {
                                "全部書いてから、最後にまとめて採点します。"
                            }
                            .to_string()
                        })),
                ),
        )
        .child(start_bar(
            el("button")
                .class(btn::PRIMARY)
                .dyn_bool_attr("disabled", move || count.get() == 0)
                .on("click", move |_| start())
                .dyn_text(move || format!("{} 問で始める", count.get()))
                .into(),
        ))
        .into()
}
