//! 定期テストごとのデータ（仕様書 9.6。前の版の domain/tests.ts）
//!
//! テストIDは「年-学年-定期テスト」（例: 2026-2-2E）。
//! ビルドのときに data/tests.json（この TestIndex）を作り、画面でテストを選べるようにする。

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::json::{int_list, str_of};
use crate::platform::nfkc;
use crate::text::{is_ascii_digits, is_js_space, js_trim};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestInfo {
    /// テストID（例: "2026-2-2E"）
    pub id: String,
    pub year: i64,
    pub grade: i64,
    /// 定期テストの略号（例: "2E" = 後期期末）
    pub term: String,
}

/// 漢字のテスト。問題は回の番号で決まる
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KanjiTest {
    #[serde(flatten)]
    pub info: TestInfo,
    pub rounds: Vec<i64>,
}

/// COCET の小テスト
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CocetQuiz {
    /// 小テストの回（"1" なら第1回）
    pub name: String,
    /// 小テストの日付（YYYY-MM-DD）。なくてもよい
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub date: Option<String>,
    /// 単語の番号（昇順）
    pub words: Vec<i64>,
}

/// COCET のテスト。いくつかの小テストをまとめたもの
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CocetTest {
    #[serde(flatten)]
    pub info: TestInfo,
    pub quizzes: Vec<CocetQuiz>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TestIndex {
    pub kanji: Vec<KanjiTest>,
    pub coset: Vec<CocetTest>,
}

/// テストID（年-学年-テスト）を読む。形が違えば None。
/// 前の版の正規表現 `^(\d{4})-(\d{1,2})-([^\s/\\.-][^\s/\\-]*)$` と同じ
pub fn parse_test_id(id: &str) -> Option<TestInfo> {
    let mut it = id.splitn(3, '-');
    let y = it.next()?;
    let g = it.next()?;
    let term = it.next()?;
    if y.len() != 4 || !is_ascii_digits(y) || g.is_empty() || g.len() > 2 || !is_ascii_digits(g) {
        return None;
    }
    let bad = |c: char| is_js_space(c) || c == '/' || c == '\\' || c == '-';
    let mut chars = term.chars();
    let first = chars.next()?;
    if bad(first) || first == '.' || chars.any(bad) {
        return None;
    }
    Some(TestInfo {
        id: id.to_string(),
        year: y.parse().ok()?,
        grade: g.parse().ok()?,
        term: term.to_string(),
    })
}

/// 定期テストの略号の読み方。ここにないものはそのまま表示する
pub fn term_name(term: &str) -> &str {
    match term {
        "1M" => "前期中間",
        "1E" => "前期期末",
        "2M" => "後期中間",
        "2E" => "後期期末",
        _ => term,
    }
}

/// 1年の中での定期テストの順番
const TERM_ORDER: [&str; 4] = ["前期中間", "前期期末", "後期中間", "後期期末"];

/// 画面に出すテストの名前（例: "2026年 2年 後期期末"）
pub fn test_label(t: &TestInfo) -> String {
    format!("{}年 {}年 {}", t.year, t.grade, term_name(&t.term))
}

fn term_rank(term: &str) -> usize {
    let n = term_name(term);
    TERM_ORDER
        .iter()
        .position(|t| *t == n)
        .unwrap_or(TERM_ORDER.len())
}

/// 新しいテストが先になるように並べる比較（年、学年、定期テストの順）
pub fn compare_tests(a: &TestInfo, b: &TestInfo) -> std::cmp::Ordering {
    b.year
        .cmp(&a.year)
        .then(b.grade.cmp(&a.grade))
        .then(term_rank(&b.term).cmp(&term_rank(&a.term)))
        .then_with(|| a.term.cmp(&b.term))
}

/// 単語の番号の指定（例: "1-50, 61, 70〜80"）を番号の一覧にする。
/// 全角の数字・記号も受け付ける。並びは昇順で重複なし。
pub fn parse_word_list(spec: &str) -> Result<Vec<i64>, String> {
    let text = nfkc(spec);
    let text = js_trim(&text);
    if text.is_empty() {
        return Err("番号がありません".into());
    }
    let mut out = BTreeSet::new();
    for raw in text.split(|c: char| c == ',' || c == '、' || is_js_space(c)) {
        let part = js_trim(raw);
        if part.is_empty() {
            continue;
        }
        let (a, b) = match part.find(['-', '~', '〜']) {
            Some(i) => {
                let sep_len = part[i..].chars().next().map_or(1, char::len_utf8);
                (&part[..i], Some(&part[i + sep_len..]))
            }
            None => (part, None),
        };
        let ok = is_ascii_digits(a) && b.is_none_or(is_ascii_digits);
        if !ok {
            return Err(format!("番号の書き方が違います: \"{part}\""));
        }
        let from: i64 = a
            .parse()
            .map_err(|_| format!("番号の書き方が違います: \"{part}\""))?;
        let to: i64 = match b {
            Some(b) => b
                .parse()
                .map_err(|_| format!("番号の書き方が違います: \"{part}\""))?,
            None => from,
        };
        if from < 1 || to < from {
            return Err(format!("番号の範囲が違います: \"{part}\""));
        }
        for n in from..=to {
            out.insert(n);
        }
    }
    Ok(out.into_iter().collect())
}

fn info(v: &serde_json::Map<String, Value>) -> Option<TestInfo> {
    str_of(v.get("id")).and_then(parse_test_id)
}

/// tests.json を読む。壊れている項目は除く（画面で使う。検査はビルドで済んでいる）
pub fn parse_test_index(raw: &Value) -> TestIndex {
    let Some(raw) = raw.as_object() else {
        return TestIndex::default();
    };
    let mut kanji = Vec::new();
    let mut coset = Vec::new();
    for v in raw
        .get("kanji")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(v) = v.as_object() else { continue };
        if let (Some(t), Some(rounds)) = (info(v), int_list(v.get("rounds"))) {
            kanji.push(KanjiTest { info: t, rounds });
        }
    }
    for v in raw
        .get("coset")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(v) = v.as_object() else { continue };
        let Some(qs) = v.get("quizzes").and_then(Value::as_array) else {
            continue;
        };
        let Some(t) = info(v) else { continue };
        let quizzes = qs
            .iter()
            .filter_map(|q| {
                let q = q.as_object()?;
                let name = str_of(q.get("name"))?.to_string();
                let words = int_list(q.get("words"))?;
                let date = str_of(q.get("date"))
                    .filter(|d| is_date(d))
                    .map(String::from);
                Some(CocetQuiz { name, date, words })
            })
            .collect();
        coset.push(CocetTest { info: t, quizzes });
    }
    crate::sort::sort_by(&mut kanji, |a, b| compare_tests(&a.info, &b.info));
    crate::sort::sort_by(&mut coset, |a, b| compare_tests(&a.info, &b.info));
    TestIndex { kanji, coset }
}

