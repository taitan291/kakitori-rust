//! 英語の読み上げ（ブラウザの Web Speech API の speechSynthesis。仕様書 13.1）。
//! 声は端末（OS）のもの。アメリカ英語（en-US）の声を選び、端末の中にある声（オフラインでも鳴る）を優先する。
//! 読み上げに対応していないブラウザでは can_speak() が false になり、ボタンを出さない

use std::cell::RefCell;

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{SpeechSynthesis, SpeechSynthesisUtterance, SpeechSynthesisVoice};

use crate::dom::window;

const LANG: &str = "en-US";
/// 聞き取りやすい声（端末の中にあるもの）。上ほど優先
const PREFERRED: [&str; 7] = [
    "Samantha",
    "Ava",
    "Allison",
    "Susan",
    "Microsoft Aria",
    "Microsoft Jenny",
    "Microsoft Zira",
];

/// 読み上げの声のうち、選ぶのに使うところ
pub struct VoiceLike<'a> {
    pub name: &'a str,
    pub lang: &'a str,
    pub local_service: bool,
}

fn norm(lang: &str) -> String {
    lang.replacen('_', "-", 1).to_lowercase()
}

/// アメリカ英語の声を1つ選ぶ（位置を返す）。en-US の声を、端末の中にある・聞き取りやすい名前の順に選ぶ。
/// en-US がなければほかの英語、英語の声がなければ None（ブラウザに任せる）
pub fn pick_voice(voices: &[VoiceLike]) -> Option<usize> {
    let us: Vec<usize> = (0..voices.len())
        .filter(|&i| norm(voices[i].lang) == "en-us")
        .collect();
    let pool: Vec<usize> = if !us.is_empty() {
        us
    } else {
        (0..voices.len())
            .filter(|&i| norm(voices[i].lang).starts_with("en"))
            .collect()
    };
    let rank = |i: usize| {
        let v = &voices[i];
        let p = PREFERRED
            .iter()
            .position(|p| v.name.starts_with(p))
            .unwrap_or(PREFERRED.len());
        (if v.local_service { 0 } else { 100 }) + p
    };
    // 安定した並べ替えで最初のもの（同じ順位なら一覧の前のもの）
    pool.into_iter().min_by_key(|&i| (rank(i), i))
}

thread_local! {
    static VOICE: RefCell<Option<SpeechSynthesisVoice>> = const { RefCell::new(None) };
}

fn synth() -> Option<SpeechSynthesis> {
    let w = window();
    if !js_sys::Reflect::has(&w, &"speechSynthesis".into()).unwrap_or(false) {
        return None;
    }
    w.speech_synthesis().ok()
}

fn load_voice() {
    let Some(s) = synth() else { return };
    let list: Vec<SpeechSynthesisVoice> = s
        .get_voices()
        .iter()
        .filter_map(|v| v.dyn_into::<SpeechSynthesisVoice>().ok())
        .collect();
    let names: Vec<(String, String, bool)> = list
        .iter()
        .map(|v| (v.name(), v.lang(), v.local_service()))
        .collect();
    let likes: Vec<VoiceLike> = names
        .iter()
        .map(|(n, l, s)| VoiceLike {
            name: n,
            lang: l,
            local_service: *s,
        })
        .collect();
    let v = pick_voice(&likes).map(|i| list[i].clone());
    VOICE.with(|c| *c.borrow_mut() = v);
}

/// 声の一覧は少し遅れて届くことがあるので、届いたら選び直す。読み上げのボタンを最初に作るときに1回だけ呼ぶ
/// （読み上げの処理を最初に読む wasm に入れないため）
pub fn init() {
    thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let Some(s) = synth() else { return };
    load_voice();
    let f = Closure::<dyn FnMut()>::new(load_voice);
    let _ = s.add_event_listener_with_callback("voiceschanged", f.as_ref().unchecked_ref());
    f.forget();
}

/// この端末で読み上げができるか
pub fn can_speak() -> bool {
    synth().is_some()
        && js_sys::Reflect::has(&window(), &"SpeechSynthesisUtterance".into()).unwrap_or(false)
}

/// 英語を読み上げる。読んでいる途中なら止めてから読む。
/// iPhone・iPad では、ボタンを押したときに呼ぶ必要がある（勝手には鳴らせない）
pub fn speak(text: &str) {
    let Some(s) = synth() else { return };
    if text.trim().is_empty() {
        return;
    }
    if VOICE.with(|c| c.borrow().is_none()) {
        load_voice();
    }
    s.cancel();
    let Ok(u) = SpeechSynthesisUtterance::new_with_text(text) else {
        return;
    };
    VOICE.with(|c| {
        let v = c.borrow();
        u.set_lang(&v.as_ref().map(|v| v.lang()).unwrap_or_else(|| LANG.into()));
        if let Some(v) = v.as_ref() {
            u.set_voice(Some(v));
        }
    });
    u.set_rate(0.9);
    s.speak(&u);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_us_voice() {
        let v = |name, lang, local_service| VoiceLike {
            name,
            lang,
            local_service,
        };
        let voices = [
            v("Daniel", "en-GB", true),
            v("Google US English", "en-US", false),
            v("Samantha", "en_US", true),
        ];
        assert_eq!(pick_voice(&voices), Some(2));
        let voices = [v("Daniel", "en-GB", true), v("Kyoko", "ja-JP", true)];
        assert_eq!(pick_voice(&voices), Some(0));
        assert_eq!(pick_voice(&[v("Kyoko", "ja-JP", true)]), None);
    }
}
