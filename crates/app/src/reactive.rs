//! Memo・Effect・RwSignal の代わり（wasm を小さくするため）
//!
//! Leptos の Memo::new・Effect::new は渡した関数の型ごとに中身のコードが作られる。
//! ここでは関数を箱（Box<dyn Fn>）に入れてから渡すので、中身のコードは値の型ごとに1つで済む。
//! 動きは Memo::new(move |_| …)・Effect::new(move |_| …) と同じ。

use leptos::prelude::*;
use std::any::Any;
use std::marker::PhantomData;

/// Memo::new(move |_| f()) と同じ（Mm を返す）
pub fn memo<T>(f: impl Fn() -> T + Send + Sync + 'static) -> Mm<T>
where
    T: PartialEq + Send + Sync + 'static,
{
    Mm {
        inner: memo_erased(Box::new(move || ErasedEq(Box::new(f())))),
        ty: PhantomData,
    }
}

#[inline(never)]
fn memo_erased(f: Box<dyn Fn() -> ErasedEq + Send + Sync>) -> Memo<ErasedEq> {
    Memo::new(move |_| f())
}

/// 値の型を消したまま == で比べられる値（Memo の「同じなら知らせない」に使う）
trait DynVal: Any + Send + Sync {
    fn eq_dyn(&self, other: &dyn DynVal) -> bool;
    fn as_any(&self) -> &dyn Any;
}

impl<T: PartialEq + Send + Sync + 'static> DynVal for T {
    fn eq_dyn(&self, other: &dyn DynVal) -> bool {
        other.as_any().downcast_ref::<T>() == Some(self)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct ErasedEq(Box<dyn DynVal>);

impl PartialEq for ErasedEq {
    fn eq(&self, other: &Self) -> bool {
        self.0.eq_dyn(&*other.0)
    }
}

/// Memo<T> と同じように使う計算済みの値（memo で作る）。中身の型を消して Leptos の Memo に入れる
pub struct Mm<T> {
    inner: Memo<ErasedEq>,
    ty: PhantomData<fn() -> T>,
}

impl<T> Clone for Mm<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Mm<T> {}

#[inline(never)]
fn mm_with(m: Memo<ErasedEq>, track: bool, f: &mut dyn FnMut(&dyn Any)) {
    if track {
        m.with(|v| f(v.0.as_any()))
    } else {
        m.with_untracked(|v| f(v.0.as_any()))
    }
}

impl<T: Send + Sync + 'static> Mm<T> {
    fn with_impl<U>(&self, track: bool, f: impl FnOnce(&T) -> U) -> U {
        let mut f = Some(f);
        let mut out = None;
        mm_with(self.inner, track, &mut |v| {
            if let (Some(f), Some(v)) = (f.take(), v.downcast_ref::<T>()) {
                out = Some(f(v));
            }
        });
        out.unwrap()
    }

    pub fn with<U>(&self, f: impl FnOnce(&T) -> U) -> U {
        self.with_impl(true, f)
    }

    pub fn with_untracked<U>(&self, f: impl FnOnce(&T) -> U) -> U {
        self.with_impl(false, f)
    }

    pub fn track(&self) {
        self.inner.track()
    }
}

impl<T: Clone + Send + Sync + 'static> Mm<T> {
    pub fn get(&self) -> T {
        self.with(T::clone)
    }

    pub fn get_untracked(&self) -> T {
        self.with_untracked(T::clone)
    }
}

impl<T: Clone + Send + Sync + 'static> From<Mm<T>> for Signal<T> {
    fn from(m: Mm<T>) -> Self {
        Signal::derive(move || m.get())
    }
}

/// Effect::new(move |_| f()) と同じ
pub fn effect(f: impl FnMut() + 'static) -> Effect<LocalStorage> {
    effect_boxed(Box::new(f))
}

#[inline(never)]
fn effect_boxed(mut f: Box<dyn FnMut()>) -> Effect<LocalStorage> {
    Effect::new(move |_| f())
}

// ---- RwSignal の代わり ----

type Erased = Box<dyn Any + Send + Sync>;

/// RwSignal<T> と同じように使う signal。中身を Box<dyn Any> にして Leptos の RwSignal に入れるので、
/// Leptos の中身のコード（読み書き・追跡）が値の型ごとに増えない
pub struct Rw<T> {
    inner: RwSignal<Erased>,
    ty: PhantomData<fn() -> T>,
}

impl<T> Clone for Rw<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Rw<T> {}

#[inline(never)]
fn rw_new(v: Erased) -> RwSignal<Erased> {
    RwSignal::new(v)
}

#[inline(never)]
fn rw_with(s: RwSignal<Erased>, track: bool, f: &mut dyn FnMut(&(dyn Any + Send + Sync))) {
    if track {
        s.with(|v| f(v.as_ref()))
    } else {
        s.with_untracked(|v| f(v.as_ref()))
    }
}

#[inline(never)]
fn rw_update(s: RwSignal<Erased>, f: &mut dyn FnMut(&mut (dyn Any + Send + Sync))) {
    s.update(|v| f(v.as_mut()))
}

#[inline(never)]
fn rw_set(s: RwSignal<Erased>, v: Erased) {
    s.set(v)
}

#[inline(never)]
fn rw_try_set(s: RwSignal<Erased>, v: Erased) -> Option<Erased> {
    s.try_set(v)
}

impl<T: Send + Sync + 'static> Rw<T> {
    pub fn new(v: T) -> Self {
        Rw {
            inner: rw_new(Box::new(v)),
            ty: PhantomData,
        }
    }

    fn with_impl<U>(&self, track: bool, f: impl FnOnce(&T) -> U) -> U {
        let mut f = Some(f);
        let mut out = None;
        rw_with(self.inner, track, &mut |v| {
            if let (Some(f), Some(v)) = (f.take(), v.downcast_ref::<T>()) {
                out = Some(f(v));
            }
        });
        out.unwrap()
    }

    pub fn with<U>(&self, f: impl FnOnce(&T) -> U) -> U {
        self.with_impl(true, f)
    }

    pub fn with_untracked<U>(&self, f: impl FnOnce(&T) -> U) -> U {
        self.with_impl(false, f)
    }

    pub fn update(&self, f: impl FnOnce(&mut T)) {
        let mut f = Some(f);
        rw_update(self.inner, &mut |v| {
            if let (Some(f), Some(v)) = (f.take(), v.downcast_mut::<T>()) {
                f(v);
            }
        });
    }

    pub fn set(&self, v: T) {
        rw_set(self.inner, Box::new(v))
    }

    /// 消えた signal には入れず、値を返す（RwSignal::try_set と同じ）
    pub fn try_set(&self, v: T) -> Option<T> {
        rw_try_set(self.inner, Box::new(v)).map(|b| *b.downcast::<T>().ok().unwrap())
    }

    pub fn track(&self) {
        self.inner.track()
    }
}

impl<T: Clone + Send + Sync + 'static> Rw<T> {
    pub fn get(&self) -> T {
        self.with(T::clone)
    }

    pub fn get_untracked(&self) -> T {
        self.with_untracked(T::clone)
    }
}

impl<T: Clone + Send + Sync + 'static> From<Rw<T>> for Signal<T> {
    fn from(r: Rw<T>) -> Self {
        Signal::derive(move || r.get())
    }
}
