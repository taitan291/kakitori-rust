//! 手書きの操作の列（設計計画書 4.2 handwriting。前の版の handwriting/strokes.ts）。
//! 座標と太さはキャンバスの幅に対する割合（0〜1）で持つので、大きさが変わっても形は同じ。
//! 保存の形は前の版と同じ: `{type:"pen"|"eraser", width, points:[{x,y,p?}]}` と `{type:"clear"}`

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    /// 筆圧（0〜1）。ペンのときだけ
    pub p: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Eraser,
}

impl Tool {
    pub fn as_str(self) -> &'static str {
        match self {
            Tool::Pen => "pen",
            Tool::Eraser => "eraser",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StrokeOp {
    pub tool: Tool,
    /// 線の太さ（幅に対する割合）
    pub width: f64,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Stroke(StrokeOp),
    Clear,
}

impl Op {
    pub fn to_json(&self) -> Value {
        match self {
            Op::Clear => json!({ "type": "clear" }),
            Op::Stroke(s) => {
                let points: Vec<Value> = s
                    .points
                    .iter()
                    .map(|p| match p.p {
                        Some(pr) => json!({ "x": p.x, "y": p.y, "p": pr }),
                        None => json!({ "x": p.x, "y": p.y }),
                    })
                    .collect();
                json!({ "type": s.tool.as_str(), "width": s.width, "points": points })
            }
        }
    }
}

impl Serialize for Op {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.to_json().serialize(s)
    }
}

impl<'de> Deserialize<'de> for Op {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        sanitize_op(&v).ok_or_else(|| D::Error::custom("壊れた手書きの操作"))
    }
}

/// 線の太さの選択肢（幅に対する割合）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PenWidth {
    Thin,
    #[default]
    Normal,
    Thick,
}

impl PenWidth {
    pub const ALL: [PenWidth; 3] = [PenWidth::Thin, PenWidth::Normal, PenWidth::Thick];
    pub fn value(self) -> f64 {
        match self {
            PenWidth::Thin => 0.01,
            PenWidth::Normal => 0.016,
            PenWidth::Thick => 0.026,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            PenWidth::Thin => "thin",
            PenWidth::Normal => "normal",
            PenWidth::Thick => "thick",
        }
    }
    pub fn parse(s: &str) -> Option<PenWidth> {
        Self::ALL.into_iter().find(|w| w.key() == s)
    }
}

pub const ERASER_WIDTH: f64 = 0.08;

/// 直前の操作（ペン、消しゴム、全部消す）を1つ取り消す
pub fn undo(ops: &[Op]) -> Vec<Op> {
    ops[..ops.len().saturating_sub(1)].to_vec()
}

/// 全部消す。何も見えていないときは操作を増やさない
pub fn clear_all(ops: &[Op]) -> Vec<Op> {
    let mut out = ops.to_vec();
    if !visible_ops(ops).is_empty() {
        out.push(Op::Clear);
    }
    out
}

/// 最後の「全部消す」より後の操作（描き直しに使う）
pub fn visible_ops(ops: &[Op]) -> Vec<&StrokeOp> {
    let start = ops
        .iter()
        .rposition(|o| matches!(o, Op::Clear))
        .map_or(0, |i| i + 1);
    ops[start..]
        .iter()
        .filter_map(|o| match o {
            Op::Stroke(s) => Some(s),
            Op::Clear => None,
        })
        .collect()
}

/// 何か書いてあるか（ペンの線が1本でも見えていれば true）
pub fn has_ink(ops: &[Op]) -> bool {
    visible_ops(ops).iter().any(|o| o.tool == Tool::Pen)
}

/// 1つ戻し、戻した操作をやり直しの列に積む
pub fn undo_step(ops: &mut Vec<Op>, redo: &mut Vec<Op>) {
    if let Some(last) = ops.pop() {
        redo.push(last);
    }
}

/// 戻した操作を1つやり直す
pub fn redo_step(ops: &mut Vec<Op>, redo: &mut Vec<Op>) {
    if let Some(next) = redo.pop() {
        ops.push(next);
    }
}

