//! Headless research workflows: load → prepare → analyse → export, plus robustness.
//! All images are generated in the tests (no external or licensed images).

use std::path::{Path, PathBuf};

use ferris_cdch::{AlphaPolicy, Analyzer, CdchConfig, CenterSpec};
use image_diff::render::{MagnitudeScale, RenderStyle};
use image_diff::{DiffConfig, Measure};
use studio_core::cdch::{analyze_single, center_is_inside, compare_cdch, CenterMode};
use studio_core::export::{
    export_cdch_comparison, export_pixel_diff, export_single, DiffPresentation, ExportOptions,
};
use studio_core::loading::{load_image, load_image_bytes, LoadError, LoadedImage};
use studio_core::pixel_diff::{compare_pixels, Alignment, PixelDiffError};
use studio_core::prepare::{prepare, Preprocess};
use studio_core::settings::{self, Settings, Theme};
use studio_core::synthetic::{test_card, test_card_png};

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "studio-core-test-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn encode(img: &image::DynamicImage, format: image::ImageFormat) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, format).unwrap();
    out.into_inner()
}

#[test]
fn loads_supported_formats_and_records_metadata() {
    let png = test_card_png(64, 48, 0);
    let img = load_image_bytes("card.png", &png).unwrap();
    assert_eq!((img.width, img.height), (64, 48));
    assert_eq!(img.format, "Png");
    assert_eq!(img.source_color, "Rgba8");
    assert!(img.has_alpha && img.fully_opaque);
    assert_eq!(img.file_sha256.len(), 64);
    // PNG is lossless: decoded pixels equal the generated ones.
    assert_eq!(img.rgba, test_card(64, 48, 0).rgba);

    let rgb = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(20, 10, |x, y| {
        image::Rgb([x as u8 * 10, y as u8 * 20, 7])
    }));
    for (fmt, name) in [
        (image::ImageFormat::Jpeg, "Jpeg"),
        (image::ImageFormat::WebP, "WebP"),
        (image::ImageFormat::Bmp, "Bmp"),
        (image::ImageFormat::Tiff, "Tiff"),
        (image::ImageFormat::Gif, "Gif"),
    ] {
        let bytes = encode(&rgb, fmt);
        let img = load_image_bytes("x", &bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!((img.width, img.height, img.format.as_str()), (20, 10, name));
    }

    // 16-bit and greyscale sources are converted to 8-bit RGBA and reported as such.
    let g16 = image::DynamicImage::ImageLuma16(image::ImageBuffer::from_fn(4, 4, |x, _| {
        image::Luma([x as u16 * 20000])
    }));
    let img = load_image_bytes("g16.png", &encode(&g16, image::ImageFormat::Png)).unwrap();
    assert_eq!(
        (img.source_color.as_str(), img.source_bits_per_channel),
        ("L16", 16)
    );
    assert_eq!(
        &img.rgba[4..8],
        &[78, 78, 78, 255],
        "20000/257 rounds to 78"
    );

    // Transparency is detected.
    let rgba = image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(3, 3, |x, _| {
        image::Rgba([200, 100, 50, (x * 100) as u8])
    }));
    let img = load_image_bytes("t.png", &encode(&rgba, image::ImageFormat::Png)).unwrap();
    assert!(img.has_alpha && !img.fully_opaque);
    assert!(img.summary().contains("has transparency"));
}

#[test]
fn rejects_corrupt_unsupported_and_oversized_files() {
    let png = test_card_png(32, 32, 1);
    // Truncated data.
    assert!(matches!(
        load_image_bytes("t.png", &png[..png.len() / 2]),
        Err(LoadError::Decode(_))
    ));
    // Not an image at all.
    assert!(matches!(
        load_image_bytes("a.txt", b"hello, this is text"),
        Err(LoadError::Unsupported(_))
    ));
    assert!(load_image_bytes("empty", b"").is_err());
    // A PNG header that declares 100000 x 100000 pixels is refused before allocation.
    let mut huge = png.clone();
    huge[16..20].copy_from_slice(&100_000u32.to_be_bytes());
    huge[20..24].copy_from_slice(&100_000u32.to_be_bytes());
    let err = load_image_bytes("huge.png", &huge).unwrap_err();
    assert!(
        matches!(err, LoadError::ImageTooLarge { .. } | LoadError::Decode(_)),
        "{err:?}"
    );
    // Missing file and directory.
    assert!(matches!(
        load_image(Path::new("/definitely/not/here.png")),
        Err(LoadError::Io(_))
    ));
    assert!(matches!(
        load_image(&std::env::temp_dir()),
        Err(LoadError::Io(_))
    ));
    // Messages are actionable sentences.
    assert!(LoadError::ImageTooLarge {
        width: 1,
        height: 2
    }
    .to_string()
    .contains("limit"));
}

