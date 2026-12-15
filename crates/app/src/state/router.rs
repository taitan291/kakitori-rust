//! 小さなハッシュルーター（設計計画書 2章）。#/setup などを画面の名前に対応させる

use crate::reactive::Rw;

use crate::dom::{location_hash, window};
use crate::global;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Route {
    /// トップ（漢字か英単語かを選ぶ）。#/
    Top,
    /// 漢字のホーム。#/kanji
    Home,
    Setup,
    Review,
    Practice,
    Answer,
    Grading,
    Result,
    Stats,
    List,
    Settings,
    Trial,
    /// 英単語（仕様書 13章）。#/en、#/en/list など
    En,
    EnList,
    EnStats,
    EnStudy,
    EnWrite,
    EnSheet,
    EnGrade,
    EnResult,
}

const NAMES: &[(Route, &str)] = &[
    (Route::Setup, "setup"),
    (Route::Review, "review"),
    (Route::Practice, "practice"),
    (Route::Answer, "answer"),
    (Route::Grading, "grading"),
    (Route::Result, "result"),
    (Route::Stats, "stats"),
    (Route::List, "list"),
    (Route::Settings, "settings"),
    (Route::Trial, "trial"),
    (Route::En, "en"),
    (Route::EnList, "en/list"),
    (Route::EnStats, "en/stats"),
    (Route::EnStudy, "en/study"),
    (Route::EnWrite, "en/write"),
    (Route::EnSheet, "en/sheet"),
    (Route::EnGrade, "en/grade"),
    (Route::EnResult, "en/result"),
];

impl Route {
    /// 英単語の画面か
    pub fn is_vocab(self) -> bool {
        matches!(
            self,
            Route::En
                | Route::EnList
                | Route::EnStats
                | Route::EnStudy
                | Route::EnWrite
                | Route::EnSheet
                | Route::EnGrade
                | Route::EnResult
        )
    }

    pub fn parse(hash: &str) -> Route {
        let h = hash.strip_prefix('#').unwrap_or(hash);
        let h = h.strip_prefix('/').unwrap_or(h);
        let h = h.split('?').next().unwrap_or("");
        let parts: Vec<&str> = h.split('/').filter(|s| !s.is_empty()).collect();
        let first = parts.first().copied().unwrap_or("");
        if first.is_empty() {
            return Route::Top;
        }
        if first == "kanji" {
            return Route::Home;
        }
        let name = match (first, parts.get(1)) {
            ("en", Some(second)) => format!("en/{second}"),
            _ => first.to_string(),
        };
        NAMES
            .iter()
            .find(|(_, n)| *n == name)
            .map(|(r, _)| *r)
            .unwrap_or(Route::Top)
    }

    pub fn hash(self) -> String {
        match self {
            Route::Top => "#/".into(),
            Route::Home => "#/kanji".into(),
            r => format!(
                "#/{}",
                NAMES
                    .iter()
                    .find(|(x, _)| *x == r)
                    .map(|(_, n)| *n)
                    .unwrap_or("")
            ),
        }
    }
}

global!(
    fn route_signal() -> Rw<Route> {
        Rw::new(Route::parse(&location_hash()))
    }
);

/// 今の画面（追跡する）
pub fn current() -> Route {
    route_signal().get()
}

pub fn current_untracked() -> Route {
    route_signal().get_untracked()
}

/// 今の画面を変える。同じ画面なら何もしない（画面を作り直さない）
fn set_route(route: Route) {
    let sig = route_signal();
    if sig.get_untracked() != route {
        sig.set(route);
    }
}

/// 画面を移る。replace なら履歴を増やさない
pub fn go(route: Route, replace: bool) {
    let hash = route.hash();
    if replace {
        if let Ok(h) = window().history() {
            let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&hash));
        }
    } else {
        let _ = window().location().set_hash(&hash);
    }
    set_route(route);
}

/// ハッシュが変わったら画面を合わせる（main で1回だけ呼ぶ）
pub fn listen() {
    // アプリが動くあいだずっと使うので外さない（root の下で付ける）
    crate::state::root().with(|| {
        crate::view::listen(
            &window(),
            "hashchange",
            Box::new(|_| set_route(Route::parse(&location_hash()))),
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_hash() {
        assert_eq!(Route::parse(""), Route::Top);
        assert_eq!(Route::parse("#/"), Route::Top);
        assert_eq!(Route::parse("#/kanji"), Route::Home);
        assert_eq!(Route::parse("#/en/list?x=1"), Route::EnList);
        assert_eq!(Route::parse("#/en"), Route::En);
        assert_eq!(Route::parse("#/nope"), Route::Top);
        assert_eq!(Route::parse("#/top"), Route::Top);
        for (r, _) in NAMES {
            assert_eq!(Route::parse(&r.hash()), *r);
        }
    }
}
