//! ログインで守った /data/ のデータを読む（仕様書 8章）と、テストの一覧（仕様書 9.6）

use std::cell::RefCell;

use js_sys::Reflect;
use kakitori_core::test_index::{TestIndex, parse_test_index};
use serde_json::Value;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{RequestCache, RequestCredentials, RequestInit, Response};

use crate::dom::{console_warn, js_error_message, window};

#[derive(Debug, Clone)]
pub enum FetchError {
    /// ログインが切れていて、ログイン画面へ移るところ（読み込みの状態は変えずに終わる）
    Login,
    Other(String),
}

impl FetchError {
    pub fn message(&self) -> String {
        match self {
            FetchError::Login => "ログイン画面へ移ります".into(),
            FetchError::Other(m) => m.clone(),
        }
    }
}

/// /data/ のデータを読む。キャッシュより新しいものを優先する。
/// ログインが切れていたら（401）、今の画面に戻れるようにしてログイン画面へ移る
pub async fn fetch_data(path: &str) -> Result<Value, FetchError> {
    let req = take_prefetch(path).unwrap_or_else(|| {
        let init = RequestInit::new();
        init.set_credentials(RequestCredentials::SameOrigin);
        init.set_cache(RequestCache::NoCache);
        window().fetch_with_str_and_init(path, &init)
    });
    let res = JsFuture::from(req)
        .await
        .map_err(|e| FetchError::Other(js_error_message(&e)))?;
    let res: Response = res
        .dyn_into()
        .map_err(|_| FetchError::Other("応答がありません".into()))?;
    if res.status() == 401 {
        let loc = window().location();
        let next = format!(
            "{}{}",
            loc.pathname().unwrap_or_default(),
            loc.hash().unwrap_or_default()
        );
        let next = String::from(js_sys::encode_uri_component(&next));
        let _ = loc.set_href(&format!("/login?next={next}"));
        return Err(FetchError::Login);
    }
    if !res.ok() {
        return Err(FetchError::Other(format!("HTTP {}", res.status())));
    }
    // 文字列のまま Rust で読む（JavaScript で JSON にしてから文字列に戻すより速い）
    let text = res
        .text()
        .map_err(|e| FetchError::Other(js_error_message(&e)))?;
    let text = JsFuture::from(text)
        .await
        .map_err(|e| FetchError::Other(js_error_message(&e)))?
        .as_string()
        .unwrap_or_default();
    serde_json::from_str(&text).map_err(|_| FetchError::Other("JSON を読めません".into()))
}

/// index.html が wasm を読み込むあいだに取り始めた /data/ の読み込み（1回だけ使う。
/// 読み直すときは新しく取る）
fn take_prefetch(path: &str) -> Option<js_sys::Promise> {
    let all = Reflect::get(&window(), &"__kakitoriData".into()).ok()?;
    if !all.is_object() {
        return None;
    }
    let key = JsValue::from_str(path);
    let p: js_sys::Promise = Reflect::get(&all, &key).ok()?.dyn_into().ok()?;
    let _ = Reflect::delete_property(all.unchecked_ref::<js_sys::Object>(), &key);
    Some(p)
}

thread_local! {
    static TEST_INDEX: RefCell<Option<TestIndex>> = const { RefCell::new(None) };
}

/// テストの一覧（public/data/tests.json）を読む。漢字と英単語で1回だけ取る。
/// 読めなくても、テストを選ばずに全部の問題で動くようにする
pub async fn load_test_index() -> TestIndex {
    if let Some(t) = TEST_INDEX.with(|c| c.borrow().clone()) {
        return t;
    }
    match fetch_data("/data/tests.json").await {
        Ok(v) => {
            let t = parse_test_index(&v);
            TEST_INDEX.with(|c| *c.borrow_mut() = Some(t.clone()));
            t
        }
        Err(e) => {
            console_warn(&format!("テストの一覧を読めません: {}", e.message()));
            TestIndex::default()
        }
    }
}
