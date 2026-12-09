//! 訳（ja）の読み取りと、C（意味）の答えの判定（前の版の domain/vocab/meaning.ts）。
//! 辞書の訳がいくつもあっても、例文の中で使われている意味（例文の和訳に出てくる訳）だけを正解にする。
//! 前の版の正規表現（後読み・Unicode の Script）は、同じ動きになるように手で書いている。

use std::collections::HashSet;

use crate::platform::nfkc;
use crate::text::{is_hiragana, is_js_space, js_trim};

/// 品詞ごとの訳のまとまり（例: 【名】順序，命令 → { pos: "名", items: ["順序", "命令"] }）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sense {
    pub pos: String,
    /// 1つずつの訳（表示用。かっこはそのまま）
    pub items: Vec<String>,
}

const BARE_POS: &str = "名形副接前代自他動";

/// 品詞の印を探す。【名】の形と、裸の1文字の形（先頭・空白・ひらがな・閉じかっこのあとで、空白か開きかっこが続くもの）。
/// 返すのは (始まり, 終わり, 品詞)（文字の位置）
fn find_pos_marks(s: &[char]) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        if s[i] == '【'
            && let Some(j) = s[i + 1..].iter().position(|c| *c == '】')
        {
            let j = i + 1 + j;
            out.push((i, j + 1, s[i + 1..j].iter().collect()));
            i = j + 1;
            continue;
        }
        if BARE_POS.contains(s[i]) {
            let before_ok = i == 0 || {
                let p = s[i - 1];
                is_js_space(p) || is_hiragana(p) || p == '）' || p == ')' || p == '】'
            };
            let after_ok = s
                .get(i + 1)
                .is_some_and(|n| is_js_space(*n) || *n == '（' || *n == '(');
            if before_ok && after_ok {
                out.push((i, i + 1, s[i].to_string()));
                i += 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn is_item_sep(c: char) -> bool {
    matches!(c, ',' | '，' | '、' | ';' | '；' | '/' | '／')
}

fn has_cjk(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}'))
}

/// 訳を品詞ごとに分ける。品詞の印より前の日本語は品詞なし（""）にする
pub fn senses(ja: &str) -> Vec<Sense> {
    let chars: Vec<char> = ja.chars().collect();
    let mut out: Vec<Sense> = Vec::new();
    let push = |out: &mut Vec<Sense>, pos: &str, text: &str| {
        let items: Vec<String> = text
            .split(is_item_sep)
            .map(js_trim)
            .filter(|s| {
                s.chars()
                    .any(|c| !(is_js_space(c) || matches!(c, '~' | '〜' | '～' | '…')))
            })
            .map(String::from)
            .collect();
        if !items.is_empty() {
            out.push(Sense {
                pos: pos.to_string(),
                items,
            });
        }
    };
    let mut pos = String::new();
    let mut last = 0;
    for (start, end, p) in find_pos_marks(&chars) {
        let before: String = chars[last..start].iter().collect();
        // 先頭の発音記号の切れ端（"dáirekt］" など）は捨てる
        if !out.is_empty() || !pos.is_empty() || has_cjk(&before) {
            push(&mut out, &pos, &before);
        }
        pos = p;
        last = end;
    }
    let rest: String = chars[last..].iter().collect();
    push(&mut out, &pos, &rest);
    out
}

/// すべての訳（品詞の順のまま）
pub fn meaning_items(ja: &str) -> Vec<String> {
    senses(ja).into_iter().flat_map(|s| s.items).collect()
}

fn strip_marks(s: &str, also_full_stop: bool) -> String {
    s.chars()
        .filter(|c| {
            !(is_js_space(*c)
                || matches!(c, '~' | '〜' | '～' | '…')
                || (also_full_stop && matches!(c, '。' | '.')))
        })
        .collect()
}

fn strip_suffix_any(s: &str, suffixes: &[&str]) -> String {
    // 前の版の `(a|b|…)$` と同じく、いちばん左から始まる語尾を1つだけ除く
    let chars: Vec<char> = s.chars().collect();
    for start in 0..chars.len() {
        let tail: String = chars[start..].iter().collect();
        if suffixes.contains(&tail.as_str()) {
            return chars[..start].iter().collect();
        }
    }
    s.to_string()
}

/// 日本語の比べ方: 全角半角・空白・～・終わりの「する・な・に・の・だ・である」をそろえる
pub fn core_ja(s: &str) -> String {
    let t = strip_marks(&nfkc(s), true);
    strip_suffix_any(&t, &["する", "な", "に", "の", "だ", "である"])
}

fn is_hira_opt(c: Option<&char>) -> bool {
    c.is_some_and(|c| is_hiragana(*c))
}

fn pure_hiragana(s: &str) -> bool {
    s.chars().all(is_hiragana)
}

/// かっこの中を除く（`\([^)]*\)` などを全部）
fn remove_brackets(s: &str, pairs: &[(char, char)]) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    'outer: while i < chars.len() {
        for (open, close) in pairs {
            if chars[i] == *open
                && let Some(j) = chars[i + 1..].iter().position(|c| c == close)
            {
                i += j + 2;
                continue 'outer;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// 1つの訳の言い方。かっこを除いたものと、「計画（プロジェクト）」のかっこの中を使ったもの。
/// 「（鐘などを）」のような説明のかっこは使わない
pub fn item_variants(item: &str) -> Vec<String> {
    let s = nfkc(item);
    let base = remove_brackets(&s, &[('(', ')'), ('[', ']'), ('〔', '〕'), ('《', '》')]);
    let mut out = vec![base];
    if let Some(alt) = replace_alt(&s)
        && alt != s
    {
        out.push(remove_brackets(&alt, &[('(', ')')]));
    }
    out.into_iter()
        .map(|v| js_trim(&v).to_string())
        .filter(|v| !core_ja(v).is_empty())
        .collect()
}

/// `([^\p{Hiragana}()~〜～]+)\(([^)~〜～]+)\)` の最初の一致を、かっこの中（など を含むならそのまま）にする
fn replace_alt(s: &str) -> Option<String> {
    let c: Vec<char> = s.chars().collect();
    let in_x = |ch: char| !(is_hiragana(ch) || matches!(ch, '(' | ')' | '~' | '〜' | '～'));
    let in_y = |ch: char| !matches!(ch, ')' | '~' | '〜' | '～');
    let mut i = 0;
    while i < c.len() {
        if !in_x(c[i]) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < c.len() && in_x(c[j]) {
            j += 1;
        }
        if c.get(j) == Some(&'(') {
            let mut k = j + 1;
            while k < c.len() && in_y(c[k]) {
                k += 1;
            }
            if k > j + 1 && c.get(k) == Some(&')') {
                let y: String = c[j + 1..k].iter().collect();
                if y.contains("など") {
                    return Some(s.to_string());
                }
                let mut out: String = c[..i].iter().collect();
                out.push_str(&y);
                out.extend(&c[k + 1..]);
                return Some(out);
            }
        }
        i = j;
    }
    None
}

/// 先頭のひらがなの続きを、そのあとにひらがな以外が続くときだけ除く
fn strip_leading_hiragana(s: &str) -> String {
    let n = s.chars().take_while(|c| is_hiragana(*c)).count();
    if n > 0 && s.chars().nth(n).is_some() {
        s.chars().skip(n).collect()
    } else {
        s.to_string()
    }
}

/// 例文の和訳から探すための、訳の語幹。前の「～に」「～を」と、送りがなを除く。
/// ひらがなだけの訳は、4文字以上なら最後の1文字だけ除く
pub fn meaning_stem(v: &str) -> String {
    let mut s = core_ja(v);
    if !pure_hiragana(&s) {
        s = strip_leading_hiragana(&s);
        let keep = s.chars().count() - s.chars().rev().take_while(|c| is_hiragana(*c)).count();
        s = s.chars().take(keep).collect();
    } else if s.chars().count() >= 4 {
        let n = s.chars().count();
        s = s.chars().take(n - 1).collect();
    }
    s
}

/// 和訳と突き合わせる形。前の「～に」「～を」と、形の変わる「する・である・だ」を除く
fn match_text(v: &str) -> String {
    let t = strip_marks(&nfkc(v), true);
    let s = strip_suffix_any(&t, &["する", "である", "だ"]);
    if !pure_hiragana(&s) {
        strip_leading_hiragana(&s)
    } else {
        s
    }
}

/// 和訳の中の場所（文字の位置）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub length: usize,
}

fn index_of(hay: &[char], needle: &[char], from: usize) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    (from..=hay.len() - needle.len()).find(|&i| hay[i..i + needle.len()] == *needle)
}

/// 1つの訳が和訳に出てくるか。score は一致した長さ（長いほど、その訳らしい）
fn match_item(exja: &[char], item: &str) -> Option<(usize, Vec<Span>)> {
    let mut best: Option<(usize, Vec<Span>)> = None;
    for v in item_variants(item) {
        let stem: Vec<char> = meaning_stem(&v).chars().collect();
        let text: Vec<char> = match_text(&v).chars().collect();
        if stem.is_empty() || !text.starts_with(&stem) {
            continue;
        }
        if stem.iter().all(|c| is_hiragana(*c)) && stem.len() < 2 {
            continue;
        }
        let mut spans = Vec::new();
        let mut score = 0;
        let mut at = index_of(exja, &stem, 0);
        while let Some(i) = at {
            at = index_of(exja, &stem, i + 1);
            if stem.len() == 1 && !is_hira_opt(exja.get(i + 1)) {
                continue;
            }
            let mut len = stem.len();
            while len < text.len() && exja.get(i + len) == Some(&text[len]) {
                len += 1;
            }
            if len + 1 < text.len() {
                continue;
            }
            spans.push(Span {
                start: i,
                length: len,
            });
            score = score.max(len * 2 + usize::from(len == text.len()));
        }
        if !spans.is_empty() && best.as_ref().is_none_or(|(b, _)| score > *b) {
            best = Some((score, spans));
        }
    }
    best
}

/// 例文の中の意味と、和訳の中のその場所
fn find_context(ja: &str, exja: &str) -> (Vec<String>, Vec<Span>) {
    let exja: Vec<char> = nfkc(exja).chars().collect();
    let items = meaning_items(ja);
    if items.len() < 2 {
        return (vec![], vec![]);
    }
    let found: Vec<(&String, (usize, Vec<Span>))> = items
        .iter()
        .filter_map(|it| match_item(&exja, it).map(|m| (it, m)))
        .collect();
    let top = found.iter().map(|(_, (s, _))| *s).max().unwrap_or(0);
    let keep: Vec<&(&String, (usize, Vec<Span>))> =
        found.iter().filter(|(_, (s, _))| *s == top).collect();
    // 「変数」と「変数の」のように、比べ方が同じ訳はいっしょに正解にする
    let cores: HashSet<String> = keep.iter().map(|(it, _)| core_ja(it)).collect();
    let items_out = items
        .iter()
        .filter(|it| keep.iter().any(|(k, _)| *k == *it) || cores.contains(&core_ja(it)))
        .cloned()
        .collect();
    let spans = keep
        .iter()
        .flat_map(|(_, (_, sp))| sp.iter().copied())
        .collect();
    (items_out, spans)
}

/// 例文の中で使われている意味。見つからなければ空（そのときは、どの訳も正解にする）
pub fn context_meanings(ja: &str, exja: &str) -> Vec<String> {
    find_context(ja, exja).0
}

/// 正しい答えとして出す、例文の中の意味（sep でつなぐ）。比べ方が同じものは短い方だけ
pub fn context_label(ja: &str, exja: &str, sep: &str) -> Option<String> {
    let mut by_core: Vec<(String, String)> = Vec::new();
    for it in context_meanings(ja, exja) {
        let k = core_ja(&remove_brackets(&it, &[('(', ')'), ('（', '）')]));
        match by_core.iter_mut().find(|(key, _)| *key == k) {
            Some((_, prev)) => {
                if it.chars().count() < prev.chars().count() {
                    *prev = it;
                }
            }
            None => by_core.push((k, it)),
        }
    }
    if by_core.is_empty() {
        None
    } else {
        Some(
            by_core
                .into_iter()
                .map(|(_, v)| v)
                .collect::<Vec<_>>()
                .join(sep),
        )
    }
}

/// C（意味）の、キーボードで打った答えの自動の○×。
/// 例文の中の意味と同じなら○、辞書のほかの訳と同じなら×、どの訳とも違えば None
pub fn grade_meaning(ja: &str, exja: &str, typed: &str) -> Option<bool> {
    let t = core_ja(typed);
    if t.is_empty() {
        return Some(false);
    }
    let same = |it: &String| item_variants(it).iter().any(|v| core_ja(v) == t);
    let hits: Vec<String> = meaning_items(ja).into_iter().filter(same).collect();
    if hits.is_empty() {
        return None;
    }
    let ctx = context_meanings(ja, exja);
    if ctx.is_empty() {
        return Some(true);
    }
    Some(hits.iter().any(|it| ctx.contains(it)))
}

/// 和訳の中で、例文の中の意味にあたる場所（強調用）。見つからなければ空
pub fn context_hits(ja: &str, exja: &str) -> Vec<Span> {
    // NFKC で長さが変わると位置がずれるので、そのときは強調しない
    if nfkc(exja).chars().count() != exja.chars().count() {
        return vec![];
    }
    let mut hits = find_context(ja, exja).1;
    crate::sort::sort_by(&mut hits, |a, b| {
        a.start.cmp(&b.start).then(b.length.cmp(&a.length))
    });
    let mut out: Vec<Span> = Vec::new();
    for h in hits {
        if let Some(prev) = out.last()
            && h.start < prev.start + prev.length
        {
            continue;
        }
        out.push(h);
    }
    out
}