#[test]
fn preprocessing_rules() {
    assert_eq!(
        Preprocess::WORKBENCH_CANVAS.target_size(1000, 400),
        (500, 200)
    );
    assert_eq!(
        Preprocess::WORKBENCH_CANVAS.target_size(700, 1000),
        (350, 500)
    );
    assert_eq!(
        Preprocess::WORKBENCH_CANVAS.target_size(300, 200),
        (300, 200),
        "never upscales"
    );
    assert_eq!(
        Preprocess::WORKBENCH_CANVAS.target_size(1001, 3),
        (500, 1),
        "floor and at least 1"
    );
    assert_eq!(Preprocess::WORKBENCH_256.target_size(37, 900), (256, 256));
    assert_eq!(Preprocess::Original.target_size(37, 900), (37, 900));

    let img = test_card(120, 80, 0);
    let p = prepare(&img, AlphaPolicy::Ignore, Preprocess::Original);
    assert!(!p.resized());
    assert_eq!(p.rgb.as_bytes().len(), 120 * 80 * 3);
    let p = prepare(&img, AlphaPolicy::Ignore, Preprocess::WORKBENCH_256);
    assert!(p.resized());
    assert_eq!((p.rgb.width(), p.rgb.height()), (256, 256));

    // Alpha policy is applied before resizing and changes translucent pixels only.
    let mut rgba = img.rgba.clone();
    rgba[3] = 0;
    let translucent = LoadedImage::from_rgba("t", 120, 80, rgba).unwrap();
    let ignore = prepare(&translucent, AlphaPolicy::Ignore, Preprocess::Original);
    let white = prepare(&translucent, AlphaPolicy::OVER_WHITE, Preprocess::Original);
    assert_eq!(&white.rgb.as_bytes()[0..3], &[255, 255, 255]);
    assert_eq!(&ignore.rgb.as_bytes()[0..3], &img.rgba[0..3]);
    assert_eq!(&white.rgb.as_bytes()[3..], &ignore.rgb.as_bytes()[3..]);
}

#[test]
fn centre_modes() {
    assert_eq!(CenterMode::Archived.to_spec(9, 9), CenterSpec::Archived);
    // Relative centre: (128, 128) in 256 x 256 maps to the middle of any image.
    let m = CenterMode::Relative {
        x: 128.0,
        y: 128.0,
        ref_w: 256,
        ref_h: 256,
    };
    assert_eq!(
        m.to_spec(100, 50),
        CenterSpec::Explicit { x: 50.0, y: 25.0 }
    );
    // The far corner is clamped to the last pixel.
    let m = CenterMode::Relative {
        x: 256.0,
        y: 256.0,
        ref_w: 256,
        ref_h: 256,
    };
    assert_eq!(m.to_spec(10, 20), CenterSpec::Explicit { x: 9.0, y: 19.0 });
    assert!(center_is_inside(0.0, 0.0, 1, 1));
    assert!(
        center_is_inside(-0.5, -0.5, 4, 4),
        "Math.round(-0.5) = -0 is inside"
    );
    assert!(!center_is_inside(3.5, 0.0, 4, 4), "rounds to 4, outside");
    assert!(!center_is_inside(f64::NAN, 0.0, 4, 4));
}

/// Look for strings that would reveal where the user keeps files.
fn assert_no_paths(text: &str, dir: &Path) {
    assert!(
        !text.contains(&*dir.to_string_lossy()),
        "manifest contains an absolute path"
    );
    if let Some(home) = std::env::var_os("HOME") {
        let home = home.to_string_lossy();
        if home.len() > 1 {
            assert!(
                !text.contains(&*home),
                "manifest contains the home directory"
            );
        }
    }
}

