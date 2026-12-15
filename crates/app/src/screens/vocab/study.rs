//! 4択・フラッシュカードのモード（岩英語と同じ動き。仕様書 13.3）。前の形のタイピング・穴埋めもここで動く

use crate::reactive::{Callback, Signal, StoredValue, effect, memo, on_cleanup};
use kakitori_core::vocab::modes::{VocabMode, mode_info};
use wasm_bindgen::JsCast;

use super::parts::{Sentence, Show, meaning, sentence};
use crate::components::btn;
use crate::components::quiz::{MainButton, QuizNav, QuizTop, quiz_nav, quiz_top};
use crate::dom::{
    clear_timeout, document, on_window_keydown, request_animation_frame, set_timeout,
};
use crate::screens::ui::leave;
use crate::state::router::{Route, go};
use crate::state::spawn;
use crate::state::vocab::study;
use crate::view::{El, View, dyn_view, el, event_target_value, many, untrack};

/// 4択で正解したときは「次」を押さなくても少し待って次へ進む。×のときと最後の問題は止まる（2026-12-08 ユーザー要望「使いにくい」）
const AUTO_NEXT_MS: i32 = 800;
const CARD: &str = "rounded-2xl border-2 border-stone-900 bg-white p-5";
const LABEL: &str = "text-xs font-bold tracking-wider text-stone-500";

fn dialog_open() -> bool {
    document()
        .query_selector("[role=\"dialog\"]")
        .ok()
        .flatten()
        .is_some()
}

