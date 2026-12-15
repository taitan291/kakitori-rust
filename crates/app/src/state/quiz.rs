//! 手書きの回の状態（漢字・英単語で共通。前の版の state/handwritten-quiz.svelte.ts、
//! state/kanji/quiz.svelte.ts、state/vocab/quiz.svelte.ts。設計計画書 4.2 state）。
//! 解答 → 自己採点 → 確定 の流れに、手書きの自動保存、中断・再開・破棄を足したもの

use crate::reactive::Rw;
use crate::reactive::*;
use kakitori_core::draft::{Draft, InputMethod, VocabDraft};
use kakitori_core::ink::{Op, Rect, compact_ops, has_ink, has_ink_in_rect};
use kakitori_core::quiz::{
    ConfirmResult, QuizPhase, QuizState, StartOptions, blank_indices, start_quiz,
};
use kakitori_core::time::now_iso;
use kakitori_core::types::{Mode, RangeSpec};
use kakitori_core::vocab::modes::{TestKind, TestMode};
use kakitori_core::vocab::paper::{VocabPaper, auto_grade};
use kakitori_core::vocab::records::{VocabAttempt, VocabRange, VocabSession};
use kakitori_core::vocab::sheet::SheetLayout;

use super::kanji::history;
use super::router::Route;
use super::settings::{settings, update_vocab_settings, vocab_settings};
use super::vocab::{VocabResult, vocab_history, vocab_result, words};
use crate::dom::{clear_timeout, new_id, set_timeout};
use crate::global;
use crate::storage::repos;

const SAVE_DELAY_MS: i32 = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuizKind {
    Kanji,
    Vocab,
}

/// 手書きの回の、画面の上での段階。None は回を開いていない
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuizStep {
    None,
    Answering,
    Grading,
    Confirmed,
}

/// 採点前の回（保存したもの）
#[derive(Debug, Clone, PartialEq)]
pub enum Pending {
    Kanji(Draft),
    Vocab(VocabDraft),
}

impl Pending {
    pub fn quiz(&self) -> &QuizState {
        match self {
            Pending::Kanji(d) => &d.quiz,
            Pending::Vocab(d) => &d.quiz,
        }
    }
}

#[derive(Clone, Copy)]
pub struct HwQuiz {
    pub kind: QuizKind,
    pub quiz: Rw<Option<QuizState>>,
    pub inks: Rw<Vec<Vec<Op>>>,
    /// 起動時に見つかった、または中断した採点前の回（再開 / 破棄を聞く）
    pub pending: Rw<Option<Pending>>,
    pub saving: Rw<bool>,
    pub save_error: Rw<String>,
    timer: StoredValue<Option<i32>>,
    // ---- 英単語だけ ----
    pub range: Rw<VocabRange>,
    pub methods: Rw<Vec<InputMethod>>,
    pub typed: Rw<Vec<String>>,
    pub paper_mode: Rw<TestMode>,
    pub kinds: Rw<Vec<TestKind>>,
    pub choices: Rw<Vec<Vec<i64>>>,
    /// 紙の小テストの紙面（仕様書 13.4.1）。None は1問ずつの画面
    pub sheet: Rw<Option<SheetLayout>>,
    /// 紙面全体の手書き（座標は紙の幅を 1 とする割合）
    pub page_ink: Rw<Vec<Op>>,
}

fn make(kind: QuizKind) -> HwQuiz {
    HwQuiz {
        kind,
        quiz: Rw::new(None),
        inks: Rw::new(Vec::new()),
        pending: Rw::new(None),
        saving: Rw::new(false),
        save_error: Rw::new(String::new()),
        timer: StoredValue::new(None),
        range: Rw::new(VocabRange { from: 1, to: 1 }),
        methods: Rw::new(Vec::new()),
        typed: Rw::new(Vec::new()),
        paper_mode: Rw::new(TestMode::Exam),
        kinds: Rw::new(Vec::new()),
        choices: Rw::new(Vec::new()),
        sheet: Rw::new(None),
        page_ink: Rw::new(Vec::new()),
    }
}

