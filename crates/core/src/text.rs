//! 文字列の小さな関数（JavaScript の書き方に合わせたもの）

use crate::platform::nfkc;

/// 前後の空白を除く（JavaScript の `trim` と同じく、全角空白なども除く）
pub fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_space)
}

/// JavaScript の `\s` にあたる文字
pub fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000d}'
            | ' '
            | '\u{00a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

/// 空白の続きを1つの空白にする（`replace(/\s+/g, " ")`）
pub fn collapse_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_space = false;
    for c in s.chars() {
        if is_js_space(c) {
            if !in_space {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(c);
            in_space = false;
        }
    }
    out
}

/// 空白で区切る（空の部分は除く）
pub fn split_spaces(s: &str) -> impl Iterator<Item = &str> {
    s.split(is_js_space).filter(|p| !p.is_empty())
}

pub fn is_ascii_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// ひらがな（Unicode の Script=Hiragana）
pub fn is_hiragana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}' | '\u{309d}'..='\u{309f}' | '\u{1b001}'..='\u{1b11f}' | '\u{1b132}' | '\u{1b150}'..='\u{1b152}' | '\u{1f200}')
}

/// ひらがなをカタカナにする（読みはカタカナなので、ひらがなで探しても見つかるように）
pub fn to_katakana(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'ぁ'..='ゖ' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// NFKC にして小文字にする（探すとき用）
pub fn fold(s: &str) -> String {
    nfkc(s).to_lowercase()
}

/// 文字の数（UTF-16 ではなく文字。日本語・英語ではふつう同じ）
pub fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// 文字の位置で切り出す
pub fn char_slice(s: &str, start: usize, end: usize) -> String {
    s.chars()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basics() {
        assert_eq!(js_trim("\u{3000} a b \n"), "a b");
        assert_eq!(collapse_spaces("a  \t b"), "a b");
        assert_eq!(to_katakana("がっこう"), "ガッコウ");
    }
}
