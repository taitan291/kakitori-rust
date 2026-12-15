//! DOM を直接つくる小さな道具（Leptos の view! の代わり）
//!
//! - `el("div").class("…").child(…)` のように要素を組み立てる。`text` は文字、`dyn_text` などの `dyn_` は
//!   値が変わったら書きかえる部分（中で effect を作る）。
//! - `dyn_view` は、関数の結果で中身を入れかえる場所（目印に空の文字ノードを置き、前の中身と、前の中身の
//!   effect・イベントを片付けてから入れる）。`show` は条件が変わったときだけ入れかえる。
//! - イベントの受け口は、今の持ち主（画面）が片付けられるときに外す。
//!
//! class の文字列は Tailwind が拾えるよう、組み立てずにそのまま Rust のファイルに書く。

use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{Element, Event, Node};

use crate::dom::document;
pub use crate::reactive::untrack;
use crate::reactive::{effect, memo, on_cleanup};

/// 画面の一部（要素・文字・いくつかの並び・なし）
pub enum View {
    None,
    Node(Node),
    Many(Vec<View>),
}

impl View {
    /// 親の、before の前（なければ最後）に入れる
    fn insert(self, parent: &Node, before: Option<&Node>) {
        match self {
            View::None => {}
            View::Node(n) => {
                let _ = parent.insert_before(&n, before);
            }
            View::Many(vs) => {
                for v in vs {
                    v.insert(parent, before);
                }
            }
        }
    }
}

impl From<El> for View {
    fn from(e: El) -> Self {
        View::Node(e.0.into())
    }
}

impl From<&str> for View {
    fn from(s: &str) -> Self {
        View::Node(document().create_text_node(s).into())
    }
}

impl From<String> for View {
    fn from(s: String) -> Self {
        View::from(s.as_str())
    }
}

impl<T: Into<View>> From<Option<T>> for View {
    fn from(v: Option<T>) -> Self {
        v.map_or(View::None, Into::into)
    }
}

impl From<Vec<View>> for View {
    fn from(v: Vec<View>) -> Self {
        View::Many(v)
    }
}

/// 組み立て中の要素
pub struct El(pub Element);

/// 要素を作る
pub fn el(tag: &str) -> El {
    El(new_element(tag))
}

#[inline(never)]
fn new_element(tag: &str) -> Element {
    document().create_element(tag).unwrap_throw()
}

#[inline(never)]
fn set_attr(e: &Element, name: &str, value: Option<&str>) {
    let _ = match value {
        Some(v) => e.set_attribute(name, v),
        None => e.remove_attribute(name),
    };
}

#[inline(never)]
fn set_style(e: &Element, name: &str, value: Option<&str>) {
    if let Some(h) = e.dyn_ref::<web_sys::HtmlElement>() {
        let st = h.style();
        let _ = match value {
            Some(v) => st.set_property(name, v),
            None => st.remove_property(name).map(|_| ()),
        };
    } else if let Some(s) = e.dyn_ref::<web_sys::SvgElement>() {
        let st = s.style();
        let _ = match value {
            Some(v) => st.set_property(name, v),
            None => st.remove_property(name).map(|_| ()),
        };
    }
}

#[inline(never)]
fn set_prop(e: &Element, name: &str, value: &JsValue) {
    let _ = js_sys::Reflect::set(e, &JsValue::from_str(name), value);
}

#[inline(never)]
fn append(e: &Element, v: View) {
    v.insert(e, None);
}

/// target にイベントの受け口を付け、今の持ち主が片付けられるときに外す
#[inline(never)]
pub fn listen(target: &web_sys::EventTarget, name: &'static str, f: Box<dyn FnMut(Event)>) {
    let cb = Closure::<dyn FnMut(Event)>::wrap(f);
    let _ = target.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref());
    let t = target.clone();
    on_cleanup(move || {
        let _ = t.remove_event_listener_with_callback(name, cb.as_ref().unchecked_ref());
    });
}

impl El {
    pub fn class(self, c: &str) -> Self {
        self.0.set_class_name(c);
        self
    }

