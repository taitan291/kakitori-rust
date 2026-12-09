//! ログイン（設計計画書 4.2 functions）。利用者は本人1人なので、パスワードだけで照合する。
//!
//! Cloudflare Pages Functions（functions/_middleware.ts）から WebAssembly で呼ぶ。
//! 受け取った要求（JSON）から、どう答えるか（JSON）を決める。リクエストの本体を読むこと・
//! 静的なファイルを返すこと・待つことだけを functions/_middleware.ts がする。
//!
//! ログインの Cookie の中身は "v1.<発行日時ms>.<有効期限ms>.<署名>"。署名は AUTH_SECRET による
//! HMAC-SHA256（base64url）。前の版（TypeScript）と同じ形なので、前の版でしたログインはそのまま使える。

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

pub const COOKIE_NAME: &str = "kanji_session";
pub const DEFAULT_MAX_AGE_SECONDS: u64 = 365 * 24 * 60 * 60;
/// ログインしなくても開けるパス
const PUBLIC_PATHS: [&str; 3] = ["/login", "/logout", "/robots.txt"];

fn base64url(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..=c.len() {
            s.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    s
}

fn sign(secret: &str, data: &str) -> String {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC はどんな長さの鍵も受け取る");
    mac.update(data.as_bytes());
    base64url(&mac.finalize().into_bytes())
}

/// 長さ以外の情報を漏らさない比較。長さが違う場合も最後まで比べる
pub fn timing_safe_equal(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let len = a.len().max(b.len());
    let mut diff = a.len() ^ b.len();
    for i in 0..len {
        diff |= usize::from(a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0));
    }
    diff == 0
}

pub fn create_session_value(secret: &str, now_ms: u64, max_age_seconds: u64) -> String {
    let payload = format!("v1.{now_ms}.{}", now_ms + max_age_seconds * 1000);
    let sig = sign(secret, &payload);
    format!("{payload}.{sig}")
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn verify_session_value(secret: &str, value: Option<&str>, now_ms: f64) -> bool {
    let Some(value) = value.filter(|v| !v.is_empty()) else {
        return false;
    };
    let parts: Vec<&str> = value.split('.').collect();
    let [v, issued, expires, sig] = parts[..] else {
        return false;
    };
    if v != "v1" || !is_digits(issued) || !is_digits(expires) {
        return false;
    }
    let expected = sign(secret, &format!("v1.{issued}.{expires}"));
    if !timing_safe_equal(sig, &expected) {
        return false;
    }
    // JavaScript の Number(expires) と同じく、大きな数も小数で比べる
    expires.parse::<f64>().is_ok_and(|e| e > now_ms)
}

pub fn read_cookie<'a>(header: Option<&'a str>, name: &str) -> Option<&'a str> {
    header?.split(';').find_map(|part| {
        let (k, v) = part.split_once('=')?;
        (k.trim() == name).then(|| v.trim())
    })
}

pub fn session_cookie_header(value: &str, max_age_seconds: u64) -> String {
    format!(
        "{COOKIE_NAME}={value}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age={max_age_seconds}"
    )
}

pub fn clear_cookie_header() -> String {
    format!("{COOKIE_NAME}=; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=0")
}

/// JavaScript の正規表現 \s に入る文字
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// ログイン後の戻り先。外部サイトへ飛ばされないよう、同じサイト内のパスだけを許す
pub fn safe_next(next: Option<&str>) -> String {
    // ブラウザは URL 中のタブ・改行を取り除くため、"/\t/evil" は "//evil" として扱われる。
    // 空白や制御文字を含む値は受け付けない（外部サイトへの転送を防ぐ）
    let Some(next) = next.filter(|n| !n.is_empty()) else {
        return "/".into();
    };
    if next
        .chars()
        .any(|c| is_js_space(c) || c <= '\u{1f}' || c == '\u{7f}')
    {
        return "/".into();
    }
    if !next.starts_with('/') || next.starts_with("//") || next.starts_with("/\\") {
        return "/".into();
    }
    if next.starts_with("/login") || next.starts_with("/logout") {
        return "/".into();
    }
    next.into()
}

