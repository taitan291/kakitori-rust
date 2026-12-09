//! 漢字と英単語で共通の集計（仕様書 5.3・13.6。前の版の domain/tally.ts）

use std::cmp::Ordering;

use crate::review::sort_attempts;
use crate::types::AnswerRecord;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Tally {
    pub total: usize,
    pub correct: usize,
    /// 正答率（0〜1）。解答なしは 0
    pub rate: f64,
}

/// 正答率。解答なしは 0
pub fn rate(correct: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        correct as f64 / total as f64
    }
}

/// 解答の数・正解の数・正答率
pub fn tally<I: IntoIterator<Item = bool>>(corrects: I) -> Tally {
    let mut total = 0;
    let mut correct = 0;
    for c in corrects {
        total += 1;
        if c {
            correct += 1;
        }
    }
    Tally {
        total,
        correct,
        rate: rate(correct, total),
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct QuestionTally {
    pub question_id: String,
    pub total: usize,
    pub correct: usize,
    pub wrong: usize,
    pub rate: f64,
    /// ○×の履歴（古い順）
    pub history: Vec<bool>,
}

/// 問題（単語）ごとの集計。解答のある問題だけを、最初に解いた順で返す
pub fn tally_by_question<T: AnswerRecord>(attempts: &[T]) -> Vec<QuestionTally> {
    let mut order: Vec<QuestionTally> = Vec::new();
    let mut index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for a in sort_attempts(attempts) {
        let i = *index.entry(a.question_id().to_string()).or_insert_with(|| {
            order.push(QuestionTally {
                question_id: a.question_id().to_string(),
                ..Default::default()
            });
            order.len() - 1
        });
        let s = &mut order[i];
        s.total += 1;
        if a.correct() {
            s.correct += 1;
        } else {
            s.wrong += 1;
        }
        s.history.push(a.correct());
    }
    for s in &mut order {
        s.rate = rate(s.correct, s.total);
    }
    order
}

/// 苦手を選ぶのに使う値
pub trait WeakKey {
    fn total(&self) -> usize;
    fn rate(&self) -> f64;
    fn wrong(&self) -> usize;
    fn history(&self) -> &[bool];
}

impl WeakKey for QuestionTally {
    fn total(&self) -> usize {
        self.total
    }
    fn rate(&self) -> f64 {
        self.rate
    }
    fn wrong(&self) -> usize {
        self.wrong
    }
    fn history(&self) -> &[bool] {
        &self.history
    }
}

/// 最後の解答が×か
pub fn last_wrong(history: &[bool]) -> bool {
    history.last() == Some(&false)
}

pub(crate) fn cmp_f64(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

/// 苦手なもの（仕様書 5.3）。min_attempts 回以上解いて間違えたことがあるものを、
/// 最後の解答が×のものを先に、その中で正答率の低い順、同率なら間違えた回数の多い順に並べる。
/// それも同じなら tie の順。
pub fn pick_weak<T: WeakKey + Clone>(
    stats: &[T],
    min_attempts: usize,
    tie: impl Fn(&T, &T) -> Ordering,
) -> Vec<T> {
    let mut out: Vec<T> = stats
        .iter()
        .filter(|s| s.total() >= min_attempts && s.wrong() > 0)
        .cloned()
        .collect();
    crate::sort::sort_by(&mut out, |a, b| {
        last_wrong(b.history())
            .cmp(&last_wrong(a.history()))
            .then_with(|| cmp_f64(a.rate(), b.rate()))
            .then_with(|| b.wrong().cmp(&a.wrong()))
            .then_with(|| tie(a, b))
    });
    out
}