/// COCET のテストで選んだ小テストの単語の番号（昇順）。quizzes が None ならすべての小テスト
pub fn cocet_test_words(test: &CocetTest, quizzes: Option<&[String]>) -> Vec<i64> {
    let mut set = BTreeSet::new();
    for q in &test.quizzes {
        if quizzes.is_none_or(|qs| qs.contains(&q.name)) {
            set.extend(q.words.iter().copied());
        }
    }
    set.into_iter().collect()
}

/// 日付（YYYY-MM-DD）として正しいか
pub fn is_date(v: &str) -> bool {
    let b = v.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let (y, m, d) = (&v[..4], &v[5..7], &v[8..]);
    if !(is_ascii_digits(y) && is_ascii_digits(m) && is_ascii_digits(d)) {
        return false;
    }
    let (y, m, d): (i64, u32, u32) = (y.parse().unwrap(), m.parse().unwrap(), d.parse().unwrap());
    if !(1..=12).contains(&m) || d < 1 {
        return false;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ][m as usize - 1];
    d <= days
}

/// 小テストの名前（例: "第1回（12月8日）"）。回が数字でなければそのまま
pub fn quiz_label(name: &str, date: Option<&str>) -> String {
    let n = if is_ascii_digits(name) {
        format!("第{name}回")
    } else {
        name.to_string()
    };
    match date.filter(|d| !d.is_empty()) {
        None => n,
        Some(d) => {
            let mut it = d.split('-').map(|p| p.parse::<i64>().unwrap_or(0));
            let _ = it.next();
            let m = it.next().unwrap_or(0);
            let dd = it.next().unwrap_or(0);
            format!("{n}（{m}月{dd}日）")
        }
    }
}

