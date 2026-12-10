//! 新しい手書きの回を始める窓口（漢字・英単語で共通。前の版の state/launcher.svelte.ts）。
//! 採点が終わっていない回があれば、破棄してよいかを先に聞く（仕様書 4.4、13.4）。
//! 確認のダイアログは App が waiting を見て出す

use crate::reactive::Rw;
use kakitori_core::types::{Mode, RangeSpec};
use kakitori_core::vocab::paper::VocabPaper;
use kakitori_core::vocab::records::VocabRange;
use kakitori_core::vocab::sheet::SheetLayout;
use leptos::prelude::*;

use super::quiz::{HwQuiz, QuizKind, kanji_quiz, vocab_quiz};
use super::router::{Route, go};
use super::spawn;
use crate::global;

/// 途中の回を破棄してよいと決まったあとに行うこと
pub type Action = Box<dyn FnOnce()>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waiting {
    pub quiz: QuizKind,
    /// ダイアログで回を呼ぶ名前（漢字: 回、英単語: テスト）
    pub noun: &'static str,
}

#[derive(Clone, Copy)]
pub struct Launcher {
    pub waiting: Rw<Option<Waiting>>,
    action: StoredValue<Option<Action>, LocalStorage>,
}

global!(
    pub fn launcher() -> Launcher {
        Launcher {
            waiting: Rw::new(None),
            action: StoredValue::new_local(None),
        }
    }
);

fn quiz_of(k: QuizKind) -> HwQuiz {
    match k {
        QuizKind::Kanji => kanji_quiz(),
        QuizKind::Vocab => vocab_quiz(),
    }
}

impl Launcher {
    /// 漢字の回を始める
    pub fn launch(self, question_ids: Vec<String>, mode: Mode, range: Option<RangeSpec>) {
        if question_ids.is_empty() {
            return;
        }
        self.before_new_quiz(Box::new(move || {
            spawn(async move {
                kanji_quiz().start_kanji(question_ids, mode, range).await;
                go(Route::Answer, false);
            })
        }));
    }

    /// 英単語のテストを始める
    pub fn launch_vocab(
        self,
        paper: VocabPaper,
        range: VocabRange,
        review: bool,
        sheet: Option<SheetLayout>,
    ) {
        if paper.numbers.is_empty() {
            return;
        }
        self.when_free(
            QuizKind::Vocab,
            "テスト",
            Box::new(move || {
                spawn(async move {
                    let q = vocab_quiz();
                    q.start_vocab(&paper, range, review, sheet).await;
                    go(untrack(|| q.route()), false);
                })
            }),
        );
    }

    /// 新しい漢字の回につながる操作（「練習してから復習する」など）を、途中の回の確認をしてから行う
    pub fn before_new_quiz(self, action: Action) {
        self.when_free(QuizKind::Kanji, "回", action);
    }

    /// quiz に採点前の回がなければすぐに、あれば破棄してよいかを聞いてから action を行う
    pub fn when_free(self, quiz: QuizKind, noun: &'static str, action: Action) {
        if untrack(|| quiz_of(quiz).has_unfinished()) {
            self.action.set_value(Some(action));
            self.waiting.set(Some(Waiting { quiz, noun }));
            return;
        }
        action();
    }

    /// 途中の回を破棄して進める
    pub fn confirm(self) {
        let w = self.waiting.get_untracked();
        self.waiting.set(None);
        let action = self.action.try_update_value(Option::take).flatten();
        let Some(w) = w else { return };
        spawn(async move {
            quiz_of(w.quiz).discard().await;
            if let Some(a) = action {
                a();
            }
        });
    }

    pub fn cancel(self) {
        if self.waiting.get_untracked().is_some() {
            self.waiting.set(None);
        }
        self.action.set_value(None);
    }
}