global!(
    pub fn kanji_quiz() -> HwQuiz {
        make(QuizKind::Kanji)
    }
);
global!(
    pub fn vocab_quiz() -> HwQuiz {
        make(QuizKind::Vocab)
    }
);

/// タブを閉じる・隠すときに保存しておく。最初に保存するとき（回を始めた・答えを書いたなど）に1回だけ登録する。
/// それまでは保存する変更がないので、起動のときに登録しなくてよい（保存の処理を最初に読む wasm に入れないため）
fn listen_visibility() {
    thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let f = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(|| {
        if crate::dom::document().visibility_state() == web_sys::VisibilityState::Hidden {
            super::spawn(kanji_quiz().save_now());
            super::spawn(vocab_quiz().save_now());
        }
    });
    let _ = crate::dom::document().add_event_listener_with_callback(
        "visibilitychange",
        wasm_bindgen::JsCast::unchecked_ref(f.as_ref()),
    );
    f.forget();
}

impl HwQuiz {
    fn is_vocab(self) -> bool {
        self.kind == QuizKind::Vocab
    }

    pub fn has_ink_at(self, i: usize) -> bool {
        self.inks.with(|v| v.get(i).is_some_and(|o| has_ink(o)))
    }

    /// 今の回の段階（画面の切り替えに使う）
    pub fn step(self) -> QuizStep {
        self.quiz.with(|q| match q.as_ref().map(|q| q.phase) {
            None => QuizStep::None,
            Some(QuizPhase::Answering) => QuizStep::Answering,
            Some(QuizPhase::Grading) => QuizStep::Grading,
            Some(QuizPhase::Confirmed) => QuizStep::Confirmed,
        })
    }

    /// 1問ずつ採点する回か
    pub fn each(self) -> bool {
        self.quiz.with(|q| q.as_ref().is_some_and(|q| q.is_each()))
    }

    /// 1問ずつ採点する回で、i 問目の答え合わせをしたか
    pub fn revealed_at(self, i: usize) -> bool {
        self.quiz
            .with(|q| q.as_ref().is_some_and(|q| q.is_revealed(i)))
    }

    /// i 問目に「分からない」を押したか
    pub fn gave_up_at(self, i: usize) -> bool {
        self.quiz
            .with(|q| q.as_ref().is_some_and(|q| q.is_gave_up(i)))
    }

    pub fn index(self) -> usize {
        self.quiz.with(|q| q.as_ref().map_or(0, |q| q.index))
    }

    pub fn len(self) -> usize {
        self.quiz.with(|q| q.as_ref().map_or(0, |q| q.len()))
    }

    pub fn question_id(self, i: usize) -> Option<String> {
        self.quiz
            .with(|q| q.as_ref().and_then(|q| q.question_ids.get(i).cloned()))
    }

    pub fn grade_at(self, i: usize) -> Option<bool> {
        self.quiz
            .with(|q| q.as_ref().and_then(|q| q.grades.get(i).copied().flatten()))
    }

    fn set_quiz_if_changed(self, next: QuizState) -> bool {
        let changed = self.quiz.with_untracked(|q| q.as_ref() != Some(&next));
        if changed {
            self.quiz.set(Some(next));
        }
        changed
    }

    /// i 問目を「分からない」にする（×で決め、正しい答えを見せる）
    pub fn give_up(self, index: usize) {
        let Some(next) = self
            .quiz
            .with_untracked(|q| q.as_ref().map(|q| q.give_up(index)))
        else {
            return;
        };
        if self.set_quiz_if_changed(next) {
            self.schedule_save();
        }
    }

    /// 全問に ○× が付いたか
    pub fn all_graded(self) -> bool {
        self.quiz
            .with(|q| q.as_ref().is_some_and(|q| q.all_graded()))
    }

    pub async fn check_pending(self) -> Result<(), String> {
        let p = match self.kind {
            QuizKind::Kanji => repos::load_kanji_draft().await?.map(Pending::Kanji),
            QuizKind::Vocab => repos::load_vocab_draft().await?.map(Pending::Vocab),
        };
        self.pending.set(p);
        Ok(())
    }