/// 番号の一覧を短く書く（例: [1,2,3,5] → "1〜3, 5"）
pub fn format_word_list(words: &[i64]) -> String {
    let mut sorted = words.to_vec();
    crate::sort::sort(&mut sorted);
    let mut parts = Vec::new();
    let mut i = 0;
    while i < sorted.len() {
        let mut j = i;
        while j + 1 < sorted.len() && sorted[j + 1] == sorted[j] + 1 {
            j += 1;
        }
        parts.push(if i == j {
            sorted[i].to_string()
        } else {
            format!("{}〜{}", sorted[i], sorted[j])
        });
        i = j + 1;
    }
    parts.join(", ")
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoundGroup {
    /// その回が入っている漢字のテスト。どのテストにもない回は None
    pub test: Option<KanjiTest>,
    /// 回の番号（昇順）
    pub rounds: Vec<i64>,
}

/// 回を定期テストごとに分ける。古いテストから順に並べ、どのテストにもない回は最後にまとめる。
pub fn group_rounds_by_test(rounds: &[i64], tests: &[KanjiTest]) -> Vec<RoundGroup> {
    let mut left: BTreeSet<i64> = rounds.iter().copied().collect();
    let mut sorted: Vec<&KanjiTest> = tests.iter().collect();
    crate::sort::sort_by(&mut sorted, |a, b| compare_tests(&b.info, &a.info));
    let mut groups = Vec::new();
    for test in sorted {
        let mut mine: Vec<i64> = test
            .rounds
            .iter()
            .copied()
            .filter(|r| left.contains(r))
            .collect();
        crate::sort::sort(&mut mine);
        for r in &mine {
            left.remove(r);
        }
        if !mine.is_empty() {
            groups.push(RoundGroup {
                test: Some(test.clone()),
                rounds: mine,
            });
        }
    }
    if !left.is_empty() {
        groups.push(RoundGroup {
            test: None,
            rounds: left.into_iter().collect(),
        });
    }
    groups
}

/// 英単語の範囲をテストから選ぶときに選んだもの（テストID → 小テストの回。None はそのテストのすべて）。
/// 入っていないテストは選んでいない。キーの順は入れた順（保存の JSON の順）
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TestPicks(pub Vec<(String, Option<Vec<String>>)>);

impl TestPicks {
    pub fn get(&self, id: &str) -> Option<&Option<Vec<String>>> {
        self.0.iter().find(|(k, _)| k == id).map(|(_, v)| v)
    }
    pub fn contains(&self, id: &str) -> bool {
        self.0.iter().any(|(k, _)| k == id)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// 保存用の JSON
    pub fn to_json(&self) -> Value {
        let mut m = serde_json::Map::new();
        for (k, v) in &self.0 {
            m.insert(
                k.clone(),
                match v {
                    None => Value::Null,
                    Some(qs) => Value::Array(qs.iter().cloned().map(Value::String).collect()),
                },
            );
        }
        Value::Object(m)
    }
}

/// 保存してあった TestPicks を読む。形が違えば None
pub fn parse_test_picks(v: Option<&Value>) -> Option<TestPicks> {
    let o = v?.as_object()?;
    let mut out = Vec::new();
    for (id, q) in crate::kanji::questions::js_key_order(o) {
        match q {
            Value::Null => out.push((id.clone(), None)),
            Value::Array(a) if a.iter().all(Value::is_string) => out.push((
                id.clone(),
                Some(
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect(),
                ),
            )),
            _ => {}
        }
    }
    Some(TestPicks(out))
}

/// 選んだテスト・小テストの単語の番号（昇順・重複なし）。一覧にないテストは無視する
pub fn picked_words(tests: &[CocetTest], picks: &TestPicks) -> Vec<i64> {
    let mut set = BTreeSet::new();
    for t in tests {
        let Some(p) = picks.get(&t.info.id) else {
            continue;
        };
        set.extend(cocet_test_words(t, p.as_deref()));
    }
    set.into_iter().collect()
}

/// 選んだテストのうち、一覧にあって小テストが1つ以上選ばれているもの（一覧の順）
pub fn picked_tests<'a>(tests: &'a [CocetTest], picks: &TestPicks) -> Vec<&'a CocetTest> {
    tests
        .iter()
        .filter(|t| match picks.get(&t.info.id) {
            None => false,
            Some(on) => t
                .quizzes
                .iter()
                .any(|q| on.as_ref().is_none_or(|on| on.contains(&q.name))),
        })
        .collect()
}

