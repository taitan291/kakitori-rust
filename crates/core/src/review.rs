//! 復習リスト（仕様書 6.1、6.4。前の版の domain/review.ts）

use std::collections::{HashMap, HashSet};

use crate::platform::parse_date_ms;
use crate::types::AnswerRecord;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewEntry {
    pub question_id: String,
    /// 別々の回で続けて正解した数
    pub streak: usize,
    /// これまでに間違えた回数（全期間）
    pub wrong_count: usize,
}

/// 復習リスト。入った順を持つ（JavaScript の Map と同じ並び）
///
/// 消した問題は order に穴（None）を残し、穴が増えたら詰める（消すたびに並びを詰めると記録が多いときに遅い）
#[derive(Debug, Clone, Default)]
pub struct ReviewList {
    order: Vec<Option<String>>,
    /// 問題 → (order での位置, 中身)
    map: HashMap<String, (usize, ReviewEntry)>,
}

impl PartialEq for ReviewList {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.entries().eq(other.entries())
    }
}

impl ReviewList {
    pub fn get(&self, id: &str) -> Option<&ReviewEntry> {
        self.map.get(id).map(|(_, e)| e)
    }
    pub fn contains(&self, id: &str) -> bool {
        self.map.contains_key(id)
    }
    pub fn len(&self) -> usize {
        self.map.len()
    }
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
    /// 入った順（JavaScript の Map の順。消してまた入れたものは最後）
    pub fn entries(&self) -> impl Iterator<Item = &ReviewEntry> {
        self.order.iter().flatten().filter_map(|id| self.get(id))
    }
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.entries().map(|e| e.question_id.as_str())
    }
    /// f が true の問題だけのリスト（並びは保つ）
    pub fn filtered(&self, f: impl Fn(&str) -> bool) -> ReviewList {
        let mut r = ReviewList::default();
        for e in self.entries() {
            if f(&e.question_id) {
                r.set(e.clone());
            }
        }
        r
    }
    fn set(&mut self, e: ReviewEntry) {
        if let Some(slot) = self.map.get_mut(&e.question_id) {
            slot.1 = e;
            return;
        }
        self.order.push(Some(e.question_id.clone()));
        self.map
            .insert(e.question_id.clone(), (self.order.len() - 1, e));
    }
    fn delete(&mut self, id: &str) {
        let Some((pos, _)) = self.map.remove(id) else {
            return;
        };
        self.order[pos] = None;
        // 穴が半分を超えたら詰める
        if self.order.len() > 32 && self.map.len() * 2 < self.order.len() {
            self.order.retain(Option::is_some);
            for (i, id) in self.order.iter().flatten().enumerate() {
                if let Some(slot) = self.map.get_mut(id) {
                    slot.0 = i;
                }
            }
        }
    }
}

/// 問題がリストにあるかを返すもの（統計の「覚えた／復習中／まだ」で使う）
pub trait Contains {
    fn has(&self, id: &str) -> bool;
}

impl Contains for ReviewList {
    fn has(&self, id: &str) -> bool {
        self.contains(id)
    }
}

impl Contains for HashSet<String> {
    fn has(&self, id: &str) -> bool {
        self.contains(id)
    }
}

fn time_of(a: &dyn AnswerRecord) -> f64 {
    parse_date_ms(a.answered_at()).unwrap_or(f64::NAN)
}

/// 解答記録を古い順に並べる（同時刻なら id 順で安定させる）
pub fn sort_attempts<T: AnswerRecord>(attempts: &[T]) -> Vec<&T> {
    let mut keyed: Vec<(f64, &T)> = attempts.iter().map(|a| (time_of(a), a)).collect();
    crate::sort::sort_by(&mut keyed, |(ta, a), (tb, b)| {
        let d = ta - tb;
        // JavaScript の `d || idの比較`（NaN と 0 は id の比較へ）
        if d != 0.0 && !d.is_nan() {
            if d < 0.0 {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            }
        } else {
            a.id().cmp(b.id())
        }
    });
    keyed.into_iter().map(|(_, a)| a).collect()
}

