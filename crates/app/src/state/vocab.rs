//! 英単語のデータ・解答記録・結果・手書き以外のモードの回（前の版の state/vocab/*）

use crate::reactive::memo;
use std::cell::RefCell;
use std::collections::HashMap;

use futures::FutureExt;
use futures::future::{LocalBoxFuture, Shared};

use kakitori_core::backup::MergePlan;
use kakitori_core::config::GRADUATE_STREAK;
use kakitori_core::platform::now_ms;
use kakitori_core::random::{MathRandom, shuffle};
use kakitori_core::review::{ReviewList, compute_review};
use kakitori_core::test_index::{
    CocetTest, TestPicks, cocet_test_words, picked_tests, picked_words, picks_label,
};
use kakitori_core::time::to_local_iso;
use kakitori_core::vocab::modes::{VocabMode, choice_direction};
use kakitori_core::vocab::records::{VocabAttempt, VocabRange, VocabSession, sanitize_vocab_range};
use kakitori_core::vocab::words::{
    Word, blank_info, is_typed_correct, make_choices, normalize_answer, normalize_typed,
    parse_words, spellings_by_meaning,
};
use leptos::prelude::*;

use super::LoadStatus;
use super::data::{FetchError, fetch_data, load_test_index};
use super::settings::vocab_settings;
use crate::dom::{console_warn, new_id};
use crate::global;
use crate::storage::repos;

/// 英単語のデータの取得と保持。英単語の画面を開いたときに読み込む
#[derive(Clone, Copy)]
pub struct VocabWords {
    pub status: RwSignal<LoadStatus>,
    pub list: RwSignal<Vec<Word>>,
    /// 番号 → list の位置
    by_n: Memo<HashMap<i64, usize>>,
    /// 同じ訳を持つ単語のつづり（タイピングの正解）
    pub spellings: Memo<HashMap<String, Vec<String>>>,
    pub max: Memo<i64>,
    /// COCET のテスト（新しい順。仕様書 9.6）
    pub tests: RwSignal<Vec<CocetTest>>,
}

/// 範囲の単語と説明
#[derive(Debug, Clone, PartialEq)]
pub struct VocabSelection {
    /// 範囲をテストから選んでいるときの、選んだテスト（新しい順）。番号で指定なら空
    pub tests: Vec<CocetTest>,
    /// 範囲の単語（番号順）
    pub words: Vec<Word>,
    /// 範囲の説明（例: "1〜25"、"2026年 2年 後期期末 第1回（12月8日）"）
    pub label: String,
}

global!(
    pub fn words() -> VocabWords {
        let list = RwSignal::new(Vec::<Word>::new());
        VocabWords {
            status: RwSignal::new(LoadStatus::Idle),
            list,
            by_n: memo(move || {
                list.with(|l| l.iter().enumerate().map(|(i, w)| (w.n, i)).collect())
            }),
            spellings: memo(move || list.with(|l| spellings_by_meaning(l))),
            max: memo(move || list.with(|l| l.iter().map(|w| w.n).max().unwrap_or(0).max(0))),
            tests: RwSignal::new(Vec::new()),
        }
    }
);

impl VocabWords {
    pub async fn load(self) {
        let s = self.status.get_untracked();
        if s == LoadStatus::Loading || s == LoadStatus::Ready {
            return;
        }
        self.status.set(LoadStatus::Loading);
        let raw = fetch_data("/data/vocab.json").await;
        let index = load_test_index().await;
        match raw {
            Ok(raw) => {
                let r = parse_words(&raw);
                if !r.errors.is_empty() {
                    console_warn(&format!("英単語のデータのエラー: {:?}", r.errors));
                }
                self.list.set(r.words);
                self.tests.set(index.coset);
                self.status.set(LoadStatus::Ready);
            }
            Err(FetchError::Login) => {}
            Err(FetchError::Other(m)) => self.status.set(LoadStatus::Error(m)),
        }
    }

    pub fn get(self, id: &str) -> Option<Word> {
        self.get_n(id.parse().ok()?)
    }

    pub fn get_untracked(self, id: &str) -> Option<Word> {
        untrack(|| self.get(id))
    }

    pub fn get_n(self, n: i64) -> Option<Word> {
        self.by_n.with(|m| {
            self.list
                .with(|l| m.get(&n).and_then(|&i| l.get(i)).cloned())
        })
    }

    pub fn get_n_untracked(self, n: i64) -> Option<Word> {
        untrack(|| self.get_n(n))
    }

