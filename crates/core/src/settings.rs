//! 端末ごとの設定（localStorage）。JSONの書き出しには含めない（仕様書 7.3）。
//! 前の版の storage/settings.ts と state/vocab/settings.svelte.ts の読み書き

use serde::Serialize;
use serde_json::Value;

use crate::ink::PenWidth;
use crate::json::{bool_of, int_of, num_of, str_of};
use crate::kanji::range::sanitize_range;
use crate::test_index::{TestPicks, parse_test_picks};
use crate::types::RangeSpec;
use crate::vocab::records::VocabRange;

pub const SETTINGS_KEY: &str = "kanji-study:settings";
pub const VOCAB_SETTINGS_KEY: &str = "kanji-study:vocab-settings";
pub const KANJI_TEST_KEY: &str = "kanji-study:kanji-test";
pub const LAST_EXPORT_KANJI_KEY: &str = "kanji-study:last-export-at";
pub const LAST_EXPORT_VOCAB_KEY: &str = "kanji-study:last-export-at:vocab";

/// ペンの設定は漢字・英単語で共通。出題範囲などは漢字の前回の選択
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub pen_width: PenWidth,
    pub pen_only: bool,
    /// 出題で、最後に間違えた問題を優先する
    pub prioritize_wrong: bool,
    /// 出題で、まだ解いていない問題を優先する
    pub prioritize_unanswered: bool,
    /// 最後に使った出題範囲（仕様書 9.4）
    pub last_range: Option<RangeSpec>,
    /// last_range を保存したときに問題データにあった回
    pub last_known_rounds: Option<Vec<i64>>,
    /// 最後に選んだ問題数。0 は「すべて」
    pub last_count: usize,
    /// 書いて答える回を、1問ずつその場で採点する
    pub grade_each: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            pen_width: PenWidth::Normal,
            pen_only: false,
            prioritize_wrong: false,
            prioritize_unanswered: false,
            last_range: None,
            last_known_rounds: None,
            last_count: 10,
            grade_each: false,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SettingsJson<'a> {
    pen_width: &'a str,
    pen_only: bool,
    prioritize_wrong: bool,
    prioritize_unanswered: bool,
    last_range: &'a Option<RangeSpec>,
    last_known_rounds: &'a Option<Vec<i64>>,
    last_count: usize,
    grade_each: bool,
}

