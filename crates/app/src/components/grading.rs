//! 自己採点の枠（漢字・英単語で共通。前の版の GradingFrame.svelte。仕様書 4.1、13.4）。
//! 上に何問目かと○×の一覧、下に 前へ・○・×・次へ・採点を確定。
//! 真ん中（正しい答えと自分の手書き）は各画面が children で渡す。
//! キー: o / 1 = ○、x / 2 = ×、← → で前後。Enter は ○× を付けた問題で次へ・確定。
//! step のときは、1問ずつ採点する回の答え合わせ（解答の途中）。まだ答えていない先の問題には進めず、
//! 全問に ○× が付いたら「結果を見る」で確定する。
//! peek のときは、まとめて採点する回の解答中に「分からない」を押した問題の答えを見せる（○× はもう×で決まり）。
//! 「分からない」を押した問題は、どの場合も ○× を付け直せない

use std::rc::Rc;

use crate::reactive::{Callback, Rw, memo};

use super::btn;
use crate::dom::{on_window_keydown, should_ignore_key};
use crate::state::quiz::HwQuiz;
use crate::state::router::{self, Route};
use crate::state::spawn;
use crate::view::{View, el, show};

/// 自己採点の枠の設定
pub struct GradingFrame {
    pub quiz: HwQuiz,
    /// 採点を確定して記録したあとに移る画面（結果画面）。
    /// 確定の途中でこの枠が消えても（回の状態が変わって画面が移っても）必ず移る
    pub confirmed_route: Route,
    /// 1問ずつ採点する回の答え合わせとして出す
    pub step: bool,
    /// まとめて採点する回の解答中に、「分からない」を押した問題の答えを見せる
    pub peek: bool,
    /// peek の最後の問題で「採点へ進む」を押したとき
    pub on_finish: Option<Callback<()>>,
    /// 中断のボタンを押したとき（step・peek のときだけ出す）
    pub on_quit: Option<Callback<()>>,
    /// 一番外の枠に足すクラス（幅の上限など）
    pub class: &'static str,
}

impl GradingFrame {
    pub fn new(quiz: HwQuiz, confirmed_route: Route) -> Self {
        GradingFrame {
            quiz,
            confirmed_route,
            step: false,
            peek: false,
            on_finish: None,
            on_quit: None,
            class: "",
        }
    }
}

