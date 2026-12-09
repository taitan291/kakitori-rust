//! 英単語のデータ（仕様書 13.2）。COCET英単語

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::modes::ChoiceDir;
use crate::json::int_of;
use crate::platform::nfkc;
use crate::random::{Rng, shuffle};
use crate::text::{collapse_spaces, js_trim};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Word {
    /// 番号（1から）
    pub n: i64,
    /// 英単語（原形）
    pub en: String,
    /// 品詞つきの訳（例: "【名】科学"）
    pub ja: String,
    /// 例文
    pub ex: String,
    /// 例文の和訳
    pub exja: String,
    /// 例文の中での形（例: "studied"）
    pub form: String,
    /// 発音記号（アメリカ英語、/ / なし）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub ipa: Option<String>,
}

impl Word {
    /// 英単語の問題ID。番号の文字列（例: "12"）
    pub fn id(&self) -> String {
        self.n.to_string()
    }
}

pub struct ParseWordsResult {
    pub words: Vec<Word>,
    pub errors: Vec<String>,
}

const TEXT_FIELDS: [&str; 4] = ["en", "ja", "ex", "exja"];

/// 英単語のデータを検査し、番号順の一覧にする。不正なものはエラーに入れて除く
pub fn parse_words(raw: &Value) -> ParseWordsResult {
    let mut errors = Vec::new();
    let Some(list) = raw.as_array() else {
        return ParseWordsResult {
            words: vec![],
            errors: vec!["英単語のデータが配列ではありません".into()],
        };
    };
    let mut seen = HashSet::new();
    let mut words = Vec::new();
    for (i, v) in list.iter().enumerate() {
        let Some(o) = v.as_object() else {
            errors.push(format!("{i}番目がオブジェクトではありません"));
            continue;
        };
        let n = match int_of(o.get("n")) {
            Some(n) if n >= 1 && o.get("n").is_some_and(Value::is_number) => n,
            _ => {
                errors.push(format!("{i}番目: 番号 n が正の整数ではありません"));
                continue;
            }
        };
        if seen.contains(&n) {
            errors.push(format!("番号 {n} が重複しています"));
            continue;
        }
        let text = |k: &str| {
            o.get(k)
                .and_then(Value::as_str)
                .map(js_trim)
                .filter(|s| !s.is_empty())
        };
        if let Some(bad) = TEXT_FIELDS.iter().find(|k| text(k).is_none()) {
            errors.push(format!("番号 {n}: {bad} がありません"));
            continue;
        }
        seen.insert(n);
        let ipa = o.get("ipa").and_then(Value::as_str).map(|s| {
            let s = js_trim(s);
            let s = s.strip_prefix('/').unwrap_or(s);
            s.strip_suffix('/').unwrap_or(s).to_string()
        });
        let en = text("en").unwrap().to_string();
        words.push(Word {
            n,
            ja: text("ja").unwrap().to_string(),
            ex: text("ex").unwrap().to_string(),
            exja: text("exja").unwrap().to_string(),
            form: text("form").map(String::from).unwrap_or_else(|| en.clone()),
            en,
            ipa: ipa.filter(|s| !s.is_empty()),
        });
    }
    crate::sort::sort_by_key(&mut words, |w| w.n);
    ParseWordsResult { words, errors }
}

/// 訳の先頭の品詞（例: "【名】"）。なければ空文字
pub fn part_of_speech(ja: &str) -> &str {
    if !ja.starts_with('【') {
        return "";
    }
    match ja.find('】') {
        Some(i) => &ja[..i + '】'.len_utf8()],
        None => "",
    }
}

/// 訳を「品詞」と「本文」の部分に分ける（表示用）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeaningPart {
    pub pos: Option<String>,
    pub text: String,
}

pub fn split_meaning(ja: &str) -> Vec<MeaningPart> {
    let mut out = Vec::new();
    let mut rest = ja;
    while let Some(i) = rest.find('【') {
        let after = &rest[i + '【'.len_utf8()..];
        let Some(j) = after.find('】') else { break };
        if i > 0 {
            out.push(MeaningPart {
                pos: None,
                text: rest[..i].to_string(),
            });
        }
        out.push(MeaningPart {
            pos: Some(after[..j].to_string()),
            text: String::new(),
        });
        rest = &after[j + '】'.len_utf8()..];
    }
    if !rest.is_empty() {
        out.push(MeaningPart {
            pos: None,
            text: rest.to_string(),
        });
    }
    out
}

/// 入力の比べ方: 全角半角をそろえ、前後の空白を除き、小文字にする
pub fn normalize_answer(s: &str) -> String {
    normalize_typed(s).to_lowercase()
}

/// キーボードの答えの比べ方（大文字小文字を区別する）。
/// 全角半角・前後の空白・空白の続き・’ と ' の違いは無視する
pub fn normalize_typed(s: &str) -> String {
    let s: String = nfkc(s)
        .chars()
        .map(|c| if c == '‘' || c == '’' { '\'' } else { c })
        .collect();
    collapse_spaces(js_trim(&s))
}

/// 位置（文字の位置）と長さ
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub start: usize,
    pub length: usize,
}

fn same_ci(a: char, b: char) -> bool {
    if a == b {
        return true;
    }
    let up = |c: char| {
        let mut u = c.to_uppercase();
        match (u.next(), u.next()) {
            (Some(x), None) => x,
            _ => c,
        }
    };
    up(a) == up(b)
}