/// 画面上の座標を割合にする（幅を 1 とする。max_y は高さ ÷ 幅）
pub fn normalize_point(x: f64, y: f64, size: f64, max_y: f64) -> Point {
    Point {
        x: (x / size).clamp(0.0, 1.0),
        y: (y / size).min(max_y).max(0.0),
        p: None,
    }
}

fn round_to(v: f64, k: f64) -> f64 {
    // Math.round(v * k) / k
    (v * k + 0.5).floor() / k
}

/// 保存用に座標を丸める（小数第4位まで。筆圧は第2位まで）
pub fn compact_ops(ops: &[Op]) -> Vec<Op> {
    ops.iter()
        .map(|o| match o {
            Op::Clear => Op::Clear,
            Op::Stroke(s) => Op::Stroke(StrokeOp {
                tool: s.tool,
                width: s.width,
                points: s
                    .points
                    .iter()
                    .map(|p| Point {
                        x: round_to(p.x, 10000.0),
                        y: round_to(p.y, 10000.0),
                        p: p.p.map(|v| round_to(v, 100.0)),
                    })
                    .collect(),
            }),
        })
        .collect()
}

fn sanitize_op(v: &Value) -> Option<Op> {
    let o = v.as_object()?;
    match o.get("type")?.as_str()? {
        "clear" => Some(Op::Clear),
        t @ ("pen" | "eraser") => {
            let width = o.get("width")?.as_f64()?;
            let pts = o.get("points")?.as_array()?;
            let points = pts
                .iter()
                .filter_map(|p| {
                    let q = p.as_object()?;
                    let x = q.get("x")?.as_f64()?;
                    let y = q.get("y")?.as_f64()?;
                    let pr = q
                        .get("p")
                        .and_then(Value::as_f64)
                        .filter(|v| (0.0..=1.0).contains(v));
                    Some(Point { x, y, p: pr })
                })
                .collect();
            Some(Op::Stroke(StrokeOp {
                tool: if t == "pen" { Tool::Pen } else { Tool::Eraser },
                width,
                points,
            }))
        }
        _ => None,
    }
}

/// 保存された値を検査する。壊れた操作は捨てる
pub fn sanitize_ops(value: Option<&Value>) -> Vec<Op> {
    value
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(sanitize_op).collect())
        .unwrap_or_default()
}

pub fn ops_to_json(ops: &[Op]) -> Value {
    Value::Array(ops.iter().map(Op::to_json).collect())
}

/// ペンの線の輪郭（perfect-freehand）。筆圧があればそれで、なければ速さで太さが変わる。
/// complete が false のときは書いている途中（線の終わりを細くしない）
pub fn pen_outline(op: &StrokeOp, complete: bool) -> Vec<[f64; 2]> {
    const K: f64 = 1000.0;
    let pressured = op.points.iter().any(|p| p.p.is_some());
    let mut last = 0.5;
    // perfect-freehand は画面の px を前提にした決まった値（1px など）を中で使うので、
    // 幅 1 の座標を K 倍して計算し、あとで戻す
    let input: Vec<[f64; 3]> = op
        .points
        .iter()
        .map(|p| {
            if let Some(v) = p.p {
                last = v;
            }
            [p.x * K, p.y * K, last]
        })
        .collect();
    crate::freehand::get_stroke(
        &input,
        &crate::freehand::Options {
            size: op.width * K * 1.15,
            thinning: if pressured { 0.6 } else { 0.35 },
            smoothing: 0.5,
            streamline: 0.35,
            simulate_pressure: !pressured,
            last: complete,
        },
    )
    .into_iter()
    .map(|[x, y]| [x / K, y / K])
    .collect()
}

/// 線の点を囲む四角（割合）
pub fn bounds(op: &StrokeOp) -> Option<(f64, f64, f64, f64)> {
    let first = op.points.first()?;
    let mut b = (first.x, first.y, first.x, first.y);
    for p in &op.points {
        b.0 = b.0.min(p.x);
        b.1 = b.1.min(p.y);
        b.2 = b.2.max(p.x);
        b.3 = b.3.max(p.y);
    }
    Some(b)
}

