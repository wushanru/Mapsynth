// SPDX-License-Identifier: MPL-2.0
//! Tests for `mapsynth::distill` and the `mapsynth distill` command.
use mapsynth::distill::batch::{Job, jobs};
use mapsynth::distill::demo::SURFACES;
use mapsynth::distill::read::{RawSize, heights, normals, roughness};
use mapsynth::distill::{Grid, LICENSES, Profile, license, measure};
use mapsynth::field::Field;
use mapsynth::holo::{MicroStats, hash3, unit_f32};
use mapsynth::material::Material;
use mapsynth::micro_stats::{analyze_material, from_mstat};
use std::f64::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// An empty folder of its own for a test.
fn folder(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("distill").join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Run `mapsynth distill` in a folder: exit code, standard output, standard error.
fn distill(dir: &Path, args: &str) -> (i32, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mapsynth"));
    let out = command.arg("distill").args(args.split(' ')).current_dir(dir).output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (out.status.code().unwrap(), text(out.stdout), text(out.stderr))
}

/// Run it where it must work, and hand back what it prints.
fn distill_ok(dir: &Path, args: &str) -> String {
    let (code, out, err) = distill(dir, args);
    assert_eq!(code, 0, "{args}: {err}");
    out
}

fn grid(n: usize, f: impl Fn(usize, usize) -> f64) -> Grid<f64> {
    Grid { w: n, h: n, d: (0..n * n).map(|i| f(i % n, i / n)).collect() }
}

fn height_only(name: &str, size_m: f64, height: &Grid<f64>) -> Profile {
    measure(name, size_m, Some(height), None, None).unwrap()
}

/// A height map without what is said about it.
fn scalar(path: &Path, size: RawSize) -> Result<Grid<f64>, String> {
    heights(path, size).map(|(map, _)| map)
}

/// A PGM or PPM file whose largest value is `top`.
fn netpbm(
    magic: &str,
    w: usize,
    h: usize,
    top: u16,
    body: impl IntoIterator<Item = u8>,
) -> Vec<u8> {
    let mut file = format!("{magic}\n# a test\n{w} {h}\n{top}\n").into_bytes();
    file.extend(body);
    file
}

/// An 8-bit PPM of colours from 0 to 1.
fn ppm(n: usize, colour: impl Fn(usize, usize) -> [f64; 3]) -> Vec<u8> {
    let texels = (0..n * n).flat_map(|i| colour(i % n, i / n)).map(|c| (c * 255.0).round() as u8);
    netpbm("P6", n, n, 255, texels)
}

/// The unit normal of slopes along x and y, as a colour.
fn normal(sx: f64, sy: f64) -> [f64; 3] {
    let l = (sx * sx + sy * sy + 1.0).sqrt();
    [-sx / l, -sy / l, 1.0 / l].map(|c| c * 0.5 + 0.5)
}

fn to_srgb(c: f64) -> f64 {
    if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// The same text, but for the last of six decimals: maths libraries round it differently.
fn assert_same(got: &str, want: &str) {
    let number = |word: &str| word.trim_end_matches(',').parse::<f64>();
    let near = |(g, w): (&str, &str)| match (number(g), number(w)) {
        (Ok(g), Ok(w)) => (g - w).abs() < 1.5e-6,
        _ => g == w,
    };
    for (g, w) in got.lines().zip(want.lines()) {
        let same = g.split(' ').count() == w.split(' ').count();
        assert!(same && g.split(' ').zip(w.split(' ')).all(near), "got  {g}\nwant {w}");
    }
    assert_eq!(got.lines().count(), want.lines().count());
}

/// The files in `tests/distill` were written out of the same maps by the Python this was ported
/// from (`scripts/distill_datasets.py`, last there in commit 8b407c5), once the faults that show in
/// them were put right there too. Only the note that roughness was guessed and the end of the sRGB
/// warning are new. The maps are made-up noise: no data set stands behind the licenses that these
/// files name.
#[test]
fn profiles_match_those_of_the_python_tool() {
    let dir = folder("golden");
    let texels = |w, h, seed| (0..w * h).map(move |i| hash3(i % w, i / w, seed));
    let height = texels(23, 16, 7).flat_map(|v| ((v >> 16) as u16).to_be_bytes());
    fs::write(dir.join("height.pgm"), netpbm("P5", 23, 16, 65535, height)).unwrap();
    let rough = texels(9, 5, 8).map(|v| (v >> 24) as u8);
    fs::write(dir.join("rough.pgm"), netpbm("P5", 9, 5, 255, rough)).unwrap();
    // Nearly level once taken out of sRGB, with a wall here and there.
    let normal = (0..64 * 60).flat_map(|i| {
        let [r, g, b] = [9, 10, 11].map(|seed| hash3(i % 64, i / 64, seed));
        let level = [168 + 2 * (r % 21), 169 + 2 * (g % 20), 255 - b % 8].map(|v| v as u8);
        if b % 29 == 0 { [60, 200, 100] } else { level }
    });
    fs::write(dir.join("normal.ppm"), netpbm("P6", 64, 60, 255, normal)).unwrap();

    let noise = "--height height.pgm --rough rough.pgm --name=Noise~23x16 --size-m 0.2 \
                 --height-scale-m 0.01 --max-dim 16 --license CC0 --source=a\ttest";
    assert_same(&distill_ok(&dir, noise), include_str!("distill/noise.mstat"));
    let leaning = "--normal normal.ppm --name leaning --size-m 0.5 --max-dim 16 \
                   --license Academic-NonCommercial-Warn";
    let (_, out, err) = distill(&dir, leaning);
    assert_same(&out, include_str!("distill/leaning.mstat"));
    assert!(err.contains("do NOT copy, commit, or ship raw scan images"), "{err}");
    let level = "--normal normal.ppm --name level --size-m 0.5 --linearize-normal --license CC0";
    assert_same(&distill_ok(&dir, level), include_str!("distill/level.mstat"));

    // The first two again, as a batch.
    let manifest = r#"[
        { "name": "Noise 23x16", "height": "height.pgm", "rough": "rough.pgm", "size_m": 0.2,
          "height_scale_m": 0.01, "source": "a test" },
        { "name": "leaning", "normal": "normal.ppm", "size_m": 0.5, "source": "",
          "license": "Academic-NonCommercial-Warn" }
    ]"#;
    fs::write(dir.join("two.json"), manifest).unwrap();
    let batch = "--batch two.json --license CC0 --max-dim 16 --out out --format";
    let (_, table, err) = distill(&dir, &format!("{batch} md"));
    assert_same(&table, include_str!("distill/summary.md"));
    assert!(err.contains("likely_srgb") && err.contains("do NOT copy"), "{err}");
    let json = distill_ok(&dir, &format!("{batch} json"));
    assert_same(&json, include_str!("distill/summary.json"));
    let made = |name: &str| fs::read_to_string(dir.join("out").join(name)).unwrap();
    assert_same(&made("Noise_23x16.mstat"), include_str!("distill/noise.mstat"));
    assert_same(&made("leaning.mstat"), include_str!("distill/leaning.mstat"));
}

/// The crate measures its own tiles with `micro_stats`; a fit compares the two.
#[test]
fn agrees_with_micro_stats() {
    // 13 halves to 6, 3 and 1, and its last row and column must not be lost on the way.
    for n in [32, 13] {
        let noise = |seed| grid(n, |x, y| f64::from(unit_f32(hash3(x as i32, y as i32, seed))));
        let (height, rough) = (noise(3), noise(4));
        let field = |g: &Grid<f64>| Field { n, d: g.d.iter().map(|v| *v as f32).collect() };
        let material = Material {
            n,
            size_m: 1.3,
            albedo: vec![[0.5; 3]; n * n],
            height: field(&Grid { d: height.d.iter().map(|v| v * 0.05).collect(), ..height }),
            rough: field(&rough),
        };
        let height = grid(n, |x, y| f64::from(material.height.d[y * n + x]));
        let ours = measure("noise", 1.3, Some(&height), None, Some(&rough)).unwrap();
        let ours = from_mstat(&ours.to_mstat()).unwrap();
        let theirs = analyze_material(&material, 1.3, "noise");
        for (a, b) in numbers(&ours).into_iter().zip(numbers(&theirs)) {
            let near = (a - b).abs() <= 2e-4 * b.abs().max(1.0);
            assert!(near, "{n}: {a} and {b}\n{ours:?}\n{theirs:?}");
        }
    }
}

fn numbers(s: &MicroStats) -> Vec<f32> {
    let mut all = vec![s.size_m, s.slope_mean, s.slope_std, s.slope_skew, s.slope_kurtosis];
    all.extend([s.rough_mean, s.rough_std]);
    all.extend(s.azimuth_hist.iter().chain(&s.tilt_hist).chain(&s.relief_quantiles));
    all.extend(s.octave_slope_var);
    all.extend(s.minkowski.iter().flat_map(|m| [m.threshold, m.area, m.perimeter, m.euler]));
    all
}

#[test]
fn a_flat_surface_has_no_slope_and_no_direction() {
    let level = grid(32, |_, _| 0.1);
    let p = measure("flat", 0.1, Some(&level), None, Some(&level)).unwrap();
    // To the last digit: 1024 times 0.1 does not add up to 102.4 by itself.
    assert_eq!([p.rough_mean, p.rough_std], [0.1, 0.0]);
    assert_eq!([p.slope_mean, p.slope_std, p.slope_skew, p.slope_kurtosis], [0.0; 4]);
    assert_eq!(p.azimuth_hist, [1.0 / 16.0; 16]);
    assert_eq!(p.tilt_hist[0], 1.0);
    assert!(p.minkowski.iter().all(|m| [m.area, m.perimeter, m.euler] == [0.0; 3]));
    // Rounding errors are no relief.
    let nearly = height_only("flat", 0.1, &grid(32, |x, _| 0.1 + (x % 2) as f64 * 1e-13));
    assert_eq!((nearly.relief_quantiles, nearly.minkowski), (p.relief_quantiles, p.minkowski));
}

#[test]
fn pieces_count_up_and_holes_count_down() {
    let square = |from: usize, to: usize| {
        move |x: usize, y: usize| f64::from((from..to).contains(&x) && (from..to).contains(&y))
    };
    let island = height_only("island", 1.0, &grid(16, square(5, 10)));
    let hole = height_only("hole", 1.0, &grid(16, |x, y| 1.0 - square(6, 10)(x, y)));
    for (m, h) in island.minkowski.iter().zip(&hole.minkowski) {
        assert_eq!([m.euler, m.area, m.perimeter], [1.0, 25.0 / 256.0, 20.0 / 16.0]);
        assert_eq!([h.euler, h.area, h.perimeter], [-1.0, 240.0 / 256.0, 16.0 / 16.0]);
    }
    // At 2 x 2 the island still lies to one side. The hole fills a quarter of each half.
    assert!(island.octave_slope_var[3] > 0.0);
    assert_eq!(hole.octave_slope_var[3], 0.0);
}

#[test]
fn a_level_holds_what_lies_at_its_height() {
    // 0.15, 0.3, 0.5, 0.7 and 0.85 are among these heights.
    let stairs = Grid { w: 21, h: 1, d: (0..21).map(|i| f64::from(i) / 20.0).collect() };
    let p = height_only("stairs", 1.0, &stairs);
    assert_eq!(p.minkowski.map(|m| m.area * 21.0), [18.0, 15.0, 11.0, 7.0, 4.0]);
}

#[test]
fn sheer_steps_have_more_kurtosis_than_waves() {
    let [sine, crystal] = [SURFACES[0], SURFACES[1]].map(|s| {
        let (height, rough) = s.maps(96);
        measure(s.name, s.size_m, Some(&height), None, Some(&rough)).unwrap()
    });
    assert!(sine.slope_kurtosis < 3.0 && crystal.slope_kurtosis > 4.0);
}

#[test]
fn a_profile_says_where_it_came_from_and_reads_back() {
    let (height, rough) = SURFACES[2].maps(64);
    let mut p = measure("clay sample/01", 0.25, Some(&height), None, Some(&rough)).unwrap();
    p.source = "two\n  lines".into();
    p.license = "CC-BY-4.0".into();
    (p.slope_skew, p.rough_std) = (-1e-13, f64::NAN);
    let text = p.to_mstat();
    let head = "# source: two lines\n# license: CC-BY-4.0\nmstat 1\nname clay_sample_01\n\
                size_m 0.250000\n";
    assert!(text.starts_with(head) && !text.contains("-0.000000"), "{text}");
    let back = from_mstat(&text).unwrap();
    assert_eq!(back.name, "clay_sample_01");
    assert!((f64::from(back.slope_kurtosis) - p.slope_kurtosis).abs() < 1e-5);
    assert!(back.relief_quantiles.is_sorted());
}

#[test]
fn slopes_come_from_heights_and_directions_from_normals() {
    let height = grid(16, |x, y| f64::from(unit_f32(hash3(x as i32, y as i32, 5))) * 0.05);
    let level = Grid { w: 4, h: 4, d: vec![[0.0, 0.0, 1.0]; 16] };
    let (alone, both) =
        [None, Some(&level)].map(|n| measure("x", 1.0, Some(&height), n, None).unwrap()).into();
    let slopes = |p: &Profile| [p.slope_mean, p.slope_std, p.slope_skew, p.slope_kurtosis];
    assert!(slopes(&both) == slopes(&alone) && both.slope_mean > 0.1);
    assert!(both.tilt_hist[0] == 1.0 && alone.tilt_hist[0] < 1.0);
    // Without a roughness map, steeper is rougher, up to a slope of 1.
    let guess = |step: f64| {
        let stairs = height_only("x", 1.0, &grid(16, |x, _| (x % 4 / 2) as f64 * step));
        assert_eq!(stairs.notes, ["no roughness map: roughness guessed from the slopes"]);
        (stairs.slope_mean, stairs.rough_mean)
    };
    for (step, slope, rough) in [(0.0625, 0.5, 0.425), (0.125, 1.0, 0.7), (1.0, 8.0, 0.7)] {
        let (s, r) = guess(step);
        assert!((s - slope).abs() < 1e-12 && (r - rough).abs() < 1e-12, "{step}: {s} {r}");
    }
}

#[test]
fn what_is_not_a_number_does_not_spread() {
    let odd = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
    let mut height = grid(16, |x, _| 0.05 * (TAU * x as f64 / 16.0).sin());
    let whole = height_only("whole", 0.5, &height);
    let mut rough = grid(16, |_, _| 0.4);
    let mut normal = Grid { w: 16, h: 16, d: vec![[0.6, 0.0, 0.8]; 256] };
    for (i, v) in odd.into_iter().enumerate() {
        (height.d[3 + 19 * i], rough.d[5 + 16 * i], normal.d[40 * i][0]) = (v, v, v);
    }
    (rough.d[0], rough.d[1]) = (7.0, -7.0);
    let p = measure("dirty", 0.5, Some(&height), Some(&normal), Some(&rough)).unwrap();
    // Not in `to_mstat`, which writes 0 for them.
    let text = format!("{p:?}");
    assert!(!text.contains("NaN") && !text.contains("inf"), "{text}");
    assert!(p.relief_quantiles.is_sorted());
    // Heights and roughness are measured without them, in normals they count as straight up.
    assert!((p.slope_std - whole.slope_std).abs() < 1e-3, "{p:?}\n{whole:?}");
    // Roughness ends at 0 and 1.
    assert!((p.rough_mean - (0.4 * 251.0 + 1.0) / 253.0).abs() < 1e-12);
    assert_eq!(p.tilt_hist[0], 3.0 / 256.0);
    let gaps = |map| format!("3 of 256 texels of the {map} map are gaps, left out");
    assert_eq!(p.notes, [gaps("height"), gaps("roughness")]);
}

#[test]
fn sizes_that_make_no_sense_are_refused() {
    let g = grid(4, |x, _| x as f64);
    for size_m in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(measure("x", size_m, Some(&g), None, None).is_err());
    }
    assert!(measure("x", 1.0, None, None, Some(&g)).is_err());
    let short = Grid { h: 5, ..g.clone() };
    assert!(measure("x", 1.0, Some(&short), None, None).is_err());
    assert!(measure("x", 1.0, Some(&g), None, Some(&short)).is_err());
    let nothing = Grid { w: 0, h: 9, d: Vec::new() };
    assert!(measure("x", 1.0, None, Some(&nothing), None).is_err());
}