    pub fn find_test(self, id: Option<&str>) -> Option<CocetTest> {
        let id = id?;
        self.tests
            .with(|ts| ts.iter().find(|t| t.info.id == id).cloned())
    }

    fn lookup(self, ns: Vec<i64>) -> Vec<Word> {
        self.by_n.with(|m| {
            self.list.with(|l| {
                ns.into_iter()
                    .filter_map(|n| m.get(&n).and_then(|&i| l.get(i)).cloned())
                    .collect()
            })
        })
    }

    /// テストの小テストの単語（番号順）。quizzes が None ならすべての小テスト
    pub fn in_test(self, test: &CocetTest, quizzes: Option<&[String]>) -> Vec<Word> {
        self.lookup(cocet_test_words(test, quizzes))
    }

    /// テストから選んだ単語（番号順。仕様書 9.6）
    pub fn in_picks(self, picks: &TestPicks) -> Vec<Word> {
        let ns = self.tests.with(|ts| picked_words(ts, picks));
        self.lookup(ns)
    }

    /// 設定に保存した範囲（ホームで選んだもの）の単語
    pub fn selected(self) -> VocabSelection {
        let (picks, range) = vocab_settings().with(|s| (s.picks.clone(), s.range));
        if let Some(picks) = picks {
            let tests: Vec<CocetTest> = self
                .tests
                .with(|ts| picked_tests(ts, &picks).into_iter().cloned().collect());
            if !tests.is_empty() {
                let label = self.tests.with(|ts| picks_label(ts, &picks));
                return VocabSelection {
                    tests,
                    words: self.in_picks(&picks),
                    label,
                };
            }
        }
        let r = sanitize_vocab_range(range, self.max.get());
        VocabSelection {
            tests: Vec::new(),
            words: self.in_range(r.from, r.to),
            label: format!("{}〜{}", r.from, r.to),
        }
    }

    /// 範囲の中の単語（番号順）
    pub fn in_range(self, from: i64, to: i64) -> Vec<Word> {
        self.list.with(|l| {
            l.iter()
                .filter(|w| w.n >= from && w.n <= to)
                .cloned()
                .collect()
        })
    }
}

/// 英単語の解答記録と、復習の派生値
#[derive(Clone, Copy)]
pub struct VocabHistory {
    pub loaded: RwSignal<bool>,
    pub attempts: RwSignal<Vec<VocabAttempt>>,
    pub sessions: RwSignal<Vec<VocabSession>>,
    /// 復習リスト（別々の回で3回続けて正解したら外れる。漢字と同じ）
    pub review: Memo<ReviewList>,
}

global!(
    pub fn vocab_history() -> VocabHistory {
        let attempts = RwSignal::new(Vec::<VocabAttempt>::new());
        VocabHistory {
            loaded: RwSignal::new(false),
            attempts,
            sessions: RwSignal::new(Vec::new()),
            review: memo(move || attempts.with(|a| compute_review(a, GRADUATE_STREAK))),
        }
    }
);

type SharedLoad = Shared<LocalBoxFuture<'static, Result<(), String>>>;

thread_local! {
    /// 読み込み中の記録（いくつかの画面から同時に呼ばれても IndexedDB は1回だけ読む）
    static VOCAB_LOADING: RefCell<Option<SharedLoad>> = const { RefCell::new(None) };
}

impl VocabHistory {
    pub async fn load(self) -> Result<(), String> {
        if self.loaded.get_untracked() {
            return Ok(());
        }
        let running = VOCAB_LOADING.with(|l| {
            l.borrow_mut()
                .get_or_insert_with(|| self.load_once().boxed_local().shared())
                .clone()
        });
        let r = running.await;
        VOCAB_LOADING.with(|l| l.borrow_mut().take());
        r
    }

    async fn load_once(self) -> Result<(), String> {
        let h = repos::load_vocab_history().await?;
        if self.loaded.get_untracked() {
            return Ok(());
        }
        self.attempts.set(h.attempts);
        self.sessions.set(h.sessions);
        self.loaded.set(true);
        Ok(())
    }

    fn put_session(self, session: &VocabSession) {
        self.sessions.update(|s| {
            s.retain(|x| x.id != session.id);
            s.push(session.clone());
        });
    }

    /// 1問ずつ記録する（手書き以外のモード）
    pub async fn record(self, session: VocabSession, attempt: VocabAttempt) -> Result<(), String> {
        self.attempts.update(|a| a.push(attempt.clone()));
        self.put_session(&session);
        repos::add_vocab_attempt(&session, &attempt).await
    }

