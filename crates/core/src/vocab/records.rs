//! 英単語の記録（仕様書 13.5）

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::modes::VocabMode;
use crate::json::{int_of, non_empty_str};
use crate::platform::{nfkc, parse_date_ms};
use crate::text::{is_ascii_digits, js_trim};
use crate::types::AnswerRecord;

/// 出題範囲（番号の始まりと終わり、両端を含む）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VocabRange {
    pub from: i64,
    pub to: i64,
}

/// 英単語の1問の解答記録。形は漢字の Attempt と同じで、mode だけ違う
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabAttempt {
    pub id: String,
    /// 単語の番号の文字列
    pub question_id: String,
    pub session_id: String,
    pub mode: VocabMode,
    pub correct: bool,
    pub answered_at: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl AnswerRecord for VocabAttempt {
    fn id(&self) -> &str {
        &self.id
    }
    fn question_id(&self) -> &str {
        &self.question_id
    }
    fn correct(&self) -> bool {
        self.correct
    }
    fn answered_at(&self) -> &str {
        &self.answered_at
    }
}

/// 英単語の1回の出題の記録
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabSession {
    pub id: String,
    pub started_at: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub finished_at: Option<String>,
    pub mode: VocabMode,
    pub count: crate::json::JsNumber,
    pub range: VocabRange,
    /// 復習リストから出題した回か
    pub review: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

pub fn is_vocab_attempt(v: &Value) -> bool {
    let Some(o) = v.as_object() else { return false };
    non_empty_str(o.get("id")).is_some()
        && non_empty_str(o.get("questionId")).is_some()
        && non_empty_str(o.get("sessionId")).is_some()
        && o.get("mode")
            .and_then(Value::as_str)
            .and_then(VocabMode::parse)
            .is_some()
        && o.get("correct").is_some_and(Value::is_boolean)
        && non_empty_str(o.get("answeredAt")).is_some_and(|s| parse_date_ms(s).is_some())
}

pub fn is_vocab_range(v: Option<&Value>) -> bool {
    let Some(o) = v.and_then(Value::as_object) else {
        return false;
    };
    match (int_of(o.get("from")), int_of(o.get("to"))) {
        (Some(f), Some(t)) => f >= 1 && f <= t,
        _ => false,
    }
}

pub fn is_vocab_session(v: &Value) -> bool {
    let Some(o) = v.as_object() else { return false };
    non_empty_str(o.get("id")).is_some()
        && non_empty_str(o.get("startedAt")).is_some()
        && o.get("mode")
            .and_then(Value::as_str)
            .and_then(VocabMode::parse)
            .is_some()
        && o.get("count").is_some_and(Value::is_number)
        && is_vocab_range(o.get("range"))
        && o.get("review").is_some_and(Value::is_boolean)
}

/// 範囲の入力（全角数字も可）を検査する。max は最後の番号
pub fn parse_range_input(from_text: &str, to_text: &str, max: i64) -> Result<VocabRange, String> {
    let num = |s: &str| {
        let t = nfkc(s);
        let t = js_trim(&t);
        if is_ascii_digits(t) {
            t.parse::<i64>().ok()
        } else {
            None
        }
    };
    if js_trim(from_text).is_empty() || js_trim(to_text).is_empty() {
        return Err("開始番号と終了番号を入力してください".into());
    }
    let (Some(from), Some(to)) = (num(from_text), num(to_text)) else {
        return Err("番号は数字（整数）で入力してください".into());
    };
    if from < 1 || to < 1 || from > max || to > max {
        return Err(format!("番号は1〜{max}の範囲で入力してください"));
    }
    if from > to {
        return Err("開始番号は終了番号以下にしてください".into());
    }
    Ok(VocabRange { from, to })
}

/// 保存していた範囲を、今のデータに合わせて直す。合わなければ初期値（1〜25）
pub fn sanitize_vocab_range(v: Option<VocabRange>, max: i64) -> VocabRange {
    let fallback = VocabRange {
        from: 1,
        to: 25.min(max.max(1)),
    };
    match v {
        Some(r) if r.from >= 1 && r.from <= r.to && max >= 1 && r.from <= max => VocabRange {
            from: r.from,
            to: r.to.min(max),
        },
        _ => fallback,
    }
}

pub fn in_range(n: i64, r: &VocabRange) -> bool {
    n >= r.from && n <= r.to
}
