//! 紙の小テストを描く（仕様書 13.4.1）。PDF の画像を作るのに使う。画面は SheetPaper（SVG）

use kakitori_core::ink::Op;
use kakitori_core::pdf::{A4_WIDTH_PT, PdfImagePage, make_image_pdf};
use kakitori_core::platform::local_parts;
use kakitori_core::vocab::paper::VocabPaper;
use kakitori_core::vocab::records::VocabRange;
use kakitori_core::vocab::sheet::{
    SHEET_FONT, SheetInput, SheetItem, SheetLayout, SheetRect, approx_measure, layout_sheet,
};
use leptos::prelude::WithUntracked;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::dom::document;
use crate::handwriting::renderer::{render_ops, setup_canvas};
use crate::state::vocab::words;

pub const ANSWER_COLOR: &str = "#dc2626";
const INK: &str = "#1c1917";
const GRAY: &str = "#57534e";

pub fn font_of(size: f64, bold: bool) -> String {
    format!("{} {size}px {SHEET_FONT}", if bold { 700 } else { 400 })
}

fn new_canvas() -> Option<HtmlCanvasElement> {
    document()
        .create_element("canvas")
        .ok()?
        .dyn_into::<HtmlCanvasElement>()
        .ok()
}

fn ctx_2d(c: &HtmlCanvasElement) -> Option<CanvasRenderingContext2d> {
    c.get_context("2d")
        .ok()??
        .dyn_into::<CanvasRenderingContext2d>()
        .ok()
}

/// canvas の measureText で文字の幅を測る。canvas が使えなければ近似
pub fn canvas_measure() -> Box<dyn Fn(&str, f64, bool) -> f64> {
    let Some(ctx) = new_canvas().as_ref().and_then(ctx_2d) else {
        return Box::new(approx_measure);
    };
    // 小さい値では丸めの誤差が大きいので、100 倍の大きさで測る
    Box::new(move |text, size, bold| {
        ctx.set_font(&font_of(size * 100.0, bold));
        ctx.measure_text(text)
            .map(|m| m.width() / 100.0)
            .unwrap_or_else(|_| approx_measure(text, size, bold))
    })
}

/// 紙面で使う文字のフォント（同梱の Noto Sans JP は文字の範囲ごとに分かれている）を読み込む
pub async fn load_sheet_fonts(text: &str) {
    let Ok(fonts) = js_sys::Reflect::get(&document(), &"fonts".into()) else {
        return;
    };
    let Ok(load) =
        js_sys::Reflect::get(&fonts, &"load".into()).and_then(|f| f.dyn_into::<js_sys::Function>())
    else {
        return;
    };
    let mut waits = Vec::new();
    for bold in [false, true] {
        if let Ok(p) = load.call2(&fonts, &font_of(16.0, bold).into(), &text.into()) {
            if let Ok(p) = p.dyn_into::<js_sys::Promise>() {
                waits.push(JsFuture::from(p));
            }
        }
    }
    // 読み込めなくても、代わりのフォントで描ける
    let _ = futures::future::join_all(waits).await;
}

/// 答えの文字の大きさ（四角に収まるように小さくする）
pub fn fit_answer(text: &str, r: &SheetRect, measure: &dyn Fn(&str, f64, bool) -> f64) -> f64 {
    let mut size = 0.024f64.min(r.h * 0.55);
    let w = measure(text, size, true);
    if w > r.w * 0.94 {
        size *= r.w * 0.94 / w;
    }
    size
}

