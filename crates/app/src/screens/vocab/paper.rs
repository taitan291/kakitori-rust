//! 紙の小テストの紙面（仕様書 13.4.1）。前の版の SheetPaper.svelte・SheetCrop.svelte。
//! 紙面は SVG で出す（拡大してもぼやけない）。座標は紙の幅を 1 とする割合なので、SVG では 1000 倍して使う

use crate::reactive::memo;
use kakitori_core::ink::{Op, Rect, crop_ops};
use kakitori_core::vocab::sheet::{SHEET_FONT, SheetItem, SheetLayout};
use leptos::prelude::*;

use super::sheet::{ANSWER_COLOR, canvas_measure, fit_answer};
use crate::handwriting::InkView;

const K: f64 = 1000.0;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 紙面の SVG（文字列）。answers は赤で書く答え（採点のときなど）
pub fn sheet_svg(layout: &SheetLayout, answers: Option<&[String]>) -> String {
    let h = layout.height * K;
    let mut s = format!(
        r##"<svg viewBox="0 0 {K} {h}" class="absolute inset-0 h-full w-full select-none" style="font-family: {}" aria-hidden="true"><rect width="{K}" height="{h}" fill="#ffffff"></rect>"##,
        esc(SHEET_FONT)
    );
    for it in &layout.items {
        match it {
            SheetItem::Text {
                x,
                y,
                text,
                size,
                bold,
                underline,
                right,
                gray,
            } => {
                s += &format!(
                    r#"<text x="{}" y="{}" font-size="{}" font-weight="{}" text-anchor="{}"{} fill="{}" xml:space="preserve">{}</text>"#,
                    x * K,
                    y * K,
                    size * K,
                    if *bold { 700 } else { 400 },
                    if *right { "end" } else { "start" },
                    if *underline {
                        r#" text-decoration="underline""#
                    } else {
                        ""
                    },
                    if *gray { "#57534e" } else { "#1c1917" },
                    esc(text)
                );
            }
            SheetItem::Box { x, y, w, h, dotted } => {
                s += &format!(
                    r##"<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="#1c1917" stroke-width="1.2"{}></rect>"##,
                    x * K,
                    y * K,
                    w * K,
                    h * K,
                    if *dotted {
                        r#" stroke-dasharray="2 3""#
                    } else {
                        ""
                    }
                );
            }
            SheetItem::Line {
                x1,
                y1,
                x2,
                y2,
                gray,
            } => {
                s += &format!(
                    r#"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{}" stroke-width="1"></line>"#,
                    x1 * K,
                    y1 * K,
                    x2 * K,
                    y2 * K,
                    if *gray { "#a8a29e" } else { "#1c1917" }
                );
            }
        }
    }
    if let Some(answers) = answers {
        let measure = canvas_measure();
        for (r, a) in layout.answers.iter().zip(answers) {
            if a.is_empty() {
                continue;
            }
            let size = fit_answer(a, r, &*measure);
            s += &format!(
                r#"<text x="{}" y="{}" font-size="{}" font-weight="700" text-anchor="middle" fill="{ANSWER_COLOR}">{}</text>"#,
                (r.x + r.w / 2.0) * K,
                (r.y + r.h / 2.0 + size * 0.36) * K,
                size * K,
                esc(a)
            );
        }
    }
    s + "</svg>"
}

/// 紙面（親の枠いっぱいに広がる。親は relative にする）
#[component]
pub fn SheetPaper(
    layout: SheetLayout,
    #[prop(into, optional)] answers: Signal<Option<Vec<String>>>,
) -> impl IntoView {
    let html = memo(move || answers.with(|a| sheet_svg(&layout, a.as_deref())));
    view! { <div class="contents" inner_html=move || html.get()></div> }
}

/// 紙面の一部（ある問題の答えの場所）を、紙面と手書きを重ねて出す（採点画面）。
/// 紙面は SVG を大きくして位置をずらし、手書きはその場所だけを切り出して描く
#[component]
pub fn SheetCrop(
    layout: SheetLayout,
    rect: Rect,
    #[prop(into)] ops: Signal<Vec<Op>>,
    /// 表示の幅（CSS px）
    #[prop(into)]
    width: Signal<f64>,
) -> impl IntoView {
    let aspect = rect.h / rect.w;
    let height = layout.height;
    let scale = move || width.get() / rect.w;
    let cropped = Signal::derive(move || ops.with(|o| crop_ops(o, &rect, 0.0)));
    view! {
        <div
            class="relative overflow-hidden rounded-xl border-2 border-stone-300 bg-white"
            style:width=move || format!("{}px", width.get())
            style:height=move || format!("{}px", width.get() * aspect)
            role="img"
            aria-label="自分の手書き（紙面）"
            data-testid="sheet-crop"
        >
            <div
                class="absolute"
                style:left=move || format!("{}px", -rect.x * scale())
                style:top=move || format!("{}px", -rect.y * scale())
                style:width=move || format!("{}px", scale())
                style:height=move || format!("{}px", scale() * height)
            >
                <SheetPaper layout=layout />
            </div>
            <div class="absolute inset-0">
                <InkView ops=cropped size=width aspect=aspect plain=true />
            </div>
        </div>
    }
}
