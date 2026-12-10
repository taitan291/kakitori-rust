//! Memo・Effect を作る小さな関数（wasm を小さくするため）
//!
//! Leptos の Memo::new・Effect::new は渡した関数の型ごとに中身のコードが作られる。
//! ここでは関数を箱（Box<dyn Fn>）に入れてから渡すので、中身のコードは値の型ごとに1つで済む。
//! 動きは Memo::new(move |_| …)・Effect::new(move |_| …) と同じ。

use leptos::prelude::*;

/// Memo::new(move |_| f()) と同じ
pub fn memo<T>(f: impl Fn() -> T + Send + Sync + 'static) -> Memo<T>
where
    T: PartialEq + Send + Sync + 'static,
{
    memo_boxed(Box::new(f))
}

#[inline(never)]
fn memo_boxed<T>(f: Box<dyn Fn() -> T + Send + Sync>) -> Memo<T>
where
    T: PartialEq + Send + Sync + 'static,
{
    Memo::new(move |_| f())
}

/// Effect::new(move |_| f()) と同じ
pub fn effect(f: impl FnMut() + 'static) -> Effect<LocalStorage> {
    effect_boxed(Box::new(f))
}

#[inline(never)]
fn effect_boxed(mut f: Box<dyn FnMut()>) -> Effect<LocalStorage> {
    Effect::new(move |_| f())
}
