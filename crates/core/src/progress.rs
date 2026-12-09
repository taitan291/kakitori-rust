//! 統計の「覚えた／復習中／まだ」（漢字と英単語で共通。前の版の domain/progress.ts）

use std::collections::{HashMap, HashSet};

use crate::platform::{local_parts, parse_date_ms};
use crate::review::{Contains, compute_review_sorted};
use crate::types::AnswerRecord;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemStatus {
    /// 覚えた: 解いたことがあり、復習リストにない
    Known,
    /// 復習中: 復習リストにある
    Review,
    /// まだ: 一度も解いていない
    Fresh,
}

impl ItemStatus {
    pub fn label(self) -> &'static str {
        match self {
            ItemStatus::Known => "覚えた",
            ItemStatus::Review => "復習中",
            ItemStatus::Fresh => "まだ",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            ItemStatus::Known => "known",
            ItemStatus::Review => "review",
            ItemStatus::Fresh => "fresh",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub total: usize,
    pub known: usize,
    pub review: usize,
    pub fresh: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProgressIds {
    pub progress: Progress,
    pub known: Vec<String>,
    pub review: Vec<String>,
    pub fresh: Vec<String>,
}

impl ProgressIds {
    pub fn ids(&self, s: ItemStatus) -> &[String] {
        match s {
            ItemStatus::Known => &self.known,
            ItemStatus::Review => &self.review,
            ItemStatus::Fresh => &self.fresh,
        }
    }
}

pub fn status_of(id: &str, tried: &HashSet<String>, review: &dyn Contains) -> ItemStatus {
    if review.has(id) {
        ItemStatus::Review
    } else if tried.contains(id) {
        ItemStatus::Known
    } else {
        ItemStatus::Fresh
    }
}

/// 解いたことのある問題のID
pub fn tried_ids<T: AnswerRecord>(attempts: &[T]) -> HashSet<String> {
    attempts
        .iter()
        .map(|a| a.question_id().to_string())
        .collect()
}

/// ids（範囲の問題）の「覚えた／復習中／まだ」の数とID
pub fn progress_of(ids: &[String], tried: &HashSet<String>, review: &dyn Contains) -> ProgressIds {
    let mut out = ProgressIds::default();
    let mut seen = HashSet::new();
    for id in ids {
        if !seen.insert(id.as_str()) {
            continue;
        }
        match status_of(id, tried, review) {
            ItemStatus::Known => out.known.push(id.clone()),
            ItemStatus::Review => out.review.push(id.clone()),
            ItemStatus::Fresh => out.fresh.push(id.clone()),
        }
    }
    out.progress = Progress {
        total: out.known.len() + out.review.len() + out.fresh.len(),
        known: out.known.len(),
        review: out.review.len(),
        fresh: out.fresh.len(),
    };
    out
}

/// 夜の区切り。夜中の0時〜4時に解いたものは前の日（前の夜）に数える
pub const NIGHT_CUTOFF_HOUR: f64 = 4.0;

/// 解いた時刻（ISO 8601）を、その夜の日付 "YYYY-MM-DD"（端末の時刻で）にする
pub fn night_of(answered_at: &str) -> String {
    night_of_ms(parse_date_ms(answered_at).unwrap_or(f64::NAN))
}

pub fn night_of_ms(ms: f64) -> String {
    if ms.is_nan() {
        return "NaN-NaN-NaN".to_string();
    }
    let p = local_parts(ms - NIGHT_CUTOFF_HOUR * 3_600_000.0);
    format!("{}-{:02}-{:02}", p.year, p.month, p.day)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Night {
    /// その夜の日付 "YYYY-MM-DD"
    pub date: String,
    pub total: usize,
    pub correct: usize,
    /// その夜が終わったときの「覚えた」の数（範囲の中）
    pub known: usize,
    /// 前の夜からの「覚えた」の増減（最初の夜は known と同じ）
    pub gained: i64,
}

/// 勉強した夜ごとの記録（日の間隔は使わず、解いた夜だけを並べる。古い順）。
/// ids を渡すと、その問題の記録だけで数える。limit で新しい夜だけにする。
pub fn nights_of<T: AnswerRecord>(
    attempts: &[T],
    graduate_streak: usize,
    ids: Option<&HashSet<String>>,
    limit: usize,
) -> Vec<Night> {
    let filtered: Vec<&T> = match ids {
        Some(ids) => attempts
            .iter()
            .filter(|a| ids.contains(a.question_id()))
            .collect(),
        None => attempts.iter().collect(),
    };
    let sorted = sort_refs(filtered);
    let mut by_night: HashMap<String, usize> = HashMap::new();
    let mut counts: HashMap<String, (usize, usize)> = HashMap::new();
    for (i, a) in sorted.iter().enumerate() {
        let night = night_of(a.answered_at());
        by_night.insert(night.clone(), i + 1);
        let c = counts.entry(night).or_insert((0, 0));
        c.0 += 1;
        if a.correct() {
            c.1 += 1;
        }
    }
    let mut dates: Vec<String> = by_night.keys().cloned().collect();
    crate::sort::sort(&mut dates);
    let known_after = |date: Option<&String>| -> usize {
        let Some(date) = date else { return 0 };
        let upto = &sorted[..by_night[date]];
        let review = compute_review_sorted(upto, graduate_streak);
        let tried: HashSet<&str> = upto.iter().map(|a| a.question_id()).collect();
        tried.iter().filter(|id| !review.contains(id)).count()
    };
    let shown_len = dates.len().min(limit);
    let shown = &dates[dates.len() - shown_len..];
    let before = (dates.len() as isize) - (shown_len as isize) - 1;
    let mut prev = if before >= 0 {
        known_after(dates.get(before as usize))
    } else {
        0
    } as i64;
    shown
        .iter()
        .map(|date| {
            let known = known_after(Some(date));
            let (total, correct) = counts[date];
            let n = Night {
                date: date.clone(),
                total,
                correct,
                known,
                gained: known as i64 - prev,
            };
            prev = known as i64;
            n
        })
        .collect()
}

/// 参照の列を、解答記録の古い順に並べる（sort_attempts と同じ順）
pub fn sort_refs<T: AnswerRecord>(list: Vec<&T>) -> Vec<&T> {
    let mut keyed: Vec<(f64, &T)> = list
        .into_iter()
        .map(|a| (parse_date_ms(a.answered_at()).unwrap_or(f64::NAN), a))
        .collect();
    crate::sort::sort_by(&mut keyed, |(ta, a), (tb, b)| {
        let d = ta - tb;
        if d != 0.0 && !d.is_nan() {
            d.partial_cmp(&0.0).unwrap()
        } else {
            a.id().cmp(b.id())
        }
    });
    keyed.into_iter().map(|(_, a)| a).collect()
}

/// 夜の日付の表示（今夜なら「今日」、それ以外は「12/5」）
pub fn night_label(date: &str, now_ms: f64) -> String {
    if date == night_of_ms(now_ms) {
        return "今日".to_string();
    }
    let mut it = date.split('-');
    let _ = it.next();
    let m: i64 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let d: i64 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    format!("{m}/{d}")
}

/// 統計の1行（漢字1字・英単語1語。漢字と英単語で共通）
#[derive(Debug, Clone, PartialEq)]
pub struct StatItem {
    pub id: String,
    pub status: ItemStatus,
    pub total: usize,
    pub correct: usize,
    pub wrong: usize,
    pub rate: f64,
    /// ○×の履歴（古い順）
    pub history: Vec<bool>,
}

impl crate::tally::WeakKey for StatItem {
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

/// 回ごと（英単語は小テストごと）の1行
#[derive(Debug, Clone, PartialEq)]
pub struct GroupRow {
    pub key: String,
    pub label: String,
    /// 小さく添える説明（英単語の番号の範囲など）
    pub sub: Option<String>,
    pub ids: Vec<String>,
    pub progress: Progress,
}

/// 回の区切り（漢字は定期テスト、英単語はテスト）。title が None なら見出しなし
#[derive(Debug, Clone, PartialEq)]
pub struct GroupSection {
    pub key: String,
    pub title: Option<String>,
    pub rows: Vec<GroupRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemSortKey {
    Order,
    Rate,
    Wrong,
    Total,
}

/// 1つずつの一覧の並べ替え（同じ値どうしは元の順のまま。reverse はその順も逆）
pub fn sort_items<T: Clone>(
    items: &[T],
    stat: impl Fn(&T) -> &StatItem,
    key: ItemSortKey,
    reverse: bool,
) -> Vec<T> {
    let sign = if reverse { -1.0 } else { 1.0 };
    let value = |s: &StatItem| -> f64 {
        match key {
            ItemSortKey::Rate => {
                if s.total == 0 {
                    f64::INFINITY
                } else {
                    s.rate
                }
            }
            ItemSortKey::Wrong => -(s.wrong as f64),
            ItemSortKey::Total => -(s.total as f64),
            ItemSortKey::Order => 0.0,
        }
    };
    let mut idx: Vec<(usize, f64)> = items
        .iter()
        .enumerate()
        .map(|(i, s)| (i, value(stat(s))))
        .collect();
    crate::sort::sort_by(&mut idx, |(ia, va), (ib, vb)| {
        let d = va - vb;
        // JavaScript の `sign * (d || ia - ib)`（∞-∞ の NaN も位置の比較へ）
        let base = if d != 0.0 && !d.is_nan() {
            d
        } else {
            *ia as f64 - *ib as f64
        };
        (sign * base)
            .partial_cmp(&0.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    idx.into_iter().map(|(i, _)| items[i].clone()).collect()
}

/// size 個ずつの区切り
pub fn chunk<T: Clone>(list: &[T], size: usize) -> Vec<Vec<T>> {
    list.chunks(size.max(1)).map(|c| c.to_vec()).collect()
}
