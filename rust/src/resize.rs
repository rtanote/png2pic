use image::imageops::FilterType;
use image::{DynamicImage, RgbImage};

use crate::error::{PicError, Result};

/// Supported resize methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeMethod {
    Lanczos,
    Bicubic,
    Nearest,
}

impl ResizeMethod {
    pub fn to_filter(self) -> FilterType {
        match self {
            ResizeMethod::Lanczos => FilterType::Lanczos3,
            ResizeMethod::Bicubic => FilterType::CatmullRom,
            ResizeMethod::Nearest => FilterType::Nearest,
        }
    }
}

impl std::str::FromStr for ResizeMethod {
    type Err = String;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "lanczos" | "lanczos3" => Ok(ResizeMethod::Lanczos),
            "bicubic" | "catmullrom" => Ok(ResizeMethod::Bicubic),
            "nearest" => Ok(ResizeMethod::Nearest),
            _ => Err(format!("Unknown resize method: '{}'. Use lanczos/bicubic/nearest", s)),
        }
    }
}

/// Preset resolutions for X68000.
pub fn parse_resize_spec(spec: &str) -> Result<(u32, u32)> {
    match spec.to_lowercase().as_str() {
        "512" | "512x512" => Ok((512, 512)),
        "256" | "256x256" => Ok((256, 256)),
        "768x512" => Ok((768, 512)),
        "1024" | "1024x1024" => Ok((1024, 1024)),
        other => {
            let parts: Vec<&str> = other.split('x').collect();
            if parts.len() == 2 {
                let w = parts[0].parse::<u32>().map_err(|e| PicError::InvalidResize(e.to_string()))?;
                let h = parts[1].parse::<u32>().map_err(|e| PicError::InvalidResize(e.to_string()))?;
                if w == 0 || h == 0 {
                    return Err(PicError::InvalidResize("Width and height must be > 0".into()));
                }
                Ok((w, h))
            } else {
                Err(PicError::InvalidResize(format!("Invalid format: '{}'. Use WxH or preset name", other)))
            }
        }
    }
}

/// Load image from file, converting to RGB.
pub fn load_image(path: &std::path::Path) -> Result<DynamicImage> {
    let img = image::open(path)?;
    Ok(img)
}

/// Composite RGBA image over a background color.
pub fn composite_alpha(img: &DynamicImage, bg: [u8; 3]) -> RgbImage {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut rgb = RgbImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let p = rgba.get_pixel(x, y);
            let a = p[3] as f32 / 255.0;
            let r = (p[0] as f32 * a + bg[0] as f32 * (1.0 - a)) as u8;
            let g = (p[1] as f32 * a + bg[1] as f32 * (1.0 - a)) as u8;
            let b = (p[2] as f32 * a + bg[2] as f32 * (1.0 - a)) as u8;
            rgb.put_pixel(x, y, image::Rgb([r, g, b]));
        }
    }
    rgb
}

/// Resize to fit within target dimensions, preserving aspect ratio.
/// Returns the resized image (no padding).
pub fn resize_fit(img: &RgbImage, target_w: u32, target_h: u32, method: ResizeMethod) -> RgbImage {
    let (src_w, src_h) = img.dimensions();
    let scale_w = target_w as f64 / src_w as f64;
    let scale_h = target_h as f64 / src_h as f64;
    let scale = scale_w.min(scale_h);
    let new_w = (src_w as f64 * scale).round() as u32;
    let new_h = (src_h as f64 * scale).round() as u32;
    image::imageops::resize(img, new_w, new_h, method.to_filter())
}

/// Resize to fit within target dimensions with letterbox/pillarbox padding.
pub fn resize_letterbox(
    img: &RgbImage,
    target_w: u32,
    target_h: u32,
    method: ResizeMethod,
    pad_color: [u8; 3],
) -> RgbImage {
    let resized = resize_fit(img, target_w, target_h, method);
    let (rw, rh) = resized.dimensions();

    if rw == target_w && rh == target_h {
        return resized;
    }

    let mut output = RgbImage::from_pixel(target_w, target_h, image::Rgb(pad_color));
    let offset_x = (target_w - rw) / 2;
    let offset_y = (target_h - rh) / 2;
    image::imageops::overlay(&mut output, &resized, offset_x as i64, offset_y as i64);
    output
}

/// Resize stretching to exact dimensions (ignoring aspect ratio).
pub fn resize_stretch(img: &RgbImage, target_w: u32, target_h: u32, method: ResizeMethod) -> RgbImage {
    image::imageops::resize(img, target_w, target_h, method.to_filter())
}