fn read_manifest(report: &studio_core::export::ExportReport) -> serde_json::Value {
    let text = std::fs::read_to_string(report.directory.join("manifest.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn verify_checksums(report: &studio_core::export::ExportReport) {
    use sha2::Digest;
    let manifest = read_manifest(report);
    let listed = manifest["files"].as_array().unwrap();
    assert_eq!(
        listed.len() + 1,
        report.files.len(),
        "every file except the manifest is listed"
    );
    for f in listed {
        let bytes = std::fs::read(report.directory.join(f["name"].as_str().unwrap())).unwrap();
        let sum: String = sha2::Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(f["sha256"].as_str().unwrap(), sum);
        assert_eq!(f["bytes"].as_u64().unwrap(), bytes.len() as u64);
    }
}

#[test]
fn single_image_workflow_and_export() {
    let dir = temp_dir("single");
    let src = dir.join("card.png");
    std::fs::write(&src, test_card_png(96, 64, 0)).unwrap();
    let img = load_image(&src).unwrap();
    assert_eq!(img.file_name, "card.png", "only the file name is kept");
    let prepared = prepare(&img, AlphaPolicy::Ignore, Preprocess::Original);
    let analyzer = Analyzer::new();
    let a = analyze_single(
        &analyzer,
        &prepared,
        CenterMode::Explicit { x: 40.0, y: 30.0 },
        5,
    )
    .unwrap();
    // The Studio passes pixels to Ferris unchanged: identical to a direct Ferris call.
    let direct = ferris_cdch::compute(
        &prepared.rgb.view(),
        &CdchConfig::default()
            .with_center(CenterSpec::Explicit { x: 40.0, y: 30.0 })
            .with_angle_step(5),
    )
    .unwrap();
    assert_eq!(a.result, direct);
    assert_eq!(a.result.n_rays(), 72);

    let report = export_single(&dir, &img, &prepared, &a, &ExportOptions::default()).unwrap();
    let names: Vec<_> = report.files.iter().map(|f| f.name.as_str()).collect();
    for n in [
        "cdch_matrix.csv",
        "cdch_counts.csv",
        "cdch_matrix.npy",
        "cdch_counts.npy",
        "ray_lengths.npy",
        "cdch_map.png",
        "manifest.json",
    ] {
        assert!(names.contains(&n), "missing {n}");
    }
    verify_checksums(&report);
    let manifest = read_manifest(&report);
    assert_eq!(
        manifest["provenance"]["schema"],
        "cdch-research-studio/export/1"
    );
    assert_eq!(
        manifest["provenance"]["ferris_version"],
        ferris_cdch::VERSION
    );
    assert_eq!(manifest["configuration"]["angle_step_deg"], 5);
    assert_eq!(
        manifest["configuration"]["center"],
        serde_json::json!([40.0, 30.0])
    );
    assert_eq!(manifest["image"]["file_name"], "card.png");
    assert_eq!(manifest["image"]["file_sha256"], img.file_sha256);
    assert_no_paths(
        &std::fs::read_to_string(report.directory.join("manifest.json")).unwrap(),
        &dir,
    );

    // The CSV round-trips to the exact matrix.
    let csv = std::fs::read_to_string(report.directory.join("cdch_matrix.csv")).unwrap();
    let row3: Vec<f64> = csv
        .lines()
        .nth(4)
        .unwrap()
        .split(',')
        .skip(2)
        .map(|s| s.parse().unwrap())
        .collect();
    assert_eq!(row3.as_slice(), a.result.cdf(3));
    // The NPY body is the exact little-endian matrix.
    let npy = std::fs::read(report.directory.join("cdch_matrix.npy")).unwrap();
    let hlen = u16::from_le_bytes([npy[8], npy[9]]) as usize;
    let body: Vec<f64> = npy[10 + hlen..]
        .as_chunks::<8>()
        .0
        .iter()
        .map(|c| f64::from_le_bytes(*c))
        .collect();
    assert_eq!(body.as_slice(), a.result.matrix().as_slice());
    // The PNG map decodes to rays x 256.
    let png = image::open(report.directory.join("cdch_map.png")).unwrap();
    assert_eq!((png.width(), png.height()), (72, 256));

    // File names can be omitted.
    let anon = export_single(
        &dir,
        &img,
        &prepared,
        &a,
        &ExportOptions {
            include_file_names: false,
        },
    )
    .unwrap();
    assert_ne!(
        anon.directory, report.directory,
        "each export gets its own folder"
    );
    assert!(read_manifest(&anon)["image"]["file_name"].is_null());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn pixel_difference_workflow_and_export() {
    let dir = temp_dir("diff");
    let a = test_card(80, 60, 0);
    let b = test_card(80, 60, 1);
    let cfg = DiffConfig {
        measure: Measure::Luminance601,
        tolerance: 10.0,
        bin_width: 4,
    };
    let cmp = compare_pixels(
        &a,
        &b,
        AlphaPolicy::Ignore,
        Alignment::RequireEqual,
        &cfg,
        None,
    )
    .unwrap();
    let s = &cmp.result.stats;
    assert!(
        s.positive > 0 && s.negative > 0,
        "the shifted disc creates both signs"
    );
    assert_eq!(s.positive + s.negative + s.unchanged, 80 * 60);
    assert!(cmp.alignment_note.is_none());

    let view = DiffPresentation {
        style: RenderStyle::Diverging,
        scale: MagnitudeScale::Fixed,
        tolerance_as_entered: "10 levels".into(),
    };
    let report = export_pixel_diff(&dir, &a, &b, &cmp, &view, &ExportOptions::default()).unwrap();
    verify_checksums(&report);
    let m = read_manifest(&report);
    assert_eq!(
        m["configuration"]["operand_order"],
        "D = I_A - I_B (A minus B)"
    );
    assert_eq!(m["statistics"]["positive_pixels"], s.positive);
    let csv = std::fs::read_to_string(report.directory.join("difference_histograms.csv")).unwrap();
    let rows: Vec<Vec<&str>> = csv
        .lines()
        .skip(1)
        .map(|l| l.split(',').collect())
        .collect();
    assert_eq!(rows.len(), 64, "256 / 4 bins");
    let pos_sum: u64 = rows.iter().map(|r| r[3].parse::<u64>().unwrap()).sum();
    assert_eq!(pos_sum, s.positive);
    assert_eq!(
        rows.last().unwrap()[8].parse::<f64>().unwrap(),
        1.0,
        "cumulative positive ends at 1"
    );
    let npy = std::fs::read(report.directory.join("signed_difference.npy")).unwrap();
    assert!(std::str::from_utf8(&npy[10..80])
        .unwrap()
        .contains("'shape': (60, 80)"));
    assert_no_paths(
        &std::fs::read_to_string(report.directory.join("manifest.json")).unwrap(),
        &dir,
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn size_mismatch_requires_an_explicit_choice() {
    let a = test_card(80, 60, 0);
    let b = test_card(40, 30, 0);
    let cfg = DiffConfig::default();
    let err = compare_pixels(
        &a,
        &b,
        AlphaPolicy::Ignore,
        Alignment::RequireEqual,
        &cfg,
        None,
    )
    .unwrap_err();
    assert_eq!(
        err,
        PixelDiffError::SizeMismatch {
            a: (80, 60),
            b: (40, 30)
        }
    );
    assert!(err.to_string().contains("choose an alignment"));
    let r = compare_pixels(
        &a,
        &b,
        AlphaPolicy::Ignore,
        Alignment::ResizeBToA,
        &cfg,
        None,
    )
    .unwrap();
    assert_eq!((r.result.width, r.result.height), (80, 60));
    assert!(r
        .alignment_note
        .unwrap()
        .contains("B was resized from 40 × 30 to 80 × 60"));
    let r = compare_pixels(
        &a,
        &b,
        AlphaPolicy::Ignore,
        Alignment::ResizeAToB,
        &cfg,
        None,
    )
    .unwrap();
    assert_eq!((r.result.width, r.result.height), (40, 30));
    let r = compare_pixels(
        &a,
        &b,
        AlphaPolicy::Ignore,
        Alignment::CropToCommon,
        &cfg,
        None,
    )
    .unwrap();
    assert_eq!((r.result.width, r.result.height), (40, 30));
    // Crop compares A's top-left region with B unchanged.
    assert!(r
        .alignment_note
        .unwrap()
        .contains("common top-left region of 40 × 30"));
}

#[test]
fn cdch_comparison_workflow_and_export() {
    let dir = temp_dir("compare");
    let analyzer = Analyzer::new();
    let (a, b) = (test_card(90, 70, 0), test_card(90, 70, 2));
    let pa = prepare(&a, AlphaPolicy::Ignore, Preprocess::Original);
    let pb = prepare(&b, AlphaPolicy::Ignore, Preprocess::Original);
    let sa = analyze_single(&analyzer, &pa, CenterMode::Archived, 2).unwrap();
    let sb = analyze_single(&analyzer, &pb, CenterMode::Archived, 2).unwrap();

    // Identical inputs: Delta is exactly zero everywhere.
    let same = compare_cdch(sa.clone(), sa.clone()).unwrap();
    assert!(same.delta.iter().all(|&d| d == 0.0));
    assert_eq!(
        (
            same.metrics.mae,
            same.metrics.max_abs,
            same.metrics.nonzero_fraction
        ),
        (0.0, 0.0, 0.0)
    );

    let cmp = compare_cdch(sa.clone(), sb.clone()).unwrap();
    assert_eq!(cmp.delta.len(), 180 * 256);
    // Operand order B - A, checked cell by cell.
    for (k, d) in cmp.delta.iter().enumerate() {
        assert_eq!(
            *d,
            sb.result.matrix().as_slice()[k] - sa.result.matrix().as_slice()[k]
        );
    }
    let m = &cmp.metrics;
    assert!(m.mae > 0.0 && m.max_abs <= 1.0 && m.rmse >= m.mae);
    assert!((m.positive_fraction + m.negative_fraction - m.nonzero_fraction).abs() < 1e-12);
    assert_eq!(m.samples, 180 * 256);
    assert_eq!(cmp.delta_histogram.iter().sum::<u64>(), m.samples);
    // Mean |Delta| by angle averages back to the MAE.
    let mean_of_means = cmp.mean_abs_by_angle.iter().sum::<f64>() / 180.0;
    assert!((mean_of_means - m.mae).abs() < 1e-12);

    // Different angle steps cannot be compared.
    let other = analyze_single(&analyzer, &pb, CenterMode::Archived, 3).unwrap();
    assert!(compare_cdch(sa, other).is_err());

    let report =
        export_cdch_comparison(&dir, &a, &b, &pa, &pb, &cmp, &ExportOptions::default()).unwrap();
    verify_checksums(&report);
    let manifest = read_manifest(&report);
    assert!(manifest["configuration"]["operand_order"]
        .as_str()
        .unwrap()
        .starts_with("Delta = F_B - F_A"));
    assert_eq!(manifest["metrics"]["rays"], 180);
    let csv = std::fs::read_to_string(report.directory.join("cdch_delta_signed.csv")).unwrap();
    let header: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
    assert_eq!(
        (header[0], header[1], header[256]),
        ("angle_deg", "intensity_0", "intensity_255")
    );
    assert!(
        csv.lines().nth(2).unwrap().starts_with("2,"),
        "second ray is 2 degrees"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn settings_round_trip_and_recovery() {
    let dir = temp_dir("settings");
    // Missing file: defaults, no warning.
    let (s, warn) = settings::load(&dir);
    assert_eq!(s, Settings::default());
    assert!(warn.is_none());
    // Round trip.
    let custom = Settings {
        theme: Theme::Dark,
        ui_scale: 1.5,
        presentation_mode: true,
        diff_tolerance: 25.0,
        ..Settings::default()
    };
    settings::save(&dir, &custom).unwrap();
    assert_eq!(settings::load(&dir), (custom.clone(), None));
    // Out-of-range values are sanitized.
    std::fs::write(
        dir.join("settings.json"),
        r#"{"ui_scale": 9.0, "single_angle_step": 0, "diff_bin_width": 999, "last_screen": 7}"#,
    )
    .unwrap();
    let (s, warn) = settings::load(&dir);
    assert!(warn.is_none());
    assert_eq!(
        (
            s.ui_scale,
            s.single_angle_step,
            s.diff_bin_width,
            s.last_screen
        ),
        (1.0, 1, 256, 3)
    );
    // Corrupt file: defaults, a warning, and the damaged file is preserved.
    std::fs::write(dir.join("settings.json"), "{ not json").unwrap();
    let (s, warn) = settings::load(&dir);
    assert_eq!(s, Settings::default());
    assert!(warn.unwrap().contains("damaged"));
    assert!(dir.join("settings.json.corrupt").exists());
    std::fs::remove_dir_all(&dir).ok();
}
