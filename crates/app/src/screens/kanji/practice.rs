//! 練習。例文と正しい漢字を見ながら書く。漢字は隠したり出したりできる。
//! 対象は復習リスト・間違えたことがある全部・すべての問題から選ぶ。
//! 採点も記録もしないので、復習リストや統計は変わらない。手書きも保存しない。
//! 結果画面・復習画面から来たとき（練習の予定がある）は、予定の問題だけを練習し、最後にその回を始める。

use std::collections::{HashMap, HashSet};

use kakitori_core::ink::{ERASER_WIDTH, Op, Tool, clear_all, redo_step, undo_step};
use kakitori_core::kanji::practice::{PracticeSource, practice_questions};
use kakitori_core::kanji::range::{all_rounds_range, compact_range, resolve_range};
use kakitori_core::random::{MathRandom, shuffle};
use kakitori_core::types::{Question, RangeSpec};
use leptos::prelude::*;

use super::range_picker::RangePicker;
use super::{FuruText, TestBadge};
use crate::components::quiz::{AnswerLayout, MainButton, QuizNav, QuizTop, ToolBar};
use crate::components::{ScreenHeader, btn};
use crate::dom::{InkShortcut, ink_shortcut, on_window_keydown, should_ignore_key};
use crate::handwriting::HandwritingCanvas;
use crate::state::kanji::{PlanKind, history, practice_plan, questions};
use crate::state::launcher::launcher;
use crate::state::router::{Route, go};
use crate::state::settings::settings;

struct PlanText {
    note: &'static str,
    finish: &'static str,
    short: &'static str,
}

fn plan_text(k: PlanKind) -> PlanText {
    match k {
        PlanKind::Review => PlanText {
            note: "これから復習する問題を練習してから、復習を始めます",
            finish: "練習を終えて復習を始める",
            short: "復習へ",
        },
        PlanKind::Retry => PlanText {
            note: "この回で間違えた問題を練習してから、もう一度解きます",
            finish: "練習を終えてもう一度解く",
            short: "もう一度",
        },
        PlanKind::Weak => PlanText {
            note: "苦手な漢字を練習してから、その漢字で出題します",
            finish: "練習を終えて出題する",
            short: "出題へ",
        },
    }
}