#[test]
fn only_open_licenses_pass() {
    assert!(LICENSES.iter().all(|l| license(l) == Ok(l)));
    assert_eq!(license(" CC0\n"), Ok("CC0"));
    for bad in ["", "cc0", "CC-BY-NC-4.0", "Proprietary-All-Rights-Reserved"] {
        assert!(license(bad).unwrap_err().contains("Unsupported or proprietary license tag"));
    }
    let dir = folder("license");
    fs::write(dir.join("h.pgm"), netpbm("P5", 2, 2, 255, [0, 9, 9, 0])).unwrap();
    let (code, out, err) = distill(&dir, "--height h.pgm --license Proprietary-Foo --out o");
    assert_eq!((code, out.as_str(), dir.join("o").exists()), (2, "", false));
    assert!(err.contains("Unsupported or proprietary license tag 'Proprietary-Foo'"), "{err}");
}

/// Six texels, 0 to 1 in steps of a fifth, in every format. Files named `dark` hold 0 to 255 in 16
/// or 32 bits, where 255 is not white but 1/257 of it, and those named `sunk` hold 0 to -255.
#[test]
fn every_format_reads_the_same() {
    let dir = folder("formats");
    let bytes = [0u8, 51, 102, 153, 204, 255];
    let words = bytes.map(|b| u16::from(b) * 257);
    let floats = [0.0f32, 0.2, 0.4, 0.6, 0.8, 1.0];
    let grey = |b: u8| [b; 3];
    let upside_down = |scale: f32| [3, 4, 5, 0, 1, 2].map(|i: usize| floats[i] * scale);
    let mut files: Vec<(&str, Vec<u8>)> = vec![
        ("text.PGM", b"P2 #\n3 2 # size\n5\n0 1 2\n3 4 5 ".to_vec()),
        ("bytes.pnm", netpbm("P5", 3, 2, 255, bytes)),
        ("words.pgm", netpbm("P5", 3, 2, 65535, words.iter().flat_map(|w| w.to_be_bytes()))),
        ("ten.pgm", netpbm("P5", 3, 2, 1000, (0..6).flat_map(|i| (i * 200u16).to_be_bytes()))),
        ("grey.ppm", netpbm("P6", 3, 2, 255, bytes.into_iter().flat_map(grey))),
        (
            "little.pfm",
            [b"Pf\n3 2\n-1.0\n".to_vec(), upside_down(1.0).map(f32::to_le_bytes).concat()].concat(),
        ),
        (
            "big.pfm",
            [b"Pf\n3 2\n2.0\n".to_vec(), upside_down(0.5).map(f32::to_be_bytes).concat()].concat(),
        ),
        ("plain.raw", floats.map(f32::to_le_bytes).concat()),
        ("table.csv", "\u{feff}# a table\r\n0,0.2,\"0.4\"\r\n\r\n 0.6 ,8e-1,1,,# end\r\n".into()),
    ];
    let png = |img: image::DynamicImage, format| {
        let mut file = std::io::Cursor::new(Vec::new());
        img.write_to(&mut file, format).unwrap();
        file.into_inner()
    };
    let l8 = image::GrayImage::from_raw(3, 2, bytes.to_vec()).unwrap();
    let l16 = image::ImageBuffer::from_raw(3, 2, words.to_vec()).unwrap();
    let rgb = image::RgbImage::from_raw(3, 2, bytes.into_iter().flat_map(grey).collect()).unwrap();
    files.push(("8.png", png(l8.into(), image::ImageFormat::Png)));
    files.push(("16.png", png(image::DynamicImage::ImageLuma16(l16), image::ImageFormat::Png)));
    let l16 = image::ImageBuffer::from_raw(3, 2, bytes.map(u16::from).to_vec()).unwrap();
    files.push(("dark.png", png(image::DynamicImage::ImageLuma16(l16), image::ImageFormat::Png)));
    files.push(("rgb.PNG", png(rgb.clone().into(), image::ImageFormat::Png)));
    #[cfg(feature = "scans")]
    {
        use tiff::encoder::{Compression, TiffEncoder, TiffValue, colortype::*};
        use tiff::tags::{ExtraSamples::AssociatedAlpha, Predictor};
        fn tiff<C: ColorType>(texels: &[C::Inner]) -> Vec<u8>
        where
            [C::Inner]: TiffValue,
        {
            let mut file = std::io::Cursor::new(Vec::new());
            TiffEncoder::new(&mut file).unwrap().write_image::<C>(3, 2, texels).unwrap();
            file.into_inner()
        }
        files.push(("f32.tif", tiff::<Gray32Float>(&floats)));
        files.push(("u8.tif", tiff::<Gray8>(&bytes)));
        files.push(("u16.tif", tiff::<Gray16>(&words)));
        files.push(("u32.tif", tiff::<Gray32>(&words.map(u32::from))));
        files.push(("i32.tif", tiff::<GrayI32>(&words.map(i32::from))));
        files.push(("dark_u16.tif", tiff::<Gray16>(&bytes.map(u16::from))));
        files.push(("dark_u32.tif", tiff::<Gray32>(&bytes.map(u32::from))));
        files.push(("sunk_i16.tiff", tiff::<GrayI16>(&bytes.map(|b| -i16::from(b)))));
        files.push(("sunk_i32.tif", tiff::<GrayI32>(&bytes.map(|b| -i32::from(b)))));
        fs::write(dir.join("beyond.tif"), tiff::<GrayI32>(&[0, 0, 0, 0, 0, -65536])).unwrap();
        let err = scalar(&dir.join("beyond.tif"), (None, None)).unwrap_err();
        assert!(err.contains("beyond.tif: -65536 does not fit in 16 bits"), "{err}");
        files.push(("rgb8.tif", tiff::<RGB8>(&bytes.map(grey).concat())));
        files.push(("rgba8.tif", tiff::<RGBA8>(&bytes.map(|b| [b, b, b, 9]).concat())));
        let deep = |b: u8| u16::from(b) << 8 | 0x5a;
        files.push(("rgb16.tif", tiff::<RGB16>(&bytes.map(|b| [deep(b); 3]).concat())));
        let clear = bytes.map(|b| [deep(b), deep(b), deep(b), 9]).concat();
        files.push(("rgba16.tif", tiff::<RGBA16>(&clear)));
        // Multiplied by an alpha of a third.
        fn faded<C: ColorType>(texels: &[C::Inner]) -> Vec<u8>
        where
            [C::Inner]: TiffValue,
        {
            let mut file = std::io::Cursor::new(Vec::new());
            let mut tiff = TiffEncoder::new(&mut file).unwrap();
            let mut image = tiff.new_image::<C>(3, 2).unwrap();
            image.extra_samples(&[AssociatedAlpha]).unwrap();
            image.write_data(texels).unwrap();
            file.into_inner()
        }
        let third = bytes.map(|b| [b / 3, b / 3, b / 3, 85]).concat();
        files.push(("faded8.tif", faded::<RGB8>(&third)));
        let third: Vec<u16> = third.into_iter().map(deep).collect();
        files.push(("faded16.tif", faded::<RGB16>(&third)));
        let mut big = std::io::Cursor::new(Vec::new());
        TiffEncoder::new_big(&mut big).unwrap().write_image::<Gray8>(3, 2, &bytes).unwrap();
        files.push(("big.tif", big.into_inner()));
        let mut small = std::io::Cursor::new(Vec::new());
        let tiff = TiffEncoder::new(&mut small).unwrap().with_compression(Compression::Lzw);
        let mut tiff = tiff.with_predictor(Predictor::Horizontal);
        tiff.write_image::<RGB8>(3, 2, &bytes.map(grey).concat()).unwrap();
        files.push(("small.tif", small.into_inner()));
        files.push(("x.bmp", png(rgb.clone().into(), image::ImageFormat::Bmp)));
        files.push(("x.webp", png(rgb.into(), image::ImageFormat::WebP)));
    }
    for (name, file) in files {
        fs::write(dir.join(name), file).unwrap();
        let g = scalar(&dir.join(name), (Some(3), Some(2))).unwrap();
        assert_eq!((g.w, g.h), (3, 2), "{name}");
        let times = match &name[..4] {
            "dark" => 257.0,
            "sunk" => -257.0,
            _ => 1.0,
        };
        let same = g.d.iter().zip(floats).all(|(a, b)| (a * times - f64::from(b)).abs() < 1e-7);
        assert!(same, "{name}: {g:?}");
    }
}