pub fn grading_frame(p: GradingFrame, children: impl Fn() -> View + 'static) -> View {
    let GradingFrame {
        quiz,
        confirmed_route,
        step,
        peek,
        on_finish,
        on_quit,
        class,
    } = p;
    let index = memo(move || quiz.index());
    let total = memo(move || quiz.len());
    let grades = memo(move || {
        quiz.quiz
            .with(|q| q.as_ref().map(|q| q.grades.clone()).unwrap_or_default())
    });
    let current = memo(move || grades.with(|g| g.get(index.get()).copied().flatten()));
    // 「分からない」を押した問題（×で決まり、付け直せない）
    let locked = memo(move || quiz.gave_up_at(index.get()));
    // step のとき、行ける一番先の問題（まだ ○× のない最初の問題）
    let reach = memo(move || {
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
    let can_finish = memo(move || {
        if step {
            quiz.all_graded()
        } else {
            quiz.can_confirm()
        }
    });
    let saving = Rw::new(false);
    let error = Rw::new(String::new());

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
    let f1 = on_finish.clone();
    let enter = move || {
        let i = index.get_untracked();
        let t = total.get_untracked();
        if peek {
            if i + 1 < t {
                quiz.go_to(i as isize + 1);
            } else if let Some(f) = &f1 {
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

    let children = Rc::new(children);
    show(
        move || quiz.quiz.with(Option::is_some),
        move || {
            let (on_quit, on_finish, children) =
                (on_quit.clone(), on_finish.clone(), children.clone());
            el("div")
                .class(&format!(
                    "flex h-dvh flex-col gap-3 p-3 pt-[max(0.75rem,env(safe-area-inset-top))] {class}"
                ))
                .child(
                    el("header")
                        .class("flex flex-wrap items-center justify-between gap-2")
                        .child(
                            el("div")
                                .class("flex items-center gap-3")
                                .child((step || peek).then_some(on_quit).flatten().map(|f| {
                                    el("button")
                                        .class(btn::SMALL)
                                        .on("click", move |_| f.run(()))
                                        .text("中断")
                                }))
                                .child(el("h1").class("text-lg font-bold").text(if peek {
                                    "答え"
                                } else if step {
                                    "答え合わせ"
                                } else {
                                    "自己採点"
                                }))
                                .child(
                                    el("span")
                                        .class("text-lg")
                                        .attr("data-testid", "progress")
                                        .dyn_text(move || format!("{} / {}", index.get() + 1, total.get())),
                                ),
                        )
                        .child(
                            el("nav")
                                .class("flex flex-wrap gap-1")
                                .attr("aria-label", "問題の一覧")
                                .dyn_view(move || {
                                    let idx = index.get();
                                    let reach = reach.get();
                                    View::Many(
                                        grades
                                            .get()
                                            .into_iter()
                                            .enumerate()
                                            .map(|(i, g)| {
                                                let ring = if i == idx { "ring-2 ring-stone-900" } else { "" };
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
                                                el("button")
                                                    .class(&format!(
                                                        "size-9 rounded-full border text-sm disabled:opacity-40 {ring} {color}"
                                                    ))
                                                    .attr("aria-label", &format!("{}問目{mark}", i + 1))
                                                    .bool_attr("disabled", i > reach)
                                                    .on("click", move |_| quiz.go_to(i as isize))
                                                    .text(&match g {
                                                        Some(true) => "○".to_string(),
                                                        Some(false) => "×".to_string(),
                                                        None => (i + 1).to_string(),
                                                    })
                                                    .into()
                                            })
                                            .collect(),
                                    )
                                }),
                        ),
                )
                .child(children())
                .child(
                    el("footer")
                        .class("flex flex-wrap items-center justify-between gap-3 pb-[env(safe-area-inset-bottom)]")
                        .child(
                            el("button")
                                .class(btn::SMALL)
                                .dyn_bool_attr("disabled", move || index.get() == 0)
                                .on("click", move |_| quiz.go_to(index.get_untracked() as isize - 1))
                                .text("前へ"),
                        )
                        .dyn_view(move || {
                            if locked.get() {
                                el("p")
                                    .class("flex min-h-14 items-center gap-2 rounded-2xl border-2 border-red-600 bg-red-50 px-4 text-lg font-bold text-red-700")
                                    .attr("data-testid", "gave-up")
                                    .child(el("span").class("text-3xl").attr("aria-hidden", "true").text("×"))
                                    .text("分からない")
                                    .into()
                            } else {
                                el("div")
                                    .class("flex gap-3")
                                    .child(
                                        el("button")
                                            .dyn_class(move || {
                                                if current.get() == Some(true) {
                                                    "min-h-14 min-w-24 rounded-2xl border-2 text-3xl font-bold border-emerald-700 bg-emerald-600 text-white"
                                                } else {
                                                    "min-h-14 min-w-24 rounded-2xl border-2 text-3xl font-bold border-emerald-600 bg-white text-emerald-700"
                                                }
                                                .to_string()
                                            })
                                            .dyn_attr("aria-pressed", move || Some((current.get() == Some(true)).to_string()))
                                            .attr("aria-label", "正解（○）")
                                            .on("click", move |_| mark(true))
                                            .text("○"),
                                    )
                                    .child(
                                        el("button")
                                            .dyn_class(move || {
                                                if current.get() == Some(false) {
                                                    "min-h-14 min-w-24 rounded-2xl border-2 text-3xl font-bold border-red-700 bg-red-600 text-white"
                                                } else {
                                                    "min-h-14 min-w-24 rounded-2xl border-2 text-3xl font-bold border-red-600 bg-white text-red-700"
                                                }
                                                .to_string()
                                            })
                                            .dyn_attr("aria-pressed", move || Some((current.get() == Some(false)).to_string()))
                                            .attr("aria-label", "不正解（×）")
                                            .on("click", move |_| mark(false))
                                            .text("×"),
                                    )
                                    .into()
                            }
                        })
                        // peek は下の「次の問題」で進むので出さない
                        .child(
                            el("button")
                                .class(&format!("{} {}", btn::SMALL, if peek { "invisible" } else { "" }))
                                .dyn_bool_attr("disabled", move || index.get() >= reach.get())
                                .on("click", move |_| quiz.go_to(index.get_untracked() as isize + 1))
                                .text("次へ"),
                        )
                        .child(el("div").class("flex w-full justify-end").dyn_view(move || {
                            if peek {
                                if index.get() + 1 < total.get() {
                                    el("button")
                                        .class(btn::PRIMARY)
                                        .on("click", move |_| quiz.go_to(index.get_untracked() as isize + 1))
                                        .text("次の問題")
                                        .into()
                                } else {
                                    let f = on_finish.clone();
                                    el("button")
                                        .class(btn::PRIMARY)
                                        .on("click", move |_| {
                                            if let Some(f) = &f {
                                                f.run(())
                                            }
                                        })
                                        .text("採点へ進む")
                                        .into()
                                }
                            } else {
                                el("button")
                                    .class(btn::PRIMARY)
                                    .dyn_bool_attr("disabled", move || !can_finish.get() || saving.get())
                                    .on("click", move |_| confirm_all())
                                    .text(if step { "結果を見る" } else { "採点を確定" })
                                    .into()
                            }
                        }))
                        .dyn_view(move || {
                            let e = error.get();
                            (!e.is_empty())
                                .then(|| el("p").class("w-full text-red-700").attr("role", "alert").text(&e))
                                .into()
                        }),
                )
                .into()
        },
    )
}
