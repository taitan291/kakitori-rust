//! 紙の小テストの紙面（仕様書 13.4.1）。いつもの COCET の小テストと同じ並び。
//! 座標は紙の幅を 1 とする割合（A4 縦なら高さは約 1.414）。手書きの座標と同じ単位。
//! 文字の位置は作ったときに決めて保存する（端末やフォントの読み込みで位置がずれないように）。

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::meaning::context_label;
use super::modes::TestKind;
use super::paper::{VocabPaper, expected_answer};
use super::words::{Word, sentence_parts};
use crate::json::num_of;
use crate::text::{collapse_spaces, is_js_space, js_trim};

pub const SHEET_FONT: &str =
    "\"Noto Sans JP Variable\", \"Hiragino Sans\", \"Noto Sans JP\", sans-serif";

/// A4 縦の高さ（幅 = 1）
pub const A4_HEIGHT: f64 = 297.0 / 210.0;

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum SheetItem {
    Text {
        x: f64,
        /// 文字の基準線（ベースライン）
        y: f64,
        text: String,
        size: f64,
        #[serde(default, skip_serializing_if = "is_false")]
        bold: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        underline: bool,
        /// 右寄せ（x は右端）
        #[serde(default, skip_serializing_if = "is_false")]
        right: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        gray: bool,
    },
    Box {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        #[serde(default, skip_serializing_if = "is_false")]
        dotted: bool,
    },
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        #[serde(default, skip_serializing_if = "is_false")]
        gray: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SheetRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetLayout {
    /// 高さ（幅 = 1）。ふつうは A4
    pub height: f64,
    pub items: Vec<SheetItem>,
    /// 各問題の答えを書く場所（問題の順）
    pub answers: Vec<SheetRect>,
}

pub struct SheetInput<'a> {
    pub paper: &'a VocabPaper,
    pub word: &'a dyn Fn(i64) -> Option<Word>,
    /// 見出しの下に出す範囲など（例: "No.351〜375"）
    pub subtitle: String,
}

/// 文字の幅を測る（ブラウザは canvas の measureText、テストは近似）
pub type Measure<'a> = &'a dyn Fn(&str, f64, bool) -> f64;

pub fn circled(i: usize) -> String {
    if i < 20 {
        char::from_u32(0x2460 + i as u32).unwrap().to_string()
    } else {
        format!("({})", i + 1)
    }
}

fn heading(k: TestKind) -> &'static str {
    match k {
        TestKind::Tchoose => {
            "各空所にあてはまる単語をあとのリストから一つずつ選び、(　　)に書き入れなさい。ただし、必要があれば適切な形にかえなさい。"
        }
        TestKind::Tfill => "日本語に合うように、(　　)に単語を書き入れなさい。",
        TestKind::Tmean => "下線部をそれぞれ日本語にしなさい。",
    }
}

/// 紙面を作る。収まらないときは文字と間隔を少しずつ小さくし、それでも収まらなければ縦に伸ばす。
pub fn layout_sheet(input: &SheetInput, measure: Measure) -> SheetLayout {
    let mut scale = 1.0;
    let mut out = build(input, measure, scale);
    let mut i = 0;
    while i < 6 && out.2 > A4_HEIGHT {
        scale *= 0.92;
        out = build(input, measure, scale);
        i += 1;
    }
    SheetLayout {
        height: A4_HEIGHT.max(out.2),
        items: out.0,
        answers: out.1,
    }
}

fn text(x: f64, y: f64, t: &str, size: f64) -> SheetItem {
    SheetItem::Text {
        x,
        y,
        text: t.to_string(),
        size,
        bold: false,
        underline: false,
        right: false,
        gray: false,
    }
}

struct Tok {
    text: String,
    w: f64,
    blank: bool,
    mark: bool,
}

