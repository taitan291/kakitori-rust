//! 小さな反応の仕組み（Leptos の RwSignal・Memo・Effect・StoredValue・Owner の代わり）
//!
//! - Rw（読み書きできる値）・Mm（計算した値）・effect（値が変わったら動く処理）・StoredValue（追跡しない値）は
//!   どれも Copy できる番号で、中身は1つの表（thread_local）に置く。
//! - 値を読んだ effect・Mm を覚えておき、Rw を書きかえたらそれらを動かし直す。Mm は値が同じなら先へ知らせない。
//! - effect と Owner は「持ち主」になる。持ち主の下で作ったものは、持ち主を片付けるときに一緒に片付ける
//!   （effect は動かし直す前に、前回作ったものを片付ける）。画面を出るときは画面の Owner を片付ける。
//! - Leptos と違い、effect は作ったときと値が変わったときに、その場で（同期して）動く。
//!
//! 中身の型ごとにコードが増えないよう、表の操作は Box<dyn Any> のまま行い、型を戻すのは入口だけにする。

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::marker::PhantomData;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Id {
    idx: u32,
    ver: u32,
}

type Val = Rc<RefCell<Box<dyn Any>>>;
type Compute = Rc<dyn Fn() -> Box<dyn Any>>;
type Eq = fn(&dyn Any, &dyn Any) -> bool;
type Run = Rc<RefCell<Box<dyn FnMut()>>>;

#[derive(Default)]
struct Node {
    ver: u32,
    live: bool,
    value: Option<Val>,
    /// Mm の計算と、前の値と同じかの判定
    compute: Option<(Compute, Eq)>,
    /// effect の処理
    run: Option<Run>,
    /// この値を読んだ effect・Mm
    subs: Vec<Id>,
    /// この effect・Mm が読んだ値
    sources: Vec<Id>,
    parent: Option<Id>,
    children: Vec<Id>,
    cleanups: Vec<Box<dyn FnOnce()>>,
}

#[derive(Default)]
struct Runtime {
    nodes: RefCell<Vec<Node>>,
    free: RefCell<Vec<u32>>,
    /// 今動いている effect・Mm（読んだ値を覚える先）
    observer: Cell<Option<Id>>,
    /// 今の持ち主（作ったものを片付ける先）
    owner: Cell<Option<Id>>,
    queue: RefCell<VecDeque<Id>>,
    flushing: Cell<bool>,
}

thread_local! {
    static RT: Runtime = Runtime::default();
}

fn with_rt<R>(f: impl FnOnce(&Runtime) -> R) -> R {
    RT.with(f)
}

fn node_mut<R>(id: Id, f: impl FnOnce(&mut Node) -> R) -> Option<R> {
    with_rt(|rt| {
        let mut nodes = rt.nodes.borrow_mut();
        match nodes.get_mut(id.idx as usize) {
            Some(n) if n.live && n.ver == id.ver => Some(f(n)),
            _ => None,
        }
    })
}

#[inline(never)]
fn create(value: Option<Val>, compute: Option<(Compute, Eq)>, run: Option<Run>) -> Id {
    with_rt(|rt| {
        let parent = rt.owner.get();
        let mut nodes = rt.nodes.borrow_mut();
        let idx = match rt.free.borrow_mut().pop() {
            Some(i) => i,
            None => {
                nodes.push(Node::default());
                (nodes.len() - 1) as u32
            }
        };
        let n = &mut nodes[idx as usize];
        n.live = true;
        n.value = value;
        n.compute = compute;
        n.run = run;
        n.parent = parent;
        let id = Id { idx, ver: n.ver };
        if let Some(p) = parent
            && let Some(pn) = nodes.get_mut(p.idx as usize)
            && pn.live
            && pn.ver == p.ver
        {
            pn.children.push(id);
        }
        id
    })
}

