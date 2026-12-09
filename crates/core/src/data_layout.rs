//! 問題データのリポジトリ（kakitori-data）のファイルから、サイトで読むデータを作る（仕様書 9.6）。
//!
//! ```text
//!   kanji/<テストID>/kanji.json  →  data/questions.json（全テストをまとめたもの。形は仕様書 9.2）
//!   coset/coset.csv              →  data/vocab.json（形は仕様書 13.2）
//!   coset/<テストID>.json         ┐
//!   kanji/ のテストの一覧         ┴→  data/tests.json（TestIndex）
//! ```

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde_json::{Map, Value};

use crate::kanji::questions::{js_key_order, parse_questions};
use crate::test_index::{
    CocetQuiz, CocetTest, KanjiTest, TestIndex, compare_tests, is_date, parse_test_id,
    parse_word_list,
};
use crate::text::is_ascii_digits;
use crate::vocab::words::{Word, parse_words};

pub const COCET_CSV: &str = "coset/coset.csv";

pub struct BuiltData {
    /// {"回":{"番号":{kanji,yomi,furu,imi}}}（キーの並びは JavaScript と同じ）
    pub questions: Value,
    pub vocab: Vec<Word>,
    pub index: TestIndex,
    pub errors: Vec<String>,
}

impl BuiltData {
    /// 漢字の問題の数
    pub fn question_count(&self) -> usize {
        self.questions.as_object().map_or(0, |m| {
            m.values().filter_map(Value::as_object).map(Map::len).sum()
        })
    }
}

/// 使うファイルか（kanji/<ID>/kanji.json、coset/coset.csv、coset/<ID>.json）
pub fn is_data_path(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["kanji", id, "kanji.json"] => !id.is_empty(),
        ["coset", "coset.csv"] => true,
        ["coset", name] => name.len() > ".json".len() && name.ends_with(".json"),
        _ => false,
    }
}

