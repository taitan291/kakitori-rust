//! 画面のコードを分ける（本番のビルド、scripts/build-release.sh の `--cfg kakitori_split`）。
//! 最初に読む wasm にはトップと漢字のホームだけを入れ、英単語のホーム（vhome）と、ほかの画面（rest。出題・採点・
//! 一覧・統計・設定など）は別の wasm にして、ページを読み終えたあとで読んでおく。最初に読む量が減るぶん、起動が速くなる。
//! 英単語の画面で開いたときは、index.html が英単語のホームの wasm を最初から取りはじめる（crates/build/src/split.rs）。
//! まだ読み込めていない画面を開いたときは、データの読み込みと同じ「読み込み中…」を出して待つ。
//! 分けないビルド（trunk serve・trunk build）では、すべての画面をその場で作る。

use super::{kanji, vocab};
use crate::components::load_gate;
use crate::global;
use crate::reactive::{Rw, memo};
use crate::state::router::Route;
use crate::view::View;

/// 分けたほうの画面を作る（英単語のホームとトップ・漢字のホームのほか）
fn build(r: Route) -> View {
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
    use wasm_split_helpers::SplitLoaderError;

    use super::Kind;
    use crate::reactive::Rw;
    use crate::state::router::Route;
    use crate::view::View;

    #[wasm_split_helpers::wasm_split(
        vhome,
        wasm_split_path = ::wasm_split_helpers,
        preload(preload_vhome),
        fallible
    )]
    fn vocab_home() -> Result<View, SplitLoaderError> {
        Ok(super::vocab::home())
    }

    #[wasm_split_helpers::wasm_split(
        rest,
        wasm_split_path = ::wasm_split_helpers,
        preload(preload_rest),
        fallible
    )]
    fn rest(r: Route) -> Result<View, SplitLoaderError> {
        Ok(super::build(r))
    }

    #[wasm_split_helpers::wasm_split(rest, wasm_split_path = ::wasm_split_helpers, fallible)]
    fn vocab_start(a: super::vocab::start::HomeStart) -> Result<(), SplitLoaderError> {
        super::vocab::start::start_from_home(a);
        Ok(())
    }

    #[wasm_split_helpers::wasm_split(vhome, wasm_split_path = ::wasm_split_helpers, fallible)]
    fn vocab_load(error: Rw<String>) -> Result<(), SplitLoaderError> {
        crate::state::spawn(super::vocab::load(error));
        Ok(())
    }

    /// 英単語のデータと記録を読みはじめる（英単語のホームの wasm を読んでから）
    pub async fn load_vocab(error: Rw<String>) -> bool {
        vocab_load(error).await.is_ok()
    }

    /// 英単語のホームで選んだモードを始める（ほかの画面の wasm を読んでから）
    pub async fn start_vocab(a: super::vocab::start::HomeStart) -> bool {
        vocab_start(a).await.is_ok()
    }

    /// 読み込み済みなら、その場で作る（読み込み済みのときは待たずに終わる）
    pub fn now(r: Route) -> Option<View> {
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
use wasm_split_helpers as _;

#[cfg(not(kakitori_split))]
mod imp {
    use super::Kind;
    use crate::state::router::Route;
    use crate::view::View;

    pub fn now(r: Route) -> Option<View> {
        Some(if r == Route::En {
            super::vocab::home()
        } else {
            super::build(r)
        })
    }

    pub async fn load(_: Kind) -> bool {
        true
    }

    pub async fn start_vocab(a: super::vocab::start::HomeStart) -> bool {
        super::vocab::start::start_from_home(a);
        true
    }

    pub async fn load_vocab(error: crate::reactive::Rw<String>) -> bool {
        crate::state::spawn(super::vocab::load(error));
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

/// 英単語のデータと記録を読みはじめる。読む処理は英単語のホームの wasm にある（最初に読む wasm を小さくする）
pub fn vocab_load(error: Rw<String>) {
    // 分けた関数は関数ごとに読み込みの状態を持つので、画面を作る関数のほうも読んでおく（loaded はそちらで立てる）
    load(Kind::VocabHome);
    crate::state::spawn(async move {
        if !imp::load_vocab(error).await {
            error.set("画面のプログラムを読み込めませんでした".into());
        }
    });
}

/// 英単語のホームで選んだモードを始める。紙面を作って始めるところは、ほかの画面と同じ wasm にある
pub fn vocab_start(a: vocab::start::HomeStart) {
    load(Kind::Rest);
    crate::state::spawn(async move {
        if !imp::start_vocab(a).await {
            rest()
                .error
                .set("画面のプログラムを読み込めませんでした".into());
        }
    });
}

/// 画面を作る（トップ以外）
pub fn screen(r: Route) -> View {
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
    load_gate(
        move || p.error.get(),
        "画面を開けませんでした",
        move || ready.get(),
        move || imp::now(r).unwrap_or(View::None),
    )
}
