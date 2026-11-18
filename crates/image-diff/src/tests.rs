use std::sync::atomic::AtomicBool;

use super::render::{
    render_rgba, MagnitudeScale, RenderStyle, NEGATIVE_RGB, NEUTRAL_RGB, POSITIVE_RGB,
};
use super::*;

fn solid(w: usize, h: usize, rgb: [u8; 3]) -> Vec<u8> {
    (0..w * h).flat_map(|_| rgb).collect()
}

fn cfg(measure: Measure, tolerance: f64, bin_width: u32) -> DiffConfig {
    DiffConfig {
        measure,
        tolerance,
        bin_width,
    }
}

fn run(a: &[u8], b: &[u8], w: usize, h: usize, c: DiffConfig) -> DiffResult {
    compare(
        &RgbPlane::new(w, h, a).unwrap(),
        &RgbPlane::new(w, h, b).unwrap(),
        &c,
        None,
    )
    .unwrap()
}

/// Deterministic pseudo-random bytes.
fn noise(n: usize, mut s: u64) -> Vec<u8> {
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s as u8
        })
        .collect()
}

fn assert_conservation(r: &DiffResult) {
    let s = &r.stats;
    assert_eq!(s.positive + s.negative + s.unchanged, s.total);
    assert_eq!(s.total, (r.width * r.height) as u64);
    let h = &r.histograms;
    assert_eq!(h.positive.iter().sum::<u64>(), s.positive);
    assert_eq!(h.negative.iter().sum::<u64>(), s.negative);
    assert_eq!(h.absolute.iter().sum::<u64>(), s.total);
    assert_eq!(h.edges.len(), h.bins() + 1);
    for curve in [h.cumulative_positive(), h.cumulative_negative()] {
        assert!(curve.windows(2).all(|p| p[0] <= p[1]), "monotone");
        assert!(curve.iter().all(|&v| (0.0..=1.0).contains(&v)));
    }
    assert_eq!(
        *h.cumulative_positive().last().unwrap(),
        if s.positive > 0 { 1.0 } else { 0.0 }
    );
    assert_eq!(
        *h.cumulative_negative().last().unwrap(),
        if s.negative > 0 { 1.0 } else { 0.0 }
    );
}

#[test]
fn identical_images_have_no_difference() {
    let img = noise(31 * 17 * 3, 7);
    for m in [
        Measure::Luminance601,
        Measure::MeanRgb,
        Measure::Channel(Channel::Green),
    ] {
        let r = run(&img, &img, 31, 17, cfg(m, 0.0, 4));
        assert!(r.signed.iter().all(|&d| d == 0.0));
        assert_eq!((r.stats.positive, r.stats.negative), (0, 0));
        assert_eq!(r.stats.unchanged, 31 * 17);
        assert_eq!(
            (
                r.stats.mean_abs,
                r.stats.rms,
                r.stats.max_positive,
                r.stats.min_negative
            ),
            (0.0, 0.0, 0.0, 0.0)
        );
        assert_eq!(r.histograms.absolute[0], 31 * 17);
        assert_conservation(&r);
    }
}

#[test]
fn uniform_positive_difference() {
    // A brighter than B by exactly 40 levels in every channel.
    let (a, b) = (solid(8, 5, [140, 140, 140]), solid(8, 5, [100, 100, 100]));
    for m in [
        Measure::MeanRgb,
        Measure::Channel(Channel::Red),
        Measure::Channel(Channel::Blue),
    ] {
        let r = run(&a, &b, 8, 5, cfg(m, 10.0, 4));
        assert!(r.signed.iter().all(|&d| d == 40.0), "{m:?}");
        assert_eq!(r.stats.positive, 40);
        assert_eq!(r.stats.negative, 0);
        assert_eq!(r.stats.mean_signed, 40.0);
        // |D| = 40 falls in bin [40, 44) = index 10.
        assert_eq!(r.histograms.positive[10], 40);
        assert_eq!(r.histograms.cumulative_positive()[9], 0.0);
        assert_eq!(r.histograms.cumulative_positive()[10], 1.0);
        assert_eq!(r.histograms.positive_fraction(r.stats.total)[10], 1.0);
        assert_conservation(&r);
    }
    // Luminance of a grey level g is g * (0.299 + 0.587 + 0.114) ~ g (not exactly, in binary64).
    let r = run(&a, &b, 8, 5, cfg(Measure::Luminance601, 10.0, 4));
    assert!(r.signed.iter().all(|&d| (d - 40.0).abs() < 1e-12));
    assert_eq!(r.stats.positive, 40);
}

