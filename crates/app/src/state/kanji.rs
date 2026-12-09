//! 漢字の問題データ・解答記録・練習の予定（前の版の state/kanji/*）

use std::collections::{HashMap, HashSet};

use kakitori_core::backup::MergePlan;
use kakitori_core::config::{GRADUATE_STREAK, WEAK_MIN_ATTEMPTS};
use kakitori_core::kanji::questions::parse_questions;
use kakitori_core::kanji::stats::{
    OverallStats, QuestionStats, RoundStats, overall_stats, stats_by_question, stats_by_round,
    weak_questions,
};
use kakitori_core::review::{ReviewList, compute_review, review_breakdown};
use kakitori_core::settings::{KANJI_TEST_KEY, kanji_tests_to_string, parse_kanji_tests};
use kakitori_core::test_index::KanjiTest;
use kakitori_core::types::{Attempt, Mode, Question, RangeSpec, Session};
use leptos::prelude::*;

use super::LoadStatus;
use super::data::{FetchError, fetch_data, load_test_index};
use crate::dom::{console_warn, read_local, write_local};
use crate::global;
use crate::storage::repos;

/// 問題データの取得と保持（設計計画書 4.2 state）
#[derive(Clone, Copy)]
pub struct Questions {
    pub status: RwSignal<LoadStatus>,
    /// すべてのテストの問題
    pub all: RwSignal<Vec<Question>>,
    /// 漢字のテスト（新しい順。仕様書 9.6）
    pub tests: RwSignal<Vec<KanjiTest>>,
    /// 選んでいるテストのID。None は「すべてのテスト」、空は「1つも選んでいない」
    pub test_ids: RwSignal<Option<Vec<String>>>,
    /// 選んでいるテスト（新しい順）。すべてのテストを選んでいるときと、覚えているIDが
    /// どれも一覧にないときは None（「すべて」として扱う）。1つも選んでいなければ空
    pub selected_tests: Memo<Option<Vec<KanjiTest>>>,
    /// テストのチェックを全部外している（出題・復習・練習・一覧・統計に進めない）
    pub none_selected: Memo<bool>,
    /// 出題・一覧・復習・練習・統計で使う問題（選んでいるテストの問題）
    pub list: Memo<Vec<Question>>,
    /// テストをしぼっているときは、その問題のID。「すべて」なら None（記録をしぼらない）
    pub scope: Memo<Option<HashSet<String>>>,
    /// IDから問題を引く（テストを選んでいても、すべての問題から引く）
    pub by_id: Memo<HashMap<String, Question>>,
}

global!(
    pub fn questions() -> Questions {
        let all = RwSignal::new(Vec::<Question>::new());
        let tests = RwSignal::new(Vec::<KanjiTest>::new());
        let test_ids = RwSignal::new(parse_kanji_tests(read_local(KANJI_TEST_KEY).as_deref()));
        let selected_tests = Memo::new(move |_| {
            let ids = test_ids.get()?;
            if ids.is_empty() {
                return Some(Vec::new());
            }
            tests.with(|ts| {
                let picked: Vec<KanjiTest> = ts
                    .iter()
                    .filter(|t| ids.contains(&t.info.id))
                    .cloned()
                    .collect();
                if picked.is_empty() || picked.len() == ts.len() {
                    None
                } else {
                    Some(picked)
                }
            })
        });
        let none_selected =
            Memo::new(move |_| selected_tests.with(|s| s.as_ref().is_some_and(Vec::is_empty)));
        let list = Memo::new(move |_| match selected_tests.get() {
            None => all.get(),
            Some(ts) => {
                let rounds: HashSet<i64> =
                    ts.iter().flat_map(|t| t.rounds.iter().copied()).collect();
                all.with(|a| {
                    a.iter()
                        .filter(|q| rounds.contains(&(q.round as i64)))
                        .cloned()
                        .collect()
                })
            }
        });
        let scope = Memo::new(move |_| {
            selected_tests
                .with(|s| s.is_some())
                .then(|| list.with(|l| l.iter().map(|q| q.id.clone()).collect()))
        });
        let by_id =
            Memo::new(move |_| all.with(|a| a.iter().map(|q| (q.id.clone(), q.clone())).collect()));
        Questions {
            status: RwSignal::new(LoadStatus::Idle),
            all,
            tests,
            test_ids,
            selected_tests,
            none_selected,
            list,
            scope,
            by_id,
        }
    }
);

