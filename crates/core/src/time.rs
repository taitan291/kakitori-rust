//! 日時（前の版の domain/time.ts）

use crate::platform::{local_parts, now_ms};

/// 時差つきのISO 8601（例: 2026-11-17T13:45:00.123+09:00）。同じ秒の記録の順番が崩れないようミリ秒まで持つ
pub fn to_local_iso(ms: f64) -> String {
    let p = local_parts(ms);
    let sign = if p.offset_min >= 0 { '+' } else { '-' };
    let off = p.offset_min.abs();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}{}{:02}:{:02}",
        p.year,
        p.month,
        p.day,
        p.hour,
        p.minute,
        p.second,
        p.millis,
        sign,
        off / 60,
        off % 60
    )
}

/// "YYYY-MM-DD"（その端末の日付）
pub fn local_date(ms: f64) -> String {
    to_local_iso(ms)[..10].to_string()
}

/// 今の時刻の to_local_iso
pub fn now_iso() -> String {
    to_local_iso(now_ms())
}