    pub fn attr(self, name: &str, value: &str) -> Self {
        set_attr(&self.0, name, Some(value));
        self
    }

    pub fn id(self, v: &str) -> Self {
        self.attr("id", v)
    }

    /// style の1つ（決まった値）
    pub fn style(self, name: &str, value: &str) -> Self {
        set_style(&self.0, name, Some(value));
        self
    }

    /// 値が変わったら書きかわる style の1つ（None なら外す）
    pub fn dyn_style(self, name: &'static str, f: impl Fn() -> Option<String> + 'static) -> Self {
        let e = self.0.clone();
        effect(move || set_style(&e, name, f().as_deref()));
        self
    }

    /// 値が変わったら書きかわる文字列のプロパティ（value など）
    pub fn dyn_prop_str(self, name: &'static str, f: impl Fn() -> String + 'static) -> Self {
        let e = self.0.clone();
        effect(move || set_prop(&e, name, &JsValue::from_str(&f())));
        self
    }

    /// 文字を足す
    pub fn text(self, t: &str) -> Self {
        append(&self.0, t.into());
        self
    }

    pub fn child(self, v: impl Into<View>) -> Self {
        append(&self.0, v.into());
        self
    }

    pub fn children(self, vs: Vec<View>) -> Self {
        append(&self.0, View::Many(vs));
        self
    }

    /// 中身を HTML の文字列で入れる（アイコンの SVG など、決まったものだけ）
    pub fn inner_html(self, html: &str) -> Self {
        self.0.set_inner_html(html);
        self
    }

    /// 値が変わったら書きかわる property（数など）
    pub fn dyn_prop(self, name: &'static str, f: impl Fn() -> JsValue + 'static) -> Self {
        let e = self.0.clone();
        effect(move || {
            let _ = js_sys::Reflect::set(&e, &JsValue::from_str(name), &f());
        });
        self
    }

    /// 値が変わったら書きかわる中身の HTML
    pub fn dyn_inner_html(self, f: impl Fn() -> String + 'static) -> Self {
        let e = self.0.clone();
        effect(move || e.set_inner_html(&f()));
        self
    }

    pub fn on(self, name: &'static str, f: impl FnMut(Event) + 'static) -> Self {
        listen(&self.0, name, Box::new(f));
        self
    }

    /// 値が変わったら書きかわる文字を足す
    pub fn dyn_text(self, f: impl Fn() -> String + 'static) -> Self {
        dyn_text_erased(&self.0, Box::new(f));
        self
    }

    /// 値が変わったら書きかわる class
    pub fn dyn_class(self, f: impl Fn() -> String + 'static) -> Self {
        let e = self.0.clone();
        effect(move || e.set_class_name(&f()));
        self
    }

    /// 値が変わったら書きかわる属性（None なら外す）
    pub fn dyn_attr(self, name: &'static str, f: impl Fn() -> Option<String> + 'static) -> Self {
        let e = self.0.clone();
        effect(move || set_attr(&e, name, f().as_deref()));
        self
    }

    /// 付けるか外すかが決まっている属性（disabled など。付けるときは空の値）
    pub fn bool_attr(self, name: &str, on: bool) -> Self {
        if on {
            set_attr(&self.0, name, Some(""));
        }
        self
    }

    /// 値が変わったら付いたり外れたりする属性（disabled など。付けるときは空の値）
    pub fn dyn_bool_attr(self, name: &'static str, f: impl Fn() -> bool + 'static) -> Self {
        let e = self.0.clone();
        effect(move || set_attr(&e, name, f().then_some("")));
        self
    }

    /// 値が変わったら書きかわる真偽のプロパティ（checked・disabled など）
    pub fn dyn_prop_bool(self, name: &'static str, f: impl Fn() -> bool + 'static) -> Self {
        let e = self.0.clone();
        effect(move || set_prop(&e, name, &JsValue::from_bool(f())));
        self
    }

