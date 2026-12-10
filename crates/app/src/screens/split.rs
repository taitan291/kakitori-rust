//! 画面のコードを2つの wasm に分ける（本番のビルド、scripts/build-release.sh の `--cfg kakitori_split`）。
//! 最初に読む wasm にはトップ・漢字のホーム・英単語のホームだけを入れ、ほかの画面（出題・採点・一覧・統計・設定など）は
//! 別の wasm（rest）にして、ページを読み終えたあとで読んでおく。最初に読む量が減るぶん、起動が速くなる。
//! まだ読み込めていない画面を開いたときは、データの読み込みと同じ「読み込み中…」を出して待つ。
//! 分けないビルド（trunk serve・trunk build）では、すべての画面をその場で作る。

use leptos::prelude::*;

use super::{kanji, vocab};
use crate::components::LoadGate;
use crate::global;
use crate::reactive::{Rw, memo};
use crate::state::router::Route;

/// 最初に読む wasm に入れる画面か（トップは App が直接出す）
fn is_first(r: Route) -> bool {
    matches!(r, Route::Top | Route::Home | Route::En)
}

/// 分けたほうの画面を作る
fn build(r: Route) -> AnyView {
    if r.is_vocab() {
        vocab::screen(r)
    } else {
        kanji::screen(r)
    }
}

#[derive(Clone, Copy)]
struct Rest {
    loaded: Rw<bool>,
    loading: Rw<bool>,
    /// 読み込めなかったときの説明
    error: Rw<String>,
}

global!(
    fn rest() -> Rest {
        Rest {
            loaded: Rw::new(!cfg!(kakitori_split)),
            loading: Rw::new(false),
            error: Rw::new(String::new()),
        }
    }
);

#[cfg(kakitori_split)]
mod imp {
    use leptos::prelude::AnyView;
    use leptos::wasm_split::SplitLoaderError;

    use crate::state::router::Route;

    #[leptos::wasm_split::wasm_split(
        rest,
        wasm_split_path = ::leptos::wasm_split,
        preload(preload),
        fallible
    )]
    fn view_of(r: Route) -> Result<AnyView, SplitLoaderError> {
        Ok(super::build(r))
    }

    /// 読み込み済みなら、その場で作る（読み込み済みのときは待たずに終わる）
    pub fn now(r: Route) -> Option<AnyView> {
        use futures::FutureExt;
        view_of(r).now_or_never().and_then(Result::ok)
    }

    pub async fn load() -> bool {
        preload().await.is_ok()
    }
}

#[cfg(not(kakitori_split))]
mod imp {
    use leptos::prelude::AnyView;

    use crate::state::router::Route;

    pub fn now(r: Route) -> Option<AnyView> {
        Some(super::build(r))
    }

    pub async fn load() -> bool {
        true
    }
}

/// 分けたほうの wasm を読む（読み込み中・読み込み済みなら何もしない）。読めなかったときは、次に開いたときに読み直す
pub fn prefetch() {
    let s = rest();
    if s.loaded.get_untracked() || s.loading.get_untracked() {
        return;
    }
    s.loading.set(true);
    crate::state::spawn(async move {
        let ok = imp::load().await;
        s.loading.set(false);
        if ok {
            s.loaded.set(true);
        } else {
            s.error.set("画面のプログラムを読み込めませんでした".into());
        }
    });
}

/// 画面を作る（トップ以外）
pub fn screen(r: Route) -> AnyView {
    if is_first(r) {
        return if r.is_vocab() {
            vocab::home()
        } else {
            kanji::home()
        };
    }
    let s = rest();
    if s.loaded.get_untracked() {
        // 読み込み済みならその場で作る（ふつうはこちら）
        if let Some(v) = imp::now(r) {
            return v;
        }
    }
    s.error.set(String::new());
    prefetch();
    let ready = memo(move || s.loaded.get());
    view! {
        <LoadGate error=move || s.error.get() error_title="画面を開けませんでした" ready=ready>
            {move || imp::now(r).unwrap_or_else(|| ().into_any())}
        </LoadGate>
    }
    .into_any()
}
