//! Vectors, and the few methods the ranking needs from a statistics library.

use rayon::prelude::*;

pub const DIM: usize = 384;

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut sums = [0f32; 16];
    let (x, y) = (a.chunks_exact(16), b.chunks_exact(16));
    let tail: f32 = x.remainder().iter().zip(y.remainder()).map(|(p, q)| p * q).sum();
    for (p, q) in x.zip(y) {
        for i in 0..16 {
            sums[i] += p[i] * q[i];
        }
    }
    sums.iter().sum::<f32>() + tail
}

/// Adds with error correction, as Python's sum() does, so that both round a tie the same way.
pub fn sum(values: impl IntoIterator<Item = f64>) -> f64 {
    let (mut total, mut lost) = (0.0, 0.0);
    for x in values {
        let next: f64 = total + x;
        lost += if f64::abs(total) >= x.abs() { (total - next) + x } else { (x - next) + total };
        total = next;
    }
    total + lost
}

pub fn unit(v: &[f32]) -> Vec<f32> {
    let length = dot(v, v).sqrt().max(1e-9);
    v.iter().map(|x| x / length).collect()
}

pub fn mean<'a>(vectors: impl Iterator<Item = &'a [f32]>) -> Vec<f32> {
    let (mut sum, mut n) = (vec![0f32; DIM], 0);
    for v in vectors {
        sum.iter_mut().zip(v).for_each(|(s, x)| *s += x);
        n += 1;
    }
    sum.iter_mut().for_each(|s| *s /= n.max(1) as f32);
    sum
}

/// Position of the largest value; the first one when several are equal.
pub fn argmax(values: impl IntoIterator<Item = f64>) -> usize {
    values.into_iter().enumerate().fold((0, f64::MIN), |best, (i, v)| if v > best.1 { (i, v) } else { best }).0
}

/// The value below which `share` percent of the sorted values lie, between two of them where needed.
pub fn percentile(sorted: &[f64], share: f64) -> f64 {
    let place = share / 100.0 * sorted.len().saturating_sub(1) as f64;
    let (low, high) = (place.floor() as usize, place.ceil() as usize);
    if sorted.is_empty() { 0.0 } else { sorted[low] + (sorted[high] - sorted[low]) * (place - low as f64) }
}

/// Random numbers that are the same every time for the same seed (xorshift64*).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        // Neighbouring seeds must not give neighbouring numbers, and zero would stay zero
        let mixed = (seed.wrapping_add(0x9E37_79B9_7F4A_7C15) ^ (seed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        Rng((mixed ^ (mixed >> 27)) | 1)
    }

    /// From 0 up to 1
    pub fn next(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// From 0 up to, and without, `n`
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n.saturating_sub(1))
    }

    pub fn shuffle<T>(&mut self, list: &mut [T]) {
        (1..list.len()).rev().for_each(|i| list.swap(i, self.below(i + 1)));
    }
}

/// A classifier that gives each class a probability, trained so that rare classes count as much as common ones.
pub struct Logistic {
    weights: Vec<f32>, // classes x DIM
    bias: Vec<f64>,
}

impl Logistic {
    /// The same problem scikit-learn solves with C=10 and class_weight="balanced", and like there it is solved with L-BFGS.
    pub fn fit(rows: &[&[f32]], labels: &[usize], classes: usize) -> Logistic {
        let mut counts = vec![0usize; classes];
        labels.iter().for_each(|l| counts[*l] += 1);
        let present = counts.iter().filter(|c| **c > 0).count();
        let weight = |l: usize| rows.len() as f64 / (present * counts[l]) as f64;
        let total: f64 = labels.iter().map(|l| weight(*l)).sum();
        let penalty = 1.0 / (10.0 * total);
        let width = DIM + 1;
        let size = classes * width;

        let value = |at: &[f64]| -> (f64, Vec<f64>) {
            let w: Vec<f32> = at.iter().map(|x| *x as f32).collect();
            let (mut loss, mut slope) = rows.par_iter().zip(labels).with_min_len(64).fold(|| (0f64, vec![0f32; size]), |(mut loss, mut slope), (row, label)| {
                let mut p: Vec<f64> = (0..classes).map(|c| (dot(&w[c * width..c * width + DIM], row) + w[c * width + DIM]) as f64).collect();
                let of_label = p[*label];
                let log_sum = softmax(&mut p);
                let k = weight(*label) / total;
                loss += k * (log_sum - of_label);
                for c in 0..classes {
                    let g = (k * (p[c] - f64::from(u8::from(c == *label)))) as f32;
                    slope[c * width..c * width + DIM].iter_mut().zip(*row).for_each(|(s, x)| *s += g * x);
                    slope[c * width + DIM] += g;
                }
                (loss, slope)
            }).map(|(l, s)| (l, s.into_iter().map(f64::from).collect::<Vec<f64>>()))
                .reduce(|| (0.0, vec![0.0; size]), |(a, mut x), (b, y)| { x.iter_mut().zip(y).for_each(|(p, q)| *p += q); (a + b, x) });
            for (i, x) in at.iter().enumerate() {
                if i % width != DIM {
                    loss += 0.5 * penalty * x * x;
                    slope[i] += penalty * x;
                }
            }
            (loss, slope)
        };
        let found = lbfgs(vec![0.0; size], value);
        Logistic {
            weights: (0..classes).flat_map(|c| found[c * width..c * width + DIM].iter().map(|x| *x as f32).collect::<Vec<_>>()).collect(),
            bias: (0..classes).map(|c| found[c * width + DIM]).collect(),
        }
    }

