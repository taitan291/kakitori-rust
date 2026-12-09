//! 英単語のテスト（仕様書 13.4）。問題の形は A 語群から選んで書く・B 和訳つきの穴埋め・C 太字の意味。
//! 1問ずつ「手書き」か「キーボード」を選べる。
//! 手書きの欄は横長で、英単語を書く A・B は英語ノートの4本線を引く。太さは横長の欄に合わせて細くする。

use kakitori_core::draft::InputMethod;
use kakitori_core::ink::{ERASER_WIDTH, Op, Tool, clear_all, redo_step, undo_step};
use kakitori_core::vocab::modes::TestKind;
use kakitori_core::vocab::words::Word;
use leptos::html;
use leptos::prelude::*;

use super::parts::{CorrectAnswer, OwnAnswer, TestPrompt};
use crate::components::grading::GradingFrame;
use crate::components::quiz::{MainButton, QuizNav, QuizTop, ToolBar};
use crate::components::{Dialog, btn};
use crate::dom::{
    InkShortcut, ink_shortcut, on_window_keydown, request_animation_frame, should_ignore_key,
};
use crate::handwriting::HandwritingCanvas;
use crate::handwriting::renderer::ENGLISH_ASPECT;
use crate::screens::kanji::answer::{InkPad, QuitDialog};
use crate::screens::ui::{guard_route, use_box};
use crate::state::quiz::vocab_quiz;
use crate::state::router::{Route, go};
use crate::state::settings::settings;
use crate::state::spawn;
use crate::state::vocab::words;

const PEN_SCALE: f64 = 0.5;