impl Settings {
    /// 読めない・壊れているときは初期値に戻す
    pub fn parse(raw: Option<&str>) -> Settings {
        let d = Settings::default();
        let Some(v) = raw.and_then(|s| serde_json::from_str::<Value>(s).ok()) else {
            return d;
        };
        let Some(v) = v.as_object() else { return d };
        // 以前の設定（両方まとめた prioritize）は、両方の初期値として引き継ぐ
        let legacy = bool_of(v.get("prioritize"));
        let flag = |k: &str, fallback: bool| bool_of(v.get(k)).or(legacy).unwrap_or(fallback);
        Settings {
            pen_width: str_of(v.get("penWidth"))
                .and_then(PenWidth::parse)
                .unwrap_or(d.pen_width),
            pen_only: bool_of(v.get("penOnly")).unwrap_or(d.pen_only),
            prioritize_wrong: flag("prioritizeWrong", d.prioritize_wrong),
            prioritize_unanswered: flag("prioritizeUnanswered", d.prioritize_unanswered),
            last_range: sanitize_range(v.get("lastRange")),
            last_known_rounds: v
                .get("lastKnownRounds")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|r| int_of(Some(r))).collect()),
            last_count: num_of(v.get("lastCount"))
                .filter(|n| *n >= 0.0)
                .map_or(d.last_count, |n| n.floor() as usize),
            grade_each: bool_of(v.get("gradeEach")).unwrap_or(d.grade_each),
        }
    }

    pub fn to_json_string(&self) -> String {
        serde_json::to_string(&SettingsJson {
            pen_width: self.pen_width.key(),
            pen_only: self.pen_only,
            prioritize_wrong: self.prioritize_wrong,
            prioritize_unanswered: self.prioritize_unanswered,
            last_range: &self.last_range,
            last_known_rounds: &self.last_known_rounds,
            last_count: self.last_count,
            grade_each: self.grade_each,
        })
        .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VocabTarget {
    #[default]
    All,
    Review,
}

/// 英単語の端末ごとの設定
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VocabSettings {
    /// 最後に使った範囲（データを読んだあとに sanitize_vocab_range で直して使う）
    pub range: Option<VocabRange>,
    /// 問題数。0 は「すべて」
    pub count: usize,
    /// 出題する単語: 範囲のすべて / 範囲の中の復習リスト
    pub target: VocabTarget,
    /// 書き取りで最初に使う答え方
    pub write_input: crate::draft::InputMethod,
    /// 範囲をテストから選ぶときに選んだテストと小テスト。None は番号で指定
    pub picks: Option<TestPicks>,
}

impl VocabSettings {
    pub fn parse(raw: Option<&str>) -> VocabSettings {
        let d = VocabSettings::default();
        let Some(v) = raw.and_then(|s| serde_json::from_str::<Value>(s).ok()) else {
            return d;
        };
        let Some(v) = v.as_object() else { return d };
        let r = v.get("range").and_then(Value::as_object);
        let range = r.and_then(|r| {
            Some(VocabRange {
                from: int_of(r.get("from"))?,
                to: int_of(r.get("to"))?,
            })
        });
        let picks = if v.contains_key("picks") {
            parse_test_picks(v.get("picks"))
        } else {
            match str_of(v.get("test")).filter(|s| !s.is_empty()) {
                None => None,
                Some(t) => {
                    let quizzes = v
                        .get("quizzes")
                        .and_then(Value::as_array)
                        .filter(|a| a.iter().all(Value::is_string))
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(String::from))
                                .collect()
                        });
                    Some(TestPicks(vec![(t.to_string(), quizzes)]))
                }
            }
        };
        VocabSettings {
            range,
            count: num_of(v.get("count"))
                .filter(|n| *n >= 0.0)
                .map_or(d.count, |n| n.floor() as usize),
            target: if str_of(v.get("target")) == Some("review") {
                VocabTarget::Review
            } else {
                VocabTarget::All
            },
            write_input: if str_of(v.get("writeInput")) == Some("type") {
                crate::draft::InputMethod::Type
            } else {
                crate::draft::InputMethod::Ink
            },
            picks,
        }
    }

    pub fn to_json_string(&self) -> String {
        let mut m = serde_json::Map::new();
        m.insert(
            "range".into(),
            serde_json::to_value(self.range).unwrap_or(Value::Null),
        );
        m.insert("count".into(), Value::from(self.count));
        m.insert(
            "target".into(),
            Value::from(if self.target == VocabTarget::Review {
                "review"
            } else {
                "all"
            }),
        );
        m.insert(
            "writeInput".into(),
            Value::from(if self.write_input == crate::draft::InputMethod::Type {
                "type"
            } else {
                "ink"
            }),
        );
        m.insert(
            "picks".into(),
            self.picks.as_ref().map_or(Value::Null, TestPicks::to_json),
        );
        Value::Object(m).to_string()
    }
}

/// 選んだ漢字のテスト（localStorage の kanji-study:kanji-test）。
/// None はすべて（保存しない）、Some(空) は1つも選んでいない（"none"）
pub fn parse_kanji_tests(raw: Option<&str>) -> Option<Vec<String>> {
    let raw = raw?;
    if raw == "none" {
        return Some(vec![]);
    }
    let ids: Vec<String> = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    if ids.is_empty() { None } else { Some(ids) }
}

pub fn kanji_tests_to_string(sel: &Option<Vec<String>>) -> Option<String> {
    match sel {
        None => None,
        Some(v) if v.is_empty() => Some("none".into()),
        Some(v) => Some(v.join(",")),
    }
}