#[test]
fn uniform_negative_difference() {
    let (a, b) = (solid(6, 6, [10, 20, 30]), solid(6, 6, [60, 70, 80]));
    let r = run(&a, &b, 6, 6, cfg(Measure::MeanRgb, 5.0, 10));
    assert!(r.signed.iter().all(|&d| d == -50.0));
    assert_eq!((r.stats.positive, r.stats.negative), (0, 36));
    assert_eq!(r.stats.min_negative, -50.0);
    assert_eq!(r.stats.max_positive, 0.0);
    // |D| = 50 is the left edge of bin [50, 60) = index 5.
    assert_eq!(r.histograms.negative[5], 36);
    assert_eq!(r.histograms.cumulative_negative()[5], 1.0);
    assert_eq!(
        r.histograms.cumulative_positive(),
        vec![0.0; r.histograms.bins()]
    );
    assert_conservation(&r);
}

#[test]
fn mixed_differences_and_sign_handling() {
    // Row of four pixels: +100, -100, +5 (within tolerance), -5 (within tolerance).
    let a = [200, 0, 0, 0, 0, 0, 105, 0, 0, 100, 0, 0];
    let b = [100, 0, 0, 100, 0, 0, 100, 0, 0, 105, 0, 0];
    let r = run(&a, &b, 4, 1, cfg(Measure::Channel(Channel::Red), 5.0, 50));
    assert_eq!(r.signed, vec![100.0, -100.0, 5.0, -5.0]);
    assert_eq!(
        (r.class(0), r.class(1), r.class(2), r.class(3)),
        (1, -1, 0, 0)
    );
    assert_eq!(
        (r.stats.positive, r.stats.negative, r.stats.unchanged),
        (1, 1, 2)
    );
    assert_eq!(r.stats.mean_signed, 0.0, "signs cancel in the mean");
    assert_eq!(r.stats.mean_abs, 52.5, "but not in the mean magnitude");
    // Positive and negative magnitudes are binned separately: both 100 -> bin [100, 150).
    assert_eq!(r.histograms.positive, vec![0, 0, 1, 0, 0, 0]);
    assert_eq!(r.histograms.negative, vec![0, 0, 1, 0, 0, 0]);
    // Unchanged pixels count in the absolute histogram only.
    assert_eq!(r.histograms.absolute, vec![2, 0, 2, 0, 0, 0]);
    assert_conservation(&r);
    // Swapping A and B negates D and exchanges the positive and negative outputs.
    let s = run(&b, &a, 4, 1, cfg(Measure::Channel(Channel::Red), 5.0, 50));
    assert_eq!(s.signed, vec![-100.0, 100.0, -5.0, 5.0]);
    assert_eq!(s.histograms.positive, r.histograms.negative);
    assert_eq!(
        (s.stats.max_positive, s.stats.min_negative),
        (100.0, -100.0)
    );
}

#[test]
fn tolerance_is_strict_and_boundary_magnitudes() {
    // |D| exactly equal to the tolerance is unchanged; above it is not.
    let a = [20, 0, 0, 21, 0, 0, 255, 0, 0, 0, 0, 0];
    let b = [10, 0, 0, 10, 0, 0, 0, 0, 0, 255, 0, 0];
    let r = run(&a, &b, 4, 1, cfg(Measure::Channel(Channel::Red), 10.0, 1));
    assert_eq!((r.class(0), r.class(1)), (0, 1));
    // Full-range magnitudes 255 land in the last unit bin [255, 256).
    assert_eq!(r.histograms.bins(), 256);
    assert_eq!(r.histograms.positive[255], 1);
    assert_eq!(r.histograms.negative[255], 1);
    assert_eq!(
        (r.stats.max_positive, r.stats.min_negative),
        (255.0, -255.0)
    );
    // Tolerance 255: nothing can exceed it.
    let r = run(&a, &b, 4, 1, cfg(Measure::Channel(Channel::Red), 255.0, 1));
    assert_eq!(r.stats.unchanged, 4);
    // Tolerance 0: every non-zero difference counts.
    let r = run(&a, &b, 4, 1, cfg(Measure::Channel(Channel::Red), 0.0, 1));
    assert_eq!(r.stats.unchanged, 0);
}