/// 問題ごとの最後の解答（○なら true）。一度も解いていない問題は入らない
pub fn latest_results<T: AnswerRecord>(attempts: &[T]) -> HashMap<String, bool> {
    let mut latest = HashMap::new();
    for a in sort_attempts(attempts) {
        latest.insert(a.question_id().to_string(), a.correct());
    }
    latest
}

/// 解答記録から復習リストを計算する（仕様書 6.1、6.4）。卒業した問題は含まない。
/// - × でリストに入る（連続正解 0）
/// - リストにある問題に ○ で連続正解 +1、graduate_streak に達したら外れる
/// - 日付は使わない
pub fn compute_review<T: AnswerRecord>(attempts: &[T], graduate_streak: usize) -> ReviewList {
    compute_review_sorted(&sort_attempts(attempts), graduate_streak)
}

pub fn compute_review_sorted<T: AnswerRecord>(sorted: &[&T], graduate_streak: usize) -> ReviewList {
    let mut list = ReviewList::default();
    let mut wrongs: HashMap<&str, usize> = HashMap::new();
    for a in sorted {
        let qid = a.question_id();
        if !a.correct() {
            let w = wrongs.entry(qid).or_insert(0);
            *w += 1;
            list.set(ReviewEntry {
                question_id: qid.to_string(),
                streak: 0,
                wrong_count: *w,
            });
            continue;
        }
        let Some(entry) = list.get(qid).cloned() else {
            continue;
        };
        let streak = entry.streak + 1;
        if streak >= graduate_streak {
            list.delete(qid);
        } else {
            list.set(ReviewEntry { streak, ..entry });
        }
    }
    list
}

/// 連続正解の数ごとの件数（ホーム画面の内訳。仕様書 6.3）
pub fn review_breakdown(review: &ReviewList, graduate_streak: usize) -> Vec<usize> {
    let mut counts = vec![0; graduate_streak];
    for e in review.entries() {
        if e.streak >= counts.len() {
            counts.resize(e.streak + 1, 0);
        }
        counts[e.streak] += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Attempt, Mode};

    /// 前の作り（消すたびに並びを詰める）。並びと中身が同じになるかを比べる
    fn reference(sorted: &[&Attempt], graduate: usize) -> Vec<ReviewEntry> {
        let mut order: Vec<String> = Vec::new();
        let mut map: HashMap<String, ReviewEntry> = HashMap::new();
        let mut wrongs: HashMap<String, usize> = HashMap::new();
        for a in sorted {
            let q = a.question_id.clone();
            if !a.correct {
                let w = wrongs.entry(q.clone()).or_insert(0);
                *w += 1;
                if !map.contains_key(&q) {
                    order.push(q.clone());
                }
                map.insert(
                    q.clone(),
                    ReviewEntry {
                        question_id: q,
                        streak: 0,
                        wrong_count: *w,
                    },
                );
                continue;
            }
            let Some(e) = map.get(&q).cloned() else {
                continue;
            };
            if e.streak + 1 >= graduate {
                map.remove(&q);
                order.retain(|x| *x != q);
            } else {
                map.insert(
                    q,
                    ReviewEntry {
                        streak: e.streak + 1,
                        ..e
                    },
                );
            }
        }
        order.iter().map(|q| map[q].clone()).collect()
    }

    #[test]
    fn same_as_reference() {
        let mut seed = 12345u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize
        };
        for questions in [3, 20, 200] {
            let attempts: Vec<Attempt> = (0..5000)
                .map(|i| Attempt {
                    id: format!("a{i:05}"),
                    question_id: format!("1-{}", next() % questions),
                    session_id: format!("s{}", i / 10),
                    mode: Mode::Normal,
                    correct: next() % 3 != 0,
                    answered_at: format!("2026-01-01T00:{:02}:{:02}.000Z", (i / 60) % 60, i % 60),
                    extra: Default::default(),
                })
                .collect();
            let sorted = sort_attempts(&attempts);
            for graduate in [1, 2, 3] {
                let got: Vec<ReviewEntry> = compute_review_sorted(&sorted, graduate)
                    .entries()
                    .cloned()
                    .collect();
                assert_eq!(got, reference(&sorted, graduate), "{questions} {graduate}");
            }
        }
    }
}
