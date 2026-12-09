//! 端末ごとの設定（localStorage）。漢字の設定・ペンの設定と、英単語の設定

use kakitori_core::settings::{SETTINGS_KEY, Settings, VOCAB_SETTINGS_KEY, VocabSettings};
use leptos::prelude::*;

use crate::dom::{read_local, write_local};
use crate::global;

global!(
    pub fn settings() -> RwSignal<Settings> {
        RwSignal::new(Settings::parse(read_local(SETTINGS_KEY).as_deref()))
    }
);

/// 設定を変えて保存する
pub fn update_settings(f: impl FnOnce(&mut Settings)) {
    let s = settings();
    s.update(f);
    write_local(
        SETTINGS_KEY,
        Some(&s.with_untracked(Settings::to_json_string)),
    );
}

global!(
    pub fn vocab_settings() -> RwSignal<VocabSettings> {
        RwSignal::new(VocabSettings::parse(
            read_local(VOCAB_SETTINGS_KEY).as_deref(),
        ))
    }
);

pub fn update_vocab_settings(f: impl FnOnce(&mut VocabSettings)) {
    let s = vocab_settings();
    s.update(f);
    write_local(
        VOCAB_SETTINGS_KEY,
        Some(&s.with_untracked(VocabSettings::to_json_string)),
    );
}
