//! 出題する問題の選び方（前の版の domain/picker.ts）

use std::collections::{HashMap, HashSet};

use crate::random::{Rng, shuffle};
use crate::review::ReviewEntry;

fn unique(candidates: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    candidates
        .iter()
        .filter(|id| seen.insert(id.as_str()))
        .cloned()
        .collect()
}

/// 候補から count 問をランダムに選び、順番もランダムにする（仕様書 9.4）。
pub fn pick_random(candidates: &[String], count: usize, rng: &mut dyn Rng) -> Vec<String> {
    let u = unique(candidates);
    let n = count.min(u.len());
    let mut s = shuffle(&u, rng);
    s.truncate(n);
    s
}

/// 優先する問題を先に選ぶ出題。priority に入っている候補から
/// ランダムに選び、足りない分だけ残りから選ぶ。選んだ中の順番はランダムにする。
pub fn pick_prioritized(
    candidates: &[String],
    count: usize,
    priority: &HashSet<String>,
    rng: &mut dyn Rng,
) -> Vec<String> {
    let u = unique(candidates);
    let first: Vec<String> = u
        .iter()
        .filter(|id| priority.contains(*id))
        .cloned()
        .collect();
    let rest: Vec<String> = u
        .iter()
        .filter(|id| !priority.contains(*id))
        .cloned()
        .collect();
    let first = shuffle(&first, rng);
    let rest = shuffle(&rest, rng);
    let n = count.min(u.len());
    let mut all: Vec<String> = first.into_iter().chain(rest).collect();
    all.truncate(n);
    shuffle(&all, rng)
}

/// 優先する問題: 最後の解答が × の問題と、まだ一度も解いていない問題
pub fn priority_ids(
    candidates: &[String],
    latest: &HashMap<String, bool>,
) -> (Vec<String>, Vec<String>) {
    let wrong = candidates
        .iter()
        .filter(|id| latest.get(*id) == Some(&false))
        .cloned()
        .collect();
    let unanswered = candidates
        .iter()
        .filter(|id| !latest.contains_key(*id))
        .cloned()
        .collect();
    (wrong, unanswered)
}

/// 復習の出題（仕様書 6.3）。連続正解の少ないもの、次に間違えた回数の多いものを優先して選び、
/// 選んだ中の順番はランダムにする。同じ優先度の中ではランダム。
pub fn pick_review(entries: &[ReviewEntry], count: usize, rng: &mut dyn Rng) -> Vec<String> {
    let mut prioritized = shuffle(entries, rng);
    crate::sort::sort_by(&mut prioritized, |a, b| {
        a.streak
            .cmp(&b.streak)
            .then(b.wrong_count.cmp(&a.wrong_count))
    });
    let chosen: Vec<String> = prioritized
        .into_iter()
        .take(count)
        .map(|e| e.question_id)
        .collect();
    shuffle(&chosen, rng)
}

/// 問題数の「すべて」を表す値（設定にもこの値で保存する）
pub const ALL_QUESTIONS: usize = 0;

/// 実際に出す問題数。「すべて」なら対象の全部、多すぎる指定は対象の数まで
pub fn resolve_count(wanted: usize, available: usize) -> usize {
    if wanted == ALL_QUESTIONS {
        available
    } else {
        wanted.min(available)
    }
}