    pub fn chances(&self, v: &[f32]) -> Vec<f64> {
        let mut out: Vec<f64> = self.weights.chunks_exact(DIM).zip(&self.bias).map(|(w, b)| dot(w, v) as f64 + b).collect();
        softmax(&mut out);
        out
    }
}

/// Turns scores into chances that add up to 1, and returns the logarithm of their sum.
fn softmax(values: &mut [f64]) -> f64 {
    let top = values.iter().copied().fold(f64::MIN, f64::max);
    let sum: f64 = values.iter().map(|v| (v - top).exp()).sum();
    values.iter_mut().for_each(|v| *v = (*v - top).exp() / sum);
    top + sum.ln()
}

fn inner(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Walks downhill to the lowest point of a smooth, bowl-shaped function that returns (value, slope).
pub fn lbfgs(mut at: Vec<f64>, value: impl Fn(&[f64]) -> (f64, Vec<f64>)) -> Vec<f64> {
    const MEMORY: usize = 10;
    let (mut f, mut g) = value(&at);
    let mut past: Vec<(Vec<f64>, Vec<f64>, f64)> = vec![];
    for _ in 0..2000 {
        if g.iter().fold(0f64, |m, x| m.max(x.abs())) <= 2e-5 {
            break;
        }
        let mut step = g.clone();
        let mut alphas = vec![];
        for (s, y, rho) in past.iter().rev() {
            let a = rho * inner(s, &step);
            step.iter_mut().zip(y).for_each(|(d, y)| *d -= a * y);
            alphas.push(a);
        }
        let scale = past.last().map_or(1.0 / inner(&g, &g).sqrt().max(1e-12), |(_, y, rho)| 1.0 / (rho * inner(y, y)));
        step.iter_mut().for_each(|d| *d *= scale);
        for ((s, y, rho), a) in past.iter().zip(alphas.into_iter().rev()) {
            let b = rho * inner(y, &step);
            step.iter_mut().zip(s).for_each(|(d, s)| *d += (a - b) * s);
        }
        let down = -inner(&g, &step);
        let (mut size, mut moved) = (1.0, None);
        for _ in 0..30 {
            let next: Vec<f64> = at.iter().zip(&step).map(|(x, d)| x - size * d).collect();
            let (nf, ng) = value(&next);
            if nf <= f + 1e-4 * size * down {
                moved = Some((next, nf, ng));
                break;
            }
            size *= 0.5;
        }
        let Some((next, nf, ng)) = moved else { break };
        let s: Vec<f64> = next.iter().zip(&at).map(|(a, b)| a - b).collect();
        let y: Vec<f64> = ng.iter().zip(&g).map(|(a, b)| a - b).collect();
        let sy = inner(&s, &y);
        if sy > 1e-12 {
            if past.len() == MEMORY {
                past.remove(0);
            }
            past.push((s, y, 1.0 / sy));
        }
        (at, f, g) = (next, nf, ng);
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_classifier_learns_what_it_is_shown() {
        let row = |n: usize| { let mut v = vec![0.1f32; DIM]; v[n] = 1.0; unit(&v) };
        let rows: Vec<Vec<f32>> = (0..60).map(|i| row(i % 3)).collect();
        let labels: Vec<usize> = (0..60).map(|i| i % 3).collect();
        let model = Logistic::fit(&rows.iter().map(|r| &r[..]).collect::<Vec<_>>(), &labels, 3);
        for n in 0..3 {
            let chances = model.chances(&row(n));
            assert!(chances[n] > 0.9, "{chances:?}");
            assert!((chances.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn percentiles_and_random_numbers_behave() {
        assert_eq!((percentile(&[1.0, 2.0, 4.0], 50.0), percentile(&[1.0, 2.0, 4.0], 75.0), percentile(&[7.0], 90.0)), (2.0, 3.0, 7.0));
        let mut rng = Rng::new(5);
        let mut counts = [0; 10];
        (0..10_000).for_each(|_| counts[rng.below(10)] += 1);
        assert!(counts.iter().all(|c| (850..1150).contains(c)), "{counts:?}");
        let mut list: Vec<usize> = (0..50).collect();
        rng.shuffle(&mut list);
        assert_ne!(list, (0..50).collect::<Vec<_>>());
        list.sort();
        assert_eq!(list, (0..50).collect::<Vec<_>>());
    }

    #[test]
    fn dot_covers_the_tail() {
        let a: Vec<f32> = (0..19).map(|x| x as f32).collect();
        assert_eq!(dot(&a, &a), (0..19).map(|x| (x * x) as f32).sum::<f32>());
    }
}
