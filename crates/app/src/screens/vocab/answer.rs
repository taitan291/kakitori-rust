//! 英単語のテスト（仕様書 13.4）。問題の形は A 語群から選んで書く・B 和訳つきの穴埋め・C 太字の意味。
//! 1問ずつ「手書き」か「キーボード」を選べる。
//! 手書きの欄は横長で、英単語を書く A・B は英語ノートの4本線を引く。太さは横長の欄に合わせて細くする。

use crate::reactive::{Callback, Signal, StoredValue, effect, memo};
use kakitori_core::draft::InputMethod;
use kakitori_core::ink::{ERASER_WIDTH, Tool};
use kakitori_core::vocab::modes::TestKind;
use wasm_bindgen::JsCast;

use super::parts::{CurrentWord, correct_answer, own_answer, test_prompt};
use crate::components::grading::{GradingFrame, grading_frame};
use crate::components::quiz::{QuizNav, QuizTop, ToolBar, quiz_nav, quiz_top, tool_bar};
use crate::dom::request_animation_frame;
use crate::handwriting::renderer::ENGLISH_ASPECT;
use crate::handwriting::{Canvas, handwriting_canvas};
use crate::screens::ui::{guard_route, use_box};
use crate::screens::write::{QuestionFlow, finish_dialogs};
use crate::state::quiz::vocab_quiz;
use crate::state::router::Route;
use crate::state::settings::settings;
use crate::view::{View, dyn_view, el, event_target_value, many, untrack};

const PEN_SCALE: f64 = 0.5;