#[test]
fn colours_become_grey_by_their_brightness() {
    let dir = folder("grey");
    let colours = [255, 0, 0, 0, 255, 0, 0, 0, 255];
    fs::write(dir.join("c.ppm"), netpbm("P6", 3, 1, 255, colours)).unwrap();
    image::RgbImage::from_raw(3, 1, colours.to_vec()).unwrap().save(dir.join("c.png")).unwrap();
    let grey = |name: &str| scalar(&dir.join(name), (None, None)).unwrap().d;
    assert_eq!(grey("c.ppm"), [0.2126, 0.7152, 0.0722]);
    // Colours are more than a tenth of white between two channels. Roughness has none.
    for (blue, coloured) in [(125, false), (126, true)] {
        let texel = [100, 110, blue];
        fs::write(dir.join("tint.ppm"), netpbm("P6", 1, 1, 255, texel)).unwrap();
        image::RgbImage::from_pixel(1, 1, image::Rgb(texel)).save(dir.join("tint.png")).unwrap();
        for name in ["tint.ppm", "tint.png"] {
            let (_, warning) = heights(&dir.join(name), (None, None)).unwrap();
            let said = format!("height_map_in_colours ({name}): brightness is taken for height");
            assert_eq!(warning, coloured.then_some(said));
            let refused = roughness(&dir.join(name), (None, None)).err();
            assert_eq!(refused.is_some(), coloured, "{refused:?}");
            assert!(refused.is_none_or(|err| err.contains("in _arm the green one")));
        }
    }
    // It is said where it is seen, and in the profile.
    let (_, out, err) = distill(&dir, "--height tint.png --license CC0");
    let said = "height_map_in_colours (tint.png): brightness is taken for height\n";
    assert_eq!(err, format!("WARNING: sample: {said}"));
    assert!(out.contains(&format!("\n# warning: {said}")), "{out}");
    // All texels count together, but for gaps.
    let coloured = |name: &str, file: Vec<u8>| {
        fs::write(dir.join(name), file).unwrap();
        heights(&dir.join(name), (None, None)).unwrap().1.is_some()
    };
    for (blue, want) in [(150, false), (153, true)] {
        let two = netpbm("P6", 2, 1, 255, [100, 110, blue, 90, 90, 90]);
        assert_eq!(coloured("two.ppm", two), want, "{blue}");
    }
    // In a PFM the largest number stands for white: heights are in metres.
    for ([r, g, b], want) in [
        ([0.5, 0.5, 0.55], false),
        ([0.5, 0.5, 0.56], true),
        ([0.06, 0.0, 0.0], true),
        ([-120.0, -121.0, -119.0], false),
    ] {
        let two = [r, g, b, f32::NAN, 9.0, 9.0].map(f32::to_le_bytes).concat();
        let two = [b"PF 2 1 -1\n".to_vec(), two].concat();
        assert_eq!(coloured("two.pfm", two), want, "{r} {g} {b}");
    }
    // Roughness is not, and one wrong number changes nothing.
    for (two, refused) in
        [([1.0, 0.5, 0.0, 20.0, 20.0, 20.0], true), ([0.2, 0.2, 0.17, 0.2, 0.2, 0.17], false)]
    {
        let two = [b"PF 2 1 -1\n".to_vec(), two.map(f32::to_le_bytes).concat()].concat();
        assert_eq!(coloured("rough.pfm", two), !refused);
        let err = roughness(&dir.join("rough.pfm"), (None, None)).err().unwrap_or_default();
        assert_eq!(err.contains("in _arm the green one"), refused, "{err}");
    }
    let vectors = |name: &str| normals(&dir.join(name), (None, None), false).unwrap().map;
    assert_eq!(vectors("c.png"), vectors("c.ppm"));
    // As Pillow does it: Rec. 601, in whole steps.
    assert_eq!(grey("c.png"), [76.0 / 255.0, 150.0 / 255.0, 29.0 / 255.0]);
    // Of 16 bits a colour keeps the upper 8, not the nearest 8. Grey keeps all of them, and stays
    // grey if it has alpha.
    fn one<P: image::Pixel>(texel: &[P::Subpixel]) -> image::ImageBuffer<P, Vec<P::Subpixel>> {
        image::ImageBuffer::from_raw(1, 1, texel.to_vec()).unwrap()
    }
    use image::DynamicImage::*;
    let file = dir.join("one.png");
    for (picture, want, colour) in [
        (ImageRgb16(one(&[0x10ff; 3])), 16.0 / 255.0, true),
        (ImageRgba16(one(&[0x10ff; 4])), 16.0 / 255.0, true),
        (ImageLumaA16(one(&[0x10ff, 9])), f64::from(0x10ff) / 65535.0, false),
        (ImageLumaA8(one(&[16, 9])), 16.0 / 255.0, false),
    ] {
        picture.save(&file).unwrap();
        assert_eq!(scalar(&file, (None, None)).unwrap().d, [want], "{picture:?}");
        assert_eq!(normals(&file, (None, None), false).is_ok(), colour, "{picture:?}");
    }
}

#[test]
fn a_jpeg_cut_short_is_not_taken_for_whole() {
    let file = folder("jpeg").join("h.jpg");
    image::GrayImage::from_pixel(8, 8, image::Luma([128])).save(&file).unwrap();
    let mut jpeg = fs::read(&file).unwrap();
    // A thumbnail in the header has its own scan (0xda) and end marker (0xd9).
    jpeg.splice(2..2, [0xff, 0xe1, 0, 6, 0xff, 0xda, 0xff, 0xd9]);
    fs::write(&file, &jpeg).unwrap();
    let g = scalar(&file, (None, None)).unwrap();
    assert!(g.d.len() == 64 && g.d.iter().all(|v| (v * 255.0 - 128.0).abs() < 1.5), "{g:?}");
    // Phones put more pictures after the end.
    fs::write(&file, [&jpeg[..], b"more"].concat()).unwrap();
    assert_eq!(scalar(&file, (None, None)).unwrap(), g);
    fs::write(&file, &jpeg[..jpeg.len() - 2]).unwrap();
    let err = scalar(&file, (None, None)).unwrap_err();
    assert!(err.contains("the file ends before its last texel"), "{err}");

    #[cfg(feature = "scans")]
    {
        use tiff::tags::Tag::*;
        // The same one in a TIFF, after all the rest.
        let len = jpeg.len() as u32;
        let head = |at: usize| {
            let size: Tags = &[(ImageWidth, &[8]), (ImageLength, &[8]), (Compression, &[7])];
            let grey: Tags = &[(PhotometricInterpretation, &[1]), (SamplesPerPixel, &[1])];
            let strip: Tags = &[(StripOffsets, &[at as u32]), (StripByteCounts, &[len])];
            tiff_with(&[size, grey, &[(BitsPerSample, &[8])], strip])
        };
        let tiff = [head(head(0).len()), jpeg.clone()].concat();
        fs::write(&file, &tiff).unwrap();
        assert_eq!(scalar(&file, (None, None)).unwrap(), g);
        fs::write(&file, &tiff[..tiff.len() - 1]).unwrap();
        let err = scalar(&file, (None, None)).unwrap_err();
        assert!(err.contains("the file ends before its last texel"), "{err}");
    }
}

