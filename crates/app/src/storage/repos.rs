//! 記録と採点前の回の保存（前の版の storage/kanji/*、storage/vocab/*）。
//! 漢字は IndexedDB の kanji-study、英単語は kanji-study-vocab（名前は記録の引き継ぎのため変えない）

use js_sys::Reflect;
use kakitori_core::draft::{Draft, VocabDraft, sanitize_draft, sanitize_vocab_draft};
use kakitori_core::types::{Attempt, Session};
use kakitori_core::vocab::records::{VocabAttempt, VocabSession};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::IdbDatabase;

use super::idb::{self, Result, Write};

pub const KANJI_DB: &str = "kanji-study";
pub const VOCAB_DB: &str = "kanji-study-vocab";
/// 採点前の回のキー（漢字・英単語とも同時に1つまで）
pub const DRAFT_KEY: &str = "current";

/// データベースを開く。開くのと、データベースの形（版 1: attempts・sessions・draft）を作るのは
/// index.html の window.__kakitoriDb.open（wasm を読み込むあいだに開き始めるため。開いたものは使い回し、
/// 開けなかったときは次にまた開く）
async fn db(name: &'static str) -> Result<IdbDatabase> {
    let p = early("open")
        .and_then(|f| call(&f, name))
        .ok_or("IndexedDB が使えません")?;
    JsFuture::from(p)
        .await
        .map_err(|e| crate::dom::js_error_message(&e))?
        .dyn_into()
        .map_err(|_| "IndexedDB を開けません".to_string())
}

/// index.html の window.__kakitoriDb にあるもの（open は関数、records は読み始めた記録）
fn early(key: &str) -> Option<JsValue> {
    let all = Reflect::get(&crate::dom::window(), &"__kakitoriDb".into()).ok()?;
    let v = Reflect::get(&all, &key.into()).ok()?;
    (!v.is_undefined() && !v.is_null()).then_some(v)
}

fn call(f: &JsValue, name: &str) -> Option<js_sys::Promise> {
    let f: &js_sys::Function = f.dyn_ref()?;
    f.call1(&JsValue::NULL, &name.into()).ok()?.dyn_into().ok()
}

/// index.html が読み始めた記録（[解答, 回] の JSON の文字列）を1回だけ受け取る
async fn early_records(name: &str) -> Option<[String; 2]> {
    let records = early("records")?;
    let key = JsValue::from_str(name);
    let p: js_sys::Promise = Reflect::get(&records, &key).ok()?.dyn_into().ok()?;
    let _ = Reflect::delete_property(records.unchecked_ref::<js_sys::Object>(), &key);
    let v: js_sys::Array = JsFuture::from(p).await.ok()?.dyn_into().ok()?;
    Some([v.get(0).as_string()?, v.get(1).as_string()?])
}

/// IndexedDB に入れる JSON の文字列。バックアップの書き出しと同じ書き方（字下げつき）にして、
/// 書き出しのコードを使い回す（wasm を小さくするため。JSON.parse すれば同じ値）
fn to_json<T: Serialize>(v: &T) -> String {
    serde_json::to_string_pretty(v).unwrap_or_else(|_| "null".into())
}

/// 記録（解答と回）。漢字・英単語で同じ形の保存先
pub struct Records<S, A> {
    pub sessions: Vec<S>,
    pub attempts: Vec<A>,
}

async fn load_records<S: DeserializeOwned, A: DeserializeOwned>(
    name: &'static str,
) -> Result<Records<S, A>> {
    let [attempts, sessions] = match early_records(name).await {
        Some(r) => r,
        None => idb::read_all(&db(name).await?, ["attempts", "sessions"]).await?,
    };
    Ok(Records {
        sessions: idb::parse_all(&sessions),
        attempts: idb::parse_all(&attempts),
    })
}

/// 採点の確定（設計計画書 4.2）。1つのトランザクションで記録を足し、手書きのデータを消す
async fn commit<S: Serialize, A: Serialize>(
    name: &'static str,
    session: &S,
    attempts: &[A],
) -> Result<()> {
    let d = db(name).await?;
    let mut ops = vec![Write::Put("sessions", to_json(session))];
    ops.extend(attempts.iter().map(|a| Write::Put("attempts", to_json(a))));
    ops.push(Write::Delete("draft", DRAFT_KEY));
    idb::write(&d, &["attempts", "sessions", "draft"], ops).await
}

/// 統合用の一括追加（重複は呼ぶ側で除いておく）
async fn add_records<S: Serialize, A: Serialize>(
    name: &'static str,
    sessions: &[S],
    attempts: &[A],
) -> Result<()> {
    let d = db(name).await?;
    let mut ops: Vec<Write> = sessions
        .iter()
        .map(|s| Write::Put("sessions", to_json(s)))
        .collect();
    ops.extend(attempts.iter().map(|a| Write::Put("attempts", to_json(a))));
    idb::write(&d, &["attempts", "sessions"], ops).await
}