    pub async fn save_session(self, session: VocabSession) -> Result<(), String> {
        self.put_session(&session);
        repos::put_vocab_session(&session).await
    }

    /// 手書きの採点を確定する
    pub async fn commit(
        self,
        session: VocabSession,
        attempts: Vec<VocabAttempt>,
    ) -> Result<(), String> {
        repos::commit_vocab_session(&session, &attempts).await?;
        self.attempts.update(|a| a.extend(attempts));
        self.sessions.update(|s| s.push(session));
        Ok(())
    }

    pub async fn merge(self, plan: &MergePlan<VocabSession, VocabAttempt>) -> Result<(), String> {
        self.load().await?;
        repos::add_vocab_records(&plan.new_sessions, &plan.new_attempts).await?;
        self.attempts
            .update(|a| a.extend(plan.new_attempts.iter().cloned()));
        self.sessions
            .update(|s| s.extend(plan.new_sessions.iter().cloned()));
        Ok(())
    }

    pub async fn clear(self) -> Result<(), String> {
        self.load().await?;
        repos::clear_vocab_history().await?;
        self.attempts.set(Vec::new());
        self.sessions.set(Vec::new());
        Ok(())
    }
}

/// 終わった回の結果（結果画面に出す）
#[derive(Debug, Clone, PartialEq)]
pub struct VocabResult {
    pub mode: VocabMode,
    pub range: VocabRange,
    pub review: bool,
    /// 出した単語の番号（出した順）
    pub numbers: Vec<i64>,
    /// 間違えた単語の番号
    pub wrong: Vec<i64>,
}

global!(
    pub fn vocab_result() -> RwSignal<Option<VocabResult>> {
        RwSignal::new(None)
    }
);

/// 手書き以外のモードの、今の回（岩英語と同じ流れ）。1問答えるたびに記録する。
/// 画面を閉じると回は消える（答えた分の記録は残る）
#[derive(Clone, Copy)]
pub struct VocabStudy {
    pub session: RwSignal<Option<VocabSession>>,
    pub queue: RwSignal<Vec<Word>>,
    pub index: RwSignal<usize>,
    pub answered: RwSignal<bool>,
    pub flipped: RwSignal<bool>,
    /// 4択で選んだ位置
    pub picked: RwSignal<Option<usize>>,
    pub choices: RwSignal<Vec<Word>>,
    pub typed: RwSignal<String>,
    pub typed_ok: RwSignal<Option<bool>>,
    pub wrong: RwSignal<Vec<i64>>,
    pub save_error: RwSignal<String>,
}

global!(
    pub fn study() -> VocabStudy {
        VocabStudy {
            session: RwSignal::new(None),
            queue: RwSignal::new(Vec::new()),
            index: RwSignal::new(0),
            answered: RwSignal::new(false),
            flipped: RwSignal::new(false),
            picked: RwSignal::new(None),
            choices: RwSignal::new(Vec::new()),
            typed: RwSignal::new(String::new()),
            typed_ok: RwSignal::new(None),
            wrong: RwSignal::new(Vec::new()),
            save_error: RwSignal::new(String::new()),
        }
    }
);

impl VocabStudy {
    pub fn current(self) -> Option<Word> {
        let i = self.index.get();
        self.queue.with(|q| q.get(i).cloned())
    }

    pub fn mode(self) -> Option<VocabMode> {
        self.session.with(|s| s.as_ref().map(|s| s.mode))
    }

    pub fn is_last(self) -> bool {
        self.index.get() + 1 >= self.queue.with(Vec::len)
    }

    pub fn start(self, mode: VocabMode, list: Vec<Word>, range: VocabRange, review: bool) {
        if list.is_empty() {
            return;
        }
        let queue = shuffle(&list, &mut MathRandom);
        self.session.set(Some(VocabSession {
            id: new_id(),
            started_at: to_local_iso(now_ms()),
            finished_at: None,
            mode,
            count: kakitori_core::json::JsNumber(queue.len() as f64),
            range,
            review,
            extra: Default::default(),
        }));
        self.queue.set(queue);
        self.index.set(0);
        self.wrong.set(Vec::new());
        self.save_error.set(String::new());
        self.prepare();
    }

