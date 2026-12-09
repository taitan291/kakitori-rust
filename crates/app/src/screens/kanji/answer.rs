//! 漢字の解答画面と自己採点（仕様書 4.1、3.4）

use std::collections::HashMap;

use kakitori_core::ink::{ERASER_WIDTH, Op, Tool, clear_all, redo_step, undo_step};
use kakitori_core::types::Question;
use leptos::html;
use leptos::prelude::*;

use super::FuruText;
use crate::components::grading::GradingFrame;
use crate::components::quiz::{AnswerLayout, GradingLayout, MainButton, QuizNav, QuizTop, ToolBar};
use crate::components::{Dialog, btn};
use crate::dom::{InkShortcut, ink_shortcut, on_window_keydown, should_ignore_key};
use crate::handwriting::{HandwritingCanvas, InkView};
use crate::screens::ui::{guard_route, use_box, use_media};
use crate::state::kanji::questions;
use crate::state::quiz::kanji_quiz;
use crate::state::router::{Route, go};
use crate::state::settings::settings;
use crate::state::spawn;

/// 書いている問題の手書きと「やり直し」の列（画面を離れたら消える）
#[derive(Clone, Copy)]
pub struct InkPad {
    pub tool: RwSignal<Tool>,
    redo: RwSignal<HashMap<usize, Vec<Op>>>,
}

impl InkPad {
    pub fn new() -> Self {
        InkPad {
            tool: RwSignal::new(Tool::Pen),
            redo: RwSignal::new(HashMap::new()),
        }
    }
    pub fn redo_of(self, i: usize) -> Vec<Op> {
        self.redo.with(|r| r.get(&i).cloned().unwrap_or_default())
    }
    pub fn set_redo(self, i: usize, r: Vec<Op>) {
        self.redo.update(|m| {
            m.insert(i, r);
        });
    }
    pub fn width(self) -> Signal<f64> {
        let tool = self.tool;
        Signal::derive(move || {
            if tool.get() == Tool::Pen {
                settings().with(|s| s.pen_width.value())
            } else {
                ERASER_WIDTH
            }
        })
    }
    pub fn toggle_tool(self) {
        self.tool.update(|t| {
            *t = if *t == Tool::Pen {
                Tool::Eraser
            } else {
                Tool::Pen
            }
        });
    }
}

