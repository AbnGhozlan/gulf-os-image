use image::imageops::{blur, resize, FilterType};
use image::{Rgb, RgbImage};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process;

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const BLUR_WIDTH: u32 = 640;
const BLUR_HEIGHT: u32 = 360;
const BLUR_SIGMA: f32 = 18.0;

#[inline]
fn ign(x: u32, y: u32) -> f32 {
    let v = 0.06711056_f32 * x as f32 + 0.00583715_f32 * y as f32;
    (52.9829189_f32 * v.fract()).fract()
}

#[inline]
fn triangular_dither(x: u32, y: u32, seed: u32) -> f32 {
    let n1 = ign(x.wrapping_add(seed), y.wrapping_add(seed.wrapping_mul(3)));
    let n2 = ign(
        x.wrapping_add(seed.wrapping_add(17)),
        y.wrapping_add(seed.wrapping_add(31)),
    );
    (n1 + n2 - 1.0) * 0.75
}

#[inline]
fn to_u8_dithered(val: f32, dither: f32) -> u8 {
    (val + dither).clamp(0.0, 255.0).round() as u8
}

fn generate_base_wallpaper() -> RgbImage {
    let mut img = RgbImage::new(WIDTH, HEIGHT);
    let w_max = (WIDTH - 1) as f32;
    let h_max = (HEIGHT - 1) as f32;

    for (x, y, pixel) in img.enumerate_pixels_mut() {
        let u = x as f32 / w_max;
        let v = y as f32 / h_max;

        // Deep navy base gradient (#060d19 -> #0b1930)
        let base_t = (0.55 * v + 0.45 * (1.0 - (u - 0.5).abs() * 1.4)).clamp(0.0, 1.0);
        let mut r = 6.0 + (11.0 - 6.0) * base_t;
        let mut g = 13.0 + (25.0 - 13.0) * base_t;
        let mut b = 25.0 + (48.0 - 25.0) * base_t;

        // Primary emerald aurora wave (#10b981) sweeping across upper-mid sky
        let wave1_center = 0.34 + 0.11 * (u * 3.8 + 0.4).sin() + 0.04 * (u * 7.2 - 0.6).cos();
        let wave1_dist = (v - wave1_center) / 0.14;
        let wave1_env = (-((u - 0.42) / 0.52).powi(2)).exp();
        let wave1 = (-wave1_dist * wave1_dist).exp() * wave1_env * 0.34;

        // Secondary emerald ribbon for layered atmospheric depth
        let wave2_center = 0.24 + 0.08 * (u * 2.9 - 1.1).sin();
        let wave2_dist = (v - wave2_center) / 0.11;
        let wave2_env = (-((u - 0.26) / 0.42).powi(2)).exp();
        let wave2 = (-wave2_dist * wave2_dist).exp() * wave2_env * 0.22;

        let emerald = wave1 + wave2;
        r += 16.0 * emerald;
        g += 185.0 * emerald;
        b += 129.0 * emerald;

        // Soft teal atmospheric glow (#0d9488 / #14b8a6)
        let dx1 = (u - 0.68) * 1.35;
        let dy1 = v - 0.36;
        let teal1 = (-(dx1 * dx1 + dy1 * dy1) / 0.22).exp() * 0.26;

        let dx2 = (u - 0.22) * 1.25;
        let dy2 = v - 0.48;
        let teal2 = (-(dx2 * dx2 + dy2 * dy2) / 0.20).exp() * 0.16;

        let teal = teal1 + teal2;
        r += 15.0 * teal;
        g += 158.0 * teal;
        b += 146.0 * teal;

        // Warm gold horizon accent (#d4af37)
        let horizon_curve = 0.84 - 0.045 * (u * std::f32::consts::PI).sin();
        let h_dist = (v - horizon_curve) / 0.12;
        let h_env = (-((u - 0.56) / 0.48).powi(2)).exp();
        let gold_band = (-h_dist * h_dist).exp() * h_env * 0.26;

        let gdx = (u - 0.78) * 1.3;
        let gdy = (v - 0.82) * 1.6;
        let gold_glow = (-(gdx * gdx + gdy * gdy) / 0.18).exp() * 0.18;

        let gold = gold_band + gold_glow;
        r += 212.0 * gold;
        g += 175.0 * gold;
        b += 55.0 * gold;

        // Subtle top-to-bottom depth polish
        let zenith_dim = 1.0 - 0.14 * (1.0 - v).powi(2);
        r *= zenith_dim;
        g *= zenith_dim;
        b *= zenith_dim;

        let d_r = triangular_dither(x, y, 0);
        let d_g = triangular_dither(x, y, 13);
        let d_b = triangular_dither(x, y, 29);

        *pixel = Rgb([
            to_u8_dithered(r, d_r),
            to_u8_dithered(g, d_g),
            to_u8_dithered(b, d_b),
        ]);
    }

    img
}

fn generate_blurred_wallpaper(base: &RgbImage) -> RgbImage {
    let small = resize(base, BLUR_WIDTH, BLUR_HEIGHT, FilterType::Triangle);
    let blurred_small = blur(&small, BLUR_SIGMA);
    let mut blurred = resize(&blurred_small, WIDTH, HEIGHT, FilterType::CatmullRom);

    let w_max = (WIDTH - 1) as f32;
    let h_max = (HEIGHT - 1) as f32;

    for (x, y, pixel) in blurred.enumerate_pixels_mut() {
        let u = x as f32 / w_max;
        let v = y as f32 / h_max;

        // Subtle radial vignette so the floating login elements stand out cleanly
        let dx = (u - 0.5) * 1.45;
        let dy = (v - 0.48) * 1.35;
        let dist_sq = (dx * dx + dy * dy).clamp(0.0, 1.4);
        let vignette = (1.0 - 0.24 * dist_sq).clamp(0.62, 1.0);

        let d_r = triangular_dither(x, y, 7);
        let d_g = triangular_dither(x, y, 19);
        let d_b = triangular_dither(x, y, 37);

        let Rgb([pr, pg, pb]) = *pixel;
        *pixel = Rgb([
            to_u8_dithered(pr as f32 * vignette, d_r),
            to_u8_dithered(pg as f32 * vignette, d_g),
            to_u8_dithered(pb as f32 * vignette, d_b),
        ]);
    }

    blurred
}

fn main() {
    let out_dir = match env::args().nth(1) {
        Some(dir) => PathBuf::from(dir),
        None => {
            eprintln!("Usage: gen-wallpaper <output-directory>");
            process::exit(1);
        }
    };

    if let Err(err) = fs::create_dir_all(&out_dir) {
        eprintln!(
            "Failed to create output directory '{}': {}",
            out_dir.display(),
            err
        );
        process::exit(1);
    }

    let wallpaper = generate_base_wallpaper();
    let sharp_path = out_dir.join("wallpaper.png");
    if let Err(err) = wallpaper.save(&sharp_path) {
        eprintln!("Failed to save '{}': {}", sharp_path.display(), err);
        process::exit(1);
    }

    let blurred = generate_blurred_wallpaper(&wallpaper);
    let blur_path = out_dir.join("wallpaper-blur.png");
    if let Err(err) = blurred.save(&blur_path) {
        eprintln!("Failed to save '{}': {}", blur_path.display(), err);
        process::exit(1);
    }

    println!(
        "Generated {} and {}",
        sharp_path.display(),
        blur_path.display()
    );
}
