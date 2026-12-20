use anyhow::{Context, Result, bail, ensure};
use image::{DynamicImage, ImageFormat, codecs::jpeg::JpegEncoder, imageops::FilterType};
use scovil_worker::*;
use serde_json::{Value, json};
use std::{fs, path::Path};
fn main() {
    serve(run)
}

fn encode(img: &DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, quality).encode_image(img)?;
    Ok(bytes)
}
fn jpeg(mut img: DynamicImage, path: &str, a: &Value) -> Result<Value> {
    ensure!(
        ImageFormat::from_path(path)? == ImageFormat::Jpeg,
        "compression requires .jpg or .jpeg"
    );
    let q = a["quality"].as_u64().unwrap_or(90);
    ensure!(
        (1..=100).contains(&q) && a["quality"].as_i64().unwrap_or(1) > 0,
        "quality must be 1..100"
    );
    let cap = match a.get("size") {
        Some(v) => v.as_u64().context("size must be positive bytes")?,
        None => u64::MAX,
    };
    ensure!(cap >= 128, "target too small for a JPEG");
    // A byte ceiling alone should never make an existing JPEG larger or
    // introduce another lossy generation when the source already fits.
    let source = field(a, "input")?;
    let original = if a.get("quality").is_none()
        && a.get("width").is_none()
        && ImageFormat::from_path(source).ok() == Some(ImageFormat::Jpeg)
    {
        Some(fs::metadata(source)?.len())
    } else {
        None
    };
    if a.get("size").is_some() && original.is_some_and(|n| n <= cap) {
        fs::copy(source, path)?;
        return Ok(
            json!({"width":img.width(),"height":img.height(),"unchanged":true,"quality":null}),
        );
    }
    // Flatten transparency onto white before encoding.
    if img.color().has_alpha() {
        let mut rgb = image::RgbImage::from_pixel(img.width(), img.height(), image::Rgb([255; 3]));
        for (src, p) in img.to_rgba8().pixels().zip(rgb.pixels_mut()) {
            for c in 0..3 {
                p[c] = 255 - (((255 - src[c]) as u16 * src[3] as u16 + 127) / 255) as u8;
            }
        }
        img = DynamicImage::ImageRgb8(rgb);
    } else {
        img = DynamicImage::ImageRgb8(img.into_rgb8());
    }
    loop {
        let (w, h) = (img.width(), img.height());
        let mut low = q.min(if w == 1 && h == 1 { 1 } else { 35 });
        let mut high = q;
        let mut best = None;
        let mut attempt = q;
        let mut smallest = usize::MAX;
        while low <= high {
            let bytes = encode(&img, attempt as u8)?;
            smallest = smallest.min(bytes.len());
            if bytes.len() as u64 <= cap {
                best = Some((attempt, bytes));
                low = attempt + 1
            } else {
                high = attempt - 1
            }
            attempt = (low + high) / 2;
        }
        if let Some((quality, bytes)) = best {
            if original.is_some_and(|n| n <= bytes.len() as u64 && n <= cap) {
                fs::copy(source, path)?;
                return Ok(json!({"width":w,"height":h,"unchanged":true,"quality":null}));
            }
            fs::write(path, bytes)?;
            return Ok(json!({"width":w,"height":h,"quality":quality}));
        }
        ensure!(w > 1 || h > 1, "target too small for a JPEG");
        let ratio = (cap as f64 / smallest as f64).sqrt().min(0.85);
        img = img.resize(
            ((w as f64 * ratio) as u32).max(1),
            ((h as f64 * ratio) as u32).max(1),
            FilterType::Lanczos3,
        );
    }
}
fn run(op: &str, a: &Value) -> Result<Value> {
    if op == "image.batch" {
        let dir = Path::new(field(a, "directory")?);
        let mut files = vec![];
        let mut args = a.clone();
        args.as_object_mut().unwrap().remove("inputs");
        let compress = a.get("size").is_some() || a.get("quality").is_some();
        for input in a["inputs"].as_array().context("inputs")? {
            let path = Path::new(input.as_str().context("input")?);
            let ext = a["format"]
                .as_str()
                .or_else(|| {
                    if compress {
                        Some("jpg")
                    } else {
                        path.extension()?.to_str()
                    }
                })
                .context("format")?
                .to_lowercase();
            ensure!(
                matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp"),
                "invalid format"
            );
            let out = dir
                .join(path.file_name().context("name")?)
                .with_extension(ext);
            ensure!(!out.exists(), "duplicate output name");
            args["input"] = input.clone();
            args["output"] = json!(out);
            run(
                if compress {
                    "image.compress"
                } else if a.get("width").is_some() {
                    "image.resize"
                } else {
                    "image.convert"
                },
                &args,
            )?;
            files.push(out.file_name().unwrap().to_string_lossy().into_owned());
        }
        return Ok(json!({"files":files}));
    }
    let source = field(a, "input")?;
    let (w, h) = image::image_dimensions(source)?;
    if op == "image.info" {
        return Ok(json!({"width":w,"height":h}));
    }
    ensure!(
        w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 50_000_000,
        "invalid dimensions"
    );
    let path = field(a, "output")?;
    let mut img = image::open(source)?;
    if op == "image.resize" || a.get("width").is_some() && op == "image.compress" {
        let width = number(a, "width")?;
        let height = if a.get("height").is_some() {
            number(a, "height")?
        } else {
            (u64::from(h) * u64::from(width))
                .div_ceil(w.into())
                .try_into()?
        };
        ensure!(
            width > 0
                && height > 0
                && width <= 16384
                && height <= 16384
                && width * height <= 50_000_000,
            "invalid dimensions"
        );
        img = img.resize(width, height, FilterType::Lanczos3);
    }
    let img = match op {
        "image.watermark" => {
            let logo = field(a, "overlay")?;
            let (lw, lh) = image::image_dimensions(logo)?;
            let x = if a.get("x").is_some() {
                number(a, "x")?
            } else {
                w.saturating_sub(lw)
            };
            let y = if a.get("y").is_some() {
                number(a, "y")?
            } else {
                h.saturating_sub(lh)
            };
            ensure!(
                x < w && y < h && lw <= w - x && lh <= h - y,
                "watermark must fit inside image"
            );
            let mut base = img.to_rgba8();
            image::imageops::overlay(
                &mut base,
                &image::open(logo)?.to_rgba8(),
                x.into(),
                y.into(),
            );
            DynamicImage::ImageRgba8(base)
        }
        "image.remove-background" => {
            ensure!(
                ImageFormat::from_path(path)? == ImageFormat::Png,
                "expected PNG output"
            );
            let tolerance = if a.get("tolerance").is_some() {
                number(a, "tolerance")?.try_into()?
            } else {
                20u8
            };
            let mut pixels = img.to_rgba8();
            let key = *pixels.get_pixel(0, 0);
            let mut queue = std::collections::VecDeque::from([(0u32, 0u32)]);
            let mut seen = vec![false; (w * h) as usize];
            while let Some((x, y)) = queue.pop_front() {
                if x >= w || y >= h || std::mem::replace(&mut seen[(y * w + x) as usize], true) {
                    continue;
                }
                let px = pixels.get_pixel_mut(x, y);
                if (0..3).all(|i| px[i].abs_diff(key[i]) <= tolerance) {
                    px[3] = 0;
                    queue.extend([
                        (x.wrapping_sub(1), y),
                        (x + 1, y),
                        (x, y.wrapping_sub(1)),
                        (x, y + 1),
                    ]);
                }
            }
            DynamicImage::ImageRgba8(pixels)
        }
        "image.compress" => return jpeg(img, path, a),
        "image.convert" | "image.resize" => img,
        "image.rotate" => img.rotate90(),
        "image.flip" => img.fliph(),
        "image.crop" => {
            let (x, y, cw, ch) = (
                number(a, "x")?,
                number(a, "y")?,
                number(a, "width")?,
                number(a, "height")?,
            );
            ensure!(
                x < w && y < h && cw > 0 && ch > 0 && cw <= w - x && ch <= h - y,
                "crop outside image"
            );
            img.crop_imm(x, y, cw, ch)
        }
        _ => bail!("unknown operation"),
    };
    if ImageFormat::from_path(path)? == ImageFormat::Jpeg {
        img.to_rgb8().save(path)?
    } else {
        img.save(path)?
    }
    Ok(json!({"width":img.width(),"height":img.height()}))
}