#[component]
pub fn AnswerScreen() -> impl IntoView {
    let quiz = vocab_quiz();
    let pad = InkPad::new();
    let blank_list = RwSignal::new(Vec::<usize>::new());
    let confirm_blank = RwSignal::new(false);
    let confirm_quit = RwSignal::new(false);

    let index = Memo::new(move |_| quiz.index());
    let total = Memo::new(move |_| quiz.len());
    let word = Memo::new(move |_| {
        quiz.question_id(index.get())
            .and_then(|id| words().get(&id))
    });
    let ops = Memo::new(move |_| {
        quiz.inks
            .with(|v| v.get(index.get()).cloned().unwrap_or_default())
    });
    let redo = Memo::new(move |_| pad.redo_of(index.get()));
    let is_last = move || index.get() + 1 == total.get();
    let method = Memo::new(move |_| {
        quiz.methods
            .with(|m| m.get(index.get()).copied().unwrap_or(InputMethod::Ink))
    });
    let kind = Memo::new(move |_| quiz.kind_at_tracked(index.get()));
    let choice_words = Memo::new(move |_| {
        quiz.choices.with(|c| {
            c.get(index.get())
                .map(|ns| {
                    ns.iter()
                        .filter_map(|n| words().get_n(*n))
                        .collect::<Vec<Word>>()
                })
                .unwrap_or_default()
        })
    });
    let input = NodeRef::<html::Input>::new();
    // 1問ずつ採点する回: 答え合わせをした問題は、その場で採点の画面にする
    let each = Memo::new(move |_| quiz.each());
    // 「分からない」を押した問題は、すぐ正しい答えを見せる（まとめて採点の回も）
    let show_answer =
        Memo::new(move |_| quiz.revealed_at(index.get()) || quiz.gave_up_at(index.get()));

    guard_route(quiz, Route::EnWrite);

    // キーボードのときは、問題が変わるたびに入力欄にカーソルを置く
    Effect::new(move |_| {
        index.track();
        if method.get() == InputMethod::Type && !show_answer.get() {
            request_animation_frame(move || {
                if let Some(i) = input.get_untracked() {
                    let _ = i.focus();
                }
            });
        }
    });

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
            go(Route::EnGrade, false);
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

    let on_input_key = move |e: web_sys::KeyboardEvent| {
        if e.key() != "Enter" || e.is_composing() {
            return;
        }
        e.prevent_default();
        let i = index.get_untracked();
        if each.get_untracked() {
            quiz.reveal(i);
        } else if i + 1 == total.get_untracked() {
            to_grading(false);
        } else {
            quiz.go_to(i as isize + 1);
        }
    };

    let grading_box = NodeRef::<html::Div>::new();
    let (bw, bh) = use_box(grading_box);
    let ink_width = Signal::derive(move || {
        (bh.get() * 0.9 / ENGLISH_ASPECT)
            .min(bw.get())
            .min(900.0)
            .max(200.0)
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
    let main = StoredValue::new(main);

    let body = move || {
        let Some(w) = word.get() else {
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
                    confirmed_route=Route::EnResult
                    class="mx-auto max-w-5xl"
                >
                    {move || {
                        word.get()
                            .map(|w| {
                                view! { <CorrectAnswer word=w kind=kind.get() choices=choice_words.get() /> }
                            })
                    }}
                    <div class="flex min-h-0 flex-1 flex-col items-center justify-center" node_ref=grading_box>
                        {move || {
                            let i = index.get();
                            view! { <OwnAnswer index=i width=ink_width /> }
                        }}
                    </div>
                </GradingFrame>
            }
            .into_any();
        }
        let n = w.n;
        view! {
            <div class="mx-auto flex h-dvh max-w-5xl flex-col gap-3 p-3 pt-[max(0.75rem,env(safe-area-inset-top))] pb-[max(0.75rem,env(safe-area-inset-bottom))]">
                <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
                    <div class="min-w-64 flex-1">
                        <QuizTop
                            on_quit=move |_| confirm_quit.set(true)
                            current=Signal::derive(move || index.get() + 1)
                            total=total
                            sub=format!("No.{n}")
                        />
                    </div>
                    <div class="flex shrink-0 rounded-xl border border-stone-300 bg-white p-1" role="group" aria-label="答え方">
                        {[(InputMethod::Ink, "手書き"), (InputMethod::Type, "キーボード")]
                            .into_iter()
                            .map(|(m, label)| {
                                view! {
                                    <button
                                        class=move || {
                                            format!(
                                                "min-h-10 rounded-lg px-3 text-base {}",
                                                if method.get() == m { "bg-stone-900 font-bold text-white" } else { "text-stone-700" },
                                            )
                                        }
                                        aria-pressed=move || (method.get() == m).to_string()
                                        on:click=move |_| quiz.set_method(index.get_untracked(), m)
                                    >
                                        {label}
                                    </button>
                                }
                            })
                            .collect_view()}
                    </div>
                    {move || {
                        (method.get() == InputMethod::Ink)
                            .then(|| {
                                view! {
                                    <div class="min-w-72 flex-1">
                                        <ToolBar
                                            tool=pad.tool
                                            can_undo=Signal::derive(move || ops.with(|o| !o.is_empty()))
                                            can_redo=Signal::derive(move || redo.with(|r| !r.is_empty()))
                                            on_tool=move |t| pad.tool.set(t)
                                            on_undo=move |_| undo_ink()
                                            on_redo=move |_| redo_ink()
                                            on_clear=move |_| set_ink(clear_all(&ops.get_untracked()), vec![])
                                        />
                                    </div>
                                }
                            })
                    }}
                </div>
                {move || {
                    word.get()
                        .map(|w| {
                            view! { <TestPrompt word=w kind=kind.get() choices=choice_words.get() method=method.get() /> }
                        })
                }}
                {move || {
                    if method.get() == InputMethod::Type {
                        let k = kind.get();
                        view! {
                            <div class="flex min-h-0 flex-1 flex-col gap-2">
                                <input
                                    node_ref=input
                                    prop:value=move || quiz.typed.with(|t| t.get(index.get()).cloned().unwrap_or_default())
                                    on:input=move |e| quiz.set_typed(index.get_untracked(), event_target_value(&e))
                                    on:keydown=on_input_key
                                    type="text"
                                    lang=if k == TestKind::Tmean { "ja" } else { "en" }
                                    autocomplete="off"
                                    autocapitalize="none"
                                    spellcheck="false"
                                    enterkeyhint=move || if is_last() || each.get() { "done" } else { "next" }
                                    placeholder=if k == TestKind::Tmean { "意味を日本語で入力" } else { "英単語を入力" }
                                    aria-label=move || format!("{}問目の答え", index.get() + 1)
                                    class="min-h-16 rounded-xl border-2 border-stone-900 bg-white px-4 text-3xl"
                                />
                                <p class="text-sm text-stone-500">
                                    {move || {
                                        let tmean = k == TestKind::Tmean;
                                        if each.get() {
                                            format!(
                                                "Enter で答え合わせ。{}",
                                                if tmean { "訳と同じ言葉なら、自動で○が付きます。" } else { "打った答えは、自動で○×が付きます。" },
                                            )
                                        } else {
                                            format!(
                                                "Enter で次の問題へ。{}",
                                                if tmean {
                                                    "訳と同じ言葉なら、採点に進むと自動で○が付きます。"
                                                } else {
                                                    "打った答えは、採点に進むと自動で○×が付きます。"
                                                },
                                            )
                                        }
                                    }}
                                </p>
                            </div>
                        }
                            .into_any()
                    } else {
                        view! {
                            <div class="min-h-0 flex-1">
                                {move || {
                                    let i = index.get();
                                    let guide = kind.get() != TestKind::Tmean;
                                    view! {
                                        <HandwritingCanvas
                                            ops=ops
                                            tool=pad.tool
                                            aspect=ENGLISH_ASPECT
                                            align_top=true
                                            guide=guide
                                            width=Signal::derive(move || {
                                                (if pad.tool.get() == Tool::Pen {
                                                    settings().with(|s| s.pen_width.value())
                                                } else {
                                                    ERASER_WIDTH
                                                }) * PEN_SCALE
                                            })
                                            pen_only=Signal::derive(move || settings().with(|s| s.pen_only))
                                            on_change=move |o| set_ink(o, vec![])
                                            label=format!("{}問目の手書き欄", i + 1)
                                        />
                                    }
                                }}
                            </div>
                        }
                            .into_any()
                    }
                }}
                <QuizNav
                    on_prev=move |_| quiz.go_to(index.get_untracked() as isize - 1)
                    prev_disabled=Signal::derive(move || index.get() == 0)
                    on_dont_know=move |_| quiz.give_up(index.get_untracked())
                    main=main.get_value()
                />
                {move || {
                    (!quiz.save_error.with(String::is_empty))
                        .then(|| {
                            view! {
                                <p class="text-sm text-red-700" role="alert">
                                    {format!("保存できませんでした: {}", quiz.save_error.get())}
                                </p>
                            }
                        })
                }}
            </div>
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
        <QuitDialog
            open=confirm_quit
            on_discard=move || {
                spawn(async move {
                    quiz.discard().await;
                    go(Route::En, false);
                })
            }
            on_suspend=move || {
                spawn(async move {
                    quiz.suspend().await;
                    go(Route::En, false);
                })
            }
        />
    }
}
