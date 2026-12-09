//! 出題の設定（仕様書 9.4）

use std::collections::HashSet;

use kakitori_core::kanji::questions::list_rounds;
use kakitori_core::kanji::range::{compact_range, resolve_range, restore_range};
use kakitori_core::picker::{pick_prioritized, pick_random, priority_ids, resolve_count};
use kakitori_core::random::MathRandom;
use kakitori_core::review::latest_results;
use kakitori_core::types::{Mode, RangeSpec};
use leptos::prelude::*;

use super::TestBadge;
use super::range_picker::RangePicker;
use crate::components::quiz::CountPicker;
use crate::components::{CARD, ScreenHeader, StartBar, btn};
use crate::screens::ui::Toggle;
use crate::state::kanji::{history, questions};
use crate::state::launcher::launcher;
use crate::state::settings::{settings, update_settings};

#[component]
pub fn SetupScreen() -> impl IntoView {
    let q = questions();
    let s = settings();
    // 前回始めたときの範囲から始める（初めてなら、すべての回）。None はまだ変えていない
    let chosen = RwSignal::new(None::<RangeSpec>);
    let range = Memo::new(move |_| {
        chosen.get().unwrap_or_else(|| {
            q.list.with(|l| {
                s.with_untracked(|s| {
                    restore_range(l, s.last_range.as_ref(), s.last_known_rounds.as_deref())
                })
            })
        })
    });
    let wanted = RwSignal::new(s.with_untracked(|s| s.last_count));
    let ids = Memo::new(move |_| range.with(|r| q.list.with(|l| resolve_range(l, r))));
    let count = Memo::new(move |_| resolve_count(wanted.get(), ids.with(Vec::len)));

    // 最後の解答が × の問題・まだ解いていない問題を、それぞれ優先できる
    let prioritize_wrong = RwSignal::new(s.with_untracked(|s| s.prioritize_wrong));
    let prioritize_unanswered = RwSignal::new(s.with_untracked(|s| s.prioritize_unanswered));
    let latest = Memo::new(move |_| history().attempts.with(|a| latest_results(a)));
    let priority = Memo::new(move |_| ids.with(|i| latest.with(|l| priority_ids(i, l))));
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

    view! {
        <div class="mx-auto max-w-3xl space-y-6 p-4 pb-0">
            <ScreenHeader title="出題の設定" back="#/kanji">
                <TestBadge />
            </ScreenHeader>
            <section class=CARD>
                <h2 class="mb-3 text-lg font-bold">"出題範囲"</h2>
                <RangePicker questions=q.list range=range on_change=move |r| chosen.set(Some(r)) />
                <p class="mt-4 text-stone-600">
                    {move || format!("範囲: {} ／ ", range.with(compact_range))} <strong data-testid="range-count">{move || ids.with(Vec::len)}</strong>
                    " 問"
                </p>
            </section>
            <section class=CARD>
                <h2 class="mb-3 text-lg font-bold">"問題数"</h2>
                <CountPicker value=wanted max=Signal::derive(move || ids.with(Vec::len)) on_change=move |n| wanted.set(n) />
            </section>
            <section class=CARD>
                <h2 class="mb-3 text-lg font-bold">"出し方"</h2>
                <div class="space-y-1">
                    <Toggle on=prioritize_wrong label="間違えた問題を優先" on_flip=move |_| prioritize_wrong.update(|v| *v = !*v) />
                    <Toggle
                        on=prioritize_unanswered
                        label="まだ解いていない問題を優先"
                        on_flip=move |_| prioritize_unanswered.update(|v| *v = !*v)
                    />
                </div>
                <p class="mt-2 text-sm text-stone-500" data-testid="priority-count">
                    {move || {
                        let (w, u) = priority.with(|p| (p.0.len(), p.1.len()));
                        format!(
                            "範囲の中で、最後に間違えた問題 {w} 問・まだ解いていない問題 {u} 問。{}",
                            if any_priority() {
                                "オンにした問題から先に選び、足りない分は残りから選びます。"
                            } else {
                                "オフのときは範囲の中から均等に選びます。"
                            },
                        )
                    }}
                </p>
                <div class="mt-4 border-t border-stone-200 pt-3">
                    <Toggle
                        on=Signal::derive(move || s.with(|s| s.grade_each))
                        label="1問ずつ採点する"
                        on_flip=move |_| update_settings(|s| s.grade_each = !s.grade_each)
                    />
                    <p class="mt-1 text-sm text-stone-500">
                        {move || {
                            if s.with(|s| s.grade_each) {
                                "1問書くたびに「答え合わせ」で正しい漢字を見て、その場で○×を付けます。"
                            } else {
                                "全部書いてから、最後にまとめて採点します。"
                            }
                        }}
                    </p>
                </div>
            </section>
            <StartBar>
                <button class=btn::PRIMARY disabled=move || count.get() == 0 on:click=move |_| start()>
                    {move || format!("{} 問で始める", count.get())}
                </button>
            </StartBar>
        </div>
    }
}
