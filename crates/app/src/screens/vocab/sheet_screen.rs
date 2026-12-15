//! 紙の小テスト（仕様書 13.4.1）。PDF ビューアーのように紙面を拡大・縮小・移動でき、紙面に直接書く。
//! 拡大・縮小は下のバーと＋−ボタンだけ（ピンチ・Ctrl＋ホイールでは変えない。書く操作とぶつからないように）。
//! 2本指、「移動」の道具（または設定の「ペンだけで書く」のときの指）で動かす。
//! PDF（問題だけ / 書き込みつき）をダウンロードできる。

use crate::reactive::{Callback, Rw, Signal, StoredValue, memo, on_cleanup};
use kakitori_core::ink::{ERASER_WIDTH, Op, Tool, clear_all, redo_step, undo_step};
use kakitori_core::vocab::sheet::{circled, sheet_answer_text};
use wasm_bindgen::{JsCast, JsValue};

use super::paper::sheet_paper;
use super::sheet::{SheetFileKind, download_pdf, sheet_pdf};
use crate::components::quiz::{ToolBar, tool_bar};
use crate::components::{IconName, btn, icon};
use crate::dom::{
    InkShortcut, cancel_animation_frame, document, ink_shortcut, on_event_nonpassive,
    on_window_keydown, request_animation_frame, should_ignore_key, window,
};
use crate::handwriting::canvas::watch_size;
use crate::handwriting::{Sheet, sheet_ink};
use crate::screens::ui::guard_route;
use crate::screens::write::{Finish, finish_dialogs};
use crate::state::quiz::vocab_quiz;
use crate::state::router::Route;
use crate::state::settings::settings;
use crate::state::spawn;
use crate::state::vocab::words;
use crate::view::{View, dyn_view, el, many, show, untrack};

/// 紙面の太さは紙の幅に対する割合なので、1問ずつの欄より細くする
const PEN_SCALE: f64 = 0.2;
const MIN_ZOOM: f64 = 0.5;
const MAX_ZOOM: f64 = 5.0;
/// バーは対数の目盛り（50〜500% のどこでも同じ手ざわり）
const SLIDER_MAX: f64 = 100.0;

fn clamp_zoom(z: f64) -> f64 {
    ((z * 100.0).round() / 100.0).clamp(MIN_ZOOM, MAX_ZOOM)
}
fn to_slider(z: f64) -> f64 {
    (z / MIN_ZOOM).ln() / (MAX_ZOOM / MIN_ZOOM).ln() * SLIDER_MAX
}
/// 倍率は 5% 刻みにそろえる
fn from_slider(v: f64) -> f64 {
    (MIN_ZOOM * (MAX_ZOOM / MIN_ZOOM).powf(v / SLIDER_MAX) * 20.0).round() / 20.0
}

const ZOOM_BTN: &str = "inline-flex min-h-11 min-w-11 items-center justify-center rounded-lg border border-stone-300 bg-white disabled:opacity-40";

