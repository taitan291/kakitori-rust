//! 採点前の手書きの回（仕様書 4.3、4.4、13.4。前の版の storage/draft.ts と storage/vocab/drafts-repo.ts の検査）

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ink::{Op, sanitize_ops};
use crate::json::{bool_of, int_of, str_of};
use crate::quiz::{QuizPhase, QuizState};
use crate::types::Mode;
use crate::vocab::modes::{TestKind, TestMode};
use crate::vocab::records::VocabRange;
use crate::vocab::sheet::{SheetLayout, sanitize_sheet};

/// 漢字・英単語で共通の部分。同時に1つまで
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub quiz: QuizState,
    /// 各問題の手書き操作の列
    pub inks: Vec<Vec<Op>>,
    pub saved_at: String,
}

/// 保存された下書きを検査する。壊れていれば None（再開を聞かずに捨てる）
pub fn sanitize_draft(value: &Value) -> Option<Draft> {
    let d = value.as_object()?;
    let q = d.get("quiz")?.as_object()?;
    let ids = q.get("questionIds")?.as_array()?;
    if ids.is_empty() || !ids.iter().all(Value::is_string) {
        return None;
    }
    let question_ids: Vec<String> = ids
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    let phase = match str_of(q.get("phase"))? {
        "answering" => QuizPhase::Answering,
        "grading" => QuizPhase::Grading,
        _ => return None,
    };
    let mode = Mode::parse(str_of(q.get("mode"))?)?;
    let session_id = str_of(q.get("sessionId"))?.to_string();
    let started_at = str_of(q.get("startedAt"))?.to_string();
    let n = question_ids.len();
    let arr = |k: &str| q.get(k).and_then(Value::as_array);
    let mut grades: Vec<Option<bool>> = (0..n)
        .map(|i| {
            arr("grades")
                .and_then(|g| g.get(i))
                .and_then(Value::as_bool)
        })
        .collect();
    let index = int_of(q.get("index")).map_or(0, |i| i.clamp(0, n as i64 - 1) as usize);
    let mut revealed: Option<Vec<bool>> = arr("revealed").map(|r| {
        (0..n)
            .map(|i| r.get(i).and_then(Value::as_bool) == Some(true) || grades[i].is_some())
            .collect()
    });
    let gave_up: Option<Vec<bool>> = arr("gaveUp").map(|g| {
        (0..n)
            .map(|i| g.get(i).and_then(Value::as_bool) == Some(true))
            .collect()
    });
    if let Some(g) = &gave_up {
        for (i, x) in g.iter().enumerate() {
            if *x {
                grades[i] = Some(false);
                if let Some(r) = revealed.as_mut() {
                    r[i] = true;
                }
            }
        }
    }
    let range = crate::kanji::range::sanitize_range(q.get("range"));
    let quiz = QuizState {
        session_id,
        mode,
        started_at,
        range,
        question_ids,
        index,
        phase,
        grades,
        revealed,
        gave_up: gave_up.filter(|g| g.iter().any(|x| *x)),
    };
    let inks_v = d.get("inks").and_then(Value::as_array);
    Some(Draft {
        inks: (0..n)
            .map(|i| sanitize_ops(inks_v.and_then(|a| a.get(i))))
            .collect(),
        quiz,
        saved_at: str_of(d.get("savedAt")).unwrap_or_default().to_string(),
    })
}

/// 答え方（手書き / キーボード）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum InputMethod {
    #[default]
    Ink,
    Type,
}

/// 英単語の書いて答える回（仕様書 13.4）。quiz の mode は「normal（範囲から）/ review（復習リストから）」
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabDraft {
    pub quiz: QuizState,
    pub inks: Vec<Vec<Op>>,
    pub saved_at: String,
    pub range: VocabRange,
    /// 各問題の答え方
    pub methods: Vec<InputMethod>,
    /// キーボードで打った答え（手書きの問題は空）
    pub typed: Vec<String>,
    /// テストのモード（小テスト形式なら exam）
    pub paper_mode: TestMode,
    /// 各問題の形（A・B・C）
    pub kinds: Vec<TestKind>,
    /// A の語群（単語の番号。B・C は空）
    pub choices: Vec<Vec<i64>>,
    /// 紙の小テストの紙面。None は1問ずつの画面
    pub sheet: Option<SheetLayout>,
    /// 紙面全体の手書き
    pub page_ink: Vec<Op>,
}

pub fn sanitize_vocab_draft(value: &Value) -> Option<VocabDraft> {
    let d = sanitize_draft(value)?;
    let v = value.as_object()?;
    let r = v.get("range").and_then(Value::as_object);
    let num = |k: &str| {
        r.and_then(|r| r.get(k)).and_then(|x| {
            int_of(Some(x)).or_else(|| x.as_str().and_then(|s| s.trim().parse().ok()))
        })
    };
    let range = match (num("from"), num("to")) {
        (Some(from), Some(to)) if from >= 1 && from <= to => VocabRange { from, to },
        _ => VocabRange { from: 1, to: 1 },
    };
    let n = d.quiz.question_ids.len();
    let arr = |k: &str| v.get(k).and_then(Value::as_array);
    let methods = (0..n)
        .map(|i| {
            if arr("methods")
                .and_then(|a| a.get(i))
                .and_then(Value::as_str)
                == Some("type")
            {
                InputMethod::Type
            } else {
                InputMethod::Ink
            }
        })
        .collect();
    let typed = (0..n)
        .map(|i| {
            arr("typed")
                .and_then(|a| a.get(i))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        })
        .collect();
    let kinds: Vec<TestKind> = (0..n)
        .map(|i| {
            arr("kinds")
                .and_then(|a| a.get(i))
                .and_then(Value::as_str)
                .and_then(TestKind::parse)
                .unwrap_or(TestKind::Tfill)
        })
        .collect();
    let choices = (0..n)
        .map(|i| {
            arr("choices")
                .and_then(|a| a.get(i))
                .and_then(Value::as_array)
                .map(|c| c.iter().filter_map(|x| int_of(Some(x))).collect())
                .unwrap_or_default()
        })
        .collect();
    let paper_mode = match v
        .get("paperMode")
        .and_then(Value::as_str)
        .and_then(TestMode::parse)
    {
        Some(m) => m,
        None if kinds.iter().all(|k| *k == kinds[0]) => TestMode::Kind(kinds[0]),
        None => TestMode::Exam,
    };
    let sheet = sanitize_sheet(v.get("sheet"), n);
    let page_ink = if sheet.is_some() {
        sanitize_ops(v.get("pageInk"))
    } else {
        vec![]
    };
    let _ = bool_of;
    Some(VocabDraft {
        quiz: d.quiz,
        inks: d.inks,
        saved_at: d.saved_at,
        range,
        methods,
        typed,
        paper_mode,
        kinds,
        choices,
        sheet,
        page_ink,
    })
}