fn build(input: &SheetInput, measure: Measure, s: f64) -> (Vec<SheetItem>, Vec<SheetRect>, f64) {
    let n = input.paper.numbers.len();
    let mut items: Vec<SheetItem> = Vec::new();
    let mut answers: Vec<Option<SheetRect>> = vec![None; n];
    let m = 0.08;
    let right = 1.0 - m;
    let fs = 0.021 * s;
    let small = 0.017 * s;
    let q_line = 0.064 * s;
    let num_w = 0.045;
    let mut y = 0.07;

    // 見出しと得点の欄
    items.push(SheetItem::Text {
        x: m,
        y: y + 0.03,
        text: "COCET 小テスト".into(),
        size: 0.032,
        bold: true,
        underline: false,
        right: false,
        gray: false,
    });
    if !input.subtitle.is_empty() {
        items.push(SheetItem::Text {
            x: m,
            y: y + 0.062,
            text: input.subtitle.clone(),
            size: small,
            bold: false,
            underline: false,
            right: false,
            gray: true,
        });
    }
    items.push(SheetItem::Box {
        x: right - 0.17,
        y,
        w: 0.17,
        h: 0.07,
        dotted: false,
    });
    items.push(SheetItem::Text {
        x: right - 0.012,
        y: y + 0.055,
        text: format!("/ {n}"),
        size: fs,
        bold: false,
        underline: false,
        right: true,
        gray: false,
    });
    y += 0.1;

    let wrap_ja =
        |items: &mut Vec<SheetItem>, y: &mut f64, t: &str, size: f64, x: f64, max_w: f64| {
            let mut lines = Vec::new();
            let mut line = String::new();
            for ch in t.chars() {
                let mut next = line.clone();
                next.push(ch);
                if !line.is_empty() && measure(&next, size, false) > max_w {
                    lines.push(std::mem::take(&mut line));
                    line.push(ch);
                } else {
                    line = next;
                }
            }
            if !line.is_empty() {
                lines.push(line);
            }
            for l in lines {
                *y += size * 1.55;
                items.push(text(x, *y, &l, size));
            }
        };

    let mut sections: Vec<(TestKind, Vec<usize>)> = Vec::new();
    for (i, k) in input.paper.kinds.iter().enumerate() {
        match sections.last_mut() {
            Some((lk, idx)) if lk == k => idx.push(i),
            _ => sections.push((*k, vec![i])),
        }
    }
    let letters = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J'];

    for (si, (kind, idx)) in sections.iter().enumerate() {
        let kind = *kind;
        y += 0.012 * s;
        let label = format!(
            "{}. ",
            letters.get(si).map(|c| c.to_string()).unwrap_or_default()
        );
        let lw = measure(&label, fs, true);
        items.push(SheetItem::Text {
            x: m,
            y: y + fs * 1.55,
            text: label,
            size: fs,
            bold: true,
            underline: false,
            right: false,
            gray: false,
        });
        wrap_ja(
            &mut items,
            &mut y,
            heading(kind),
            fs,
            m + lw,
            right - m - lw,
        );
        y += 0.008 * s;

        for &i in idx {
            let w = (input.word)(input.paper.numbers[i]);
            let x0 = m + num_w;
            let Some(w) = w else {
                answers[i] = Some(SheetRect {
                    x: x0,
                    y,
                    w: 0.4,
                    h: q_line,
                });
                y += q_line;
                continue;
            };
            items.push(text(m + 0.005, y + q_line * 0.7, &circled(i), fs));
            // 英文を単語に分けて折り返す（空欄・下線の語は1つのかたまり）
            let mut toks: Vec<Tok> = Vec::new();
            for p in sentence_parts(&w) {
                if p.target {
                    if kind == TestKind::Tmean {
                        toks.push(Tok {
                            w: measure(&p.text, fs, true),
                            text: p.text,
                            blank: false,
                            mark: true,
                        });
                    } else {
                        let bw =
                            (measure(&expected_answer(&w, kind), fs, false) * 1.9 + 0.04).max(0.2);
                        toks.push(Tok {
                            text: String::new(),
                            w: bw,
                            blank: true,
                            mark: false,
                        });
                    }
                } else {
                    for piece in split_keep_spaces(&p.text) {
                        if piece.chars().all(is_js_space) {
                            toks.push(Tok {
                                text: " ".into(),
                                w: measure(" ", fs, false),
                                blank: false,
                                mark: false,
                            });
                        } else {
                            toks.push(Tok {
                                w: measure(&piece, fs, false),
                                text: piece,
                                blank: false,
                                mark: false,
                            });
                        }
                    }
                }
            }
            let mut x = x0;
            let mut line_top = y;
            let space = measure(" ", fs, false);
            for tok in &toks {
                if tok.text == " " {
                    if x > x0 {
                        x += space;
                    }
                    continue;
                }
                // 空欄の前後は少しあける
                let pad = if tok.blank { space * 0.5 } else { 0.0 };
                if x > x0 && x + pad + tok.w > right {
                    y = line_top + q_line;
                    line_top = y;
                    x = x0;
                }
                x += pad;
                let base = line_top + q_line * 0.7;
                if tok.blank {
                    items.push(text(x, base, "(", fs));
                    items.push(SheetItem::Text {
                        x: x + tok.w,
                        y: base,
                        text: ")".into(),
                        size: fs,
                        bold: false,
                        underline: false,
                        right: true,
                        gray: false,
                    });
                    answers[i] = Some(SheetRect {
                        x,
                        y: line_top + q_line * 0.06,
                        w: tok.w,
                        h: q_line * 0.88,
                    });
                } else {
                    items.push(SheetItem::Text {
                        x,
                        y: base,
                        text: tok.text.clone(),
                        size: fs,
                        bold: tok.mark,
                        underline: tok.mark,
                        right: false,
                        gray: false,
                    });
                }
                x += tok.w + pad;
            }
            y = line_top + q_line;
            if kind == TestKind::Tfill {
                items.push(SheetItem::Text {
                    x: x0 + 0.01,
                    y: y + small * 0.6,
                    text: format!("（{}）", w.exja),
                    size: small,
                    bold: false,
                    underline: false,
                    right: false,
                    gray: true,
                });
                y += small * 1.6;
            }
            if kind == TestKind::Tmean {
                let h = 0.058 * s;
                let ax = x0 + 0.06;
                answers[i] = Some(SheetRect {
                    x: ax,
                    y,
                    w: 0.52,
                    h,
                });
                items.push(SheetItem::Line {
                    x1: ax,
                    y1: y + h,
                    x2: ax + 0.52,
                    y2: y + h,
                    gray: true,
                });
                y += h + 0.004;
            }
            // 例文に語が見つからなかったときは、文の下に書く場所を作る
            if answers[i].is_none() {
                answers[i] = Some(SheetRect {
                    x: x0,
                    y,
                    w: 0.4,
                    h: q_line,
                });
                y += q_line;
            }
            y += 0.008 * s;
        }

        // A の語群（点線の枠）
        if kind == TestKind::Tchoose {
            let nums = input.paper.choices.get(idx[0]).cloned().unwrap_or_default();
            let ws: Vec<String> = nums
                .iter()
                .map(|n| (input.word)(*n).map(|w| w.en).unwrap_or_default())
                .filter(|s| !s.is_empty())
                .collect();
            if !ws.is_empty() {
                y += 0.006;
                let h = 0.05 * s;
                items.push(SheetItem::Box {
                    x: m + num_w,
                    y,
                    w: right - m - num_w,
                    h,
                    dotted: true,
                });
                let widths: Vec<f64> = ws.iter().map(|t| measure(t, fs, true)).collect();
                let total: f64 = widths.iter().sum();
                let inner = right - m - num_w - 0.06;
                let gap = 0.06_f64.min(
                    0.02_f64.max((inner - total) / (ws.len().saturating_sub(1).max(1)) as f64),
                );
                let mut x = m + num_w + 0.03;
                for (k, t) in ws.iter().enumerate() {
                    items.push(SheetItem::Text {
                        x,
                        y: y + h * 0.66,
                        text: t.clone(),
                        size: fs,
                        bold: true,
                        underline: false,
                        right: false,
                        gray: false,
                    });
                    x += widths[k] + gap;
                }
                y += h + 0.01;
            }
        }
    }

    let answers = answers
        .into_iter()
        .map(|a| {
            a.unwrap_or(SheetRect {
                x: 0.0,
                y: 0.0,
                w: 0.4,
                h: q_line,
            })
        })
        .collect();
    (items, answers, y + 0.06)
}

