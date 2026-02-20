use crate::color::{grbi_to_rgb, rgb_to_grbi};

/// Quantize RGB888 buffer to GRBI color space.
/// For 15-bit mode, clears I bit. For 16-bit, uses MSE-optimized I bit.
/// Returns the quantized RGB buffer (after GRBI roundtrip).
pub fn quantize_to_grbi(pixels: &[u8], bit_depth: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len());
    for chunk in pixels.chunks_exact(3) {
        let mut grbi = rgb_to_grbi(chunk[0], chunk[1], chunk[2]);
        if bit_depth == 15 {
            grbi &= 0xFFFE;
        }
        let (r, g, b) = grbi_to_rgb(grbi);
        out.push(r);
        out.push(g);
        out.push(b);
    }
    out
}

// ---------------------------------------------------------------------------
// Median Cut color quantization (for 16/256 color paletted modes)
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct ColorBox {
    pixels: Vec<[u8; 3]>,
}

impl ColorBox {
    fn new(pixels: Vec<[u8; 3]>) -> Self {
        Self { pixels }
    }

    fn volume(&self) -> u32 {
        if self.pixels.is_empty() {
            return 0;
        }
        let (mut min_r, mut min_g, mut min_b) = (255u8, 255u8, 255u8);
        let (mut max_r, mut max_g, mut max_b) = (0u8, 0u8, 0u8);
        for p in &self.pixels {
            min_r = min_r.min(p[0]);
            min_g = min_g.min(p[1]);
            min_b = min_b.min(p[2]);
            max_r = max_r.max(p[0]);
            max_g = max_g.max(p[1]);
            max_b = max_b.max(p[2]);
        }
        let dr = (max_r - min_r) as u32;
        let dg = (max_g - min_g) as u32;
        let db = (max_b - min_b) as u32;
        dr * dg * db
    }

    fn longest_axis(&self) -> usize {
        let (mut min_r, mut min_g, mut min_b) = (255u8, 255u8, 255u8);
        let (mut max_r, mut max_g, mut max_b) = (0u8, 0u8, 0u8);
        for p in &self.pixels {
            min_r = min_r.min(p[0]);
            min_g = min_g.min(p[1]);
            min_b = min_b.min(p[2]);
            max_r = max_r.max(p[0]);
            max_g = max_g.max(p[1]);
            max_b = max_b.max(p[2]);
        }
        let dr = max_r - min_r;
        let dg = max_g - min_g;
        let db = max_b - min_b;
        if dr >= dg && dr >= db {
            0
        } else if dg >= db {
            1
        } else {
            2
        }
    }

    fn split(mut self) -> (ColorBox, ColorBox) {
        let axis = self.longest_axis();
        self.pixels.sort_by_key(|p| p[axis]);
        let mid = self.pixels.len() / 2;
        let right = self.pixels.split_off(mid);
        (ColorBox::new(self.pixels), ColorBox::new(right))
    }

    fn average_color(&self) -> [u8; 3] {
        if self.pixels.is_empty() {
            return [0, 0, 0];
        }
        let (mut sr, mut sg, mut sb) = (0u64, 0u64, 0u64);
        for p in &self.pixels {
            sr += p[0] as u64;
            sg += p[1] as u64;
            sb += p[2] as u64;
        }
        let n = self.pixels.len() as u64;
        [(sr / n) as u8, (sg / n) as u8, (sb / n) as u8]
    }
}

/// Generate a palette of `num_colors` using median cut.
pub fn median_cut(pixels: &[u8], num_colors: usize) -> Vec<[u8; 3]> {
    let colors: Vec<[u8; 3]> = pixels
        .chunks_exact(3)
        .map(|c| [c[0], c[1], c[2]])
        .collect();

    if colors.is_empty() || num_colors == 0 {
        return vec![[0, 0, 0]; num_colors];
    }

    let mut boxes = vec![ColorBox::new(colors)];

    while boxes.len() < num_colors {
        // Find box with largest volume
        let idx = boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| b.pixels.len() > 1)
            .max_by_key(|(_, b)| b.volume())
            .map(|(i, _)| i);

        match idx {
            Some(i) => {
                let b = boxes.remove(i);
                let (left, right) = b.split();
                boxes.push(left);
                boxes.push(right);
            }
            None => break,
        }
    }

    boxes.iter().map(|b| b.average_color()).collect()
}

