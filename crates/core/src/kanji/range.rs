//! 出題範囲（仕様書 9.4）

use std::collections::{BTreeSet, HashSet};

use serde_json::Value;

use super::questions::{compare_refs, list_rounds};
use crate::json::int_of;
use crate::types::{Question, QuestionRef, RangeSpec, Span};

fn normalized(s: &Span) -> Span {
    if compare_refs(&s.from, &s.to).is_le() {
        *s
    } else {
        Span {
            from: s.to,
            to: s.from,
        }
    }
}

fn in_span(s: &Span, q: &QuestionRef) -> bool {
    compare_refs(&s.from, q).is_le() && compare_refs(q, &s.to).is_le()
}

/// 範囲に入る問題のIDを、問題の並び順で重複なく返す。spans は両端を含み、from と to が逆でも受け付ける。
pub fn resolve_range(questions: &[Question], range: &RangeSpec) -> Vec<String> {
    let rounds: HashSet<i64> = range.rounds.iter().copied().collect();
    let spans: Vec<Span> = range.spans.iter().map(normalized).collect();
    questions
        .iter()
        .filter(|q| {
            let r = QuestionRef::of(q);
            rounds.contains(&r.round) || spans.iter().any(|s| in_span(s, &r))
        })
        .map(|q| q.id.clone())
        .collect()
}

pub fn is_empty_range(range: &RangeSpec) -> bool {
    range.spans.is_empty() && range.rounds.is_empty()
}

fn span_label(s: &Span) -> String {
    format!(
        "第{}回{}番〜第{}回{}番",
        s.from.round, s.from.number, s.to.round, s.to.number
    )
}

/// 範囲の短い説明（例: "第49回5番〜第50回3番、第53回"）
pub fn describe_range(range: &RangeSpec) -> String {
    let mut rounds = range.rounds.clone();
    crate::sort::sort(&mut rounds);
    let parts: Vec<String> = range
        .spans
        .iter()
        .map(span_label)
        .chain(rounds.iter().map(|r| format!("第{r}回")))
        .collect();
    if parts.is_empty() {
        "（なし）".into()
    } else {
        parts.join("、")
    }
}

/// 範囲の短い説明。続いた回はまとめる（例: 「第49〜60回」「第49〜52回、第58回」）
pub fn compact_range(range: &RangeSpec) -> String {
    let rounds: Vec<i64> = range
        .rounds
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut runs = Vec::new();
    let mut i = 0;
    while i < rounds.len() {
        let mut j = i;
        while j + 1 < rounds.len() && rounds[j + 1] == rounds[j] + 1 {
            j += 1;
        }
        runs.push(if i == j {
            format!("第{}回", rounds[i])
        } else {
            format!("第{}〜{}回", rounds[i], rounds[j])
        });
        i = j + 1;
    }
    let parts: Vec<String> = range.spans.iter().map(span_label).chain(runs).collect();
    if parts.is_empty() {
        "（なし）".into()
    } else {
        parts.join("、")
    }
}

fn parse_ref(v: Option<&Value>) -> Option<QuestionRef> {
    let o = v?.as_object()?;
    Some(QuestionRef {
        round: int_of(o.get("round"))?,
        number: int_of(o.get("number"))?,
    })
}

/// 保存された値を検査して RangeSpec にする。壊れていれば None。
pub fn sanitize_range(value: Option<&Value>) -> Option<RangeSpec> {
    let v = value?.as_object()?;
    let spans = v.get("spans")?.as_array()?;
    let rounds = v.get("rounds")?.as_array()?;
    Some(RangeSpec {
        spans: spans
            .iter()
            .filter_map(|s| {
                let o = s.as_object()?;
                Some(Span {
                    from: parse_ref(o.get("from"))?,
                    to: parse_ref(o.get("to"))?,
                })
            })
            .collect(),
        rounds: rounds.iter().filter_map(|r| int_of(Some(r))).collect(),
    })
}

/// 問題に出てくるすべての回を選んだ範囲
pub fn all_rounds_range(questions: &[Question]) -> RangeSpec {
    RangeSpec {
        spans: vec![],
        rounds: list_rounds(questions),
    }
}

/// 出題設定を開いたときの範囲（仕様書 9.4）。前回の範囲を、今の問題データに合わせて戻す。
pub fn restore_range(
    questions: &[Question],
    saved: Option<&RangeSpec>,
    known_rounds: Option<&[i64]>,
) -> RangeSpec {
    let all = all_rounds_range(questions);
    let Some(saved) = saved else { return all };
    let present: HashSet<i64> = all.rounds.iter().copied().collect();
    let mut rounds: BTreeSet<i64> = saved
        .rounds
        .iter()
        .copied()
        .filter(|r| present.contains(r))
        .collect();
    if let Some(known) = known_rounds
        && !known.is_empty()
        && known.iter().all(|r| saved.rounds.contains(r))
    {
        let known: HashSet<i64> = known.iter().copied().collect();
        for r in &all.rounds {
            if !known.contains(r) {
                rounds.insert(*r);
            }
        }
    }
    let restored = RangeSpec {
        spans: saved
            .spans
            .iter()
            .filter(|s| {
                !resolve_range(
                    questions,
                    &RangeSpec {
                        spans: vec![**s],
                        rounds: vec![],
                    },
                )
                .is_empty()
            })
            .copied()
            .collect(),
        rounds: rounds.into_iter().collect(),
    };
    if resolve_range(questions, &restored).is_empty() {
        all
    } else {
        restored
    }
}