#[test]
fn bin_edges_follow_numpy_semantics() {
    let c = cfg(Measure::MeanRgb, 0.0, 64);
    assert_eq!(c.bin_edges(), vec![0, 64, 128, 192, 256]);
    let c = cfg(Measure::MeanRgb, 0.0, 100);
    assert_eq!(
        c.bin_edges(),
        vec![0, 100, 200, 256],
        "last bin is narrower"
    );
    let c = cfg(Measure::MeanRgb, 0.0, 256);
    assert_eq!(c.bin_edges(), vec![0, 256]);
    // Values on edges belong to the bin on the right; exhaustive over quarter levels.
    for width in [1u32, 3, 4, 7, 64, 100, 256] {
        let edges = cfg(Measure::MeanRgb, 0.0, width).bin_edges();
        let bins = edges.len() - 1;
        for q in 0..(256 * 4) {
            let v = q as f64 / 4.0;
            let k = bin_index(v, width, bins);
            assert!(
                edges[k] as f64 <= v && v < edges[k + 1] as f64,
                "v={v} w={width} k={k}"
            );
        }
        // Values just below an edge stay in the lower bin.
        for e in &edges[1..edges.len() - 1] {
            let v = f64::from(*e).next_down();
            let k = bin_index(v, width, bins);
            assert!(edges[k] as f64 <= v && v < edges[k + 1] as f64);
        }
    }
}

#[test]
fn mean_rgb_has_thirds() {
    // (1 + 0 + 0) / 3: a value that is not an integer.
    let r = run(&[1, 0, 0], &[0, 0, 0], 1, 1, cfg(Measure::MeanRgb, 0.0, 1));
    assert_eq!(r.signed[0], 1.0 / 3.0);
    assert_eq!(r.histograms.positive[0], 1);
}

#[test]
fn channel_selection_reads_the_right_channel() {
    let a = [50, 60, 70];
    let b = [10, 100, 70];
    let d = |c| run(&a, &b, 1, 1, cfg(Measure::Channel(c), 0.0, 1)).signed[0];
    assert_eq!(d(Channel::Red), 40.0);
    assert_eq!(d(Channel::Green), -40.0);
    assert_eq!(d(Channel::Blue), 0.0);
    // Luminance weights green most heavily.
    let l = run(&a, &b, 1, 1, cfg(Measure::Luminance601, 0.0, 1)).signed[0];
    let want = (0.299 * 50.0 + 0.587 * 60.0 + 0.114 * 70.0)
        - (0.299 * 10.0 + 0.587 * 100.0 + 0.114 * 70.0);
    assert_eq!(l, want);
    assert!(l < 0.0);
}

#[test]
fn invalid_inputs() {
    let a = solid(4, 4, [0, 0, 0]);
    let b = solid(4, 5, [0, 0, 0]);
    let pa = RgbPlane::new(4, 4, &a).unwrap();
    let pb = RgbPlane::new(4, 5, &b).unwrap();
    assert_eq!(
        compare(&pa, &pb, &DiffConfig::default(), None).unwrap_err(),
        DiffError::DimensionMismatch {
            a: (4, 4),
            b: (4, 5)
        }
    );
    assert!(RgbPlane::new(0, 4, &[]).is_err());
    assert!(RgbPlane::new(4, 4, &a[..47]).is_err());
    for t in [-0.5, 255.5, f64::NAN, f64::INFINITY] {
        let c = DiffConfig {
            tolerance: t,
            ..DiffConfig::default()
        };
        // Compare bit patterns: NaN != NaN under PartialEq.
        match compare(&pa, &pa, &c, None).unwrap_err() {
            DiffError::Tolerance(got) => assert_eq!(got.to_bits(), t.to_bits()),
            other => panic!("expected tolerance error, got {other:?}"),
        }
    }
    for w in [0, 257] {
        let c = DiffConfig {
            bin_width: w,
            ..DiffConfig::default()
        };
        assert_eq!(
            compare(&pa, &pa, &c, None).unwrap_err(),
            DiffError::BinWidth(w)
        );
    }
}

#[test]
fn percent_tolerance_conversion() {
    assert_eq!(DiffConfig::tolerance_from_percent(100.0), 255.0);
    assert_eq!(DiffConfig::tolerance_from_percent(0.0), 0.0);
    assert_eq!(DiffConfig::tolerance_from_percent(10.0), 25.5);
}

#[test]
fn deterministic_and_cancellable() {
    let a = noise(120 * 80 * 3, 1);
    let b = noise(120 * 80 * 3, 2);
    let first = run(&a, &b, 120, 80, DiffConfig::default());
    for _ in 0..5 {
        assert_eq!(run(&a, &b, 120, 80, DiffConfig::default()), first);
    }
    assert_conservation(&first);
    let cancel = AtomicBool::new(true);
    let pa = RgbPlane::new(120, 80, &a).unwrap();
    let pb = RgbPlane::new(120, 80, &b).unwrap();
    assert_eq!(
        compare(&pa, &pb, &DiffConfig::default(), Some(&cancel)).unwrap_err(),
        DiffError::Cancelled
    );
    let go = AtomicBool::new(false);
    assert_eq!(
        compare(&pa, &pb, &DiffConfig::default(), Some(&go)).unwrap(),
        first
    );
}

