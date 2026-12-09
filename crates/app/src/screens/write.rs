//! 書いて答える画面（漢字・英単語の1問ずつの画面と、紙の小テスト）で共通の部分:
//! 手書きの取り消し・やり直し、キー操作、「次／採点へ進む／答え合わせ」、未記入の確認、中断の確認

use std::collections::HashMap;

use kakitori_core::ink::{ERASER_WIDTH, Op, Tool, clear_all, redo_step, undo_step};
use leptos::prelude::*;

use crate::components::quiz::MainButton;
use crate::components::{Dialog, btn};
use crate::dom::{InkShortcut, ink_shortcut, on_window_keydown, should_ignore_key};
use crate::state::quiz::HwQuiz;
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

/// 採点へ進む・中断する（未記入と中断の確認は FinishDialogs）
#[derive(Clone, Copy)]
pub struct Finish {
    quiz: HwQuiz,
    /// 採点の画面
    grading: Route,
    /// 中断・破棄したときに戻るホーム
    home: Route,
    blanks: RwSignal<Vec<usize>>,
    confirm_blank: RwSignal<bool>,
    pub confirm_quit: RwSignal<bool>,
}

impl Finish {
    pub fn new(quiz: HwQuiz, grading: Route, home: Route) -> Self {
        Finish {
            quiz,
            grading,
            home,
            blanks: RwSignal::new(Vec::new()),
            confirm_blank: RwSignal::new(false),
            confirm_quit: RwSignal::new(false),
        }
    }

    /// 採点へ進む。書いていない問題があれば先に確かめる（force なら確かめない）
    pub fn to_grading(self, force: bool) {
        let blanks = self.quiz.blanks();
        if !blanks.is_empty() && !force {
            self.blanks.set(blanks);
            self.confirm_blank.set(true);
            return;
        }
        self.confirm_blank.set(false);
        let (quiz, grading) = (self.quiz, self.grading);
        spawn(async move {
            quiz.finish().await;
            go(grading, false);
        });
    }
}

/// 「書いていない問題があります」と「中断しますか？」。
/// back_to_blank なら「戻って書く」で最初の未記入の問題へ移る（1問ずつの画面）
#[component]
pub fn FinishDialogs(finish: Finish, #[prop(optional)] back_to_blank: bool) -> impl IntoView {
    let Finish {
        quiz,
        home,
        blanks,
        confirm_blank,
        confirm_quit,
        ..
    } = finish;
    view! {
        <Dialog
            open=confirm_blank
            title="書いていない問題があります".to_string()
            actions=move || {
                view! {
                    <button
                        class=btn::SECONDARY
                        on:click=move |_| {
                            confirm_blank.set(false);
                            if back_to_blank {
                                quiz.go_to(blanks.with_untracked(|b| b.first().copied().unwrap_or(0)) as isize);
                            }
                        }
                    >
                        "戻って書く"
                    </button>
                    <button class=btn::PRIMARY on:click=move |_| finish.to_grading(true)>
                        "採点へ進む"
                    </button>
                }
            }
        >
            {move || {
                format!(
                    "{} が未記入です。このまま採点に進みますか？",
                    blanks.with(|b| b.iter().map(|i| format!("{}問目", i + 1)).collect::<Vec<_>>().join("、")),
                )
            }}
        </Dialog>
        <QuitDialog
            open=confirm_quit
            on_discard=move || {
                spawn(async move {
                    quiz.discard().await;
                    go(home, false);
                })
            }
            on_suspend=move || {
                spawn(async move {
                    quiz.suspend().await;
                    go(home, false);
                })
            }
        />
    }
}

/// 「中断しますか？」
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

/// 1問ずつ書く画面（漢字・英単語）の流れと手書き
#[derive(Clone, Copy)]
pub struct QuestionFlow {
    quiz: HwQuiz,
    pub pad: InkPad,
    pub finish: Finish,
    pub index: Memo<usize>,
    pub total: Memo<usize>,
    /// 今の問題の手書き
    pub ops: Memo<Vec<Op>>,
    pub redo: Memo<Vec<Op>>,
    /// 1問ずつ採点する回: 答え合わせをした問題は、その場で採点の画面にする
    pub each: Memo<bool>,
    /// 答え合わせ中か、「分からない」を押した問題（まとめて採点の回も、すぐ正しい答えを見せる）
    pub show_answer: Memo<bool>,
}

