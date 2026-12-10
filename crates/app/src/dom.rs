//! ブラウザの小さな関数（window・localStorage・タイマー・ID など）

use js_sys::Reflect;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

pub fn window() -> web_sys::Window {
    web_sys::window().expect("window がありません")
}

pub fn document() -> web_sys::Document {
    window().document().expect("document がありません")
}

fn local() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

/// localStorage の文字列を読む。ない・読めないときは None
pub fn read_local(key: &str) -> Option<String> {
    local().and_then(|s| s.get_item(key).ok().flatten())
}

/// localStorage に保存する。None なら消す。保存できなくても何もしない
pub fn write_local(key: &str, value: Option<&str>) {
    if let Some(s) = local() {
        let _ = match value {
            Some(v) => s.set_item(key, v),
            None => s.remove_item(key),
        };
    }
}

/// 記録・回の id（UUID。古いブラウザでは時刻と乱数）
pub fn new_id() -> String {
    let crypto = Reflect::get(&window(), &"crypto".into()).ok();
    if let Some(c) = crypto
        && let Ok(f) = Reflect::get(&c, &"randomUUID".into())
        && let Some(f) = f.dyn_ref::<js_sys::Function>()
        && let Ok(v) = f.call0(&c)
        && let Some(s) = v.as_string()
    {
        return s;
    }
    let now = js_sys::Date::now() as u64;
    let r = (js_sys::Math::random() * 1e16) as u64;
    format!("{}-{}", radix36(now), radix36(r))
}

fn radix36(mut n: u64) -> String {
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".into();
    }
    let mut s = Vec::new();
    while n > 0 {
        s.push(D[(n % 36) as usize]);
        n /= 36;
    }
    s.reverse();
    String::from_utf8(s).unwrap()
}

/// 何ミリ秒か後に一度だけ呼ぶ。戻り値は止めるための番号
pub fn set_timeout(ms: i32, f: impl FnOnce() + 'static) -> i32 {
    let cb = Closure::once_into_js(f);
    window()
        .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), ms)
        .unwrap_or(0)
}

pub fn clear_timeout(id: i32) {
    window().clear_timeout_with_handle(id);
}

/// ページの読み込み（load イベント）が終わったあとで一度だけ呼ぶ。もう終わっていれば、次の機会に呼ぶ
pub fn after_load(f: impl FnOnce() + 'static) {
    let w = window();
    let complete = w
        .document()
        .and_then(|d| Reflect::get(&d, &"readyState".into()).ok())
        .and_then(|s| s.as_string())
        .is_some_and(|s| s == "complete");
    if complete {
        set_timeout(0, f);
        return;
    }
    let cb = Closure::once_into_js(f);
    let opts = web_sys::AddEventListenerOptions::new();
    opts.set_once(true);
    let _ = w.add_event_listener_with_callback_and_add_event_listener_options(
        "load",
        cb.unchecked_ref(),
        &opts,
    );
}

/// 一定の間隔で呼ぶ
pub fn set_interval(ms: i32, f: impl FnMut() + 'static) -> i32 {
    let cb = Closure::<dyn FnMut()>::new(f);
    let id = window()
        .set_interval_with_callback_and_timeout_and_arguments_0(cb.as_ref().unchecked_ref(), ms)
        .unwrap_or(0);
    cb.forget();
    id
}

/// 次の描画の前に一度だけ呼ぶ
pub fn request_animation_frame(f: impl FnOnce() + 'static) -> i32 {
    let cb = Closure::once_into_js(f);
    window()
        .request_animation_frame(cb.unchecked_ref())
        .unwrap_or(0)
}

pub fn cancel_animation_frame(id: i32) {
    let _ = window().cancel_animation_frame(id);
}

