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
    let start = ops.iter().rposition(|o| matches!(o, Op::Clear)).map_or(0, |i| i + 1);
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
    Point { x: (x / size).clamp(0.0, 1.0), y: (y / size).min(max_y).max(0.0), p: None }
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
                    let pr = q.get("p").and_then(Value::as_f64).filter(|v| (0.0..=1.0).contains(v));
                    Some(Point { x, y, p: pr })
                })
                .collect();
            Some(Op::Stroke(StrokeOp { tool: if t == "pen" { Tool::Pen } else { Tool::Eraser }, width, points }))
        }
        _ => None,
    }
}

/// 保存された値を検査する。壊れた操作は捨てる
pub fn sanitize_ops(value: Option<&Value>) -> Vec<Op> {
    value.and_then(Value::as_array).map(|a| a.iter().filter_map(sanitize_op).collect()).unwrap_or_default()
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
