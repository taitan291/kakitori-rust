//! IndexedDB の小さな包み（前の版は idb ライブラリを使っていた）。
//! 値は JSON を通して出し入れする（JSON.parse / JSON.stringify）。

use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{IdbDatabase, IdbOpenDbRequest, IdbRequest, IdbTransaction, IdbTransactionMode};

use crate::dom::{to_json, window};

pub type Result<T> = std::result::Result<T, String>;

fn err(e: JsValue) -> String {
    crate::dom::js_error_message(&e)
}

/// 要求が終わるまで待つ
async fn wait(req: &IdbRequest) -> Result<JsValue> {
    let req2 = req.clone();
    let p = js_sys::Promise::new(&mut |resolve, reject| {
        let r = req2.clone();
        let ok = Closure::once_into_js(move |_e: web_sys::Event| {
            let _ = resolve.call1(&JsValue::NULL, &r.result().unwrap_or(JsValue::UNDEFINED));
        });
        let r = req2.clone();
        let ng = Closure::once_into_js(move |_e: web_sys::Event| {
            let e = r
                .error()
                .ok()
                .flatten()
                .map(JsValue::from)
                .unwrap_or_else(|| "IndexedDB のエラー".into());
            let _ = reject.call1(&JsValue::NULL, &e);
        });
        req2.set_onsuccess(Some(ok.unchecked_ref()));
        req2.set_onerror(Some(ng.unchecked_ref()));
    });
    JsFuture::from(p).await.map_err(err)
}

/// トランザクションが終わる（書き込みが確定する）まで待つ
async fn done(tx: &IdbTransaction) -> Result<()> {
    let tx2 = tx.clone();
    let p = js_sys::Promise::new(&mut |resolve, reject| {
        let ok = Closure::once_into_js(move |_e: web_sys::Event| {
            let _ = resolve.call0(&JsValue::NULL);
        });
        let t = tx2.clone();
        let ng = Closure::once_into_js(move |_e: web_sys::Event| {
            let e = t
                .error()
                .map(JsValue::from)
                .unwrap_or_else(|| "IndexedDB のトランザクションが止まりました".into());
            let _ = reject.call1(&JsValue::NULL, &e);
        });
        let ng2 = ng.clone();
        tx2.set_oncomplete(Some(ok.unchecked_ref()));
        tx2.set_onerror(Some(ng.unchecked_ref()));
        tx2.set_onabort(Some(ng2.unchecked_ref()));
    });
    JsFuture::from(p).await.map(|_| ()).map_err(err)
}

/// 記録用のデータベースを開く。版 1 の形（attempts・sessions・draft）を作る（漢字・英単語で同じ形）
pub async fn open_records_db(name: &str) -> Result<IdbDatabase> {
    let factory = window()
        .indexed_db()
        .map_err(err)?
        .ok_or("IndexedDB が使えません")?;
    let req: IdbOpenDbRequest = factory.open_with_u32(name, 1).map_err(err)?;
    let r2 = req.clone();
    let upgrade = Closure::<dyn FnMut(web_sys::IdbVersionChangeEvent)>::new(
        move |e: web_sys::IdbVersionChangeEvent| {
            if e.old_version() >= 1.0 {
                return;
            }
            let Ok(db) = r2.result().and_then(|v| v.dyn_into::<IdbDatabase>()) else {
                return;
            };
            let params = web_sys::IdbObjectStoreParameters::new();
            params.set_key_path(&JsValue::from_str("id"));
            if let Ok(attempts) =
                db.create_object_store_with_optional_parameters("attempts", &params)
            {
                let _ = attempts.create_index_with_str("questionId", "questionId");
                let _ = attempts.create_index_with_str("answeredAt", "answeredAt");
            }
            let _ = db.create_object_store_with_optional_parameters("sessions", &params);
            let _ = db.create_object_store("draft");
        },
    );
    req.set_onupgradeneeded(Some(upgrade.as_ref().unchecked_ref()));
    let v = wait(&req).await;
    drop(upgrade);
    v?.dyn_into::<IdbDatabase>().map_err(err)
}

/// ストアの中身を全部読む。読めない記録は飛ばす。
/// 全部を1つの JSON の文字列にしてから読む（1件ずつ JavaScript と行き来すると、記録が多いとき遅い）
pub async fn get_all<T: serde::de::DeserializeOwned>(
    db: &IdbDatabase,
    store: &str,
) -> Result<Vec<T>> {
    let tx = db.transaction_with_str(store).map_err(err)?;
    let s = tx.object_store(store).map_err(err)?;
    let v = wait(&s.get_all().map_err(err)?).await?;
    let json = js_sys::JSON::stringify(&v)
        .ok()
        .and_then(|s| s.as_string())
        .unwrap_or_default();
    let raws: Vec<&serde_json::value::RawValue> = serde_json::from_str(&json).unwrap_or_default();
    Ok(raws
        .into_iter()
        .filter_map(|r| serde_json::from_str(r.get()).ok())
        .collect())
}

/// キーで1つ読む
pub async fn get(db: &IdbDatabase, store: &str, key: &str) -> Result<Option<Value>> {
    let tx = db.transaction_with_str(store).map_err(err)?;
    let s = tx.object_store(store).map_err(err)?;
    let v = wait(&s.get(&JsValue::from_str(key)).map_err(err)?).await?;
    Ok(to_json(&v))
}

/// JSON の文字列を JavaScript の値にする
fn parse_json(s: &str) -> JsValue {
    js_sys::JSON::parse(s).unwrap_or(JsValue::NULL)
}

/// 1つのトランザクションで行う書き込み
pub enum Write {
    /// キーパスのあるストアに入れる（値は JSON の文字列）
    Put(&'static str, String),
    /// キーを指定して入れる（値は JSON の文字列）
    PutKey(&'static str, String, &'static str),
    Delete(&'static str, &'static str),
    Clear(&'static str),
}

/// いくつかの書き込みを1つのトランザクションで行い、確定するまで待つ
pub async fn write(db: &IdbDatabase, stores: &[&str], ops: Vec<Write>) -> Result<()> {
    let names = js_sys::Array::new();
    for s in stores {
        names.push(&JsValue::from_str(s));
    }
    let tx = db
        .transaction_with_str_sequence_and_mode(&names, IdbTransactionMode::Readwrite)
        .map_err(err)?;
    for op in ops {
        let r = match op {
            Write::Put(s, v) => tx.object_store(s).and_then(|st| st.put(&parse_json(&v))),
            Write::PutKey(s, v, k) => tx
                .object_store(s)
                .and_then(|st| st.put_with_key(&parse_json(&v), &JsValue::from_str(k))),
            Write::Delete(s, k) => tx
                .object_store(s)
                .and_then(|st| st.delete(&JsValue::from_str(k))),
            Write::Clear(s) => tx.object_store(s).and_then(|st| st.clear()),
        };
        if let Err(e) = r {
            let _ = tx.abort();
            return Err(err(e));
        }
    }
    done(&tx).await
}
