//! 漢字の統計（仕様書 5.3）

use std::collections::{BTreeMap, HashMap, HashSet};

use super::questions::parse_question_id;
use crate::progress::{GroupRow, GroupSection, ItemStatus, StatItem, progress_of, status_of};
use crate::review::{Contains, sort_attempts};
use crate::tally::{QuestionTally, Tally, pick_weak, rate, tally, tally_by_question};
use crate::test_index::{KanjiTest, group_rounds_by_test, test_label};
use crate::text::to_katakana;
use crate::types::{Attempt, Question};

#[derive(Debug, Clone, PartialEq)]
pub struct QuestionStats {
    pub tally: QuestionTally,
    /// 問題データに無い（削除された）問題なら None。仕様書 7.6
    pub question: Option<Question>,
}

impl crate::tally::WeakKey for QuestionStats {
    fn total(&self) -> usize {
        self.tally.total
    }
    fn rate(&self) -> f64 {
        self.tally.rate
    }
    fn wrong(&self) -> usize {
        self.tally.wrong
    }
    fn history(&self) -> &[bool] {
        &self.tally.history
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoundStats {
    pub round: i64,
    pub tally: Tally,
}

/// 漢字（問題）ごとの集計。解答のある問題だけを、問題の並び順（削除された問題は最後）で返す
pub fn stats_by_question(attempts: &[Attempt], questions: &[Question]) -> Vec<QuestionStats> {
    let by_id: HashMap<&str, &Question> = questions.iter().map(|q| (q.id.as_str(), q)).collect();
    let order: HashMap<&str, usize> = questions
        .iter()
        .enumerate()
        .map(|(i, q)| (q.id.as_str(), i))
        .collect();
    let mut out: Vec<QuestionStats> = tally_by_question(attempts)
        .into_iter()
        .map(|s| {
            let question = by_id.get(s.question_id.as_str()).map(|q| (*q).clone());
            QuestionStats { tally: s, question }
        })
        .collect();
    crate::sort::sort_by(&mut out, |a, b| {
        let oa = order
            .get(a.tally.question_id.as_str())
            .copied()
            .unwrap_or(usize::MAX);
        let ob = order
            .get(b.tally.question_id.as_str())
            .copied()
            .unwrap_or(usize::MAX);
        oa.cmp(&ob)
            .then_with(|| a.tally.question_id.cmp(&b.tally.question_id))
    });
    out
}

/// 回（第49回など）ごとの集計。問題IDから回を取る
pub fn stats_by_round(attempts: &[Attempt]) -> Vec<RoundStats> {
    let mut map: BTreeMap<i64, (usize, usize)> = BTreeMap::new();
    for a in attempts {
        let Some(r) = parse_question_id(&a.question_id) else {
            continue;
        };
        let e = map.entry(r.round).or_insert((0, 0));
        e.0 += 1;
        if a.correct {
            e.1 += 1;
        }
    }
    map.into_iter()
        .map(|(round, (total, correct))| RoundStats {
            round,
            tally: Tally {
                total,
                correct,
                rate: rate(correct, total),
            },
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct LastSession {
    pub session_id: String,
    pub total: usize,
    pub correct: usize,
    pub answered_at: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OverallStats {
    pub tally: Tally,
    /// 直近の回（sessionId）の結果
    pub last_session: Option<LastSession>,
}

pub fn overall_stats(attempts: &[Attempt]) -> OverallStats {
    let sorted = sort_attempts(attempts);
    let last_session = sorted.last().map(|last| {
        let in_session: Vec<&Attempt> = attempts
            .iter()
            .filter(|a| a.session_id == last.session_id)
            .collect();
        LastSession {
            session_id: last.session_id.clone(),
            total: in_session.len(),
            correct: in_session.iter().filter(|a| a.correct).count(),
            answered_at: last.answered_at.clone(),
        }
    });
    OverallStats {
        tally: tally(attempts.iter().map(|a| a.correct)),
        last_session,
    }
}

/// 苦手な漢字（仕様書 5.3）
pub fn weak_questions(stats: &[QuestionStats], min_attempts: usize) -> Vec<QuestionStats> {
    pick_weak(stats, min_attempts, |a, b| {
        a.tally.question_id.cmp(&b.tally.question_id)
    })
}

/// 統計の1行（漢字）。範囲のすべての問題について作る
#[derive(Debug, Clone, PartialEq)]
pub struct KanjiItem {
    pub item: StatItem,
    pub question: Question,
}

impl crate::tally::WeakKey for KanjiItem {
    fn total(&self) -> usize {
        self.item.total
    }
    fn rate(&self) -> f64 {
        self.item.rate
    }
    fn wrong(&self) -> usize {
        self.item.wrong
    }
    fn history(&self) -> &[bool] {
        &self.item.history
    }
}

/// 範囲の問題（list の順）を統計の行にする。まだ解いていない問題も入る
pub fn kanji_items(
    list: &[Question],
    by_question: &[QuestionStats],
    review: &dyn Contains,
) -> Vec<KanjiItem> {
    let stats: HashMap<&str, &QuestionStats> = by_question
        .iter()
        .map(|s| (s.tally.question_id.as_str(), s))
        .collect();
    let tried: HashSet<String> = stats.keys().map(|k| k.to_string()).collect();
    list.iter()
        .map(|q| {
            let s = stats.get(q.id.as_str());
            KanjiItem {
                item: StatItem {
                    id: q.id.clone(),
                    status: status_of(&q.id, &tried, review),
                    total: s.map_or(0, |s| s.tally.total),
                    correct: s.map_or(0, |s| s.tally.correct),
                    wrong: s.map_or(0, |s| s.tally.wrong),
                    rate: s.map_or(0.0, |s| s.tally.rate),
                    history: s.map(|s| s.tally.history.clone()).unwrap_or_default(),
                },
                question: q.clone(),
            }
        })
        .collect()
}

/// 苦手な漢字（範囲の中。最後が×のものを先に）
pub fn weak_kanji(items: &[KanjiItem], min_attempts: usize) -> Vec<KanjiItem> {
    let order: HashMap<&str, usize> = items
        .iter()
        .enumerate()
        .map(|(i, s)| (s.item.id.as_str(), i))
        .collect();
    pick_weak(items, min_attempts, |a, b| {
        order[a.item.id.as_str()].cmp(&order[b.item.id.as_str()])
    })
}

/// 回ごとの「覚えた」の行を、定期テストごとに区切る（古いテストが先）
pub fn kanji_sections(
    list: &[Question],
    tests: &[KanjiTest],
    tried: &HashSet<String>,
    review: &dyn Contains,
) -> Vec<GroupSection> {
    let mut by_round: Vec<(i64, Vec<String>)> = Vec::new();
    for q in list {
        let r = q.round as i64;
        match by_round.iter_mut().find(|(x, _)| *x == r) {
            Some((_, ids)) => ids.push(q.id.clone()),
            None => by_round.push((r, vec![q.id.clone()])),
        }
    }
    let rounds: Vec<i64> = by_round.iter().map(|(r, _)| *r).collect();
    group_rounds_by_test(&rounds, tests)
        .into_iter()
        .map(|g| GroupSection {
            key: g
                .test
                .as_ref()
                .map_or("other".to_string(), |t| t.info.id.clone()),
            title: match &g.test {
                Some(t) => Some(test_label(&t.info)),
                None if !tests.is_empty() => Some("そのほか".into()),
                None => None,
            },
            rows: g
                .rounds
                .iter()
                .map(|r| {
                    let ids = by_round
                        .iter()
                        .find(|(x, _)| x == r)
                        .map(|(_, ids)| ids.clone())
                        .unwrap_or_default();
                    let progress = progress_of(&ids, tried, review).progress;
                    GroupRow {
                        key: r.to_string(),
                        label: format!("第{r}回"),
                        sub: None,
                        ids,
                        progress,
                    }
                })
                .collect(),
        })
        .collect()
}

/// 1つずつの一覧で探す（漢字・読み・例文・意味。ひらがなでも読みが見つかる）
pub fn matches_kanji(item: &KanjiItem, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let q = &item.question;
    to_katakana(&format!("{} {} {} {}", q.kanji, q.yomi, q.furu, q.imi))
        .contains(&to_katakana(query))
}

pub fn status_label(s: ItemStatus) -> &'static str {
    s.label()
}