/// 指定した時間だけ待つ
pub async fn sleep(ms: i32) {
    let p = js_sys::Promise::new(&mut |resolve, _| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(p).await;
}

pub fn device_pixel_ratio() -> f64 {
    let d = window().device_pixel_ratio();
    if d > 0.0 { d } else { 1.0 }
}

/// location.hash
pub fn location_hash() -> String {
    window().location().hash().unwrap_or_default()
}

pub fn reload() {
    let _ = window().location().reload();
}

/// エラーの説明（JavaScript の e.message にあたるもの）
pub fn js_error_message(e: &JsValue) -> String {
    if let Some(s) = e.as_string() {
        return s;
    }
    if let Ok(m) = Reflect::get(e, &"message".into())
        && let Some(s) = m.as_string()
    {
        return s;
    }
    format!("{e:?}")
}

/// JavaScript の値を JSON の値にする（JSON.stringify を通す）
pub fn to_json(v: &JsValue) -> Option<serde_json::Value> {
    if v.is_undefined() || v.is_null() {
        return None;
    }
    let s = js_sys::JSON::stringify(v).ok()?.as_string()?;
    serde_json::from_str(&s).ok()
}

pub fn console_warn(msg: &str) {
    web_sys::console::warn_1(&msg.into());
}

/// 文字入力中・ダイアログ表示中・修飾キーつきのキー操作は画面のキー操作にしない
pub fn should_ignore_key(e: &web_sys::KeyboardEvent, allow_modifiers: bool) -> bool {
    if e.is_composing() || e.default_prevented() {
        return true;
    }
    if !allow_modifiers && (e.ctrl_key() || e.meta_key() || e.alt_key()) {
        return true;
    }
    if let Some(t) = e
        .target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let tag = t.tag_name();
        if tag == "INPUT" || tag == "SELECT" || tag == "TEXTAREA" || t.is_content_editable() {
            return true;
        }
    }
    document()
        .query_selector("[role=\"dialog\"]")
        .ok()
        .flatten()
        .is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InkShortcut {
    Undo,
    Redo,
}

/// 手書きの「1つ戻す」（Ctrl/⌘+Z）と「やり直す」（Ctrl/⌘+Shift+Z、Ctrl+Y）のキーか
pub fn ink_shortcut(e: &web_sys::KeyboardEvent) -> Option<InkShortcut> {
    if !(e.ctrl_key() || e.meta_key()) {
        return None;
    }
    let k = e.key().to_lowercase();
    if k == "y" || (k == "z" && e.shift_key()) {
        return Some(InkShortcut::Redo);
    }
    if k == "z" {
        return Some(InkShortcut::Undo);
    }
    None
}

/// window にキーの受け口を付ける。今の画面（持ち主）が消えたときに外す
pub fn on_window_keydown(f: impl FnMut(web_sys::KeyboardEvent) + 'static) {
    on_window_event(leptos::ev::keydown, f);
}

/// window にイベントの受け口を付ける。今の画面（持ち主）が消えたときに外す
pub fn on_window_event<E: leptos::ev::EventDescriptor + 'static>(
    event: E,
    f: impl FnMut(E::EventType) + 'static,
) where
    E::EventType: JsCast,
{
    let f = std::cell::RefCell::new(f);
    let h = leptos::prelude::window_event_listener(event, move |e| (f.borrow_mut())(e));
    leptos::prelude::on_cleanup(move || h.remove());
}

/// ファイルをダウンロードさせる
pub fn download_blob(blob: &web_sys::Blob, name: &str) {
    let Ok(url) = web_sys::Url::create_object_url_with_blob(blob) else {
        return;
    };
    let doc = document();
    if let Ok(a) = doc.create_element("a")
        && let Ok(a) = a.dyn_into::<web_sys::HtmlAnchorElement>()
    {
        a.set_href(&url);
        a.set_download(name);
        if let Some(body) = doc.body() {
            let _ = body.append_child(&a);
            a.click();
            a.remove();
        }
    }
    set_timeout(10_000, move || {
        let _ = web_sys::Url::revoke_object_url(&url);
    });
}

/// バイト列を Blob にする
pub fn bytes_blob(bytes: &[u8], mime: &str) -> Option<web_sys::Blob> {
    let arr = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::of1(&arr);
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type(mime);
    web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts).ok()
}

/// 文字列を File にする
pub fn text_file(text: &str, name: &str, mime: &str) -> Option<web_sys::File> {
    let parts = js_sys::Array::of1(&JsValue::from_str(text));
    let opts = web_sys::FilePropertyBag::new();
    opts.set_type(mime);
    web_sys::File::new_with_str_sequence_and_options(&parts, name, &opts).ok()
}

pub fn user_agent() -> String {
    window().navigator().user_agent().unwrap_or_default()
}

/// iPhone / iPad の Safari か（iPadOS はデスクトップの UA を名乗るのでタッチで見分ける）
pub fn is_ios() -> bool {
    let ua = user_agent();
    ua.contains("iPhone")
        || ua.contains("iPad")
        || ua.contains("iPod")
        || (ua.contains("Macintosh") && window().navigator().max_touch_points() > 1)
}

/// ホーム画面に追加して開いているか
pub fn is_standalone() -> bool {
    let mq = window()
        .match_media("(display-mode: standalone)")
        .ok()
        .flatten()
        .map(|m| m.matches())
        .unwrap_or(false);
    let nav = window().navigator();
    mq || Reflect::get(&nav, &"standalone".into())
        .ok()
        .and_then(|v| v.as_bool())
        == Some(true)
}

/// イベントの受け口を passive: false で付ける（preventDefault するため）。今の画面（持ち主）が消えたときに外す
pub fn on_event_nonpassive(
    target: web_sys::EventTarget,
    name: &'static str,
    f: impl FnMut(web_sys::Event) + 'static,
) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(f);
    let opts = web_sys::AddEventListenerOptions::new();
    opts.set_passive(false);
    let _ = target.add_event_listener_with_callback_and_add_event_listener_options(
        name,
        cb.as_ref().unchecked_ref(),
        &opts,
    );
    let keep = leptos::prelude::StoredValue::new_local(Some((target, cb)));
    leptos::prelude::on_cleanup(move || {
        use leptos::prelude::UpdateValue;
        if let Some((t, cb)) = keep.try_update_value(Option::take).flatten() {
            let _ = t.remove_event_listener_with_callback(name, cb.as_ref().unchecked_ref());
        }
    });
}