/// JavaScript の encodeURIComponent
pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' | '<' | '>' | '"' | '\'' => out.push_str(&format!("&#{};", c as u32)),
            _ => out.push(c),
        }
    }
    out
}

/// ログイン画面の HTML（アプリの外。ログイン前はアプリの JS も読めないため）
pub fn login_page(next: &str, error: Option<&str>) -> String {
    let error = error
        .map(|e| format!(r#"<p class="error" role="alert">{}</p>"#, escape_html(e)))
        .unwrap_or_default();
    let next = escape_html(next);
    format!(
        r##"<!doctype html>
<html lang="ja">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="robots" content="noindex, nofollow">
<meta name="apple-mobile-web-app-capable" content="yes">
<title>ログイン - 漢字の書き取り</title>
<style>
  :root {{ color-scheme: light; }}
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; min-height: 100vh; display: flex; align-items: center; justify-content: center;
    background: #fafaf9; color: #1c1917; padding: 16px;
    font-family: "Hiragino Sans", "Hiragino Kaku Gothic ProN", "Noto Sans JP", system-ui, sans-serif; }}
  form {{ width: 100%; max-width: 360px; background: #fff; border: 1px solid #e7e5e4; border-radius: 16px; padding: 24px; }}
  h1 {{ font-size: 1.25rem; margin: 0 0 16px; }}
  label {{ display: block; font-size: .9rem; margin: 12px 0 4px; }}
  input {{ width: 100%; font-size: 1.1rem; padding: 10px 12px; border: 1px solid #d6d3d1; border-radius: 10px; }}
  button {{ margin-top: 20px; width: 100%; min-height: 48px; font-size: 1.1rem; border: 0; border-radius: 10px;
    background: #1c1917; color: #fff; }}
  .error {{ color: #b91c1c; margin: 0 0 8px; }}
</style>
</head>
<body>
<form method="post" action="/login">
  <h1>漢字の書き取り</h1>
  {error}
  <input type="hidden" name="next" value="{next}">
  <label for="p">パスワード</label>
  <input id="p" name="password" type="password" autocomplete="current-password" required autofocus>
  <button type="submit">ログイン</button>
</form>
</body>
</html>"##
    )
}

/// functions/_middleware.ts から渡す要求
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Request {
    pub method: String,
    /// URL のパス（例: "/data/questions.json"）
    pub path: String,
    /// URL の ? から後ろ（なければ空）
    pub search: String,
    pub cookie: Option<String>,
    pub accept: Option<String>,
    /// POST /login のフォーム（ほかのときは None）
    pub form: Option<LoginForm>,
    pub now_ms: f64,
    /// 環境変数 AUTH_PASSWORD
    pub password: Option<String>,
    /// 環境変数 AUTH_SECRET
    pub secret: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct LoginForm {
    pub password: String,
    pub next: String,
}

/// どう答えるか
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Decision {
    /// 静的なファイル（Pages）をそのまま返す。headers があれば上書きする
    Next { headers: Vec<(String, String)> },
    /// この中身で答える。delay_ms だけ待ってから返す（総当たり対策）
    #[serde(rename_all = "camelCase")]
    Respond {
        status: u16,
        headers: Vec<(String, String)>,
        body: Option<String>,
        delay_ms: u32,
    },
}

fn h(k: &str, v: &str) -> (String, String) {
    (k.into(), v.into())
}

fn html(status: u16, body: String, delay_ms: u32) -> Decision {
    Decision::Respond {
        status,
        headers: vec![
            h("Content-Type", "text/html; charset=utf-8"),
            h("Cache-Control", "no-store"),
            h("X-Robots-Tag", "noindex, nofollow"),
        ],
        body: Some(body),
        delay_ms,
    }
}

/// 必要な環境変数がそろっているか。足りなければ誰も入れない（安全側に倒す）
fn configured(r: &Request) -> Option<(&str, &str)> {
    let p = r.password.as_deref().filter(|s| !s.is_empty())?;
    let s = r.secret.as_deref().filter(|s| !s.is_empty())?;
    Some((p, s))
}

fn login(r: &Request) -> Decision {
    match r.method.as_str() {
        "GET" | "HEAD" => {
            let next = safe_next(search_param(&r.search, "next").as_deref());
            html(200, login_page(&next, None), 0)
        }
        "POST" => {
            let form = r.form.as_ref();
            let next = safe_next(form.map(|f| f.next.as_str()));
            let Some((password, secret)) = configured(r) else {
                return html(
                    500,
                    login_page(&next, Some("サーバーの設定（環境変数）が足りません。")),
                    0,
                );
            };
            if !timing_safe_equal(form.map_or("", |f| f.password.as_str()), password) {
                return html(401, login_page(&next, Some("パスワードが違います。")), 1000);
            }
            let value = create_session_value(secret, r.now_ms as u64, DEFAULT_MAX_AGE_SECONDS);
            Decision::Respond {
                status: 303,
                headers: vec![
                    h("Location", &next),
                    h(
                        "Set-Cookie",
                        &session_cookie_header(&value, DEFAULT_MAX_AGE_SECONDS),
                    ),
                    h("Cache-Control", "no-store"),
                ],
                body: None,
                delay_ms: 0,
            }
        }
        _ => Decision::Respond {
            status: 405,
            headers: vec![h("Allow", "GET, POST"), h("Cache-Control", "no-store")],
            body: None,
            delay_ms: 0,
        },
    }
}

/// URLSearchParams.get と同じ（+ は空白、%xx を戻す）
fn search_param(search: &str, name: &str) -> Option<String> {
    let q = search.strip_prefix('?').unwrap_or(search);
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        (decode_form(k) == name).then(|| decode_form(v))
    })
}

fn decode_form(s: &str) -> String {
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() && hex(b[i + 1]).is_some() && hex(b[i + 2]).is_some() => {
                out.push(hex(b[i + 1]).unwrap_or(0) * 16 + hex(b[i + 2]).unwrap_or(0));
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// ページへのアクセスは /login へ転送、データなどの取得は 401（設計計画書 4.2）
fn is_page_request(r: &Request) -> bool {
    if r.path.starts_with("/data/") {
        return false;
    }
    r.method == "GET" && (r.accept.as_deref().unwrap_or("").contains("text/html") || r.path == "/")
}

/// 要求にどう答えるか
pub fn decide(r: &Request) -> Decision {
    match r.path.as_str() {
        "/login" => return login(r),
        "/logout" => {
            return Decision::Respond {
                status: 303,
                headers: vec![
                    h("Location", "/login"),
                    h("Set-Cookie", &clear_cookie_header()),
                    h("Cache-Control", "no-store"),
                ],
                body: None,
                delay_ms: 0,
            };
        }
        p if PUBLIC_PATHS.contains(&p) => return Decision::Next { headers: vec![] },
        _ => {}
    }
    let ok = configured(r).is_some_and(|(_, secret)| {
        verify_session_value(
            secret,
            read_cookie(r.cookie.as_deref(), COOKIE_NAME),
            r.now_ms,
        )
    });
    if ok {
        let mut headers = vec![h("X-Robots-Tag", "noindex, nofollow")];
        if r.path.starts_with("/data/") {
            headers.push(h("Cache-Control", "private, no-cache"));
        }
        return Decision::Next { headers };
    }
    if is_page_request(r) {
        let next = encode_uri_component(&format!("{}{}", r.path, r.search));
        return Decision::Respond {
            status: 302,
            headers: vec![
                h("Location", &format!("/login?next={next}")),
                h("Cache-Control", "no-store"),
            ],
            body: None,
            delay_ms: 0,
        };
    }
    Decision::Respond {
        status: 401,
        headers: vec![
            h("Cache-Control", "no-store"),
            h("Content-Type", "text/plain; charset=utf-8"),
        ],
        body: Some("Unauthorized".into()),
        delay_ms: 0,
    }
}

/// JSON の要求を受けて、JSON の答えを返す
pub fn decide_json(input: &str) -> String {
    let d = match serde_json::from_str::<Request>(input) {
        Ok(r) => decide(&r),
        Err(e) => Decision::Respond {
            status: 500,
            headers: vec![
                h("Content-Type", "text/plain; charset=utf-8"),
                h("Cache-Control", "no-store"),
            ],
            body: Some(format!("bad request to auth: {e}")),
            delay_ms: 0,
        },
    };
    serde_json::to_string(&d).unwrap_or_default()
}

/// WebAssembly から呼ぶ口（wasm-bindgen なし。functions/lib/auth.ts が文字列を受け渡す）
#[cfg(target_arch = "wasm32")]
mod ffi {
    /// len バイトの場所を用意して、その位置を返す
    #[unsafe(no_mangle)]
    pub extern "C" fn auth_alloc(len: usize) -> *mut u8 {
        let mut v = Vec::<u8>::with_capacity(len);
        let p = v.as_mut_ptr();
        std::mem::forget(v);
        p
    }

    /// auth_alloc で用意した場所を返す
    ///
    /// # Safety
    /// ptr と cap は auth_alloc か auth_decide が返したもの
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn auth_free(ptr: *mut u8, cap: usize) {
        drop(unsafe { Vec::from_raw_parts(ptr, 0, cap) });
    }

    /// 要求（UTF-8 の JSON）を受けて答えを作る。答えの位置と長さを (位置 << 32) | 長さ で返す。
    /// 答えの場所は auth_free(位置, 長さ) で返す
    ///
    /// # Safety
    /// ptr から len バイトは auth_alloc で用意して書き込んだ場所
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn auth_decide(ptr: *mut u8, len: usize) -> u64 {
        let input = unsafe { Vec::from_raw_parts(ptr, len, len) };
        let out = super::decide_json(&String::from_utf8_lossy(&input))
            .into_bytes()
            .into_boxed_slice();
        let n = out.len();
        let p = Box::into_raw(out) as *mut u8;
        ((p as u64) << 32) | n as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "test-secret";
    const NOW: u64 = 1_800_000_000_000;

    #[test]
    fn same_cookie_as_old_version() {
        // 前の版（TypeScript・WebCrypto）で作った値と同じ
        assert_eq!(
            create_session_value(SECRET, NOW, DEFAULT_MAX_AGE_SECONDS),
            "v1.1800000000000.1831536000000.Ppvw8aNxTcKSIlVg5QhjXhseuyFVhLcoczzjHx4okcM"
        );
    }

    #[test]
    fn verify() {
        let v = create_session_value(SECRET, NOW, DEFAULT_MAX_AGE_SECONDS);
        assert!(verify_session_value(SECRET, Some(&v), (NOW + 1000) as f64));
        // 期限切れ
        let v = create_session_value(SECRET, NOW, 60);
        assert!(!verify_session_value(
            SECRET,
            Some(&v),
            (NOW + 61_000) as f64
        ));
        // 書き換え
        let mut parts: Vec<String> = v.split('.').map(String::from).collect();
        parts[2] = (parts[2].parse::<u64>().unwrap() + 10_000_000).to_string();
        assert!(!verify_session_value(
            SECRET,
            Some(&parts.join(".")),
            NOW as f64
        ));
        let tampered = format!("{}A", &v[..v.len() - 1]);
        assert!(!verify_session_value(SECRET, Some(&tampered), NOW as f64));
        // 鍵が違う
        let v = create_session_value(SECRET, NOW, DEFAULT_MAX_AGE_SECONDS);
        assert!(!verify_session_value("other", Some(&v), NOW as f64));
        for bad in [
            None,
            Some(""),
            Some("abc"),
            Some("v1.1.2"),
            Some("v2.1.2.x"),
            Some("v1.a.b.c"),
        ] {
            assert!(!verify_session_value(SECRET, bad, NOW as f64));
        }
    }

    #[test]
    fn helpers() {
        assert!(timing_safe_equal("abc", "abc"));
        assert!(!timing_safe_equal("abc", "abd"));
        assert!(!timing_safe_equal("abc", "abcd"));
        assert!(timing_safe_equal("", ""));
        assert_eq!(
            read_cookie(Some("a=1; kanji_session=xyz; b=2"), "kanji_session"),
            Some("xyz")
        );
        assert_eq!(read_cookie(None, "kanji_session"), None);
        assert_eq!(read_cookie(Some("a=1"), "kanji_session"), None);
        assert_eq!(base64url(b""), "");
        assert_eq!(base64url(b"f"), "Zg");
        assert_eq!(base64url(b"fo"), "Zm8");
        assert_eq!(base64url(b"foo"), "Zm9v");
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
        assert_eq!(
            encode_uri_component("/#/en?a=1&b=日"),
            "%2F%23%2Fen%3Fa%3D1%26b%3D%E6%97%A5"
        );
    }

    #[test]
    fn safe_next_blocks_other_sites() {
        assert_eq!(safe_next(Some("/#/quiz")), "/#/quiz");
        for bad in [
            Some("//evil.example"),
            Some("https://evil.example"),
            Some("/\\evil"),
            Some("/login"),
            None,
            Some("/\t/evil.example"),
            Some("/\n/evil.example"),
            Some("/ /evil.example"),
            Some("/\u{3000}/evil.example"),
        ] {
            assert_eq!(safe_next(bad), "/", "{bad:?}");
        }
    }

    fn req(method: &str, path: &str) -> Request {
        Request {
            method: method.into(),
            path: path.into(),
            now_ms: NOW as f64,
            password: Some("pw".into()),
            secret: Some(SECRET.into()),
            ..Default::default()
        }
    }

    #[test]
    fn middleware() {
        // ログインしていない: ページは /login へ、データは 401
        let mut r = req("GET", "/");
        r.search = "?x=1".into();
        assert_eq!(
            decide(&r),
            Decision::Respond {
                status: 302,
                headers: vec![
                    h("Location", "/login?next=%2F%3Fx%3D1"),
                    h("Cache-Control", "no-store")
                ],
                body: None,
                delay_ms: 0
            }
        );
        let r = req("GET", "/data/questions.json");
        assert!(matches!(decide(&r), Decision::Respond { status: 401, .. }));
        // ログインしている
        let mut r = req("GET", "/data/questions.json");
        r.cookie = Some(format!(
            "kanji_session={}",
            create_session_value(SECRET, NOW, 60)
        ));
        assert_eq!(
            decide(&r),
            Decision::Next {
                headers: vec![
                    h("X-Robots-Tag", "noindex, nofollow"),
                    h("Cache-Control", "private, no-cache")
                ]
            }
        );
        // 環境変数が足りなければ誰も入れない
        r.password = None;
        assert!(matches!(decide(&r), Decision::Respond { status: 401, .. }));
        // robots.txt はそのまま
        assert_eq!(
            decide(&req("GET", "/robots.txt")),
            Decision::Next { headers: vec![] }
        );
        // ログアウト
        assert!(matches!(
            decide(&req("POST", "/logout")),
            Decision::Respond { status: 303, .. }
        ));
    }

    #[test]
    fn login_flow() {
        let mut r = req("GET", "/login");
        r.search = "?next=%2F%23%2Fen".into();
        let Decision::Respond {
            status: 200,
            body: Some(body),
            ..
        } = decide(&r)
        else {
            panic!()
        };
        assert!(body.contains(r#"name="next" value="/#/en""#));
        let mut r = req("POST", "/login");
        r.form = Some(LoginForm {
            password: "no".into(),
            next: "/#/en".into(),
        });
        let Decision::Respond {
            status: 401,
            delay_ms: 1000,
            body: Some(body),
            ..
        } = decide(&r)
        else {
            panic!()
        };
        assert!(body.contains("パスワードが違います。"));
        r.form = Some(LoginForm {
            password: "pw".into(),
            next: "//evil".into(),
        });
        let Decision::Respond {
            status: 303,
            headers,
            ..
        } = decide(&r)
        else {
            panic!()
        };
        assert_eq!(headers[0], h("Location", "/"));
        assert!(
            headers[1]
                .1
                .starts_with("kanji_session=v1.1800000000000.1831536000000.")
        );
        r.secret = None;
        assert!(matches!(decide(&r), Decision::Respond { status: 500, .. }));
        let r = Request {
            form: None,
            ..req("POST", "/login")
        };
        assert!(matches!(decide(&r), Decision::Respond { status: 401, .. }));
        assert_eq!(
            search_param("?a=1&next=%2Fx+y", "next").as_deref(),
            Some("/x y")
        );
    }
}
