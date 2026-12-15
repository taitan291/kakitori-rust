//! 画面の状態（前の版の src/state）。どれも画面をまたいで1つだけの値で、
//! アプリ全体の持ち主（root）の下に作るので、画面を閉じても消えない

pub mod data;
pub mod export;
pub mod kanji;
pub mod launcher;
pub mod pwa;
pub mod quiz;
pub mod router;
pub mod settings;
pub mod speech;
pub mod vocab;

use std::cell::OnceCell;
use std::future::Future;

use crate::reactive::Owner;

thread_local! {
    static ROOT: OnceCell<Owner> = const { OnceCell::new() };
}

/// アプリ全体の持ち主。main で画面を作る前に呼ぶ
pub fn init_root() {
    ROOT.with(|r| {
        r.get_or_init(Owner::new_root);
    });
}

pub fn root() -> Owner {
    ROOT.with(|r| *r.get_or_init(Owner::new_root))
}

/// 画面をまたいで1つだけの値を作る関数を定義する（はじめて使うときに root の下で作る）
#[macro_export]
macro_rules! global {
    ($(#[$m:meta])* $vis:vis fn $f:ident() -> $ty:ty $init:block) => {
        $(#[$m])*
        $vis fn $f() -> $ty {
            thread_local! {
                static CELL: ::std::cell::OnceCell<$ty> = const { ::std::cell::OnceCell::new() };
            }
            if let Some(v) = CELL.with(|c| c.get().copied()) {
                return v;
            }
            let v: $ty = $crate::state::root().with(|| $init);
            CELL.with(|c| {
                let _ = c.set(v);
            });
            v
        }
    };
}

/// データの読み込みの状態
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LoadStatus {
    #[default]
    Idle,
    Loading,
    Ready,
    Error(String),
}

/// 非同期の処理を始める（画面の持ち主とは関係なく最後まで動く）
pub fn spawn(f: impl Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(f);
}
