//! 漢字の解答画面と自己採点（仕様書 4.1、3.4）

use crate::reactive::{Callback, Signal, memo, untrack};
use kakitori_core::ink::Op;
use kakitori_core::types::Question;

use super::furu_text;
use crate::components::grading::{GradingFrame, grading_frame};
use crate::components::quiz::{
    QuizNav, QuizTop, ToolBar, answer_layout, grading_layout, quiz_nav, quiz_top, tool_bar,
};
use crate::handwriting::{Canvas, Ink, handwriting_canvas, ink_view};
use crate::screens::ui::{guard_route, use_box, use_media};
use crate::screens::write::{QuestionFlow, finish_dialogs};
use crate::state::kanji::questions;
use crate::state::quiz::kanji_quiz;
use crate::state::router::Route;
use crate::state::settings::settings;
use crate::view::{View, dyn_view, el, many};

pub fn answer_screen() -> View {
    let quiz = kanji_quiz();
    let flow = QuestionFlow::new(quiz, Route::Grading, Route::Home);
    let QuestionFlow {
        pad,
        finish,
        index,
        total,
        ops,
        redo,
        each,
        show_answer,
        ..
    } = flow;
    let question = memo(move || {
        quiz.question_id(index.get())
            .and_then(|id| questions().get(&id))
    });

    guard_route(quiz, Route::Answer);
    flow.keys();
    let main = flow.main_button();

    let body = move || {
        let Some(qn) = question.get() else {
            return View::None;
        };
        if show_answer.get() {
            return untrack(|| {
                let mut g = GradingFrame::new(quiz, Route::Result);
                g.step = each.get_untracked();
                g.peek = !each.get_untracked();
                g.on_finish = Some(Callback::new(move |_| finish.to_grading(false)));
                g.on_quit = Some(Callback::new(move |_| finish.confirm_quit.set(true)));
                grading_frame(g, move || {
                    dyn_view(move || {
                        question
                            .get()
                            .map(|q| untrack(|| grading_card(q, ops.into())))
                            .into()
                    })
                })
            });
        }
        let main = main.clone();
        untrack(move || {
            let sub = format!("第{}回 {}番", qn.round, qn.number);
            answer_layout(
                quiz_top(QuizTop {
                    on_quit: Callback::new(move |_| finish.confirm_quit.set(true)),
                    current: Signal::derive(move || index.get() + 1),
                    total: total.into(),
                    sub: sub.into(),
                    ..Default::default()
                }),
                tool_bar(ToolBar {
                    tool: pad.tool.into(),
                    can_undo: Signal::derive(move || ops.with(|o| !o.is_empty())),
                    can_redo: Signal::derive(move || redo.with(|r| !r.is_empty())),
                    on_tool: Callback::new(move |t| pad.tool.set(t)),
                    on_undo: Callback::new(move |_| flow.undo()),
                    on_redo: Callback::new(move |_| flow.redo()),
                    on_clear: Callback::new(move |_| flow.clear()),
                    hand: None,
                }),
                el("div")
                    .class("flex h-full flex-col gap-2 rounded-2xl bg-white p-4")
                    .child(furu_text(
                        &qn.furu,
                        &qn.yomi,
                        true,
                        "min-h-0 flex-1 text-2xl md:text-3xl [@media(max-height:500px)]:text-lg",
                    ))
                    .child(
                        el("p")
                            .class("text-sm text-stone-500")
                            .text("太字の部分を漢字で書きましょう"),
                    )
                    .into(),
                dyn_view(move || {
                    let i = index.get();
                    untrack(|| {
                        handwriting_canvas(Canvas {
                            ops: ops.into(),
                            tool: pad.tool.into(),
                            width: pad.width(),
                            pen_only: Signal::derive(move || settings().with(|s| s.pen_only)),
                            on_change: Callback::new(move |o| flow.set_ink(o, vec![])),
                            label: Some(format!("{}問目の手書き欄", i + 1)),
                            aspect: 1.0,
                            guide: false,
                            align_top: false,
                        })
                    })
                }),
                quiz_nav(QuizNav {
                    on_prev: Some(Callback::new(move |_| {
                        flow.go_to(index.get_untracked() as isize - 1)
                    })),
                    prev_disabled: Signal::derive(move || index.get() == 0),
                    on_dont_know: Some(Callback::new(move |_| quiz.give_up(index.get_untracked()))),
                    main: Some(main),
                    ..Default::default()
                }),
            )
        })
    };

    many([dyn_view(body), finish_dialogs(finish, true)])
}

