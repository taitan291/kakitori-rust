//! 乱数（前の版の domain/random.ts）。domain は乱数の関数を受け取る

/// 0以上1未満を返す乱数関数
pub trait Rng {
    fn next(&mut self) -> f64;
}

impl<F: FnMut() -> f64> Rng for F {
    fn next(&mut self) -> f64 {
        self()
    }
}

/// ブラウザの Math.random
pub struct MathRandom;

impl Rng for MathRandom {
    fn next(&mut self) -> f64 {
        crate::platform::random()
    }
}

/// 種から決まった列を返す乱数（テスト用。mulberry32。前の版と同じ列）
pub struct Seeded(u32);

impl Seeded {
    pub fn new(seed: u32) -> Self {
        Seeded(seed)
    }
}

impl Rng for Seeded {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f64) / 4_294_967_296.0
    }
}

/// Fisher–Yates で並べ替えた新しい列を返す
pub fn shuffle<T: Clone>(items: &[T], rng: &mut dyn Rng) -> Vec<T> {
    let mut a = items.to_vec();
    shuffle_in_place(&mut a, rng);
    a
}

pub fn shuffle_in_place<T>(a: &mut [T], rng: &mut dyn Rng) {
    let n = a.len();
    if n < 2 {
        return;
    }
    for i in (1..n).rev() {
        let j = (rng.next() * (i as f64 + 1.0)).floor() as usize;
        a.swap(i, j.min(i));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mulberry_matches_js() {
        // node -e で seededRng(1) の最初の値を確かめた値
        let mut r = Seeded::new(1);
        let v = r.next();
        assert!((v - 0.6270739405881613).abs() < 1e-15, "{v}");
    }
}
