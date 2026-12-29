//! Micro-benchmarks for the hot analytical primitives.
//!
//! Run with `cargo bench -p habits-analytics`.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use habits_analytics::correlation::pearson;
use habits_analytics::productivity::{ProductivityInputs, ProductivityWeights, productivity_score};

fn correlation(c: &mut Criterion) {
    let xs: Vec<f64> = (0..1024).map(|i| f64::from(i) * 0.37).collect();
    let ys: Vec<f64> = xs.iter().map(|x| x.sin() + x * 0.1).collect();

    c.bench_function("pearson/1024", |b| {
        b.iter(|| pearson(black_box(&xs), black_box(&ys)));
    });
}

fn productivity(c: &mut Criterion) {
    let inputs = ProductivityInputs {
        due_habits: 5,
        completed_habits: 4,
        useful_minutes: 240,
        neutral_minutes: 60,
        wasted_minutes: 30,
        sleep_minutes: Some(7 * 60 + 30),
    };
    let weights = ProductivityWeights::default();

    c.bench_function("productivity_score", |b| {
        b.iter(|| productivity_score(black_box(inputs), black_box(weights)));
    });
}

criterion_group!(benches, correlation, productivity);
criterion_main!(benches);
