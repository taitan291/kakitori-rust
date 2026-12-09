//! 表示の形（前の版の domain/format.ts）

/// 正答率（0〜1）を「75%」のように表す
pub fn format_rate(rate: f64) -> String {
    format!("{}%", js_round(rate * 100.0))
}

/// JavaScript の Math.round（.5 は大きい方へ）
pub fn js_round(v: f64) -> i64 {
    (v + 0.5).floor() as i64
}

/// 復習リストの内訳（連続正解 0回・1回…の件数）を、外れるまであと何回の正解が要るかで表す。
/// 例: [2, 0, 1] →「あと3回 2件 ／ あと2回 0件 ／ あと1回 1件」。
/// 項目の中は改行しないように、回と件数の間は改行しない空白（U+00A0）にする
pub fn format_remaining(breakdown: &[usize]) -> String {
    let n = breakdown.len();
    breakdown
        .iter()
        .enumerate()
        .map(|(i, c)| format!("あと{}回\u{a0}{}件", n - i, c))
        .collect::<Vec<_>>()
        .join(" ／ ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rate() {
        assert_eq!(format_rate(0.755), "76%");
        assert_eq!(
            format_remaining(&[2, 0, 1]),
            "あと3回\u{a0}2件 ／ あと2回\u{a0}0件 ／ あと1回\u{a0}1件"
        );
    }
}