/// 紙面の上の四角（座標は紙の幅を 1 とする割合）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl From<crate::vocab::sheet::SheetRect> for Rect {
    fn from(r: crate::vocab::sheet::SheetRect) -> Self {
        Rect {
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
        }
    }
}

/// 線が四角（まわりに margin の余白をつけたもの）にかかっているか
pub fn touches_rect(op: &StrokeOp, r: &Rect, margin: f64) -> bool {
    let pad = margin + op.width / 2.0;
    op.points.iter().any(|p| {
        p.x >= r.x - pad && p.x <= r.x + r.w + pad && p.y >= r.y - pad && p.y <= r.y + r.h + pad
    })
}

/// 紙面全体の手書きから、四角にかかる線だけを取り出し、四角の幅を 1 とする座標に直す。消しゴムの線も残す。
pub fn crop_ops(ops: &[Op], r: &Rect, margin: f64) -> Vec<Op> {
    let w = if r.w == 0.0 { 1.0 } else { r.w };
    visible_ops(ops)
        .into_iter()
        .filter(|o| touches_rect(o, r, margin))
        .map(|o| {
            Op::Stroke(StrokeOp {
                tool: o.tool,
                width: o.width / w,
                points: o
                    .points
                    .iter()
                    .map(|p| Point {
                        x: (p.x - r.x) / w,
                        y: (p.y - r.y) / w,
                        p: p.p,
                    })
                    .collect(),
            })
        })
        .collect()
}

/// 四角の中に、ペンの線が見えているか（未記入の判定）
pub fn has_ink_in_rect(ops: &[Op], r: &Rect) -> bool {
    visible_ops(ops)
        .iter()
        .any(|o| o.tool == Tool::Pen && touches_rect(o, r, 0.0))
}

/// 四角をまわりに広げる
pub fn expand_rect(r: &Rect, dx: f64, dy: f64) -> Rect {
    Rect {
        x: r.x - dx,
        y: r.y - dy,
        w: r.w + dx * 2.0,
        h: r.h + dy * 2.0,
    }
}

/// 四角を紙面（幅 1・高さ height）の中に収める
pub fn clamp_rect(r: &Rect, height: f64) -> Rect {
    let x = r.x.max(0.0);
    let y = r.y.max(0.0);
    Rect {
        x,
        y,
        w: ((r.x + r.w).min(1.0) - x).max(0.0),
        h: ((r.y + r.h).min(height) - y).max(0.0),
    }
}

/// 採点画面で答えのまわりにつける余白（紙の幅を 1 とする割合）
pub const GRADE_PAD: (f64, f64) = (0.06, 0.03);
/// 答えからはみ出した字に合わせて広げるときの上限
pub const GRADE_PAD_MAX: (f64, f64) = (0.16, 0.06);

/// 採点画面で見せる紙面の範囲（仕様書 13.4.1）
pub fn grading_rect(r: &Rect, ops: &[Op], height: f64) -> Rect {
    let base = expand_rect(r, GRADE_PAD.0, GRADE_PAD.1);
    let max = expand_rect(r, GRADE_PAD_MAX.0, GRADE_PAD_MAX.1);
    let (mut x0, mut y0, mut x1, mut y1) = (base.x, base.y, base.x + base.w, base.y + base.h);
    for o in visible_ops(ops) {
        if o.tool != Tool::Pen || !touches_rect(o, r, 0.0) {
            continue;
        }
        let pad = o.width / 2.0 + 0.01;
        for p in &o.points {
            x0 = x0.min(p.x - pad);
            y0 = y0.min(p.y - pad);
            x1 = x1.max(p.x + pad);
            y1 = y1.max(p.y + pad);
        }
    }
    x0 = x0.max(max.x);
    y0 = y0.max(max.y);
    x1 = x1.min(max.x + max.w);
    y1 = y1.min(max.y + max.h);
    clamp_rect(
        &Rect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        },
        height,
    )
}