/// 統計データをクリア（仕様書 7.7）。解答記録・回の記録・未完了の回を消す
async fn clear(name: &'static str) -> Result<()> {
    let d = db(name).await?;
    idb::write(
        &d,
        &["attempts", "sessions", "draft"],
        vec![
            Write::Clear("attempts"),
            Write::Clear("sessions"),
            Write::Clear("draft"),
        ],
    )
    .await
}

async fn save_draft_value(name: &'static str, v: String) -> Result<()> {
    let d = db(name).await?;
    idb::write(&d, &["draft"], vec![Write::PutKey("draft", v, DRAFT_KEY)]).await
}

async fn load_draft_value(name: &'static str) -> Result<Option<Value>> {
    let d = db(name).await?;
    idb::get(&d, "draft", DRAFT_KEY).await
}

async fn delete_draft(name: &'static str) -> Result<()> {
    let d = db(name).await?;
    idb::write(&d, &["draft"], vec![Write::Delete("draft", DRAFT_KEY)]).await
}

// ---- 漢字 ----

pub async fn load_kanji_history() -> Result<Records<Session, Attempt>> {
    load_records(KANJI_DB).await
}

pub async fn commit_kanji_session(session: &Session, attempts: &[Attempt]) -> Result<()> {
    commit(KANJI_DB, session, attempts).await
}

pub async fn add_kanji_records(sessions: &[Session], attempts: &[Attempt]) -> Result<()> {
    add_records(KANJI_DB, sessions, attempts).await
}

pub async fn clear_kanji_history() -> Result<()> {
    clear(KANJI_DB).await
}

pub async fn save_kanji_draft(d: &Draft) -> Result<()> {
    save_draft_value(KANJI_DB, to_json(d)).await
}

pub async fn load_kanji_draft() -> Result<Option<Draft>> {
    Ok(load_draft_value(KANJI_DB)
        .await?
        .and_then(|v| sanitize_draft(&v)))
}

pub async fn delete_kanji_draft() -> Result<()> {
    delete_draft(KANJI_DB).await
}

// ---- 英単語 ----

pub async fn load_vocab_history() -> Result<Records<VocabSession, VocabAttempt>> {
    load_records(VOCAB_DB).await
}

/// 1問ずつ記録するモード（手書き以外）。回の記録も一緒に上書きする
pub async fn add_vocab_attempt(session: &VocabSession, attempt: &VocabAttempt) -> Result<()> {
    let d = db(VOCAB_DB).await?;
    idb::write(
        &d,
        &["attempts", "sessions"],
        vec![
            Write::Put("sessions", to_json(session)),
            Write::Put("attempts", to_json(attempt)),
        ],
    )
    .await
}

/// 回の記録だけを保存する（始めたとき・終わったとき）
pub async fn put_vocab_session(session: &VocabSession) -> Result<()> {
    let d = db(VOCAB_DB).await?;
    idb::write(
        &d,
        &["sessions"],
        vec![Write::Put("sessions", to_json(session))],
    )
    .await
}

pub async fn commit_vocab_session(session: &VocabSession, attempts: &[VocabAttempt]) -> Result<()> {
    commit(VOCAB_DB, session, attempts).await
}

pub async fn add_vocab_records(sessions: &[VocabSession], attempts: &[VocabAttempt]) -> Result<()> {
    add_records(VOCAB_DB, sessions, attempts).await
}

pub async fn clear_vocab_history() -> Result<()> {
    clear(VOCAB_DB).await
}

pub async fn save_vocab_draft(d: &VocabDraft) -> Result<()> {
    save_draft_value(VOCAB_DB, to_json(d)).await
}

pub async fn load_vocab_draft() -> Result<Option<VocabDraft>> {
    Ok(load_draft_value(VOCAB_DB)
        .await?
        .and_then(|v| sanitize_vocab_draft(&v)))
}

pub async fn delete_vocab_draft() -> Result<()> {
    delete_draft(VOCAB_DB).await
}

/// navigator.storage.persist() の依頼（仕様書 7.2）。結果は使わない
pub async fn request_persist() {
    let Ok(s) = js_sys::Reflect::get(&crate::dom::window().navigator(), &"storage".into()) else {
        return;
    };
    if s.is_undefined() {
        return;
    }
    let s: web_sys::StorageManager = wasm_bindgen::JsCast::unchecked_into(s);
    if let Ok(p) = s.persisted()
        && let Ok(v) = wasm_bindgen_futures::JsFuture::from(p).await
        && v.as_bool() == Some(true)
    {
        return;
    }
    if let Ok(p) = s.persist() {
        let _ = wasm_bindgen_futures::JsFuture::from(p).await;
    }
}