/// Map each pixel to the nearest palette color. Returns index buffer.
pub fn map_to_palette(pixels: &[u8], palette: &[[u8; 3]]) -> Vec<u8> {
    pixels
        .chunks_exact(3)
        .map(|c| {
            let mut best_idx = 0u8;
            let mut best_dist = u32::MAX;
            for (i, p) in palette.iter().enumerate() {
                let dr = c[0] as i32 - p[0] as i32;
                let dg = c[1] as i32 - p[1] as i32;
                let db = c[2] as i32 - p[2] as i32;
                let dist = (dr * dr + dg * dg + db * db) as u32;
                if dist < best_dist {
                    best_dist = dist;
                    best_idx = i as u8;
                }
            }
            best_idx
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Dithering
// ---------------------------------------------------------------------------

/// Dithering algorithm selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DitherMethod {
    None,
    FloydSteinberg,
    Bayer,
}

impl std::str::FromStr for DitherMethod {
    type Err = String;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "none" => Ok(DitherMethod::None),
            "floyd" | "floyd-steinberg" | "fs" => Ok(DitherMethod::FloydSteinberg),
            "bayer" | "ordered" => Ok(DitherMethod::Bayer),
            _ => Err(format!("Unknown dither method: '{}'. Use none/floyd/bayer", s)),
        }
    }
}

/// Apply Floyd-Steinberg error diffusion dithering.
/// `pixels` is RGB buffer (width*height*3). Modifies in-place.
/// `palette` contains available colors to snap to.
pub fn dither_floyd_steinberg(pixels: &mut [u8], width: usize, height: usize, palette: &[[u8; 3]]) {
    // Work with i16 to handle negative errors
    let total = width * height;
    let mut buf: Vec<[i16; 3]> = Vec::with_capacity(total);
    for chunk in pixels.chunks_exact(3) {
        buf.push([chunk[0] as i16, chunk[1] as i16, chunk[2] as i16]);
    }

    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            let old = buf[idx];

            // Find nearest palette color
            let clamped = [
                old[0].clamp(0, 255) as u8,
                old[1].clamp(0, 255) as u8,
                old[2].clamp(0, 255) as u8,
            ];
            let nearest = find_nearest_color(&clamped, palette);

            // Store result
            buf[idx] = [nearest[0] as i16, nearest[1] as i16, nearest[2] as i16];

            // Compute error
            let err = [
                old[0] - nearest[0] as i16,
                old[1] - nearest[1] as i16,
                old[2] - nearest[2] as i16,
            ];

            // Distribute error: right (7/16), bottom-left (3/16), bottom (5/16), bottom-right (1/16)
            if x + 1 < width {
                let i = idx + 1;
                for c in 0..3 {
                    buf[i][c] += err[c] * 7 / 16;
                }
            }
            if y + 1 < height {
                if x > 0 {
                    let i = (y + 1) * width + (x - 1);
                    for c in 0..3 {
                        buf[i][c] += err[c] * 3 / 16;
                    }
                }
                {
                    let i = (y + 1) * width + x;
                    for c in 0..3 {
                        buf[i][c] += err[c] * 5 / 16;
                    }
                }
                if x + 1 < width {
                    let i = (y + 1) * width + (x + 1);
                    for c in 0..3 {
                        buf[i][c] += err[c] / 16;
                    }
                }
            }
        }
    }

    // Write back
    for (i, p) in buf.iter().enumerate() {
        pixels[i * 3] = p[0].clamp(0, 255) as u8;
        pixels[i * 3 + 1] = p[1].clamp(0, 255) as u8;
        pixels[i * 3 + 2] = p[2].clamp(0, 255) as u8;
    }
}

/// 4x4 Bayer matrix for ordered dithering.
const BAYER_4X4: [[f32; 4]; 4] = [
    [0.0 / 16.0, 8.0 / 16.0, 2.0 / 16.0, 10.0 / 16.0],
    [12.0 / 16.0, 4.0 / 16.0, 14.0 / 16.0, 6.0 / 16.0],
    [3.0 / 16.0, 11.0 / 16.0, 1.0 / 16.0, 9.0 / 16.0],
    [15.0 / 16.0, 7.0 / 16.0, 13.0 / 16.0, 5.0 / 16.0],
];

