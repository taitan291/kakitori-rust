//! 漢字の解答画面と自己採点（仕様書 4.1、3.4）

use crate::reactive::memo;
use kakitori_core::ink::Op;
use kakitori_core::types::Question;
use leptos::html;
use leptos::prelude::*;

use super::FuruText;
use crate::components::grading::GradingFrame;
use crate::components::quiz::{AnswerLayout, GradingLayout, QuizNav, QuizTop, ToolBar};
use crate::handwriting::{HandwritingCanvas, InkView};
use crate::screens::ui::{guard_route, use_box, use_media};
use crate::screens::write::{FinishDialogs, QuestionFlow};
use crate::state::kanji::questions;
use crate::state::quiz::kanji_quiz;
use crate::state::router::Route;
use crate::state::settings::settings;

#[component]
pub fn AnswerScreen() -> impl IntoView {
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
            return ().into_any();
        };
        if show_answer.get() {
            return view! {
                <GradingFrame
                    quiz=quiz
                    step=each.get_untracked()
                    peek=!each.get_untracked()
                    on_finish=move |_| finish.to_grading(false)
                    on_quit=move |_| finish.confirm_quit.set(true)
                    confirmed_route=Route::Result
                >
                    {move || question.get().map(|q| view! { <GradingCard question=q ops=ops /> })}
                </GradingFrame>
            }
            .into_any();
        }
        let sub = format!("第{}回 {}番", qn.round, qn.number);
        view! {
            <AnswerLayout
                header=view! {
                    <QuizTop
                        on_quit=move |_| finish.confirm_quit.set(true)
                        current=Signal::derive(move || index.get() + 1)
                        total=total
                        sub=sub
                    />
                }
                    .into_any()
                tools=view! {
                    <ToolBar
                        tool=pad.tool
                        can_undo=Signal::derive(move || ops.with(|o| !o.is_empty()))
                        can_redo=Signal::derive(move || redo.with(|r| !r.is_empty()))
                        on_tool=move |t| pad.tool.set(t)
                        on_undo=move |_| flow.undo()
                        on_redo=move |_| flow.redo()
                        on_clear=move |_| flow.clear()
                    />
                }
                    .into_any()
                text=view! {
                    <div class="flex h-full flex-col gap-2 rounded-2xl bg-white p-4">
                        <FuruText
                            furu=qn.furu.clone()
                            yomi=qn.yomi.clone()
                            vertical=true
                            class="min-h-0 flex-1 text-2xl md:text-3xl [@media(max-height:500px)]:text-lg"
                        />
                        <p class="text-sm text-stone-500">"太字の部分を漢字で書きましょう"</p>
                    </div>
                }
                    .into_any()
                canvas=view! {
                    {move || {
                        let i = index.get();
                        view! {
                            <HandwritingCanvas
                                ops=ops
                                tool=pad.tool
                                width=pad.width()
                                pen_only=Signal::derive(move || settings().with(|s| s.pen_only))
                                on_change=move |o| flow.set_ink(o, vec![])
                                label=format!("{}問目の手書き欄", i + 1)
                            />
                        }
                    }}
                }
                    .into_any()
                nav=view! {
                    <QuizNav
                        on_prev=move |_| flow.go_to(index.get_untracked() as isize - 1)
                        prev_disabled=Signal::derive(move || index.get() == 0)
                        on_dont_know=move |_| quiz.give_up(index.get_untracked())
                        main=main.clone()
                    />
                }
                    .into_any()
            />
        }
        .into_any()
    };

    view! {
        {body}
        <FinishDialogs finish=finish back_to_blank=true />
    }
}

/// 1問の採点（仕様書 4.1）: 左に意味、中央に正しい漢字（上）と手書き（下）、右に本文。意味・本文・正しい漢字は縦書き
#[component]
pub fn GradingCard(question: Question, #[prop(into)] ops: Signal<Vec<Op>>) -> impl IntoView {
    let node = NodeRef::<html::Div>::new();
    let (bw, bh) = use_box(node);
    // スマホ縦向きは、正しい漢字と手書きが下の段に横並びになる（GradingLayout）。
    // 横幅を全部使えるので、3列のときより手書きを大きく出す
    let phone_portrait = use_media("(width < 48rem) and (orientation: portrait)");
    let ink_size = Signal::derive(move || {
        let k = if phone_portrait.get() { 0.58 } else { 0.34 };
        (bw.get() * k).min(bh.get() * 0.42).min(360.0).max(96.0)
    });
    let len = question.kanji.chars().count().max(1) as f64;
    let kanji = question.kanji.clone();
    view! {
        <div class="flex min-h-0 flex-1" node_ref=node>
            <GradingLayout
                meaning=view! {
                    <div class="flex h-full flex-col gap-1 rounded-2xl bg-white p-3">
                        <p class="text-xs text-stone-500">"意味"</p>
                        <p class="tategaki min-h-0 flex-1 text-base leading-relaxed md:text-lg" data-testid="meaning">
                            {question.imi.clone()}
                        </p>
                    </div>
                }
                    .into_any()
                answer=view! {
                    <div class="flex flex-col items-center">
                        <p class="text-xs text-stone-500">"正しい漢字"</p>
                        <p
                            class="flex items-center justify-center font-serif leading-none font-bold"
                            style:min-width=move || format!("{}px", ink_size.get() * 0.5)
                            style:min-height=move || format!("{}px", ink_size.get() * 0.5)
                            style:font-size=move || format!("{}px", (ink_size.get() * 0.8 / len).min(ink_size.get() * 0.45))
                            data-testid="correct-kanji"
                        >
                            <span class="[writing-mode:vertical-rl]">{kanji}</span>
                        </p>
                    </div>
                    <div class="flex flex-col items-center">
                        <p class="text-xs text-stone-500">"自分の手書き"</p>
                        <InkView ops=ops size=ink_size />
                    </div>
                }
                    .into_any()
                text=view! {
                    <div class="flex h-full flex-col gap-1 rounded-2xl bg-white p-3">
                        <p class="text-xs text-stone-500">"本文"</p>
                        <FuruText
                            furu=question.furu.clone()
                            yomi=question.yomi.clone()
                            vertical=true
                            class="min-h-0 flex-1 text-lg md:text-2xl"
                        />
                    </div>
                }
                    .into_any()
            />
        </div>
    }
}

/// 漢字の自己採点（仕様書 4.1）。枠は英単語と共通の GradingFrame
#[component]
pub fn GradingScreen() -> impl IntoView {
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
    move || {
        question.with(Option::is_some).then(|| {
            view! {
                <GradingFrame quiz=quiz confirmed_route=Route::Result>
                    {move || question.get().map(|q| view! { <GradingCard question=q ops=ops /> })}
                </GradingFrame>
            }
        })
    }
}
