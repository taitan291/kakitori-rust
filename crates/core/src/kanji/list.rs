//! 漢字一覧の絞り込み

use std::collections::BTreeMap;

use crate::text::{js_trim, to_katakana};
use crate::types::Question;

/// 漢字一覧の絞り込み
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KanjiListFilter {
    /// 回で絞る。None はすべての回
    pub round: Option<u32>,
    /// 漢字・読み・例文・意味に含まれる文字で探す（空なら絞らない）
    pub query: String,
}

/// 問題を絞り込む（並びは変えない）
pub fn filter_kanji_list(list: &[Question], filter: &KanjiListFilter) -> Vec<Question> {
    let query = to_katakana(js_trim(&filter.query));
    list.iter()
        .filter(|q| {
            if let Some(r) = filter.round
                && q.round != r
            {
                return false;
            }
            if !query.is_empty() {
                let text = to_katakana(&format!("{} {} {} {}", q.kanji, q.yomi, q.furu, q.imi));
                if !text.contains(&query) {
                    return false;
                }
            }
            true
        })
        .cloned()
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoundGroup {
    pub round: u32,
    pub questions: Vec<Question>,
}

/// 回ごとにまとめる。回は小さい順、回の中は渡された順のまま
pub fn group_by_round(list: &[Question]) -> Vec<RoundGroup> {
    let mut map: BTreeMap<u32, Vec<Question>> = BTreeMap::new();
    for q in list {
        map.entry(q.round).or_default().push(q.clone());
    }
    map.into_iter()
        .map(|(round, questions)| RoundGroup { round, questions })
        .collect()
}
