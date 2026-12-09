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
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReviewList {
    order: Vec<String>,
    map: HashMap<String, ReviewEntry>,
}

impl ReviewList {
    pub fn get(&self, id: &str) -> Option<&ReviewEntry> {
        self.map.get(id)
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
        self.order.iter().filter_map(|id| self.map.get(id))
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
        if !self.map.contains_key(&e.question_id) {
            self.order.push(e.question_id.clone());
        }
        self.map.insert(e.question_id.clone(), e);
    }
    fn delete(&mut self, id: &str) {
        if self.map.remove(id).is_some() {
            self.order.retain(|x| x != id);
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
pub fn sort_attempts<'a, T: AnswerRecord>(attempts: &'a [T]) -> Vec<&'a T> {
    let mut keyed: Vec<(f64, &T)> = attempts.iter().map(|a| (time_of(a), a)).collect();
    keyed.sort_by(|(ta, a), (tb, b)| {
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