/// 例文の中で、その語が単語として出てくる位置（大文字小文字は区別しない）。
/// 前の版の正規表現 `(^|[^A-Za-z])(語)(?![A-Za-z])`（gi）と同じ
pub fn find_hits(sentence: &str, target: &str) -> Vec<Hit> {
    let s: Vec<char> = sentence.chars().collect();
    let t: Vec<char> = target.chars().collect();
    if t.is_empty() {
        return vec![];
    }
    let letter = |c: char| c.is_ascii_alphabetic();
    let match_at = |i: usize| -> bool {
        i + t.len() <= s.len()
            && t.iter().enumerate().all(|(k, c)| same_ci(s[i + k], *c))
            && s.get(i + t.len()).is_none_or(|c| !letter(*c))
    };
    let mut hits = Vec::new();
    let mut pos = 0;
    while pos <= s.len() {
        let mut found = None;
        let mut i = pos;
        while i <= s.len() {
            if i == 0 && match_at(0) {
                found = Some((0, 0));
                break;
            }
            if i < s.len() && !letter(s[i]) && match_at(i + 1) {
                found = Some((i, 1));
                break;
            }
            i += 1;
        }
        let Some((i, pre)) = found else { break };
        hits.push(Hit {
            start: i + pre,
            length: t.len(),
        });
        pos = i + pre + t.len();
    }
    hits
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlankInfo {
    pub hits: Vec<Hit>,
    /// 例文の中の形（空欄の答え）
    pub answer: String,
}

/// 例文の中の空欄にする場所。form、なければ en で探す。見つからなければ None
pub fn blank_info(w: &Word) -> Option<BlankInfo> {
    for t in [&w.form, &w.en] {
        let hits = find_hits(&w.ex, t);
        if let Some(first) = hits.first() {
            let answer = w.ex.chars().skip(first.start).take(first.length).collect();
            return Some(BlankInfo { hits, answer });
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentencePart {
    pub text: String,
    /// 対象の語（空欄・強調にする部分）
    pub target: bool,
}

/// 例文を、対象の語とそれ以外に分ける。見つからなければ全体を1つで返す
pub fn sentence_parts(w: &Word) -> Vec<SentencePart> {
    let Some(b) = blank_info(w) else {
        return vec![SentencePart {
            text: w.ex.clone(),
            target: false,
        }];
    };
    let chars: Vec<char> = w.ex.chars().collect();
    let slice = |a: usize, z: usize| {
        chars[a.min(chars.len())..z.min(chars.len())]
            .iter()
            .collect::<String>()
    };
    let mut parts = Vec::new();
    let mut pos = 0;
    for h in &b.hits {
        if h.start > pos {
            parts.push(SentencePart {
                text: slice(pos, h.start),
                target: false,
            });
        }
        parts.push(SentencePart {
            text: slice(h.start, h.start + h.length),
            target: true,
        });
        pos = h.start + h.length;
    }
    if pos < chars.len() {
        parts.push(SentencePart {
            text: slice(pos, chars.len()),
            target: false,
        });
    }
    parts
}

/// 同じ訳を持つ単語のつづり（タイピングでどれを打っても正解にする）
pub fn spellings_by_meaning(words: &[Word]) -> HashMap<String, Vec<String>> {
    let mut m: HashMap<String, Vec<String>> = HashMap::new();
    for w in words {
        m.entry(w.ja.clone())
            .or_default()
            .push(normalize_typed(&w.en));
    }
    m
}

/// 4択の選択肢（岩英語と同じ考え方）。正解と、訳もつづりも違う語。
/// 範囲の中で品詞が同じものを優先し、足りなければ範囲の外の近い番号から選ぶ。
pub fn make_choices(
    w: &Word,
    dir: ChoiceDir,
    range_words: &[Word],
    all_words: &[Word],
    rng: &mut dyn Rng,
    count: usize,
) -> Vec<Word> {
    let key = |x: &Word| -> String {
        if dir == ChoiceDir::Ej {
            x.ja.clone()
        } else {
            x.en.clone()
        }
    };
    let others = count.saturating_sub(1);
    let mut used: HashSet<String> = HashSet::from([key(w)]);
    let mut out: Vec<Word> = Vec::new();
    let mut take = |list: &[Word], out: &mut Vec<Word>| {
        for c in list {
            if out.len() >= others {
                return;
            }
            if c.n == w.n || c.ja == w.ja || used.contains(&key(c)) {
                continue;
            }
            used.insert(key(c));
            out.push(c.clone());
        }
    };
    let pos = part_of_speech(&w.ja);
    let mut in_range = shuffle(range_words, rng);
    crate::sort::sort_by_key(&mut in_range, |x| {
        std::cmp::Reverse(part_of_speech(&x.ja) == pos)
    });
    take(&in_range, &mut out);
    if out.len() < others {
        let ns: HashSet<i64> = range_words.iter().map(|x| x.n).collect();
        let mut rest: Vec<Word> = all_words
            .iter()
            .filter(|c| !ns.contains(&c.n))
            .cloned()
            .collect();
        crate::sort::sort_by_key(&mut rest, |x| (x.n - w.n).abs());
        take(&rest, &mut out);
    }
    let mut all = vec![w.clone()];
    all.extend(out);
    shuffle(&all, rng)
}

/// 打った答えが合っているか。同じ訳を持つ単語のどれかと一致すれば正解
pub fn is_typed_correct(w: &Word, typed: &str, spellings: &HashMap<String, Vec<String>>) -> bool {
    let v = normalize_typed(typed);
    if v.is_empty() {
        return false;
    }
    match spellings.get(&w.ja) {
        Some(list) => list.contains(&v),
        None => normalize_typed(&w.en) == v,
    }
}
