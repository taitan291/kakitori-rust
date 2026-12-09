//! 漢字の問題・記録の形（前の版の domain/types.ts）。保存と書き出しの形は前の版と同じ

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// 問題ID。「回の番号-問題番号」（例: "49-1"）。仕様書 9.3
pub type QuestionId = String;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub id: QuestionId,
    /// 回の番号（教材の「第49回」）
    pub round: u32,
    /// 回の中の問題番号
    pub number: u32,
    /// 模範解答（送りがなを含む）
    pub kanji: String,
    /// 例文の中で太字にする読み（カタカナ）
    pub yomi: String,
    /// 例文
    pub furu: String,
    /// 意味の説明
    pub imi: String,
}

/// 通常出題か復習か
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Normal,
    Review,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Normal => "normal",
            Mode::Review => "review",
        }
    }
    pub fn parse(s: &str) -> Option<Mode> {
        match s {
            "normal" => Some(Mode::Normal),
            "review" => Some(Mode::Review),
            _ => None,
        }
    }
}

/// 1問の解答記録（仕様書 5.2）。知らない項目も消さずに持つ（書き出しで落とさないため）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub id: String,
    pub question_id: QuestionId,
    pub session_id: String,
    pub mode: Mode,
    pub correct: bool,
    /// 採点を確定した日時（ISO 8601）
    pub answered_at: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// 1回の出題の記録
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub started_at: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub finished_at: Option<String>,
    pub mode: Mode,
    pub count: crate::json::JsNumber,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub range: Option<RangeSpec>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// 問題の位置（回と番号）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct QuestionRef {
    pub round: i64,
    pub number: i64,
}

impl QuestionRef {
    pub fn of(q: &Question) -> Self {
        QuestionRef {
            round: q.round as i64,
            number: q.number as i64,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub from: QuestionRef,
    pub to: QuestionRef,
}

/// 出題範囲（仕様書 9.4）。spans と rounds の和集合
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RangeSpec {
    /// 始まりと終わりを指定（両端を含む）
    pub spans: Vec<Span>,
    /// 回をまるごと選ぶ
    pub rounds: Vec<i64>,
}

/// 復習や統計の計算に使う、解答記録の共通の部分（漢字と英単語で共通）
pub trait AnswerRecord {
    fn id(&self) -> &str;
    fn question_id(&self) -> &str;
    fn correct(&self) -> bool;
    fn answered_at(&self) -> &str;
}

impl AnswerRecord for Attempt {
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