/// Tags of a TIFF and their values.
#[cfg(feature = "scans")]
type Tags<'a> = &'a [(tiff::tags::Tag, &'a [u32])];

/// A TIFF of 2 x 1 texels: 8-bit RGB, not compressed, but for these tags.
#[cfg(feature = "scans")]
fn tiff_with(tags: &[Tags]) -> Vec<u8> {
    use tiff::tags::Tag::*;
    let size: Tags = &[(ImageWidth, &[2]), (ImageLength, &[1]), (Compression, &[1])];
    let rgb: Tags =
        &[(BitsPerSample, &[8; 3]), (PhotometricInterpretation, &[2]), (SamplesPerPixel, &[3])];
    let tags = [&[size, rgb], tags].concat().concat().into_iter().map(|(t, v)| (t.to_u16(), v));
    let tags = std::collections::BTreeMap::from_iter(tags);
    // The texels start at byte 8. Lists of values follow the tags.
    let mut file = b"II*\0\x10\0\0\0\xff\x80\x80\xff\x80\x80\0\0".to_vec();
    file.extend((tags.len() as u16).to_le_bytes());
    let (lists, mut tail) = (file.len() + 12 * tags.len() + 4, Vec::new());
    for (tag, values) in tags {
        file.extend(tag.to_le_bytes());
        // 16 bits, or 32 for lists.
        file.extend([if values.len() == 1 { 3 } else { 4 }, 0]);
        file.extend((values.len() as u32).to_le_bytes());
        let bytes = values.iter().flat_map(|v| v.to_le_bytes());
        if values.len() == 1 {
            file.extend(bytes);
        } else {
            file.extend(((lists + tail.len()) as u32).to_le_bytes());
            tail.extend(bytes);
        }
    }
    file.extend([0; 4]);
    file.extend(tail);
    file
}

#[cfg(feature = "scans")]
#[test]
fn tiffs_are_read_as_they_are_meant_or_not_at_all() {
    use tiff::tags::Tag::*;
    let file = folder("tiff").join("n.tif");
    let read = |tags: &[Tags]| {
        fs::write(&file, tiff_with(tags)).unwrap();
        normals(&file, (None, None), false).map(|n| n.map.d)
    };
    // The texels in one strip or tile, or in one for each channel.
    let strip: Tags = &[(StripOffsets, &[8]), (StripByteCounts, &[8])];
    let tile: Tags =
        &[(TileWidth, &[16]), (TileLength, &[16]), (TileOffsets, &[8]), (TileByteCounts, &[1024])];
    let apart: Tags = &[(PlanarConfiguration, &[2])];
    let strips: Tags = &[(StripOffsets, &[8, 10, 12]), (StripByteCounts, &[2; 3])];
    let tiles: Tags = &[(TileWidth, &[16]), (TileOffsets, &[8; 3]), (TileByteCounts, &[256; 3])];
    // One channel more, which can be anything (0), or alpha the others are multiplied by (1) or
    // not (2).
    let rgba: Tags = &[(BitsPerSample, &[8; 4]), (SamplesPerPixel, &[4]), (ExtraSamples, &[0])];
    let four: Tags = &[(StripOffsets, &[8, 10, 12, 14]), (StripByteCounts, &[2; 4])];
    let four_tiles: Tags = &[(TileOffsets, &[8; 4]), (TileByteCounts, &[256; 4])];
    let black: Tags = &[(PhotometricInterpretation, &[1]), (SamplesPerPixel, &[2])];
    let grey: Tags = &[(BitsPerSample, &[8; 2]), (ExtraSamples, &[2])];
    let white: Tags =
        &[(BitsPerSample, &[32]), (PhotometricInterpretation, &[0]), (SamplesPerPixel, &[1])];
    let ink: Tags =
        &[(BitsPerSample, &[8; 4]), (PhotometricInterpretation, &[5]), (SamplesPerPixel, &[4])];
    let large: Tags = &[(ImageWidth, &[20_000]), (ImageLength, &[20_000])];

    let n = read(&[strips, apart]).unwrap();
    assert!(n.len() == 2 && n[0][0] > 0.99 && n[1][1] > 0.99, "{n:?}");
    let n = read(&[strip, &[(FillOrder, &[1]), (Orientation, &[1]), (Predictor, &[1])]]).unwrap();
    assert!(n[0][0] > 0.99 && n[1][0] > 0.99, "{n:?}");
    let row: Tags = &[(TileLength, &[1])];
    let sound: [&[Tags]; 3] =
        [&[strip, rgba], &[tiles, apart, row], &[tiles, apart, row, rgba, four_tiles]];
    assert!(sound.iter().all(|tags| read(tags).is_ok_and(|n| n[0][0] > 0.5)));

    let odd: [(&str, &[Tags]); 16] = [
        ("CMYK(8) TIFF cannot be read", &[strip, ink]),
        ("ends before", &[tile, &[(Compression, &[7])]]),
        ("with a predictor", &[strip, &[(Compression, &[7]), (Predictor, &[2])]]),
        ("with a predictor", &[strip, &[(Predictor, &[2])]]),
        ("with a predictor", &[strip, &[(Compression, &[32773]), (Predictor, &[2])]]),
        ("bits of each byte in reverse", &[strip, &[(FillOrder, &[2])]]),
        ("extra channels", &[strip, rgba, &[(Compression, &[5]), (Predictor, &[2])]]),
        ("extra channels", &[tile, rgba]),
        ("tiles of one channel", &[tiles, apart, &[(TileLength, &[16])]]),
        ("grey multiplied by alpha", &[strip, black, grey, &[(ExtraSamples, &[1])]]),
        ("white as zero", &[strip, white, &[(SampleFormat, &[3])]]),
        ("too large", &[strip, large]),
        ("too large", &[strips, apart, large]),
        ("does not fit in 16 bits", &[strip, white]),
        // These can be read, but are grey: 8 and 16 bits with alpha.
        ("3 channels", &[strip, black, grey]),
        ("3 channels", &[strip, black, grey, &[(BitsPerSample, &[16; 2])]]),
    ];
    for (why, tags) in odd {
        let err = read(tags).unwrap_err();
        assert!(err.contains(why), "{why}: {err}");
    }
    for turn in 2..=8 {
        let err = read(&[strip, &[(Orientation, &[turn])]]).unwrap_err();
        assert!(err.contains("mirrored or turned"), "{turn}: {err}");
    }

    // Multiplied by an alpha of 0 all is black, and nothing gets brighter than white.
    for (alpha, x) in [(14, -0.5f64.sqrt()), (12, (1.0f64 / 3.0).sqrt())] {
        let faded = &[(StripOffsets, &[8, 10, 12, alpha][..]), (ExtraSamples, &[1])];
        let n = read(&[four, apart, rgba, faded]).unwrap();
        assert!(n.iter().all(|n| (n[0] - x).abs() < 1e-6 && (n[1] - x).abs() < 1e-6), "{n:?}");
    }
}

#[test]
fn damaged_files_are_named_and_do_not_panic() {
    let dir = folder("damaged");
    let endless = "P5 99999999999 99999999999 255 ".as_bytes();
    let files: [(&str, &[u8], &str); 18] = [
        ("empty.pgm", b"", "header"),
        ("magic.pgm", b"P9 1 1 1 0", "not a PGM"),
        ("size.pgm", b"P5 0 4 255 0000", "header"),
        ("top.pgm", b"P5 1 1 70000 00", "header"),
        ("cut.pgm", b"P5 2 2 255 000", "ends before"),
        ("cut.ppm", b"P3 1 1 255 1 2", "ends before"),
        ("word.pgm", b"P2 1 1 255 x", "'x' is not a whole number"),
        ("endless.pgm", endless, "ends before"),
        ("scale.pfm", b"Pf 1 1 0 0000", "header"),
        ("cut.f32", b"0000", "2x2x1 float32 take 16 bytes, this has 4: "),
        ("double.raw", &[0; 32], "2x2x1 float32 take 16 bytes, this has 32: "),
        ("ragged.csv", b"1,2\n3", "row 2 spans 1 cells"),
        ("long.csv", &[b'x'; 41], "'xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx' is not a number"),
        ("words.csv", b"one,two", "'one' is not a number"),
        ("commas.csv", b"\"0,5\",\"0,6\"", "'\"0' is not a number"),
        ("none.csv", b"# nothing\n,,", "no numbers"),
        ("not.png", b"hello", "could not be determined"),
        ("cut.png", b"\x89PNG\r\n\x1a\n", ""),
    ];
    for (name, bytes, why) in files {
        fs::write(dir.join(name), bytes).unwrap();
        let err = scalar(&dir.join(name), (Some(2), Some(2))).unwrap_err();
        assert!(err.contains(name) && err.contains(why), "{name}: {err}");
    }
    let raw = scalar(&dir.join("cut.f32"), (Some(2), None)).unwrap_err();
    assert!(raw.contains("--height-px"), "{raw}");
    let most = Some(i64::MAX);
    assert!(scalar(&dir.join("cut.f32"), (most, most)).unwrap_err().contains("this has 4: "));
    // Four floats a texel, as from a graphics card, are not three.
    fs::write(dir.join("rgba.raw"), [0u8; 64]).unwrap();
    let err = normals(&dir.join("rgba.raw"), (Some(2), Some(2)), false).unwrap_err();
    assert!(err.contains("2x2x3 float32 take 48 bytes, this has 64: "), "{err}");
    assert!(scalar(&dir.join("missing.pgm"), (None, None)).unwrap_err().contains("missing.pgm"));
    fs::write(dir.join("grey.pgm"), b"P5 1 1 255 0").unwrap();
    let err = normals(&dir.join("grey.pgm"), (None, None), false).unwrap_err();
    assert!(err.contains("3 channels"), "{err}");
    let err = normals(&dir.join("ragged.csv"), (None, None), false).unwrap_err();
    assert!(err.ends_with("ragged.csv: normals cannot be read from a CSV"), "{err}");
    if !cfg!(feature = "scans") {
        for tiff in [b"II*\0", b"MM\0*", b"II+\0", b"MM\0+"] {
            fs::write(dir.join("a.tif"), tiff).unwrap();
            let err = scalar(&dir.join("a.tif"), (None, None)).unwrap_err();
            assert!(err.contains("--features scans"), "{err}");
        }
    }
}

/// A table can hold a list of points, or the numbers of its columns or rows.
#[test]
fn tables_that_are_no_maps_are_refused() {
    let file = folder("tables").join("a.csv");
    let read = |rows: &[&[f64]]| {
        let line = |row: &&[f64]| row.iter().map(f64::to_string).collect::<Vec<_>>().join(",");
        fs::write(&file, rows.iter().map(line).collect::<Vec<_>>().join("\n")).unwrap();
        scalar(&file, (None, None)).err().unwrap_or_default()
    };
    // Lists are long and narrow, whether they stand or lie. A single line is a profile.
    let ramp: Vec<f64> = (0..99).map(f64::from).collect();
    for (w, h, list) in [
        (1, 8, false),
        (1, 9, true),
        (3, 24, false),
        (3, 25, true),
        (11, 88, false),
        (11, 89, true),
        (12, 97, false),
        (25, 3, true),
        (24, 3, false),
        (97, 12, false),
        (99, 1, false),
    ] {
        let err = read(&vec![&ramp[..w]; h]);
        let said = format!("a table of {w}x{h} looks like a list of points, not like a map: ");
        assert!(if list { err.contains(&said) } else { err.is_empty() }, "{w}x{h}: {err}");
    }

    // Numbers of columns run in equal steps, and the heights below them do not, or in others.
    let count = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
    let heights = [3.0, 1.0, 2.0, 2.0, 1.0, 3.0, 2.0, 1.0];
    let slope = |by: f64| count.map(|v| by * v + 2.0);
    let bent = |by: f64| count.map(|v| if v == 4.0 { v + by } else { v });
    let without = |gaps: &[f64]| count.map(|v| if gaps.contains(&v) { f64::NAN } else { v });
    for (first, next, refused) in [
        (count, heights, true),
        (count, [0.0; 8], true),
        (count, [f64::NAN; 8], true),
        (count.map(|v| 7.0 - v), heights, true),
        // The first may be that of the corner, and all may be rounded.
        ([9.0, 0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0], heights, true),
        ([0.0, 0.04, 0.08, 0.12, 0.16, 0.2, 0.23, 0.27], heights, true),
        (bent(0.29), heights, true),
        (bent(0.31), heights, false),
        ([5.0; 8], heights, false),
        // A slope is a map. It need not be quite even or go on just like that, and may have gaps.
        (count, bent(1.0), false),
        (count, bent(1.1), true),
        (count, slope(3.0), false),
        (count, slope(3.1), true),
        (count, slope(0.35), false),
        (slope(2.1), slope(0.7), false),
        (count, slope(0.32), true),
        (count, slope(-1.0), true),
        (count, without(&[2.0, 4.0]), false),
        (count, without(&[1.0, 3.0, 5.0]), true),
    ] {
        let said = |line| format!("the first {line} runs in equal steps, unlike the next: ");
        let err = read(&[&first, &next]);
        assert_eq!(err.contains(&said("row")), refused, "{first:?} {next:?}: {err}");
        assert_eq!(err.is_empty(), !refused);
        assert_eq!(read(&[&first[..7], &next[..7]]), "");
        // The same for rows.
        let pairs: Vec<[f64; 2]> = first.into_iter().zip(next).map(|(a, b)| [a, b]).collect();
        let rows: Vec<&[f64]> = pairs.iter().map(|pair| &pair[..]).collect();
        assert_eq!(read(&rows).contains(&said("column")), refused, "{first:?} {next:?}");
        assert_eq!(read(&rows[..7]), "");
    }
}

/// Spreadsheets write gaps like that. At the ends of a line and of the file they are only padding.
#[test]
fn empty_cells_between_numbers_are_gaps() {
    let file = folder("empty_cells").join("a.csv");
    let read = |text: &str| {
        fs::write(&file, text).unwrap();
        scalar(&file, (None, None)).map(|g| (g.w, format!("{:?}", g.d)))
    };
    let holed = read("1,,3,4\n5,#N/A, \"\",8").unwrap();
    assert_eq!(holed, (4, "[1.0, NaN, 3.0, 4.0, 5.0, NaN, NaN, 8.0]".into()));
    let rows = read("1,2\n,# lost\n \"#N/A \"\t,\n#nan,#nan\n3,4").unwrap();
    assert_eq!(rows, (2, "[1.0, 2.0, NaN, NaN, NaN, NaN, NaN, NaN, 3.0, 4.0]".into()));
    assert_eq!(read("1\r\n2").unwrap(), (1, "[1.0, 2.0]".into()));
    let padded = read(",,\n,,1,2,\r\n\r\n# more\n,3,4,,,# end\n,,,\n,,").unwrap();
    assert_eq!(padded, (2, "[1.0, 2.0, 3.0, 4.0]".into()));
    // Comments that were filled up with commas are no rows, nor are lines with fewer cells.
    let noted = read("1,2,3\n# BELOW,,\n\"#below\",,\n#下,,\n,\n4,5,6").unwrap();
    assert_eq!(noted, (3, "[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]".into()));
    let err = read("1,2,3\n,,\n,5,6").unwrap_err();
    let said = "row 3 spans 2 cells from its first number to its last, the first row 3: ";
    assert!(err.contains(said), "{err}");

    // Numbers above every few columns are not heights, but a map can have gaps in its first row.
    let labels = "1,,,4,5\n1,2,3,4,5";
    // There may be two such lines, or gaps right below. Then none of the numbers are neighbours.
    let (two, gap) = ("0,,,4\n0,,,0.4\n1,2,3,4", "1,,3,,5\n1,,3,4,5");
    for table in [labels, "1,,,4,5\n,,,,\n1,2,3,4,5", two, gap] {
        let err = read(table).unwrap_err();
        assert!(err.contains("the first row has numbers above some columns only: "), "{err}");
    }
    let marked = labels.replace(",,", ",nan,nan") + "\n1,,,4,5";
    let (few, below) = ("1,,3\n1,2,3", "1,,,,5,6\n1,2,3,,5,6");
    for sound in [few, below, "1,,,4,5\n1,,3,4,5", "1,,,,5", &marked] {
        assert!(read(sound).is_ok(), "{sound}");
    }
}

#[test]
fn srgb_normal_maps_are_noticed_and_put_right() {
    let dir = folder("srgb");
    let ripple = |x: usize, y: usize| {
        let wave = |t: usize| TAU * t as f64 / 16.0;
        normal(0.25 * wave(x).cos(), 0.25 * wave(y).sin())
    };
    let read = |name: &str, file: Vec<u8>, linearize| {
        fs::write(dir.join(name), file).unwrap();
        normals(&dir.join(name), (None, None), linearize).unwrap()
    };
    // Linear maps are left alone: level, rippled, and truly tilted.
    let tilted = ppm(16, |_, _| normal(-0.4, -0.4));
    for file in [ppm(16, |_, _| [0.5, 0.5, 1.0]), ppm(16, ripple), tilted] {
        let n = read("linear.ppm", file, false);
        assert_eq!((n.notes, n.warning), (vec![], None));
    }
    let straight = read("linear.pnm", ppm(16, ripple), false).map;
    // Single texels on both sides of each limit: in brightness, in tilt and in length.
    for (texel, srgb) in [
        ([187, 161, 255], true),
        ([187, 158, 255], false),
        ([212, 212, 255], true),
        ([214, 214, 255], false),
        ([187, 187, 247], true),
        ([187, 187, 246], false),
    ] {
        let n = read("one.ppm", netpbm("P6", 1, 1, 255, texel), false);
        assert_eq!(n.warning.is_some(), srgb, "{texel:?}");
    }

    let encoded = ppm(16, |x, y| ripple(x, y).map(to_srgb));
    let n = read("srgb.ppm", encoded.clone(), false);
    let warning = n.warning.unwrap();
    assert!(warning.starts_with("normal_map_likely_srgb (srgb.ppm): mean_rgb=(0.7"), "{warning}");
    let advice = |how: &str, set: bool| {
        format!(
            "; read it {how} --linearize-normal, which in a batch counts for all, or with \
             \"linearize_normal\": {set} in a manifest"
        )
    };
    assert!(warning.ends_with(&advice("with", true)), "{warning}");
    let n = read("srgb.ppm", encoded, true);
    assert!(n.warning.is_none() && n.notes[0].contains("sRGB->linear applied"));
    let same = |(a, b): (&[f64; 3], &[f64; 3])| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02);
    assert!(straight.d.iter().zip(&n.map.d).all(same));

    // Nor does it pass in silence if a linear one is taken for sRGB.
    for file in [ppm(16, |_, _| [0.5, 0.5, 1.0]), ppm(16, ripple)] {
        let warning = read("linear.ppm", file, true).warning.unwrap();
        assert!(warning.starts_with("normal_map_likely_linear (linear.ppm): mean_rgb=(0.5"));
        assert!(warning.ends_with(&advice("without", false)), "{warning}");
    }

    // DirectX maps are turned round before that or, by Poly Haven, after it.
    let turned = |[r, g, b]: [f64; 3]| [r, 1.0 - g, b];
    for file in [
        ppm(16, |x, y| turned(ripple(x, y)).map(to_srgb)),
        ppm(16, |x, y| turned(ripple(x, y).map(to_srgb))),
    ] {
        assert!(read("srgb_nor_dx.ppm", file.clone(), false).warning.is_some());
        let n = read("srgb_nor_dx.ppm", file, true);
        assert!(n.warning.is_none() && n.notes.len() == 2, "{:?}", n.notes);
        assert!(straight.d.iter().zip(&n.map.d).all(same));
    }

    // The command says so twice: where it is seen, and in the profile.
    let (_, out, err) = distill(&dir, "--normal srgb.ppm --license CC0");
    assert!(err.starts_with("WARNING: sample: normal_map_likely_srgb"), "{err}");
    assert!(out.contains("\n# warning: normal_map_likely_srgb"), "{out}");
    let (_, out, err) = distill(&dir, "--normal srgb.ppm --license CC0 --linearize-normal");
    assert!(err.is_empty() && !out.contains("# warning"), "{err}{out}");
}

#[test]
fn vectors_are_told_from_colours() {
    let dir = folder("signed");
    let file = |v: [f32; 3]| [b"PF 1 1 -1\n".to_vec(), v.map(f32::to_le_bytes).concat()].concat();
    // A hair below 0 is still a colour. The last one points into the surface, which none does.
    for (v, x) in [
        ([-0.6, 0.0, 0.8], -0.6),
        ([-0.001, 0.0, 1.0], -0.001),
        ([0.2, 0.5, 0.9], -0.6),
        ([0.5, 0.5, -5e-5], 0.0),
        ([0.6, 0.0, -0.8], 1.0),
    ] {
        fs::write(dir.join("n.pfm"), file(v)).unwrap();
        let n = normals(&dir.join("n.pfm"), (None, None), false).unwrap();
        assert!((n.map.d[0][0] - x).abs() < 1e-6, "{v:?}: {:?}", n.map);
    }
    // DirectX ones are turned round as they are.
    fs::write(dir.join("n_nor_dx.pfm"), file([0.0, -0.6, 0.8])).unwrap();
    let n = normals(&dir.join("n_nor_dx.pfm"), (None, None), false).unwrap();
    assert!((n.map.d[0][1] - 0.6).abs() < 1e-6, "{:?}", n.map);
    // Only colours can be sRGB.
    let vectors = |linearize| normals(&dir.join("n.pfm"), (None, None), linearize).unwrap();
    assert_eq!(vectors(true), vectors(false));
    let two = [-0.6f32, 0.0, 0.8, 0.0, 0.6, 0.8].map(f32::to_le_bytes).concat();
    fs::write(dir.join("n.raw"), two).unwrap();
    let n = normals(&dir.join("n.raw"), (Some(2), Some(1)), false).unwrap().map;
    assert_eq!((n.w, n.h), (2, 1));
    assert!((n.d[0][0] + 0.6).abs() < 1e-6 && (n.d[1][1] - 0.6).abs() < 1e-6, "{n:?}");
    // A gap beside a colour does not make a vector of it.
    let gap = [f32::NEG_INFINITY, 0.0, 1.0, 0.2, 0.5, 0.9].map(f32::to_le_bytes).concat();
    fs::write(dir.join("n.raw"), gap).unwrap();
    let n = normals(&dir.join("n.raw"), (Some(2), Some(1)), false).unwrap().map;
    assert!(n.d[0] == [0.0, 0.0, 1.0] && (n.d[1][0] + 0.6).abs() < 1e-6, "{n:?}");
}

#[test]
fn colours_of_normals_go_up_to_1() {
    let file = folder("bright").join("n.raw");
    let read = |texels: &[[f32; 3]]| {
        let bytes: Vec<u8> = texels.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        fs::write(&file, bytes).unwrap();
        normals(&file, (Some(texels.len() as i64), Some(1)), false).err().unwrap_or_default()
    };
    let (bright, sound) = ([0.5, 0.5, 2.1], [0.5, 0.5, 2.0]);
    for (texels, refused) in [
        (vec![bright, sound], false),
        (vec![bright, bright, sound], true),
        // Gaps do not count, and vectors can have any length.
        (vec![bright, sound, [f32::NAN, 128.0, 255.0]], false),
        (vec![bright, [f32::NAN; 3], [f32::NAN; 3]], true),
        (vec![[-3.0, 0.0, 4.0]; 2], false),
    ] {
        let err = read(&texels);
        let said = "n.raw: the colours of a normal map go from 0 to 1, but most of this one is";
        assert!(if refused { err.contains(said) } else { err.is_empty() }, "{texels:?}: {err}");
    }
}

/// A gap changes neither the other texels nor what is said about the map.
#[test]
fn a_gap_in_a_normal_map_is_level() {
    let dir = folder("normal_gaps");
    let (nan, inf) = (f32::NAN, f32::INFINITY);
    // Nearly level in sRGB, the same turned round after that, and a vector.
    for (name, texel) in [
        ("n.raw", [0.74, 0.72, 1.0]),
        ("n_nor_dx.raw", [0.74, 0.28, 1.0]),
        ("vector.raw", [-0.6, 0.0, 0.8]),
    ] {
        for linearize in [false, true] {
            let read = |two: [[f32; 3]; 2]| {
                let bytes = two.map(|c| c.map(f32::to_le_bytes).concat()).concat();
                fs::write(dir.join(name), bytes).unwrap();
                normals(&dir.join(name), (Some(2), Some(1)), linearize).unwrap()
            };
            let mut want = read([texel; 2]);
            want.map.d[0] = [0.0, 0.0, 1.0];
            for gap in [nan, inf, -inf] {
                for channel in 0..3 {
                    let mut two = [texel; 2];
                    two[0][channel] = gap;
                    assert_eq!(read(two), want, "{name} {linearize}: {gap} in channel {channel}");
                }
            }
        }
    }
}

#[test]
fn a_folder_is_sorted_into_materials() {
    let dir = folder("folder");
    fs::create_dir_all(dir.join("Moss/2k")).unwrap();
    for file in [
        "rock_disp_2k.png",
        "rock_disp_1k.png",
        "rock_disp_4k.png",
        "rock_nor_gl_1k.PPM",
        "rock_Roughness_1k.jpg",
        "rock_diff_1k.csv",
        "mud_height.csv",
        "mud_disp.txt",
        "a_z_map_z.csv",
        "Moss/2k/anything_z.tif",
        "Moss/._anything_z.tif",
        "Moss/other_rgh.pnm",
    ] {
        fs::write(dir.join(file), "").unwrap();
    }
    // This would lead round in circles.
    #[cfg(unix)]
    std::os::unix::fs::symlink(&dir, dir.join("link")).unwrap();
    let base = Job { license: "CC0".into(), height: Some("ignored".into()), ..Job::default() };
    let found = jobs(&dir, &base).unwrap();
    let names: Vec<&str> = found.iter().map(|j| j.name.as_str()).collect();
    assert_eq!(names, ["Moss", "a_z_map", "mud", "rock"]);
    let unused = |k| format!("rock_disp_{k}k.png passed over: rock_disp_1k.png is used");
    let warnings: Vec<&Vec<String>> = found.iter().map(|j| &j.warnings).collect();
    assert_eq!(warnings, [&vec![], &vec![], &vec![], &vec![unused(2), unused(4)]]);
    let path = |p: &Option<PathBuf>| p.as_ref().map(|p| p.strip_prefix(&dir).unwrap().to_owned());
    assert_eq!(path(&found[0].height), Some("Moss/2k/anything_z.tif".into()));
    assert_eq!(path(&found[0].rough), Some("Moss/other_rgh.pnm".into()));
    assert_eq!((path(&found[2].height), &found[2].normal), (Some("mud_height.csv".into()), &None));
    assert_eq!(path(&found[3].height), Some("rock_disp_1k.png".into()));
    assert_eq!(path(&found[3].normal), Some("rock_nor_gl_1k.PPM".into()));
    assert_eq!(path(&found[3].rough), Some("rock_Roughness_1k.jpg".into()));
    assert!(found.iter().all(|j| j.source == "local:folder"));
    // Every material gets what the command line says.
    let base = Job {
        size_m: 2.0,
        height_scale_m: 0.5,
        linearize_normal: true,
        raw_size: (Some(8), Some(9)),
        max_dim: 7,
        source: "a DOI".into(),
        ..base
    };
    let bare = |j: &Job| {
        let (name, warnings) = (String::new(), Vec::new());
        Job { name, height: None, normal: None, rough: None, warnings, ..j.clone() }
    };
    assert!(jobs(&dir, &base).unwrap().iter().all(|j| bare(j) == bare(&base)));

    let unlicensed = jobs(&dir, &Job::default()).unwrap_err();
    assert!(unlicensed.contains("Missing --license for batch entry 'Moss'"), "{unlicensed}");
    assert!(jobs(&dir.join("nowhere"), &base).unwrap_err().contains("does not exist"));
    assert!(jobs(&folder("empty"), &base).unwrap_err().contains("No distillable material maps"));
}

#[test]
fn a_manifest_fills_in_and_overrides() {
    let dir = folder("manifest");
    let raw_size = (Some(8), Some(9));
    let base = Job {
        license: "CC0".into(),
        size_m: 3.0,
        height_scale_m: 0.5,
        linearize_normal: true,
        max_dim: 7,
        raw_size,
        ..Job::default()
    };
    let read = |text: &str| {
        fs::write(dir.join("manifest.json"), text).unwrap();
        jobs(&dir, &base)
    };
    let found = read(
        r#"{ "version": [1, {"a": null}], "name": "two of them", "entries": [
            { "name": "caf\u00e9 \ud83d\ude00", "height": "maps\/h.png", "normal": "",
              "rough": null },
            { "name": "b", "height": "/abs/h.raw", "size_m": 2.5e-1, "height_scale_m": "0.01",
              "width": 64, "height_px": 65, "linearize_normal": false, "source": "",
              "license": "MIT" }
        ] }"#,
    )
    .unwrap();
    let at = |file: &str| Some(dir.join(file));
    let first = Job {
        name: "café 😀".into(),
        height: at("maps/h.png"),
        source: "manifest.json".into(),
        ..base.clone()
    };
    let second = Job {
        name: "b".into(),
        height: at("/abs/h.raw"),
        size_m: 0.25,
        height_scale_m: 0.01,
        raw_size: (Some(64), Some(65)),
        linearize_normal: false,
        license: "MIT".into(),
        ..base.clone()
    };
    assert_eq!(found, [first, second]);
    // Some editors start a file with a byte order mark.
    assert!(read("\u{feff}[{\"name\": \"a\"}]").is_ok_and(|found| found[0].name == "a"));
    let named = Job { source: "a DOI".into(), ..base.clone() };
    let found = jobs(&dir, &named).unwrap();
    assert_eq!(found[0].source, "a DOI");

    let deep = "[".repeat(100_000);
    for (text, why) in [
        ("3", "a manifest is a list"),
        ("[]", "it lists no materials"),
        ("[3]", "entry 1: not an object"),
        ("[{}]", "entry 1: \"name\" is missing"),
        ("[{\"name\": \"a\"}, {\"name\": 5}]", "entry 2: \"name\" must be text"),
        ("[{\"name\": \"a\", \"size_m\": \"wide\"}]", "\"size_m\" must be a number"),
        ("[{\"name\": \"a\", \"width\": 1.5}]", "\"width\" must be a whole number"),
        ("[{\"name\": \"a\", \"linearize_normal\": \"no\"}]", "must be true or false"),
        ("[{\"name\": \"a\", \"license\": null}]", "entry 1: \"license\" is empty"),
        ("[{\"name\": \"a\", \"roughness\": \"r\"}]", "entry 1: unknown \"roughness\", expected"),
        (
            "{\"size_m\": 2, \"entries\": [{\"name\": \"a\"}]}",
            "\"size_m\" beside \"entries\" does nothing: say it in each entry, and only there",
        ),
        ("[{\"name\": \"a\", \"license\": \"EULA\"}]", "a: Unsupported or proprietary"),
        ("[\n\n{\"name\" \"a\"}]", "line 3: expected ':'"),
        ("[{\"name\": \"a}]", "line 1: text without a closing quote"),
        ("[\n{\"name\": \"a,\n\"b\": \"c\"}]", "line 2: text without a closing quote"),
        ("[\"a\\\nb\"]", "line 1: unknown escape"),
        ("[{\"name\": \"\\ud800\"}]", "broken \\u escape"),
        ("[] []", "expected the end"),
        ("[1,]", "expected a value"),
        (&deep, "nested too deep"),
    ] {
        let err = read(text).unwrap_err();
        assert!(err.contains(why), "{text:.40}: {err}");
    }
}