/// 値の入れ物を取り出す（追跡するなら、今の effect・Mm に覚えさせる）
#[inline(never)]
fn value_of(id: Id, track: bool) -> Option<Val> {
    if track {
        subscribe(id);
    }
    node_mut(id, |n| n.value.clone()).flatten()
}

fn subscribe(id: Id) {
    let Some(obs) = with_rt(|rt| rt.observer.get()) else {
        return;
    };
    let added = node_mut(id, |n| {
        if n.subs.contains(&obs) {
            false
        } else {
            n.subs.push(obs);
            true
        }
    });
    if added == Some(true) {
        node_mut(obs, |n| n.sources.push(id));
    }
}

/// 読んだ値の記録を消す（動かし直す前に呼ぶ。動かすとまた覚える）
fn unsubscribe_all(id: Id) {
    let sources = node_mut(id, |n| std::mem::take(&mut n.sources)).unwrap_or_default();
    for s in sources {
        node_mut(s, |n| n.subs.retain(|x| *x != id));
    }
}

/// 持ち主の下にあるものと、片付けのときの処理を片付ける（持ち主そのものは残す）
fn clean_children(id: Id) {
    let (children, cleanups) = node_mut(id, |n| {
        (
            std::mem::take(&mut n.children),
            std::mem::take(&mut n.cleanups),
        )
    })
    .unwrap_or_default();
    for c in children.into_iter().rev() {
        dispose(c);
    }
    for f in cleanups.into_iter().rev() {
        f();
    }
}

#[inline(never)]
fn dispose(id: Id) {
    if node_mut(id, |_| ()).is_none() {
        return;
    }
    clean_children(id);
    unsubscribe_all(id);
    let subs = node_mut(id, |n| std::mem::take(&mut n.subs)).unwrap_or_default();
    for s in subs {
        node_mut(s, |n| n.sources.retain(|x| *x != id));
    }
    // 中身の値は表の外で捨てる（捨てるときに表を触るものがあっても困らないように）
    let old = node_mut(id, |n| {
        n.live = false;
        n.ver = n.ver.wrapping_add(1);
        n.parent = None;
        (n.value.take(), n.compute.take(), n.run.take())
    });
    with_rt(|rt| rt.free.borrow_mut().push(id.idx));
    drop(old);
}

/// 今の effect・持ち主を入れかえて f を動かす
fn with_context<R>(observer: Option<Id>, owner: Option<Id>, f: impl FnOnce() -> R) -> R {
    let (po, pw) = with_rt(|rt| (rt.observer.replace(observer), rt.owner.replace(owner)));
    let r = f();
    with_rt(|rt| {
        rt.observer.set(po);
        rt.owner.set(pw);
    });
    r
}

/// Mm を計算し直す。値が変わったら true
fn recompute(id: Id) -> bool {
    let Some(Some((compute, eq))) = node_mut(id, |n| n.compute.clone()) else {
        return false;
    };
    clean_children(id);
    unsubscribe_all(id);
    let next = with_context(Some(id), Some(id), || compute());
    let Some(Some(cell)) = node_mut(id, |n| n.value.clone()) else {
        return false;
    };
    let mut cur = cell.borrow_mut();
    if eq(&**cur, &*next) {
        false
    } else {
        *cur = next;
        true
    }
}

fn run_effect(id: Id) {
    let Some(Some(run)) = node_mut(id, |n| n.run.clone()) else {
        return;
    };
    clean_children(id);
    unsubscribe_all(id);
    with_context(Some(id), Some(id), || (run.borrow_mut())());
}

/// 値が変わったことを、読んだ effect・Mm に知らせる
#[inline(never)]
fn notify(id: Id) {
    let subs = node_mut(id, |n| std::mem::take(&mut n.subs)).unwrap_or_default();
    for s in subs {
        let kind = node_mut(s, |n| (n.compute.is_some(), n.run.is_some()));
        match kind {
            Some((true, _)) => {
                if recompute(s) {
                    notify(s);
                }
            }
            Some((_, true)) => with_rt(|rt| {
                let mut q = rt.queue.borrow_mut();
                if !q.contains(&s) {
                    q.push_back(s);
                }
            }),
            _ => {}
        }
    }
    flush();
}

