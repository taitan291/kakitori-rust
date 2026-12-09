//! ブラウザ（wasm）と手元（テスト）で実装の違う小さな関数。
//! ブラウザでは前の版と同じ JavaScript の関数（String.prototype.normalize・Date）を使い、動きを合わせる。

/// NFKC で正規化する（JavaScript の `s.normalize("NFKC")`）
#[cfg(target_arch = "wasm32")]
pub fn nfkc(s: &str) -> String {
    if s.is_ascii() {
        return s.to_string();
    }
    let js = js_sys::JsString::from(s);
    String::from(js.normalize("NFKC"))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn nfkc(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.nfkc().collect()
}

/// `Date.parse` と同じ。読めなければ None（NaN）
#[cfg(target_arch = "wasm32")]
pub fn parse_date_ms(s: &str) -> Option<f64> {
    let v = js_sys::Date::parse(s);
    if v.is_nan() { None } else { Some(v) }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn parse_date_ms(s: &str) -> Option<f64> {
    use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeZone, Utc};
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Some(d.timestamp_millis() as f64);
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some(
            Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0)?)
                .timestamp_millis() as f64,
        );
    }
    for f in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M"] {
        if let Ok(d) = NaiveDateTime::parse_from_str(s, f) {
            // ECMAScript では時差のない日時は端末の時刻
            return chrono::Local
                .from_local_datetime(&d)
                .single()
                .map(|d| d.timestamp_millis() as f64);
        }
    }
    None
}

/// 今の時刻（エポックからのミリ秒）
#[cfg(target_arch = "wasm32")]
pub fn now_ms() -> f64 {
    js_sys::Date::now()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn now_ms() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64
}

/// 端末の時刻での日時の部分
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalParts {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub millis: u32,
    /// UTC からの時差（分。日本なら +540）
    pub offset_min: i32,
}

#[cfg(target_arch = "wasm32")]
pub fn local_parts(ms: f64) -> LocalParts {
    let d = js_sys::Date::new(&wasm_number(ms));
    LocalParts {
        year: d.get_full_year() as i32,
        month: d.get_month() + 1,
        day: d.get_date(),
        hour: d.get_hours(),
        minute: d.get_minutes(),
        second: d.get_seconds(),
        millis: d.get_milliseconds(),
        offset_min: -(d.get_timezone_offset() as i32),
    }
}

#[cfg(target_arch = "wasm32")]
fn wasm_number(v: f64) -> js_sys::wasm_bindgen::JsValue {
    js_sys::wasm_bindgen::JsValue::from_f64(v)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn local_parts(ms: f64) -> LocalParts {
    use chrono::{Datelike, Local, Offset, TimeZone, Timelike};
    let d = Local
        .timestamp_millis_opt(ms as i64)
        .single()
        .unwrap_or_else(|| Local.timestamp_millis_opt(0).unwrap());
    LocalParts {
        year: d.year(),
        month: d.month(),
        day: d.day(),
        hour: d.hour(),
        minute: d.minute(),
        second: d.second(),
        millis: d.timestamp_subsec_millis(),
        offset_min: d.offset().fix().local_minus_utc() / 60,
    }
}

/// UTC での日時の部分（`toISOString` 用）
pub fn utc_iso(ms: f64) -> String {
    let (y, mo, d, h, mi, s, milli) = utc_parts(ms);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{milli:03}Z")
}

fn utc_parts(ms: f64) -> (i64, u32, u32, u32, u32, u32, u32) {
    let ms = ms as i64;
    let days = ms.div_euclid(86_400_000);
    let rem = ms.rem_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    let h = (rem / 3_600_000) as u32;
    let mi = ((rem / 60_000) % 60) as u32;
    let s = ((rem / 1000) % 60) as u32;
    let milli = (rem % 1000) as u32;
    (y, m, d, h, mi, s, milli)
}

/// 1970-01-01 からの日数を年月日にする（Howard Hinnant の方法）
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 0以上1未満の乱数（`Math.random`）
#[cfg(target_arch = "wasm32")]
pub fn random() -> f64 {
    js_sys::Math::random()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn random() -> f64 {
    use std::cell::Cell;
    thread_local!(static STATE: Cell<u64> = Cell::new(0x2545_f491_4f6c_dd1d ^ (now_ms() as u64)));
    STATE.with(|s| {
        let mut x = s.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.set(x);
        (x >> 11) as f64 / (1u64 << 53) as f64
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn iso() {
        assert_eq!(utc_iso(0.0), "1970-01-01T00:00:00.000Z");
        assert_eq!(utc_iso(1_765_000_000_123.0), "2025-12-06T05:46:40.123Z");
        assert_eq!(
            parse_date_ms("2026-11-17T13:45:00+09:00"),
            Some(1_794_890_700_000.0)
        );
        assert_eq!(parse_date_ms("abc"), None);
    }
}