#[test]
fn batches_write_a_profile_for_each_material_and_a_summary() {
    let dir = folder("batch");
    let wave = |x: usize, _| normal(0.5 * (TAU * x as f64 / 16.0).cos(), 0.0);
    let ramp = (0..256).map(|i| (i % 16 * 15) as u8);
    fs::create_dir(dir.join("in")).unwrap();
    fs::write(dir.join("in/tile_height.pgm"), netpbm("P5", 16, 16, 255, ramp)).unwrap();
    fs::write(dir.join("in/tile_nor_gl.ppm"), ppm(16, wave)).unwrap();
    fs::write(dir.join("in/tile_rough.pgm"), netpbm("P5", 16, 16, 255, [90; 256])).unwrap();

    let table = distill_ok(&dir, "--batch in --license CC0 --size-m 0.25 --summary s/sum.md");
    assert_eq!(fs::read_to_string(dir.join("s/sum.md")).unwrap(), table);
    assert_eq!(table.lines().count(), 3);
    assert!(table.contains("\n| `tile` | 0.2500 | ") && table.ends_with(" | `CC0` |\n"), "{table}");
    let p = from_mstat(&fs::read_to_string(dir.join("mstat_out/tile.mstat")).unwrap()).unwrap();
    assert!(p.slope_mean > 0.0 && (p.rough_mean - 90.0 / 255.0).abs() < 1e-5);

    let wave = r#"{"name": "wave \"1\"", "normal": "tile_nor_gl.ppm", "license": "MIT""#;
    let list = format!(r#"[{wave}, "source": "é \"\\"}}]"#);
    fs::write(dir.join("in/manifest.json"), list).unwrap();
    let json = distill_ok(&dir, "--batch in --format json --out out");
    let head = "[\n  {\n    \"name\": \"wave_1\",\n    \"size_m\": 1.0,\n    \"slope_mean\": 0.";
    assert!(json.starts_with(head), "{json}");
    let tail = r#""source": "\u00e9 \"\\",
    "license": "MIT"
  }
]
"#;
    assert!(json.ends_with(tail), "{json}");
    assert!(dir.join("out/wave_1.mstat").is_file());

    // One that cannot be read or written does not silence the warnings about those before it.
    fs::create_dir_all(dir.join("two/b.mstat")).unwrap();
    for (file, why) in [("no.ppm", "no.ppm: "), ("tile_nor_gl.ppm", "b.mstat: ")] {
        let two = r#"[{"name": "a", "normal": "tile_nor_gl.ppm"}, {"name": "b", "normal": "B"}]"#;
        fs::write(dir.join("in/two.json"), two.replace('B', file)).unwrap();
        let batch = "--batch in/two.json --license Academic-NonCommercial-Warn --out two";
        let (code, out, err) = distill(&dir, batch);
        assert!((code, out.as_str(), dir.join("two/a.mstat").is_file()) == (2, "", true));
        assert!(err.starts_with("WARNING: license") && err.contains(why), "{err}");
    }
    // Nor those about itself.
    let table = Path::new("S12").join("S12_height.csv");
    let picture = table.with_extension("png");
    fs::create_dir_all(dir.join("bad/S12")).unwrap();
    fs::write(dir.join("bad").join(&table), "1,x").unwrap();
    fs::write(dir.join("bad").join(&picture), "").unwrap();
    let (code, _, err) = distill(&dir, "--batch bad --license CC0 --out out");
    let (table, picture) = (table.display(), picture.display());
    let said = format!("WARNING: S12: {picture} passed over: {table} is used\nerror: ");
    assert!(code == 2 && err.starts_with(&said) && err.contains("'x' is not a number"), "{err}");
}

