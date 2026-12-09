//! 前の TypeScript 版と同じ結果になるかを確かめる。
//! fixtures/parity-example.json は、前の版（taitan291/kakitori）の関数に見本の単語を通した結果
//! （fixtures/parity.mts で作った）。本物のデータで確かめるときは
//! `PARITY_VOCAB=… PARITY_FILE=… cargo test -p kakitori-core --test parity` とする。

use kakitori_core::freehand;
use kakitori_core::ink::{Point, StrokeOp, Tool, pen_outline};
use kakitori_core::random::{Rng, Seeded, shuffle};
use kakitori_core::test_index::{parse_test_id, parse_word_list};
use kakitori_core::text::to_katakana;
use kakitori_core::vocab::meaning::*;
use kakitori_core::vocab::modes::{ChoiceDir, TestKind, TestMode};
use kakitori_core::vocab::paper::{auto_grade, build_paper};
use kakitori_core::vocab::sheet::{SheetInput, approx_measure, layout_sheet, sheet_answer_text};
use kakitori_core::vocab::words::*;
use serde_json::{Value, json};

fn load() -> (Vec<Word>, Value) {
    let dir = env!("CARGO_MANIFEST_DIR");
    let vocab =
        std::env::var("PARITY_VOCAB").unwrap_or(format!("{dir}/tests/fixtures/example-vocab.json"));
    let file =
        std::env::var("PARITY_FILE").unwrap_or(format!("{dir}/tests/fixtures/parity-example.json"));
    let words =
        parse_words(&serde_json::from_str(&std::fs::read_to_string(vocab).unwrap()).unwrap()).words;
    let expected: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    (words, expected)
}

fn hits_json(h: &[Hit]) -> Value {
    Value::Array(
        h.iter()
            .map(|h| json!({"start": h.start, "length": h.length}))
            .collect(),
    )
}

