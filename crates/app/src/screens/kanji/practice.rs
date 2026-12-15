//! 練習。例文と正しい漢字を見ながら書く。漢字は隠したり出したりできる。
//! 対象は復習リスト・間違えたことがある全部・すべての問題から選ぶ。
//! 採点も記録もしないので、復習リストや統計は変わらない。手書きも保存しない。
//! 結果画面・復習画面から来たとき（練習の予定がある）は、予定の問題だけを練習し、最後にその回を始める。

use crate::reactive::{Callback, Rw, Signal, StoredValue, memo, on_cleanup};
use std::collections::{HashMap, HashSet};

use kakitori_core::ink::{ERASER_WIDTH, Op, Tool, clear_all, redo_step, undo_step};
use kakitori_core::kanji::practice::{PracticeSource, practice_questions};
use kakitori_core::kanji::range::{all_rounds_range, compact_range, resolve_range};
use kakitori_core::random::{MathRandom, shuffle};
use kakitori_core::types::{Question, RangeSpec};

use super::range_picker::range_picker;
use super::{furu_text, test_badge};
use crate::components::quiz::{
    MainButton, QuizNav, QuizTop, ToolBar, answer_layout, quiz_nav, quiz_top, tool_bar,
};
use crate::components::{Header, btn, screen_header};
use crate::dom::{InkShortcut, ink_shortcut, on_window_keydown, should_ignore_key};
use crate::handwriting::{Canvas, handwriting_canvas};
use crate::state::kanji::{PlanKind, history, practice_plan, questions};
use crate::state::launcher::launcher;
use crate::state::router::{Route, go};
use crate::state::settings::settings;
use crate::view::{
    View, dyn_view, el, event_target_checked, event_target_value, many, show_else, untrack,
};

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

