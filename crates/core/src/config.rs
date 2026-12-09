//! 調整できる値の初期値（仕様書 12章）

/// 復習リストから外れるのに必要な連続正解（別々の回で続けて正解した数）
pub const GRADUATE_STREAK: usize = 3;
/// 苦手の対象になる最低解答回数
pub const WEAK_MIN_ATTEMPTS: usize = 2;