    /// 関数の結果で入れかわる中身を足す
    pub fn dyn_view(self, f: impl Fn() -> View + 'static) -> Self {
        self.child(dyn_view(f))
    }

    /// 条件が true のあいだだけ中身を出す（Leptos の Show）
    pub fn show(self, when: impl Fn() -> bool + 'static, f: impl Fn() -> View + 'static) -> Self {
        self.child(show(when, f))
    }
}

#[inline(never)]
fn dyn_text_erased(e: &Element, f: Box<dyn Fn() -> String>) {
    let t = document().create_text_node("");
    let _ = e.append_child(&t);
    effect(move || t.set_data(&f()));
}

/// 関数の結果で入れかわる中身（Leptos の `{move || …}`）。
/// 始まりと終わりの目印（空の文字ノード）のあいだに中身を入れ、入れかえるときはあいだを全部消す
/// （中にある入れかわる場所も一緒に消える）。effect が動き直すと、前の中身の effect・イベントは
/// 片付けられる（effect が持ち主なので）
pub fn dyn_view(f: impl Fn() -> View + 'static) -> View {
    dyn_view_erased(Rc::new(f))
}

#[inline(never)]
fn dyn_view_erased(f: Rc<dyn Fn() -> View>) -> View {
    let doc = document();
    let frag = doc.create_document_fragment();
    let start: Node = doc.create_text_node("").into();
    let end: Node = doc.create_text_node("").into();
    let _ = frag.append_child(&start);
    let _ = frag.append_child(&end);
    let (s2, e2) = (start.clone(), end.clone());
    effect(move || {
        let Some(parent) = e2.parent_node() else {
            return;
        };
        while let Some(n) = s2.next_sibling() {
            if n == e2 {
                break;
            }
            let _ = parent.remove_child(&n);
        }
        let v = f();
        v.insert(&parent, Some(&e2));
    });
    View::Node(frag.into())
}

/// 条件が true のあいだだけ中身を出す（Leptos の Show）。条件が変わったときだけ作り直す
pub fn show(when: impl Fn() -> bool + 'static, f: impl Fn() -> View + 'static) -> View {
    let w = memo(when);
    dyn_view(move || if w.get() { untrack(&f) } else { View::None })
}

/// 条件で中身を切りかえる（Leptos の Show と fallback）。条件が変わったときだけ作り直す
pub fn show_else(
    when: impl Fn() -> bool + 'static,
    f: impl Fn() -> View + 'static,
    fallback: impl Fn() -> View + 'static,
) -> View {
    let w = memo(when);
    dyn_view(move || {
        if w.get() {
            untrack(&f)
        } else {
            untrack(&fallback)
        }
    })
}

/// 部品を作る（Leptos の部品と同じく、作るときに読んだ値は追跡しない）
pub fn comp(f: impl FnOnce() -> View) -> View {
    untrack(f)
}

/// 値が変わったら書きかわる文字（要素の外に置くとき）
pub fn dyn_text(f: impl Fn() -> String + 'static) -> View {
    let t = document().create_text_node("");
    let t2 = t.clone();
    effect(move || t2.set_data(&f()));
    View::Node(t.into())
}

/// 部品の並びを1つにまとめる（Leptos の collect_view）
pub fn many(vs: impl IntoIterator<Item = View>) -> View {
    View::Many(vs.into_iter().collect())
}

/// body の中に出す
pub fn mount_to_body(v: View) {
    if let Some(body) = document().body() {
        // index.html が wasm を待たずに出したトップ（と、それを出すための template・script）を消してから作る
        body.set_text_content(None);
        v.insert(&body, None);
    }
}

/// イベントの要素の value（Leptos の event_target_value）
pub fn event_target_value(e: &Event) -> String {
    let Some(t) = e.target() else {
        return String::new();
    };
    js_sys::Reflect::get(&t, &JsValue::from_str("value"))
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default()
}

/// イベントの要素の checked（Leptos の event_target_checked）
pub fn event_target_checked(e: &Event) -> bool {
    e.target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
        .is_some_and(|i| i.checked())
}
