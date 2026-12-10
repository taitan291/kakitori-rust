//! IndexedDB の小さな包み（前の版は idb ライブラリを使っていた）。
//! 値は JSON を通して出し入れする（JSON.parse / JSON.stringify）。

use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{IdbDatabase, IdbRequest, IdbTransaction, IdbTransactionMode};

use crate::dom::to_json;

pub type Result<T> = std::result::Result<T, String>;

fn err(e: JsValue) -> String {
    crate::dom::js_error_message(&e)
}

/// 要求が終わったら結果になる Promise（何度でも待てる）
fn promise(req: &IdbRequest) -> js_sys::Promise {
    let req2 = req.clone();
    js_sys::Promise::new(&mut |resolve, reject| {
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
    })
}

/// 要求が終わるまで待つ
async fn wait(req: &IdbRequest) -> Result<JsValue> {
    JsFuture::from(promise(req)).await.map_err(err)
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

/// いくつかのストアの中身を、1つのトランザクションで同時に読む。
/// ストアごとに全部を1つの JSON の文字列にして返す（1件ずつ JavaScript と行き来すると、記録が多いとき遅い）
pub async fn read_all<const N: usize>(db: &IdbDatabase, stores: [&str; N]) -> Result<[String; N]> {
    let names = js_sys::Array::new();
    for s in stores {
        names.push(&JsValue::from_str(s));
    }
    let tx = db.transaction_with_str_sequence(&names).map_err(err)?;
    let all = js_sys::Array::new();
    for s in stores {
        let st = tx.object_store(s).map_err(err)?;
        all.push(&promise(&st.get_all().map_err(err)?));
    }
    let vs: js_sys::Array = JsFuture::from(js_sys::Promise::all(&all))
        .await
        .map_err(err)?
        .unchecked_into();
    Ok(std::array::from_fn(|i| {
        js_sys::JSON::stringify(&vs.get(i as u32))
            .ok()
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    }))
}

/// read_all で読んだ JSON の配列を読む。読めない記録は飛ばす
/// （ふつうは全部まとめて1回で読み、読めない記録があったときだけ1件ずつ読む）
pub fn parse_all<T: serde::de::DeserializeOwned>(json: &str) -> Vec<T> {
    if let Ok(v) = serde_json::from_str(json) {
        return v;
    }
    let raws: Vec<&serde_json::value::RawValue> = serde_json::from_str(json).unwrap_or_default();
    raws.into_iter()
        .filter_map(|r| serde_json::from_str(r.get()).ok())
        .collect()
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
