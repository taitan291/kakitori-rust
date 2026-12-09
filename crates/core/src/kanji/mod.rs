//! 漢字（前の版の domain/kanji）

pub mod list;
pub mod practice;
pub mod questions;
pub mod range;
pub mod stats;

/// 例文を「前・太字・後」に分ける（仕様書 9.1）。yomi が無ければ全体を before にする。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuruParts {
    pub before: String,
    pub bold: String,
    pub after: String,
}

pub fn split_furu(furu: &str, yomi: &str) -> FuruParts {
    let i = if yomi.is_empty() {
        None
    } else {
        furu.find(yomi)
    };
    match i {
        None => FuruParts {
            before: furu.to_string(),
            bold: String::new(),
            after: String::new(),
        },
        Some(i) => FuruParts {
            before: furu[..i].to_string(),
            bold: yomi.to_string(),
            after: furu[i + yomi.len()..].to_string(),
        },
    }
}
