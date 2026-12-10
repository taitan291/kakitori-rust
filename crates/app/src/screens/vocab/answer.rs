//! 英単語のテスト（仕様書 13.4）。問題の形は A 語群から選んで書く・B 和訳つきの穴埋め・C 太字の意味。
//! 1問ずつ「手書き」か「キーボード」を選べる。
//! 手書きの欄は横長で、英単語を書く A・B は英語ノートの4本線を引く。太さは横長の欄に合わせて細くする。

use crate::reactive::{effect, memo};
use kakitori_core::draft::InputMethod;
use kakitori_core::ink::{ERASER_WIDTH, Tool};
use kakitori_core::vocab::modes::TestKind;
use leptos::html;
use leptos::prelude::*;

use super::parts::{CorrectAnswer, CurrentWord, OwnAnswer, TestPrompt};
use crate::components::grading::GradingFrame;
use crate::components::quiz::{QuizNav, QuizTop, ToolBar};
use crate::dom::request_animation_frame;
use crate::handwriting::HandwritingCanvas;
use crate::handwriting::renderer::ENGLISH_ASPECT;
use crate::screens::ui::{guard_route, use_box};
use crate::screens::write::{FinishDialogs, QuestionFlow};
use crate::state::quiz::vocab_quiz;
use crate::state::router::Route;
use crate::state::settings::settings;

const PEN_SCALE: f64 = 0.5;

#[component]
pub fn AnswerScreen() -> impl IntoView {
    let quiz = vocab_quiz();
    let flow = QuestionFlow::new(quiz, Route::EnGrade, Route::En);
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
    let CurrentWord {
        word,
        kind,
        choices: choice_words,
    } = CurrentWord::new(quiz, index);
    let method = memo(move || {
        quiz.methods
            .with(|m| m.get(index.get()).copied().unwrap_or(InputMethod::Ink))
    });
    let input = NodeRef::<html::Input>::new();

    guard_route(quiz, Route::EnWrite);

    // キーボードのときは、問題が変わるたびに入力欄にカーソルを置く
    effect(move || {
        index.track();
        if method.get() == InputMethod::Type && !show_answer.get() {
            request_animation_frame(move || {
                if let Some(i) = input.get_untracked() {
                    let _ = i.focus();
                }
            });
        }
    });

    flow.keys();

    let on_input_key = move |e: web_sys::KeyboardEvent| {
        if e.key() != "Enter" || e.is_composing() {
            return;
        }
        e.prevent_default();
        flow.advance();
    };

    let grading_box = NodeRef::<html::Div>::new();
    let (bw, bh) = use_box(grading_box);
    let ink_width = Signal::derive(move || {
        (bh.get() * 0.9 / ENGLISH_ASPECT)
            .min(bw.get())
            .min(900.0)
            .max(200.0)
    });

    let main = flow.main_button();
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
                    on_finish=move |_| finish.to_grading(false)
                    on_quit=move |_| finish.confirm_quit.set(true)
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
                            on_quit=move |_| finish.confirm_quit.set(true)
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
                                            on_undo=move |_| flow.undo()
                                            on_redo=move |_| flow.redo()
                                            on_clear=move |_| flow.clear()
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
                                    enterkeyhint=move || if flow.is_last() || each.get() { "done" } else { "next" }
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
                                            on_change=move |o| flow.set_ink(o, vec![])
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
                    on_prev=move |_| flow.go_to(index.get_untracked() as isize - 1)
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
        <FinishDialogs finish=finish back_to_blank=true />
    }
}