/// Apply X68000 4:3 pixel aspect ratio correction.
/// X68000's 512x512 mode displays as 4:3 on CRT, so pixels have 4:3 PAR.
/// To compensate, stretch height by 4/3.
pub fn apply_x68k_par(img: &RgbImage, method: ResizeMethod) -> RgbImage {
    let (w, h) = img.dimensions();
    let corrected_h = ((h as f64) * 4.0 / 3.0).round() as u32;
    image::imageops::resize(img, w, corrected_h, method.to_filter())
}

/// Convert RgbImage to flat RGB buffer (H*W*3 bytes).
pub fn image_to_rgb_buffer(img: &RgbImage) -> Vec<u8> {
    img.as_raw().clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_resize_presets() {
        assert_eq!(parse_resize_spec("512x512").unwrap(), (512, 512));
        assert_eq!(parse_resize_spec("256").unwrap(), (256, 256));
        assert_eq!(parse_resize_spec("768x512").unwrap(), (768, 512));
    }

    #[test]
    fn test_parse_resize_custom() {
        assert_eq!(parse_resize_spec("320x240").unwrap(), (320, 240));
    }

    #[test]
    fn test_parse_resize_invalid() {
        assert!(parse_resize_spec("abc").is_err());
        assert!(parse_resize_spec("0x0").is_err());
    }

    #[test]
    fn test_resize_fit() {
        let img = RgbImage::from_pixel(100, 50, image::Rgb([255, 0, 0]));
        let resized = resize_fit(&img, 50, 50, ResizeMethod::Nearest);
        let (w, h) = resized.dimensions();
        assert_eq!(w, 50);
        assert_eq!(h, 25);
    }

    #[test]
    fn test_resize_letterbox() {
        let img = RgbImage::from_pixel(100, 50, image::Rgb([255, 0, 0]));
        let resized = resize_letterbox(&img, 50, 50, ResizeMethod::Nearest, [0, 0, 0]);
        let (w, h) = resized.dimensions();
        assert_eq!(w, 50);
        assert_eq!(h, 50);
    }

    #[test]
    fn test_resize_stretch() {
        let img = RgbImage::from_pixel(100, 50, image::Rgb([255, 0, 0]));
        let resized = resize_stretch(&img, 64, 64, ResizeMethod::Nearest);
        let (w, h) = resized.dimensions();
        assert_eq!(w, 64);
        assert_eq!(h, 64);
    }

    #[test]
    fn test_x68k_par() {
        let img = RgbImage::from_pixel(512, 356, image::Rgb([128, 128, 128]));
        let corrected = apply_x68k_par(&img, ResizeMethod::Nearest);
        let (w, h) = corrected.dimensions();
        assert_eq!(w, 512);
        assert_eq!(h, 475); // 356 * 4/3 ≈ 474.67 → 475
    }

    #[test]
    fn test_composite_alpha() {
        let mut rgba = image::RgbaImage::new(2, 2);
        rgba.put_pixel(0, 0, image::Rgba([255, 0, 0, 255])); // opaque red
        rgba.put_pixel(1, 0, image::Rgba([0, 255, 0, 0]));   // transparent green -> bg
        rgba.put_pixel(0, 1, image::Rgba([0, 0, 255, 128]));  // semi-transparent blue
        rgba.put_pixel(1, 1, image::Rgba([255, 255, 255, 255])); // opaque white
        let dyn_img = DynamicImage::ImageRgba8(rgba);
        let rgb = composite_alpha(&dyn_img, [0, 0, 0]);
        assert_eq!(rgb.get_pixel(0, 0), &image::Rgb([255, 0, 0]));
        assert_eq!(rgb.get_pixel(1, 0), &image::Rgb([0, 0, 0])); // bg
        assert_eq!(rgb.get_pixel(1, 1), &image::Rgb([255, 255, 255]));
    }

    #[test]
    fn test_resize_method_parse() {
        assert_eq!("lanczos".parse::<ResizeMethod>().unwrap(), ResizeMethod::Lanczos);
        assert_eq!("bicubic".parse::<ResizeMethod>().unwrap(), ResizeMethod::Bicubic);
        assert_eq!("nearest".parse::<ResizeMethod>().unwrap(), ResizeMethod::Nearest);
        assert!("invalid".parse::<ResizeMethod>().is_err());
    }
}