    pub fn resume_pending(self) {
        let Some(p) = self.pending.get_untracked() else {
            return;
        };
        match p {
            Pending::Kanji(d) => {
                self.quiz.set(Some(d.quiz));
                self.inks.set(d.inks);
            }
            Pending::Vocab(d) => {
                self.quiz.set(Some(d.quiz));
                self.inks.set(d.inks);
                self.range.set(d.range);
                self.methods.set(d.methods);
                self.typed.set(d.typed);
                self.paper_mode.set(d.paper_mode);
                self.kinds.set(d.kinds);
                self.choices.set(d.choices);
                self.sheet.set(d.sheet);
                self.page_ink.set(d.page_ink);
            }
        }
        self.pending.set(None);
    }

    pub async fn discard_pending(self) {
        self.pending.set(None);
        self.remove_draft().await;
    }

    async fn remove_draft(self) {
        let _ = match self.kind {
            QuizKind::Kanji => repos::delete_kanji_draft().await,
            QuizKind::Vocab => repos::delete_vocab_draft().await,
        };
    }

    /// 新しい回を始める（前の回の保存は上書きする）。each は1問ずつ採点するか
    fn begin(self, question_ids: Vec<String>, mode: Mode, range: Option<RangeSpec>, each: bool) {
        self.cancel_timer();
        self.pending.set(None);
        let n = question_ids.len();
        self.quiz.set(start_quiz(StartOptions {
            session_id: new_id(),
            mode,
            started_at: now_iso(),
            question_ids,
            range,
            each,
        }));
        self.inks.set(vec![Vec::new(); n]);
    }

    /// 漢字の回を始める
    pub async fn start_kanji(
        self,
        question_ids: Vec<String>,
        mode: Mode,
        range: Option<RangeSpec>,
    ) {
        self.begin(
            question_ids,
            mode,
            range,
            settings().with_untracked(|s| s.grade_each),
        );
        self.save_now().await;
    }

    /// 英単語のテストを始める。quiz の mode は「normal（範囲から）/ review（復習リストから）」の意味で使う
    pub async fn start_vocab(
        self,
        paper: &VocabPaper,
        range: VocabRange,
        review: bool,
        sheet: Option<SheetLayout>,
    ) {
        let ids: Vec<String> = paper.numbers.iter().map(|n| n.to_string()).collect();
        let n = ids.len();
        // 紙面に書く小テストは最後にまとめて採点する
        let each = sheet.is_none() && settings().with_untracked(|s| s.grade_each);
        self.begin(
            ids,
            if review { Mode::Review } else { Mode::Normal },
            None,
            each,
        );
        self.range.set(range);
        self.paper_mode.set(paper.mode);
        self.kinds.set(paper.kinds.clone());
        self.choices.set(paper.choices.clone());
        // 紙面に書くときは手書きだけ
        let method = if sheet.is_some() {
            InputMethod::Ink
        } else {
            vocab_settings().with_untracked(|s| s.write_input)
        };
        self.sheet.set(sheet);
        self.page_ink.set(Vec::new());
        self.methods.set(vec![method; n]);
        self.typed.set(vec![String::new(); n]);
        self.save_now().await;
    }

    pub fn set_ink(self, index: usize, ops: Vec<Op>) {
        self.inks.update(|v| {
            if index < v.len() {
                v[index] = ops;
            }
        });
        self.schedule_save();
    }

    pub fn go_to(self, index: isize) {
        let Some(next) = self
            .quiz
            .with_untracked(|q| q.as_ref().map(|q| q.go_to(index)))
        else {
            return;
        };
        self.quiz.set(Some(next));
        self.schedule_save();
    }