impl Questions {
    pub async fn load(self) {
        let s = self.status.get_untracked();
        if s == LoadStatus::Loading || s == LoadStatus::Ready {
            return;
        }
        self.status.set(LoadStatus::Loading);
        let raw = fetch_data("/data/questions.json").await;
        let index = load_test_index().await;
        match raw {
            Ok(raw) => {
                let r = parse_questions(&raw);
                if !r.errors.is_empty() {
                    console_warn(&format!("問題データのエラー: {:?}", r.errors));
                }
                self.all.set(r.questions);
                self.tests.set(index.kanji);
                self.status.set(LoadStatus::Ready);
            }
            Err(FetchError::Login) => {}
            Err(FetchError::Other(m)) => self.status.set(LoadStatus::Error(m)),
        }
    }

    /// そのテストを選んでいるか（「すべて」のときはどれも選んでいる）
    pub fn is_selected(self, id: &str) -> bool {
        self.selected_tests.with(|s| {
            s.as_ref()
                .is_none_or(|ts| ts.iter().any(|t| t.info.id == id))
        })
    }

    /// テストを選ぶ（None は「すべてのテスト」、空は「1つも選ばない」）
    pub fn select_tests(self, ids: Option<Vec<String>>) {
        let known: Option<Vec<String>> = ids.map(|ids| {
            self.tests.with_untracked(|ts| {
                ids.into_iter()
                    .filter(|id| ts.iter().any(|t| &t.info.id == id))
                    .collect()
            })
        });
        let total = self.tests.with_untracked(Vec::len);
        let v = match known {
            Some(k) if k.len() != total => Some(k),
            _ => None,
        };
        write_local(KANJI_TEST_KEY, kanji_tests_to_string(&v).as_deref());
        self.test_ids.set(v);
    }

    /// テストを1つ足す・外す（全部外してもよい）
    pub fn toggle_test(self, id: &str, on: bool) {
        let current: Vec<String> = self
            .tests
            .get_untracked()
            .iter()
            .filter(|t| self.is_selected(&t.info.id))
            .map(|t| t.info.id.clone())
            .collect();
        let next = if on {
            let mut v = current;
            if !v.iter().any(|x| x == id) {
                v.push(id.to_string());
            }
            v
        } else {
            current.into_iter().filter(|x| x != id).collect()
        };
        self.select_tests(Some(next));
    }

    pub fn get(self, id: &str) -> Option<Question> {
        self.by_id.with(|m| m.get(id).cloned())
    }

    pub fn get_untracked(self, id: &str) -> Option<Question> {
        self.by_id.with_untracked(|m| m.get(id).cloned())
    }
}

/// 統計（仕様書 5.3）
#[derive(Debug, Clone, PartialEq)]
pub struct KanjiStats {
    pub by_question: Vec<QuestionStats>,
    pub by_round: Vec<RoundStats>,
    pub overall: OverallStats,
    pub weak: Vec<QuestionStats>,
}

/// 解答記録の保持と、復習の派生値（設計計画書 4.2 state）
#[derive(Clone, Copy)]
pub struct KanjiHistory {
    pub loaded: RwSignal<bool>,
    pub attempts: RwSignal<Vec<Attempt>>,
    pub sessions: RwSignal<Vec<Session>>,
    pub review: Memo<ReviewList>,
    pub breakdown: Memo<Vec<usize>>,
}

