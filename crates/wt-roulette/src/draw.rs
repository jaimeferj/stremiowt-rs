//! Everything left to chance, over one generator. The rules are the original's, down to how many numbers each step
//! takes and in which order, so that its draws can be replayed; the numbers themselves are not .NET's.

use std::collections::HashSet;
use std::ops::RangeInclusive;

use rand::RngCore;

/// 0 up to, not including, 1.
fn fraction(rng: &mut dyn RngCore) -> f64 {
    (rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64
}

pub fn within(rng: &mut dyn RngCore, range: RangeInclusive<u32>) -> u32 {
    let values = u64::from(range.end() - range.start()) + 1;
    range.start() + (rng.next_u64() % values) as u32
}

/// Sorts by a number drawn for each item, as the original does. .NET draws none when there is nothing to sort.
pub fn shuffle<T>(rng: &mut dyn RngCore, items: impl IntoIterator<Item = T>) -> Vec<T> {
    let items: Vec<T> = items.into_iter().collect();
    if items.len() < 2 {
        return items;
    }
    let mut keyed: Vec<(u64, T)> = items
        .into_iter()
        .map(|item| (rng.next_u64() >> 33, item))
        .collect();
    keyed.sort_by_key(|(key, _)| *key);
    keyed.into_iter().map(|(_, item)| item).collect()
}

/// The first place where the weights add up to a random part of their sum.
fn weighted(rng: &mut dyn RngCore, weights: &[f64]) -> usize {
    let mut left = fraction(rng) * weights.iter().sum::<f64>();
    weights
        .iter()
        .position(|w| {
            left -= w;
            left <= 0.0
        })
        .unwrap_or(weights.len() - 1)
}

/// One of the films, the better suited more often. Returns its place in `scores`, which must not be empty.
pub fn winner(rng: &mut dyn RngCore, scores: &[f64]) -> usize {
    let weights: Vec<f64> = scores
        .iter()
        .map(|s| if *s < 0.01 { 0.01 } else { *s })
        .map(|s| s * s)
        .collect();
    weighted(rng, &weights)
}

/// The order in which the finalists go, the worst suited sooner more often. The one left is not in it.
pub fn eliminations(rng: &mut dyn RngCore, scores: &[f64]) -> Vec<usize> {
    let mut left: Vec<usize> = (0..scores.len()).collect();
    let mut order = Vec::new();
    while left.len() > 1 {
        let weights: Vec<f64> = left
            .iter()
            .map(|i| 1.2 - scores[*i].clamp(0.0, 1.0))
            .collect();
        order.push(left.remove(weighted(rng, &weights)));
    }
    order
}

/// Which of the films go on the wheel, best ranked first in `films` as (id, score). Those of the last draws are left
/// out while there are enough others, or the same room would always see the same wheel.
pub fn reel(
    rng: &mut dyn RngCore,
    films: &[(&str, f64)],
    size: usize,
    shown_lately: &HashSet<String>,
) -> Vec<usize> {
    let all = 0..films.len();
    let fresh: Vec<usize> = all
        .clone()
        .filter(|i| !shown_lately.contains(films[*i].0))
        .collect();
    let mut pool = if fresh.len() >= size {
        fresh
    } else {
        all.collect()
    };
    pool.truncate((size * 5).max(60));
    let mut reel = Vec::new();
    while reel.len() < size && !pool.is_empty() {
        let scores: Vec<f64> = pool.iter().map(|i| films[*i].1).collect();
        reel.push(pool.remove(winner(rng, &scores)));
    }
    reel
}
