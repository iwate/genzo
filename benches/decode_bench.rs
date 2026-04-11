use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use genzo::develop::{
    decode::{decode_for_export, decode_with_params, decode_with_params_from_bytes},
    params::{DevelopParams, ToneCurve, WhiteBalance},
};
use genzo::ui::metadata_modal::extract_all_metadata;
use std::path::Path;

static DNG_PATH: &str = "tests/assets/img.dng";

/// Benchmark the preview decode path (bilinear + half_size=1) used on every
/// parameter change.  Two cases: default params and a non-default set to
/// exercise the full apply_develop_params branch.
fn bench_preview(c: &mut Criterion) {
    let path = Path::new(DNG_PATH);
    if !path.exists() {
        eprintln!("skipping bench_preview: {} not found", DNG_PATH);
        return;
    }
    let raw_bytes = std::fs::read(path).expect("failed to read benchmark raw file");

    let cases: &[(&str, DevelopParams)] = &[
        (
            "default",
            DevelopParams::default(),
        ),
        (
            "exposure+0.5/wb_adjusted/nr50",
            DevelopParams {
                exposure: 0.5,
                highlight_recovery: 2,
                white_balance: WhiteBalance {
                    r: 1.5,
                    g1: 1.0,
                    b: 1.2,
                    g2: 1.0,
                },
                noise_reduction: 50,
                tone_curve: ToneCurve::default(),
            },
        ),
        (
            "tone_curve_enabled",
            DevelopParams {
                exposure: 0.0,
                highlight_recovery: 0,
                white_balance: WhiteBalance::default(),
                noise_reduction: 0,
                tone_curve: ToneCurve {
                    points: [0.0, 0.18, 0.52, 0.85, 1.0],
                    enabled: true,
                },
            },
        ),
    ];

    let mut group = c.benchmark_group("preview/decode_with_params");
    // RAW decode is slow; 10 samples is enough for a stable estimate.
    group.sample_size(10);

    for (label, params) in cases {
        group.bench_with_input(BenchmarkId::new("params", label), params, |b, p| {
            b.iter(|| decode_with_params(path, p).expect("decode_with_params failed"));
        });
    }

    for (label, params) in cases {
        group.bench_with_input(BenchmarkId::new("bytes", label), params, |b, p| {
            b.iter(|| {
                decode_with_params_from_bytes(raw_bytes.as_slice(), p)
                    .expect("decode_with_params_from_bytes failed")
            });
        });
    }

    group.finish();
}

/// Benchmark the export decode path (AHD + half_size=0) as a reference for
/// how much more expensive full-quality re-decode is compared to the preview
/// path.
fn bench_export(c: &mut Criterion) {
    let path = Path::new(DNG_PATH);
    if !path.exists() {
        eprintln!("skipping bench_export: {} not found", DNG_PATH);
        return;
    }

    let params = DevelopParams::default();

    let mut group = c.benchmark_group("export/decode_for_export");
    group.sample_size(10);

    group.bench_function("default_params", |b| {
        b.iter(|| decode_for_export(path, &params).expect("decode_for_export failed"));
    });

    group.finish();
}

/// Benchmark extract_all_metadata alone, to quantify the overhead that was
/// previously paid on every parameter-change decode.
fn bench_metadata_only(c: &mut Criterion) {
    let path = Path::new(DNG_PATH);
    if !path.exists() {
        eprintln!("skipping bench_metadata_only: {} not found", DNG_PATH);
        return;
    }

    let mut group = c.benchmark_group("overhead/extract_all_metadata");
    group.bench_function("img.dng", |b| {
        b.iter(|| extract_all_metadata(path).expect("metadata extraction failed"));
    });
    group.finish();
}

criterion_group!(benches, bench_preview, bench_export, bench_metadata_only);
criterion_main!(benches);