#[test]
fn random_images_conserve_counts_for_all_settings() {
    let a = noise(37 * 29 * 3, 11);
    let b = noise(37 * 29 * 3, 12);
    for m in [
        Measure::Luminance601,
        Measure::MeanRgb,
        Measure::Channel(Channel::Red),
    ] {
        for t in [0.0, 0.5, 10.0, 100.0, 255.0] {
            for w in [1, 4, 7, 64, 256] {
                assert_conservation(&run(&a, &b, 37, 29, cfg(m, t, w)));
            }
        }
    }
}

#[test]
fn diverging_render_uses_sign_colours_and_neutral_zero() {
    let a = [255, 0, 0, 0, 0, 0, 7, 0, 0, 128, 0, 0];
    let b = [0, 0, 0, 255, 0, 0, 7, 0, 0, 0, 0, 0];
    let r = run(&a, &b, 4, 1, cfg(Measure::Channel(Channel::Red), 0.0, 1));
    let px = render_rgba(&r, RenderStyle::Diverging, MagnitudeScale::Fixed, None);
    assert_eq!(&px[0..3], &POSITIVE_RGB, "+255 is full red");
    assert_eq!(&px[4..7], &NEGATIVE_RGB, "-255 is full blue");
    assert_eq!(&px[8..11], &NEUTRAL_RGB, "zero is neutral");
    // +128 lies strictly between white and full red in every channel.
    for c in 0..3 {
        let (lo, hi) = (POSITIVE_RGB[c], 255);
        assert!(
            px[12 + c] > lo && px[12 + c] < hi,
            "channel {c}: {}",
            px[12 + c]
        );
    }
    assert!(px.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    // Auto scale: the largest magnitude is full colour.
    let r2 = run(
        &[100, 0, 0],
        &[50, 0, 0],
        1,
        1,
        cfg(Measure::Channel(Channel::Red), 0.0, 1),
    );
    let auto = render_rgba(&r2, RenderStyle::Diverging, MagnitudeScale::Auto, None);
    assert_eq!(&auto[0..3], &POSITIVE_RGB);
    // Rendering does not modify the numerical result.
    let before = r.clone();
    let _ = render_rgba(
        &r,
        RenderStyle::WorkbenchOverlay,
        MagnitudeScale::Fixed,
        None,
    );
    assert_eq!(r, before);
}

#[test]
fn magnitude_is_monotone_in_colour() {
    // Larger |D| never gives a lighter colour (green channel decreases monotonically).
    let n = 256;
    let a: Vec<u8> = (0..n).flat_map(|v| [v as u8, 0, 0]).collect();
    let b = solid(n, 1, [0, 0, 0]);
    let r = run(&a, &b, n, 1, cfg(Measure::Channel(Channel::Red), 0.0, 1));
    let px = render_rgba(&r, RenderStyle::Diverging, MagnitudeScale::Fixed, None);
    let greens: Vec<u8> = px.as_chunks::<4>().0.iter().map(|p| p[1]).collect();
    assert!(greens.windows(2).all(|g| g[0] >= g[1]));
}

#[test]
fn workbench_overlay_formula() {
    // Tolerance 10; positive pixel with D = 110 and max 110 -> v = 255; D = 60 -> v = trunc(127.5) = 127.
    let a = [110, 0, 0, 60, 0, 0, 3, 4, 5, 0, 0, 0];
    let b = [0, 0, 0, 0, 0, 0, 3, 4, 5, 20, 0, 0];
    let r = run(&a, &b, 4, 1, cfg(Measure::Channel(Channel::Red), 10.0, 4));
    let plane = RgbPlane::new(4, 1, &a).unwrap();
    let px = render_rgba(
        &r,
        RenderStyle::WorkbenchOverlay,
        MagnitudeScale::Fixed,
        Some(&plane),
    );
    assert_eq!(&px[0..3], &[255, 0, 0]);
    assert_eq!(&px[4..7], &[127, 0, 0]);
    assert_eq!(&px[8..11], &[3, 4, 5], "unchanged pixels show image A");
    // Negative D = -20, max 20: v = (20 - 10) / max(1, 20 - 10) = 1 -> 255 blue.
    assert_eq!(&px[12..15], &[0, 0, 255]);
}