/// CSV を読む（RFC 4180。"" で囲んだ中のカンマ・改行・"" に対応）
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let s = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if quoted {
            if c == '"' {
                if it.peek() == Some(&'"') {
                    field.push('"');
                    it.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' {
            quoted = true;
        } else if c == ',' {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && it.peek() == Some(&'\n') {
                it.next();
            }
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|r| r.iter().any(|f| !f.trim().is_empty()));
    rows
}

/// CSV に書き出す
pub fn to_csv(rows: &[Vec<String>]) -> String {
    let cell = |v: &str| {
        if v.contains(['"', ',', '\r', '\n']) {
            format!("\"{}\"", v.replace('"', "\"\""))
        } else {
            v.to_string()
        }
    };
    let mut out: String = rows
        .iter()
        .map(|r| r.iter().map(|c| cell(c)).collect::<Vec<_>>().join(","))
        .collect::<Vec<_>>()
        .join("\n");
    out.push('\n');
    out
}

pub const CSV_COLUMNS: [&str; 7] = ["n", "en", "ja", "ex", "exja", "form", "ipa"];
/// なくてもよい列
const OPTIONAL_COLUMNS: [&str; 2] = ["form", "ipa"];

/// coset.csv（1行目は見出し n,en,ja,ex,exja,form,ipa。form・ipa はなくてよい）を単語の一覧にする
pub fn parse_cocet_csv(text: &str) -> (Vec<Word>, Vec<String>) {
    let rows = parse_csv(text);
    let header: Vec<String> = rows
        .first()
        .map(|r| r.iter().map(|h| h.trim().to_string()).collect())
        .unwrap_or_default();
    let missing: Vec<&str> = CSV_COLUMNS
        .iter()
        .copied()
        .filter(|c| !OPTIONAL_COLUMNS.contains(c) && !header.iter().any(|h| h == c))
        .collect();
    if !missing.is_empty() {
        return (
            vec![],
            vec![format!(
                "{COCET_CSV}: 1行目の見出しに {} がありません",
                missing.join(", ")
            )],
        );
    }
    let raw: Vec<Value> = rows
        .iter()
        .skip(1)
        .map(|r| {
            let mut o = Map::new();
            for (i, h) in header.iter().enumerate() {
                o.insert(
                    h.clone(),
                    Value::String(r.get(i).cloned().unwrap_or_default()),
                );
            }
            let n = o
                .get("n")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let nv = if !n.is_empty() && is_ascii_digits(&n) {
                n.parse::<i64>()
                    .map(Value::from)
                    .unwrap_or(Value::String(n))
            } else {
                Value::String(n)
            };
            o.insert("n".into(), nv);
            Value::Object(o)
        })
        .collect();
    let r = parse_words(&Value::Array(raw));
    (
        r.words,
        r.errors
            .into_iter()
            .map(|e| format!("{COCET_CSV}: {e}"))
            .collect(),
    )
}

/// coset/<テストID>.json（{"小テストの回": "1-100" か [番号, ...]}）を小テストの一覧にする。
/// 回は数字なら数の順に並べる。
pub fn parse_cocet_test_json(
    path: &str,
    raw: &Value,
    known: &HashSet<i64>,
) -> (Vec<CocetQuiz>, Vec<String>) {
    let mut errors = Vec::new();
    let mut quizzes = Vec::new();
    let Some(obj) = raw.as_object() else {
        return (
            quizzes,
            vec![format!(
                "{path}: オブジェクト（{{\"1\": \"1-100\"}} の形）ではありません"
            )],
        );
    };
    for (name, entry) in js_key_order(obj) {
        // {"date": "2026-12-08", "words": "351-375"} の形なら日付も持つ
        let mut date = None;
        let mut v = entry;
        if let Some(e) = entry.as_object() {
            if let Some(d) = e.get("date") {
                match d.as_str().filter(|d| is_date(d)) {
                    Some(d) => date = Some(d.to_string()),
                    None => {
                        errors.push(format!("{path}: 小テスト「{name}」の date は \"2026-12-08\" の形で書いてください"));
                        continue;
                    }
                }
            }
            v = e.get("words").unwrap_or(&Value::Null);
        }
        let words: Vec<i64> = if let Some(s) = v.as_str() {
            match parse_word_list(s) {
                Ok(w) => w,
                Err(e) => {
                    errors.push(format!("{path}: 小テスト「{name}」: {e}"));
                    continue;
                }
            }
        } else if let Some(list) = v
            .as_array()
            .filter(|a| a.iter().all(|n| n.as_i64().is_some_and(|n| n >= 1)))
        {
            let set: BTreeSet<i64> = list.iter().filter_map(Value::as_i64).collect();
            set.into_iter().collect()
        } else {
            errors.push(format!(
                "{path}: 小テスト「{name}」の番号は \"1-100\" か番号の配列で書いてください"
            ));
            continue;
        };
        let unknown: Vec<String> = words
            .iter()
            .filter(|n| !known.contains(n))
            .map(i64::to_string)
            .collect();
        if !unknown.is_empty() {
            let more = if unknown.len() > 5 { " など" } else { "" };
            errors.push(format!(
                "{path}: 小テスト「{name}」の番号 {}{more} が {COCET_CSV} にありません",
                unknown
                    .iter()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            continue;
        }
        if words.is_empty() {
            errors.push(format!("{path}: 小テスト「{name}」に番号がありません"));
            continue;
        }
        quizzes.push(CocetQuiz {
            name: name.clone(),
            date,
            words,
        });
    }
    let num = |s: &str| {
        if is_ascii_digits(s) && !s.is_empty() {
            s.parse::<f64>().unwrap_or(f64::INFINITY)
        } else {
            f64::INFINITY
        }
    };
    crate::sort::sort_by(&mut quizzes, |a, b| {
        num(&a.name)
            .partial_cmp(&num(&b.name))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.cmp(&b.name))
    });
    if quizzes.is_empty() && errors.is_empty() {
        errors.push(format!("{path}: 小テストがありません"));
    }
    (quizzes, errors)
}

/// JSON を JavaScript の JSON.parse → JSON.stringify と同じキーの並びにする
pub fn js_ordered(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            js_key_order(m)
                .into_iter()
                .map(|(k, v)| (k.clone(), js_ordered(v)))
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(js_ordered).collect()),
        other => other.clone(),
    }
}