    /// i 問目に答えたか（英単語はキーボードの答え・紙面も見る）
    pub fn is_answered(self, i: usize) -> bool {
        if self.is_vocab() {
            let rect = self
                .sheet
                .with(|s| s.as_ref().and_then(|s| s.answers.get(i).cloned()));
            if let Some(r) = rect {
                return self.page_ink.with(|p| has_ink_in_rect(p, &Rect::from(r)));
            }
            if self.methods.with(|m| m.get(i) == Some(&InputMethod::Type)) {
                return self.typed.with(|t| {
                    t.get(i)
                        .is_some_and(|s| !kakitori_core::text::js_trim(s).is_empty())
                });
            }
        }
        self.has_ink_at(i)
    }

    /// 何も答えていない問題の位置
    pub fn blanks(self) -> Vec<usize> {
        let n = self.len();
        blank_indices(
            &(0..n)
                .map(|i| self.is_answered(i) || self.gave_up_at(i))
                .collect::<Vec<_>>(),
        )
    }

    /// 1問ずつ採点する回で、i 問目の答え合わせをする
    pub fn reveal(self, index: usize) {
        let Some(q) = self.quiz.get_untracked() else {
            return;
        };
        let next = q.reveal(index);
        if next == q {
            return;
        }
        // キーボードの答えなど、自動で判定できるものは ○× を付けておく（付け直せる）
        let next = match self.auto_grade_at(index) {
            Some(g) => next.grade(index, g),
            None => next,
        };
        self.quiz.set(Some(next));
        self.schedule_save();
    }

    /// 1問ずつ採点する回を、全問に ○× が付いたあとで確定する（採点画面は通らない）
    pub async fn confirm_each(self) -> bool {
        let Some(q) = self.quiz.get_untracked() else {
            return false;
        };
        if !q.is_each() || !q.all_graded() {
            return false;
        }
        self.quiz.set(Some(q.finish()));
        self.confirm().await
    }

    /// 解答を終えて採点に進む
    pub async fn finish(self) {
        let Some(q) = self.quiz.get_untracked() else {
            return;
        };
        let q = self.after_finish(q.finish());
        self.quiz.set(Some(q));
        self.save_now().await;
    }

    /// キーボードで答えた問題は自動で○×を付ける（採点画面で付け直せる）。
    /// C（意味）で訳と一致しなかったものは付けずに残す
    fn after_finish(self, mut q: QuizState) -> QuizState {
        if !self.is_vocab() {
            return q;
        }
        for i in 0..q.len() {
            // 1問ずつ採点した回などで、もう ○× が付いている問題はそのまま
            if q.grades[i].is_some() {
                continue;
            }
            if let Some(g) = self.auto_grade_at(i) {
                q = q.grade(i, g);
            }
        }
        // まだ○×のない最初の問題から採点する（全部付いていれば1問目）
        let first = q.grades.iter().position(Option::is_none).unwrap_or(0);
        q.go_to(first as isize)
    }

    /// キーボードで答えた問題の自動の ○×（判定できなければ None。手書きは None）
    fn auto_grade_at(self, i: usize) -> Option<bool> {
        if !self.is_vocab()
            || self
                .methods
                .with_untracked(|m| m.get(i) != Some(&InputMethod::Type))
        {
            return None;
        }
        let id = self.question_id(i).unwrap_or_default();
        match words().get_untracked(&id) {
            Some(w) => auto_grade(
                &w,
                self.kind_at(i),
                &self
                    .typed
                    .with_untracked(|t| t.get(i).cloned().unwrap_or_default()),
            ),
            None => Some(false),
        }
    }

    pub fn grade(self, index: usize, correct: bool) {
        let Some(next) = self
            .quiz
            .with_untracked(|q| q.as_ref().map(|q| q.grade(index, correct)))
        else {
            return;
        };
        self.quiz.set(Some(next));
        self.schedule_save();
    }

    pub fn can_confirm(self) -> bool {
        self.quiz
            .with(|q| q.as_ref().is_some_and(|q| q.can_confirm()))
    }

    /// 採点が終わっていない回（中断中を含む）があるか
    pub fn has_unfinished(self) -> bool {
        self.quiz
            .with(|q| q.as_ref().is_some_and(|q| q.phase != QuizPhase::Confirmed))
            || self.pending.with(Option::is_some)
    }