/// `text.split(/(\s+)/)`（空の部分は除く）
fn split_keep_spaces(t: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut cur_space = false;
    for c in t.chars() {
        let sp = is_js_space(c);
        if !cur.is_empty() && sp != cur_space {
            out.push(std::mem::take(&mut cur));
        }
        cur_space = sp;
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// 採点や解答の紙面に出す答え（A・B は文中の形、C は例文の中の意味。分からなければ品詞を除いた訳）
pub fn sheet_answer_text(w: &Word, kind: TestKind) -> String {
    if kind != TestKind::Tmean {
        return expected_answer(w, kind);
    }
    if let Some(ctx) = context_label(&w.ja, &w.exja, " / ") {
        return ctx;
    }
    // w.ja.replace(/【[^】]*】/g, " ").trim().replace(/\s+/g, " / ")
    let mut s = String::new();
    let mut rest = w.ja.as_str();
    while let Some(i) = rest.find('【') {
        let after = &rest[i + '【'.len_utf8()..];
        let Some(j) = after.find('】') else { break };
        s.push_str(&rest[..i]);
        s.push(' ');
        rest = &after[j + '】'.len_utf8()..];
    }
    s.push_str(rest);
    collapse_spaces(js_trim(&s)).replace(' ', " / ")
}

/// 文字の幅の近似（テスト用と、canvas が使えないとき）
pub fn approx_measure(t: &str, size: f64, bold: bool) -> f64 {
    let mut w = 0.0;
    for ch in t.chars() {
        let c = ch as u32;
        w += if c > 0x2e80 {
            1.0
        } else if ch.is_ascii_uppercase() {
            0.66
        } else if "ilj.,'!|".contains(ch) {
            0.3
        } else {
            0.54
        };
    }
    w * size * if bold { 1.05 } else { 1.0 }
}

fn rect_of(v: &Value) -> Option<SheetRect> {
    let o = v.as_object()?;
    let r = SheetRect {
        x: num_of(o.get("x"))?,
        y: num_of(o.get("y"))?,
        w: num_of(o.get("w"))?,
        h: num_of(o.get("h"))?,
    };
    (r.w > 0.0 && r.h > 0.0).then_some(r)
}

/// 保存した紙面を検査する。問題の数と答えの場所の数が合わなければ None
pub fn sanitize_sheet(v: Option<&Value>, count: usize) -> Option<SheetLayout> {
    let o = v?.as_object()?;
    let height = num_of(o.get("height"))?;
    let items = o.get("items")?.as_array()?;
    let answers = o.get("answers")?.as_array()?;
    if answers.len() != count {
        return None;
    }
    let answers: Vec<SheetRect> = answers.iter().map(rect_of).collect::<Option<_>>()?;
    let items = items
        .iter()
        .filter_map(|it| {
            let io = it.as_object()?;
            let num = |k: &str| num_of(io.get(k));
            let flag = |k: &str| io.get(k).and_then(Value::as_bool).unwrap_or(false);
            match io.get("t")?.as_str()? {
                "text" => Some(SheetItem::Text {
                    x: num("x")?,
                    y: num("y")?,
                    text: io.get("text")?.as_str()?.to_string(),
                    size: num("size")?,
                    bold: flag("bold"),
                    underline: flag("underline"),
                    right: flag("right"),
                    gray: flag("gray"),
                }),
                "box" => Some(SheetItem::Box {
                    x: num("x")?,
                    y: num("y")?,
                    w: num("w")?,
                    h: num("h")?,
                    dotted: flag("dotted"),
                }),
                "line" => Some(SheetItem::Line {
                    x1: num("x1")?,
                    y1: num("y1")?,
                    x2: num("x2")?,
                    y2: num("y2")?,
                    gray: flag("gray"),
                }),
                _ => None,
            }
        })
        .collect();
    Some(SheetLayout {
        height,
        items,
        answers,
    })
}