/// 紙面を描く。px は紙の幅の画素数。answers は赤で書く答え（問題の順）
pub fn draw_sheet(
    ctx: &CanvasRenderingContext2d,
    layout: &SheetLayout,
    px: f64,
    answers: Option<&[String]>,
) {
    ctx.save();
    ctx.set_fill_style_str("#ffffff");
    ctx.fill_rect(0.0, 0.0, px, layout.height * px);
    ctx.set_text_baseline("alphabetic");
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
                ctx.set_font(&font_of(size * px, *bold));
                ctx.set_fill_style_str(if *gray { GRAY } else { INK });
                ctx.set_text_align(if *right { "right" } else { "left" });
                let _ = ctx.fill_text(text, x * px, y * px);
                if *underline {
                    let w = ctx.measure_text(text).map(|m| m.width()).unwrap_or(0.0);
                    let lx = if *right { x * px - w } else { x * px };
                    ctx.fill_rect(lx, (y + size * 0.16) * px, w, size * 0.08 * px);
                }
            }
            SheetItem::Box { x, y, w, h, dotted } => {
                ctx.set_stroke_style_str(INK);
                ctx.set_line_width((px * 0.0012).max(1.0));
                let dash = if *dotted {
                    js_sys::Array::of2(&(px * 0.002).into(), &(px * 0.003).into())
                } else {
                    js_sys::Array::new()
                };
                let _ = ctx.set_line_dash(&dash);
                ctx.stroke_rect(x * px, y * px, w * px, h * px);
                let _ = ctx.set_line_dash(&js_sys::Array::new());
            }
            SheetItem::Line {
                x1,
                y1,
                x2,
                y2,
                gray,
            } => {
                ctx.set_stroke_style_str(if *gray { "#a8a29e" } else { INK });
                ctx.set_line_width((px * 0.001).max(1.0));
                ctx.begin_path();
                ctx.move_to(x1 * px, y1 * px);
                ctx.line_to(x2 * px, y2 * px);
                ctx.stroke();
            }
        }
    }
    if let Some(answers) = answers {
        let measure = canvas_measure();
        ctx.set_fill_style_str(ANSWER_COLOR);
        ctx.set_text_align("center");
        for (i, r) in layout.answers.iter().enumerate() {
            let Some(text) = answers.get(i).filter(|t| !t.is_empty()) else {
                continue;
            };
            let size = fit_answer(text, r, &*measure);
            ctx.set_font(&font_of(size * px, true));
            let _ = ctx.fill_text(
                text,
                (r.x + r.w / 2.0) * px,
                (r.y + r.h / 2.0 + size * 0.36) * px,
            );
        }
    }
    ctx.restore();
}

/// PDF の画像の幅（A4 を約 200dpi）
const PDF_WIDTH_PX: f64 = 1654.0;

async fn to_jpeg(canvas: &HtmlCanvasElement) -> Result<Vec<u8>, String> {
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        let cb = Closure::once_into_js(move |blob: JsValue| {
            let _ = resolve.call1(&JsValue::NULL, &blob);
        });
        let _ = canvas.to_blob_with_type_and_encoder_options(
            cb.unchecked_ref(),
            "image/jpeg",
            &JsValue::from(0.9),
        );
    });
    let blob = JsFuture::from(promise)
        .await
        .map_err(|_| "画像を作れませんでした".to_string())?;
    let blob: web_sys::Blob = blob
        .dyn_into()
        .map_err(|_| "画像を作れませんでした".to_string())?;
    let buf = JsFuture::from(blob.array_buffer())
        .await
        .map_err(|_| "画像を作れませんでした".to_string())?;
    Ok(js_sys::Uint8Array::new(&buf).to_vec())
}