#[component]
pub fn PracticeScreen() -> impl IntoView {
    let q = questions();
    let h = history();
    let source = RwSignal::new(PracticeSource::Review);
    let shuffled = RwSignal::new(false);
    let seed = RwSignal::new(0u32);
    let hidden = RwSignal::new(false);
    let index = RwSignal::new(0usize);
    let tool = RwSignal::new(Tool::Pen);
    // 問題ごとの手書きとやり直しの列（この画面の中だけ）
    let inks = RwSignal::new(HashMap::<String, Vec<Op>>::new());
    let redos = RwSignal::new(HashMap::<String, Vec<Op>>::new());

    let by_question = Memo::new(move |_| q.list.with(|l| h.stats(l, None).by_question));
    let list_of = move |s: PracticeSource| {
        Memo::new(move |_| {
            q.list.with(|l| {
                h.review
                    .with(|r| by_question.with(|st| practice_questions(l, r, st, s)))
            })
        })
    };
    let review_list = list_of(PracticeSource::Review);
    let missed_list = list_of(PracticeSource::Missed);
    let all_list = list_of(PracticeSource::All);

    // 結果画面から来たときの予定（画面を開いたときのものを使い、離れたら消す）
    let plan = practice_plan().get_untracked();
    on_cleanup(|| practice_plan().set(None));
    let plan_kind = plan.as_ref().map(|p| p.kind);
    let plan_list: Option<Vec<Question>> = plan.as_ref().map(|p| {
        p.question_ids
            .iter()
            .filter_map(|id| q.get_untracked(id))
            .collect()
    });
    let plan = StoredValue::new(plan);
    let finish_and_retry = move || {
        if let Some(p) = plan.get_value() {
            launcher().launch(p.retry.question_ids, p.retry.mode, p.retry.range);
        }
    };

    // 範囲。None は「すべての回」（対象を切り替えたら戻す）
    let chosen = RwSignal::new(None::<RangeSpec>);
    let range_open = RwSignal::new(false);
    let source_list = Memo::new(move |_| match source.get() {
        PracticeSource::Review => review_list.get(),
        PracticeSource::Missed => missed_list.get(),
        PracticeSource::All => all_list.get(),
    });
    let range = Memo::new(move |_| {
        chosen
            .get()
            .unwrap_or_else(|| source_list.with(|l| all_rounds_range(l)))
    });
    let list = Memo::new(move |_| {
        if let Some(p) = &plan_list {
            return p.clone();
        }
        let ids: HashSet<String> = source_list
            .with(|l| range.with(|r| resolve_range(l, r)))
            .into_iter()
            .collect();
        let base: Vec<Question> =
            source_list.with(|l| l.iter().filter(|x| ids.contains(&x.id)).cloned().collect());
        if !shuffled.get() {
            return base;
        }
        seed.track();
        shuffle(&base, &mut MathRandom)
    });
    let question = Memo::new(move |_| {
        list.with(|l| {
            if l.is_empty() {
                None
            } else {
                Some(l[index.get().min(l.len() - 1)].clone())
            }
        })
    });
    let qid = Memo::new(move |_| question.with(|x| x.as_ref().map(|x| x.id.clone())));
    let ops = Memo::new(move |_| {
        qid.with(|id| {
            id.as_ref()
                .and_then(|id| inks.with(|m| m.get(id).cloned()))
                .unwrap_or_default()
        })
    });
    let redo = Memo::new(move |_| {
        qid.with(|id| {
            id.as_ref()
                .and_then(|id| redos.with(|m| m.get(id).cloned()))
                .unwrap_or_default()
        })
    });
    let len = Memo::new(move |_| list.with(Vec::len));

    let set_ink = move |next: Vec<Op>, next_redo: Vec<Op>| {
        let Some(id) = qid.get_untracked() else {
            return;
        };
        inks.update(|m| {
            m.insert(id.clone(), next);
        });
        redos.update(|m| {
            m.insert(id, next_redo);
        });
    };
    let undo_ink = move || {
        let (mut o, mut r) = (ops.get_untracked(), redo.get_untracked());
        undo_step(&mut o, &mut r);
        set_ink(o, r);
    };
    let redo_ink = move || {
        let (mut o, mut r) = (ops.get_untracked(), redo.get_untracked());
        redo_step(&mut o, &mut r);
        set_ink(o, r);
    };
    let go_to = move |i: isize| {
        if i >= 0 && (i as usize) < len.get_untracked() {
            index.set(i as usize);
        }
    };
    let change_list = move |apply: &dyn Fn()| {
        apply();
        index.set(0);
    };

    on_window_keydown(move |e| {
        if should_ignore_key(&e, true) {
            return;
        }
        if let Some(s) = ink_shortcut(&e) {
            e.prevent_default();
            match s {
                InkShortcut::Undo => undo_ink(),
                InkShortcut::Redo => redo_ink(),
            }
            return;
        }
        if e.ctrl_key() || e.meta_key() || e.alt_key() {
            return;
        }
        let i = index.get_untracked() as isize;
        match e.key().as_str() {
            "ArrowRight" => go_to(i + 1),
            "ArrowLeft" => go_to(i - 1),
            k if k.eq_ignore_ascii_case("h") => hidden.update(|v| *v = !*v),
            k if k.eq_ignore_ascii_case("e") => tool.update(|t| {
                *t = if *t == Tool::Pen {
                    Tool::Eraser
                } else {
                    Tool::Pen
                }
            }),
            _ => {}
        }
    });

    let source_picker = move || {
        view! {
            <div class="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm" data-testid="practice-source">
                <select
                    class="min-h-9 rounded-lg border border-stone-300 bg-white px-2"
                    aria-label="練習する問題"
                    prop:value=move || source.get().key()
                    on:change=move |e| {
                        let v = event_target_value(&e);
                        change_list(&|| {
                            source
                                .set(
                                    match v.as_str() {
                                        "missed" => PracticeSource::Missed,
                                        "all" => PracticeSource::All,
                                        _ => PracticeSource::Review,
                                    },
                                );
                            chosen.set(None);
                        });
                    }
                >
                    <option value="review">{move || format!("復習リスト（{}問）", review_list.with(Vec::len))}</option>
                    <option value="missed">{move || format!("間違えたことがある全部（{}問）", missed_list.with(Vec::len))}</option>
                    <option value="all">{move || format!("すべての問題（{}問）", all_list.with(Vec::len))}</option>
                </select>
                <label class="flex min-h-9 items-center gap-1.5">
                    <input
                        type="checkbox"
                        class="size-4"
                        prop:checked=move || shuffled.get()
                        on:change=move |e| {
                            let on = event_target_checked(&e);
                            change_list(&|| {
                                shuffled.set(on);
                                seed.update(|s| *s += 1);
                            });
                        }
                    />
                    "順番をばらばらに"
                </label>
            </div>
            <details
                class="text-sm"
                data-testid="practice-range"
                prop:open=move || range_open.get()
                on:toggle=move |e| {
                    use wasm_bindgen::JsCast;
                    if let Some(d) = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlDetailsElement>().ok()) {
                        range_open.set(d.open());
                    }
                }
            >
                <summary class="min-h-9 cursor-pointer py-1">
                    {move || format!("範囲: {}（{}問）", range.with(compact_range), len.get())}
                </summary>
                <div class="mt-2 rounded-xl border border-stone-200 bg-white p-3">
                    <RangePicker questions=source_list range=range on_change=move |r: RangeSpec| change_list(&|| chosen.set(Some(r.clone()))) />
                </div>
            </details>
        }
    };

    let is_plan_last = move || plan_kind.is_some() && index.get() + 1 >= len.get();
    let nav = move || {
        if is_plan_last() {
            let t = plan_text(plan_kind.unwrap_or(PlanKind::Retry));
            let main = MainButton::new(t.short.to_string(), move || finish_and_retry())
                .aria(t.finish)
                .arrow(true);
            view! {
                <QuizNav
                    on_prev=move |_| go_to(index.get_untracked() as isize - 1)
                    prev_disabled=Signal::derive(move || index.get() == 0)
                    main=main
                />
            }
            .into_any()
        } else {
            let main = MainButton::new("次".to_string(), move || {
                go_to(index.get_untracked() as isize + 1)
            })
            .aria("次の問題")
            .arrow(true)
            .disabled(Signal::derive(move || index.get() + 1 >= len.get()));
            view! {
                <QuizNav
                    on_prev=move |_| go_to(index.get_untracked() as isize - 1)
                    prev_disabled=Signal::derive(move || index.get() == 0)
                    main=main
                />
            }
            .into_any()
        }
    };

    let has_question = Memo::new(move |_| question.with(Option::is_some));
    move || {
        if !has_question.get() {
            return view! {
                <div class="mx-auto max-w-2xl space-y-4 p-4">
                    <ScreenHeader title="練習" back="#/kanji">
                        <TestBadge />
                    </ScreenHeader>
                    {source_picker()}
                    <p class="text-stone-600">
                        "練習する問題はありません。上で「すべての問題」を選ぶと、まだ間違えていない問題も練習できます。"
                    </p>
                </div>
            }
            .into_any();
        }
        view! {
            <AnswerLayout
                header=view! {
                    <QuizTop
                        on_quit=move |_| go(Route::Home, false)
                        quit_label="戻る"
                        current=Signal::derive(move || index.get().min(len.get().saturating_sub(1)) + 1)
                        total=len
                        sub=Signal::derive(move || {
                            question.with(|x| x.as_ref().map(|x| format!("練習・第{}回 {}番", x.round, x.number)).unwrap_or_default())
                        })
                    >
                        {match plan_kind {
                            Some(k) => {
                                view! {
                                    <p class="text-sm text-stone-600" data-testid="practice-plan">
                                        {plan_text(k).note}
                                    </p>
                                }
                                    .into_any()
                            }
                            None => source_picker().into_any(),
                        }}
                    </QuizTop>
                }
                    .into_any()
                tools=view! {
                    <ToolBar
                        tool=tool
                        can_undo=Signal::derive(move || ops.with(|o| !o.is_empty()))
                        can_redo=Signal::derive(move || redo.with(|r| !r.is_empty()))
                        on_tool=move |t| tool.set(t)
                        on_undo=move |_| undo_ink()
                        on_redo=move |_| redo_ink()
                        on_clear=move |_| set_ink(clear_all(&ops.get_untracked()), vec![])
                    />
                }
                    .into_any()
                text=view! {
                    {move || {
                        qid.track();
                        question
                            .get_untracked()
                            .map(|x| {
                                view! {
                                    <div class="flex h-full gap-3 rounded-2xl bg-white p-4">
                                        <div class="flex min-w-0 flex-1 flex-col gap-2">
                                            <FuruText
                                                furu=x.furu.clone()
                                                yomi=x.yomi.clone()
                                                vertical=true
                                                class="min-h-0 flex-1 text-2xl md:text-3xl [@media(max-height:500px)]:text-lg"
                                            />
                                            <p class="text-sm text-stone-500">{x.imi.clone()}</p>
                                        </div>
                                        <div class="flex shrink-0 flex-col items-center justify-between gap-2 border-l border-stone-200 pl-3">
                                            {
                                                let kanji = x.kanji.clone();
                                                move || {
                                                    if hidden.get() {
                                                        view! {
                                                            <p
                                                                class="flex min-h-0 flex-1 items-center justify-center rounded-lg bg-stone-100 px-3 text-stone-400 [writing-mode:vertical-rl]"
                                                                data-testid="practice-kanji-hidden"
                                                            >
                                                                "かくしています"
                                                            </p>
                                                        }
                                                            .into_any()
                                                    } else {
                                                        view! {
                                                            <p
                                                                class="min-h-0 flex-1 font-serif text-5xl leading-tight font-bold [writing-mode:vertical-rl] md:text-6xl [@media(max-height:500px)]:text-3xl"
                                                                data-testid="practice-kanji"
                                                            >
                                                                {kanji.clone()}
                                                            </p>
                                                        }
                                                            .into_any()
                                                    }
                                                }
                                            }
                                            <button
                                                class=format!("{} text-sm whitespace-nowrap", btn::SMALL)
                                                aria-pressed=move || hidden.get().to_string()
                                                on:click=move |_| hidden.update(|v| *v = !*v)
                                            >
                                                {move || if hidden.get() { "漢字を見る" } else { "漢字を隠す" }}
                                            </button>
                                        </div>
                                    </div>
                                }
                            })
                    }}
                }
                    .into_any()
                canvas=view! {
                    {move || {
                        qid.track();
                        let label = question.with_untracked(|x| x.as_ref().map(|x| format!("{}の練習欄", x.kanji)).unwrap_or_default());
                        view! {
                            <HandwritingCanvas
                                ops=ops
                                tool=tool
                                width=Signal::derive(move || {
                                    if tool.get() == Tool::Pen { settings().with(|s| s.pen_width.value()) } else { ERASER_WIDTH }
                                })
                                pen_only=Signal::derive(move || settings().with(|s| s.pen_only))
                                on_change=move |o| set_ink(o, vec![])
                                label=label
                            />
                        }
                    }}
                }
                    .into_any()
                nav=view! { {nav} }.into_any()
            />
        }
        .into_any()
    }
}
