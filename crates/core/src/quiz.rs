//! 1回の出題の状態（設計計画書 4.2。前の版の domain/quiz-session.ts）。
//! answering ──finish──▶ grading ──confirm──▶ confirmed
//! 1問ずつ採点する回（revealed がある回）は、answering の中で 1問ごとに 答え合わせ → ○× をして、
//! 全問に ○× が付いたら finish → confirm へ進む。手書きのデータ本体は持たない。

use serde::{Deserialize, Serialize};
use serde_json::Map;

use crate::types::{Attempt, Mode, RangeSpec, Session};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QuizPhase {
    Answering,
    Grading,
    Confirmed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizState {
    pub session_id: String,
    pub mode: Mode,
    pub started_at: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub range: Option<RangeSpec>,
    pub question_ids: Vec<String>,
    /// 解答中・採点中に表示している問題の位置
    pub index: usize,
    pub phase: QuizPhase,
    /// 各問題の ○(true) / ×(false) / 未採点(None)
    pub grades: Vec<Option<bool>>,
    /// 1問ずつ採点する回だけ: 各問題の答え合わせをしたか
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub revealed: Option<Vec<bool>>,
    /// 「分からない」を押した問題。押したことがない回にはない
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub gave_up: Option<Vec<bool>>,
}

pub struct StartOptions {
    pub session_id: String,
    pub mode: Mode,
    pub started_at: String,
    pub question_ids: Vec<String>,
    pub range: Option<RangeSpec>,
    /// 1問ずつ採点する
    pub each: bool,
}

pub fn start_quiz(o: StartOptions) -> Option<QuizState> {
    if o.question_ids.is_empty() {
        return None;
    }
    let n = o.question_ids.len();
    Some(QuizState {
        session_id: o.session_id,
        mode: o.mode,
        started_at: o.started_at,
        range: o.range,
        question_ids: o.question_ids,
        index: 0,
        phase: QuizPhase::Answering,
        grades: vec![None; n],
        revealed: if o.each { Some(vec![false; n]) } else { None },
        gave_up: None,
    })
}

impl QuizState {
    pub fn len(&self) -> usize {
        self.question_ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.question_ids.is_empty()
    }

    /// 1問ずつ採点する回か
    pub fn is_each(&self) -> bool {
        self.revealed.is_some()
    }

    /// i 問目の答え合わせをしたか（1問ずつ採点する回だけ true になる）
    pub fn is_revealed(&self, i: usize) -> bool {
        self.revealed
            .as_ref()
            .and_then(|r| r.get(i))
            .copied()
            .unwrap_or(false)
    }

    /// i 問目に「分からない」を押したか
    pub fn is_gave_up(&self, i: usize) -> bool {
        self.gave_up
            .as_ref()
            .and_then(|r| r.get(i))
            .copied()
            .unwrap_or(false)
    }

    /// 1問ずつ採点する回で、解答中に行ける一番先の位置
    pub fn frontier(&self) -> usize {
        self.grades
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.len().saturating_sub(1))
    }

    /// 「分からない」。解答中に押すと、その問題を×で決め、正しい答えを見せる
    pub fn give_up(&self, index: usize) -> QuizState {
        if self.phase != QuizPhase::Answering
            || index >= self.len()
            || (self.is_each() && index > self.frontier())
            || self.is_gave_up(index)
        {
            return self.clone();
        }
        let mut next = self.clone();
        let mut gave_up = self
            .gave_up
            .clone()
            .unwrap_or_else(|| vec![false; self.len()]);
        gave_up[index] = true;
        next.gave_up = Some(gave_up);
        next.grades[index] = Some(false);
        if let Some(r) = next.revealed.as_mut() {
            r[index] = true;
        }
        next
    }

    pub fn go_to(&self, index: isize) -> QuizState {
        if self.phase == QuizPhase::Confirmed {
            return self.clone();
        }
        let last = if self.phase == QuizPhase::Answering && self.is_each() {
            self.frontier()
        } else {
            self.len().saturating_sub(1)
        };
        let i = index.clamp(0, last as isize) as usize;
        QuizState {
            index: i,
            ..self.clone()
        }
    }

    /// 1問ずつ採点する回で、i 問目の答え合わせをする
    pub fn reveal(&self, index: usize) -> QuizState {
        let Some(r) = &self.revealed else {
            return self.clone();
        };
        if self.phase != QuizPhase::Answering || index >= r.len() || index > self.frontier() {
            return self.clone();
        }
        let mut next = self.clone();
        next.revealed.as_mut().unwrap()[index] = true;
        next
    }

    /// 解答を終えて採点に進む。○× のない最初の問題から（全部付いていれば1問目）
    pub fn finish(&self) -> QuizState {
        if self.phase != QuizPhase::Answering {
            return self.clone();
        }
        let first = self.grades.iter().position(Option::is_none).unwrap_or(0);
        QuizState {
            phase: QuizPhase::Grading,
            index: first,
            ..self.clone()
        }
    }

    /// ○× を付ける（付け直しもできる）
    pub fn grade(&self, index: usize, correct: bool) -> QuizState {
        if index >= self.grades.len() || self.is_gave_up(index) {
            return self.clone();
        }
        let ok = self.phase == QuizPhase::Grading
            || (self.phase == QuizPhase::Answering && self.is_revealed(index));
        if !ok {
            return self.clone();
        }
        let mut next = self.clone();
        next.grades[index] = Some(correct);
        next
    }

    /// 全問に ○× が付いたか
    pub fn all_graded(&self) -> bool {
        self.grades.iter().all(Option::is_some)
    }

    pub fn can_confirm(&self) -> bool {
        self.phase == QuizPhase::Grading && self.all_graded()
    }

    /// 採点を確定する。全問に ○× が付いていなければ None
    pub fn confirm(
        &self,
        answered_at: &str,
        mut make_id: impl FnMut() -> String,
    ) -> Option<ConfirmResult> {
        if !self.can_confirm() {
            return None;
        }
        let attempts = self
            .question_ids
            .iter()
            .enumerate()
            .map(|(i, q)| Attempt {
                id: make_id(),
                question_id: q.clone(),
                session_id: self.session_id.clone(),
                mode: self.mode,
                correct: self.grades[i] == Some(true),
                answered_at: answered_at.to_string(),
                extra: Map::new(),
            })
            .collect();
        let session = Session {
            id: self.session_id.clone(),
            started_at: self.started_at.clone(),
            finished_at: Some(answered_at.to_string()),
            mode: self.mode,
            count: crate::json::JsNumber(self.len() as f64),
            range: self.range.clone(),
            extra: Map::new(),
        };
        Some(ConfirmResult {
            state: QuizState {
                phase: QuizPhase::Confirmed,
                ..self.clone()
            },
            session,
            attempts,
        })
    }

    /// × だった問題（「間違えた問題だけもう一度」用。仕様書 6.2）
    pub fn wrong_question_ids(&self) -> Vec<String> {
        self.question_ids
            .iter()
            .zip(&self.grades)
            .filter(|(_, g)| **g == Some(false))
            .map(|(q, _)| q.clone())
            .collect()
    }
}

pub struct ConfirmResult {
    pub state: QuizState,
    pub session: Session,
    pub attempts: Vec<Attempt>,
}

/// 未記入の問題の位置
pub fn blank_indices(has_ink: &[bool]) -> Vec<usize> {
    has_ink
        .iter()
        .enumerate()
        .filter(|(_, b)| !**b)
        .map(|(i, _)| i)
        .collect()
}