fn flush() {
    if with_rt(|rt| rt.flushing.replace(true)) {
        return;
    }
    while let Some(e) = with_rt(|rt| rt.queue.borrow_mut().pop_front()) {
        run_effect(e);
    }
    with_rt(|rt| rt.flushing.set(false));
}

/// 値を追跡しないで f を動かす（Leptos の untrack）
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    let o = with_rt(|rt| rt.owner.get());
    with_context(None, o, f)
}

/// 今の持ち主が片付けられるときに f を動かす（Leptos の on_cleanup）
pub fn on_cleanup(f: impl FnOnce() + 'static) {
    on_cleanup_boxed(Box::new(f))
}

#[inline(never)]
fn on_cleanup_boxed(f: Box<dyn FnOnce()>) {
    let Some(o) = with_rt(|rt| rt.owner.get()) else {
        return;
    };
    // 持ち主が消えていたら何もしない（f はここで捨てる）
    let _ = node_mut(o, |n| n.cleanups.push(f));
}

/// 持ち主（Leptos の Owner）。画面ごと・アプリ全体に1つ作り、その下で作ったものを一緒に片付ける
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner(Id);

impl Owner {
    /// 今の持ち主の下に新しい持ち主を作る
    pub fn new() -> Owner {
        Owner(create(None, None, None))
    }

    /// どの持ち主の下でもない持ち主を作る（アプリ全体の root）
    pub fn new_root() -> Owner {
        with_context(None, None, Owner::new)
    }

    /// この持ち主の下で f を動かす（値は追跡しない）
    pub fn with<R>(&self, f: impl FnOnce() -> R) -> R {
        with_context(None, Some(self.0), f)
    }

    /// この持ち主と、その下で作ったものを片付ける
    pub fn dispose(self) {
        dispose(self.0)
    }
}

// ---- effect ----

/// 作ったとき（その場で）と、読んだ値が変わったときに f を動かす
pub fn effect(f: impl FnMut() + 'static) {
    effect_boxed(Box::new(f))
}

#[inline(never)]
fn effect_boxed(f: Box<dyn FnMut()>) {
    let id = create(None, None, Some(Rc::new(RefCell::new(f))));
    run_effect(id);
    flush();
}

// ---- Mm（Memo の代わり）----

fn eq_of<T: PartialEq + 'static>(a: &dyn Any, b: &dyn Any) -> bool {
    a.downcast_ref::<T>() == b.downcast_ref::<T>()
}

/// Memo::new(move |_| f()) と同じ（Mm を返す）
pub fn memo<T: PartialEq + 'static>(f: impl Fn() -> T + 'static) -> Mm<T> {
    Mm {
        id: memo_erased(Rc::new(move || Box::new(f()) as Box<dyn Any>), eq_of::<T>),
        ty: PhantomData,
    }
}

#[inline(never)]
fn memo_erased(compute: Compute, eq: Eq) -> Id {
    let c2 = compute.clone();
    let id = create(None, Some((compute, eq)), None);
    let v = with_context(Some(id), Some(id), || c2());
    node_mut(id, |n| n.value = Some(Rc::new(RefCell::new(v))));
    id
}

/// 計算した値（memo で作る）。読んだ値が変わったら計算し直し、結果が同じなら先へ知らせない
pub struct Mm<T> {
    id: Id,
    ty: PhantomData<fn() -> T>,
}

impl<T> Clone for Mm<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Mm<T> {}

fn read<T: 'static, U>(id: Id, track: bool, f: impl FnOnce(&T) -> U) -> U {
    let cell = value_of(id, track).expect("片付けた値を読みました");
    let b = cell.borrow();
    f(b.downcast_ref::<T>().expect("値の型が違います"))
}

