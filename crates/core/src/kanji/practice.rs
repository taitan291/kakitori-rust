//! 練習（採点も記録もしない）

use std::collections::HashSet;

use super::stats::QuestionStats;
use crate::review::ReviewList;
use crate::types::Question;

/// review: いま復習リストにある問題、missed: これまでに1回でも間違えた問題、all: すべての問題
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PracticeSource {
    Review,
    Missed,
    All,
}

impl PracticeSource {
    pub fn key(self) -> &'static str {
        match self {
            PracticeSource::Review => "review",
            PracticeSource::Missed => "missed",
            PracticeSource::All => "all",
        }
    }
}

/// 練習する問題を、問題の並び順で返す（問題データに無いものは除く）
pub fn practice_questions(
    questions: &[Question],
    review: &ReviewList,
    stats: &[QuestionStats],
    source: PracticeSource,
) -> Vec<Question> {
    if source == PracticeSource::All {
        return questions.to_vec();
    }
    let ids: HashSet<&str> = match source {
        PracticeSource::Review => review.ids().collect(),
        _ => stats
            .iter()
            .filter(|s| s.tally.wrong > 0)
            .map(|s| s.tally.question_id.as_str())
            .collect(),
    };
    questions
        .iter()
        .filter(|q| ids.contains(q.id.as_str()))
        .cloned()
        .collect()
}