/// 小テストを1つ選ぶ・外す。そのテストの小テストがすべて選ばれたら None、1つもなければテストごと外す
pub fn toggle_quiz_pick(picks: &TestPicks, test: &CocetTest, name: &str) -> TestPicks {
    let all: Vec<String> = test.quizzes.iter().map(|q| q.name.clone()).collect();
    let cur: Vec<String> = match picks.get(&test.info.id) {
        Some(Some(v)) => v.clone(),
        Some(None) => all.clone(),
        None => vec![],
    };
    let next: Vec<String> = all
        .iter()
        .filter(|n| {
            if n.as_str() == name {
                !cur.contains(n)
            } else {
                cur.contains(n)
            }
        })
        .cloned()
        .collect();
    let full = next.len() == all.len();
    set_test_pick(picks, test, Some(if full { None } else { Some(next) }))
}

/// テストの選び方を変える（None（undefined）か空の配列はテストごと外す）
pub fn set_test_pick(
    picks: &TestPicks,
    test: &CocetTest,
    quizzes: Option<Option<Vec<String>>>,
) -> TestPicks {
    let mut rest: Vec<(String, Option<Vec<String>>)> = picks
        .0
        .iter()
        .filter(|(id, _)| *id != test.info.id)
        .cloned()
        .collect();
    match quizzes {
        None => {}
        Some(Some(v)) if v.is_empty() => {}
        Some(q) => rest.push((test.info.id.clone(), q)),
    }
    TestPicks(rest)
}

/// 範囲の説明（例: "2026年 2年 後期期末、2026年 2年 後期中間 第1回（12月8日）"）
pub fn picks_label(tests: &[CocetTest], picks: &TestPicks) -> String {
    picked_tests(tests, picks)
        .iter()
        .map(|t| {
            let on = picks.get(&t.info.id).cloned().flatten();
            let names: Vec<&CocetQuiz> = t
                .quizzes
                .iter()
                .filter(|q| on.as_ref().is_none_or(|on| on.contains(&q.name)))
                .collect();
            if names.len() == t.quizzes.len() {
                test_label(&t.info)
            } else {
                format!(
                    "{} {}",
                    test_label(&t.info),
                    names
                        .iter()
                        .map(|q| quiz_label(&q.name, q.date.as_deref()))
                        .collect::<Vec<_>>()
                        .join("・")
                )
            }
        })
        .collect::<Vec<_>>()
        .join("、")
}

/// 使われていない import の警告を出さないため
#[allow(dead_code)]
fn _unused(_: BTreeMap<(), ()>, _: HashSet<()>) {}
