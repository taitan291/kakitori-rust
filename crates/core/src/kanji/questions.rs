//! 問題データの検査（仕様書 9.2）

use std::collections::{BTreeSet, HashSet};

use serde_json::Value;

use crate::text::is_ascii_digits;
use crate::types::{Question, QuestionRef};

pub fn make_question_id(round: u32, number: u32) -> String {
    format!("{round}-{number}")
}

pub fn parse_question_id(id: &str) -> Option<QuestionRef> {
    let (a, b) = id.split_once('-')?;
    if !is_ascii_digits(a) || !is_ascii_digits(b) {
        return None;
    }
    Some(QuestionRef {
        round: a.parse().ok()?,
        number: b.parse().ok()?,
    })
}

/// 回の番号、問題番号の順に並べる比較
pub fn compare_refs(a: &QuestionRef, b: &QuestionRef) -> std::cmp::Ordering {
    a.round.cmp(&b.round).then(a.number.cmp(&b.number))
}

/// 部分文字列が何回出てくるか（重ならないように数える）
pub fn count_occurrences(text: &str, sub: &str) -> usize {
    if sub.is_empty() {
        return 0;
    }
    text.matches(sub).count()
}

pub struct ParseResult {
    pub questions: Vec<Question>,
    pub errors: Vec<String>,
}

const FIELDS: [&str; 4] = ["kanji", "yomi", "furu", "imi"];

/// JavaScript のオブジェクトのキーの順（整数のキーは小さい順で先、ほかは書いた順）
pub fn js_key_order(map: &serde_json::Map<String, Value>) -> Vec<(&String, &Value)> {
    let is_index = |k: &str| {
        is_ascii_digits(k)
            && (k == "0" || !k.starts_with('0'))
            && k.parse::<u64>().map(|n| n < 4_294_967_295).unwrap_or(false)
    };
    let mut ints: Vec<(&String, &Value)> = map.iter().filter(|(k, _)| is_index(k)).collect();
    crate::sort::sort_by_key(&mut ints, |(k, _)| k.parse::<u64>().unwrap_or(0));
    let rest = map.iter().filter(|(k, _)| !is_index(k));
    ints.into_iter().chain(rest).collect()
}

/// 問題データ（{"回":{"番号":{kanji,yomi,furu,imi}}}）を検査し、並べた一覧にする。
/// 不正な問題はエラーに入れて除く。
pub fn parse_questions(raw: &Value) -> ParseResult {
    let mut errors = Vec::new();
    let mut questions = Vec::new();
    let Some(obj) = raw.as_object() else {
        return ParseResult {
            questions,
            errors: vec!["問題データがオブジェクトではありません".into()],
        };
    };
    for (round_key, items) in js_key_order(obj) {
        if !is_ascii_digits(round_key) {
            errors.push(format!("回の番号が数字ではありません: \"{round_key}\""));
            continue;
        }
        let Some(items) = items.as_object() else {
            errors.push(format!("第{round_key}回の中身がオブジェクトではありません"));
            continue;
        };
        for (num_key, item) in js_key_order(items) {
            let id = format!("{round_key}-{num_key}");
            if !is_ascii_digits(num_key) {
                errors.push(format!("{id}: 問題番号が数字ではありません"));
                continue;
            }
            let Some(rec) = item.as_object() else {
                errors.push(format!("{id}: 問題がオブジェクトではありません"));
                continue;
            };
            let missing: Vec<&str> = FIELDS
                .iter()
                .copied()
                .filter(|f| !matches!(rec.get(*f), Some(Value::String(s)) if !s.is_empty()))
                .collect();
            if !missing.is_empty() {
                errors.push(format!("{id}: {} がありません", missing.join(", ")));
                continue;
            }
            let round: u32 = round_key.parse().unwrap_or(0);
            let number: u32 = num_key.parse().unwrap_or(0);
            let s = |k: &str| rec[k].as_str().unwrap_or_default().to_string();
            let q = Question {
                id: make_question_id(round, number),
                round,
                number,
                kanji: s("kanji"),
                yomi: s("yomi"),
                furu: s("furu"),
                imi: s("imi"),
            };
            let n = count_occurrences(&q.furu, &q.yomi);
            if n != 1 {
                errors.push(format!(
                    "{}: yomi「{}」が furu に {} 回出てきます（ちょうど1回が必要）",
                    q.id, q.yomi, n
                ));
                continue;
            }
            questions.push(q);
        }
    }
    let mut seen = HashSet::new();
    for q in &questions {
        if !seen.insert(q.id.clone()) {
            errors.push(format!("{}: IDが重複しています", q.id));
        }
    }
    crate::sort::sort_by(&mut questions, |a, b| {
        compare_refs(&QuestionRef::of(a), &QuestionRef::of(b))
    });
    ParseResult { questions, errors }
}

/// 回の番号の一覧（昇順）
pub fn list_rounds(questions: &[Question]) -> Vec<i64> {
    questions
        .iter()
        .map(|q| q.round as i64)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}
