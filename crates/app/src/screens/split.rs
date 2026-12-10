//! 画面のコードを分ける（本番のビルド、scripts/build-release.sh の `--cfg kakitori_split`）。
//! 最初に読む wasm にはトップと漢字のホームだけを入れ、英単語のホーム（vhome）と、ほかの画面（rest。出題・採点・
//! 一覧・統計・設定など）は別の wasm にして、ページを読み終えたあとで読んでおく。最初に読む量が減るぶん、起動が速くなる。
//! 英単語の画面で開いたときは、index.html が英単語のホームの wasm を最初から取りはじめる（crates/build/src/split.rs）。
//! まだ読み込めていない画面を開いたときは、データの読み込みと同じ「読み込み中…」を出して待つ。
//! 分けないビルド（trunk serve・trunk build）では、すべての画面をその場で作る。

use leptos::prelude::*;

use super::{kanji, vocab};
use crate::components::LoadGate;
use crate::global;
use crate::reactive::{Rw, memo};
use crate::state::router::Route;

/// 分けたほうの画面を作る（英単語のホームとトップ・漢字のホームのほか）
fn build(r: Route) -> AnyView {
    if r.is_vocab() {
        vocab::screen(r)
    } else {
        kanji::screen(r)
    }
}

/// 分けた wasm の1つ
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// 英単語のホーム
    VocabHome,
    /// ほかの画面
    Rest,
}

#[derive(Clone, Copy)]
struct Part {
    loaded: Rw<bool>,
    loading: Rw<bool>,
    /// 読み込めなかったときの説明
    error: Rw<String>,
}

fn new_part() -> Part {
    Part {
        loaded: Rw::new(!cfg!(kakitori_split)),
        loading: Rw::new(false),
        error: Rw::new(String::new()),
    }
}

global!(
    fn vocab_home() -> Part {
        new_part()
    }
);

global!(
    fn rest() -> Part {
        new_part()
    }
);

fn part(k: Kind) -> Part {
    match k {
        Kind::VocabHome => vocab_home(),
        Kind::Rest => rest(),
    }
}

/// 最初に読む wasm にない画面なら、どの wasm にあるか（トップは App が直接出す）
fn kind_of(r: Route) -> Option<Kind> {
    match r {
        Route::Top | Route::Home => None,
        Route::En => Some(Kind::VocabHome),
        _ => Some(Kind::Rest),
    }
}

#[cfg(kakitori_split)]
mod imp {
    use futures::FutureExt;
    use leptos::prelude::AnyView;
    use leptos::wasm_split::SplitLoaderError;

    use super::Kind;
    use crate::state::router::Route;

    #[leptos::wasm_split::wasm_split(
        vhome,
        wasm_split_path = ::leptos::wasm_split,
        preload(preload_vhome),
        fallible
    )]
    fn vocab_home() -> Result<AnyView, SplitLoaderError> {
        Ok(super::vocab::home())
    }

    #[leptos::wasm_split::wasm_split(
        rest,
        wasm_split_path = ::leptos::wasm_split,
        preload(preload_rest),
        fallible
    )]
    fn rest(r: Route) -> Result<AnyView, SplitLoaderError> {
        Ok(super::build(r))
    }

    /// 読み込み済みなら、その場で作る（読み込み済みのときは待たずに終わる）
    pub fn now(r: Route) -> Option<AnyView> {
        let v = if r == Route::En {
            vocab_home().now_or_never()
        } else {
            rest(r).now_or_never()
        };
        v.and_then(Result::ok)
    }

    pub async fn load(k: Kind) -> bool {
        match k {
            Kind::VocabHome => preload_vhome().await.is_ok(),
            Kind::Rest => preload_rest().await.is_ok(),
        }
    }
}

#[cfg(not(kakitori_split))]
mod imp {
    use leptos::prelude::AnyView;

    use super::Kind;
    use crate::state::router::Route;

    pub fn now(r: Route) -> Option<AnyView> {
        Some(if r == Route::En {
            super::vocab::home()
        } else {
            super::build(r)
        })
    }

    pub async fn load(_: Kind) -> bool {
        true
    }
}

/// 分けた wasm の1つを読む（読み込み中・読み込み済みなら何もしない）。読めなかったときは、次に開いたときに読み直す
fn load(k: Kind) {
    let p = part(k);
    if p.loaded.get_untracked() || p.loading.get_untracked() {
        return;
    }
    p.loading.set(true);
    crate::state::spawn(async move {
        let ok = imp::load(k).await;
        p.loading.set(false);
        if ok {
            p.loaded.set(true);
        } else {
            p.error.set("画面のプログラムを読み込めませんでした".into());
        }
    });
}

/// 開いた画面が分けた wasm にあるなら、データを読むのと同時に読みはじめる（起動のとき）
pub fn start(r: Route) {
    if let Some(k) = kind_of(r) {
        load(k);
    }
}

/// 分けた wasm を全部読んでおく
pub fn prefetch() {
    load(Kind::VocabHome);
    load(Kind::Rest);
}

/// 画面を作る（トップ以外）
pub fn screen(r: Route) -> AnyView {
    let Some(k) = kind_of(r) else {
        return kanji::home();
    };
    let p = part(k);
    if p.loaded.get_untracked() {
        // 読み込み済みならその場で作る（ふつうはこちら）
        if let Some(v) = imp::now(r) {
            return v;
        }
    }
    p.error.set(String::new());
    load(k);
    let ready = memo(move || p.loaded.get());
    view! {
        <LoadGate error=move || p.error.get() error_title="画面を開けませんでした" ready=ready>
            {move || imp::now(r).unwrap_or_else(|| ().into_any())}
        </LoadGate>
    }
    .into_any()
}
