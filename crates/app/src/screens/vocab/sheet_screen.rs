//! 紙の小テスト（仕様書 13.4.1）。PDF ビューアーのように紙面を拡大・縮小・移動でき、紙面に直接書く。
//! 拡大・縮小は下のバーと＋−ボタンだけ（ピンチ・Ctrl＋ホイールでは変えない。書く操作とぶつからないように）。
//! 2本指、「移動」の道具（または設定の「ペンだけで書く」のときの指）で動かす。
//! PDF（問題だけ / 書き込みつき）をダウンロードできる。

use kakitori_core::ink::{ERASER_WIDTH, Op, Tool, clear_all, redo_step, undo_step};
use kakitori_core::vocab::sheet::{circled, sheet_answer_text};
use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::paper::SheetPaper;
use super::sheet::{SheetFileKind, download_pdf, sheet_pdf};
use crate::components::quiz::ToolBar;
use crate::components::{Dialog, Icon, IconName, btn};
use crate::dom::{
    InkShortcut, cancel_animation_frame, document, ink_shortcut, on_event_nonpassive,
    on_window_keydown, request_animation_frame, should_ignore_key, window,
};
use crate::handwriting::SheetInk;
use crate::handwriting::canvas::watch_size;
use crate::screens::kanji::answer::QuitDialog;
use crate::screens::ui::guard_route;
use crate::state::quiz::vocab_quiz;
use crate::state::router::{Route, go};
use crate::state::settings::settings;
use crate::state::spawn;
use crate::state::vocab::words;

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