    /// 採点を確定する。記録を足し、手書きを消す
    pub async fn confirm(self) -> bool {
        let Some(q) = self.quiz.get_untracked() else {
            return false;
        };
        let Some(r) = q.confirm(&now_iso(), new_id) else {
            return false;
        };
        self.cancel_timer();
        if let Err(e) = self.commit(&r).await {
            self.save_error.set(e);
            return false;
        }
        // 漢字は確定したあとも回を残して結果画面に出す。英単語は結果を別に持つ
        self.quiz
            .set(if self.is_vocab() { None } else { Some(r.state) });
        self.inks.set(Vec::new());
        self.reset_extras();
        true
    }

    async fn commit(self, r: &ConfirmResult) -> Result<(), String> {
        match self.kind {
            QuizKind::Kanji => {
                history()
                    .commit(r.session.clone(), r.attempts.clone())
                    .await
            }
            QuizKind::Vocab => {
                let review = r.state.mode == Mode::Review;
                let paper_mode = self.paper_mode.get_untracked();
                let range = self.range.get_untracked();
                let session = VocabSession {
                    id: r.session.id.clone(),
                    started_at: r.session.started_at.clone(),
                    finished_at: r.session.finished_at.clone(),
                    mode: paper_mode.mode(),
                    count: r.session.count,
                    range,
                    review,
                    extra: Default::default(),
                };
                // 解答の記録のモードは問題の形（A・B・C）。手書きかキーボードかは分けない
                let attempts: Vec<VocabAttempt> = r
                    .attempts
                    .iter()
                    .enumerate()
                    .map(|(i, a)| VocabAttempt {
                        id: a.id.clone(),
                        question_id: a.question_id.clone(),
                        session_id: a.session_id.clone(),
                        mode: self.kind_at(i).mode(),
                        correct: a.correct,
                        answered_at: a.answered_at.clone(),
                        extra: Default::default(),
                    })
                    .collect();
                vocab_history().commit(session, attempts).await?;
                vocab_result().set(Some(VocabResult {
                    mode: paper_mode.mode(),
                    range,
                    review,
                    numbers: r
                        .state
                        .question_ids
                        .iter()
                        .filter_map(|s| s.parse().ok())
                        .collect(),
                    wrong: r
                        .state
                        .wrong_question_ids()
                        .iter()
                        .filter_map(|s| s.parse().ok())
                        .collect(),
                }));
                Ok(())
            }
        }
    }

    /// 中断して、あとで再開できるようにする
    pub async fn suspend(self) {
        if self.quiz.with_untracked(Option::is_none) {
            return;
        }
        self.save_now().await;
        self.pending.set(self.snapshot());
        self.close();
    }

    /// 画面に出している回を閉じる（保存は消さない。結果画面から戻るときやクリアの後）
    pub fn close(self) {
        self.cancel_timer();
        self.quiz.set(None);
        self.inks.set(Vec::new());
        self.reset_extras();
    }

    /// 回を破棄する（統計に記録しない）。中断中の回も消える
    pub async fn discard(self) {
        self.close();
        self.pending.set(None);
        self.remove_draft().await;
    }

    fn reset_extras(self) {
        if !self.is_vocab() {
            return;
        }
        self.methods.set(Vec::new());
        self.typed.set(Vec::new());
        self.kinds.set(Vec::new());
        self.choices.set(Vec::new());
        self.sheet.set(None);
        self.page_ink.set(Vec::new());
    }

    pub fn schedule_save(self) {
        listen_visibility();
        self.cancel_timer();
        let id = set_timeout(SAVE_DELAY_MS, move || super::spawn(self.save_now()));
        self.timer.set_value(Some(id));
    }

    fn cancel_timer(self) {
        if let Some(t) = self.timer.try_update_value(Option::take).flatten() {
            clear_timeout(t);
        }
    }

