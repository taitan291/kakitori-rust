//! 手書きの欄・表示・紙面の層（前の版の HandwritingCanvas.svelte、InkView.svelte、SheetInk.svelte）

use std::cell::RefCell;
use std::rc::Rc;

use kakitori_core::ink::{Op, Tool};
use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::CanvasRenderingContext2d;

use super::input::{Gestures, InputOptions, attach_input};
use super::renderer::{LiveStroke, english_guide_background, render_ops, setup_canvas};
use crate::dom::{clear_timeout, device_pixel_ratio, set_timeout};

type Ctx = Rc<RefCell<Option<CanvasRenderingContext2d>>>;

fn add_op(ops: &[Op], op: Op) -> Vec<Op> {
    let mut v = ops.to_vec();
    v.push(op);
    v
}

/// 要素の大きさを見張る（drop で止める）
pub struct ResizeWatch {
    ro: web_sys::ResizeObserver,
    _f: Closure<dyn FnMut(js_sys::Array)>,
}

impl Drop for ResizeWatch {
    fn drop(&mut self) {
        self.ro.disconnect();
    }
}

pub fn watch_size(
    el: &web_sys::Element,
    mut f: impl FnMut(f64, f64) + 'static,
) -> Option<ResizeWatch> {
    let cb = Closure::<dyn FnMut(js_sys::Array)>::new(move |entries: js_sys::Array| {
        if let Some(e) = entries.get(0).dyn_ref::<web_sys::ResizeObserverEntry>() {
            let r = e.content_rect();
            f(r.width(), r.height());
        }
    });
    let ro = web_sys::ResizeObserver::new(cb.as_ref().unchecked_ref()).ok()?;
    ro.observe(el);
    Some(ResizeWatch { ro, _f: cb })
}

/// 手書きの欄。空いている場所に収まる最大の大きさ（漢字は正方形。設計計画書 4.2）
#[component]
pub fn HandwritingCanvas(
    #[prop(into)] ops: Signal<Vec<Op>>,
    #[prop(into)] tool: Signal<Tool>,
    #[prop(into)] width: Signal<f64>,
    #[prop(into)] pen_only: Signal<bool>,
    #[prop(into)] on_change: Callback<Vec<Op>>,
    #[prop(into, default = "手書きの欄".to_string())] label: String,
    /// 高さ ÷ 幅。1 は正方形（漢字）、英単語は横長
    #[prop(default = 1.0)]
    aspect: f64,
    /// 背景の線（英語ノートの4本線）
    #[prop(optional)]
    guide: bool,
    /// 空いている場所の中で上に寄せる（英単語: 問題のすぐ下に置く）
    #[prop(optional)]
    align_top: bool,
) -> impl IntoView {
    let container = NodeRef::<html::Div>::new();
    let canvas = NodeRef::<html::Canvas>::new();
    let size = RwSignal::new(0.0_f64);
    let ctx: Ctx = Rc::new(RefCell::new(None));
    let live = Rc::new(LiveStroke::default());
    let guards = StoredValue::new_local(None::<(Option<ResizeWatch>, super::input::InputGuard)>);

    {
        let ctx = ctx.clone();
        Effect::new(move |_| {
            let (Some(div), Some(cv)) = (container.get(), canvas.get()) else {
                return;
            };
            if guards.with_value(|g| g.is_some()) {
                return;
            }
            let ro = watch_size(&div, move |w, h| size.set((w.min(h / aspect)).floor()));
            let (ctx2, live2, live3) = (ctx.clone(), live.clone(), live.clone());
            let input = attach_input(
                &cv,
                InputOptions {
                    get_tool: Box::new(move || tool.get_untracked()),
                    get_width: Box::new(move || width.get_untracked()),
                    get_pen_only: Box::new(move || pen_only.get_untracked()),
                    on_progress: Box::new(move |op, from| {
                        if let Some(c) = ctx2.borrow().as_ref() {
                            live2.draw(c, op, from);
                        }
                    }),
                    on_stroke_end: Box::new(move |op| {
                        live3.reset();
                        on_change.run(ops.with_untracked(|o| add_op(o, Op::Stroke(op))));
                    }),
                    max_y: Box::new(|| 1.0),
                    gestures: None,
                },
            );
            guards.set_value(Some((ro, input)));
        });
    }
    on_cleanup(move || guards.set_value(None));

    // 大きさ・操作の列が変わったら全部描き直す
    Effect::new(move |_| {
        let s = size.get();
        let Some(cv) = canvas.get() else { return };
        if s <= 0.0 {
            return;
        }
        let c = setup_canvas(&cv, s, device_pixel_ratio(), aspect);
        if let Some(c) = &c {
            ops.with(|o| render_ops(c, o));
        }
        *ctx.borrow_mut() = c;
    });

    let bg = guide.then(english_guide_background);
    view! {
        <div
            node_ref=container
            class=if align_top { "flex h-full w-full justify-center items-start" } else { "flex h-full w-full justify-center items-center" }
        >
            <canvas
                node_ref=canvas
                aria-label=label
                class="touch-none rounded-xl border-2 border-stone-300 bg-white shadow-inner select-none"
                style:width=move || format!("{}px", size.get())
                style:height=move || format!("{}px", size.get() * aspect)
                style:background-image=bg
                style="-webkit-user-select:none;-webkit-touch-callout:none"
            ></canvas>
        </div>
    }
}