/// 問題データのリポジトリのファイル（パス → 中身）から、サイトのデータを作って検査する。
/// errors が空でなければ、ビルドを止める。
pub fn build_data(files: &BTreeMap<String, String>) -> BuiltData {
    let mut errors: Vec<String> = Vec::new();
    let mut questions = Map::new();
    let mut owner: HashMap<String, String> = HashMap::new();
    let mut kanji: Vec<KanjiTest> = Vec::new();
    let mut coset: Vec<CocetTest> = Vec::new();

    let read_json = |path: &str, errors: &mut Vec<String>| -> Option<Value> {
        match serde_json::from_str::<Value>(files.get(path).map_or("", String::as_str)) {
            Ok(v) => Some(v),
            Err(e) => {
                errors.push(format!("{path}: JSON として読めません（{e}）"));
                None
            }
        }
    };

    let paths: Vec<&String> = files.keys().filter(|p| is_data_path(p)).collect();
    for path in paths.iter().filter(|p| p.starts_with("kanji/")) {
        let id = path.split('/').nth(1).unwrap_or("");
        let Some(info) = parse_test_id(id) else {
            errors.push(format!(
                "{path}: フォルダー名「{id}」が「年-学年-定期テスト」の形ではありません"
            ));
            continue;
        };
        let Some(raw) = read_json(path, &mut errors) else {
            continue;
        };
        let parsed = parse_questions(&raw);
        let had_errors = !parsed.errors.is_empty();
        errors.extend(parsed.errors.iter().map(|e| format!("{path}: {e}")));
        if had_errors {
            continue;
        }
        let rounds: BTreeSet<i64> = parsed.questions.iter().map(|q| q.round as i64).collect();
        if rounds.is_empty() {
            errors.push(format!("{path}: 問題がありません"));
            continue;
        }
        let mut clash = false;
        for r in &rounds {
            if let Some(other) = owner.get(&r.to_string()) {
                errors.push(format!(
                    "{path}: 第{r}回が {other} にもあります（問題IDは「回-番号」なので、回はテストをまたいで重ならないようにしてください）"
                ));
                clash = true;
            }
        }
        if clash {
            continue;
        }
        if let Some(obj) = raw.as_object() {
            for (round, items) in js_key_order(obj) {
                owner.insert(round.clone(), id.to_string());
                questions.insert(round.clone(), js_ordered(items));
            }
        }
        kanji.push(KanjiTest {
            info,
            rounds: rounds.into_iter().collect(),
        });
    }
    if kanji.is_empty() && errors.is_empty() {
        errors.push("kanji/<テストID>/kanji.json が1つもありません".into());
    }

    let mut vocab = Vec::new();
    match files.get(COCET_CSV) {
        None => errors.push(format!("{COCET_CSV} がありません")),
        Some(csv) => {
            let (w, e) = parse_cocet_csv(csv);
            vocab = w;
            errors.extend(e);
        }
    }
    let known: HashSet<i64> = vocab.iter().map(|w| w.n).collect();
    for path in paths
        .iter()
        .filter(|p| p.starts_with("coset/") && p.ends_with(".json"))
    {
        let id = &path["coset/".len()..path.len() - ".json".len()];
        let Some(info) = parse_test_id(id) else {
            errors.push(format!(
                "{path}: ファイル名「{id}」が「年-学年-定期テスト」の形ではありません"
            ));
            continue;
        };
        let Some(raw) = read_json(path, &mut errors) else {
            continue;
        };
        let (quizzes, e) = parse_cocet_test_json(path, &raw, &known);
        errors.extend(e);
        if !quizzes.is_empty() {
            coset.push(CocetTest { info, quizzes });
        }
    }

    crate::sort::sort_by(&mut kanji, |a, b| compare_tests(&a.info, &b.info));
    crate::sort::sort_by(&mut coset, |a, b| compare_tests(&a.info, &b.info));
    // 回のキーは JavaScript と同じ並び（整数は小さい順）
    let questions = js_ordered(&Value::Object(questions));
    BuiltData {
        questions,
        vocab,
        index: TestIndex { kanji, coset },
        errors,
    }
}

