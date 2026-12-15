//! 画面で使う小さな道具

use crate::reactive::{Callback, Rw, Signal, StoredValue, effect, on_cleanup};
use kakitori_core::platform::local_parts;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use crate::handwriting::canvas::watch_size;
use crate::view::{View, el};

use crate::state::quiz::HwQuiz;
use crate::state::router::{self, Route};

/// 日時を ja-JP の toLocaleString と同じ形にする（例: 2026/12/9 4:03:05）
pub fn fmt_locale(ms: f64) -> String {
    let p = local_parts(ms);
    format!(
        "{}/{}/{} {}:{:02}:{:02}",
        p.year, p.month, p.day, p.hour, p.minute, p.second
    )
}

/// メディアクエリに合っているか（変わったら追う）
pub fn use_media(query: &'static str) -> Signal<bool> {
    let Ok(Some(mql)) = crate::dom::window().match_media(query) else {
        return Signal::stored(false);
    };
    let sig = Rw::new(mql.matches());
    let m2 = mql.clone();
    let f = Closure::<dyn FnMut()>::new(move || sig.set(m2.matches()));
    let _ = mql.add_event_listener_with_callback("change", f.as_ref().unchecked_ref());
    on_cleanup(move || {
        let _ = mql.remove_event_listener_with_callback("change", f.as_ref().unchecked_ref());
    });
    sig.into()
}

/// 要素の大きさ（幅・高さ、CSS px）を追う
pub fn use_box(node: &web_sys::Element) -> (Rw<f64>, Rw<f64>) {
    let w = Rw::new(0.0);
    let h = Rw::new(0.0);
    let keep = StoredValue::new_local(watch_size(node, move |a, b| {
        w.set(a);
        h.set(b);
    }));
    on_cleanup(move || keep.set_value(None));
    (w, h)
}

/// 回の状態と合わない画面に来たら、合う画面へ移す
pub fn guard_route(quiz: HwQuiz, here: Route) {
    effect(move || {
        let r = quiz.route();
        if r != here {
            leave(here, r);
        }
    });
}

/// 今この画面にいるときだけ、別の画面へ移す（replace）。
/// 画面を移った直後に、消える前の画面の見張りが動いても、移った先から戻さないため
pub fn leave(here: Route, to: Route) {
    if router::current_untracked() == here {
        router::go(to, true);
    }
}

/// オン・オフのスイッチ
pub fn toggle(on: Signal<bool>, label: &'static str, on_flip: Callback<()>) -> View {
    let (o1, o2, o3) = (on.clone(), on.clone(), on);
    el("button")
        .attr("type", "button")
        .attr("role", "switch")
        .dyn_attr("aria-checked", move || Some(o1.get().to_string()))
        .class("flex min-h-11 items-center gap-3 text-left")
        .on("click", move |_| on_flip.run(()))
        .child(
            el("span")
                .dyn_class(move || {
                    format!(
                        "relative inline-flex h-7 w-12 shrink-0 rounded-full transition-colors {}",
                        if o2.get() {
                            "bg-stone-900"
                        } else {
                            "bg-stone-300"
                        },
                    )
                })
                .attr("aria-hidden", "true")
                .child(el("span").dyn_class(move || {
                    format!(
                        "absolute top-1 size-5 rounded-full bg-white transition-all {}",
                        if o3.get() { "left-6" } else { "left-1" },
                    )
                })),
        )
        .child(el("span").text(label))
        .into()
}

/// 押せないリンク（テストを1つも選んでいないとき）にもできるリンクの属性
pub fn link_href(disabled: bool, href: &'static str) -> Option<&'static str> {
    (!disabled).then_some(href)
}