#[test]
fn exr_maps_in_a_folder_are_not_passed_over_in_silence() {
    let dir = folder("exr");
    fs::create_dir(dir.join("in")).unwrap();
    let ramp = || netpbm("P5", 16, 16, 255, (0..256).map(|i| (i % 16 * 15) as u8));
    for (file, data) in [
        ("clay_disp_1k.exr", vec![]),
        ("clay_nor_gl_1k.ppm", ppm(16, |x, _| normal((TAU * x as f64 / 16.0).cos(), 0.0))),
        ("rock_disp_1k.pgm", ramp()),
        ("rock_nor_gl_1k.exr", vec![]),
        ("rock_rough_1k.EXR", vec![]),
        // Here everything is there without them.
        ("silt_disp_1k.exr", vec![]),
        ("silt_disp_2k.pgm", ramp()),
        ("silt_rough_1k.exr", vec![]),
        ("silt_rough_1k.pgm", ramp()),
    ] {
        fs::write(dir.join("in").join(file), data).unwrap();
    }
    let (code, _, err) = distill(&dir, "--batch in --license CC0 --out out");
    let warning = |file: &str| {
        let name = &file[..4];
        format!("WARNING: {name}: {file} passed over: OpenEXR pictures cannot be read\n")
    };
    let files = ["clay_disp_1k.exr", "rock_nor_gl_1k.exr", "rock_rough_1k.EXR"];
    assert_eq!((code, err), (0, files.map(warning).concat()));
    let made = |name: &str| fs::read_to_string(dir.join("out").join(name)).unwrap();
    assert!(made("clay.mstat").contains("# note: height reconstructed"));
    assert_eq!(made("rock.mstat").matches("# warning: rock_").count(), 2);
    assert!(!made("silt.mstat").contains("# warning") && !made("silt.mstat").contains("# note"));

    // Without anything else there is nothing to measure.
    fs::write(dir.join("in/sand_nor_gl_1k.exr"), "").unwrap();
    fs::write(dir.join("in/sand_rough_1k.pgm"), ramp()).unwrap();
    let (code, _, err) = distill(&dir, "--batch in --license CC0 --out out");
    assert!(code == 2 && err.contains("sand_nor_gl_1k.exr: "), "{code} {err}");
}

#[test]
fn the_self_demo_needs_no_files() {
    let dir = folder("demo");
    let table = distill_ok(&dir, "--self-demo --demo-size 64 --out demo");
    assert_eq!(table.lines().count(), 6);
    for s in SURFACES {
        let text = fs::read_to_string(dir.join(format!("demo/{}.mstat", s.name))).unwrap();
        assert!(text.starts_with("# source: synthetic-self-demo\n# license: MPL-2.0\nmstat 1\n"));
        assert_eq!(from_mstat(&text).unwrap().name, s.name);
    }
    let plain = distill_ok(&dir, "--self-demo");
    assert!(plain == distill_ok(&dir, "--self-demo --demo-size 96") && plain != table);
    let small = "--self-demo --demo-size 16 --license CC0 --source here --out small";
    assert_same(&distill_ok(&dir, small), include_str!("distill/demo.md"));
    let sine = fs::read_to_string(dir.join("small/sine.mstat")).unwrap();
    assert!(sine.starts_with("# source: here\n# license: CC0\n"), "{sine}");
}

#[test]
fn the_command_line_is_checked_before_anything_is_written() {
    let dir = folder("cli");
    fs::write(dir.join("h.pgm"), netpbm("P5", 2, 2, 255, [0, 9, 9, 0])).unwrap();
    for (args, why) in [
        ("--license CC0", "give --height and/or --normal"),
        ("--height h.pgm", "--license is required"),
        ("--height h.pgm --license", "--license needs a value"),
        ("--height --license CC0", "--height needs a value"),
        ("--self-demo --batch .", "do not go together"),
        ("--self-demo --format xml", "md or json"),
        ("--self-demo --demo-size 0", "expected 1..=8192"),
        ("--self-demo --size-m wide", "'wide' is not a number"),
        ("--self-demo=yes", "unknown argument"),
        ("--batch . --licence CC0", "unknown argument '--licence'"),
        ("h.pgm", "unknown argument 'h.pgm'"),
    ] {
        let (code, out, err) = distill(&dir, &format!("--out o {args}"));
        assert_eq!((code, out.as_str(), dir.join("o").exists()), (2, "", false), "{args}");
        assert!(err.starts_with("error: ") && err.contains(why), "{args}: {err}");
    }
    let help = distill_ok(&dir, "--help");
    for word in LICENSES.iter().chain(&["--linearize-normal", "default: 256", "default: 96"]) {
        assert!(help.contains(word), "{word}");
    }

    // The defaults it names are the ones it uses.
    let tall = (0..512 * 4).map(|i| hash3(i, 0, 1) as u8);
    fs::write(dir.join("tall.pgm"), netpbm("P5", 4, 512, 255, tall)).unwrap();
    let plain = distill_ok(&dir, "--height tall.pgm --license CC0");
    let spelled = "--name sample --size-m 1 --height-scale-m 1 --max-dim 256";
    let whole = "--max-dim 0";
    let with = |more: &str| distill_ok(&dir, &format!("--height tall.pgm --license CC0 {more}"));
    assert!(plain == with(spelled) && plain != with(whole) && with(whole) == with("--max-dim -1"));

    // RAW files are as wide as it says, and roughness is halved like the rest.
    let six = [0.0f32, 0.2, 0.4, 0.6, 0.8, 1.0];
    fs::write(dir.join("r.f32"), six.map(f32::to_le_bytes).concat()).unwrap();
    fs::write(dir.join("r.csv"), "0,0.2,0.4\n0.6,0.8,1").unwrap();
    let raw = distill_ok(&dir, "--height r.f32 --width 3 --height-px 2 --license CC0");
    assert_same(&raw, &distill_ok(&dir, "--height r.csv --license CC0"));
    let one = distill_ok(&dir, "--height h.pgm --rough h.pgm --max-dim 1 --license CC0");
    assert!(one.contains("\nrough 0.017647 0.000000\n"), "{one}");

    // A name ending in `.mstat` is the file, anything else a folder.
    assert_eq!(distill_ok(&dir, "--height=h.pgm --license=CC0 --out a/b.mstat"), "");
    assert_eq!(distill_ok(&dir, "--height=h.pgm --license=CC0 --name=x --out v1.0"), "");
    assert!(dir.join("a/b.mstat").is_file() && dir.join("v1.0/x.mstat").is_file());
}

#[test]
fn gaps_are_left_out() {
    // The same waves four times over, on a mountain, and a map that lacks the last of the four.
    let wave = |i: usize| TAU * i as f64 / 16.0;
    let height = |x, y| 0.02 * wave(x).sin() * wave(y).cos() + 0.01 * wave(x + 2 * y).cos();
    let whole = grid(64, |x, y| 900.0 + height(x, y));
    for gap in [f64::NAN, f64::INFINITY] {
        let holed = grid(64, |x, y| if x.min(y) < 32 { 900.0 + height(x, y) } else { gap });
        let [whole, holed] = [&whole, &holed].map(|g| height_only("x", 1.0, g));
        assert_eq!(holed.notes[0], "1024 of 4096 texels of the height map are gaps, left out");
        let near = |a: f64, b: f64, by: f64| {
            assert!((a - b).abs() <= by, "{a} and {b}:\n{whole:?}\n{holed:?}");
        };
        near(whole.slope_mean, holed.slope_mean, 1e-3);
        near(whole.slope_std, holed.slope_std, 1e-3);
        near(whole.slope_kurtosis, holed.slope_kurtosis, 0.05);
        for (a, b) in [
            (&whole.azimuth_hist[..], &holed.azimuth_hist[..]),
            (&whole.tilt_hist[..], &holed.tilt_hist[..]),
            (&whole.relief_quantiles[..], &holed.relief_quantiles[..]),
            (&whole.octave_slope_var[..], &holed.octave_slope_var[..]),
        ] {
            a.iter().zip(b).for_each(|(a, b)| near(*a, *b, 0.01));
        }
        // Outlines and pieces are as many as if the rest went on in the gap.
        for (a, b) in whole.minkowski.iter().zip(holed.minkowski) {
            near(a.area, b.area, 0.02);
            near(a.perimeter, b.perimeter, 0.05);
            near(a.euler, b.euler, 0.8);
        }
    }
    // Each direction stands for itself: these stripes have edges along y alone.
    for gap in 0..=8 {
        let stripes = grid(8, |_, y| if y == gap { f64::NAN } else { (y / 2 % 2) as f64 });
        let p = height_only("stripes", 1.0, &stripes);
        assert!((p.minkowski[2].perimeter - 4.0).abs() < 1e-12, "{gap}: {p:?}");
    }
    // Where an odd side is halved, new texels lie between old ones, known or not. The gap in the
    // corner is large enough to stay one.
    let odd = |holed: bool| {
        let height = |i: usize| {
            let (x, y) = (i % 33, i / 33);
            if holed && ((7 * x + 5 * y).is_multiple_of(11) || x.max(y) < 4) {
                return f64::NAN;
            }
            let wave = |i: usize, n: f64| TAU * (2 * i) as f64 / n;
            900.0 + 0.02 * wave(x, 33.0).sin() + 0.01 * wave(y, 31.0).cos()
        };
        let g = Grid { w: 33, h: 31, d: (0..33 * 31).map(height).collect() };
        height_only("odd", 1.0, &g).octave_slope_var
    };
    let [sound, holed] = [false, true].map(odd);
    let near = |(a, b): (&f64, &f64)| *a > 0.0 && (a - b).abs() < 2e-4;
    assert!(sound.iter().zip(&holed).all(near), "{sound:?}\n{holed:?}");

    // Strips can hide all slopes once a map is halved.
    let strips = grid(64, |x, y| if x / 16 % 2 == 0 { height(x, y) } else { f64::NAN });
    let third = grid(24, |x, y| if x < 16 { height(x, y) } else { f64::NAN });
    for holed in [strips, third] {
        let err = measure("x", 1.0, Some(&holed), None, None).unwrap_err();
        assert_eq!(err, "the height map has too many gaps to measure slopes once it is halved");
    }

    // Slopes need no texel beside another, outlines do.
    let checks = grid(8, |x, y| if (x + y) % 2 == 0 { (x / 4) as f64 } else { f64::NAN });
    let err = measure("x", 1.0, Some(&checks), None, None).unwrap_err();
    assert_eq!(err, "the height map has too many gaps to measure an outline");
    // Alone, a known texel has no slope.
    let alone = |x: usize, y: usize| if (x | y) % 2 == 0 { 0.1 } else { f64::NAN };
    for lone in [grid(8, alone), grid(8, |_, _| f64::NAN)] {
        let err = measure("x", 1.0, Some(&lone), None, None).unwrap_err();
        assert_eq!(err, "the height map has too many gaps to measure a slope");
    }
    let err = measure("x", 1.0, Some(&whole), None, Some(&grid(8, |_, _| f64::NAN))).unwrap_err();
    assert_eq!(err, "the roughness map is nothing but gaps");

    // Nor do they take their neighbours along when a map is halved, or make this pit shallower.
    let file = folder("gaps").join("pit.csv");
    let cell = |i: usize| match (i % 32, i / 32) {
        (6, 10) => "nan",
        (6..8, 10..12) => "0",
        _ => "0.4",
    };
    let row = |y: usize| (0..32).map(|x| cell(32 * y + x)).collect::<Vec<_>>().join(",");
    fs::write(&file, (0..32).map(row).collect::<Vec<_>>().join("\n")).unwrap();
    let job = Job { height: Some(file), license: "CC0".into(), max_dim: 16, ..Job::default() };
    let want = height_only("x", 1.0, &grid(16, |x, y| f64::from((x, y) == (3, 5)) * 0.4));
    let got = job.run().unwrap();
    assert!((got.slope_std / want.slope_std - 1.0).abs() < 1e-9, "{got:?}");
    assert_eq!(got.notes, want.notes);
}

