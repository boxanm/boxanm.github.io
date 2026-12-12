//! Photo pipeline. For every image in `assets/gallery/`, and for the profile
//! photo `assets/profile.{jpeg,jpg,png}` (about page), it produces:
//!
//! - resized **AVIF** and **JPEG** copies in `target/web-gallery/`. The JPEG is
//!   the fallback for browsers without AVIF. The Trunk post-build hook (see
//!   `Trunk.toml`) copies them to `dist/gallery/`. Re-encoding drops all
//!   metadata (camera, date, GPS), and the original files are never published;
//! - a tiny RGB thumbnail compiled into the wasm. The site draws it as terminal
//!   characters immediately, while the real photo loads;
//! - `$OUT_DIR/photos.rs`: the gallery photos (`PHOTOS`) and the profile photo
//!   (`PROFILE`, `None` without one) the site is compiled with.
//!
//! Variant file names contain a hash of the source file and of the encoder
//! settings, so browsers and CDNs can cache them forever. A photo is only
//! re-encoded when it (or a setting below) changes.

use std::{
    collections::HashSet,
    env,
    fmt::Write as _,
    fs,
    io::BufWriter,
    path::{Path, PathBuf},
};

use image::{
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageReader, RgbImage,
    codecs::{avif::AvifEncoder, jpeg::JpegEncoder},
    imageops::{self, FilterType},
};

/// Widths (px) of the generated variants. Photos are never upscaled: a photo
/// narrower than the largest step gets its own width as the largest variant.
const WIDTHS: [u32; 5] = [480, 800, 1200, 1800, 2560];
const AVIF_QUALITY: f32 = 60.0;
/// 1 (slowest, smallest files) to 10 (fastest).
const AVIF_SPEED: u8 = 6;
const JPEG_QUALITY: u8 = 80;
/// Longest side of the embedded thumbnail, in pixels (3 bytes each).
const THUMB_MAX: u32 = 48;

fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=build.rs");

    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let src_dir = root.join("assets/gallery");
    let web_dir = root.join("target/web-gallery");
    // The variants are only needed for the website itself, not for host-side
    // `cargo test` / `cargo clippy`, which only need the thumbnails.
    let encode = env::var("TARGET").is_ok_and(|t| t.starts_with("wasm32"));

    let mut sources: Vec<PathBuf> = fs::read_dir(&src_dir)
        .map(|dir| {
            dir.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| is_image(p))
                .collect()
        })
        .unwrap_or_default();
    sources.sort();

    let mut code = String::from("pub const PHOTOS: &[PhotoData] = &[\n");
    let mut produced = HashSet::new();
    if encode {
        fs::create_dir_all(&web_dir).expect("create target/web-gallery");
    }
    let mut photo =
        |path: &Path| process(path, &out_dir, encode.then_some(&web_dir), &mut produced);

    for path in &sources {
        if let Some(data) = photo(path) {
            writeln!(code, "    {data},").unwrap();
        }
    }
    code.push_str("];\n");

    let profile = ["jpeg", "jpg", "png"]
        .iter()
        .map(|ext| root.join(format!("assets/profile.{ext}")))
        .find(|p| p.is_file());
    match profile.as_deref().and_then(&mut photo) {
        Some(data) => writeln!(code, "pub const PROFILE: Option<PhotoData> = Some({data});"),
        None => writeln!(code, "pub const PROFILE: Option<PhotoData> = None;"),
    }
    .unwrap();
    fs::write(out_dir.join("photos.rs"), code).expect("write photos.rs");

    // Drop variants of photos that were removed or changed.
    if encode && let Ok(dir) = fs::read_dir(&web_dir) {
        for entry in dir.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !produced.contains(&name) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

/// Writes the variants of one photo (into `web_dir`, if given) and its
/// thumbnail, and returns its `PhotoData { .. }` literal. `None` (with a
/// build warning) if the file cannot be read.
fn process(
    path: &Path,
    out_dir: &Path,
    web_dir: Option<&PathBuf>,
    produced: &mut HashSet<String>,
) -> Option<String> {
    let settings = format!("{WIDTHS:?}/{AVIF_QUALITY}/{AVIF_SPEED}/{JPEG_QUALITY}");
    let file = path.file_name().unwrap().to_string_lossy().into_owned();
    let bytes = fs::read(path)
        .map_err(|e| println!("cargo:warning=photos: cannot read {file}: {e}"))
        .ok()?;
    let hash = fnv1a(&bytes) ^ fnv1a(settings.as_bytes()).rotate_left(1);
    let stem = format!("{}-{:08x}", slug(path), hash as u32);

    let rgb = decode_upright(path)
        .map_err(|e| println!("cargo:warning=photos: cannot decode {file}: {e}"))
        .ok()?;
    let (w, h) = rgb.dimensions();
    let widths = variant_widths(w);

    if let Some(web_dir) = web_dir {
        write_variants(&rgb, web_dir, &stem, &widths, produced);
    }

    let (tw, th) = fit_within(w, h, THUMB_MAX);
    let thumb = imageops::thumbnail(&rgb, tw, th);
    let thumb_path = out_dir.join(format!("thumb-{stem}.rgb"));
    fs::write(&thumb_path, thumb.as_raw()).expect("write thumbnail");

    Some(format!(
        "PhotoData {{ file: {file:?}, stem: {stem:?}, width: {w}, height: {h}, \
         widths: &{widths:?}, thumb_w: {tw}, thumb_h: {th}, thumb: include_bytes!({thumb_path:?}) }}"
    ))
}

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png"))
}