impl<T: 'static> Mm<T> {
    pub fn with<U>(&self, f: impl FnOnce(&T) -> U) -> U {
        read(self.id, true, f)
    }

    pub fn with_untracked<U>(&self, f: impl FnOnce(&T) -> U) -> U {
        read(self.id, false, f)
    }

    pub fn track(&self) {
        subscribe(self.id)
    }
}

impl<T: Clone + 'static> Mm<T> {
    pub fn get(&self) -> T {
        self.with(T::clone)
    }

    pub fn get_untracked(&self) -> T {
        self.with_untracked(T::clone)
    }
}

// ---- Rw（RwSignal の代わり）----

/// 読み書きできる値（RwSignal と同じ使い方）
pub struct Rw<T> {
    id: Id,
    ty: PhantomData<fn() -> T>,
}

impl<T> Clone for Rw<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Rw<T> {}

#[inline(never)]
fn new_value(v: Box<dyn Any>) -> Id {
    create(Some(Rc::new(RefCell::new(v))), None, None)
}

/// 中身を書きかえて知らせる。消えた値なら Err で返す
#[inline(never)]
fn write_value(id: Id, f: &mut dyn FnMut(&mut Box<dyn Any>)) -> bool {
    let Some(cell) = value_of(id, false) else {
        return false;
    };
    f(&mut cell.borrow_mut());
    notify(id);
    true
}

impl<T: 'static> Rw<T> {
    pub fn new(v: T) -> Self {
        Rw {
            id: new_value(Box::new(v)),
            ty: PhantomData,
        }
    }

    pub fn with<U>(&self, f: impl FnOnce(&T) -> U) -> U {
        read(self.id, true, f)
    }

    pub fn with_untracked<U>(&self, f: impl FnOnce(&T) -> U) -> U {
        read(self.id, false, f)
    }

    pub fn update(&self, f: impl FnOnce(&mut T)) {
        let mut f = Some(f);
        write_value(self.id, &mut |b| {
            if let (Some(f), Some(v)) = (f.take(), b.downcast_mut::<T>()) {
                f(v);
            }
        });
    }

    pub fn set(&self, v: T) {
        let _ = self.try_set(v);
    }

    /// 消えた値には入れず、値を返す（RwSignal::try_set と同じ）
    pub fn try_set(&self, v: T) -> Option<T> {
        let mut v = Some(v);
        write_value(self.id, &mut |b| {
            if let Some(v) = v.take() {
                *b = Box::new(v);
            }
        });
        v
    }

    pub fn track(&self) {
        subscribe(self.id)
    }
}

impl<T: Clone + 'static> Rw<T> {
    pub fn get(&self) -> T {
        self.with(T::clone)
    }

    pub fn get_untracked(&self) -> T {
        self.with_untracked(T::clone)
    }
}

// ---- StoredValue（追跡しない入れ物）----

/// 追跡しない値の入れ物（Leptos の StoredValue と同じ使い方）。持ち主が片付けられると消える
pub struct StoredValue<T> {
    id: Id,
    ty: PhantomData<fn() -> T>,
}

impl<T> Clone for StoredValue<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for StoredValue<T> {}

impl<T: 'static> StoredValue<T> {
    pub fn new(v: T) -> Self {
        StoredValue {
            id: new_value(Box::new(v)),
            ty: PhantomData,
        }
    }

    pub fn new_local(v: T) -> Self {
        Self::new(v)
    }

    pub fn with_value<U>(&self, f: impl FnOnce(&T) -> U) -> U {
        read(self.id, false, f)
    }

    pub fn try_with_value<U>(&self, f: impl FnOnce(&T) -> U) -> Option<U> {
        let cell = value_of(self.id, false)?;
        let b = cell.borrow();
        b.downcast_ref::<T>().map(f)
    }

    pub fn update_value(&self, f: impl FnOnce(&mut T)) {
        let _ = self.try_update_value(f);
    }

    pub fn try_update_value<U>(&self, f: impl FnOnce(&mut T) -> U) -> Option<U> {
        let cell = value_of(self.id, false)?;
        let mut b = cell.borrow_mut();
        b.downcast_mut::<T>().map(f)
    }

    pub fn set_value(&self, v: T) {
        self.update_value(|x| *x = v)
    }
}