    fn snapshot(self) -> Option<Pending> {
        let quiz = self.quiz.get_untracked()?;
        let inks = self.inks.get_untracked();
        let saved_at = now_iso();
        Some(match self.kind {
            QuizKind::Kanji => Pending::Kanji(Draft {
                quiz,
                inks,
                saved_at,
            }),
            QuizKind::Vocab => Pending::Vocab(VocabDraft {
                quiz,
                inks,
                saved_at,
                range: self.range.get_untracked(),
                methods: self.methods.get_untracked(),
                typed: self.typed.get_untracked(),
                paper_mode: self.paper_mode.get_untracked(),
                kinds: self.kinds.get_untracked(),
                choices: self.choices.get_untracked(),
                sheet: self.sheet.get_untracked(),
                page_ink: self.page_ink.get_untracked(),
            }),
        })
    }

    pub async fn save_now(self) {
        listen_visibility();
        self.cancel_timer();
        if self
            .quiz
            .with_untracked(|q| q.as_ref().is_none_or(|q| q.phase == QuizPhase::Confirmed))
        {
            return;
        }
        self.saving.set(true);
        let r = match self.snapshot() {
            Some(Pending::Kanji(mut d)) => {
                d.inks = d.inks.iter().map(|o| compact_ops(o)).collect();
                repos::save_kanji_draft(&d).await
            }
            Some(Pending::Vocab(mut d)) => {
                d.inks = d.inks.iter().map(|o| compact_ops(o)).collect();
                d.page_ink = compact_ops(&d.page_ink);
                repos::save_vocab_draft(&d).await
            }
            None => Ok(()),
        };
        match r {
            Ok(()) => self.save_error.set(String::new()),
            Err(e) => self.save_error.set(e),
        }
        self.saving.set(false);
    }

    // ---- 英単語だけ ----

    pub fn set_page_ink(self, ops: Vec<Op>) {
        self.page_ink.set(ops);
        self.schedule_save();
    }

    /// 紙面をやめて1問ずつの画面で解く（紙面にまだ何も書いていないときだけ）
    pub fn use_cards(self) {
        if self.sheet.with_untracked(Option::is_none)
            || self.page_ink.with_untracked(|p| !p.is_empty())
        {
            return;
        }
        self.sheet.set(None);
        self.schedule_save();
    }

    pub fn kind_at(self, i: usize) -> TestKind {
        self.kinds
            .with_untracked(|k| k.get(i).copied().unwrap_or(TestKind::Tfill))
    }

    pub fn kind_at_tracked(self, i: usize) -> TestKind {
        self.kinds
            .with(|k| k.get(i).copied().unwrap_or(TestKind::Tfill))
    }

    /// i 問目の答え方を変える。次の問題からもこの答え方で始める
    pub fn set_method(self, index: usize, method: InputMethod) {
        let n = self.methods.with_untracked(Vec::len);
        let mut methods = self.methods.get_untracked();
        for (i, m) in methods.iter_mut().enumerate().take(n).skip(index) {
            // まだ何も答えていない後の問題も同じ答え方にそろえる
            let empty = !untrack(|| self.has_ink_at(i))
                && self
                    .typed
                    .with_untracked(|t| t.get(i).is_none_or(String::is_empty));
            if i == index || empty {
                *m = method;
            }
        }
        self.methods.set(methods);
        if vocab_settings().with_untracked(|s| s.write_input) != method {
            update_vocab_settings(|s| s.write_input = method);
        }
        self.schedule_save();
    }

    pub fn set_typed(self, index: usize, text: String) {
        self.typed.update(|t| {
            if index < t.len() {
                t[index] = text;
            }
        });
        self.schedule_save();
    }

    /// 今の回の状態に合う画面
    pub fn route(self) -> Route {
        let step = self.step();
        match self.kind {
            QuizKind::Kanji => match step {
                QuizStep::Answering => Route::Answer,
                QuizStep::Grading => Route::Grading,
                QuizStep::Confirmed => Route::Result,
                QuizStep::None => Route::Home,
            },
            QuizKind::Vocab => match step {
                QuizStep::Answering => {
                    if self.sheet.with(Option::is_some) {
                        Route::EnSheet
                    } else {
                        Route::EnWrite
                    }
                }
                QuizStep::Grading => Route::EnGrade,
                _ => Route::En,
            },
        }
    }
}