/// Apply Bayer 4x4 ordered dithering.
pub fn dither_bayer(pixels: &mut [u8], width: usize, height: usize, palette: &[[u8; 3]]) {
    let spread = 32.0; // dither intensity

    for y in 0..height {
        for x in 0..width {
            let idx = (y * width + x) * 3;
            let threshold = BAYER_4X4[y % 4][x % 4] - 0.5;
            let bias = (threshold * spread) as i16;

            let r = (pixels[idx] as i16 + bias).clamp(0, 255) as u8;
            let g = (pixels[idx + 1] as i16 + bias).clamp(0, 255) as u8;
            let b = (pixels[idx + 2] as i16 + bias).clamp(0, 255) as u8;

            let nearest = find_nearest_color(&[r, g, b], palette);
            pixels[idx] = nearest[0];
            pixels[idx + 1] = nearest[1];
            pixels[idx + 2] = nearest[2];
        }
    }
}

fn find_nearest_color(color: &[u8; 3], palette: &[[u8; 3]]) -> [u8; 3] {
    let mut best = palette[0];
    let mut best_dist = u32::MAX;
    for p in palette {
        let dr = color[0] as i32 - p[0] as i32;
        let dg = color[1] as i32 - p[1] as i32;
        let db = color[2] as i32 - p[2] as i32;
        let dist = (dr * dr + dg * dg + db * db) as u32;
        if dist < best_dist {
            best_dist = dist;
            best = *p;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quantize_to_grbi_16bit() {
        let pixels = vec![255u8, 128, 64];
        let q = quantize_to_grbi(&pixels, 16);
        // Should roundtrip through GRBI with I-bit optimization
        assert_eq!(q.len(), 3);
        // Values should be close to original
        assert!((q[0] as i16 - 255).unsigned_abs() <= 8);
        assert!((q[1] as i16 - 128).unsigned_abs() <= 8);
        assert!((q[2] as i16 - 64).unsigned_abs() <= 8);
    }

    #[test]
    fn test_quantize_to_grbi_15bit() {
        let pixels = vec![255u8, 128, 64];
        let q = quantize_to_grbi(&pixels, 15);
        assert_eq!(q.len(), 3);
        // 15-bit: I bit cleared, slightly lower precision
        assert!((q[0] as i16 - 255).unsigned_abs() <= 8);
    }

    #[test]
    fn test_median_cut_basic() {
        // Red and blue pixels
        let mut pixels = Vec::new();
        for _ in 0..50 {
            pixels.extend_from_slice(&[255, 0, 0]);
        }
        for _ in 0..50 {
            pixels.extend_from_slice(&[0, 0, 255]);
        }
        let palette = median_cut(&pixels, 2);
        assert_eq!(palette.len(), 2);
        // One cluster should be reddish, the other bluish
        let has_red = palette.iter().any(|p| p[0] > 200 && p[2] < 50);
        let has_blue = palette.iter().any(|p| p[2] > 200 && p[0] < 50);
        assert!(has_red);
        assert!(has_blue);
    }

    #[test]
    fn test_map_to_palette() {
        let palette = [[255, 0, 0], [0, 255, 0], [0, 0, 255]];
        let pixels = vec![250, 10, 10, 10, 240, 20, 5, 5, 245];
        let indices = map_to_palette(&pixels, &palette);
        assert_eq!(indices, vec![0, 1, 2]); // red, green, blue
    }

    #[test]
    fn test_dither_method_parse() {
        assert_eq!("none".parse::<DitherMethod>().unwrap(), DitherMethod::None);
        assert_eq!("floyd".parse::<DitherMethod>().unwrap(), DitherMethod::FloydSteinberg);
        assert_eq!("bayer".parse::<DitherMethod>().unwrap(), DitherMethod::Bayer);
        assert!("invalid".parse::<DitherMethod>().is_err());
    }

    #[test]
    fn test_floyd_steinberg_doesnt_crash() {
        let palette = [[0, 0, 0], [255, 255, 255]];
        let mut pixels = vec![128u8; 4 * 4 * 3];
        dither_floyd_steinberg(&mut pixels, 4, 4, &palette);
        // All pixels should be either black or white
        for chunk in pixels.chunks_exact(3) {
            assert!(
                (chunk[0] == 0 && chunk[1] == 0 && chunk[2] == 0)
                    || (chunk[0] == 255 && chunk[1] == 255 && chunk[2] == 255)
            );
        }
    }

    #[test]
    fn test_bayer_doesnt_crash() {
        let palette = [[0, 0, 0], [255, 255, 255]];
        let mut pixels = vec![128u8; 8 * 8 * 3];
        dither_bayer(&mut pixels, 8, 8, &palette);
        for chunk in pixels.chunks_exact(3) {
            assert!(
                (chunk[0] == 0 && chunk[1] == 0 && chunk[2] == 0)
                    || (chunk[0] == 255 && chunk[1] == 255 && chunk[2] == 255)
            );
        }
    }
}
