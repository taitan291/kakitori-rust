//! perfect-freehand（MIT、Steve Ruiz）の getStroke を Rust に移したもの。
//! kakitori で使う設定（taper なし・両端は丸・easing なし）だけを持つ。
//! 浮動小数の計算の順番も元のコード（v1.2.2）と同じにして、同じ線になるようにしている。

type V = [f64; 2];

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1]]
}
fn mul(a: V, n: f64) -> V {
    [a[0] * n, a[1] * n]
}
fn div(a: V, n: f64) -> V {
    [a[0] / n, a[1] / n]
}
fn per(a: V) -> V {
    [a[1], -a[0]]
}
fn neg(a: V) -> V {
    [-a[0], -a[1]]
}
fn dpr(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn is_equal(a: V, b: V) -> bool {
    a[0] == b[0] && a[1] == b[1]
}
fn len(a: V) -> f64 {
    a[0].hypot(a[1])
}
fn len2(a: V) -> f64 {
    a[0] * a[0] + a[1] * a[1]
}
fn dist2(a: V, b: V) -> f64 {
    len2(sub(a, b))
}
fn uni(a: V) -> V {
    div(a, len(a))
}
fn dist(a: V, b: V) -> f64 {
    (a[1] - b[1]).hypot(a[0] - b[0])
}
fn rot_around(a: V, c: V, r: f64) -> V {
    let s = r.sin();
    let co = r.cos();
    let px = a[0] - c[0];
    let py = a[1] - c[1];
    let nx = px * co - py * s;
    let ny = px * s + py * co;
    [nx + c[0], ny + c[1]]
}
fn lrp(a: V, b: V, t: f64) -> V {
    add(a, mul(sub(b, a), t))
}
fn prj(a: V, b: V, c: f64) -> V {
    add(a, mul(b, c))
}

fn stroke_radius(size: f64, thinning: f64, pressure: f64) -> f64 {
    size * (0.5 - thinning * (0.5 - pressure))
}

pub struct Options {
    pub size: f64,
    pub thinning: f64,
    pub smoothing: f64,
    pub streamline: f64,
    pub simulate_pressure: bool,
    pub last: bool,
}

#[derive(Clone, Copy)]
struct StrokePoint {
    point: V,
    pressure: f64,
    vector: V,
    distance: f64,
    running_length: f64,
}

const RATE_OF_PRESSURE_CHANGE: f64 = 0.275;
const FIXED_PI: f64 = std::f64::consts::PI + 1e-4;

fn get_stroke_points(input: &[[f64; 3]], o: &Options) -> Vec<StrokePoint> {
    if input.is_empty() {
        return vec![];
    }
    let t = 0.15 + (1.0 - o.streamline) * 0.85;
    let mut pts: Vec<[f64; 3]> = input.to_vec();
    if pts.len() == 2 {
        let last = pts[1];
        pts.truncate(1);
        for i in 1..5 {
            let p = lrp([pts[0][0], pts[0][1]], [last[0], last[1]], i as f64 / 4.0);
            // 元のコードは [x, y] だけを足す（筆圧なし → 0.5 として扱われる）
            pts.push([p[0], p[1], f64::NAN]);
        }
    }
    if pts.len() == 1 {
        let p = add([pts[0][0], pts[0][1]], [1.0, 1.0]);
        pts.push([p[0], p[1], pts[0][2]]);
    }
    let pressure_of = |v: f64, fallback: f64| if v >= 0.0 { v } else { fallback };
    let mut out = vec![StrokePoint {
        point: [pts[0][0], pts[0][1]],
        pressure: pressure_of(pts[0][2], 0.25),
        vector: [1.0, 1.0],
        distance: 0.0,
        running_length: 0.0,
    }];
    let mut has_reached_min_length = false;
    let mut running_length = 0.0;
    let mut prev = out[0];
    let max = pts.len() - 1;
    for (i, p) in pts.iter().enumerate().skip(1) {
        let point = if o.last && i == max {
            [p[0], p[1]]
        } else {
            lrp(prev.point, [p[0], p[1]], t)
        };
        if is_equal(prev.point, point) {
            continue;
        }
        let distance = dist(point, prev.point);
        running_length += distance;
        if i < max && !has_reached_min_length {
            if running_length < o.size {
                continue;
            }
            has_reached_min_length = true;
        }
        prev = StrokePoint {
            point,
            pressure: pressure_of(p[2], 0.5),
            vector: uni(sub(prev.point, point)),
            distance,
            running_length,
        };
        out.push(prev);
    }
    out[0].vector = out.get(1).map_or([0.0, 0.0], |p| p.vector);
    out
}

fn get_stroke_outline_points(points: &[StrokePoint], o: &Options) -> Vec<V> {
    let size = o.size;
    let thinning = o.thinning;
    if points.is_empty() || size <= 0.0 {
        return vec![];
    }
    let total_length = points[points.len() - 1].running_length;
    let min_distance = (size * o.smoothing).powi(2);
    let mut left: Vec<V> = vec![];
    let mut right: Vec<V> = vec![];
    let mut prev_pressure = points
        .iter()
        .take(10)
        .fold(points[0].pressure, |acc, curr| {
            let mut pressure = curr.pressure;
            if o.simulate_pressure {
                let sp = (curr.distance / size).min(1.0);
                let rp = (1.0 - sp).min(1.0);
                pressure = (acc + (rp - acc) * (sp * RATE_OF_PRESSURE_CHANGE)).min(1.0);
            }
            (acc + pressure) / 2.0
        });
    let mut radius = stroke_radius(size, thinning, points[points.len() - 1].pressure);
    let mut first_radius: Option<f64> = None;
    let mut prev_vector = points[0].vector;
    let mut pl = points[0].point;
    let mut pr = pl;
    let mut tl;
    let mut tr;
    let mut is_prev_point_sharp_corner = false;

    for i in 0..points.len() {
        let mut pressure = points[i].pressure;
        let StrokePoint {
            point,
            vector,
            distance,
            running_length,
            ..
        } = points[i];
        if i < points.len() - 1 && total_length - running_length < 3.0 {
            continue;
        }
        if thinning != 0.0 {
            if o.simulate_pressure {
                let sp = (distance / size).min(1.0);
                let rp = (1.0 - sp).min(1.0);
                pressure = (prev_pressure + (rp - prev_pressure) * (sp * RATE_OF_PRESSURE_CHANGE))
                    .min(1.0);
            }
            radius = stroke_radius(size, thinning, pressure);
        } else {
            radius = size / 2.0;
        }
        if first_radius.is_none() {
            first_radius = Some(radius);
        }
        // taper なし
        radius = f64::max(0.01, radius * 1.0);

        let next_vector = if i < points.len() - 1 {
            points[i + 1].vector
        } else {
            points[i].vector
        };
        let next_dpr = if i < points.len() - 1 {
            dpr(vector, next_vector)
        } else {
            1.0
        };
        let prev_dpr = dpr(vector, prev_vector);
        let is_point_sharp_corner = prev_dpr < 0.0 && !is_prev_point_sharp_corner;
        let is_next_point_sharp_corner = next_dpr < 0.0;

        if is_point_sharp_corner || is_next_point_sharp_corner {
            let offset = mul(per(prev_vector), radius);
            let step = 1.0 / 13.0;
            let mut t = 0.0;
            while t <= 1.0 {
                tl = rot_around(sub(point, offset), point, FIXED_PI * t);
                left.push(tl);
                tr = rot_around(add(point, offset), point, FIXED_PI * -t);
                right.push(tr);
                pl = tl;
                pr = tr;
                t += step;
            }
            if is_next_point_sharp_corner {
                is_prev_point_sharp_corner = true;
            }
            continue;
        }
        is_prev_point_sharp_corner = false;

        if i == points.len() - 1 {
            let offset = mul(per(vector), radius);
            left.push(sub(point, offset));
            right.push(add(point, offset));
            continue;
        }

        let offset = mul(per(lrp(next_vector, vector, next_dpr)), radius);
        tl = sub(point, offset);
        if i <= 1 || dist2(pl, tl) > min_distance {
            left.push(tl);
            pl = tl;
        }
        tr = add(point, offset);
        if i <= 1 || dist2(pr, tr) > min_distance {
            right.push(tr);
            pr = tr;
        }
        prev_pressure = pressure;
        prev_vector = vector;
    }

    let first_point = points[0].point;
    let last_point = if points.len() > 1 {
        points[points.len() - 1].point
    } else {
        add(points[0].point, [1.0, 1.0])
    };
    let mut start_cap: Vec<V> = vec![];
    let mut end_cap: Vec<V> = vec![];

    if points.len() == 1 {
        // taper なしなので、いつも点を描く
        let start = prj(
            first_point,
            uni(per(sub(first_point, last_point))),
            -(first_radius.filter(|r| *r != 0.0).unwrap_or(radius)),
        );
        let mut dot = vec![];
        let step = 1.0 / 13.0;
        let mut t = step;
        while t <= 1.0 {
            dot.push(rot_around(start, first_point, FIXED_PI * 2.0 * t));
            t += step;
        }
        return dot;
    }
    // 丸い始まり
    if let Some(&r0) = right.first() {
        let step = 1.0 / 13.0;
        let mut t = step;
        while t <= 1.0 {
            start_cap.push(rot_around(r0, first_point, FIXED_PI * t));
            t += step;
        }
    }
    // 丸い終わり
    let direction = per(neg(points[points.len() - 1].vector));
    let start = prj(last_point, direction, radius);
    let step = 1.0 / 29.0;
    let mut t = step;
    while t < 1.0 {
        end_cap.push(rot_around(start, last_point, FIXED_PI * 3.0 * t));
        t += step;
    }

    right.reverse();
    let mut out = left;
    out.extend(end_cap);
    out.extend(right);
    out.extend(start_cap);
    out
}

/// 線の輪郭の点（perfect-freehand の getStroke）。input は [x, y, 筆圧]
pub fn get_stroke(input: &[[f64; 3]], o: &Options) -> Vec<V> {
    get_stroke_outline_points(&get_stroke_points(input, o), o)
}