/// Gaps do not count, and what lies outside 0 to 1 counts as the end next to it. Neither takes its
/// neighbours along.
#[test]
fn roughness_is_put_right_before_it_is_halved() {
    let dir = folder("rough");
    fs::write(dir.join("h.csv"), "0,0\n0,0").unwrap();
    let rough = |table: &str| {
        fs::write(dir.join("r.csv"), table).unwrap();
        distill(&dir, "--height h.csv --rough r.csv --max-dim 2 --license CC0")
    };
    // Of four blocks, the first and the last have a mean of 0.1, the others of 0.075 and 0.325.
    let (_, out, _) = rough("nan,.1,-9,.1\n.1,.1,.1,.1\n9,.1,.1,.1\n.1,.1,.1,.1");
    assert!(out.contains("\nrough 0.150000 0.101550\n") && !out.contains("gaps"), "{out}");
    // Refused if more than a tenth of what is known is above 2.
    for (table, sound) in [
        ("0,0,0,0,0\n0,0,0,0,2.1", true),
        ("nan,0,0,0,0\n0,0,0,0,2.1", false),
        ("2,2,2,2,2\n2,2,2,2,2", true),
        ("90,8\n0,0", false),
    ] {
        let (_, out, err) = rough(table);
        assert_eq!(out.contains("\nrough "), sound, "{table}: {err}");
        assert!(sound || err.contains("r.csv: roughness goes from 0 to 1, but"), "{err}");
    }
}

#[test]
fn a_patch_smaller_than_a_tenth_of_a_millimetre_reads_back() {
    let dir = folder("tiny");
    fs::write(dir.join("a_height.pgm"), netpbm("P5", 2, 2, 255, [0, 9, 9, 0])).unwrap();
    let args = "--batch . --license CC0 --size-m 1.25e-5 --height-scale-m 1e-8 --out o --format";
    assert!(distill_ok(&dir, &format!("{args} json")).contains("\"size_m\": 0.0000125,"));
    assert!(distill_ok(&dir, &format!("{args} md")).contains("| `a` | 0.0000125 | "));
    let p = from_mstat(&fs::read_to_string(dir.join("o/a.mstat")).unwrap()).unwrap();
    assert_eq!(p.size_m, 1.25e-5);
}

#[test]
fn names_that_make_the_same_file_are_refused() {
    let dir = folder("clash");
    let base = Job { license: "CC0".into(), ..Job::default() };
    for (a, b, file) in
        [("oak bark", "Oak_Bark", "Oak_Bark"), ("山", "川", "unnamed"), ("a", "b", "")]
    {
        let list = format!("[{{\"name\": \"{a}\"}}, {{\"name\": \"{b}\"}}]");
        fs::write(dir.join("manifest.json"), list).unwrap();
        let why = format!("'{a}' and '{b}' would both be written to {file}.mstat");
        assert_eq!(jobs(&dir, &base).err(), (!file.is_empty()).then_some(why));
    }
}

#[test]
fn directx_normal_maps_are_turned_round() {
    let dir = folder("directx");
    let ripple = |x: usize, y: usize| normal(0.2, 0.3 + (TAU * (x + 2 * y) as f64 / 16.0).cos());
    let flipped = |x, y| {
        let [r, g, b] = ripple(x, y);
        [r, 1.0 - g, b]
    };
    for (name, file) in [("a_nor_gl", ppm(16, ripple)), ("a_NormalDX", ppm(16, flipped))] {
        fs::write(dir.join(name).with_extension("ppm"), file).unwrap();
    }
    let run = |file: &str| {
        let job = Job { normal: Some(dir.join(file)), license: "CC0".into(), ..Job::default() };
        job.run().unwrap()
    };
    let (gl, dx) = (run("a_nor_gl.ppm"), run("a_NormalDX.ppm"));
    assert!(gl.azimuth_hist.iter().zip(dx.azimuth_hist).all(|(a, b)| (a - b).abs() < 0.01));
    assert!((gl.slope_skew - dx.slope_skew).abs() < 0.01);
    let turned = |p: &Profile| p.notes.iter().any(|n| n.starts_with("DirectX"));
    assert!(turned(&dx) && !turned(&gl));
    for (name, dx) in [
        ("a_nor_dx_1k.ppm", true),
        ("a_Normal_DirectX.ppm", true),
        ("a_normal-dx.ppm", true),
        ("tilted_dx.ppm", true),
        ("dx_normal_idx_2.ppm", false),
    ] {
        fs::copy(dir.join("a_NormalDX.ppm"), dir.join(name)).unwrap();
        assert_eq!(turned(&run(name)), dx, "{name}");
    }
}

/// It is measured, but its directions are those of the lean.
#[test]
fn a_normal_map_that_leans_as_a_whole_is_reported() {
    let dir = folder("leans");
    // The same row of vectors four times.
    let rows = |row: &[[f64; 2]]| {
        let texel = |[x, y]: &[f64; 2]| [*x, *y, 1.0].map(|c| (c as f32).to_le_bytes()).concat();
        let head = format!("PF {} 4 -1\n", row.len()).into_bytes();
        [head, row.iter().flat_map(texel).collect::<Vec<u8>>().repeat(4)].concat()
    };
    let run = |name: &str, file: Vec<u8>| {
        fs::write(dir.join(name), file).unwrap();
        distill(&dir, &format!("--normal {name} --max-dim 16 --license CC0"))
    };
    let slope = |degrees: f64| -degrees.to_radians().tan();
    let siding = [[102, 128, 253].repeat(127), vec![255, 128, 133]].concat();
    for (file, by) in [
        // All of it to one side, by more than a degree or less.
        (rows(&[[slope(1.1), 0.0]]), "1.1"),
        (rows(&[[slope(0.9), 0.0]]), ""),
        (rows(&[[0.0, slope(30.0)]]), "30.0"),
        // A quarter of it: that side is 5/3 of the other one.
        (rows(&[[-0.1, 0.0], [0.17, 0.0]]), "2.0"),
        (rows(&[[-0.1, 0.0], [0.16, 0.0]]), ""),
        // Siding is as good as level: its short steep sides make up for the long ones, but only if
        // one adds up slopes, however steep, and does so before the map is halved.
        (rows(&[&[[-0.2, 0.0]; 31][..], &[[5.7, 0.0]]].concat()), ""),
        (rows(&[&[[-0.04, 0.0]; 31][..], &[[0.74, 0.0]]].concat()), ""),
        // It has to climb by a third of what its mean normal is off.
        (rows(&[&[[-0.2, 0.0]; 31][..], &[[4.5, 0.0]]].concat()), "8.8"),
        (rows(&[&[[-0.2, 0.0]; 31][..], &[[4.6, 0.0]]].concat()), ""),
        (rows(&[&[[-0.2, 0.0]; 127][..], &[[25.4, 0.0]]].concat()), ""),
        (rows(&[&[[-1.0, 0.0]; 99][..], &[[99.0, 0.0]]].concat()), ""),
        // In 8 bits it seems to climb, by 1.2 degrees here.
        (netpbm("P6", 128, 1, 255, siding), ""),
        // One wall: the ground climbs by 4 degrees, but the mean normal is off by less than one.
        (rows(&[&[[0.0, 0.0]; 79][..], &[[-5.6, 0.0]]].concat()), ""),
        // The colour for level ground is half a step off.
        (netpbm("P6", 1, 1, 255, [128, 128, 255]), ""),
    ] {
        let (code, out, err) = run("n.pfm", file);
        let said = format!(
            "normal_map_leans (n.pfm): by {by} degrees as a whole; unless the surface leans as \
             much, directions are off\n"
        );
        let leans = !by.is_empty();
        let warning = if leans { format!("WARNING: sample: {said}") } else { "".into() };
        assert_eq!((code, err), (0, warning));
        assert_eq!(out.contains(&format!("\n# warning: {said}")), leans, "{out}");
    }
    // One that is still in sRGB leans because of that.
    let (_, _, err) = run("n.ppm", ppm(4, |_, _| [0.5, 0.5, 1.0].map(to_srgb)));
    assert!(err.contains("likely_srgb") && err.lines().count() == 1, "{err}");
}

