//! 統計データをJSONで書き出す（仕様書 7.3）。漢字と英単語は別のファイル

use kakitori_core::backup::{BackupKind, backup_file_name, kanji_backup_json, vocab_backup_json};
use kakitori_core::platform::now_ms;
use kakitori_core::settings::{LAST_EXPORT_KANJI_KEY, LAST_EXPORT_VOCAB_KEY};
use kakitori_core::time::{local_date, to_local_iso};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

use super::kanji::history;
use super::vocab::vocab_history;
use crate::dom::{document, download_blob, sleep, text_file, user_agent, window};

fn last_export_key(kind: BackupKind) -> &'static str {
    match kind {
        BackupKind::Kanji => LAST_EXPORT_KANJI_KEY,
        BackupKind::Vocab => LAST_EXPORT_VOCAB_KEY,
    }
}

/// 最後にJSONを書き出した日時（ミリ秒）
pub fn last_export_at(kind: BackupKind) -> Option<f64> {
    let v = crate::dom::read_local(last_export_key(kind))?;
    kakitori_core::platform::parse_date_ms(&v)
}

fn set_last_export_at(kind: BackupKind, ms: f64) {
    crate::dom::write_local(
        last_export_key(kind),
        Some(&kakitori_core::platform::utc_iso(ms)),
    );
}

fn backup_file(kind: BackupKind, now: f64) -> Option<web_sys::File> {
    let at = to_local_iso(now);
    let json = match kind {
        BackupKind::Kanji => {
            let h = history();
            h.sessions
                .with_untracked(|s| h.attempts.with_untracked(|a| kanji_backup_json(s, a, &at)))
        }
        BackupKind::Vocab => {
            let h = vocab_history();
            h.sessions
                .with_untracked(|s| h.attempts.with_untracked(|a| vocab_backup_json(s, a, &at)))
        }
    };
    text_file(
        &json,
        &backup_file_name(kind, &local_date(now)),
        "application/json",
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportResult {
    Shared,
    Downloaded,
    Cancelled,
}

/// iPad では共有シート（「ファイル」に保存、AirDrop）を使い、使えないときはダウンロードにする。
/// kinds が2つなら、共有シートには2つのファイルを一度に渡す
pub async fn export_backup(kinds: &[BackupKind]) -> ExportResult {
    // 共有シートはタップ直後でないと開けないので、ふだんは起動時に読み込み済みのものを使う
    if kinds.contains(&BackupKind::Vocab) && !vocab_history().loaded.get_untracked() {
        let _ = vocab_history().load().await;
    }
    let now = now_ms();
    let files: Vec<web_sys::File> = kinds.iter().filter_map(|k| backup_file(*k, now)).collect();
    let done = || kinds.iter().for_each(|k| set_last_export_at(*k, now));

    let nav = window().navigator();
    let arr = js_sys::Array::new();
    for f in &files {
        arr.push(f);
    }
    let data = web_sys::ShareData::new();
    data.set_files(&arr);
    let can_share = js_sys::Reflect::has(&nav, &"canShare".into()).unwrap_or(false)
        && nav.can_share_with_data(&data);
    let ua = user_agent();
    let apple = ua.contains("iPad") || ua.contains("iPhone") || ua.contains("Macintosh");
    let touch = js_sys::Reflect::has(&document(), &"ontouchend".into()).unwrap_or(false);
    if can_share && apple && touch {
        let names: Vec<String> = files.iter().map(|f| f.name()).collect();
        data.set_title(&names.join("、"));
        match JsFuture::from(nav.share_with_data(&data)).await {
            Ok(_) => {
                done();
                return ExportResult::Shared;
            }
            Err(e) => {
                if e.dyn_ref::<web_sys::DomException>()
                    .is_some_and(|d| d.name() == "AbortError")
                {
                    return ExportResult::Cancelled;
                }
                // 共有に失敗したらダウンロードにする
            }
        }
    }
    for (i, f) in files.iter().enumerate() {
        // 続けてダウンロードすると、ブラウザが2つ目を止めることがあるので少し空ける
        if i > 0 {
            sleep(300).await;
        }
        download_blob(f, &f.name());
    }
    done();
    ExportResult::Downloaded
}
