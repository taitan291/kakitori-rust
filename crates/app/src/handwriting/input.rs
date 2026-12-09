//! Pointer Events を受けて点を集める（前の版の handwriting/input.ts。設計計画書 4.2）。
//! スクロール・拡大・長押しメニュー・文字選択を止める

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kakitori_core::ink::{StrokeOp, Tool, normalize_point};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{AddEventListenerOptions, Event, HtmlCanvasElement, PointerEvent, TouchEvent};

pub struct InputOptions {
    pub get_tool: Box<dyn Fn() -> Tool>,
    pub get_width: Box<dyn Fn() -> f64>,
    /// true なら Apple Pencil などのペン入力だけを受け付ける
    pub get_pen_only: Box<dyn Fn() -> bool>,
    /// 書いている途中（点が増えるたび）。from は新しく増えた最初の点の位置
    pub on_progress: Box<dyn Fn(&StrokeOp, usize)>,
    /// 1画を書き終えた
    pub on_stroke_end: Box<dyn Fn(StrokeOp)>,
    /// y の最大（高さ ÷ 幅）
    pub max_y: Box<dyn Fn() -> f64>,
    /// 紙面（拡大縮小できる）のときの、移動の操作（仕様書 13.4.1）
    pub gestures: Option<Gestures>,
}

pub struct Gestures {
    /// true なら1本指（またはマウス・ペン）で紙面を動かす（「移動」の道具）
    pub get_pan_mode: Box<dyn Fn() -> bool>,
    /// 紙面を動かす量（画面の px）
    pub on_pan: Box<dyn Fn(f64, f64)>,
    /// 書きかけの線を捨てた（2本目の指が触れたとき）
    pub on_cancel: Box<dyn Fn()>,
}

#[derive(PartialEq, Clone, Copy)]
enum Mode {
    None,
    Draw,
    Pan,
    Two,
}

struct State {
    current: Option<StrokeOp>,
    pointer_id: Option<i32>,
    touches: HashMap<i32, (f64, f64)>,
    mode: Mode,
    last: (f64, f64),
    last_center: (f64, f64),
    last_count: usize,
}

