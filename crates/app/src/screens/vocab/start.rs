//! 英単語の出題を始める（ホーム・結果・一覧・統計の画面で使う）

use std::collections::HashMap;

use kakitori_core::picker::pick_random;
use kakitori_core::random::{MathRandom, shuffle};
use kakitori_core::review::ReviewList;
use kakitori_core::vocab::modes::{TestMode, VocabMode, needs_sentence};
use kakitori_core::vocab::paper::{EXAM_SIZE, VocabPaper, build_paper};
use kakitori_core::vocab::records::VocabRange;
use kakitori_core::vocab::words::{Word, blank_info};

use kakitori_core::test_index::{TestPicks, picks_label};

use super::sheet::{make_sheet, range_subtitle};
use crate::state::launcher::launcher;
use crate::state::router::{Route, go};
use crate::state::spawn;
use crate::state::vocab::{study, words};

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

/// 単語の番号の範囲（記録に残す）
pub fn range_of(ws: &[Word]) -> VocabRange {
    let ns = ws.iter().map(|w| w.n);
    VocabRange {
        from: ns.clone().min().unwrap_or(0),
        to: ns.max().unwrap_or(0),
    }
}

/// 選んだ単語で小テスト形式のテストを始める（一覧・統計から）。
/// ws は例文に語がある単語。range_words・label はホームで選んでいる範囲（語群を足す元と紙面の見出し）
pub fn start_exam(ws: &[Word], range_words: &[Word], label: String, review: bool) {
    if ws.is_empty() {
        return;
    }
    let paper = words().list.with_untracked(|all| {
        build_paper(
            TestMode::Exam,
            &shuffle(ws, &mut MathRandom),
            range_words,
            all,
            &mut MathRandom,
        )
    });
    let range = range_of(ws);
    spawn(async move {
        let sheet = make_sheet(&paper, &label).await;
        launcher().launch_vocab(paper, range, review, Some(sheet));
    });
}

/// 英単語のホームで選んだモードを始める（candidate_words で絞った list が空でないとき）
pub struct HomeStart {
    pub mode: VocabMode,
    pub list: Vec<Word>,
    /// 問題数の設定（0 はすべて）
    pub count: usize,
    /// ホームで選んでいる範囲の単語
    pub range_words: Vec<Word>,
    pub range: VocabRange,
    pub review: bool,
    /// テストを選んでいるとき（紙面の見出しに使う）
    pub picks: Option<TestPicks>,
}

/// 英単語のホームから始める（ほかの画面の wasm に入れる。screens/split.rs の vocab_start）
pub fn start_from_home(a: HomeStart) {
    let HomeStart {
        mode,
        list,
        count,
        range_words,
        range,
        review,
        picks,
    } = a;
    let Some(tm) = TestMode::of(mode) else {
        study().start(mode, pick_words(&list, count), range, review);
        go(Route::EnStudy, false);
        return;
    };
    let w = words();
    let paper = w
        .list
        .with_untracked(|all| make_paper(tm, &list, count, &range_words, all));
    let subtitle = match picks {
        Some(p) => w.tests.with_untracked(|t| picks_label(t, &p)),
        None => range_subtitle(&range),
    };
    spawn(async move {
        let sheet = if tm == TestMode::Exam {
            Some(make_sheet(&paper, &subtitle).await)
        } else {
            None
        };
        launcher().launch_vocab(paper, range, review, sheet);
    });
}