fn close(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(
                (x - y).abs() <= 1e-9 * (1.0 + x.abs()),
                "{path}: {x} != {y}"
            );
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: 長さ");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in y {
                if !x.contains_key(k) && *v == Value::Bool(false) {
                    continue;
                }
                close(x.get(k).unwrap_or(&Value::Null), v, &format!("{path}.{k}"));
            }
            for k in x.keys() {
                assert!(
                    y.contains_key(k) || x[k] == Value::Bool(false),
                    "{path}: 余分な {k}"
                );
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

#[test]
fn words_and_meanings() {
    let (words, exp) = load();
    let per = exp["perWord"].as_array().unwrap();
    assert_eq!(per.len(), words.len());
    for (w, e) in words.iter().zip(per) {
        let n = w.n;
        assert_eq!(hits_json(&find_hits(&w.ex, &w.form)), e["hits"], "{n} hits");
        let blank = blank_info(w).map(|b| json!({"hits": hits_json(&b.hits), "answer": b.answer}));
        assert_eq!(blank.unwrap_or(Value::Null), e["blank"], "{n} blank");
        let parts: Vec<Value> = sentence_parts(w)
            .iter()
            .map(|p| json!({"text": p.text, "target": p.target}))
            .collect();
        assert_eq!(Value::Array(parts), e["parts"], "{n} parts");
        let senses: Vec<Value> = senses(&w.ja)
            .iter()
            .map(|s| json!({"pos": s.pos, "items": s.items}))
            .collect();
        assert_eq!(Value::Array(senses), e["senses"], "{n} senses {}", w.ja);
        let items = meaning_items(&w.ja);
        let variants: Vec<Vec<String>> = items.iter().map(|i| item_variants(i)).collect();
        assert_eq!(json!(variants), e["variants"], "{n} variants");
        let stems: Vec<String> = items.iter().map(|i| meaning_stem(i)).collect();
        assert_eq!(json!(stems), e["stems"], "{n} stems");
        let cores: Vec<String> = items.iter().map(|i| core_ja(i)).collect();
        assert_eq!(json!(cores), e["cores"], "{n} cores");
        assert_eq!(
            json!(context_meanings(&w.ja, &w.exja)),
            e["ctx"],
            "{n} ctx {} / {}",
            w.ja,
            w.exja
        );
        assert_eq!(
            json!(context_label(&w.ja, &w.exja, " / ")),
            e["label"],
            "{n} label"
        );
        let ch: Vec<Value> = context_hits(&w.ja, &w.exja)
            .iter()
            .map(|h| json!({"start": h.start, "length": h.length}))
            .collect();
        assert_eq!(Value::Array(ch), e["ctxHits"], "{n} ctxHits");
        for g in e["grades"].as_array().unwrap() {
            let typed = g[0].as_str().unwrap();
            assert_eq!(
                json!(grade_meaning(&w.ja, &w.exja, typed)),
                g[1],
                "{n} grade {typed:?}"
            );
        }
        assert_eq!(json!(part_of_speech(&w.ja)), e["pos"], "{n} pos");
        let split: Vec<Value> = split_meaning(&w.ja)
            .iter()
            .map(|p| json!({"pos": p.pos, "text": p.text}))
            .collect();
        assert_eq!(Value::Array(split), e["split"], "{n} split");
        assert_eq!(
            json!([
                normalize_typed(&format!(" {}  ’s ", w.en)),
                normalize_answer(&w.form)
            ]),
            e["norm"],
            "{n} norm"
        );
        assert_eq!(
            json!([
                sheet_answer_text(w, TestKind::Tchoose),
                sheet_answer_text(w, TestKind::Tmean)
            ]),
            e["sheetAnswer"],
            "{n} sheetAnswer"
        );
        let first = items.first().cloned().unwrap_or_default();
        assert_eq!(
            json!([
                auto_grade(w, TestKind::Tfill, &w.form),
                auto_grade(w, TestKind::Tfill, &w.form.to_uppercase()),
                auto_grade(w, TestKind::Tmean, &first)
            ]),
            e["auto"],
            "{n} auto"
        );
    }
}

#[test]
fn papers_and_sheet() {
    let (words, exp) = load();
    let mut rng = Seeded::new(42);
    let range: Vec<Word> = words.iter().take(25).cloned().collect();
    let order: Vec<Word> = shuffle(&range, &mut rng)
        .into_iter()
        .filter(|w| blank_info(w).is_some())
        .collect();
    let exam = build_paper(TestMode::Exam, &order, &range, &words, &mut rng);
    let paper_json = |p: &kakitori_core::vocab::paper::VocabPaper| {
        json!({
            "mode": p.mode.as_str(),
            "numbers": p.numbers,
            "kinds": p.kinds.iter().map(|k| k.as_str()).collect::<Vec<_>>(),
            "choices": p.choices,
        })
    };
    assert_eq!(paper_json(&exam), exp["exam"]);
    let single = build_paper(
        TestMode::Kind(TestKind::Tchoose),
        &range[..5],
        &range,
        &words,
        &mut rng,
    );
    assert_eq!(paper_json(&single), exp["single"]);
    let choices: Vec<Vec<i64>> = range[..5]
        .iter()
        .map(|w| {
            make_choices(w, ChoiceDir::Ej, &range, &words, &mut rng, 4)
                .iter()
                .map(|c| c.n)
                .collect()
        })
        .collect();
    assert_eq!(json!(choices), exp["choices"]);
    let lookup = |n: i64| words.iter().find(|w| w.n == n).cloned();
    let sheet = layout_sheet(
        &SheetInput {
            paper: &exam,
            word: &lookup,
            subtitle: "No.1〜25".into(),
        },
        &approx_measure,
    );
    close(
        &serde_json::to_value(&sheet).unwrap(),
        &exp["sheet"],
        "sheet",
    );
}

#[test]
fn strokes_and_small_things() {
    let (_, exp) = load();
    let pts = |v: Vec<(f64, f64, Option<f64>)>| {
        v.into_iter()
            .map(|(x, y, p)| Point { x, y, p })
            .collect::<Vec<_>>()
    };
    let strokes = vec![
        pts(vec![
            (0.1, 0.1, None),
            (0.2, 0.15, None),
            (0.3, 0.3, None),
            (0.35, 0.5, None),
            (0.36, 0.52, None),
            (0.5, 0.6, None),
        ]),
        pts(vec![(0.5, 0.5, None)]),
        pts(vec![(0.5, 0.5, None), (0.6, 0.5, None)]),
        pts(vec![
            (0.1, 0.1, Some(0.2)),
            (0.15, 0.12, Some(0.5)),
            (0.2, 0.2, Some(0.9)),
            (0.1, 0.25, Some(0.4)),
            (0.3, 0.3, Some(0.3)),
        ]),
        (0..40)
            .map(|i| Point {
                x: 0.1 + 0.02 * i as f64,
                y: 0.5 + 0.1 * (i as f64 / 3.0).sin(),
                p: None,
            })
            .collect(),
    ];
    let mut outlines = Vec::new();
    for p in strokes {
        for c in [true, false] {
            let op = StrokeOp {
                tool: Tool::Pen,
                width: 0.016,
                points: p.clone(),
            };
            outlines.push(pen_outline(&op, c));
        }
    }
    close(&json!(outlines), &exp["outlines"], "outlines");
    let _ = freehand::get_stroke;
    for c in exp["wordLists"].as_array().unwrap() {
        let s = c[0].as_str().unwrap();
        let got = match parse_word_list(s) {
            Ok(w) => json!({"ok": true, "words": w}),
            Err(e) => json!({"ok": false, "error": e}),
        };
        assert_eq!(got, c[1], "{s:?}");
    }
    for c in exp["testIds"].as_array().unwrap() {
        let s = c[0].as_str().unwrap();
        let got = parse_test_id(s)
            .map(|t| json!({"id": t.id, "year": t.year, "grade": t.grade, "term": t.term}));
        assert_eq!(got.unwrap_or(Value::Null), c[1], "{s:?}");
    }
    assert_eq!(json!(to_katakana("がっこうゔゖ")), exp["kata"]);
    let mut seq: Vec<f64> = (0..5).map(|_| Seeded::new(7).next()).collect();
    let mut g = Seeded::new(9);
    seq.extend([g.next(), g.next(), g.next()]);
    close(&json!(seq), &exp["rngSeq"], "rng");
}
