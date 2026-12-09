//! 英単語の出題を始める（ホームと結果画面で使う）

use std::collections::HashMap;

use kakitori_core::picker::pick_random;
use kakitori_core::random::MathRandom;
use kakitori_core::review::ReviewList;
use kakitori_core::vocab::modes::{TestMode, VocabMode, needs_sentence};
use kakitori_core::vocab::paper::{EXAM_SIZE, VocabPaper, build_paper};
use kakitori_core::vocab::words::{Word, blank_info};

/// 出題の対象になる単語（範囲・復習リスト・例文の有無で絞る）
pub fn candidate_words(words: &[Word], mode: VocabMode, review: Option<&ReviewList>) -> Vec<Word> {
    words
        .iter()
        .filter(|w| {
            review.is_none_or(|r| r.contains(&w.id()))
                && (!needs_sentence(mode) || blank_info(w).is_some())
        })
        .cloned()
        .collect()
}

/// count 語をランダムに選ぶ（0 はすべて）。順番もランダム
pub fn pick_words(candidates: &[Word], count: usize) -> Vec<Word> {
    let by_n: HashMap<String, &Word> = candidates.iter().map(|w| (w.id(), w)).collect();
    let keys: Vec<String> = candidates.iter().map(Word::id).collect();
    let ids = pick_random(
        &keys,
        if count > 0 { count } else { candidates.len() },
        &mut MathRandom,
    );
    ids.iter()
        .filter_map(|id| by_n.get(id).map(|w| (*w).clone()))
        .collect()
}

/// テストの1回分を作る（仕様書 13.4）。candidates は candidate_words の結果。
/// 小テスト形式は問題数の設定に関係なく10問（足りなければ全部）、A・B・C はそれぞれ count 問
pub fn make_paper(
    mode: TestMode,
    candidates: &[Word],
    count: usize,
    range_words: &[Word],
    all_words: &[Word],
) -> VocabPaper {
    let picked = pick_words(
        candidates,
        if mode == TestMode::Exam {
            EXAM_SIZE
        } else {
            count
        },
    );
    build_paper(mode, &picked, range_words, all_words, &mut MathRandom)
}