    fn prepare(self) {
        self.answered.set(false);
        self.flipped.set(false);
        self.picked.set(None);
        self.typed.set(String::new());
        self.typed_ok.set(None);
        let w = untrack(|| self.current());
        let s = self.session.get_untracked();
        let choices = match (w, s) {
            (Some(w), Some(s)) => match choice_direction(s.mode) {
                Some(dir) => {
                    let range_words = words().in_range(s.range.from, s.range.to);
                    words().list.with_untracked(|all| {
                        make_choices(&w, dir, &range_words, all, &mut MathRandom, 4)
                    })
                }
                None => Vec::new(),
            },
            _ => Vec::new(),
        };
        self.choices.set(choices);
    }

    pub fn flip(self) {
        self.flipped.update(|f| *f = !*f);
    }

    /// 答えを記録する
    async fn record(self, correct: bool) {
        let w = untrack(|| self.current());
        let s = self.session.get_untracked();
        let (Some(w), Some(s)) = (w, s) else { return };
        if self.answered.get_untracked() {
            return;
        }
        self.answered.set(true);
        if !correct {
            self.wrong.update(|x| x.push(w.n));
        }
        let attempt = VocabAttempt {
            id: new_id(),
            question_id: w.n.to_string(),
            session_id: s.id.clone(),
            mode: s.mode,
            correct,
            answered_at: to_local_iso(now_ms()),
            extra: Default::default(),
        };
        if let Err(e) = vocab_history().record(s, attempt).await {
            self.save_error.set(e);
        }
    }

    /// フラッシュカードの「覚えた / まだ」。答えてすぐ次へ
    pub async fn answer_flash(self, known: bool) {
        if !self.flipped.get_untracked() || self.answered.get_untracked() {
            return;
        }
        self.record(known).await;
        self.next();
    }

    /// フラッシュカードの「分からない」。裏を見せて「まだ」と記録し、「次へ」を待つ
    pub async fn flash_dont_know(self) {
        if self.answered.get_untracked() {
            return;
        }
        self.flipped.set(true);
        self.record(false).await;
    }

    pub async fn pick(self, k: usize) {
        if self.answered.get_untracked() || k >= self.choices.with_untracked(Vec::len) {
            return;
        }
        let Some(w) = untrack(|| self.current()) else {
            return;
        };
        self.picked.set(Some(k));
        let ok = self.choices.with_untracked(|c| c.get(k).map(|c| c.n)) == Some(w.n);
        self.record(ok).await;
    }

    /// 正しい答え（タイピングは原形、穴埋めは例文の中の形）
    pub fn expected(self) -> String {
        let Some(w) = self.current() else {
            return String::new();
        };
        if self.mode() == Some(VocabMode::Fill) {
            return blank_info(&w).map(|b| b.answer).unwrap_or(w.en);
        }
        w.en
    }

    pub async fn check(self) {
        if self.answered.get_untracked() {
            return;
        }
        let typed = self.typed.get_untracked();
        if normalize_answer(&typed).is_empty() {
            return;
        }
        let Some(w) = untrack(|| self.current()) else {
            return;
        };
        let ok = if untrack(|| self.mode()) == Some(VocabMode::Fill) {
            normalize_typed(&typed) == normalize_typed(&untrack(|| self.expected()))
        } else {
            words()
                .spellings
                .with_untracked(|sp| is_typed_correct(&w, &typed, sp))
        };
        self.typed_ok.set(Some(ok));
        self.record(ok).await;
    }

    /// 「分からない」（タイピング・穴埋め・4択）。不正解として記録し、正しい答えを見せる
    pub async fn give_up(self) {
        if self.answered.get_untracked() {
            return;
        }
        self.typed_ok.set(Some(false));
        self.record(false).await;
    }

    /// 次の問題へ。最後なら回を終えて true を返す
    pub fn next(self) -> bool {
        if !self.answered.get_untracked() {
            return false;
        }
        if untrack(|| self.is_last()) {
            self.finish();
            return true;
        }
        self.index.update(|i| *i += 1);
        self.prepare();
        false
    }

    fn finish(self) {
        let Some(s) = self.session.get_untracked() else {
            return;
        };
        let done = VocabSession {
            finished_at: Some(to_local_iso(now_ms())),
            ..s.clone()
        };
        super::spawn(async move {
            let _ = vocab_history().save_session(done).await;
        });
        vocab_result().set(Some(VocabResult {
            mode: s.mode,
            range: s.range,
            review: s.review,
            numbers: self
                .queue
                .with_untracked(|q| q.iter().map(|w| w.n).collect()),
            wrong: self.wrong.get_untracked(),
        }));
        self.session.set(None);
    }

    /// 途中でやめる（答えた分の記録は残る）
    pub fn quit(self) {
        self.session.set(None);
        self.queue.set(Vec::new());
    }
}