pub fn answer_screen() -> View {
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
    let input = StoredValue::new(None::<web_sys::HtmlElement>);

    guard_route(quiz, Route::EnWrite);

    // キーボードのときは、問題が変わるたびに入力欄にカーソルを置く
    effect(move || {
        index.track();
        if method.get() == InputMethod::Type && !show_answer.get() {
            request_animation_frame(move || {
                if let Some(Some(i)) = input.try_with_value(Clone::clone) {
                    let _ = i.focus();
                }
            });
        }
    });

    flow.keys();

    let on_input_key = move |e: web_sys::Event| {
        let Some(e) = e.dyn_ref::<web_sys::KeyboardEvent>() else {
            return;
        };
        if e.key() != "Enter" || e.is_composing() {
            return;
        }
        e.prevent_default();
        flow.advance();
    };

    let main = StoredValue::new(flow.main_button());

    let grading = move || {
        let mut g = GradingFrame::new(quiz, Route::EnResult);
        g.step = each.get_untracked();
        g.peek = !each.get_untracked();
        g.on_finish = Some(Callback::new(move |_| finish.to_grading(false)));
        g.on_quit = Some(Callback::new(move |_| finish.confirm_quit.set(true)));
        g.class = "mx-auto max-w-5xl";
        grading_frame(g, move || {
            let grading_box =
                el("div").class("flex min-h-0 flex-1 flex-col items-center justify-center");
            let (bw, bh) = use_box(&grading_box.0);
            let ink_width = Signal::derive(move || {
                (bh.get() * 0.9 / ENGLISH_ASPECT)
                    .min(bw.get())
                    .min(900.0)
                    .max(200.0)
            });
            many([
                dyn_view(move || {
                    word.get()
                        .map(|w| {
                            let (k, c) = (kind.get(), choice_words.get());
                            untrack(|| correct_answer(&w, k, c))
                        })
                        .into()
                }),
                grading_box
                    .dyn_view(move || {
                        let i = index.get();
                        let iw = ink_width.clone();
                        untrack(|| own_answer(i, iw))
                    })
                    .into(),
            ])
        })
    };

    let method_buttons = move || -> View {
        el("div")
            .class("flex shrink-0 rounded-xl border border-stone-300 bg-white p-1")
            .attr("role", "group")
            .attr("aria-label", "答え方")
            .children(
                [
                    (InputMethod::Ink, "手書き"),
                    (InputMethod::Type, "キーボード"),
                ]
                .into_iter()
                .map(|(m, label)| {
                    el("button")
                        .dyn_class(move || {
                            format!(
                                "min-h-10 rounded-lg px-3 text-base {}",
                                if method.get() == m {
                                    "bg-stone-900 font-bold text-white"
                                } else {
                                    "text-stone-700"
                                },
                            )
                        })
                        .dyn_attr("aria-pressed", move || {
                            Some((method.get() == m).to_string())
                        })
                        .on("click", move |_| quiz.set_method(index.get_untracked(), m))
                        .text(label)
                        .into()
                })
                .collect(),
            )
            .into()
    };

    let typed_box = move |k: TestKind| -> View {
        let field = el("input")
            .dyn_prop_str("value", move || {
                quiz.typed
                    .with(|t| t.get(index.get()).cloned().unwrap_or_default())
            })
            .on("input", move |e| {
                quiz.set_typed(index.get_untracked(), event_target_value(&e))
            })
            .on("keydown", on_input_key)
            .attr("type", "text")
            .attr("lang", if k == TestKind::Tmean { "ja" } else { "en" })
            .attr("autocomplete", "off")
            .attr("autocapitalize", "none")
            .attr("spellcheck", "false")
            .dyn_attr("enterkeyhint", move || {
                Some(
                    if flow.is_last() || each.get() {
                        "done"
                    } else {
                        "next"
                    }
                    .to_string(),
                )
            })
            .attr(
                "placeholder",
                if k == TestKind::Tmean {
                    "意味を日本語で入力"
                } else {
                    "英単語を入力"
                },
            )
            .dyn_attr("aria-label", move || {
                Some(format!("{}問目の答え", index.get() + 1))
            })
            .class("min-h-16 rounded-xl border-2 border-stone-900 bg-white px-4 text-3xl");
        input.set_value(field.0.clone().dyn_into::<web_sys::HtmlElement>().ok());
        el("div")
            .class("flex min-h-0 flex-1 flex-col gap-2")
            .child(field)
            .child(el("p").class("text-sm text-stone-500").dyn_text(move || {
                let tmean = k == TestKind::Tmean;
                if each.get() {
                    format!(
                        "Enter で答え合わせ。{}",
                        if tmean {
                            "訳と同じ言葉なら、自動で○が付きます。"
                        } else {
                            "打った答えは、自動で○×が付きます。"
                        },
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
            }))
            .into()
    };

    let ink_box = move || -> View {
        el("div")
            .class("min-h-0 flex-1")
            .dyn_view(move || {
                let i = index.get();
                let guide = kind.get() != TestKind::Tmean;
                untrack(|| {
                    handwriting_canvas(Canvas {
                        ops: ops.into(),
                        tool: pad.tool.into(),
                        aspect: ENGLISH_ASPECT,
                        align_top: true,
                        guide,
                        width: Signal::derive(move || {
                            (if pad.tool.get() == Tool::Pen {
                                settings().with(|s| s.pen_width.value())
                            } else {
                                ERASER_WIDTH
                            }) * PEN_SCALE
                        }),
                        pen_only: Signal::derive(move || settings().with(|s| s.pen_only)),
                        on_change: Callback::new(move |o| flow.set_ink(o, vec![])),
                        label: Some(format!("{}問目の手書き欄", i + 1)),
                    })
                })
            })
            .into()
    };

    let body = move || -> View {
        let Some(w) = word.get() else {
            return View::None;
        };
        if show_answer.get() {
            return untrack(grading);
        }
        let n = w.n;
        untrack(|| {
            el("div")
                .class("mx-auto flex h-dvh max-w-5xl flex-col gap-3 p-3 pt-[max(0.75rem,env(safe-area-inset-top))] pb-[max(0.75rem,env(safe-area-inset-bottom))]")
                .child(
                    el("div")
                        .class("flex flex-wrap items-center gap-x-4 gap-y-2")
                        .child(el("div").class("min-w-64 flex-1").child(quiz_top(QuizTop {
                            on_quit: Callback::new(move |_| finish.confirm_quit.set(true)),
                            current: Signal::derive(move || index.get() + 1),
                            total: total.into(),
                            sub: format!("No.{n}").into(),
                            ..Default::default()
                        })))
                        .child(method_buttons())
                        .child(dyn_view(move || {
                            if method.get() != InputMethod::Ink {
                                return View::None;
                            }
                            untrack(|| {
                                el("div")
                                    .class("min-w-72 flex-1")
                                    .child(tool_bar(ToolBar {
                                        tool: pad.tool.into(),
                                        can_undo: Signal::derive(move || ops.with(|o| !o.is_empty())),
                                        can_redo: Signal::derive(move || redo.with(|r| !r.is_empty())),
                                        on_tool: Callback::new(move |t| pad.tool.set(t)),
                                        on_undo: Callback::new(move |_| flow.undo()),
                                        on_redo: Callback::new(move |_| flow.redo()),
                                        on_clear: Callback::new(move |_| flow.clear()),
                                        hand: None,
                                    }))
                                    .into()
                            })
                        })),
                )
                .child(dyn_view(move || {
                    word.get()
                        .map(|w| {
                            let (k, c, m) = (kind.get(), choice_words.get(), method.get());
                            untrack(|| test_prompt(&w, k, c, m))
                        })
                        .into()
                }))
                .child(dyn_view(move || {
                    if method.get() == InputMethod::Type {
                        let k = kind.get();
                        untrack(|| typed_box(k))
                    } else {
                        untrack(ink_box)
                    }
                }))
                .child(quiz_nav(QuizNav {
                    on_prev: Some(Callback::new(move |_| {
                        flow.go_to(index.get_untracked() as isize - 1)
                    })),
                    prev_disabled: Signal::derive(move || index.get() == 0),
                    on_dont_know: Some(Callback::new(move |_| quiz.give_up(index.get_untracked()))),
                    main: main.try_with_value(Clone::clone),
                    ..Default::default()
                }))
                .child(dyn_view(move || {
                    if quiz.save_error.with(String::is_empty) {
                        return View::None;
                    }
                    el("p")
                        .class("text-sm text-red-700")
                        .attr("role", "alert")
                        .text(&format!("保存できませんでした: {}", quiz.save_error.get()))
                        .into()
                }))
                .into()
        })
    };

    many([dyn_view(body), finish_dialogs(finish, true)])
}
