//! 自己採点の枠（漢字・英単語で共通。前の版の GradingFrame.svelte。仕様書 4.1、13.4）。
//! 上に何問目かと○×の一覧、下に 前へ・○・×・次へ・採点を確定。
//! 真ん中（正しい答えと自分の手書き）は各画面が children で渡す。
//! キー: o / 1 = ○、x / 2 = ×、← → で前後。Enter は ○× を付けた問題で次へ・確定。
//! step のときは、1問ずつ採点する回の答え合わせ（解答の途中）。まだ答えていない先の問題には進めず、
//! 全問に ○× が付いたら「結果を見る」で確定する。
//! peek のときは、まとめて採点する回の解答中に「分からない」を押した問題の答えを見せる（○× はもう×で決まり）。
//! 「分からない」を押した問題は、どの場合も ○× を付け直せない

use leptos::prelude::*;

use super::btn;
use crate::dom::{on_window_keydown, should_ignore_key};
use crate::state::quiz::HwQuiz;
use crate::state::router::{self, Route};
use crate::state::spawn;

#[component]
pub fn GradingFrame(
    quiz: HwQuiz,
    /// 採点を確定して記録したあとに移る画面（結果画面）。
    /// 確定の途中でこの枠が消えても（回の状態が変わって画面が移っても）必ず移る
    confirmed_route: Route,
    /// 1問ずつ採点する回の答え合わせとして出す
    #[prop(optional)]
    step: bool,
    /// まとめて採点する回の解答中に、「分からない」を押した問題の答えを見せる
    #[prop(optional)]
    peek: bool,
    /// peek の最後の問題で「採点へ進む」を押したとき
    #[prop(optional, into)]
    on_finish: Option<Callback<()>>,
    /// 中断のボタンを押したとき（step・peek のときだけ出す）
    #[prop(optional, into)]
    on_quit: Option<Callback<()>>,
    /// 一番外の枠に足すクラス（幅の上限など）
    #[prop(default = "")]
    class: &'static str,
    children: ChildrenFn,
) -> impl IntoView {
    let index = Memo::new(move |_| quiz.index());
    let total = Memo::new(move |_| quiz.len());
    let grades = Memo::new(move |_| {
        quiz.quiz
            .with(|q| q.as_ref().map(|q| q.grades.clone()).unwrap_or_default())
    });
    let current = Memo::new(move |_| grades.with(|g| g.get(index.get()).copied().flatten()));
    // 「分からない」を押した問題（×で決まり、付け直せない）
    let locked = Memo::new(move |_| quiz.gave_up_at(index.get()));
    // step のとき、行ける一番先の問題（まだ ○× のない最初の問題）
    let reach = Memo::new(move |_| {
        let t = total.get();
        if !step || peek {
            return t.saturating_sub(1);
        }
        grades.with(|g| {
            g.iter()
                .position(Option::is_none)
                .unwrap_or(t.saturating_sub(1))
        })
    });
    let can_finish = Memo::new(move |_| {
        if step {
            quiz.all_graded()
        } else {
            quiz.can_confirm()
        }
    });
    let saving = RwSignal::new(false);
    let error = RwSignal::new(String::new());

    let mark = move |correct: bool| {
        if locked.get_untracked() {
            return;
        }
        let i = index.get_untracked();
        let t = total.get_untracked();
        quiz.grade(i, correct);
        // 未採点の次の問題へ進む
        let g = grades.get_untracked();
        for k in 1..=t {
            let j = (i + k) % t;
            if g.get(j) == Some(&None) {
                quiz.go_to(j as isize);
                return;
            }
        }
    };

    let confirm_all = move || {
        saving.set(true);
        error.set(String::new());
        spawn(async move {
            let ok = if step {
                quiz.confirm_each().await
            } else {
                quiz.confirm().await
            };
            if ok {
                router::go(confirmed_route, false);
            } else {
                let e = quiz.save_error.get_untracked();
                if !e.is_empty() {
                    error.try_set(format!("保存できませんでした: {e}"));
                }
            }
            saving.try_set(false);
        });
    };

    // Enter: ○× を付けた問題で押す。1問ずつ採点は次の問題へ（最後なら結果を見る）。
    // まとめて採点は、全部付いていれば確定、まだなら次の問題へ
    let enter = move || {
        let i = index.get_untracked();
        let t = total.get_untracked();
        if peek {
            if i + 1 < t {
                quiz.go_to(i as isize + 1);
            } else if let Some(f) = on_finish {
                f.run(());
            }
            return;
        }
        if current.get_untracked().is_none() || saving.get_untracked() {
            return;
        }
        let has_next = i < reach.get_untracked();
        let cf = can_finish.get_untracked();
        if if step { !has_next && cf } else { cf } {
            confirm_all();
        } else if has_next {
            quiz.go_to(i as isize + 1);
        }
    };

    on_window_keydown(move |e| {
        if should_ignore_key(&e, false) {
            return;
        }
        let i = index.get_untracked() as isize;
        match e.key().as_str() {
            "o" | "1" => mark(true),
            "x" | "2" => mark(false),
            "ArrowRight" => quiz.go_to(i + 1),
            "ArrowLeft" => quiz.go_to(i - 1),
            "Enter" => {
                // ボタンにフォーカスがあっても、Enter は「進む」にする（2026-12-08 ユーザー要望）
                e.prevent_default();
                enter();
            }
            _ => {}
        }
    });

    let children = StoredValue::new(children);
    view! {
        <Show when=move || quiz.quiz.with(Option::is_some)>
            <div class=format!("flex h-dvh flex-col gap-3 p-3 pt-[max(0.75rem,env(safe-area-inset-top))] {class}")>
                <header class="flex flex-wrap items-center justify-between gap-2">
                    <div class="flex items-center gap-3">
                        {(step || peek)
                            .then_some(on_quit)
                            .flatten()
                            .map(|f| {
                                view! {
                                    <button class=btn::SMALL on:click=move |_| f.run(())>
                                        "中断"
                                    </button>
                                }
                            })}
                        <h1 class="text-lg font-bold">{if peek { "答え" } else if step { "答え合わせ" } else { "自己採点" }}</h1>
                        <span class="text-lg" data-testid="progress">
                            {move || format!("{} / {}", index.get() + 1, total.get())}
                        </span>
                    </div>
                    <nav class="flex flex-wrap gap-1" aria-label="問題の一覧">
                        {move || {
                            grades
                                .get()
                                .into_iter()
                                .enumerate()
                                .map(|(i, g)| {
                                    let ring = if i == index.get() { "ring-2 ring-stone-900" } else { "" };
                                    let color = match g {
                                        Some(true) => "border-emerald-600 bg-emerald-50 text-emerald-700",
                                        Some(false) => "border-red-600 bg-red-50 text-red-700",
                                        None => "border-stone-300 bg-white",
                                    };
                                    let mark = match g {
                                        Some(true) => "（○）",
                                        Some(false) => "（×）",
                                        None => "",
                                    };
                                    view! {
                                        <button
                                            class=format!("size-9 rounded-full border text-sm disabled:opacity-40 {ring} {color}")
                                            aria-label=format!("{}問目{mark}", i + 1)
                                            disabled={i > reach.get()}
                                            on:click=move |_| quiz.go_to(i as isize)
                                        >
                                            {match g {
                                                Some(true) => "○".to_string(),
                                                Some(false) => "×".to_string(),
                                                None => (i + 1).to_string(),
                                            }}
                                        </button>
                                    }
                                })
                                .collect_view()
                        }}
                    </nav>
                </header>

                {children.with_value(|c| c())}

                <footer class="flex flex-wrap items-center justify-between gap-3 pb-[env(safe-area-inset-bottom)]">
                    <button
                        class=btn::SMALL
                        disabled=move || index.get() == 0
                        on:click=move |_| quiz.go_to(index.get_untracked() as isize - 1)
                    >
                        "前へ"
                    </button>
                    {move || {
                        if locked.get() {
                            view! {
                                <p
                                    class="flex min-h-14 items-center gap-2 rounded-2xl border-2 border-red-600 bg-red-50 px-4 text-lg font-bold text-red-700"
                                    data-testid="gave-up"
                                >
                                    <span class="text-3xl" aria-hidden="true">
                                        "×"
                                    </span>
                                    "分からない"
                                </p>
                            }
                                .into_any()
                        } else {
                            view! {
                                <div class="flex gap-3">
                                    <button
                                        class=move || {
                                            if current.get() == Some(true) {
                                                "min-h-14 min-w-24 rounded-2xl border-2 text-3xl font-bold border-emerald-700 bg-emerald-600 text-white"
                                            } else {
                                                "min-h-14 min-w-24 rounded-2xl border-2 text-3xl font-bold border-emerald-600 bg-white text-emerald-700"
                                            }
                                        }
                                        aria-pressed=move || (current.get() == Some(true)).to_string()
                                        aria-label="正解（○）"
                                        on:click=move |_| mark(true)
                                    >
                                        "○"
                                    </button>
                                    <button
                                        class=move || {
                                            if current.get() == Some(false) {
                                                "min-h-14 min-w-24 rounded-2xl border-2 text-3xl font-bold border-red-700 bg-red-600 text-white"
                                            } else {
                                                "min-h-14 min-w-24 rounded-2xl border-2 text-3xl font-bold border-red-600 bg-white text-red-700"
                                            }
                                        }
                                        aria-pressed=move || (current.get() == Some(false)).to_string()
                                        aria-label="不正解（×）"
                                        on:click=move |_| mark(false)
                                    >
                                        "×"
                                    </button>
                                </div>
                            }
                                .into_any()
                        }
                    }}
                    // peek は下の「次の問題」で進むので出さない
                    <button
                        class=format!("{} {}", btn::SMALL, if peek { "invisible" } else { "" })
                        disabled=move || { index.get() >= reach.get() }
                        on:click=move |_| quiz.go_to(index.get_untracked() as isize + 1)
                    >
                        "次へ"
                    </button>
                    <div class="flex w-full justify-end">
                        {move || {
                            if peek {
                                if index.get() + 1 < total.get() {
                                    view! {
                                        <button class=btn::PRIMARY on:click=move |_| quiz.go_to(index.get_untracked() as isize + 1)>
                                            "次の問題"
                                        </button>
                                    }
                                        .into_any()
                                } else {
                                    view! {
                                        <button
                                            class=btn::PRIMARY
                                            on:click=move |_| {
                                                if let Some(f) = on_finish {
                                                    f.run(())
                                                }
                                            }
                                        >
                                            "採点へ進む"
                                        </button>
                                    }
                                        .into_any()
                                }
                            } else {
                                view! {
                                    <button
                                        class=btn::PRIMARY
                                        disabled=move || !can_finish.get() || saving.get()
                                        on:click=move |_| confirm_all()
                                    >
                                        {if step { "結果を見る" } else { "採点を確定" }}
                                    </button>
                                }
                                    .into_any()
                            }
                        }}
                    </div>
                    {move || {
                        let e = error.get();
                        (!e.is_empty()).then(|| view! { <p class="w-full text-red-700" role="alert">{e}</p> })
                    }}
                </footer>
            </div>
        </Show>
    }
}
