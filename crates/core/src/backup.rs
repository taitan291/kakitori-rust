//! 書き出し・読み込みの JSON（仕様書 7.3〜7.5。前の版の domain/backup.ts）

use std::collections::HashSet;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::json::non_empty_str;
use crate::platform::parse_date_ms;
use crate::types::{Attempt, Mode, Session};
use crate::vocab::records::{VocabAttempt, VocabSession, is_vocab_attempt, is_vocab_session};

pub const BACKUP_FORMAT: &str = "kanji-study-backup";
pub const BACKUP_SCHEMA_VERSION: i64 = 1;

/// "kanji" は漢字だけ、"vocab" は英単語だけ。ない古いファイルは両方入り
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BackupKind {
    Kanji,
    Vocab,
}

impl BackupKind {
    pub fn as_str(self) -> &'static str {
        match self {
            BackupKind::Kanji => "kanji",
            BackupKind::Vocab => "vocab",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct VocabRecords {
    pub sessions: Vec<VocabSession>,
    pub attempts: Vec<VocabAttempt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BackupData {
    pub kind: Option<BackupKind>,
    pub exported_at: String,
    /// 漢字の記録。英単語のファイルでは空
    pub sessions: Vec<Session>,
    pub attempts: Vec<Attempt>,
    /// 英単語の記録。漢字のファイルと、英単語を追加する前のファイルには無い
    pub vocab: Option<VocabRecords>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct KanjiFile<'a> {
    format: &'static str,
    schema_version: i64,
    kind: &'static str,
    exported_at: &'a str,
    sessions: &'a [Session],
    attempts: &'a [Attempt],
}

#[derive(Serialize)]
struct VocabPart<'a> {
    sessions: &'a [VocabSession],
    attempts: &'a [VocabAttempt],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VocabFile<'a> {
    format: &'static str,
    schema_version: i64,
    kind: &'static str,
    exported_at: &'a str,
    vocab: VocabPart<'a>,
}

/// 漢字の記録を書き出すJSON（JSON.stringify(data, null, 2) と同じ形）
pub fn kanji_backup_json(sessions: &[Session], attempts: &[Attempt], exported_at: &str) -> String {
    serde_json::to_string_pretty(&KanjiFile {
        format: BACKUP_FORMAT,
        schema_version: BACKUP_SCHEMA_VERSION,
        kind: "kanji",
        exported_at,
        sessions,
        attempts,
    })
    .unwrap_or_default()
}

/// 英単語の記録を書き出すJSON。漢字の sessions・attempts は入れない
pub fn vocab_backup_json(
    sessions: &[VocabSession],
    attempts: &[VocabAttempt],
    exported_at: &str,
) -> String {
    serde_json::to_string_pretty(&VocabFile {
        format: BACKUP_FORMAT,
        schema_version: BACKUP_SCHEMA_VERSION,
        kind: "vocab",
        exported_at,
        vocab: VocabPart { sessions, attempts },
    })
    .unwrap_or_default()
}

/// ファイル名（例: kanji-backup-2026-11-17.json）。date は "YYYY-MM-DD"
pub fn backup_file_name(kind: BackupKind, date: &str) -> String {
    format!("{}-backup-{date}.json", kind.as_str())
}

/// 読み込んだファイルに漢字・英単語の記録が入っているか
pub fn backup_contents(d: &BackupData) -> (bool, bool) {
    (
        d.kind != Some(BackupKind::Vocab),
        d.kind == Some(BackupKind::Vocab) || d.vocab.is_some(),
    )
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Collected {
    pub kanji_sessions: Vec<Session>,
    pub kanji_attempts: Vec<Attempt>,
    pub vocab: VocabRecords,
}

/// 読み込んだファイル（いくつでも）の記録を、漢字と英単語に分けてまとめる
pub fn collect_backups(list: &[BackupData]) -> Collected {
    let mut out = Collected::default();
    for d in list {
        out.kanji_sessions.extend(d.sessions.iter().cloned());
        out.kanji_attempts.extend(d.attempts.iter().cloned());
        if let Some(v) = &d.vocab {
            out.vocab.sessions.extend(v.sessions.iter().cloned());
            out.vocab.attempts.extend(v.attempts.iter().cloned());
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseBackupError {
    NotJson,
    Format,
    Newer,
    Invalid(Option<String>),
}

fn is_attempt(v: &Value) -> bool {
    let Some(o) = v.as_object() else { return false };
    non_empty_str(o.get("id")).is_some()
        && non_empty_str(o.get("questionId")).is_some()
        && non_empty_str(o.get("sessionId")).is_some()
        && o.get("mode")
            .and_then(Value::as_str)
            .and_then(Mode::parse)
            .is_some()
        && o.get("correct").is_some_and(Value::is_boolean)
        && non_empty_str(o.get("answeredAt")).is_some_and(|s| parse_date_ms(s).is_some())
}

fn is_session(v: &Value) -> bool {
    let Some(o) = v.as_object() else { return false };
    non_empty_str(o.get("id")).is_some()
        && non_empty_str(o.get("startedAt")).is_some()
        && o.get("mode")
            .and_then(Value::as_str)
            .and_then(Mode::parse)
            .is_some()
        && o.get("count").is_some_and(Value::is_number)
}

/// バックアップJSONの schemaVersion の変換（設計計画書 5.5）。版を上げるときはここに足す
fn migrate_backup(data: Map<String, Value>, _from: i64) -> Map<String, Value> {
    data
}

fn invalid(d: &str) -> ParseBackupError {
    ParseBackupError::Invalid(Some(d.to_string()))
}

/// 読み込んだJSONを検査する（仕様書 7.5）。古い版は変換、新しい版と format 違いは拒否
pub fn parse_backup(input: &str) -> Result<BackupData, ParseBackupError> {
    let value: Value = serde_json::from_str(input).map_err(|_| ParseBackupError::NotJson)?;
    parse_backup_value(value)
}

pub fn parse_backup_value(value: Value) -> Result<BackupData, ParseBackupError> {
    let Value::Object(obj) = value else {
        return Err(ParseBackupError::Format);
    };
    if obj.get("format").and_then(Value::as_str) != Some(BACKUP_FORMAT) {
        return Err(ParseBackupError::Format);
    }
    let version = match crate::json::int_of(obj.get("schemaVersion")) {
        Some(v) if obj.get("schemaVersion").is_some_and(Value::is_number) => v,
        _ => return Err(invalid("schemaVersion")),
    };
    if version > BACKUP_SCHEMA_VERSION {
        return Err(ParseBackupError::Newer);
    }
    let mut m = migrate_backup(obj, version);
    let kind = match m.get("kind") {
        None | Some(Value::Null) if !m.contains_key("kind") => None,
        Some(Value::String(s)) if s == "kanji" => Some(BackupKind::Kanji),
        Some(Value::String(s)) if s == "vocab" => Some(BackupKind::Vocab),
        _ => return Err(invalid("kind")),
    };
    if kind == Some(BackupKind::Vocab) {
        if m.get("sessions").is_none_or(Value::is_null) {
            m.insert("sessions".into(), Value::Array(vec![]));
        }
        if m.get("attempts").is_none_or(Value::is_null) {
            m.insert("attempts".into(), Value::Array(vec![]));
        }
        if !m.contains_key("vocab") {
            return Err(invalid("vocab"));
        }
    }
    let (Some(Value::Array(sessions)), Some(Value::Array(attempts))) =
        (m.get("sessions"), m.get("attempts"))
    else {
        return Err(ParseBackupError::Invalid(None));
    };
    if let Some(i) = attempts.iter().position(|a| !is_attempt(a)) {
        return Err(invalid(&format!("attempts[{i}]")));
    }
    if let Some(i) = sessions.iter().position(|s| !is_session(s)) {
        return Err(invalid(&format!("sessions[{i}]")));
    }
    let vocab = match m.get("vocab") {
        None => None,
        Some(v) => {
            let o = v.as_object().ok_or_else(|| invalid("vocab"))?;
            let (Some(Value::Array(vs)), Some(Value::Array(va))) =
                (o.get("sessions"), o.get("attempts"))
            else {
                return Err(invalid("vocab"));
            };
            if let Some(i) = va.iter().position(|a| !is_vocab_attempt(a)) {
                return Err(invalid(&format!("vocab.attempts[{i}]")));
            }
            if let Some(i) = vs.iter().position(|s| !is_vocab_session(s)) {
                return Err(invalid(&format!("vocab.sessions[{i}]")));
            }
            Some(VocabRecords {
                sessions: vs
                    .iter()
                    .filter_map(|s| serde_json::from_value(s.clone()).ok())
                    .collect(),
                attempts: va
                    .iter()
                    .filter_map(|a| serde_json::from_value(a.clone()).ok())
                    .collect(),
            })
        }
    };
    Ok(BackupData {
        kind,
        exported_at: m
            .get("exportedAt")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        sessions: sessions
            .iter()
            .filter_map(|s| serde_json::from_value(s.clone()).ok())
            .collect(),
        attempts: attempts
            .iter()
            .filter_map(|a| serde_json::from_value(a.clone()).ok())
            .collect(),
        vocab,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct MergePlan<S, A> {
    /// 新しく足す記録
    pub new_sessions: Vec<S>,
    pub new_attempts: Vec<A>,
    /// すでにあった（id が同じ）件数
    pub duplicated_sessions: usize,
    pub duplicated_attempts: usize,
}

pub trait HasId {
    fn rec_id(&self) -> &str;
}

macro_rules! has_id {
    ($($t:ty),*) => { $(impl HasId for $t { fn rec_id(&self) -> &str { &self.id } })* };
}
has_id!(Session, Attempt, VocabSession, VocabAttempt);

fn pick<T: HasId + Clone>(have: &[T], add: &[T]) -> (Vec<T>, usize) {
    let mut ids: HashSet<String> = have.iter().map(|x| x.rec_id().to_string()).collect();
    let mut fresh = Vec::new();
    let mut dup = 0;
    for x in add {
        if ids.contains(x.rec_id()) {
            dup += 1;
        } else {
            ids.insert(x.rec_id().to_string());
            fresh.push(x.clone());
        }
    }
    (fresh, dup)
}

/// 統合の計画（仕様書 7.4）。id が同じものは同一として除く。上書きはしない
pub fn plan_merge<S: HasId + Clone, A: HasId + Clone>(
    cur_sessions: &[S],
    cur_attempts: &[A],
    in_sessions: &[S],
    in_attempts: &[A],
) -> MergePlan<S, A> {
    let (new_sessions, duplicated_sessions) = pick(cur_sessions, in_sessions);
    let (new_attempts, duplicated_attempts) = pick(cur_attempts, in_attempts);
    MergePlan {
        new_sessions,
        new_attempts,
        duplicated_sessions,
        duplicated_attempts,
    }
}