#[test]
fn of_two_files_for_a_map_the_better_one_counts() {
    // Each before those after it, whatever the material is called.
    let kinds = [
        "PFM", "raw", "f32", "csv", "tif", "tiff", "pgm", "ppm", "pnm", "png", "bmp", "jpg",
        "jpeg", "webp", "bin", "EXR",
    ];
    let base = Job { license: "CC0".into(), ..Job::default() };
    for (i, pair) in kinds.windows(2).enumerate() {
        let dir = folder(&format!("better{i}"));
        let [better, worse] = [("z", pair[0]), ("a", pair[1])]
            .map(|(name, kind)| Path::new("rock").join(format!("{name}_height.{kind}")));
        fs::create_dir(dir.join("rock")).unwrap();
        fs::write(dir.join(&better), "").unwrap();
        fs::write(dir.join(&worse), "").unwrap();
        let found = jobs(&dir, &base).unwrap();
        assert_eq!(found[0].height, Some(dir.join(&better)));
        // That OpenEXR cannot be read does not matter then.
        let said = format!("{} passed over: {} is used", worse.display(), better.display());
        assert_eq!(found[0].warnings, if pair[1] == "EXR" { vec![] } else { vec![said] });
    }

    // An old copy can come first by its name. Two normal maps side by side, one of them for
    // DirectX, are the same.
    let dir = folder("copies");
    let [old, new] = [Path::new("rock").join("_old"), "rock".into()]
        .map(|place| ["height", "nor_dx", "nor_gl"].map(|map| place.join(format!("r_{map}.png"))));
    fs::create_dir_all(dir.join("rock/_old")).unwrap();
    for file in old.iter().chain(&new) {
        fs::write(dir.join(file), "").unwrap();
    }
    let found = jobs(&dir, &base).unwrap();
    assert_eq!(found[0].height, Some(dir.join(&old[0])));
    assert_eq!(found[0].normal, Some(dir.join(&old[1])));
    let [height, dx, gl] = &new;
    let said = [(height, &old[0]), (dx, &old[1]), (gl, &old[1])]
        .map(|(file, used)| format!("{} passed over: {} is used", file.display(), used.display()));
    assert_eq!(found[0].warnings, said);

    // One material of these files with this in them: which are used, and what is said.
    let pick = |test: &str, raw_size: RawSize, files: &[(&str, &str)]| {
        let dir = folder(test);
        for (file, text) in files {
            fs::write(dir.join(file), text).unwrap();
        }
        let found = jobs(&dir, &Job { raw_size, ..base.clone() }).unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        let used = [&found[0].height, &found[0].normal, &found[0].rough].map(|path| {
            let file = path.iter().find_map(|path| path.file_name());
            file.unwrap_or_default().to_string_lossy().into_owned()
        });
        (used, found[0].warnings.clone())
    };
    let none = (None, None);
    // They are the same but for that word, and no other maps are.
    let maps = [
        "r_height.csv",
        "r_height_dx.png",
        "r_nor_dx_1k.jpg",
        "r_nor_dx_1k.png",
        "r_nor_gl_1k.jpg",
        "r_nor_gl_4k.jpg",
    ];
    let (used, warnings) = pick("twins", none, &maps.map(|file| (file, "1")));
    assert_eq!(used, ["r_height.csv", "r_nor_dx_1k.png", ""]);
    let named = warnings.iter().map(|text| text.split_once(" passed over: ").unwrap().0);
    let named: Vec<&str> = named.collect();
    assert_eq!(named, ["r_height_dx.png", "r_nor_dx_1k.jpg", "r_nor_gl_4k.jpg"]);
    // With a size a `bin` is a RAW file, without one it may be a mesh.
    let files = [("r_height.bin", ""), ("r_height.csv", "")];
    for (size, used) in [
        ((Some(2), Some(2)), "r_height.bin"),
        ((Some(2), None), "r_height.csv"),
        (none, "r_height.csv"),
    ] {
        assert_eq!(pick("sized", size, &files).0[0], used, "{size:?}");
    }
    // A table whose name goes on has to hold a map, or gives way to other files.
    let rows = |row: &str, n: usize| vec![row; n].join("\n");
    let (map, small) = (rows("1,2,1,2,1,2,1,2", 8), rows("1,2,1,2,1,2,1,2", 7));
    let (narrow, percent) = (rows("1,2,1,2,1,2,1", 8), rows("10,20,10,20,10,20,10,20", 8));
    let list = "Sa,Sq\n1,2".to_string();
    let (words, few) = ("'Sa' is not a number", "8x7 numbers are too few for a map");
    let above = "roughness goes from 0 to 1, but more than a tenth of this map is above 2: divide \
                 it by the number that stands for 1, such as 100, 255 or 65535";
    for (table, text, picture, why) in [
        ("r_height_stats.csv", &list, "r_height.png", words),
        ("r_height_stats.csv", &small, "r_height.png", few),
        ("r_height_stats.csv", &narrow, "r_height.png", "7x8 numbers are too few for a map"),
        ("r_height_data.csv", &map, "r_height.png", ""),
        ("r_height_data.csv", &percent, "r_height.png", ""),
        ("r_rough_data.csv", &map, "r_rough.png", ""),
        ("r_rough_data.csv", &percent, "r_rough.png", above),
        ("r_height_4k.csv", &list, "r_height_1k.png", words),
        ("r_height2.csv", &small, "r_height.png", few),
        ("r_height统计.csv", &list, "r_height.png", words),
        ("r_height_stats.csv", &small, "r_height.exr", few),
        // One that is called like the map is taken for it, and so are other files.
        ("r_height.csv", &list, "r_height.png", ""),
        ("r_HeightMap.csv", &small, "r_height.png", ""),
        ("r_height_stats.pgm", &list, "r_height.png", ""),
    ] {
        let (used, warnings) = pick("table", none, &[(table, text.as_str()), (picture, "")]);
        let (kept, other) = if why.is_empty() { (table, picture) } else { (picture, table) };
        assert_eq!(used.concat(), kept, "{table} {picture}");
        let why = if why.is_empty() { format!("{table} is used") } else { why.into() };
        assert_eq!(warnings, [format!("{other} passed over: {why}")]);
    }
    // If no height map can be read, the normal map has to do.
    let check = |files: &[(&str, &str)], used: [&str; 3], said: &[&str]| {
        let (found, warnings) = pick("lost", none, files);
        assert_eq!(found, used);
        assert_eq!(warnings, said);
    };
    let table = ("r_height_stats.csv", small.as_str());
    let said = [
        "r_height_stats.csv passed over: 8x7 numbers are too few for a map",
        "r_height.exr passed over: OpenEXR pictures cannot be read",
    ];
    check(&[("r_height.exr", ""), table, ("r_nor_gl.png", "")], ["", "r_nor_gl.png", ""], &said);
    let said = [
        "r_height_stats.csv passed over: 8x7 numbers are too few for a map",
        "r_rough_b.csv passed over: 8x7 numbers are too few for a map",
    ];
    let rough = ("r_rough_b.csv", small.as_str());
    check(&[table, ("r_nor_gl.png", ""), rough], ["", "r_nor_gl.png", ""], &said);
    // Without one, a line or a few numbers have to.
    let files = [
        ("r_height_a.csv", list.as_str()),
        ("r_height_b.csv", small.as_str()),
        ("r_height_c.csv", small.as_str()),
        ("r_nor_gl.exr", ""),
        rough,
    ];
    let said = [
        "r_height_b.csv is used, but 8x7 numbers are too few for a map",
        "r_height_a.csv passed over: 'Sa' is not a number",
        "r_height_c.csv passed over: 8x7 numbers are too few for a map",
        "r_nor_gl.exr passed over: OpenEXR pictures cannot be read",
        "r_rough_b.csv is used, but 8x7 numbers are too few for a map",
    ];
    check(&files, ["r_height_b.csv", "", "r_rough_b.csv"], &said);
    // Else the material is left to fail, if possible on a picture that has to be converted.
    let said = [
        "r_nor_gl.exr passed over: OpenEXR pictures cannot be read",
        "r_rough.exr passed over: OpenEXR pictures cannot be read",
    ];
    let pictures = [("r_height.exr", ""), ("r_nor_gl.exr", ""), ("r_rough.exr", "")];
    check(&pictures, ["r_height.exr", "", ""], &said);
    let normals = ("r_normals.csv", map.as_str());
    let said = [
        "r_height_stats.csv passed over: 8x7 numbers are too few for a map",
        "r_normals.csv passed over: normals cannot be read from a CSV",
        "r_rough_b.csv passed over: 8x7 numbers are too few for a map",
    ];
    check(&[("r_height.exr", ""), table, normals, rough], ["r_height.exr", "", ""], &said);
    let said = [
        "r_height_a.csv passed over: 'Sa' is not a number",
        "r_normals.csv passed over: normals cannot be read from a CSV",
    ];
    check(&[files[0], ("r_nor_gl.exr", ""), normals], ["", "r_nor_gl.exr", ""], &said);
    let said = ["r_height_b.csv passed over: 'Sa' is not a number"];
    check(&[files[0], ("r_height_b.csv", list.as_str())], ["r_height_a.csv", "", ""], &said);
    // No table holds normals. It is named where it belongs, whatever the material is called.
    for (picture, table) in [
        ("old_rough_b_height.png", "old_rough_b_normal_z.csv"),
        ("groove_depth_5um_nor_gl.png", "groove_depth_5um_normals.csv"),
        ("load_normal_2_height.csv", "load_normal_2_stats.csv"),
        ("r_height.png", "r_norm.csv"),
        ("r_height.png", "r_height_normals.csv"),
    ] {
        let (used, warnings) = pick("normals", none, &[(picture, ""), (table, map.as_str())]);
        assert_eq!(used.concat(), picture);
        assert_eq!(warnings, [format!("{table} passed over: normals cannot be read from a CSV")]);
    }
    let dir = folder("alike");
    fs::create_dir(dir.join("S12_b")).unwrap();
    for file in [
        "S12_height.png",
        "S12_b/S12_height.png",
        "S12_b/S12_normals.csv",
        "S12_c_height.png",
        "S12_c_normals.csv",
    ] {
        fs::write(dir.join(file), "").unwrap();
    }
    let found = jobs(&dir, &base).unwrap();
    let said: Vec<_> = found.iter().map(|job| (job.name.as_str(), job.warnings.len())).collect();
    assert_eq!(said, [("S12", 0), ("S12_b", 1), ("S12_c", 1)]);
}

#[test]
fn a_name_says_what_a_map_holds() {
    // Materials whose own names hold such words.
    let dir = folder("words");
    let materials = [
        "Metal_Plates",
        "cedar_roughsawn",
        "cerna_z\u{30c}ula",
        "green_rough_planks",
        "japanese_zelkova_bark",
        "marmur_złoty",
        "shop_display",
        "stucco_RoughTexture",
        "wall_north",
    ];
    for name in materials {
        for map in ["ao", "arm", "diff", "disp", "metal", "nor_gl", "rough"] {
            fs::create_dir_all(dir.join(name)).unwrap();
            fs::write(dir.join(name).join(format!("{name}_{map}_1k.png")), "").unwrap();
            fs::write(dir.join(format!("loose_{name}_{map}_1k.png")), "").unwrap();
        }
    }
    let base = Job { license: "CC0".into(), ..Job::default() };
    let found = jobs(&dir, &base).unwrap();
    assert_eq!(found.len(), 2 * materials.len());
    for job in found {
        let maps = [(&job.height, "disp"), (&job.normal, "nor_gl"), (&job.rough, "rough")];
        for (path, map) in maps {
            let file = path.as_ref().unwrap().file_name().unwrap().to_string_lossy();
            assert_eq!(file, format!("{}_{map}_1k.png", job.name));
        }
    }
    // What follows may say anything else. 0 is a height map, 1 a normal map, 2 a roughness map.
    let alone = [
        ("S12_height_z10um.csv", "S12", 0),
        ("Slate_ROUGHNESS_2K_METALNESS.png", "Slate", 2),
        ("_z.csv", "_z", 0),
        ("area_height_diff.csv", "area", 0),
        ("bowl_Z2.csv", "bowl", 0),
        ("cliff_NormalGL_height.png", "cliff", 1),
        ("dry_depth_rough.png", "dry_depth", 2),
        ("dune_depthµm.csv", "dune", 0),
        ("fen_height_norm.csv", "fen", 0),
        ("fender_normals.csv", "fender", 1),
        ("fog_normal_z.csv", "fog", 1),
        ("groove_depth_5um_normals.csv", "groove_depth_5um", 1),
        ("kerb_displace.png", "kerb", 0),
        ("load_normal_2_height.csv", "load_normal_2", 0),
        ("mesa_depth_2k_norm.csv", "mesa", 0),
        ("old_rough_disp_1k.png", "old_rough", 0),
        ("panel_rough_zinc.png", "panel", 2),
        ("pin_height_normalized.csv", "pin", 0),
        ("site_height_aoi_3.csv", "site", 0),
        ("slab_rough_norm.csv", "slab", 2),
        ("tile_rough_north_2.png", "tile", 2),
        ("urn_NORM.jpg", "urn", 1),
        ("vase_NormalDX.jpg", "vase", 1),
        ("wall_nrml.png", "wall", 1),
        ("weld_depth_metal_01.csv", "weld", 0),
        ("wool_Displacement_base.csv", "wool", 0),
        ("yard_NormalTexture法线.png", "yard", 1),
        ("yew_DisplacementMap.png", "yew", 0),
        ("zinc_z_norm.csv", "zinc", 0),
    ];
    let dir = folder("alone");
    let none = [
        "old_rough_BaseColorMap.png",
        "old_rough_brick_normal_z.csv",
        "red_zinc.png",
        "rough_north.png",
    ];
    for file in alone.iter().map(|(file, ..)| file).chain(&none) {
        fs::write(dir.join(file), "").unwrap();
    }
    let found = jobs(&dir, &base).unwrap();
    assert_eq!(found.len(), alone.len());
    for (job, (file, name, map)) in found.iter().zip(alone) {
        let maps = [&job.height, &job.normal, &job.rough].map(|m| m.is_some());
        assert_eq!((job.name.as_str(), maps), (name, [0, 1, 2].map(|i| i == map)), "{file}");
    }
}

#[test]
fn walls_end_at_a_slope_of_20() {
    // Where `micro_stats` stops. Two walls, each two texels wide.
    let p = height_only("wall", 1.0, &grid(16, |x, _| (x / 8) as f64 * 1000.0));
    assert!((p.slope_mean - 20.0 * 4.0 / 16.0).abs() < 1e-3, "{p:?}");
}

#[test]
fn heights_come_back_from_their_normals() {
    // Narrow ridges along both axes on a wide hill: turned upside down, most of it would lie high.
    // A side of a few texels is too short for one.
    let wave = |i: usize, n: usize| if n < 8 { 1.0 } else { (TAU * i as f64 / n as f64).cos() };
    for (w, h) in [(64, 64), (200, 200), (96, 64), (75, 129), (3, 400), (300, 2)] {
        let at = |i: usize| {
            let (x, y) = (wave(i % w, w), wave(i / w, h));
            0.02 * (3.0 * (x - 1.0)).exp() + 0.03 * (3.0 * (y - 1.0)).exp()
        };
        let height = Grid { w, h, d: (0..w * h).map(at).collect() };
        let texel = 1.0 / w as f64;
        let slope = |i: usize, j: usize| (height.d[i] - height.d[j]) / (2.0 * texel);
        let lean = |i: usize| {
            let (x, y) = (i % w, i / w);
            let sx = slope(y * w + (x + 1) % w, y * w + (x + w - 1) % w);
            let sy = slope((y + h - 1) % h * w + x, (y + 1) % h * w + x);
            [-sx, -sy, 1.0]
        };
        let normal = Grid { w, h, d: (0..w * h).map(lean).collect() };
        let [want, got] = [(Some(&height), None), (None, Some(&normal))]
            .map(|(height, normal)| measure("x", 1.0, height, normal, None).unwrap());
        assert!((want.slope_std - got.slope_std).abs() < 1e-9, "{w}x{h}: {want:?}\n{got:?}");
        for (a, b) in want.relief_quantiles.iter().zip(got.relief_quantiles) {
            assert!((a - b).abs() < 0.01, "{w}x{h}: {want:?}\n{got:?}");
        }
        for (a, b) in want.octave_slope_var.iter().zip(got.octave_slope_var) {
            assert!((a - b).abs() <= 0.05 * a, "{w}x{h}: {want:?}\n{got:?}");
        }
    }
}

#[test]
fn texels_are_square() {
    // The same waves run along the long side and along the short one.
    let wave = |i: usize| 0.01 * (TAU * i as f64 / 16.0).sin();
    let along = |f: fn(usize) -> usize| {
        let d = (0..64 * 32).map(|i| wave(f(i))).collect();
        height_only("x", 1.0, &Grid { w: 64, h: 32, d })
    };
    let (x, y) = (along(|i| i % 64), along(|i| i / 64));
    assert!((x.slope_std - y.slope_std).abs() < 1e-12 && x.slope_std > 0.1, "{x:?}\n{y:?}");
    assert!((x.octave_slope_var[1] - y.octave_slope_var[1]).abs() < 1e-12);
}

/// Such slopes lie on the edge of two directions, so both sides need the same texel to the last
/// digit.
#[test]
fn grooves_at_45_degrees_keep_their_direction_at_any_size() {
    for (w, h) in [(48, 48), (80, 64)] {
        let d = (0..w * h).map(|i| f64::from((i % w + h - i / w) % 16 < 5) * 1e-3).collect();
        let grooves = Grid { w, h, d };
        for size_m in [0.05, 0.1, 1.0] {
            let a = height_only("grooves", size_m, &grooves).azimuth_hist;
            assert!((a[2] - 0.5).abs() + (a[10] - 0.5).abs() < 1e-9, "{w}x{h} {size_m}: {a:?}");
        }
    }
}