pub fn study_screen() -> View {
    let st = study();
    let w = memo(move || st.current());
    let mode = memo(move || st.mode());
    let total = memo(move || st.queue.with(Vec::len));
    let done = memo(move || st.index.get() + usize::from(st.answered.get()));
    // 4択で「分からない」を押した
    let gave_up = memo(move || st.answered.get() && st.picked.get().is_none());
    let input = StoredValue::new(None::<web_sys::HtmlElement>);
    let feedback = StoredValue::new(None::<web_sys::Element>);
    let auto_next = StoredValue::new(None::<i32>);

    // 回がない（再読み込みしたなど）ときは英単語のホームへ
    effect(move || {
        if st.session.with(Option::is_none) {
            leave(Route::EnStudy, Route::En);
        }
    });
    // タイピング・穴埋めは、問題が変わるたびに入力欄にカーソルを置く
    effect(move || {
        st.index.track();
        if matches!(mode.get(), Some(VocabMode::Type | VocabMode::Fill)) && !st.answered.get() {
            request_animation_frame(move || {
                if let Some(Some(i)) = input.try_with_value(Clone::clone) {
                    let _ = i.focus();
                }
            });
        }
    });
    effect(move || {
        if st.answered.get() {
            request_animation_frame(move || {
                if let Some(Some(f)) = feedback.try_with_value(Clone::clone) {
                    let opts = web_sys::ScrollIntoViewOptions::new();
                    opts.set_block(web_sys::ScrollLogicalPosition::Nearest);
                    f.scroll_into_view_with_scroll_into_view_options(&opts);
                }
            });
        }
    });

    let cancel_auto = move || {
        if let Some(id) = auto_next.get_value() {
            clear_timeout(id);
        }
        auto_next.set_value(None);
    };
    on_cleanup(move || cancel_auto());
    let next = move || {
        cancel_auto();
        if st.next() {
            go(Route::EnResult, false);
        }
    };
    let pick = move |k: usize| {
        spawn(async move {
            st.pick(k).await;
            let Some(word) = st.current() else { return };
            let right = st.choices.with_untracked(|c| c.get(k).map(|c| c.n)) == Some(word.n);
            if !st.answered.get_untracked() || !right || st.is_last() {
                return;
            }
            let at = st.index.get_untracked();
            cancel_auto();
            let id = set_timeout(AUTO_NEXT_MS, move || {
                auto_next.set_value(None);
                if st.answered.get_untracked() && st.index.get_untracked() == at && !dialog_open() {
                    next();
                }
            });
            auto_next.set_value(Some(id));
        });
    };
    let flash = move |known: bool| {
        spawn(async move {
            st.answer_flash(known).await;
            if st.session.with_untracked(Option::is_none) {
                go(Route::EnResult, false);
            }
        });
    };
    let quit = move || {
        st.quit();
        go(Route::En, false);
    };

    on_window_keydown(move |e| {
        if e.is_composing() || e.ctrl_key() || e.meta_key() || e.alt_key() || dialog_open() {
            return;
        }
        let on_btn = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|el| el.tag_name() == "BUTTON");
        let k = e.key();
        let answered = st.answered.get_untracked();
        match mode.get_untracked() {
            Some(VocabMode::Flash) => {
                if answered {
                    // 「分からない」のあと: Enter・Space・→ で次へ
                    if matches!(k.as_str(), "Enter" | " " | "ArrowRight") && !on_btn {
                        e.prevent_default();
                        if !e.repeat() {
                            next();
                        }
                    }
                } else if k == " " || k == "Enter" {
                    if on_btn {
                        return;
                    }
                    e.prevent_default();
                    if !e.repeat() {
                        st.flip();
                    }
                } else if st.flipped.get_untracked() && !e.repeat() {
                    if k == "ArrowLeft" {
                        e.prevent_default();
                        flash(false);
                    } else if k == "ArrowRight" {
                        e.prevent_default();
                        flash(true);
                    }
                }
            }
            Some(VocabMode::Type | VocabMode::Fill) => {
                if k == "Enter" {
                    if on_btn {
                        return;
                    }
                    e.prevent_default();
                    if e.repeat() {
                        return;
                    }
                    if answered {
                        next();
                    } else {
                        spawn(async move { st.check().await });
                    }
                }
            }
            Some(_) if !answered => {
                if ("1"..="4").contains(&k.as_str()) && k.len() == 1 {
                    e.prevent_default();
                    pick(k.parse::<usize>().unwrap_or(1) - 1);
                } else if k == "0" || k == "?" {
                    e.prevent_default();
                    spawn(async move { st.give_up().await });
                }
            }
            Some(_) if matches!(k.as_str(), "Enter" | " " | "ArrowRight") && !on_btn => {
                e.prevent_default();
                if !e.repeat() {
                    next();
                }
            }
            Some(_) => {}
            None => {}
        }
    });

    // 答えのあとの「正解！」など（出たら見える場所までスクロールする）
    let feedback_p = move |class: String| -> El {
        let p = el("p")
            .class(&class)
            .attr("role", "status")
            .attr("data-testid", "feedback");
        feedback.set_value(Some(p.0.clone()));
        p
    };
    let plain = || Sentence::default();

    let flash_body = move |word: kakitori_core::vocab::words::Word| -> View {
        let word2 = word.clone();
        many([
            el("button")
                .class(&format!("{CARD} min-h-56 text-left"))
                .attr("aria-label", "カードをめくる")
                .dyn_bool_attr("disabled", move || st.answered.get())
                .on("click", move |_| st.flip())
                .dyn_view(move || {
                    if st.flipped.get() {
                        many([
                            el("p")
                                .class("text-lg font-bold text-stone-500")
                                .attr("lang", "en")
                                .text(&word2.en)
                                .into(),
                            el("p")
                                .class(&format!("{LABEL} mt-2"))
                                .text("日本語訳")
                                .into(),
                            el("p")
                                .class("text-2xl font-bold")
                                .child(meaning(&word2.ja, ""))
                                .into(),
                            sentence(
                                &word2,
                                Sentence {
                                    class: "mt-4 rounded-xl bg-stone-50 p-3",
                                    ..plain()
                                },
                            ),
                        ])
                    } else {
                        many([
                            el("p").class(LABEL).text("英単語").into(),
                            el("p")
                                .class("py-8 text-center text-5xl font-black break-words")
                                .attr("lang", "en")
                                .attr("data-testid", "flash-word")
                                .text(&word2.en)
                                .into(),
                            el("p")
                                .class("text-center text-sm text-stone-500")
                                .text("タップかスペースキーでめくる")
                                .into(),
                        ])
                    }
                })
                .into(),
            dyn_view(move || {
                if !st.answered.get() {
                    return View::None;
                }
                feedback_p("rounded-xl bg-red-50 p-3 text-lg font-bold text-red-800".into())
                    .text("分からない（まだ覚えていない）")
                    .into()
            }),
        ])
    };

    let typing_body = move |word: kakitori_core::vocab::words::Word, m: VocabMode| -> View {
        let word2 = word.clone();
        let word3 = word.clone();
        let field = el("input")
            .dyn_prop_str("value", move || st.typed.get())
            .on("input", move |e| st.typed.set(event_target_value(&e)))
            .attr("type", "text")
            .attr("lang", "en")
            .attr("autocomplete", "off")
            .attr("autocapitalize", "none")
            .attr("spellcheck", "false")
            .attr("enterkeyhint", "done")
            .attr("placeholder", "英単語を入力")
            .attr("aria-label", "英単語")
            .dyn_prop_bool("readOnly", move || st.answered.get())
            .dyn_class(move || {
                format!(
                    "min-h-14 rounded-xl border-2 px-4 text-2xl {}",
                    if st.answered.get() {
                        if st.typed_ok.get() == Some(true) {
                            "border-emerald-600 bg-emerald-50"
                        } else {
                            "border-red-600 bg-red-50"
                        }
                    } else {
                        "border-stone-900 bg-white"
                    },
                )
            });
        input.set_value(field.0.clone().dyn_into::<web_sys::HtmlElement>().ok());
        many([
            el("div")
                .class(CARD)
                .child(if m == VocabMode::Type {
                    many([
                        el("p").class(LABEL).text("日本語の意味").into(),
                        el("p")
                            .class("text-2xl font-bold")
                            .child(meaning(&word.ja, ""))
                            .into(),
                    ])
                } else {
                    let ja = word.ja.clone();
                    many([
                        el("p").class(LABEL).text("空欄に入る英単語を入力").into(),
                        dyn_view(move || {
                            let show = if st.answered.get() {
                                Show::Mark
                            } else {
                                Show::Blank
                            };
                            untrack(|| sentence(&word2, Sentence { show, ..plain() }))
                        }),
                        el("p")
                            .class("mt-2 text-sm")
                            .child(el("span").class(LABEL).text("意味 "))
                            .child(meaning(&ja, ""))
                            .into(),
                    ])
                })
                .into(),
            field.into(),
            dyn_view(move || {
                if !st.answered.get() {
                    return View::None;
                }
                let ok = st.typed_ok.get() == Some(true);
                let expected = st.expected();
                let typed = st.typed.get();
                let base_form = m == VocabMode::Fill
                    && !ok
                    && typed.trim().to_lowercase() == word3.en.to_lowercase()
                    && expected.to_lowercase() != word3.en.to_lowercase();
                let word3 = word3.clone();
                untrack(move || {
                    let p = feedback_p(format!(
                        "rounded-xl p-3 text-lg font-bold {}",
                        if ok {
                            "bg-emerald-50 text-emerald-800"
                        } else {
                            "bg-red-50 text-red-800"
                        },
                    ));
                    let p = if ok {
                        p.text("正解！")
                    } else {
                        p.text("不正解 正解は ")
                            .child(el("span").attr("lang", "en").text(&expected))
                    };
                    many([
                        p.into(),
                        base_form
                            .then(|| {
                                el("p")
                                    .class("text-sm text-stone-600")
                                    .text("原形ではなく、文中の形で入力します。")
                            })
                            .into(),
                        if m == VocabMode::Type {
                            sentence(
                                &word3,
                                Sentence {
                                    class: CARD,
                                    ..plain()
                                },
                            )
                        } else {
                            View::None
                        },
                    ])
                })
            }),
        ])
    };

    let choice_body = move |word: kakitori_core::vocab::words::Word, m: VocabMode| -> View {
        let mean_choices = matches!(m, VocabMode::Ej | VocabMode::Smc);
        let word2 = word.clone();
        let word3 = word.clone();
        let prompt = move || -> View {
            match m {
                VocabMode::Ej => many([
                    el("p").class(LABEL).text("この英単語の意味は？").into(),
                    el("p")
                        .class("py-4 text-center text-4xl font-black")
                        .attr("lang", "en")
                        .text(&word2.en)
                        .into(),
                ]),
                VocabMode::Je => many([
                    el("p").class(LABEL).text("この意味の英単語は？").into(),
                    el("p")
                        .class("text-2xl font-bold")
                        .child(meaning(&word2.ja, ""))
                        .into(),
                ]),
                VocabMode::Fmc | VocabMode::Fmcja => {
                    let a = st.answered.get();
                    untrack(|| {
                        many([
                            el("p").class(LABEL).text("空欄に入る英単語は？").into(),
                            sentence(
                                &word2,
                                Sentence {
                                    show: if a { Show::Mark } else { Show::Blank },
                                    with_ja: a || m == VocabMode::Fmcja,
                                    ..plain()
                                },
                            ),
                        ])
                    })
                }
                _ => {
                    let a = st.answered.get();
                    untrack(|| {
                        many([
                            el("p").class(LABEL).text("太字の単語の意味は？").into(),
                            sentence(
                                &word2,
                                Sentence {
                                    show: if a { Show::Mark } else { Show::Bold },
                                    with_ja: a,
                                    ..plain()
                                },
                            ),
                        ])
                    })
                }
            }
        };
        let right_n = word.n;
        many([
            el("div").class(CARD).dyn_view(prompt).into(),
            el("div")
                .class("grid gap-2")
                .attr("role", "group")
                .attr("aria-label", "選択肢")
                .dyn_view(move || {
                    let cs = st.choices.get();
                    untrack(|| {
                        many(cs.into_iter().enumerate().map(|(k, c)| {
                            let right = c.n == right_n;
                            el("button")
                                .dyn_class(move || {
                                    format!(
                                        "flex min-h-14 items-center gap-3 rounded-xl border-2 px-4 py-2 text-left text-lg {}",
                                        if st.answered.get() {
                                            if right {
                                                "border-emerald-600 bg-emerald-50"
                                            } else if st.picked.get() == Some(k) {
                                                "border-red-600 bg-red-50"
                                            } else {
                                                "border-stone-200 bg-white opacity-60"
                                            }
                                        } else {
                                            "border-stone-300 bg-white"
                                        },
                                    )
                                })
                                .dyn_bool_attr("disabled", move || st.answered.get())
                                .on("click", move |_| pick(k))
                                .child(
                                    el("span")
                                        .class("flex size-7 shrink-0 items-center justify-center rounded-full border border-stone-400 text-sm")
                                        .text(&(k + 1).to_string()),
                                )
                                .child(if mean_choices {
                                    meaning(&c.ja, "")
                                } else {
                                    el("span").attr("lang", "en").text(&c.en).into()
                                })
                                .into()
                        }))
                    })
                })
                .into(),
            dyn_view(move || {
                if !st.answered.get() {
                    return View::None;
                }
                let ok = st
                    .choices
                    .with(|c| st.picked.get().and_then(|p| c.get(p)).map(|c| c.n))
                    == Some(right_n);
                let gave = gave_up.get();
                let w3 = word3.clone();
                untrack(move || {
                    let p = feedback_p(format!(
                        "rounded-xl p-3 text-lg font-bold {}",
                        if ok {
                            "bg-emerald-50 text-emerald-800"
                        } else {
                            "bg-red-50 text-red-800"
                        },
                    ));
                    let p = if ok {
                        p.text("正解！")
                    } else {
                        p.text(if gave { "分からない" } else { "不正解" })
                            .child(el("span").class("ml-2 font-normal").text("正解は"))
                            .text(" ")
                            .child(if mean_choices {
                                meaning(&w3.ja, "")
                            } else {
                                el("span").attr("lang", "en").text(&w3.en).into()
                            })
                    };
                    many([
                        p.into(),
                        if matches!(m, VocabMode::Ej | VocabMode::Je) {
                            el("div")
                                .class(CARD)
                                .child((m == VocabMode::Je).then(|| {
                                    el("p")
                                        .class("text-2xl font-bold")
                                        .attr("lang", "en")
                                        .text(&w3.en)
                                }))
                                .child(sentence(&w3, plain()))
                                .into()
                        } else {
                            View::None
                        },
                    ])
                })
            }),
        ])
    };

    let body = move || -> View {
        let (Some(word), Some(m)) = (w.get(), mode.get()) else {
            return View::None;
        };
        untrack(move || match m {
            VocabMode::Flash => flash_body(word),
            VocabMode::Type | VocabMode::Fill => typing_body(word, m),
            _ => choice_body(word, m),
        })
    };

    // いちばん下のボタン（漢字・英単語の書く問題と同じ場所。2026-12-08 ユーザー要望「統一感」）
    let nav = move || -> View {
        let m = mode.get();
        let flash_mode = m == Some(VocabMode::Flash);
        if flash_mode && st.flipped.get() && !st.answered.get() {
            el("div")
                .class("grid grid-cols-2 gap-2")
                .child(
                    el("button")
                        .class(&format!("{} border-red-600 text-red-700", btn::SECONDARY))
                        .on("click", move |_| flash(false))
                        .text("まだ ←"),
                )
                .child(
                    el("button")
                        .class(&format!(
                            "{} border-emerald-600 text-emerald-700",
                            btn::SECONDARY
                        ))
                        .on("click", move |_| flash(true))
                        .text("覚えた →"),
                )
                .into()
        } else if st.answered.get() {
            let main = if st.is_last() {
                MainButton::new("結果を見る".to_string(), move |_| next())
            } else {
                MainButton::new("次".to_string(), move |_| next())
                    .aria("次の問題")
                    .arrow(true)
            };
            untrack(|| {
                if flash_mode {
                    quiz_nav(QuizNav {
                        main: Some(main),
                        ..Default::default()
                    })
                } else {
                    quiz_nav(QuizNav {
                        on_dont_know: Some(Callback::new(|_| {})),
                        dont_know_disabled: true.into(),
                        main: Some(main),
                        ..Default::default()
                    })
                }
            })
        } else if flash_mode {
            untrack(|| {
                quiz_nav(QuizNav {
                    on_dont_know: Some(Callback::new(move |_| {
                        spawn(async move { st.flash_dont_know().await })
                    })),
                    main: Some(MainButton::new("めくる".to_string(), move |_| st.flip())),
                    ..Default::default()
                })
            })
        } else if matches!(m, Some(VocabMode::Type | VocabMode::Fill)) {
            untrack(|| {
                quiz_nav(QuizNav {
                    on_dont_know: Some(Callback::new(move |_| {
                        spawn(async move { st.give_up().await })
                    })),
                    main: Some(MainButton::new("答える".to_string(), move |_| {
                        spawn(async move { st.check().await })
                    })),
                    ..Default::default()
                })
            })
        } else {
            untrack(|| {
                quiz_nav(QuizNav {
                    on_dont_know: Some(Callback::new(move |_| {
                        spawn(async move { st.give_up().await })
                    })),
                    main: Some(
                        MainButton::new("次".to_string(), move |_| next())
                            .aria("次の問題")
                            .arrow(true)
                            .disabled(true),
                    ),
                    ..Default::default()
                })
            })
        }
    };

    dyn_view(move || {
        if !(st.session.with(Option::is_some)
            && w.with(Option::is_some)
            && mode.with(Option::is_some))
        {
            return View::None;
        }
        untrack(|| {
            el("div")
                .class("mx-auto flex h-dvh max-w-2xl flex-col gap-3 p-3 pt-[max(0.75rem,env(safe-area-inset-top))] pb-[max(0.75rem,env(safe-area-inset-bottom))]")
                .child(quiz_top(QuizTop {
                    on_quit: Callback::new(move |_| quit()),
                    quit_label: Some("やめる"),
                    current: Signal::derive(move || st.index.get() + 1),
                    total: total.into(),
                    done: Some(Signal::derive(move || done.get())),
                    sub: Signal::derive(move || {
                        mode.get()
                            .map(|m| mode_info(m).title)
                            .unwrap_or_default()
                            .to_string()
                    }),
                    children: None,
                }))
                .child(
                    el("div")
                        .class("flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto")
                        .dyn_view(body),
                )
                .child(dyn_view(nav))
                .child(dyn_view(move || {
                    if st.save_error.with(String::is_empty) {
                        return View::None;
                    }
                    el("p")
                        .class("text-red-700")
                        .attr("role", "alert")
                        .text(&format!("記録を保存できませんでした: {}", st.save_error.get()))
                        .into()
                }))
                .into()
        })
    })
}
