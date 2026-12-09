//! 4択・フラッシュカードのモード（岩英語と同じ動き。仕様書 13.3）。前の形のタイピング・穴埋めもここで動く

use kakitori_core::vocab::modes::{VocabMode, mode_info};
use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::parts::{Meaning, Sentence, Show};
use crate::components::btn;
use crate::components::quiz::{MainButton, QuizNav, QuizTop};
use crate::dom::{
    clear_timeout, document, on_window_keydown, request_animation_frame, set_timeout,
};
use crate::screens::ui::leave;
use crate::state::router::{Route, go};
use crate::state::spawn;
use crate::state::vocab::study;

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

#[component]
pub fn StudyScreen() -> impl IntoView {
    let st = study();
    let w = Memo::new(move |_| st.current());
    let mode = Memo::new(move |_| st.mode());
    let total = Memo::new(move |_| st.queue.with(Vec::len));
    let done = Memo::new(move |_| st.index.get() + usize::from(st.answered.get()));
    // 4択で「分からない」を押した
    let gave_up = Memo::new(move |_| st.answered.get() && st.picked.get().is_none());
    let input = NodeRef::<html::Input>::new();
    let feedback = NodeRef::<html::P>::new();
    let auto_next = StoredValue::new(None::<i32>);

    // 回がない（再読み込みしたなど）ときは英単語のホームへ
    Effect::new(move |_| {
        if st.session.with(Option::is_none) {
            leave(Route::EnStudy, Route::En);
        }
    });
    // タイピング・穴埋めは、問題が変わるたびに入力欄にカーソルを置く
    Effect::new(move |_| {
        st.index.track();
        if matches!(mode.get(), Some(VocabMode::Type | VocabMode::Fill)) && !st.answered.get() {
            request_animation_frame(move || {
                if let Some(i) = input.get_untracked() {
                    let _ = i.focus();
                }
            });
        }
    });
    Effect::new(move |_| {
        if st.answered.get() {
            request_animation_frame(move || {
                if let Some(f) = feedback.get_untracked() {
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
            Some(_) => {
                if matches!(k.as_str(), "Enter" | " " | "ArrowRight") && !on_btn {
                    e.prevent_default();
                    if !e.repeat() {
                        next();
                    }
                }
            }
            None => {}
        }
    });

    let body = move || {
        let (Some(word), Some(m)) = (w.get(), mode.get()) else {
            return ().into_any();
        };
        match m {
            VocabMode::Flash => {
                let word2 = word.clone();
                view! {
                    <button
                        class=format!("{CARD} min-h-56 text-left")
                        aria-label="カードをめくる"
                        disabled=move || st.answered.get()
                        on:click=move |_| st.flip()
                    >
                        {move || {
                            if st.flipped.get() {
                                view! {
                                    <p class="text-lg font-bold text-stone-500" lang="en">
                                        {word2.en.clone()}
                                    </p>
                                    <p class=format!("{LABEL} mt-2")>"日本語訳"</p>
                                    <p class="text-2xl font-bold">
                                        <Meaning ja=word2.ja.clone() />
                                    </p>
                                    <Sentence word=word2.clone() class="mt-4 rounded-xl bg-stone-50 p-3" />
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <p class=LABEL>"英単語"</p>
                                    <p class="py-8 text-center text-5xl font-black break-words" lang="en" data-testid="flash-word">
                                        {word2.en.clone()}
                                    </p>
                                    <p class="text-center text-sm text-stone-500">"タップかスペースキーでめくる"</p>
                                }
                                    .into_any()
                            }
                        }}
                    </button>
                    {move || {
                        st.answered
                            .get()
                            .then(|| {
                                view! {
                                    <p
                                        node_ref=feedback
                                        class="rounded-xl bg-red-50 p-3 text-lg font-bold text-red-800"
                                        role="status"
                                        data-testid="feedback"
                                    >
                                        "分からない（まだ覚えていない）"
                                    </p>
                                }
                            })
                    }}
                }
                .into_any()
            }
            VocabMode::Type | VocabMode::Fill => {
                let word2 = word.clone();
                let word3 = word.clone();
                view! {
                    <div class=CARD>
                        {if m == VocabMode::Type {
                            view! {
                                <p class=LABEL>"日本語の意味"</p>
                                <p class="text-2xl font-bold">
                                    <Meaning ja=word.ja.clone() />
                                </p>
                            }
                                .into_any()
                        } else {
                            let ja = word.ja.clone();
                            view! {
                                <p class=LABEL>"空欄に入る英単語を入力"</p>
                                {move || {
                                    view! {
                                        <Sentence
                                            word=word2.clone()
                                            show=if st.answered.get() { Show::Mark } else { Show::Blank }
                                        />
                                    }
                                }}
                                <p class="mt-2 text-sm">
                                    <span class=LABEL>"意味 "</span>
                                    <Meaning ja=ja />
                                </p>
                            }
                                .into_any()
                        }}
                    </div>
                    <input
                        node_ref=input
                        prop:value=move || st.typed.get()
                        on:input=move |e| st.typed.set(event_target_value(&e))
                        type="text"
                        lang="en"
                        autocomplete="off"
                        autocapitalize="none"
                        spellcheck="false"
                        enterkeyhint="done"
                        placeholder="英単語を入力"
                        aria-label="英単語"
                        prop:readOnly=move || st.answered.get()
                        class=move || {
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
                        }
                    />
                    {move || {
                        if !st.answered.get() {
                            return ().into_any();
                        }
                        let ok = st.typed_ok.get() == Some(true);
                        let expected = st.expected();
                        let typed = st.typed.get();
                        let base_form = m == VocabMode::Fill && !ok && typed.trim().to_lowercase() == word3.en.to_lowercase()
                            && expected.to_lowercase() != word3.en.to_lowercase();
                        view! {
                            <p
                                node_ref=feedback
                                class=format!(
                                    "rounded-xl p-3 text-lg font-bold {}",
                                    if ok { "bg-emerald-50 text-emerald-800" } else { "bg-red-50 text-red-800" },
                                )
                                role="status"
                                data-testid="feedback"
                            >
                                {if ok {
                                    "正解！".into_any()
                                } else {
                                    view! {
                                        "不正解 正解は "
                                        <span lang="en">{expected}</span>
                                    }
                                        .into_any()
                                }}
                            </p>
                            {base_form.then(|| view! { <p class="text-sm text-stone-600">"原形ではなく、文中の形で入力します。"</p> })}
                            {(m == VocabMode::Type).then(|| view! { <Sentence word=word3.clone() class=CARD /> })}
                        }
                            .into_any()
                    }}
                }
                .into_any()
            }
            _ => {
                let mean_choices = matches!(m, VocabMode::Ej | VocabMode::Smc);
                let word2 = word.clone();
                let word3 = word.clone();
                let prompt = move || match m {
                    VocabMode::Ej => view! {
                        <p class=LABEL>"この英単語の意味は？"</p>
                        <p class="py-4 text-center text-4xl font-black" lang="en">
                            {word2.en.clone()}
                        </p>
                    }
                    .into_any(),
                    VocabMode::Je => view! {
                        <p class=LABEL>"この意味の英単語は？"</p>
                        <p class="text-2xl font-bold">
                            <Meaning ja=word2.ja.clone() />
                        </p>
                    }
                    .into_any(),
                    VocabMode::Fmc | VocabMode::Fmcja => {
                        let a = st.answered.get();
                        view! {
                            <p class=LABEL>"空欄に入る英単語は？"</p>
                            <Sentence
                                word=word2.clone()
                                show=if a { Show::Mark } else { Show::Blank }
                                with_ja=a || m == VocabMode::Fmcja
                            />
                        }
                        .into_any()
                    }
                    _ => {
                        let a = st.answered.get();
                        view! {
                            <p class=LABEL>"太字の単語の意味は？"</p>
                            <Sentence word=word2.clone() show=if a { Show::Mark } else { Show::Bold } with_ja=a />
                        }
                        .into_any()
                    }
                };
                let right_n = word.n;
                view! {
                    <div class=CARD>{prompt}</div>
                    <div class="grid gap-2" role="group" aria-label="選択肢">
                        {move || {
                            st.choices
                                .get()
                                .into_iter()
                                .enumerate()
                                .map(|(k, c)| {
                                    let right = c.n == right_n;
                                    view! {
                                        <button
                                            class=move || {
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
                                            }
                                            disabled=move || st.answered.get()
                                            on:click=move |_| pick(k)
                                        >
                                            <span class="flex size-7 shrink-0 items-center justify-center rounded-full border border-stone-400 text-sm">
                                                {k + 1}
                                            </span>
                                            {if mean_choices {
                                                view! { <Meaning ja=c.ja.clone() /> }.into_any()
                                            } else {
                                                view! { <span lang="en">{c.en.clone()}</span> }.into_any()
                                            }}
                                        </button>
                                    }
                                })
                                .collect_view()
                        }}
                    </div>
                    {move || {
                        if !st.answered.get() {
                            return ().into_any();
                        }
                        let ok = st.choices.with(|c| st.picked.get().and_then(|p| c.get(p)).map(|c| c.n)) == Some(right_n);
                        let w3 = word3.clone();
                        view! {
                            <p
                                node_ref=feedback
                                class=format!(
                                    "rounded-xl p-3 text-lg font-bold {}",
                                    if ok { "bg-emerald-50 text-emerald-800" } else { "bg-red-50 text-red-800" },
                                )
                                role="status"
                                data-testid="feedback"
                            >
                                {if ok {
                                    "正解！".into_any()
                                } else {
                                    view! {
                                        {if gave_up.get() { "分からない" } else { "不正解" }}
                                        <span class="ml-2 font-normal">"正解は"</span>
                                        " "
                                        {if mean_choices {
                                            view! { <Meaning ja=w3.ja.clone() /> }.into_any()
                                        } else {
                                            view! { <span lang="en">{w3.en.clone()}</span> }.into_any()
                                        }}
                                    }
                                        .into_any()
                                }}
                            </p>
                            {matches!(m, VocabMode::Ej | VocabMode::Je)
                                .then(|| {
                                    view! {
                                        <div class=CARD>
                                            {(m == VocabMode::Je)
                                                .then(|| {
                                                    view! {
                                                        <p class="text-2xl font-bold" lang="en">
                                                            {w3.en.clone()}
                                                        </p>
                                                    }
                                                })}
                                            <Sentence word=w3.clone() />
                                        </div>
                                    }
                                })}
                        }
                            .into_any()
                    }}
                }
                .into_any()
            }
        }
    };

    // いちばん下のボタン（漢字・英単語の書く問題と同じ場所。2026-12-08 ユーザー要望「統一感」）
    let nav = move || {
        let m = mode.get();
        let flash_mode = m == Some(VocabMode::Flash);
        if flash_mode && st.flipped.get() && !st.answered.get() {
            view! {
                <div class="grid grid-cols-2 gap-2">
                    <button class=format!("{} border-red-600 text-red-700", btn::SECONDARY) on:click=move |_| flash(false)>
                        "まだ ←"
                    </button>
                    <button class=format!("{} border-emerald-600 text-emerald-700", btn::SECONDARY) on:click=move |_| flash(true)>
                        "覚えた →"
                    </button>
                </div>
            }
            .into_any()
        } else if st.answered.get() {
            let main = if st.is_last() {
                MainButton::new("結果を見る".to_string(), move || next())
            } else {
                MainButton::new("次".to_string(), move || next())
                    .aria("次の問題")
                    .arrow(true)
            };
            if flash_mode {
                view! { <QuizNav main=main /> }.into_any()
            } else {
                view! { <QuizNav on_dont_know=move |_| {} dont_know_disabled=true main=main /> }
                    .into_any()
            }
        } else if flash_mode {
            view! {
                <QuizNav
                    on_dont_know=move |_| spawn(async move { st.flash_dont_know().await })
                    main=MainButton::new("めくる".to_string(), move || st.flip())
                />
            }
            .into_any()
        } else if matches!(m, Some(VocabMode::Type | VocabMode::Fill)) {
            view! {
                <QuizNav
                    on_dont_know=move |_| spawn(async move { st.give_up().await })
                    main=MainButton::new("答える".to_string(), move || spawn(async move { st.check().await }))
                />
            }
            .into_any()
        } else {
            view! {
                <QuizNav
                    on_dont_know=move |_| spawn(async move { st.give_up().await })
                    main=MainButton::new("次".to_string(), move || next()).aria("次の問題").arrow(true).disabled(true)
                />
            }
            .into_any()
        }
    };

    move || {
        (st.session.with(Option::is_some) && w.with(Option::is_some) && mode.with(Option::is_some)).then(|| {
            view! {
                <div class="mx-auto flex h-dvh max-w-2xl flex-col gap-3 p-3 pt-[max(0.75rem,env(safe-area-inset-top))] pb-[max(0.75rem,env(safe-area-inset-bottom))]">
                    <QuizTop
                        on_quit=move |_| quit()
                        quit_label="やめる"
                        current=Signal::derive(move || st.index.get() + 1)
                        total=total
                        done=Signal::derive(move || done.get())
                        sub=Signal::derive(move || mode.get().map(|m| mode_info(m).title).unwrap_or_default())
                    />
                    <div class="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto">{body}</div>
                    {nav}
                    {move || {
                        (!st.save_error.with(String::is_empty))
                            .then(|| {
                                view! {
                                    <p class="text-red-700" role="alert">
                                        {format!("記録を保存できませんでした: {}", st.save_error.get())}
                                    </p>
                                }
                            })
                    }}
                </div>
            }
        })
    }
}
