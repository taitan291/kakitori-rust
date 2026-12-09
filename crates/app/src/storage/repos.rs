//! 記録と採点前の回の保存（前の版の storage/kanji/*、storage/vocab/*）。
//! 漢字は IndexedDB の kanji-study、英単語は kanji-study-vocab（名前は記録の引き継ぎのため変えない）

use std::cell::RefCell;
use std::collections::HashMap;

use kakitori_core::draft::{Draft, VocabDraft, sanitize_draft, sanitize_vocab_draft};
use kakitori_core::types::{Attempt, Session};
use kakitori_core::vocab::records::{VocabAttempt, VocabSession};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use web_sys::IdbDatabase;

use super::idb::{self, Result, Write};

pub const KANJI_DB: &str = "kanji-study";
pub const VOCAB_DB: &str = "kanji-study-vocab";
/// 採点前の回のキー（漢字・英単語とも同時に1つまで）
pub const DRAFT_KEY: &str = "current";

thread_local! {
    static DBS: RefCell<HashMap<&'static str, IdbDatabase>> = RefCell::new(HashMap::new());
}

/// データベースを開く（開いたものは使い回す）
async fn db(name: &'static str) -> Result<IdbDatabase> {
    if let Some(d) = DBS.with(|m| m.borrow().get(name).cloned()) {
        return Ok(d);
    }
    let d = idb::open_records_db(name).await?;
    DBS.with(|m| m.borrow_mut().insert(name, d.clone()));
    Ok(d)
}

fn to_value<T: Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

fn parse_all<T: DeserializeOwned>(list: Vec<Value>) -> Vec<T> {
    list.into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect()
}

/// 記録（解答と回）。漢字・英単語で同じ形の保存先
pub struct Records<S, A> {
    pub sessions: Vec<S>,
    pub attempts: Vec<A>,
}

async fn load_records<S: DeserializeOwned, A: DeserializeOwned>(
    name: &'static str,
) -> Result<Records<S, A>> {
    let d = db(name).await?;
    let attempts = parse_all(idb::get_all(&d, "attempts").await?);
    let sessions = parse_all(idb::get_all(&d, "sessions").await?);
    Ok(Records { sessions, attempts })
}

/// 採点の確定（設計計画書 4.2）。1つのトランザクションで記録を足し、手書きのデータを消す
async fn commit<S: Serialize, A: Serialize>(
    name: &'static str,
    session: &S,
    attempts: &[A],
) -> Result<()> {
    let d = db(name).await?;
    let mut ops = vec![Write::Put("sessions", to_value(session))];
    ops.extend(attempts.iter().map(|a| Write::Put("attempts", to_value(a))));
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
        .map(|s| Write::Put("sessions", to_value(s)))
        .collect();
    ops.extend(attempts.iter().map(|a| Write::Put("attempts", to_value(a))));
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

async fn save_draft_value(name: &'static str, v: Value) -> Result<()> {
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
    save_draft_value(KANJI_DB, to_value(d)).await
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
            Write::Put("sessions", to_value(session)),
            Write::Put("attempts", to_value(attempt)),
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
        vec![Write::Put("sessions", to_value(session))],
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
    save_draft_value(VOCAB_DB, to_value(d)).await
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