/// 出来上がった3つのファイル（questions.json・vocab.json・tests.json）を互いに照らして検査する
pub fn check_outputs(questions: &Value, vocab: &Value, tests: &Value) -> (String, Vec<String>) {
    let q = parse_questions(questions);
    let w = parse_words(vocab);
    let mut errors: Vec<String> = q
        .errors
        .iter()
        .map(|e| format!("questions.json: {e}"))
        .collect();
    errors.extend(w.errors.iter().map(|e| format!("vocab.json: {e}")));
    let index = crate::test_index::parse_test_index(tests);
    let rounds: HashSet<i64> = q.questions.iter().map(|x| x.round as i64).collect();
    let ns: HashSet<i64> = w.words.iter().map(|x| x.n).collect();
    for t in &index.kanji {
        for r in t.rounds.iter().filter(|r| !rounds.contains(r)) {
            errors.push(format!(
                "tests.json: {}: 第{r}回の問題がありません",
                t.info.id
            ));
        }
    }
    for t in &index.coset {
        for z in &t.quizzes {
            for n in z.words.iter().filter(|n| !ns.contains(n)) {
                errors.push(format!(
                    "tests.json: {} 小テスト{}: {n}番の単語がありません",
                    t.info.id, z.name
                ));
            }
        }
    }
    let summary = format!(
        "漢字 {} 問（テスト {} 個）、英単語 {} 語（テスト {} 個）",
        q.questions.len(),
        index.kanji.len(),
        w.words.len(),
        index.coset.len()
    );
    (summary, errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &[(&str, &str)]) -> BTreeMap<String, String> {
        list.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    const CSV: &str = "n,en,ja,ex,exja,form\n1,study,【動】勉強する,I study.,私は勉強する。,study\n2,read,【動】読む,\"I read, a lot.\",私はたくさん読む。,\n";
    const KANJI: &str = r#"{"2":{"1":{"kanji":"漢字","yomi":"かんじ","furu":"かんじを書く","imi":"文字"}},"1":{"1":{"kanji":"山","yomi":"やま","furu":"やまに登る","imi":"高い所"}}}"#;

    #[test]
    fn data_paths() {
        assert!(is_data_path("kanji/2026-2-2M/kanji.json"));
        assert!(is_data_path("coset/coset.csv"));
        assert!(is_data_path("coset/2026-2-2E.json"));
        assert!(!is_data_path("coset/a/b.json"));
        assert!(!is_data_path("kanji/x.json"));
        assert!(!is_data_path("README.md"));
    }

    #[test]
    fn csv_quotes_and_newlines() {
        let rows = parse_csv("\u{FEFF}a,\"b,\"\"c\"\"\"\r\n\"x\ny\",z\n\n");
        assert_eq!(
            rows,
            vec![
                vec!["a".to_string(), "b,\"c\"".into()],
                vec!["x\ny".into(), "z".into()]
            ]
        );
        assert_eq!(to_csv(&rows), "a,\"b,\"\"c\"\"\"\n\"x\ny\",z\n");
    }

    #[test]
    fn builds_data() {
        let d = build_data(&files(&[
            ("kanji/2026-2-2M/kanji.json", KANJI),
            ("coset/coset.csv", CSV),
            (
                "coset/2026-2-2E.json",
                r#"{"10":"2","2":{"date":"2026-12-08","words":[1,1]}}"#,
            ),
            ("other.txt", "x"),
        ]));
        assert!(d.errors.is_empty(), "{:?}", d.errors);
        assert_eq!(
            serde_json::to_string(&d.questions).unwrap().find("\"1\""),
            Some(1)
        );
        assert_eq!(d.question_count(), 2);
        assert_eq!(d.vocab.len(), 2);
        assert_eq!(d.vocab[1].ex, "I read, a lot.");
        assert_eq!(d.vocab[1].form, "read");
        assert_eq!(d.index.kanji[0].rounds, vec![1, 2]);
        let q = &d.index.coset[0].quizzes;
        assert_eq!(
            q.iter().map(|z| z.name.as_str()).collect::<Vec<_>>(),
            vec!["2", "10"]
        );
        assert_eq!(q[0].date.as_deref(), Some("2026-12-08"));
        assert_eq!(q[0].words, vec![1]);
    }

    #[test]
    fn reports_errors() {
        let d = build_data(&files(&[
            ("kanji/2026-2-2M/kanji.json", KANJI),
            ("kanji/2026-2-2E/kanji.json", KANJI),
            ("kanji/bad/kanji.json", KANJI),
            ("coset/coset.csv", "n,en\n1,a\n"),
            ("coset/2026-2-2E.json", r#"{"1":"5"}"#),
        ]));
        let all = d.errors.join("\n");
        assert!(all.contains("第1回が 2026-2-2E にもあります"), "{all}");
        assert!(all.contains("フォルダー名「bad」"), "{all}");
        assert!(all.contains("見出しに ja, ex, exja がありません"), "{all}");
        assert!(
            all.contains("番号 5 が coset/coset.csv にありません"),
            "{all}"
        );
    }

    #[test]
    fn checks_outputs() {
        let d = build_data(&files(&[
            ("kanji/2026-2-2M/kanji.json", KANJI),
            ("coset/coset.csv", CSV),
        ]));
        let tests = serde_json::to_value(&d.index).unwrap();
        let vocab = serde_json::to_value(&d.vocab).unwrap();
        let (summary, errors) = check_outputs(&d.questions, &vocab, &tests);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            summary,
            "漢字 2 問（テスト 1 個）、英単語 2 語（テスト 0 個）"
        );
    }
}
