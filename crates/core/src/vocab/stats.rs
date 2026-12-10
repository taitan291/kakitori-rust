//! 英単語の統計（仕様書 13.6）

use std::collections::{BTreeMap, HashMap, HashSet};

use super::modes::VocabMode;
use super::records::VocabAttempt;
use super::words::Word;
use crate::progress::{GroupRow, GroupSection, StatItem, chunk, progress_of, status_of};
use crate::review::Contains;
use crate::tally::{QuestionTally, Tally, pick_weak, rate, tally, tally_by_question};
use crate::test_index::{
    CocetQuiz, CocetTest, TestPicks, cocet_test_words, format_word_list, test_label,
};
use crate::text::{fold, split_spaces};

#[derive(Debug, Clone, PartialEq)]
pub struct WordStats {
    pub tally: QuestionTally,
    pub n: i64,
    /// データに無い（消された）単語なら None
    pub word: Option<Word>,
}

impl crate::tally::WeakKey for WordStats {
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
pub struct BlockStats {
    pub from: i64,
    pub to: i64,
    /// 解いたことのある単語の数
    pub tried: usize,
    /// その区切りにある単語の数
    pub size: usize,
    pub tally: Tally,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModeStats {
    pub mode: VocabMode,
    pub tally: Tally,
}

fn parse_n(id: &str) -> f64 {
    // JavaScript の Number(id)
    let t = id.trim();
    if t.is_empty() {
        0.0
    } else {
        t.parse::<f64>().unwrap_or(f64::NAN)
    }
}

/// 単語ごとの集計。解答のある単語だけを、番号順で返す
pub fn stats_by_word(attempts: &[VocabAttempt], words: &[Word]) -> Vec<WordStats> {
    let by_id: HashMap<String, &Word> = words.iter().map(|w| (w.id(), w)).collect();
    let mut out: Vec<WordStats> = tally_by_question(attempts)
        .into_iter()
        .map(|s| {
            let n = parse_n(&s.question_id);
            let word = by_id.get(&s.question_id).map(|w| (*w).clone());
            WordStats {
                n: if n.is_finite() { n as i64 } else { i64::MAX },
                word,
                tally: s,
            }
        })
        .collect();
    crate::sort::sort_by(&mut out, |a, b| {
        a.n.cmp(&b.n)
            .then_with(|| a.tally.question_id.cmp(&b.tally.question_id))
    });
    out
}

/// 100語ごとなどの区切りの集計。単語の無い区切りは出さない
pub fn stats_by_block(
    attempts: &[VocabAttempt],
    words: &[Word],
    block_size: i64,
) -> Vec<BlockStats> {
    let block_of = |n: i64| (n - 1).div_euclid(block_size);
    let mut blocks: BTreeMap<i64, BlockStats> = BTreeMap::new();
    let ensure = |b: i64, blocks: &mut BTreeMap<i64, BlockStats>| {
        blocks.entry(b).or_insert_with(|| BlockStats {
            from: b * block_size + 1,
            to: (b + 1) * block_size,
            tried: 0,
            size: 0,
            tally: Tally::default(),
        });
    };
    for w in words {
        let b = block_of(w.n);
        ensure(b, &mut blocks);
        blocks.get_mut(&b).unwrap().size += 1;
    }
    let mut tried = HashSet::new();
    for a in attempts {
        let n = parse_n(&a.question_id);
        if !(n.is_finite() && n.fract() == 0.0 && n >= 1.0) {
            continue;
        }
        let b = block_of(n as i64);
        ensure(b, &mut blocks);
        let s = blocks.get_mut(&b).unwrap();
        s.tally.total += 1;
        if a.correct {
            s.tally.correct += 1;
        }
        if tried.insert(a.question_id.clone()) {
            s.tried += 1;
        }
    }
    let last = words.iter().map(|w| w.n).max().unwrap_or(0);
    blocks
        .into_values()
        .map(|mut s| {
            s.to = s.from.max(s.to.min(last));
            s.tally.rate = rate(s.tally.correct, s.tally.total);
            s
        })
        .collect()
}

/// モードごとの集計（解答のあるモードだけ、決まった順）
pub fn stats_by_mode(attempts: &[VocabAttempt]) -> Vec<ModeStats> {
    VocabMode::ALL
        .iter()
        .map(|m| ModeStats {
            mode: *m,
            tally: tally(attempts.iter().filter(|a| a.mode == *m).map(|a| a.correct)),
        })
        .filter(|s| s.tally.total > 0)
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct VocabOverall {
    pub tally: Tally,
    /// 解いたことのある単語の数
    pub words: usize,
}

pub fn vocab_overall<'a>(attempts: impl IntoIterator<Item = &'a VocabAttempt>) -> VocabOverall {
    let list: Vec<&VocabAttempt> = attempts.into_iter().collect();
    VocabOverall {
        tally: tally(list.iter().map(|a| a.correct)),
        words: list
            .iter()
            .map(|a| a.question_id.as_str())
            .collect::<HashSet<_>>()
            .len(),
    }
}

/// 苦手な単語
pub fn weak_words(stats: &[WordStats], min_attempts: usize) -> Vec<WordStats> {
    pick_weak(stats, min_attempts, |a, b| a.n.cmp(&b.n))
}

/// 文字で探す（番号・英単語・訳。空白区切りはすべてを含むもの）
pub fn matches_word(w: Option<&Word>, query: &str) -> bool {
    let q = fold(query);
    let terms: Vec<&str> = split_spaces(&q).collect();
    if terms.is_empty() {
        return true;
    }
    let Some(w) = w else { return false };
    let text = fold(&format!("{} {} {}", w.n, w.en, w.ja));
    terms.iter().all(|t| text.contains(t))
}

/// 選んだ単語の中の集計（ホーム画面の「これまでに◯語に挑戦・正答率◯%」）
pub fn words_summary(attempts: &[VocabAttempt], words: &[Word]) -> VocabOverall {
    // 記録の数だけ引くので速いハッシュにする（引くだけで、並びには使わない）
    let ids: Vec<String> = words.iter().map(Word::id).collect();
    let ids: rustc_hash::FxHashSet<&str> = ids.iter().map(String::as_str).collect();
    vocab_overall(
        attempts
            .iter()
            .filter(|a| ids.contains(a.question_id.as_str())),
    )
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupStats {
    pub tally: Tally,
    /// 解いたことのある単語の数
    pub tried: usize,
    /// その中の単語の数
    pub size: usize,
}

/// 問題ごとの (正解の数, 解答の数)
fn counts_by_question(attempts: &[VocabAttempt]) -> HashMap<&str, (usize, usize)> {
    let mut counts: HashMap<&str, (usize, usize)> = HashMap::new();
    for a in attempts {
        let c = counts.entry(a.question_id.as_str()).or_default();
        c.0 += usize::from(a.correct);
        c.1 += 1;
    }
    counts
}

/// 単語の番号の集まりについての集計（counts は counts_by_question）
fn group_stats(counts: &HashMap<&str, (usize, usize)>, words: &[i64]) -> GroupStats {
    let ids: HashSet<String> = words.iter().map(|n| n.to_string()).collect();
    let (mut correct, mut total, mut tried) = (0, 0, 0);
    for id in &ids {
        if let Some(&(c, t)) = counts.get(id.as_str()) {
            correct += c;
            total += t;
            tried += 1;
        }
    }
    GroupStats {
        tally: Tally {
            total,
            correct,
            rate: rate(correct, total),
        },
        tried,
        size: ids.len(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestStats {
    pub test: CocetTest,
    pub stats: GroupStats,
    pub quizzes: Vec<(CocetQuiz, GroupStats)>,
}

/// COCET のテストごと、小テストごとの集計
pub fn stats_by_test(attempts: &[VocabAttempt], tests: &[CocetTest]) -> Vec<TestStats> {
    let counts = counts_by_question(attempts);
    tests
        .iter()
        .map(|t| TestStats {
            test: t.clone(),
            stats: group_stats(&counts, &cocet_test_words(t, None)),
            quizzes: t
                .quizzes
                .iter()
                .map(|q| (q.clone(), group_stats(&counts, &q.words)))
                .collect(),
        })
        .collect()
}

/// 統計の1行（英単語）
#[derive(Debug, Clone, PartialEq)]
pub struct VocabItem {
    pub item: StatItem,
    pub n: i64,
    pub word: Word,
}

impl crate::tally::WeakKey for VocabItem {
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

/// 範囲の単語（words の順）を統計の行にする。まだ解いていない単語も入る
pub fn vocab_items(words: &[Word], by_word: &[WordStats], review: &dyn Contains) -> Vec<VocabItem> {
    let stats: HashMap<&str, &WordStats> = by_word
        .iter()
        .map(|s| (s.tally.question_id.as_str(), s))
        .collect();
    let tried: HashSet<String> = stats.keys().map(|k| k.to_string()).collect();
    words
        .iter()
        .map(|w| {
            let id = w.id();
            let s = stats.get(id.as_str());
            VocabItem {
                item: StatItem {
                    status: status_of(&id, &tried, review),
                    total: s.map_or(0, |s| s.tally.total),
                    correct: s.map_or(0, |s| s.tally.correct),
                    wrong: s.map_or(0, |s| s.tally.wrong),
                    rate: s.map_or(0.0, |s| s.tally.rate),
                    history: s.map(|s| s.tally.history.clone()).unwrap_or_default(),
                    id,
                },
                n: w.n,
                word: w.clone(),
            }
        })
        .collect()
}

/// 苦手な単語（範囲の中。最後が×のものを先に）
pub fn weak_vocab(items: &[VocabItem], min_attempts: usize) -> Vec<VocabItem> {
    pick_weak(items, min_attempts, |a, b| a.n.cmp(&b.n))
}

/// 小テストごとの「覚えた」の行
pub fn vocab_sections(
    words: &[Word],
    tests: &[CocetTest],
    picks: Option<&TestPicks>,
    tried: &HashSet<String>,
    review: &dyn Contains,
) -> Vec<GroupSection> {
    let in_range: HashSet<i64> = words.iter().map(|w| w.n).collect();
    let row = |key: String, label: String, ns: &[i64], sub: Option<String>| {
        let ids: Vec<String> = ns
            .iter()
            .filter(|n| in_range.contains(n))
            .map(|n| n.to_string())
            .collect();
        let progress = progress_of(&ids, tried, review).progress;
        GroupRow {
            key,
            label,
            sub: sub.filter(|s| !s.is_empty()),
            ids,
            progress,
        }
    };
    if let Some(picks) = picks
        && !tests.is_empty()
    {
        return tests
            .iter()
            .map(|t| {
                let on = picks.get(&t.info.id).cloned().flatten();
                GroupSection {
                    key: t.info.id.clone(),
                    title: Some(test_label(&t.info)),
                    rows: t
                        .quizzes
                        .iter()
                        .filter(|q| on.as_ref().is_none_or(|on| on.contains(&q.name)))
                        .map(|q| {
                            let sub = [short_date(q.date.as_deref()), format_word_list(&q.words)]
                                .into_iter()
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                                .join("・");
                            row(
                                format!("{}/{}", t.info.id, q.name),
                                format!("第{}回", q.name),
                                &q.words,
                                Some(sub),
                            )
                        })
                        .collect(),
                }
            })
            .collect();
    }
    let ns: Vec<i64> = words.iter().map(|w| w.n).collect();
    let size = if ns.len() > 200 { 100 } else { 25 };
    vec![GroupSection {
        key: "range".into(),
        title: None,
        rows: chunk(&ns, size)
            .into_iter()
            .map(|part| {
                let label = format!("{}〜{}", part[0], part[part.len() - 1]);
                row(label.clone(), label, &part, None)
            })
            .collect(),
    }]
}

/// "2026-12-08" → "12/8"（日付がなければ空）
fn short_date(date: Option<&str>) -> String {
    let Some(d) = date.filter(|d| !d.is_empty()) else {
        return String::new();
    };
    let mut it = d.split('-');
    let _ = it.next();
    let m: i64 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let dd: i64 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    format!("{m}/{dd}")
}