/// Lower-case file stem with anything but `[a-z0-9_-]` replaced by `-`.
fn slug(path: &Path) -> String {
    path.file_stem()
        .unwrap()
        .to_string_lossy()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Decodes the image and applies its EXIF orientation (phones store rotated
/// pixels plus an orientation tag).
fn decode_upright(path: &Path) -> image::ImageResult<RgbImage> {
    let mut decoder = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    Ok(img.to_rgb8())
}

fn variant_widths(w: u32) -> Vec<u32> {
    let top = w.min(WIDTHS[WIDTHS.len() - 1]);
    let mut widths: Vec<u32> = WIDTHS.iter().copied().filter(|&s| s < top).collect();
    widths.push(top);
    widths
}

fn fit_within(w: u32, h: u32, max: u32) -> (u32, u32) {
    if w >= h {
        (
            max.min(w),
            ((h as f64 * max as f64 / w as f64).round() as u32).clamp(1, h),
        )
    } else {
        (
            ((w as f64 * max as f64 / h as f64).round() as u32).clamp(1, w),
            max.min(h),
        )
    }
}

/// Encodes every missing variant, largest first, each resized from the
/// previous one (cheaper than resizing the full photo every time).
fn write_variants(
    src: &RgbImage,
    dir: &Path,
    stem: &str,
    widths: &[u32],
    produced: &mut HashSet<String>,
) {
    let name = |w: u32, ext: &str| format!("{stem}-{w}.{ext}");
    for &w in widths {
        produced.insert(name(w, "avif"));
        produced.insert(name(w, "jpg"));
    }
    let missing = |w: u32| {
        ["avif", "jpg"]
            .iter()
            .any(|ext| !dir.join(name(w, ext)).exists())
    };
    if !widths.iter().any(|&w| missing(w)) {
        return;
    }

    let mut current: Option<RgbImage> = None;
    for &w in widths.iter().rev() {
        let base = current.as_ref().unwrap_or(src);
        let h = ((src.height() as f64 * w as f64 / src.width() as f64).round() as u32).max(1);
        let img = if base.width() == w {
            base.clone()
        } else {
            imageops::resize(base, w, h, FilterType::Lanczos3)
        };
        if missing(w) {
            encode_to(dir, &name(w, "avif"), |out| {
                AvifEncoder::new_with_speed_quality(out, AVIF_SPEED, AVIF_QUALITY as u8)
                    .write_image(img.as_raw(), w, h, ExtendedColorType::Rgb8)
            });
            encode_to(dir, &name(w, "jpg"), |out| {
                JpegEncoder::new_with_quality(out, JPEG_QUALITY).write_image(
                    img.as_raw(),
                    w,
                    h,
                    ExtendedColorType::Rgb8,
                )
            });
        }
        current = Some(img);
    }
}

/// Writes to a temporary file first, so an interrupted build never leaves a
/// truncated image behind under its final name.
fn encode_to(
    dir: &Path,
    name: &str,
    encode: impl FnOnce(&mut BufWriter<fs::File>) -> image::ImageResult<()>,
) {
    let tmp = dir.join(format!(".{name}.tmp"));
    let result = fs::File::create(&tmp)
        .map_err(image::ImageError::IoError)
        .and_then(|f| {
            let mut out = BufWriter::new(f);
            encode(&mut out)?;
            out.into_inner()
                .map_err(|e| image::ImageError::IoError(e.into_error()))?;
            Ok(())
        });
    match result {
        Ok(()) => fs::rename(&tmp, dir.join(name)).expect("rename variant"),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            panic!("gallery: encoding {name} failed: {e}");
        }
    }
}