pub fn practice_screen() -> View {
    let q = questions();
    let h = history();
    let source = Rw::new(PracticeSource::Review);
    let shuffled = Rw::new(false);
    let seed = Rw::new(0u32);
    let hidden = Rw::new(false);
    let index = Rw::new(0usize);
    let tool = Rw::new(Tool::Pen);
    // 問題ごとの手書きとやり直しの列（この画面の中だけ）
    let inks = Rw::new(HashMap::<String, Vec<Op>>::new());
    let redos = Rw::new(HashMap::<String, Vec<Op>>::new());

    let by_question = memo(move || q.list.with(|l| h.stats(l, None).by_question));
    let list_of = move |s: PracticeSource| {
        memo(move || {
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
    let chosen = Rw::new(None::<RangeSpec>);
    let range_open = Rw::new(false);
    let source_list = memo(move || match source.get() {
        PracticeSource::Review => review_list.get(),
        PracticeSource::Missed => missed_list.get(),
        PracticeSource::All => all_list.get(),
    });
    let range = memo(move || {
        chosen
            .get()
            .unwrap_or_else(|| source_list.with(|l| all_rounds_range(l)))
    });
    let list = memo(move || {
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
    let question = memo(move || {
        list.with(|l| {
            if l.is_empty() {
                None
            } else {
                Some(l[index.get().min(l.len() - 1)].clone())
            }
        })
    });
    let qid = memo(move || question.with(|x| x.as_ref().map(|x| x.id.clone())));
    let ops = memo(move || {
        qid.with(|id| {
            id.as_ref()
                .and_then(|id| inks.with(|m| m.get(id).cloned()))
                .unwrap_or_default()
        })
    });
    let redo = memo(move || {
        qid.with(|id| {
            id.as_ref()
                .and_then(|id| redos.with(|m| m.get(id).cloned()))
                .unwrap_or_default()
        })
    });
    let len = memo(move || list.with(Vec::len));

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

    let source_picker = move || -> View {
        many([
            el("div")
                .class("flex flex-wrap items-center gap-x-3 gap-y-1 text-sm")
                .attr("data-testid", "practice-source")
                .child(
                    el("select")
                        .class("min-h-9 rounded-lg border border-stone-300 bg-white px-2")
                        .attr("aria-label", "練習する問題")
                        .on("change", move |e| {
                            let v = event_target_value(&e);
                            change_list(&|| {
                                source.set(match v.as_str() {
                                    "missed" => PracticeSource::Missed,
                                    "all" => PracticeSource::All,
                                    _ => PracticeSource::Review,
                                });
                                chosen.set(None);
                            });
                        })
                        .child(el("option").attr("value", "review").dyn_text(move || {
                            format!("復習リスト（{}問）", review_list.with(Vec::len))
                        }))
                        .child(el("option").attr("value", "missed").dyn_text(move || {
                            format!("間違えたことがある全部（{}問）", missed_list.with(Vec::len))
                        }))
                        .child(el("option").attr("value", "all").dyn_text(move || {
                            format!("すべての問題（{}問）", all_list.with(Vec::len))
                        }))
                        .dyn_prop_str("value", move || source.get().key().to_string()),
                )
                .child(
                    el("label")
                        .class("flex min-h-9 items-center gap-1.5")
                        .child(
                            el("input")
                                .attr("type", "checkbox")
                                .class("size-4")
                                .dyn_prop_bool("checked", move || shuffled.get())
                                .on("change", move |e| {
                                    let on = event_target_checked(&e);
                                    change_list(&|| {
                                        shuffled.set(on);
                                        seed.update(|s| *s += 1);
                                    });
                                }),
                        )
                        .text("順番をばらばらに"),
                )
                .into(),
            el("details")
                .class("text-sm")
                .attr("data-testid", "practice-range")
                .dyn_prop_bool("open", move || range_open.get())
                .on("toggle", move |e| {
                    use wasm_bindgen::JsCast;
                    if let Some(d) = e
                        .target()
                        .and_then(|t| t.dyn_into::<web_sys::HtmlDetailsElement>().ok())
                    {
                        range_open.set(d.open());
                    }
                })
                .child(
                    el("summary")
                        .class("min-h-9 cursor-pointer py-1")
                        .dyn_text(move || {
                            format!("範囲: {}（{}問）", range.with(compact_range), len.get())
                        }),
                )
                .child(
                    el("div")
                        .class("mt-2 rounded-xl border border-stone-200 bg-white p-3")
                        .child(range_picker(
                            source_list,
                            range,
                            Callback::new(move |r: RangeSpec| {
                                change_list(&|| chosen.set(Some(r.clone())))
                            }),
                        )),
                )
                .into(),
        ])
    };

    let is_plan_last = move || plan_kind.is_some() && index.get() + 1 >= len.get();
    let nav = move || {
        let main = if is_plan_last() {
            let t = plan_text(plan_kind.unwrap_or(PlanKind::Retry));
            MainButton::new(t.short.to_string(), move |_| finish_and_retry())
                .aria(t.finish)
                .arrow(true)
        } else {
            MainButton::new("次".to_string(), move |_| {
                go_to(index.get_untracked() as isize + 1)
            })
            .aria("次の問題")
            .arrow(true)
            .disabled(Signal::derive(move || index.get() + 1 >= len.get()))
        };
        untrack(|| {
            quiz_nav(QuizNav {
                on_prev: Some(Callback::new(move |_| {
                    go_to(index.get_untracked() as isize - 1)
                })),
                prev_disabled: Signal::derive(move || index.get() == 0),
                main: Some(main),
                ..Default::default()
            })
        })
    };

    let has_question = memo(move || question.with(Option::is_some));
    show_else(
        move || has_question.get(),
        move || {
            answer_layout(
                quiz_top(QuizTop {
                    on_quit: Callback::new(move |_| go(Route::Home, false)),
                    quit_label: Some("戻る"),
                    current: Signal::derive(move || {
                        index.get().min(len.get().saturating_sub(1)) + 1
                    }),
                    total: len.into(),
                    sub: Signal::derive(move || {
                        question.with(|x| {
                            x.as_ref()
                                .map(|x| format!("練習・第{}回 {}番", x.round, x.number))
                                .unwrap_or_default()
                        })
                    }),
                    children: Some(match plan_kind {
                        Some(k) => el("p")
                            .class("text-sm text-stone-600")
                            .attr("data-testid", "practice-plan")
                            .text(plan_text(k).note)
                            .into(),
                        None => source_picker(),
                    }),
                    ..Default::default()
                }),
                tool_bar(ToolBar {
                    tool: tool.into(),
                    can_undo: Signal::derive(move || ops.with(|o| !o.is_empty())),
                    can_redo: Signal::derive(move || redo.with(|r| !r.is_empty())),
                    on_tool: Callback::new(move |t| tool.set(t)),
                    on_undo: Callback::new(move |_| undo_ink()),
                    on_redo: Callback::new(move |_| redo_ink()),
                    on_clear: Callback::new(move |_| {
                        set_ink(clear_all(&ops.get_untracked()), vec![])
                    }),
                    hand: None,
                }),
                dyn_view(move || {
                    qid.track();
                    let Some(x) = question.get_untracked() else {
                        return View::None;
                    };
                    untrack(|| {
                        let kanji = x.kanji.clone();
                        el("div")
                            .class("flex h-full gap-3 rounded-2xl bg-white p-4")
                            .child(
                                el("div")
                                    .class("flex min-w-0 flex-1 flex-col gap-2")
                                    .child(furu_text(
                                        &x.furu,
                                        &x.yomi,
                                        true,
                                        "min-h-0 flex-1 text-2xl md:text-3xl [@media(max-height:500px)]:text-lg",
                                    ))
                                    .child(el("p").class("text-sm text-stone-500").text(&x.imi)),
                            )
                            .child(
                                el("div")
                                    .class("flex shrink-0 flex-col items-center justify-between gap-2 border-l border-stone-200 pl-3")
                                    .dyn_view(move || {
                                        if hidden.get() {
                                            el("p")
                                                .class("flex min-h-0 flex-1 items-center justify-center rounded-lg bg-stone-100 px-3 text-stone-400 [writing-mode:vertical-rl]")
                                                .attr("data-testid", "practice-kanji-hidden")
                                                .text("かくしています")
                                                .into()
                                        } else {
                                            el("p")
                                                .class("min-h-0 flex-1 font-serif text-5xl leading-tight font-bold [writing-mode:vertical-rl] md:text-6xl [@media(max-height:500px)]:text-3xl")
                                                .attr("data-testid", "practice-kanji")
                                                .text(&kanji)
                                                .into()
                                        }
                                    })
                                    .child(
                                        el("button")
                                            .class(&format!("{} text-sm whitespace-nowrap", btn::SMALL))
                                            .dyn_attr("aria-pressed", move || Some(hidden.get().to_string()))
                                            .on("click", move |_| hidden.update(|v| *v = !*v))
                                            .dyn_text(move || {
                                                if hidden.get() { "漢字を見る" } else { "漢字を隠す" }
                                                    .to_string()
                                            }),
                                    ),
                            )
                            .into()
                    })
                }),
                dyn_view(move || {
                    qid.track();
                    let label = question.with_untracked(|x| {
                        x.as_ref()
                            .map(|x| format!("{}の練習欄", x.kanji))
                            .unwrap_or_default()
                    });
                    untrack(|| {
                        handwriting_canvas(Canvas {
                            ops: ops.into(),
                            tool: tool.into(),
                            width: Signal::derive(move || {
                                if tool.get() == Tool::Pen {
                                    settings().with(|s| s.pen_width.value())
                                } else {
                                    ERASER_WIDTH
                                }
                            }),
                            pen_only: Signal::derive(move || settings().with(|s| s.pen_only)),
                            on_change: Callback::new(move |o| set_ink(o, vec![])),
                            label: Some(label),
                            aspect: 1.0,
                            guide: false,
                            align_top: false,
                        })
                    })
                }),
                dyn_view(nav),
            )
        },
        move || {
            el("div")
                .class("mx-auto max-w-2xl space-y-4 p-4")
                .child(screen_header(Header {
                    title: "練習".into(),
                    back: Some("#/kanji"),
                    children: Some(test_badge()),
                    ..Default::default()
                }))
                .child(source_picker())
                .child(el("p").class("text-stone-600").text(
                    "練習する問題はありません。上で「すべての問題」を選ぶと、まだ間違えていない問題も練習できます。",
                ))
                .into()
        },
    )
}