/// 手書きを表示だけする（採点画面など）
#[component]
pub fn InkView(
    #[prop(into)] ops: Signal<Vec<Op>>,
    /// 幅（CSS px）
    #[prop(into)]
    size: Signal<f64>,
    #[prop(into, default = "自分の手書き".to_string())] label: String,
    #[prop(default = 1.0)] aspect: f64,
    #[prop(optional)] guide: bool,
    /// 枠と白い背景なし（紙面の上に重ねるとき）
    #[prop(optional)]
    plain: bool,
) -> impl IntoView {
    let canvas = NodeRef::<html::Canvas>::new();
    Effect::new(move |_| {
        let s = size.get();
        let Some(cv) = canvas.get() else { return };
        if s <= 0.0 {
            return;
        }
        if let Some(c) = setup_canvas(&cv, s, device_pixel_ratio(), aspect) {
            ops.with(|o| render_ops(&c, o));
        }
    });
    let bg = guide.then(english_guide_background);
    view! {
        <div role="img" aria-label=label class="inline-block leading-none">
            <canvas
                node_ref=canvas
                class=if plain { "" } else { "rounded-xl border-2 border-stone-300 bg-white" }
                style:width=move || format!("{}px", size.get())
                style:height=move || format!("{}px", size.get() * aspect)
                style:background-image=bg
            ></canvas>
        </div>
    }
}

