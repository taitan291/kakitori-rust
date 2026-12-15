//! 手書きの欄・表示・紙面の層（前の版の HandwritingCanvas.svelte、InkView.svelte、SheetInk.svelte）

use crate::reactive::{Callback, Rw, Signal, StoredValue, effect, on_cleanup};
use std::cell::RefCell;
use std::rc::Rc;

use kakitori_core::ink::{Op, Tool};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::CanvasRenderingContext2d;

use super::input::{Gestures, InputOptions, attach_input};
use super::renderer::{LiveStroke, english_guide_background, render_ops, setup_canvas};
use crate::dom::{clear_timeout, device_pixel_ratio, set_timeout};
use crate::view::{View, el};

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

/// 手書きの欄の設定
pub struct Canvas {
    pub ops: Signal<Vec<Op>>,
    pub tool: Signal<Tool>,
    pub width: Signal<f64>,
    pub pen_only: Signal<bool>,
    pub on_change: Callback<Vec<Op>>,
    /// 既定は「手書きの欄」
    pub label: Option<String>,
    /// 高さ ÷ 幅。1 は正方形（漢字）、英単語は横長
    pub aspect: f64,
    /// 背景の線（英語ノートの4本線）
    pub guide: bool,
    /// 空いている場所の中で上に寄せる（英単語: 問題のすぐ下に置く）
    pub align_top: bool,
}

/// 手書きの欄。空いている場所に収まる最大の大きさ（漢字は正方形。設計計画書 4.2）
pub fn handwriting_canvas(p: Canvas) -> View {
    let Canvas {
        ops,
        tool,
        width,
        pen_only,
        on_change,
        label,
        aspect,
        guide,
        align_top,
    } = p;
    let container = el("div").class(if align_top {
        "flex h-full w-full justify-center items-start"
    } else {
        "flex h-full w-full justify-center items-center"
    });
    let canvas = el("canvas");
    let div = container.0.clone();
    let cv: web_sys::HtmlCanvasElement = canvas.0.clone().unchecked_into();
    let size = Rw::new(0.0_f64);
    let ctx: Ctx = Rc::new(RefCell::new(None));
    let live = Rc::new(LiveStroke::default());

    let ro = watch_size(&div, move |w, h| size.set((w.min(h / aspect)).floor()));
    let (ctx2, live2, live3) = (ctx.clone(), live.clone(), live.clone());
    let (t2, w2, p2, o2) = (tool.clone(), width.clone(), pen_only.clone(), ops.clone());
    let input = attach_input(
        &cv,
        InputOptions {
            get_tool: Box::new(move || t2.get_untracked()),
            get_width: Box::new(move || w2.get_untracked()),
            get_pen_only: Box::new(move || p2.get_untracked()),
            on_progress: Box::new(move |op, from| {
                if let Some(c) = ctx2.borrow().as_ref() {
                    live2.draw(c, op, from);
                }
            }),
            on_stroke_end: Box::new(move |op| {
                live3.reset();
                on_change.run(add_op(&o2.get_untracked(), Op::Stroke(op)));
            }),
            max_y: Box::new(|| 1.0),
            gestures: None,
        },
    );
    let guards = StoredValue::new_local(Some((ro, input)));
    on_cleanup(move || guards.set_value(None));

    // 大きさ・操作の列が変わったら全部描き直す
    {
        let cv = cv.clone();
        effect(move || {
            let s = size.get();
            if s <= 0.0 {
                return;
            }
            let c = setup_canvas(&cv, s, device_pixel_ratio(), aspect);
            if let Some(c) = &c {
                render_ops(c, &ops.get());
            }
            *ctx.borrow_mut() = c;
        });
    }

    let bg = guide.then(english_guide_background);
    container
        .child(
            canvas
                .attr("aria-label", label.as_deref().unwrap_or("手書きの欄"))
                .class("touch-none rounded-xl border-2 border-stone-300 bg-white shadow-inner select-none")
                .attr("style", "-webkit-user-select:none;-webkit-touch-callout:none")
                .dyn_style("width", move || Some(format!("{}px", size.get())))
                .dyn_style("height", move || Some(format!("{}px", size.get() * aspect)))
                .dyn_style("background-image", move || bg.clone()),
        )
        .into()
}

/// 手書きを表示だけする（採点画面など）
pub struct Ink {
    pub ops: Signal<Vec<Op>>,
    /// 幅（CSS px）
    pub size: Signal<f64>,
    /// 既定は「自分の手書き」
    pub label: Option<String>,
    pub aspect: f64,
    pub guide: bool,
    /// 枠と白い背景なし（紙面の上に重ねるとき）
    pub plain: bool,
}

