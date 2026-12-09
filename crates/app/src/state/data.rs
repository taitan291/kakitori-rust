//! ログインで守った /data/ のデータを読む（仕様書 8章）と、テストの一覧（仕様書 9.6）

use std::cell::RefCell;

use kakitori_core::test_index::{TestIndex, parse_test_index};
use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{RequestCache, RequestCredentials, RequestInit, Response};

use crate::dom::{console_warn, js_error_message, to_json, window};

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
    let init = RequestInit::new();
    init.set_credentials(RequestCredentials::SameOrigin);
    init.set_cache(RequestCache::NoCache);
    let res = JsFuture::from(window().fetch_with_str_and_init(path, &init))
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
    let json = res
        .json()
        .map_err(|e| FetchError::Other(js_error_message(&e)))?;
    let v = JsFuture::from(json)
        .await
        .map_err(|e| FetchError::Other(js_error_message(&e)))?;
    to_json(&v).ok_or_else(|| FetchError::Other("JSON を読めません".into()))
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