impl QuestionFlow {
    pub fn new(quiz: HwQuiz, grading: Route, home: Route) -> Self {
        let pad = InkPad::new();
        let index = Memo::new(move |_| quiz.index());
        QuestionFlow {
            quiz,
            pad,
            finish: Finish::new(quiz, grading, home),
            index,
            total: Memo::new(move |_| quiz.len()),
            ops: Memo::new(move |_| {
                quiz.inks
                    .with(|v| v.get(index.get()).cloned().unwrap_or_default())
            }),
            redo: Memo::new(move |_| pad.redo_of(index.get())),
            each: Memo::new(move |_| quiz.each()),
            show_answer: Memo::new(move |_| {
                quiz.revealed_at(index.get()) || quiz.gave_up_at(index.get())
            }),
        }
    }

    pub fn is_last(self) -> bool {
        self.index.get() + 1 == self.total.get()
    }

    /// 今の問題の手書きを変える
    pub fn set_ink(self, next: Vec<Op>, next_redo: Vec<Op>) {
        let i = self.index.get_untracked();
        self.quiz.set_ink(i, next);
        self.pad.set_redo(i, next_redo);
    }
    pub fn undo(self) {
        let (mut o, mut r) = (self.ops.get_untracked(), self.redo.get_untracked());
        undo_step(&mut o, &mut r);
        self.set_ink(o, r);
    }
    pub fn redo(self) {
        let (mut o, mut r) = (self.ops.get_untracked(), self.redo.get_untracked());
        redo_step(&mut o, &mut r);
        self.set_ink(o, r);
    }
    pub fn clear(self) {
        self.set_ink(clear_all(&self.ops.get_untracked()), vec![]);
    }

    pub fn go_to(self, i: isize) {
        self.quiz.go_to(i);
    }

    /// 下の大きいボタン・Enter: 答え合わせ（1問ずつ採点）、最後なら採点へ、ほかは次の問題
    pub fn advance(self) {
        let i = self.index.get_untracked();
        if self.each.get_untracked() {
            self.quiz.reveal(i);
        } else if i + 1 == self.total.get_untracked() {
            self.finish.to_grading(false);
        } else {
            self.quiz.go_to(i as isize + 1);
        }
    }

    pub fn main_button(self) -> MainButton {
        MainButton::new(
            Signal::derive(move || {
                if self.each.get() {
                    "答え合わせ".to_string()
                } else if self.is_last() {
                    "採点へ進む".to_string()
                } else {
                    "次".to_string()
                }
            }),
            move || self.advance(),
        )
        .arrow(Signal::derive(move || !self.each.get() && !self.is_last()))
        .aria_if_arrow("次の問題")
    }

    /// キー操作: Ctrl+Z / Ctrl+Y、← →、e で消しゴム、1問ずつ採点の回は Enter で答え合わせ
    pub fn keys(self) {
        on_window_keydown(move |e| {
            // 答え合わせ中のキーは GradingFrame が受ける
            if self.show_answer.get_untracked() || should_ignore_key(&e, true) {
                return;
            }
            let i = self.index.get_untracked() as isize;
            if let Some(s) = ink_shortcut(&e) {
                e.prevent_default();
                match s {
                    InkShortcut::Undo => self.undo(),
                    InkShortcut::Redo => self.redo(),
                }
            } else if e.ctrl_key() || e.meta_key() || e.alt_key() {
            } else if e.key() == "ArrowRight" {
                self.quiz.go_to(i + 1);
            } else if e.key() == "ArrowLeft" {
                self.quiz.go_to(i - 1);
            } else if e.key() == "e" {
                self.pad.toggle_tool();
            } else if e.key() == "Enter" && self.each.get_untracked() {
                // 1問ずつ採点: Enter で答え合わせ
                e.prevent_default();
                self.quiz.reveal(i as usize);
            }
        });
    }
}