pub fn ink_view(p: Ink) -> View {
    let Ink {
        ops,
        size,
        label,
        aspect,
        guide,
        plain,
    } = p;
    let canvas = el("canvas");
    let cv: web_sys::HtmlCanvasElement = canvas.0.clone().unchecked_into();
    let s1 = size.clone();
    effect(move || {
        let s = s1.get();
        if s <= 0.0 {
            return;
        }
        if let Some(c) = setup_canvas(&cv, s, device_pixel_ratio(), aspect) {
            render_ops(&c, &ops.get());
        }
    });
    let bg = guide.then(english_guide_background);
    let s2 = size.clone();
    el("div")
        .attr("role", "img")
        .attr("aria-label", label.as_deref().unwrap_or("自分の手書き"))
        .class("inline-block leading-none")
        .child(
            canvas
                .class(if plain {
                    ""
                } else {
                    "rounded-xl border-2 border-stone-300 bg-white"
                })
                .dyn_style("width", move || Some(format!("{}px", size.get())))
                .dyn_style("height", move || Some(format!("{}px", s2.get() * aspect)))
                .dyn_style("background-image", move || bg.clone()),
        )
        .into()
}

/// 紙面の上に重ねる手書きの層の設定
pub struct Sheet {
    pub ops: Signal<Vec<Op>>,
    pub tool: Signal<Tool>,
    pub width: Signal<f64>,
    pub pen_only: Signal<bool>,
    /// 表示の幅（CSS px）
    pub size: Signal<f64>,
    /// 高さ ÷ 幅
    pub aspect: f64,
    pub pan_mode: Signal<bool>,
    pub on_pan: Callback<(f64, f64)>,
    pub on_change: Callback<Vec<Op>>,
}

/// 紙面の上に重ねる手書きの層（仕様書 13.4.1）。座標は紙の幅を 1 とする割合。
/// 拡大しても canvas の画素数が多くなりすぎないように、画素密度を抑える。
/// 大きさが変わっている間は今の絵を引き伸ばして見せ、止まってから新しい大きさで描き直す
pub fn sheet_ink(p: Sheet) -> View {
    const MAX_PIXELS: f64 = 12_000_000.0;
    let Sheet {
        ops,
        tool,
        width,
        pen_only,
        size,
        aspect,
        pan_mode,
        on_pan,
        on_change,
    } = p;
    let canvas = el("canvas");
    let cv: web_sys::HtmlCanvasElement = canvas.0.clone().unchecked_into();
    let ctx: Ctx = Rc::new(RefCell::new(None));
    let live = Rc::new(LiveStroke::default());
    let timer = StoredValue::new(None::<i32>);

    let setup: Rc<dyn Fn()> = {
        let (ctx, cv, size, ops) = (ctx.clone(), cv.clone(), size.clone(), ops.clone());
        Rc::new(move || {
            if let Some(t) = timer.try_update_value(Option::take).flatten() {
                clear_timeout(t);
            }
            let s = size.get_untracked();
            if s <= 0.0 {
                return;
            }
            let scale = device_pixel_ratio().min((MAX_PIXELS / (s * s * aspect)).sqrt());
            let c = setup_canvas(&cv, s, scale, aspect);
            if let Some(c) = &c {
                render_ops(c, &ops.get_untracked());
            }
            *ctx.borrow_mut() = c;
        })
    };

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
    let (o2, o3) = (ops.clone(), ops.clone());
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
                on_change.run(add_op(&o2.get_untracked(), Op::Stroke(op)));
            }),
            max_y: Box::new(move || aspect),
            gestures: Some(Gestures {
                get_pan_mode: Box::new(move || pan_mode.get_untracked()),
                on_pan: Box::new(move |dx, dy| on_pan.run((dx, dy))),
                on_cancel: Box::new(move || {
                    l3.reset();
                    if let Some(c) = c3.borrow().as_ref() {
                        render_ops(c, &o3.get_untracked());
                    }
                }),
            }),
        },
    );
    let guards = StoredValue::new_local(Some((input, flush)));
    {
        let cv = cv.clone();
        on_cleanup(move || {
            if let Some(t) = timer.try_update_value(Option::take).flatten() {
                clear_timeout(t);
            }
            if let Some((_, flush)) = guards.try_update_value(|g| g.take()).flatten() {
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
        let (ctx, setup, size) = (ctx.clone(), setup.clone(), size.clone());
        effect(move || {
            let s = size.get();
            if s <= 0.0 {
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
    effect(move || {
        let o = ops.get();
        if let Some(c) = ctx.borrow().as_ref() {
            render_ops(c, &o);
        }
    });

    let s3 = size.clone();
    canvas
        .attr("aria-label", "紙面の手書き")
        .class("absolute inset-0 touch-none select-none")
        .attr(
            "style",
            "-webkit-user-select:none;-webkit-touch-callout:none",
        )
        .dyn_style("width", move || Some(format!("{}px", size.get())))
        .dyn_style("height", move || Some(format!("{}px", s3.get() * aspect)))
        .into()
}