/// 紙面の上に重ねる手書きの層（仕様書 13.4.1）。座標は紙の幅を 1 とする割合。
/// 拡大しても canvas の画素数が多くなりすぎないように、画素密度を抑える。
/// 大きさが変わっている間は今の絵を引き伸ばして見せ、止まってから新しい大きさで描き直す
#[component]
pub fn SheetInk(
    #[prop(into)] ops: Signal<Vec<Op>>,
    #[prop(into)] tool: Signal<Tool>,
    #[prop(into)] width: Signal<f64>,
    #[prop(into)] pen_only: Signal<bool>,
    /// 表示の幅（CSS px）
    #[prop(into)]
    size: Signal<f64>,
    /// 高さ ÷ 幅
    aspect: f64,
    #[prop(into)] pan_mode: Signal<bool>,
    #[prop(into)] on_pan: Callback<(f64, f64)>,
    #[prop(into)] on_change: Callback<Vec<Op>>,
) -> impl IntoView {
    const MAX_PIXELS: f64 = 12_000_000.0;
    let canvas = NodeRef::<html::Canvas>::new();
    let ctx: Ctx = Rc::new(RefCell::new(None));
    let live = Rc::new(LiveStroke::default());
    let timer = StoredValue::new(None::<i32>);
    let guards = StoredValue::new_local(
        None::<(super::input::InputGuard, Closure<dyn FnMut(web_sys::Event)>)>,
    );

    let setup: Rc<dyn Fn()> = {
        let ctx = ctx.clone();
        Rc::new(move || {
            if let Some(t) = timer.try_update_value(Option::take).flatten() {
                clear_timeout(t);
            }
            let Some(cv) = canvas.get_untracked() else {
                return;
            };
            let s = size.get_untracked();
            if s <= 0.0 {
                return;
            }
            let scale = device_pixel_ratio().min((MAX_PIXELS / (s * s * aspect)).sqrt());
            let c = setup_canvas(&cv, s, scale, aspect);
            if let Some(c) = &c {
                ops.with_untracked(|o| render_ops(c, o));
            }
            *ctx.borrow_mut() = c;
        })
    };

    {
        let (ctx, setup) = (ctx.clone(), setup.clone());
        Effect::new(move |_| {
            let Some(cv) = canvas.get() else { return };
            if guards.with_value(|g| g.is_some()) {
                return;
            }
            // 書き始める前に、待っている描き直しを済ませる（書いている線が消えないように）
            let s2 = setup.clone();
            let flush = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
                if timer.with_value(Option::is_some) {
                    s2();
                }
            });
            let _ = cv.add_event_listener_with_callback_and_bool(
                "pointerdown",
                flush.as_ref().unchecked_ref(),
                true,
            );
            let (c2, c3, l1, l2, l3) = (
                ctx.clone(),
                ctx.clone(),
                live.clone(),
                live.clone(),
                live.clone(),
            );
            let input = attach_input(
                &cv,
                InputOptions {
                    get_tool: Box::new(move || tool.get_untracked()),
                    get_width: Box::new(move || width.get_untracked()),
                    get_pen_only: Box::new(move || pen_only.get_untracked()),
                    on_progress: Box::new(move |op, from| {
                        if let Some(c) = c2.borrow().as_ref() {
                            l1.draw(c, op, from);
                        }
                    }),
                    on_stroke_end: Box::new(move |op| {
                        l2.reset();
                        on_change.run(ops.with_untracked(|o| add_op(o, Op::Stroke(op))));
                    }),
                    max_y: Box::new(move || aspect),
                    gestures: Some(Gestures {
                        get_pan_mode: Box::new(move || pan_mode.get_untracked()),
                        on_pan: Box::new(move |dx, dy| on_pan.run((dx, dy))),
                        on_cancel: Box::new(move || {
                            l3.reset();
                            if let Some(c) = c3.borrow().as_ref() {
                                ops.with_untracked(|o| render_ops(c, o));
                            }
                        }),
                    }),
                },
            );
            guards.set_value(Some((input, flush)));
        });
    }
    {
        on_cleanup(move || {
            if let Some(t) = timer.try_update_value(Option::take).flatten() {
                clear_timeout(t);
            }
            if let (Some(cv), Some((_, flush))) = (
                canvas.get_untracked(),
                guards.try_update_value(|g| g.take()).flatten(),
            ) {
                let _ = cv.remove_event_listener_with_callback_and_bool(
                    "pointerdown",
                    flush.as_ref().unchecked_ref(),
                    true,
                );
            }
        });
    }

    // 大きさ: 最初はすぐ、変わったら止まって 0.12 秒後に描き直す
    {
        let (ctx, setup) = (ctx.clone(), setup.clone());
        Effect::new(move |_| {
            let s = size.get();
            if s <= 0.0 || canvas.get().is_none() {
                return;
            }
            if ctx.borrow().is_none() {
                setup();
                return;
            }
            if let Some(t) = timer.try_update_value(Option::take).flatten() {
                clear_timeout(t);
            }
            let s2 = setup.clone();
            timer.set_value(Some(set_timeout(120, move || s2())));
        });
    }
    // 線が増えた・消えた
    Effect::new(move |_| {
        ops.with(|o| {
            if let Some(c) = ctx.borrow().as_ref() {
                render_ops(c, o);
            }
        });
    });

    view! {
        <canvas
            node_ref=canvas
            aria-label="紙面の手書き"
            class="absolute inset-0 touch-none select-none"
            style:width=move || format!("{}px", size.get())
            style:height=move || format!("{}px", size.get() * aspect)
            style="-webkit-user-select:none;-webkit-touch-callout:none"
        ></canvas>
    }
}