global!(
    pub fn history() -> KanjiHistory {
        let attempts = RwSignal::new(Vec::<Attempt>::new());
        let review = Memo::new(move |_| attempts.with(|a| compute_review(a, GRADUATE_STREAK)));
        let breakdown = Memo::new(move |_| review.with(|r| review_breakdown(r, GRADUATE_STREAK)));
        KanjiHistory {
            loaded: RwSignal::new(false),
            attempts,
            sessions: RwSignal::new(Vec::new()),
            review,
            breakdown,
        }
    }
);

impl KanjiHistory {
    /// 統計。scope を渡すと、その問題の記録だけで計算する（テストを選んでいるとき。仕様書 9.6）
    pub fn stats(self, questions: &[Question], scope: Option<&HashSet<String>>) -> KanjiStats {
        self.attempts.with(|all| {
            let filtered: Vec<Attempt>;
            let attempts: &[Attempt] = match scope {
                Some(s) => {
                    filtered = all
                        .iter()
                        .filter(|a| s.contains(&a.question_id))
                        .cloned()
                        .collect();
                    &filtered
                }
                None => all,
            };
            let by_question = stats_by_question(attempts, questions);
            let weak = weak_questions(&by_question, WEAK_MIN_ATTEMPTS);
            KanjiStats {
                by_round: stats_by_round(attempts),
                overall: overall_stats(attempts),
                weak,
                by_question,
            }
        })
    }

    /// scope の問題だけの、連続正解の回数ごとの件数
    pub fn breakdown_in(self, scope: Option<&HashSet<String>>) -> Vec<usize> {
        match scope {
            None => self.breakdown.get(),
            Some(s) => self
                .review
                .with(|r| review_breakdown(&r.filtered(|id| s.contains(id)), GRADUATE_STREAK)),
        }
    }

    pub async fn load(self) -> Result<(), String> {
        let h = repos::load_kanji_history().await?;
        self.attempts.set(h.attempts);
        self.sessions.set(h.sessions);
        self.loaded.set(true);
        Ok(())
    }

    /// JSONの統合（仕様書 7.4）。plan_merge で重複を除いたものだけを足す
    pub async fn merge(self, plan: &MergePlan<Session, Attempt>) -> Result<(), String> {
        repos::add_kanji_records(&plan.new_sessions, &plan.new_attempts).await?;
        self.attempts
            .update(|a| a.extend(plan.new_attempts.iter().cloned()));
        self.sessions
            .update(|s| s.extend(plan.new_sessions.iter().cloned()));
        Ok(())
    }

    /// 統計データをクリア（仕様書 7.7）。未完了の回の手書きも消える
    pub async fn clear(self) -> Result<(), String> {
        repos::clear_kanji_history().await?;
        self.attempts.set(Vec::new());
        self.sessions.set(Vec::new());
        Ok(())
    }

    /// 採点の確定を保存して反映する
    pub async fn commit(self, session: Session, attempts: Vec<Attempt>) -> Result<(), String> {
        repos::commit_kanji_session(&session, &attempts).await?;
        self.attempts.update(|a| a.extend(attempts));
        self.sessions.update(|s| s.push(session));
        Ok(())
    }
}

/// 練習してから解く予定（画面の中だけ。保存しない）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanKind {
    /// 結果画面の「間違えた問題を練習してからもう一度」
    Retry,
    /// 復習画面の「練習してから復習する」
    Review,
    /// 統計の苦手の「練習する」（練習のあとにその問題で出題）
    Weak,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Retry {
    pub question_ids: Vec<String>,
    pub mode: Mode,
    pub range: Option<RangeSpec>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PracticePlan {
    pub kind: PlanKind,
    /// 練習する問題
    pub question_ids: Vec<String>,
    /// 練習のあとに解く回
    pub retry: Retry,
}

global!(
    pub fn practice_plan() -> RwSignal<Option<PracticePlan>> {
        RwSignal::new(None)
    }
);