/// 1問の採点（仕様書 4.1）: 左に意味、中央に正しい漢字（上）と手書き（下）、右に本文。意味・本文・正しい漢字は縦書き
pub fn grading_card(question: Question, ops: Signal<Vec<Op>>) -> View {
    let node = el("div").class("flex min-h-0 flex-1");
    let (bw, bh) = use_box(&node.0);
    // スマホ縦向きは、正しい漢字と手書きが下の段に横並びになる（grading_layout）。
    // 横幅を全部使えるので、3列のときより手書きを大きく出す
    let phone_portrait = use_media("(width < 48rem) and (orientation: portrait)");
    let ink_size = Signal::derive(move || {
        let k = if phone_portrait.get() { 0.58 } else { 0.34 };
        (bw.get() * k).min(bh.get() * 0.42).min(360.0).max(96.0)
    });
    let len = question.kanji.chars().count().max(1) as f64;
    let (s1, s2, s3) = (ink_size.clone(), ink_size.clone(), ink_size.clone());
    node.child(grading_layout(
        el("div")
            .class("flex h-full flex-col gap-1 rounded-2xl bg-white p-3")
            .child(el("p").class("text-xs text-stone-500").text("意味"))
            .child(
                el("p")
                    .class("tategaki min-h-0 flex-1 text-base leading-relaxed md:text-lg")
                    .attr("data-testid", "meaning")
                    .text(&question.imi),
            )
            .into(),
        many([
            el("div")
                .class("flex flex-col items-center")
                .child(el("p").class("text-xs text-stone-500").text("正しい漢字"))
                .child(
                    el("p")
                        .class("flex items-center justify-center font-serif leading-none font-bold")
                        .dyn_style("min-width", move || Some(format!("{}px", s1.get() * 0.5)))
                        .dyn_style("min-height", move || Some(format!("{}px", s2.get() * 0.5)))
                        .dyn_style("font-size", move || {
                            Some(format!("{}px", (s3.get() * 0.8 / len).min(s3.get() * 0.45)))
                        })
                        .attr("data-testid", "correct-kanji")
                        .child(
                            el("span")
                                .class("[writing-mode:vertical-rl]")
                                .text(&question.kanji),
                        ),
                )
                .into(),
            el("div")
                .class("flex flex-col items-center")
                .child(el("p").class("text-xs text-stone-500").text("自分の手書き"))
                .child(ink_view(Ink {
                    ops,
                    size: ink_size,
                    label: None,
                    aspect: 1.0,
                    guide: false,
                    plain: false,
                }))
                .into(),
        ]),
        el("div")
            .class("flex h-full flex-col gap-1 rounded-2xl bg-white p-3")
            .child(el("p").class("text-xs text-stone-500").text("本文"))
            .child(furu_text(
                &question.furu,
                &question.yomi,
                true,
                "min-h-0 flex-1 text-lg md:text-2xl",
            ))
            .into(),
    ))
    .into()
}

/// 漢字の自己採点（仕様書 4.1）。枠は英単語と共通の grading_frame
pub fn grading_screen() -> View {
    let quiz = kanji_quiz();
    let index = memo(move || quiz.index());
    let question = memo(move || {
        quiz.question_id(index.get())
            .and_then(|id| questions().get(&id))
    });
    let ops = memo(move || {
        quiz.inks
            .with(|v| v.get(index.get()).cloned().unwrap_or_default())
    });
    guard_route(quiz, Route::Grading);
    dyn_view(move || {
        if !question.with(Option::is_some) {
            return View::None;
        }
        untrack(|| {
            grading_frame(GradingFrame::new(quiz, Route::Result), move || {
                dyn_view(move || {
                    question
                        .get()
                        .map(|q| untrack(|| grading_card(q, ops.into())))
                        .into()
                })
            })
        })
    })
}
