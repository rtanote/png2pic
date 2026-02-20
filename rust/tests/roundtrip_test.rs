use png2pic::color::{grbi_to_rgb, pack_rgb, rgb_to_grbi};
use png2pic::pic_decoder::decode_pic;
use png2pic::pic_encoder::encode_pic;

/// Helper: create a solid color RGB buffer.
fn solid_image(width: usize, height: usize, r: u8, g: u8, b: u8) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(width * height * 3);
    for _ in 0..(width * height) {
        pixels.push(r);
        pixels.push(g);
        pixels.push(b);
    }
    pixels
}

/// Helper: expected packed RGB after GRBI roundtrip.
fn expected_rgb(r: u8, g: u8, b: u8, bit_depth: u16) -> u32 {
    let mut grbi = rgb_to_grbi(r, g, b);
    if bit_depth == 15 {
        grbi &= 0xFFFE;
    }
    let (rr, gg, bb) = grbi_to_rgb(grbi);
    pack_rgb(rr, gg, bb)
}

/// Helper: decode PIC data and return packed RGB values.
fn decode_to_packed(data: &[u8]) -> Vec<u32> {
    let (header, rgb) = decode_pic(data).unwrap();
    let total = header.width as usize * header.height as usize;
    let mut packed = Vec::with_capacity(total);
    for i in 0..total {
        let r = rgb[i * 3];
        let g = rgb[i * 3 + 1];
        let b = rgb[i * 3 + 2];
        packed.push(pack_rgb(r, g, b));
    }
    packed
}

#[test]
fn test_roundtrip_solid_black() {
    let w = 8;
    let h = 8;
    let pixels = solid_image(w, h, 0, 0, 0);
    let encoded = encode_pic(&pixels, w, h, 16, "test").unwrap();
    let decoded = decode_to_packed(&encoded);
    let expected = expected_rgb(0, 0, 0, 16);
    for (i, &p) in decoded.iter().enumerate() {
        assert_eq!(p, expected, "mismatch at pixel {}", i);
    }
}

#[test]
fn test_roundtrip_solid_red() {
    let w = 8;
    let h = 8;
    let pixels = solid_image(w, h, 255, 0, 0);
    let encoded = encode_pic(&pixels, w, h, 16, "test").unwrap();
    let decoded = decode_to_packed(&encoded);
    let expected = expected_rgb(255, 0, 0, 16);
    for (i, &p) in decoded.iter().enumerate() {
        assert_eq!(p, expected, "mismatch at pixel {}", i);
    }
}

#[test]
fn test_roundtrip_solid_white() {
    let w = 8;
    let h = 8;
    let pixels = solid_image(w, h, 255, 255, 255);
    let encoded = encode_pic(&pixels, w, h, 16, "test").unwrap();
    let decoded = decode_to_packed(&encoded);
    let expected = expected_rgb(255, 255, 255, 16);
    for (i, &p) in decoded.iter().enumerate() {
        assert_eq!(p, expected, "mismatch at pixel {}", i);
    }
}

#[test]
fn test_roundtrip_15bit() {
    let w = 8;
    let h = 8;
    let pixels = solid_image(w, h, 128, 64, 200);
    let encoded = encode_pic(&pixels, w, h, 15, "test").unwrap();
    let decoded = decode_to_packed(&encoded);
    let expected = expected_rgb(128, 64, 200, 15);
    for (i, &p) in decoded.iter().enumerate() {
        assert_eq!(p, expected, "mismatch at pixel {}", i);
    }
}

#[test]
fn test_roundtrip_horizontal_stripes() {
    let w = 16;
    let h = 16;
    let mut pixels = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 3;
            if y % 2 == 0 {
                pixels[idx] = 255; // red
            } else {
                pixels[idx + 2] = 255; // blue
            }
        }
    }
    let encoded = encode_pic(&pixels, w, h, 16, "test").unwrap();
    let decoded = decode_to_packed(&encoded);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let expected = if y % 2 == 0 {
                expected_rgb(255, 0, 0, 16)
            } else {
                expected_rgb(0, 0, 255, 16)
            };
            assert_eq!(decoded[i], expected, "mismatch at ({}, {})", x, y);
        }
    }
}

#[test]
fn test_roundtrip_vertical_stripes() {
    let w = 16;
    let h = 16;
    let mut pixels = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 3;
            if x % 2 == 0 {
                pixels[idx] = 255;     // red
                pixels[idx + 1] = 255; // green -> yellow
            } else {
                pixels[idx + 1] = 255; // green
            }
        }
    }
    let encoded = encode_pic(&pixels, w, h, 16, "test").unwrap();
    let decoded = decode_to_packed(&encoded);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let expected = if x % 2 == 0 {
                expected_rgb(255, 255, 0, 16)
            } else {
                expected_rgb(0, 255, 0, 16)
            };
            assert_eq!(decoded[i], expected, "mismatch at ({}, {})", x, y);
        }
    }
}

#[test]
fn test_roundtrip_gradient() {
    let w = 32;
    let h = 32;
    let mut pixels = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 3;
            let grey = ((x * 255) / (w - 1)) as u8;
            pixels[idx] = grey;
            pixels[idx + 1] = grey;
            pixels[idx + 2] = grey;
        }
    }
    let encoded = encode_pic(&pixels, w, h, 16, "test").unwrap();
    let decoded = decode_to_packed(&encoded);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let grey = ((x * 255) / (w - 1)) as u8;
            let expected = expected_rgb(grey, grey, grey, 16);
            assert_eq!(decoded[i], expected, "mismatch at ({}, {})", x, y);
        }
    }
}

#[test]
fn test_roundtrip_checkerboard() {
    let w = 16;
    let h = 16;
    let mut pixels = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 3;
            if (x + y) % 2 == 0 {
                pixels[idx] = 255;
                pixels[idx + 1] = 255;
                pixels[idx + 2] = 255;
            }
            // else black (0,0,0)
        }
    }
    let encoded = encode_pic(&pixels, w, h, 16, "test").unwrap();
    let decoded = decode_to_packed(&encoded);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let expected = if (x + y) % 2 == 0 {
                expected_rgb(255, 255, 255, 16)
            } else {
                expected_rgb(0, 0, 0, 16)
            };
            assert_eq!(decoded[i], expected, "mismatch at ({}, {})", x, y);
        }
    }
}