/// 紙面（と手書き・答え）を PDF にする
pub async fn sheet_pdf(
    layout: &SheetLayout,
    answers: Option<&[String]>,
    ink: Option<&[Op]>,
) -> Result<Vec<u8>, String> {
    let mut texts: String = layout
        .items
        .iter()
        .filter_map(|it| {
            if let SheetItem::Text { text, .. } = it {
                Some(text.as_str())
            } else {
                None
            }
        })
        .collect();
    if let Some(a) = answers {
        texts.extend(a.iter().map(String::as_str));
    }
    load_sheet_fonts(&texts).await;
    let px = PDF_WIDTH_PX;
    let canvas = new_canvas().ok_or("canvas が使えません")?;
    canvas.set_width(px as u32);
    canvas.set_height((layout.height * px).round() as u32);
    let ctx = ctx_2d(&canvas).ok_or("canvas 2d が使えません")?;
    draw_sheet(&ctx, layout, px, answers);
    if let Some(ink) = ink.filter(|i| !i.is_empty()) {
        // 消しゴムが紙面を消さないように、手書きは別の canvas に描いてから重ねる
        let ink_canvas = new_canvas().ok_or("canvas が使えません")?;
        if let Some(c) = setup_canvas(&ink_canvas, px, 1.0, layout.height) {
            render_ops(&c, ink);
            let _ = ctx.draw_image_with_html_canvas_element(&ink_canvas, 0.0, 0.0);
        }
    }
    let jpeg = to_jpeg(&canvas).await?;
    Ok(make_image_pdf(
        &[PdfImagePage {
            jpeg,
            width: canvas.width(),
            height: canvas.height(),
        }],
        A4_WIDTH_PT,
    ))
}

/// ダウンロードするファイルの種類
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetFileKind {
    Questions,
    Written,
    Answers,
    WrittenAnswers,
}

/// ダウンロードするファイルの名前（例: cocet-quiz-20261202-questions.pdf）。
/// 日本語の名前は、ブラウザによっては "download" に変わってしまうので英字にする
pub fn sheet_file_name(kind: SheetFileKind, now_ms: f64) -> String {
    let p = local_parts(now_ms);
    let k = match kind {
        SheetFileKind::Questions => "questions",
        SheetFileKind::Written => "written",
        SheetFileKind::Answers => "answers",
        SheetFileKind::WrittenAnswers => "written-answers",
    };
    format!("cocet-quiz-{}{:02}{:02}-{k}.pdf", p.year, p.month, p.day)
}

/// 紙面の見出しの下に出す範囲
pub fn range_subtitle(r: &VocabRange) -> String {
    format!("No.{}〜{}", r.from, r.to)
}

/// 小テスト形式の紙面を作る（仕様書 13.4.1）。使う文字のフォントを読んでから文字の幅を測る
pub async fn make_sheet(paper: &VocabPaper, subtitle: &str) -> SheetLayout {
    let w = words();
    let mut text = String::from(
        "COCET 小テスト各空所にあてはまる単語をあとのリストから一つずつ選び、()に書き入れなさい。ただし、必要があれば適切な形にかえなさい。日本語に合うように下線部をそれぞれ日本語にしなさい①②③④⑤⑥⑦⑧⑨⑩〜/",
    );
    text.push_str(subtitle);
    for n in paper.numbers.iter().chain(paper.choices.iter().flatten()) {
        if let Some(word) = w.by_n.with_untracked(|m| m.get(n).cloned()) {
            text.push_str(&word.ex);
            text.push_str(&word.exja);
            text.push_str(&word.en);
        }
    }
    load_sheet_fonts(&text).await;
    // 見出しの下の1行に収まるように切る
    let sub = if subtitle.chars().count() > 60 {
        format!("{}…", subtitle.chars().take(59).collect::<String>())
    } else {
        subtitle.to_string()
    };
    let lookup = move |n: i64| w.by_n.with_untracked(|m| m.get(&n).cloned());
    let measure = canvas_measure();
    layout_sheet(
        &SheetInput {
            paper,
            word: &lookup,
            subtitle: sub,
        },
        &*measure,
    )
}

/// PDF をダウンロードさせる
pub fn download_pdf(bytes: &[u8], kind: SheetFileKind) {
    if let Some(b) = crate::dom::bytes_blob(bytes, "application/pdf") {
        crate::dom::download_blob(&b, &sheet_file_name(kind, js_sys::Date::now()));
    }
}