impl<T: Clone + 'static> StoredValue<T> {
    pub fn get_value(&self) -> T {
        self.with_value(T::clone)
    }
}

// ---- Signal・Callback（部品の引数）----

/// 読むたびに値を返すもの（部品の引数。Rw・Mm・決まった値・関数から作れる）
pub struct Signal<T>(Rc<dyn Fn() -> T>);

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Signal(self.0.clone())
    }
}

impl<T: Default + 'static> Default for Signal<T> {
    fn default() -> Self {
        Signal(Rc::new(T::default))
    }
}

impl<T: 'static> Signal<T> {
    pub fn derive(f: impl Fn() -> T + 'static) -> Self {
        Signal(Rc::new(f))
    }

    pub fn get(&self) -> T {
        (self.0)()
    }

    pub fn get_untracked(&self) -> T {
        untrack(|| (self.0)())
    }

    pub fn with<U>(&self, f: impl FnOnce(&T) -> U) -> U {
        f(&(self.0)())
    }

    pub fn with_untracked<U>(&self, f: impl FnOnce(&T) -> U) -> U {
        f(&self.get_untracked())
    }
}

impl<T: Clone + 'static> Signal<T> {
    pub fn stored(v: T) -> Self {
        Signal(Rc::new(move || v.clone()))
    }
}

impl<T: Clone + 'static> From<Rw<T>> for Signal<T> {
    fn from(r: Rw<T>) -> Self {
        Signal::derive(move || r.get())
    }
}

impl<T: Clone + 'static> From<Mm<T>> for Signal<T> {
    fn from(m: Mm<T>) -> Self {
        Signal::derive(move || m.get())
    }
}

impl From<&'static str> for Signal<String> {
    fn from(s: &'static str) -> Self {
        Signal::derive(move || s.to_string())
    }
}

impl From<String> for Signal<String> {
    fn from(s: String) -> Self {
        Signal::stored(s)
    }
}

impl From<usize> for Signal<usize> {
    fn from(v: usize) -> Self {
        Signal::stored(v)
    }
}

impl From<f64> for Signal<f64> {
    fn from(v: f64) -> Self {
        Signal::stored(v)
    }
}

impl From<bool> for Signal<bool> {
    fn from(b: bool) -> Self {
        Signal::stored(b)
    }
}

/// 部品から呼んでもらう処理
pub struct Callback<T>(Rc<dyn Fn(T)>);

impl<T> Clone for Callback<T> {
    fn clone(&self) -> Self {
        Callback(self.0.clone())
    }
}

impl<T: 'static> Default for Callback<T> {
    fn default() -> Self {
        Callback(Rc::new(|_| {}))
    }
}

impl<T: 'static> Callback<T> {
    pub fn new(f: impl Fn(T) + 'static) -> Self {
        Callback(Rc::new(f))
    }

    pub fn run(&self, v: T) {
        (self.0)(v)
    }

    /// 持ち主の中に置いて、コピーできる関数にする（クロージャーをいくつも作るとき）
    pub fn copied(self) -> impl Fn(T) + Copy + 'static {
        let s = StoredValue::new(self.0);
        move |v| {
            if let Some(f) = s.try_with_value(Rc::clone) {
                f(v)
            }
        }
    }
}

impl<T: 'static, F: Fn(T) + 'static> From<F> for Callback<T> {
    fn from(f: F) -> Self {
        Callback::new(f)
    }
}
