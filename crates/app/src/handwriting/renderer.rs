//! canvas に手書きを描く（前の版の handwriting/renderer.ts）。座標は幅を 1 とする割合

use std::cell::RefCell;

use kakitori_core::ink::{Op, StrokeOp, Tool, pen_outline, visible_ops};
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

pub const INK_COLOR: &str = "#111111";

/// canvas の画素数を、表示の大きさ（CSS px）と画素密度に合わせる。
/// size は幅、aspect は高さ ÷ 幅（漢字は正方形で 1、英単語は横長）
pub fn setup_canvas(
    canvas: &HtmlCanvasElement,
    size: f64,
    dpr: f64,
    aspect: f64,
) -> Option<CanvasRenderingContext2d> {
    let px = ((size * dpr).round() as u32).max(1);
    let py = ((size * aspect * dpr).round() as u32).max(1);
    if canvas.width() != px {
        canvas.set_width(px);
    }
    if canvas.height() != py {
        canvas.set_height(py);
    }
    let ctx: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    let k = px as f64;
    let _ = ctx.set_transform(k, 0.0, 0.0, k, 0.0, 0.0); // 以降は 0〜1 の座標で描く
    Some(ctx)
}

fn apply_style(ctx: &CanvasRenderingContext2d, op: &StrokeOp) {
    let _ = ctx.set_global_composite_operation(if op.tool == Tool::Eraser {
        "destination-out"
    } else {
        "source-over"
    });
    ctx.set_stroke_style_str(INK_COLOR);
    ctx.set_fill_style_str(INK_COLOR);
    ctx.set_line_width(op.width);
    ctx.set_line_cap("round");
    ctx.set_line_join("round");
}