/// 付けたイベントを外す（drop で外れる）
pub struct InputGuard {
    canvas: HtmlCanvasElement,
    listeners: Vec<(&'static str, Closure<dyn FnMut(Event)>, bool)>,
}

impl Drop for InputGuard {
    fn drop(&mut self) {
        for (name, f, capture) in &self.listeners {
            let _ = self.canvas.remove_event_listener_with_callback_and_bool(
                name,
                f.as_ref().unchecked_ref(),
                *capture,
            );
        }
    }
}

pub fn attach_input(canvas: &HtmlCanvasElement, o: InputOptions) -> InputGuard {
    let o = Rc::new(o);
    let st = Rc::new(RefCell::new(State {
        current: None,
        pointer_id: None,
        touches: HashMap::new(),
        mode: Mode::None,
        last: (0.0, 0.0),
        last_center: (0.0, 0.0),
        last_count: 0,
    }));
    let cv = canvas.clone();

    let to_point = {
        let cv = cv.clone();
        let o = o.clone();
        move |e: &PointerEvent| {
            let r = cv.get_bounding_client_rect();
            let w = if r.width() > 0.0 { r.width() } else { 1.0 };
            let mut pt = normalize_point(
                e.client_x() as f64 - r.left(),
                e.client_y() as f64 - r.top(),
                w,
                (o.max_y)(),
            );
            // 筆圧はペンのときだけ使う（マウスや指は決まった値なので、速さから決める）
            if e.pointer_type() == "pen" && e.pressure() > 0.0 {
                pt.p = Some(e.pressure() as f64);
            }
            pt
        }
    };
    let to_point = Rc::new(to_point);
    let capture = {
        let cv = cv.clone();
        move |e: &PointerEvent| {
            let _ = cv.set_pointer_capture(e.pointer_id());
        }
    };
    let capture = Rc::new(capture);
    let center = |s: &State| {
        let n = s.touches.len().max(1) as f64;
        let (x, y) = s
            .touches
            .values()
            .fold((0.0, 0.0), |a, t| (a.0 + t.0, a.1 + t.1));
        (x / n, y / n)
    };

    let down = {
        let (o, st, to_point, capture) = (o.clone(), st.clone(), to_point.clone(), capture.clone());
        move |e: Event| {
            let Ok(e) = e.dyn_into::<PointerEvent>() else {
                return;
            };
            e.prevent_default();
            let mut s = st.borrow_mut();
            let g = o.gestures.as_ref();
            if let Some(g) = g
                && e.pointer_type() == "touch"
            {
                s.touches
                    .insert(e.pointer_id(), (e.client_x() as f64, e.client_y() as f64));
                if s.touches.len() >= 2 {
                    // 2本目の指: 書きかけの線を捨てて、2本指で紙面を動かす（拡大・縮小はしない）
                    if s.current.take().is_some() {
                        drop(s);
                        (g.on_cancel)();
                        s = st.borrow_mut();
                    }
                    s.pointer_id = None;
                    s.mode = Mode::Two;
                    s.last_center = center(&s);
                    s.last_count = s.touches.len();
                    capture(&e);
                    return;
                }
            }
            if s.current.is_some() || s.mode != Mode::None {
                return;
            }
            if let Some(g) = g
                && ((g.get_pan_mode)() || ((o.get_pen_only)() && e.pointer_type() != "pen"))
            {
                s.mode = Mode::Pan;
                s.pointer_id = Some(e.pointer_id());
                s.last = (e.client_x() as f64, e.client_y() as f64);
                capture(&e);
                return;
            }
            if (o.get_pen_only)() && e.pointer_type() != "pen" {
                return;
            }
            if e.pointer_type() == "mouse" && e.button() != 0 {
                return;
            }
            s.mode = Mode::Draw;
            s.pointer_id = Some(e.pointer_id());
            capture(&e);
            let op = StrokeOp {
                tool: (o.get_tool)(),
                width: (o.get_width)(),
                points: vec![to_point(&e)],
            };
            s.current = Some(op);
            let cur = s.current.clone().unwrap();
            drop(s);
            (o.on_progress)(&cur, 0);
        }
    };

    let mv = {
        let (o, st, to_point) = (o.clone(), st.clone(), to_point.clone());
        move |e: Event| {
            let Ok(e) = e.dyn_into::<PointerEvent>() else {
                return;
            };
            let mut s = st.borrow_mut();
            let g = o.gestures.as_ref();
            if g.is_some() && s.touches.contains_key(&e.pointer_id()) {
                s.touches
                    .insert(e.pointer_id(), (e.client_x() as f64, e.client_y() as f64));
            }
            if let Some(g) = g {
                if s.mode == Mode::Two {
                    e.prevent_default();
                    if !s.touches.contains_key(&e.pointer_id()) {
                        return;
                    }
                    let c = center(&s);
                    // 指の数が変わったときは中心が跳ぶので、動かさずに合わせ直す
                    let pan = (s.touches.len() == s.last_count)
                        .then(|| (s.last_center.0 - c.0, s.last_center.1 - c.1));
                    s.last_center = c;
                    s.last_count = s.touches.len();
                    drop(s);
                    if let Some((dx, dy)) = pan {
                        (g.on_pan)(dx, dy);
                    }
                    return;
                }
                if s.mode == Mode::Pan && Some(e.pointer_id()) == s.pointer_id {
                    e.prevent_default();
                    let (x, y) = (e.client_x() as f64, e.client_y() as f64);
                    let d = (s.last.0 - x, s.last.1 - y);
                    s.last = (x, y);
                    drop(s);
                    (g.on_pan)(d.0, d.1);
                    return;
                }
            }
            if s.current.is_none() || Some(e.pointer_id()) != s.pointer_id {
                return;
            }
            e.prevent_default();
            let events = e.get_coalesced_events();
            let cur = s.current.as_mut().unwrap();
            let from = cur.points.len();
            if events.length() == 0 {
                cur.points.push(to_point(&e));
            } else {
                for ev in events.iter() {
                    if let Ok(ev) = ev.dyn_into::<PointerEvent>() {
                        cur.points.push(to_point(&ev));
                    }
                }
            }
            let cur = cur.clone();
            drop(s);
            (o.on_progress)(&cur, from);
        }
    };

    let up = {
        let (o, st) = (o.clone(), st.clone());
        move |e: Event| {
            let Ok(e) = e.dyn_into::<PointerEvent>() else {
                return;
            };
            let mut s = st.borrow_mut();
            s.touches.remove(&e.pointer_id());
            if s.mode == Mode::Two {
                // 指がすべて離れるまで、残った指では書かない
                if s.touches.is_empty() {
                    s.mode = Mode::None;
                }
                return;
            }
            if s.mode == Mode::Pan && Some(e.pointer_id()) == s.pointer_id {
                s.mode = Mode::None;
                s.pointer_id = None;
                return;
            }
            if s.current.is_none() || Some(e.pointer_id()) != s.pointer_id {
                return;
            }
            e.prevent_default();
            let op = s.current.take().unwrap();
            s.pointer_id = None;
            s.mode = Mode::None;
            drop(s);
            (o.on_stroke_end)(op);
        }
    };

    let up = Rc::new(RefCell::new(up));
    let up2 = up.clone();
    let mut listeners: Vec<(&'static str, Closure<dyn FnMut(Event)>, bool)> = vec![
        ("pointerdown", Closure::new(down), false),
        ("pointermove", Closure::new(mv), false),
        (
            "pointerup",
            Closure::new(move |e| (up.borrow_mut())(e)),
            false,
        ),
        (
            "pointercancel",
            Closure::new(move |e| (up2.borrow_mut())(e)),
            false,
        ),
    ];
    for name in ["contextmenu", "selectstart", "gesturestart"] {
        listeners.push((name, Closure::new(|e: Event| e.prevent_default()), false));
    }
    for (name, f, capture) in &listeners {
        let _ = canvas.add_event_listener_with_callback_and_bool(
            name,
            f.as_ref().unchecked_ref(),
            *capture,
        );
    }
    // iOS Safari: 長押しの拡大鏡・ダブルタップ拡大・ピンチを止める
    let opts = AddEventListenerOptions::new();
    opts.set_passive(false);
    for name in ["touchstart", "touchmove"] {
        let f: Closure<dyn FnMut(Event)> = Closure::new(|e: Event| {
            if let Some(t) = e.dyn_ref::<TouchEvent>()
                && t.cancelable()
            {
                t.prevent_default();
            }
        });
        let _ = canvas.add_event_listener_with_callback_and_add_event_listener_options(
            name,
            f.as_ref().unchecked_ref(),
            &opts,
        );
        listeners.push((name, f, false));
    }
    InputGuard {
        canvas: canvas.clone(),
        listeners,
    }
}
