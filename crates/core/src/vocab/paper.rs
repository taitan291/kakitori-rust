//! テスト用の1回分の問題（仕様書 13.4）

use std::collections::HashSet;

use super::meaning::grade_meaning;
use super::modes::{ChoiceDir, TestKind, TestMode};
use super::words::{
    Word, blank_info, make_choices, normalize_answer, normalize_typed, part_of_speech,
};
use crate::random::{Rng, shuffle};

#[derive(Debug, Clone, PartialEq)]
pub struct VocabPaper {
    /// 回の記録に残すモード（小テスト形式なら exam）
    pub mode: TestMode,
    pub numbers: Vec<i64>,
    pub kinds: Vec<TestKind>,
    /// A の語群（単語の番号。B・C は空）
    pub choices: Vec<Vec<i64>>,
}

/// 小テスト形式の問題数（参考の小テストと同じ A 3・B 3・C 4）
pub const EXAM_LAYOUT: [usize; 3] = [3, 3, 4];
pub const EXAM_SIZE: usize = 10;
/// 小テストの A の語群は、A の問題数より2語多くする
const EXAM_EXTRA_CHOICES: usize = 2;
const MIN_CHOICES: usize = 3;
/// A だけのテストの、1問ごとの語群の語数
pub const SINGLE_CHOICES: usize = 3;

/// n 問を A・B・C に分ける。10問なら 3・3・4。少ないときは同じ割合で、C を多めに
pub fn exam_counts(n: usize) -> [usize; 3] {
    if n >= EXAM_SIZE {
        return EXAM_LAYOUT;
    }
    let a = n * EXAM_LAYOUT[0] / EXAM_SIZE;
    let b = n * EXAM_LAYOUT[1] / EXAM_SIZE;
    [a, b, n - a - b]
}

/// 語群に足すまぎらわしい語
fn distractors(
    answers: &[Word],
    avoid: &HashSet<i64>,
    count: usize,
    range_words: &[Word],
    all_words: &[Word],
    rng: &mut dyn Rng,
) -> Vec<Word> {
    let mut used: HashSet<String> = answers.iter().map(|w| normalize_answer(&w.en)).collect();
    let mut out: Vec<Word> = Vec::new();
    let mut take = |list: &[Word], out: &mut Vec<Word>| {
        for c in list {
            if out.len() >= count {
                return;
            }
            let key = normalize_answer(&c.en);
            if avoid.contains(&c.n) || used.contains(&key) {
                continue;
            }
            used.insert(key);
            out.push(c.clone());
        }
    };
    let poss: HashSet<&str> = answers.iter().map(|w| part_of_speech(&w.ja)).collect();
    let mut list = shuffle(range_words, rng);
    crate::sort::sort_by_key(&mut list, |x| {
        std::cmp::Reverse(poss.contains(part_of_speech(&x.ja)))
    });
    take(&list, &mut out);
    if out.len() < count {
        let center = answers.first().map_or(0, |w| w.n);
        let in_range: HashSet<i64> = range_words.iter().map(|x| x.n).collect();
        let mut rest: Vec<Word> = all_words
            .iter()
            .filter(|c| !in_range.contains(&c.n))
            .cloned()
            .collect();
        crate::sort::sort_by_key(&mut rest, |x| (x.n - center).abs());
        take(&rest, &mut out);
    }
    out
}

/// テストの1回分を作る。words は出題する単語（出す順。例文に語があるものだけ）。
pub fn build_paper(
    mode: TestMode,
    words: &[Word],
    range_words: &[Word],
    all_words: &[Word],
    rng: &mut dyn Rng,
) -> VocabPaper {
    if let TestMode::Kind(kind) = mode {
        return VocabPaper {
            mode,
            numbers: words.iter().map(|w| w.n).collect(),
            kinds: words.iter().map(|_| kind).collect(),
            choices: words
                .iter()
                .map(|w| {
                    if kind == TestKind::Tchoose {
                        make_choices(
                            w,
                            ChoiceDir::Je,
                            range_words,
                            all_words,
                            rng,
                            SINGLE_CHOICES,
                        )
                        .iter()
                        .map(|c| c.n)
                        .collect()
                    } else {
                        vec![]
                    }
                })
                .collect(),
        };
    }
    let list = &words[..words.len().min(EXAM_SIZE)];
    let [ca, cb, _] = exam_counts(list.len());
    let a = &list[..ca];
    let b = &list[ca..ca + cb];
    let c = &list[ca + cb..];
    let bx: Vec<i64> = if a.is_empty() {
        vec![]
    } else {
        let avoid: HashSet<i64> = list.iter().map(|w| w.n).collect();
        let extra = distractors(
            a,
            &avoid,
            MIN_CHOICES.saturating_sub(a.len()).max(EXAM_EXTRA_CHOICES),
            range_words,
            all_words,
            rng,
        );
        let mut all = a.to_vec();
        all.extend(extra);
        shuffle(&all, rng).iter().map(|w| w.n).collect()
    };
    VocabPaper {
        mode,
        numbers: a.iter().chain(b).chain(c).map(|w| w.n).collect(),
        kinds: std::iter::repeat_n(TestKind::Tchoose, a.len())
            .chain(std::iter::repeat_n(TestKind::Tfill, b.len()))
            .chain(std::iter::repeat_n(TestKind::Tmean, c.len()))
            .collect(),
        choices: std::iter::repeat_n(bx, a.len())
            .chain(std::iter::repeat_n(vec![], b.len() + c.len()))
            .collect(),
    }
}

/// 問題の正しい答え。A・B は例文の中の形、C は日本語の訳
pub fn expected_answer(w: &Word, kind: TestKind) -> String {
    if kind == TestKind::Tmean {
        return w.ja.clone();
    }
    blank_info(w)
        .map(|b| b.answer)
        .unwrap_or_else(|| w.en.clone())
}

/// キーボードで答えた問題の自動の○×
pub fn auto_grade(w: &Word, kind: TestKind, typed: &str) -> Option<bool> {
    let v = crate::text::js_trim(typed);
    if v.is_empty() {
        return Some(false);
    }
    if kind != TestKind::Tmean {
        return Some(normalize_typed(v) == normalize_typed(&expected_answer(w, kind)));
    }
    grade_meaning(&w.ja, &w.exja, v)
}