#[component]
pub fn AnswerScreen() -> impl IntoView {
    let quiz = kanji_quiz();
    let pad = InkPad::new();
    let blank_list = RwSignal::new(Vec::<usize>::new());
    let confirm_blank = RwSignal::new(false);
    let confirm_quit = RwSignal::new(false);

    let index = Memo::new(move |_| quiz.index());
    let total = Memo::new(move |_| quiz.len());
    let question = Memo::new(move |_| {
        quiz.question_id(index.get())
            .and_then(|id| questions().get(&id))
    });
    let ops = Memo::new(move |_| {
        quiz.inks
            .with(|v| v.get(index.get()).cloned().unwrap_or_default())
    });
    let redo = Memo::new(move |_| pad.redo_of(index.get()));
    let set_ink = move |next: Vec<Op>, next_redo: Vec<Op>| {
        let i = index.get_untracked();
        quiz.set_ink(i, next);
        pad.set_redo(i, next_redo);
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
    let is_last = move || index.get() + 1 == total.get();
    // 1問ずつ採点する回: 答え合わせをした問題は、その場で採点の画面にする
    let each = Memo::new(move |_| quiz.each());
    // 「分からない」を押した問題は、すぐ正しい答えを見せる（まとめて採点の回も）
    let show_answer =
        Memo::new(move |_| quiz.revealed_at(index.get()) || quiz.gave_up_at(index.get()));

    guard_route(quiz, Route::Answer);

    let to_grading = move |force: bool| {
        let blanks = quiz.blanks();
        if !blanks.is_empty() && !force {
            blank_list.set(blanks);
            confirm_blank.set(true);
            return;
        }
        confirm_blank.set(false);
        spawn(async move {
            quiz.finish().await;
            go(Route::Grading, false);
        });
    };

    on_window_keydown(move |e| {
        // 答え合わせ中のキーは GradingFrame が受ける
        if show_answer.get_untracked() || should_ignore_key(&e, true) {
            return;
        }
        let i = index.get_untracked() as isize;
        if let Some(s) = ink_shortcut(&e) {
            e.prevent_default();
            match s {
                InkShortcut::Undo => undo_ink(),
                InkShortcut::Redo => redo_ink(),
            }
        } else if e.ctrl_key() || e.meta_key() || e.alt_key() {
        } else if e.key() == "ArrowRight" {
            quiz.go_to(i + 1);
        } else if e.key() == "ArrowLeft" {
            quiz.go_to(i - 1);
        } else if e.key() == "e" {
            pad.toggle_tool();
        } else if e.key() == "Enter" && each.get_untracked() {
            // 1問ずつ採点: Enter で答え合わせ
            e.prevent_default();
            quiz.reveal(i as usize);
        }
    });

    let main = MainButton::new(
        Signal::derive(move || {
            if each.get() {
                "答え合わせ".to_string()
            } else if is_last() {
                "採点へ進む".to_string()
            } else {
                "次".to_string()
            }
        }),
        move || {
            let i = index.get_untracked();
            if each.get_untracked() {
                quiz.reveal(i);
            } else if i + 1 == total.get_untracked() {
                to_grading(false);
            } else {
                quiz.go_to(i as isize + 1);
            }
        },
    )
    .arrow(Signal::derive(move || !each.get() && !is_last()))
    .aria_if_arrow("次の問題");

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
                    on_finish=move |_| to_grading(false)
                    on_quit=move |_| confirm_quit.set(true)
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
                        on_quit=move |_| confirm_quit.set(true)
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
                        on_undo=move |_| undo_ink()
                        on_redo=move |_| redo_ink()
                        on_clear=move |_| set_ink(clear_all(&ops.get_untracked()), vec![])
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
                                on_change=move |o| set_ink(o, vec![])
                                label=format!("{}問目の手書き欄", i + 1)
                            />
                        }
                    }}
                }
                    .into_any()
                nav=view! {
                    <QuizNav
                        on_prev=move |_| quiz.go_to(index.get_untracked() as isize - 1)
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
        <Dialog
            open=confirm_blank
            title="書いていない問題があります".to_string()
            actions=move || {
                view! {
                    <button
                        class=btn::SECONDARY
                        on:click=move |_| {
                            confirm_blank.set(false);
                            quiz.go_to(blank_list.with_untracked(|b| b.first().copied().unwrap_or(0)) as isize);
                        }
                    >
                        "戻って書く"
                    </button>
                    <button class=btn::PRIMARY on:click=move |_| to_grading(true)>
                        "採点へ進む"
                    </button>
                }
            }
        >
            {move || {
                format!(
                    "{} が未記入です。このまま採点に進みますか？",
                    blank_list.get().iter().map(|i| format!("{}問目", i + 1)).collect::<Vec<_>>().join("、"),
                )
            }}
        </Dialog>
        <QuitDialog open=confirm_quit on_discard=move || spawn(async move {
            quiz.discard().await;
            go(Route::Home, false);
        }) on_suspend=move || spawn(async move {
            quiz.suspend().await;
            go(Route::Home, false);
        }) />
    }
}

/// 「中断しますか？」（漢字・英単語の書いて答える画面で共通）
#[component]
pub fn QuitDialog(
    open: RwSignal<bool>,
    on_discard: impl Fn() + Send + Sync + Copy + 'static,
    on_suspend: impl Fn() + Send + Sync + Copy + 'static,
) -> impl IntoView {
    view! {
        <Dialog
            open=open
            title="中断しますか？".to_string()
            actions=move || {
                view! {
                    <button class=btn::SECONDARY on:click=move |_| open.set(false)>
                        "続ける"
                    </button>
                    <button
                        class=btn::DANGER
                        on:click=move |_| {
                            open.set(false);
                            on_discard();
                        }
                    >
                        "破棄する"
                    </button>
                    <button
                        class=btn::PRIMARY
                        on:click=move |_| {
                            open.set(false);
                            on_suspend();
                        }
                    >
                        "あとで再開"
                    </button>
                }
            }
        >
            "書いた内容は保存されているので、あとで続きから再開できます。破棄すると統計には記録されません。"
        </Dialog>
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
    let index = Memo::new(move |_| quiz.index());
    let question = Memo::new(move |_| {
        quiz.question_id(index.get())
            .and_then(|id| questions().get(&id))
    });
    let ops = Memo::new(move |_| {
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
