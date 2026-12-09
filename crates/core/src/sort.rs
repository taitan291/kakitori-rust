//! 並べ替え。どの型の並べ替えも、中では番号の列を並べ替える1つのコードを使う。
//! `slice::sort_by` は型と比べ方ごとにコードができて wasm が大きくなるので、こちらを使う。
//! 結果は `slice::sort_by` と同じ（安定。同じものは元の順のまま）

use std::cmp::Ordering;

/// 安定な並べ替え（`v.sort_by(cmp)` と同じ結果）
pub fn sort_by<T>(v: &mut [T], cmp: impl Fn(&T, &T) -> Ordering) {
    if v.len() < 2 {
        return;
    }
    let perm = order(v.len(), &|a, b| cmp(&v[a], &v[b]));
    apply(v, perm);
}

/// `v.sort_by_key(key)` と同じ
pub fn sort_by_key<T, K: Ord>(v: &mut [T], key: impl Fn(&T) -> K) {
    sort_by(v, |a, b| key(a).cmp(&key(b)));
}

/// `v.sort()` と同じ
pub fn sort<T: Ord>(v: &mut [T]) {
    sort_by(v, T::cmp);
}

/// 並べ替えた後の i 番目に来る元の位置の列
#[inline(never)]
fn order(n: usize, cmp: &dyn Fn(usize, usize) -> Ordering) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by(|&a, &b| cmp(a, b));
    idx
}

/// v[i] を元の v[perm[i]] にする（入れ替えの輪をたどる）
fn apply<T>(v: &mut [T], mut perm: Vec<usize>) {
    for i in 0..perm.len() {
        if perm[i] == usize::MAX {
            continue;
        }
        let mut cur = i;
        loop {
            let next = perm[cur];
            perm[cur] = usize::MAX;
            if next == i {
                break;
            }
            v.swap(cur, next);
            cur = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_as_std() {
        let mut seed = 7u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as i64
        };
        for n in [0, 1, 2, 3, 10, 100, 1000] {
            // (キー, 元の位置): キーが重なるので安定かどうかも分かる
            let v: Vec<(i64, usize)> = (0..n).map(|i| (next() % 7, i)).collect();
            let mut a = v.clone();
            let mut b = v.clone();
            a.sort_by_key(|x| x.0);
            sort_by(&mut b, |x, y| x.0.cmp(&y.0));
            assert_eq!(a, b);
            let mut c = v.clone();
            sort_by_key(&mut c, |x| std::cmp::Reverse(x.0));
            let mut d = v.clone();
            d.sort_by_key(|x| std::cmp::Reverse(x.0));
            assert_eq!(c, d);
            let mut e: Vec<String> = v.iter().map(|x| format!("{}{}", x.0, x.1 % 3)).collect();
            let mut f = e.clone();
            sort(&mut e);
            f.sort();
            assert_eq!(e, f);
        }
    }
}