#[component]
pub fn SheetScreen() -> impl IntoView {
    let quiz = vocab_quiz();
    let tool = RwSignal::new(Tool::Pen);
    let hand = RwSignal::new(false);
    let zoom = RwSignal::new(1.0_f64);
    let fit_width = RwSignal::new(0.0_f64);
    let scroller = NodeRef::<html::Div>::new();
    let page = NodeRef::<html::Div>::new();
    let redo = RwSignal::new(Vec::<Op>::new());
    let blank_list = RwSignal::new(Vec::<usize>::new());
    let confirm_blank = RwSignal::new(false);
    let confirm_quit = RwSignal::new(false);
    let pdf_busy = RwSignal::new(false);
    let menu_open = RwSignal::new(false);
    let pdf_error = RwSignal::new(String::new());
    let dont_know_open = RwSignal::new(false);

    let sheet = Memo::new(move |_| quiz.sheet.get());
    let ops = quiz.page_ink;
    let total = Memo::new(move |_| quiz.len());
    let size = Signal::derive(move || (fit_width.get() * zoom.get()).max(200.0));
    // 「分からない」を押した問題の正しい答え（紙面に赤で書く）。ほかの問題は空
    let shown_answers = Memo::new(move |_| {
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

    // 「幅に合わせる」の大きさ（紙面の外に少し余白）
    let watch = StoredValue::new_local(None);
    Effect::new(move |_| {
        let Some(el) = scroller.get() else { return };
        let e2 = el.clone();
        watch.set_value(watch_size(&el, move |_, _| {
            fit_width.set((e2.client_width() as f64 - 16.0).min(1100.0))
        }));
    });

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
        let el = scroller.get_untracked()?;
        let pg = page.get_untracked()?;
        let r = el.get_bounding_client_rect();
        let pr = pg.get_bounding_client_rect();
        Some((pr.left() - r.left(), pr.top() - r.top()))
    };
    // 倍率を変えて描き直す。見えている所の真ん中が動かないようにスクロールを合わせる
    let zoom_to = move |next: f64| {
        let Some(el) = scroller.get_untracked() else {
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
            page.get_untracked(),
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
        if let Some(f) = zoom_frame.try_get_value().filter(|f| *f != 0) {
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

    let to_grading = move |force: bool| {
        let blanks = quiz.blanks();
        if !blanks.is_empty() && !force {
            blank_list.set(blanks);
            confirm_blank.set(true);
            return;
        }
        confirm_blank.set(false);
        spawn(async move {
            quiz.finish().await;
            go(Route::EnGrade, false);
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

    let toggle_details = |sig: RwSignal<bool>| {
        move |e: web_sys::Event| sig.set(event_target::<web_sys::HtmlDetailsElement>(&e).open())
    };

    let body = move || {
        let s = sheet.get()?;
        quiz.quiz.with(Option::is_some).then_some(())?;
        let h = s.height;
        let boxes = s.answers.clone();
        let layout = s.clone();
        Some(view! {
            <div class="flex h-dvh touch-pan-x touch-pan-y flex-col gap-2 pt-[max(0.5rem,env(safe-area-inset-top))] pb-[max(0.5rem,env(safe-area-inset-bottom))]">
                // 1段目: 中断・PDF・採点へ。2段目: 道具。いちばん下: 拡大・縮小のバー（指が届きやすい所）
                <div class="flex items-center gap-1.5 px-2 sm:gap-2 sm:px-3">
                    <button class=format!("{} shrink-0 px-0", btn::SMALL) aria-label="中断" title="中断" on:click=move |_| confirm_quit.set(true)>
                        <Icon name=IconName::Close />
                    </button>
                    <span class="font-bold max-md:hidden">{move || format!("小テスト {}問", total.get())}</span>
                    <details class="relative" prop:open=menu_open on:toggle=toggle_details(menu_open)>
                        <summary
                            class=format!("{ZOOM_BTN} cursor-pointer list-none gap-1 px-2 [&::-webkit-details-marker]:hidden")
                            aria-label="PDF"
                        >
                            <Icon name=IconName::Pdf />
                            <span class="text-sm max-sm:hidden">"PDF"</span>
                        </summary>
                        <div class="absolute left-0 z-20 mt-1 grid w-60 gap-1 rounded-xl border border-stone-300 bg-white p-2 shadow-lg max-sm:-left-24">
                            <button class=btn::SMALL disabled=pdf_busy on:click=move |_| download(false)>
                                "問題をダウンロード"
                            </button>
                            <button class=btn::SMALL disabled=pdf_busy on:click=move |_| download(true)>
                                "書き込みつきでダウンロード"
                            </button>
                            <Show when=move || ops.with(Vec::is_empty)>
                                <button
                                    class="mt-1 border-t border-stone-200 pt-2 text-sm text-stone-600 underline"
                                    on:click=move |_| quiz.use_cards()
                                >
                                    "紙面ではなく1問ずつの画面で解く"
                                </button>
                            </Show>
                        </div>
                    </details>
                    // 「分からない」（2026-12-08 ユーザー要望）: 問題の番号を押すと×で決め、紙面に正しい答えを赤で書く
                    <details class="relative" prop:open=dont_know_open on:toggle=toggle_details(dont_know_open)>
                        <summary
                            class=format!("{ZOOM_BTN} cursor-pointer list-none px-2 text-sm whitespace-nowrap [&::-webkit-details-marker]:hidden")
                            data-testid="dont-know"
                        >
                            "分からない"
                        </summary>
                        <div class="absolute left-0 z-20 mt-1 w-64 rounded-xl border border-stone-300 bg-white p-2 shadow-lg max-sm:-left-28">
                            <p class="mb-2 text-sm text-stone-600">"分からない問題を押すと、×にして答えを赤で出します。"</p>
                            <div class="grid grid-cols-5 gap-1">
                                {move || {
                                    (0..total.get())
                                        .map(|i| {
                                            let gave = move || quiz.gave_up_at(i);
                                            view! {
                                                <button
                                                    class=move || {
                                                        format!(
                                                            "min-h-11 rounded-lg border text-lg {}",
                                                            if gave() { "border-red-600 bg-red-50 text-red-700" } else { "border-stone-300 bg-white" },
                                                        )
                                                    }
                                                    aria-label=format!("{}問目を分からないにする", i + 1)
                                                    aria-pressed=move || gave().to_string()
                                                    disabled=gave
                                                    on:click=move |_| quiz.give_up(i)
                                                >
                                                    {circled(i)}
                                                </button>
                                            }
                                        })
                                        .collect_view()
                                }}
                            </div>
                        </div>
                    </details>
                    <span class="flex-1"></span>
                    <button
                        class="inline-flex min-h-11 items-center rounded-lg bg-stone-900 px-3 font-bold whitespace-nowrap text-white"
                        aria-label="採点へ進む"
                        on:click=move |_| to_grading(false)
                    >
                        "採点へ"
                        <span class="max-sm:hidden">"進む"</span>
                    </button>
                </div>
                <div class="px-2 sm:px-3">
                    <ToolBar
                        tool=Signal::derive(move || if hand.get() { Tool::Pen } else { tool.get() })
                        can_undo=Signal::derive(move || ops.with(|o| !o.is_empty()))
                        can_redo=Signal::derive(move || redo.with(|r| !r.is_empty()))
                        on_tool=move |t| {
                            tool.set(t);
                            hand.set(false);
                        }
                        on_undo=move |_| undo_ink()
                        on_redo=move |_| redo_ink()
                        on_clear=move |_| set_ink(ops.with_untracked(|o| clear_all(o)), vec![])
                        hand=(Signal::from(hand), Callback::new(move |_| hand.update(|h| *h = !*h)))
                    />
                </div>
                {move || {
                    let e = pdf_error.get();
                    (!e.is_empty()).then(|| view! { <p class="px-3 text-sm text-red-700" role="alert">{e}</p> })
                }}
                {move || {
                    let e = quiz.save_error.get();
                    (!e.is_empty()).then(|| view! { <p class="px-3 text-sm text-red-700" role="alert">{format!("保存できませんでした: {e}")}</p> })
                }}
                <div node_ref=scroller class="min-h-0 flex-1 overflow-auto bg-stone-200 p-2" data-testid="sheet-scroller">
                    <Show when=move || { fit_width.get() > 0.0 }>
                        <div
                            node_ref=page
                            class="relative mx-auto bg-white shadow-md"
                            style:width=move || format!("{}px", size.get())
                            style:height=move || format!("{}px", size.get() * h)
                            data-testid="sheet-page"
                        >
                            <SheetPaper layout=layout.clone() answers=Signal::derive(move || Some(shown_answers.get())) />
                            // 答えを書く場所（見えない。自動テストで場所を知るため）
                            {boxes
                                .iter()
                                .enumerate()
                                .map(|(i, r)| {
                                    let r = *r;
                                    view! {
                                        <div
                                            class="pointer-events-none absolute"
                                            style:left=move || format!("{}px", r.x * size.get())
                                            style:top=move || format!("{}px", r.y * size.get())
                                            style:width=move || format!("{}px", r.w * size.get())
                                            style:height=move || format!("{}px", r.h * size.get())
                                            data-testid="answer-box"
                                            data-index=i
                                            aria-hidden="true"
                                        ></div>
                                    }
                                })
                                .collect_view()}
                            <SheetInk
                                ops=ops
                                size=size
                                aspect=h
                                tool=Signal::derive(move || if hand.get() { Tool::Pen } else { tool.get() })
                                width=Signal::derive(move || {
                                    (if tool.get() == Tool::Pen { settings().with(|s| s.pen_width.value()) } else { ERASER_WIDTH }) * PEN_SCALE
                                })
                                pen_only=Signal::derive(move || settings().with(|s| s.pen_only))
                                pan_mode=hand
                                on_pan=move |(dx, dy): (f64, f64)| {
                                    if let Some(el) = scroller.get_untracked() {
                                        el.set_scroll_left(el.scroll_left() + dx as i32);
                                        el.set_scroll_top(el.scroll_top() + dy as i32);
                                    }
                                }
                                on_change=move |o| set_ink(o, vec![])
                            />
                        </div>
                    </Show>
                </div>
                <div class="flex items-center justify-center gap-1.5 px-2 sm:gap-2 sm:px-3" role="group" aria-label="拡大・縮小">
                    <button
                        class=ZOOM_BTN
                        aria-label="縮小"
                        title="縮小（−）"
                        disabled=move || zoom.get() <= MIN_ZOOM
                        on:click=move |_| step_zoom(-1)
                    >
                        <Icon name=IconName::ZoomOut />
                    </button>
                    <input
                        type="range"
                        class="h-11 min-w-0 flex-1 cursor-pointer accent-stone-900 sm:max-w-96"
                        min="0"
                        max=SLIDER_MAX
                        step="any"
                        prop:value=move || to_slider(zoom.get())
                        aria-label="倍率"
                        aria-valuetext=move || format!("{}%", (zoom.get() * 100.0).round())
                        on:input=move |e| on_slide(event_target::<web_sys::HtmlInputElement>(&e).value_as_number())
                        data-testid="zoom-slider"
                    />
                    <button
                        class=ZOOM_BTN
                        aria-label="拡大"
                        title="拡大（＋）"
                        disabled=move || { zoom.get() >= MAX_ZOOM }
                        on:click=move |_| step_zoom(1)
                    >
                        <Icon name=IconName::ZoomIn />
                    </button>
                    <span class="w-12 text-center text-sm tabular-nums sm:w-14 sm:text-base" data-testid="zoom">
                        {move || format!("{}%", (zoom.get() * 100.0).round())}
                    </span>
                    <button class=format!("{ZOOM_BTN} gap-1 px-2") aria-label="幅に合わせる" title="幅に合わせる（0）" on:click=move |_| zoom_to(1.0)>
                        <Icon name=IconName::FitWidth />
                        <span class="text-sm max-lg:hidden">"幅に合わせる"</span>
                    </button>
                </div>
            </div>
        })
    };

    view! {
        {body}
        <Dialog
            open=confirm_blank
            title="書いていない問題があります".to_string()
            actions=move || {
                view! {
                    <button class=btn::SECONDARY on:click=move |_| confirm_blank.set(false)>
                        "戻って書く"
                    </button>
                    <button class=btn::PRIMARY on:click=move |_| to_grading(true)>
                        "採点へ進む"
                    </button>
                }
            }
        >
            {move || {
                format!(
                    "{} が未記入です。このまま採点に進みますか？",
                    blank_list.get().iter().map(|i| format!("{}問目", i + 1)).collect::<Vec<_>>().join("、"),
                )
            }}
        </Dialog>
        <QuitDialog
            open=confirm_quit
            on_discard=move || {
                spawn(async move {
                    quiz.discard().await;
                    go(Route::En, false);
                })
            }
            on_suspend=move || {
                spawn(async move {
                    quiz.suspend().await;
                    go(Route::En, false);
                })
            }
        />
    }
}