pub fn sheet_screen() -> View {
    let quiz = vocab_quiz();
    let tool = Rw::new(Tool::Pen);
    let hand = Rw::new(false);
    let zoom = Rw::new(1.0_f64);
    let fit_width = Rw::new(0.0_f64);
    let scroller = StoredValue::new(None::<web_sys::HtmlElement>);
    let page = StoredValue::new(None::<web_sys::HtmlElement>);
    let redo = Rw::new(Vec::<Op>::new());
    let finish = Finish::new(quiz, Route::EnGrade, Route::En);
    let pdf_busy = Rw::new(false);
    let menu_open = Rw::new(false);
    let pdf_error = Rw::new(String::new());
    let dont_know_open = Rw::new(false);

    let sheet = memo(move || quiz.sheet.get());
    let ops = quiz.page_ink;
    let total = memo(move || quiz.len());
    let size = memo(move || (fit_width.get() * zoom.get()).max(200.0));
    // 「分からない」を押した問題の正しい答え（紙面に赤で書く）。ほかの問題は空
    let shown_answers = memo(move || {
        let ids = quiz.quiz.with(|q| {
            q.as_ref()
                .map(|q| q.question_ids.clone())
                .unwrap_or_default()
        });
        ids.iter()
            .enumerate()
            .map(|(i, id)| {
                if !quiz.gave_up_at(i) {
                    return String::new();
                }
                words()
                    .get(id)
                    .map(|w| sheet_answer_text(&w, quiz.kind_at_tracked(i)))
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
    });

    guard_route(quiz, Route::EnSheet);

    let set_ink = move |next: Vec<Op>, next_redo: Vec<Op>| {
        quiz.set_page_ink(next);
        redo.set(next_redo);
    };
    let undo_ink = move || {
        let (mut o, mut r) = (ops.get_untracked(), redo.get_untracked());
        undo_step(&mut o, &mut r);
        set_ink(o, r);
    };
    let redo_ink = move || {
        let (mut o, mut r) = (ops.get_untracked(), redo.get_untracked());
        redo_step(&mut o, &mut r);
        set_ink(o, r);
    };

    // 紙面の左上が、スクロールする枠のどこに見えているか
    let page_origin = move || {
        let el = scroller.try_with_value(Clone::clone).flatten()?;
        let pg = page.try_with_value(Clone::clone).flatten()?;
        let r = el.get_bounding_client_rect();
        let pr = pg.get_bounding_client_rect();
        Some((pr.left() - r.left(), pr.top() - r.top()))
    };
    // 倍率を変えて描き直す。見えている所の真ん中が動かないようにスクロールを合わせる
    let zoom_to = move |next: f64| {
        let Some(el) = scroller.try_with_value(Clone::clone).flatten() else {
            return;
        };
        let z = clamp_zoom(next);
        if z == zoom.get_untracked() {
            return;
        }
        let (cx, cy) = (
            el.client_width() as f64 / 2.0,
            el.client_height() as f64 / 2.0,
        );
        let s0 = size.get_untracked();
        let at = page_origin().map(|(ax, ay)| ((cx - ax) / s0, (cy - ay) / s0));
        zoom.set(z);
        let s1 = size.get_untracked();
        // 画面の描き直しを待たずに大きさを当てて、新しい位置を測る
        if let (Some(pg), Some(h)) = (
            page.try_with_value(Clone::clone).flatten(),
            sheet.with_untracked(|s| s.as_ref().map(|s| s.height)),
        ) {
            let st = web_sys::HtmlElement::style(&pg);
            let _ = st.set_property("width", &format!("{s1}px"));
            let _ = st.set_property("height", &format!("{}px", s1 * h));
        }
        let (Some((x, y)), Some((ax2, ay2))) = (at, page_origin()) else {
            return;
        };
        el.set_scroll_left(el.scroll_left() + (ax2 - (cx - x * s1)) as i32);
        el.set_scroll_top(el.scroll_top() + (ay2 - (cy - y * s1)) as i32);
    };
    // ＋−ボタン・キー: 25% ずつ（25% の倍数にそろえる）
    let step_zoom = move |dir: i32| {
        let z = zoom.get_untracked();
        zoom_to(if dir > 0 {
            (z * 4.0 + 1e-6).floor() / 4.0 + 0.25
        } else {
            (z * 4.0 - 1e-6).ceil() / 4.0 - 0.25
        });
    };
    // バーを動かしている間は、1コマに1回だけ描き直す
    let pending_zoom = StoredValue::new(None::<f64>);
    let zoom_frame = StoredValue::new(0_i32);
    let on_slide = move |v: f64| {
        pending_zoom.set_value(Some(from_slider(v)));
        if zoom_frame.get_value() != 0 {
            return;
        }
        zoom_frame.set_value(request_animation_frame(move || {
            zoom_frame.set_value(0);
            if let Some(z) = pending_zoom.try_update_value(Option::take).flatten() {
                zoom_to(z);
            }
        }));
    };
    on_cleanup(move || {
        if let Some(f) = zoom_frame.try_with_value(|f| *f).filter(|f| *f != 0) {
            cancel_animation_frame(f);
        }
    });

    // この画面ではブラウザのページの拡大（ピンチ・Ctrl＋ホイール・iOS のジェスチャー）を止める
    on_event_nonpassive(window().into(), "wheel", |e| {
        if let Some(w) = e.dyn_ref::<web_sys::WheelEvent>()
            && (w.ctrl_key() || w.meta_key())
        {
            e.prevent_default();
        }
    });
    on_event_nonpassive(document().into(), "gesturestart", |e| e.prevent_default());
    on_event_nonpassive(document().into(), "gesturechange", |e| e.prevent_default());
    on_event_nonpassive(document().into(), "touchmove", |e| {
        if let Some(t) = e.dyn_ref::<web_sys::TouchEvent>()
            && t.touches().length() > 1
            && e.cancelable()
        {
            e.prevent_default();
        }
    });

    let download = move |with_ink: bool| {
        let Some(layout) = sheet.get_untracked() else {
            return;
        };
        if pdf_busy.get_untracked() {
            return;
        }
        pdf_busy.set(true);
        pdf_error.set(String::new());
        menu_open.set(false);
        let ink = with_ink.then(|| ops.get_untracked());
        spawn(async move {
            match sheet_pdf(&layout, None, ink.as_deref()).await {
                Ok(bytes) => download_pdf(
                    &bytes,
                    if with_ink {
                        SheetFileKind::Written
                    } else {
                        SheetFileKind::Questions
                    },
                ),
                Err(e) => pdf_error.set(format!("PDF を作れませんでした: {e}")),
            }
            pdf_busy.set(false);
        });
    };

    on_window_keydown(move |e| {
        if should_ignore_key(&e, true) {
            return;
        }
        if let Some(s) = ink_shortcut(&e) {
            e.prevent_default();
            match s {
                InkShortcut::Undo => undo_ink(),
                InkShortcut::Redo => redo_ink(),
            }
            return;
        }
        if e.ctrl_key() || e.meta_key() || e.alt_key() {
            return;
        }
        match e.key().as_str() {
            "e" => {
                hand.set(false);
                tool.update(|t| {
                    *t = if *t == Tool::Pen {
                        Tool::Eraser
                    } else {
                        Tool::Pen
                    }
                });
            }
            "h" => hand.update(|h| *h = !*h),
            "+" | "=" => step_zoom(1),
            "-" => step_zoom(-1),
            "0" => zoom_to(1.0),
            _ => {}
        }
    });

    let toggle_details = |sig: Rw<bool>| {
        move |e: web_sys::Event| {
            if let Some(d) = e
                .target()
                .and_then(|t| t.dyn_into::<web_sys::HtmlDetailsElement>().ok())
            {
                sig.set(d.open());
            }
        }
    };
    let error_line = move |f: Box<dyn Fn() -> String>| {
        dyn_view(move || {
            let e = f();
            if e.is_empty() {
                return View::None;
            }
            el("p")
                .class("px-3 text-sm text-red-700")
                .attr("role", "alert")
                .text(&e)
                .into()
        })
    };

    let top_bar = move || -> View {
        el("div")
            .class("flex items-center gap-1.5 px-2 sm:gap-2 sm:px-3")
            .child(
                el("button")
                    .class(&format!("{} shrink-0 px-0", btn::SMALL))
                    .attr("aria-label", "中断")
                    .attr("title", "中断")
                    .on("click", move |_| finish.confirm_quit.set(true))
                    .child(icon(IconName::Close, "size-6")),
            )
            .child(
                el("span")
                    .class("font-bold max-md:hidden")
                    .dyn_text(move || format!("小テスト {}問", total.get())),
            )
            .child(
                el("details")
                    .class("relative")
                    .dyn_prop_bool("open", move || menu_open.get())
                    .on("toggle", toggle_details(menu_open))
                    .child(
                        el("summary")
                            .class(&format!(
                                "{ZOOM_BTN} cursor-pointer list-none gap-1 px-2 [&::-webkit-details-marker]:hidden"
                            ))
                            .attr("aria-label", "PDF")
                            .child(icon(IconName::Pdf, "size-6"))
                            .child(el("span").class("text-sm max-sm:hidden").text("PDF")),
                    )
                    .child(
                        el("div")
                            .class("absolute left-0 z-20 mt-1 grid w-60 gap-1 rounded-xl border border-stone-300 bg-white p-2 shadow-lg max-sm:-left-24")
                            .child(
                                el("button")
                                    .class(btn::SMALL)
                                    .dyn_bool_attr("disabled", move || pdf_busy.get())
                                    .on("click", move |_| download(false))
                                    .text("問題をダウンロード"),
                            )
                            .child(
                                el("button")
                                    .class(btn::SMALL)
                                    .dyn_bool_attr("disabled", move || pdf_busy.get())
                                    .on("click", move |_| download(true))
                                    .text("書き込みつきでダウンロード"),
                            )
                            .child(show(
                                move || ops.with(Vec::is_empty),
                                move || {
                                    el("button")
                                        .class("mt-1 border-t border-stone-200 pt-2 text-sm text-stone-600 underline")
                                        .on("click", move |_| quiz.use_cards())
                                        .text("紙面ではなく1問ずつの画面で解く")
                                        .into()
                                },
                            )),
                    ),
            )
            // 「分からない」（2026-12-08 ユーザー要望）: 問題の番号を押すと×で決め、紙面に正しい答えを赤で書く
            .child(
                el("details")
                    .class("relative")
                    .dyn_prop_bool("open", move || dont_know_open.get())
                    .on("toggle", toggle_details(dont_know_open))
                    .child(
                        el("summary")
                            .class(&format!(
                                "{ZOOM_BTN} cursor-pointer list-none px-2 text-sm whitespace-nowrap [&::-webkit-details-marker]:hidden"
                            ))
                            .attr("data-testid", "dont-know")
                            .text("分からない"),
                    )
                    .child(
                        el("div")
                            .class("absolute left-0 z-20 mt-1 w-64 rounded-xl border border-stone-300 bg-white p-2 shadow-lg max-sm:-left-28")
                            .child(
                                el("p")
                                    .class("mb-2 text-sm text-stone-600")
                                    .text("分からない問題を押すと、×にして答えを赤で出します。"),
                            )
                            .child(el("div").class("grid grid-cols-5 gap-1").dyn_view(move || {
                                let n = total.get();
                                untrack(|| {
                                    many((0..n).map(|i| {
                                        let gave = move || quiz.gave_up_at(i);
                                        el("button")
                                            .dyn_class(move || {
                                                format!(
                                                    "min-h-11 rounded-lg border text-lg {}",
                                                    if gave() {
                                                        "border-red-600 bg-red-50 text-red-700"
                                                    } else {
                                                        "border-stone-300 bg-white"
                                                    },
                                                )
                                            })
                                            .attr("aria-label", &format!("{}問目を分からないにする", i + 1))
                                            .dyn_attr("aria-pressed", move || Some(gave().to_string()))
                                            .dyn_bool_attr("disabled", gave)
                                            .on("click", move |_| quiz.give_up(i))
                                            .text(&circled(i))
                                            .into()
                                    }))
                                })
                            })),
                    ),
            )
            .child(el("span").class("flex-1"))
            .child(
                el("button")
                    .class("inline-flex min-h-11 items-center rounded-lg bg-stone-900 px-3 font-bold whitespace-nowrap text-white")
                    .attr("aria-label", "採点へ進む")
                    .on("click", move |_| finish.to_grading(false))
                    .text("採点へ")
                    .child(el("span").class("max-sm:hidden").text("進む")),
            )
            .into()
    };

    let zoom_bar = move || -> View {
        el("div")
            .class("flex items-center justify-center gap-1.5 px-2 sm:gap-2 sm:px-3")
            .attr("role", "group")
            .attr("aria-label", "拡大・縮小")
            .child(
                el("button")
                    .class(ZOOM_BTN)
                    .attr("aria-label", "縮小")
                    .attr("title", "縮小（−）")
                    .dyn_bool_attr("disabled", move || zoom.get() <= MIN_ZOOM)
                    .on("click", move |_| step_zoom(-1))
                    .child(icon(IconName::ZoomOut, "size-6")),
            )
            .child(
                el("input")
                    .attr("type", "range")
                    .class("h-11 min-w-0 flex-1 cursor-pointer accent-stone-900 sm:max-w-96")
                    .attr("min", "0")
                    .attr("max", &SLIDER_MAX.to_string())
                    .attr("step", "any")
                    .dyn_prop("value", move || JsValue::from_f64(to_slider(zoom.get())))
                    .attr("aria-label", "倍率")
                    .dyn_attr("aria-valuetext", move || {
                        Some(format!("{}%", (zoom.get() * 100.0).round()))
                    })
                    .on("input", move |e| {
                        if let Some(i) = e
                            .target()
                            .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
                        {
                            on_slide(i.value_as_number())
                        }
                    })
                    .attr("data-testid", "zoom-slider"),
            )
            .child(
                el("button")
                    .class(ZOOM_BTN)
                    .attr("aria-label", "拡大")
                    .attr("title", "拡大（＋）")
                    .dyn_bool_attr("disabled", move || zoom.get() >= MAX_ZOOM)
                    .on("click", move |_| step_zoom(1))
                    .child(icon(IconName::ZoomIn, "size-6")),
            )
            .child(
                el("span")
                    .class("w-12 text-center text-sm tabular-nums sm:w-14 sm:text-base")
                    .attr("data-testid", "zoom")
                    .dyn_text(move || format!("{}%", (zoom.get() * 100.0).round())),
            )
            .child(
                el("button")
                    .class(&format!("{ZOOM_BTN} gap-1 px-2"))
                    .attr("aria-label", "幅に合わせる")
                    .attr("title", "幅に合わせる（0）")
                    .on("click", move |_| zoom_to(1.0))
                    .child(icon(IconName::FitWidth, "size-6"))
                    .child(
                        el("span")
                            .class("text-sm max-lg:hidden")
                            .text("幅に合わせる"),
                    ),
            )
            .into()
    };

    let has_quiz = memo(move || quiz.quiz.with(Option::is_some));
    let body = move || -> View {
        let Some(s) = sheet.get() else {
            return View::None;
        };
        if !has_quiz.get() {
            return View::None;
        }
        untrack(move || {
            let h = s.height;
            let boxes = s.answers.clone();
            let layout = s.clone();
            let scroll_box = el("div")
                .class("min-h-0 flex-1 overflow-auto bg-stone-200 p-2")
                .attr("data-testid", "sheet-scroller");
            let sc = scroll_box.0.clone();
            scroller.set_value(sc.clone().dyn_into::<web_sys::HtmlElement>().ok());
            // 「幅に合わせる」の大きさ（紙面の外に少し余白）
            let e2 = sc.clone();
            let watch = StoredValue::new(watch_size(&sc, move |_, _| {
                fit_width.set((e2.client_width() as f64 - 16.0).min(1100.0))
            }));
            let _ = watch;
            let page_view = move || -> View {
                let (s1, s2) = (size, size);
                let pg = el("div")
                    .class("relative mx-auto bg-white shadow-md")
                    .dyn_style("width", move || Some(format!("{}px", s1.get())))
                    .dyn_style("height", move || Some(format!("{}px", s2.get() * h)))
                    .attr("data-testid", "sheet-page");
                page.set_value(pg.0.clone().dyn_into::<web_sys::HtmlElement>().ok());
                pg.child(sheet_paper(
                    layout.clone(),
                    Some(Signal::derive(move || Some(shown_answers.get()))),
                ))
                // 答えを書く場所（見えない。自動テストで場所を知るため）
                .children(
                    boxes
                        .iter()
                        .enumerate()
                        .map(|(i, r)| {
                            let r = *r;
                            let (a, b, c, d) = (size, size, size, size);
                            el("div")
                                .class("pointer-events-none absolute")
                                .dyn_style("left", move || Some(format!("{}px", r.x * a.get())))
                                .dyn_style("top", move || Some(format!("{}px", r.y * b.get())))
                                .dyn_style("width", move || Some(format!("{}px", r.w * c.get())))
                                .dyn_style("height", move || Some(format!("{}px", r.h * d.get())))
                                .attr("data-testid", "answer-box")
                                .attr("data-index", &i.to_string())
                                .attr("aria-hidden", "true")
                                .into()
                        })
                        .collect(),
                )
                .child(sheet_ink(Sheet {
                    ops: ops.into(),
                    size: size.into(),
                    aspect: h,
                    tool: Signal::derive(move || if hand.get() { Tool::Pen } else { tool.get() }),
                    width: Signal::derive(move || {
                        (if tool.get() == Tool::Pen {
                            settings().with(|s| s.pen_width.value())
                        } else {
                            ERASER_WIDTH
                        }) * PEN_SCALE
                    }),
                    pen_only: Signal::derive(move || settings().with(|s| s.pen_only)),
                    pan_mode: hand.into(),
                    on_pan: Callback::new(move |(dx, dy): (f64, f64)| {
                        if let Some(el) = scroller.try_with_value(Clone::clone).flatten() {
                            el.set_scroll_left(el.scroll_left() + dx as i32);
                            el.set_scroll_top(el.scroll_top() + dy as i32);
                        }
                    }),
                    on_change: Callback::new(move |o| set_ink(o, vec![])),
                }))
                .into()
            };
            el("div")
                .class("flex h-dvh touch-pan-x touch-pan-y flex-col gap-2 pt-[max(0.5rem,env(safe-area-inset-top))] pb-[max(0.5rem,env(safe-area-inset-bottom))]")
                // 1段目: 中断・PDF・採点へ。2段目: 道具。いちばん下: 拡大・縮小のバー（指が届きやすい所）
                .child(top_bar())
                .child(el("div").class("px-2 sm:px-3").child(tool_bar(ToolBar {
                    tool: Signal::derive(move || if hand.get() { Tool::Pen } else { tool.get() }),
                    can_undo: Signal::derive(move || ops.with(|o| !o.is_empty())),
                    can_redo: Signal::derive(move || redo.with(|r| !r.is_empty())),
                    on_tool: Callback::new(move |t| {
                        tool.set(t);
                        hand.set(false);
                    }),
                    on_undo: Callback::new(move |_| undo_ink()),
                    on_redo: Callback::new(move |_| redo_ink()),
                    on_clear: Callback::new(move |_| {
                        set_ink(ops.with_untracked(|o| clear_all(o)), vec![])
                    }),
                    hand: Some((hand.into(), Callback::new(move |_| hand.update(|h| *h = !*h)))),
                })))
                .child(error_line(Box::new(move || pdf_error.get())))
                .child(error_line(Box::new(move || {
                    let e = quiz.save_error.get();
                    if e.is_empty() {
                        e
                    } else {
                        format!("保存できませんでした: {e}")
                    }
                })))
                .child(scroll_box.child(show(move || fit_width.get() > 0.0, page_view)))
                .child(zoom_bar())
                .into()
        })
    };

    many([dyn_view(body), finish_dialogs(finish, false)])
}