/// 輪郭の点を、中点を結ぶ二次曲線でなめらかにして塗る
fn fill_outline(ctx: &CanvasRenderingContext2d, outline: &[[f64; 2]]) {
    let n = outline.len();
    if n < 3 {
        return;
    }
    ctx.begin_path();
    ctx.move_to(outline[0][0], outline[0][1]);
    for i in 0..n {
        let a = outline[i];
        let b = outline[(i + 1) % n];
        ctx.quadratic_curve_to(a[0], a[1], (a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
    }
    ctx.close_path();
    ctx.fill();
}

/// 消しゴムの線（太さは一定）。中点を結ぶ二次曲線でなめらかにする
fn draw_uniform(ctx: &CanvasRenderingContext2d, op: &StrokeOp) {
    let pts = &op.points;
    let Some(first) = pts.first() else { return };
    if pts.len() == 1 {
        ctx.begin_path();
        let _ = ctx.arc(
            first.x,
            first.y,
            op.width / 2.0,
            0.0,
            std::f64::consts::PI * 2.0,
        );
        ctx.fill();
        return;
    }
    ctx.begin_path();
    ctx.move_to(first.x, first.y);
    for i in 1..pts.len() - 1 {
        let p = &pts[i];
        let n = &pts[i + 1];
        ctx.quadratic_curve_to(p.x, p.y, (p.x + n.x) / 2.0, (p.y + n.y) / 2.0);
    }
    let last = &pts[pts.len() - 1];
    ctx.line_to(last.x, last.y);
    ctx.stroke();
}

/// 1本の線を描く。ペンは筆の太さが変わる線、消しゴムは一定の太さ
pub fn draw_stroke(ctx: &CanvasRenderingContext2d, op: &StrokeOp, complete: bool) {
    if op.points.is_empty() {
        return;
    }
    apply_style(ctx, op);
    if op.tool == Tool::Eraser {
        draw_uniform(ctx, op);
    } else {
        fill_outline(ctx, &pen_outline(op, complete));
    }
}

/// 書いている途中の線の、新しく増えた区間だけを描く（消しゴム用）
pub fn draw_segment(ctx: &CanvasRenderingContext2d, op: &StrokeOp, from: usize) {
    let pts = &op.points;
    apply_style(ctx, op);
    ctx.begin_path();
    let Some(start) = pts.get(from.saturating_sub(1)) else {
        return;
    };
    ctx.move_to(start.x, start.y);
    for p in pts.iter().skip(from.max(1)) {
        ctx.line_to(p.x, p.y);
    }
    if pts.len() == 1 {
        let _ = ctx.arc(
            start.x,
            start.y,
            op.width / 2.0,
            0.0,
            std::f64::consts::PI * 2.0,
        );
        ctx.fill();
    } else {
        ctx.stroke();
    }
}

fn canvas_of(ctx: &CanvasRenderingContext2d) -> Option<HtmlCanvasElement> {
    ctx.canvas()
}

/// 操作の列を全部描き直す
pub fn render_ops(ctx: &CanvasRenderingContext2d, ops: &[Op]) {
    ctx.save();
    let _ = ctx.set_global_composite_operation("source-over");
    let _ = ctx.set_transform(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    if let Some(c) = canvas_of(ctx) {
        ctx.clear_rect(0.0, 0.0, c.width() as f64, c.height() as f64);
    }
    ctx.restore();
    for op in visible_ops(ops) {
        draw_stroke(ctx, op, true);
    }
    let _ = ctx.set_global_composite_operation("source-over");
}

/// 書いている途中のペンの線を描く。perfect-freehand の線は点が増えると形が少し変わるので、
/// 書き始めの画面を取っておき、線のまわりだけ元に戻してから線全体を描き直す。
/// 消しゴムは新しい区間だけを描く
#[derive(Default)]
pub struct LiveStroke {
    snap: RefCell<Option<HtmlCanvasElement>>,
    prev: RefCell<Option<[f64; 4]>>,
}

impl LiveStroke {
    /// 線の点を囲む四角（canvas の画素）
    fn box_of(c: &HtmlCanvasElement, op: &StrokeOp) -> [f64; 4] {
        let k = c.width() as f64;
        let (mut x0, mut y0, mut x1, mut y1) = (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        );
        for p in &op.points {
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        }
        let pad = op.width * 1.5 + 2.0 / k;
        let bx = ((x0 - pad) * k).floor().max(0.0);
        let by = ((y0 - pad) * k).floor().max(0.0);
        [
            bx,
            by,
            (c.width() as f64).min(((x1 + pad) * k).ceil()) - bx,
            (c.height() as f64).min(((y1 + pad) * k).ceil()) - by,
        ]
    }

    pub fn draw(&self, ctx: &CanvasRenderingContext2d, op: &StrokeOp, from: usize) {
        if op.tool == Tool::Eraser {
            draw_segment(ctx, op, from);
            return;
        }
        let Some(c) = canvas_of(ctx) else { return };
        let mut snap = self.snap.borrow_mut();
        if from == 0 || snap.is_none() {
            if snap.is_none() {
                *snap = crate::dom::document()
                    .create_element("canvas")
                    .ok()
                    .and_then(|e| e.dyn_into().ok());
            }
            let Some(s) = snap.as_ref() else { return };
            if s.width() != c.width() {
                s.set_width(c.width());
            }
            if s.height() != c.height() {
                s.set_height(c.height());
            }
            let Some(sctx) = s
                .get_context("2d")
                .ok()
                .flatten()
                .and_then(|x| x.dyn_into::<CanvasRenderingContext2d>().ok())
            else {
                return;
            };
            sctx.clear_rect(0.0, 0.0, s.width() as f64, s.height() as f64);
            let _ = sctx.draw_image_with_html_canvas_element(&c, 0.0, 0.0);
            *self.prev.borrow_mut() = None;
        }
        let b = Self::box_of(&c, op);
        let u = match *self.prev.borrow() {
            Some(p) => {
                let x = p[0].min(b[0]);
                let y = p[1].min(b[1]);
                [
                    x,
                    y,
                    (p[0] + p[2]).max(b[0] + b[2]) - x,
                    (p[1] + p[3]).max(b[1] + b[3]) - y,
                ]
            }
            None => b,
        };
        ctx.save();
        let _ = ctx.set_transform(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        let _ = ctx.set_global_composite_operation("source-over");
        if u[2] > 0.0 && u[3] > 0.0 {
            ctx.clear_rect(u[0], u[1], u[2], u[3]);
            if let Some(s) = snap.as_ref() {
                let _ = ctx
                    .draw_image_with_html_canvas_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
                        s, u[0], u[1], u[2], u[3], u[0], u[1], u[2], u[3],
                    );
            }
        }
        ctx.restore();
        draw_stroke(ctx, op, false);
        let _ = ctx.set_global_composite_operation("source-over");
        *self.prev.borrow_mut() = Some(b);
    }

    /// 書き終えた・取り消した。次の線では画面を取り直す
    pub fn reset(&self) {
        *self.prev.borrow_mut() = None;
    }
}

/// 英語ノートの4本線（仕様書 13.4）。キャンバスの CSS の背景として描く
pub const ENGLISH_LINES: [f64; 4] = [0.2, 0.4, 0.6, 0.8];
pub const BASELINE_INDEX: usize = 2;
/// 横長のキャンバスの縦横比（高さ ÷ 幅）
pub const ENGLISH_ASPECT: f64 = 0.4;

pub fn english_guide_background() -> String {
    let line = |y: f64, color: &str, px: f64| {
        let a = format!("calc({}% - {}px)", y * 100.0, px / 2.0);
        let b = format!("calc({}% + {}px)", y * 100.0, px / 2.0);
        format!(
            "linear-gradient(to bottom, transparent {a}, {color} {a}, {color} {b}, transparent {b})"
        )
    };
    ENGLISH_LINES
        .iter()
        .enumerate()
        .map(|(i, &y)| {
            if i == BASELINE_INDEX {
                line(y, "#f87171", 2.0)
            } else {
                line(y, "#93c5fd", 1.5)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}
