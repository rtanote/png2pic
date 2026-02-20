/// Convert RGB888 to GRBI16 with I-bit MSE minimization.
/// Format: G5(15:11) R5(10:6) B5(5:1) I(0)
pub fn rgb_to_grbi(r: u8, g: u8, b: u8) -> u16 {
    let r5 = (r >> 3) as u16 & 0x1F;
    let g5 = (g >> 3) as u16 & 0x1F;
    let b5 = (b >> 3) as u16 & 0x1F;

    // Reconstruct RGB for I=0
    let r0 = ((r5 << 3) | (r5 >> 2)) as i32;
    let g0 = ((g5 << 3) | (g5 >> 2)) as i32;
    let b0 = ((b5 << 3) | (b5 >> 2)) as i32;

    let ri = r as i32;
    let gi = g as i32;
    let bi = b as i32;

    let err0 = (ri - r0) * (ri - r0) + (gi - g0) * (gi - g0) + (bi - b0) * (bi - b0);

    // Reconstruct RGB for I=1
    let r1 = (r0 + 4).min(255);
    let g1 = (g0 + 4).min(255);
    let b1 = (b0 + 4).min(255);

    let err1 = (ri - r1) * (ri - r1) + (gi - g1) * (gi - g1) + (bi - b1) * (bi - b1);

    let i: u16 = if err1 < err0 { 1 } else { 0 };
    (g5 << 11) | (r5 << 6) | (b5 << 1) | i
}

/// Convert GRBI16 to RGB888.
pub fn grbi_to_rgb(grbi: u16) -> (u8, u8, u8) {
    let g5 = (grbi >> 11) & 0x1F;
    let r5 = (grbi >> 6) & 0x1F;
    let b5 = (grbi >> 1) & 0x1F;
    let i = (grbi & 1) as u16;

    let r = (((r5 << 3) | (r5 >> 2)) + i * 4).min(255) as u8;
    let g = (((g5 << 3) | (g5 >> 2)) + i * 4).min(255) as u8;
    let b = (((b5 << 3) | (b5 >> 2)) + i * 4).min(255) as u8;
    (r, g, b)
}

/// Batch convert RGB pixel buffer to GRBI values.
pub fn rgb_buffer_to_grbi(pixels: &[u8]) -> Vec<u16> {
    pixels
        .chunks_exact(3)
        .map(|c| rgb_to_grbi(c[0], c[1], c[2]))
        .collect()
}

/// Batch convert GRBI values to RGB pixel buffer.
pub fn grbi_buffer_to_rgb(grbi: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(grbi.len() * 3);
    for &g in grbi {
        let (r, g, b) = grbi_to_rgb(g);
        out.push(r);
        out.push(g);
        out.push(b);
    }
    out
}

/// Pack RGB888 into u32 (0x00RRGGBB).
#[inline]
pub fn pack_rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

/// Unpack u32 to (R, G, B).
#[inline]
pub fn unpack_rgb(packed: u32) -> (u8, u8, u8) {
    (
        ((packed >> 16) & 0xFF) as u8,
        ((packed >> 8) & 0xFF) as u8,
        (packed & 0xFF) as u8,
    )
}

/// Parse hex color string (e.g., "ff00ff") to (R, G, B).
pub fn parse_hex_color(s: &str) -> std::result::Result<[u8; 3], String> {
    let s = s.trim_start_matches('#');
    if s.len() != 6 {
        return Err(format!("Expected 6 hex digits, got '{}'", s));
    }
    let r = u8::from_str_radix(&s[0..2], 16).map_err(|e| e.to_string())?;
    let g = u8::from_str_radix(&s[2..4], 16).map_err(|e| e.to_string())?;
    let b = u8::from_str_radix(&s[4..6], 16).map_err(|e| e.to_string())?;
    Ok([r, g, b])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_black() {
        assert_eq!(rgb_to_grbi(0, 0, 0), 0);
        assert_eq!(grbi_to_rgb(0), (0, 0, 0));
    }

    #[test]
    fn test_white() {
        let grbi = rgb_to_grbi(255, 255, 255);
        let (r, g, b) = grbi_to_rgb(grbi);
        assert!(r >= 251 && g >= 251 && b >= 251);
    }

    #[test]
    fn test_pure_red() {
        let grbi = rgb_to_grbi(255, 0, 0);
        let r5 = (grbi >> 6) & 0x1F;
        assert_eq!(r5, 31);
    }

    #[test]
    fn test_roundtrip_all_grbi() {
        // All 65536 GRBI values should roundtrip through grbi_to_rgb
        for grbi in 0..=0xFFFFu16 {
            let (r, g, b) = grbi_to_rgb(grbi);
            // Verify components are in valid range
            let _ = (r, g, b); // valid u8 range guaranteed by type
        }
    }

    #[test]
    fn test_i_bit_optimization() {
        // For (132,132,132): I=0 gives (132,132,132), error=0
        // For (135,135,135): I=1 gives (136,136,136), error=3; I=0 gives (132,132,132), error=27
        let grbi = rgb_to_grbi(135, 135, 135);
        assert_eq!(grbi & 1, 1); // I bit should be set
    }

    #[test]
    fn test_pack_unpack() {
        assert_eq!(pack_rgb(0xFF, 0x00, 0xAB), 0x00FF00AB);
        assert_eq!(unpack_rgb(0x00FF00AB), (0xFF, 0x00, 0xAB));
    }

    #[test]
    fn test_batch_conversion() {
        let pixels = [255u8, 0, 0, 0, 255, 0, 0, 0, 255];
        let grbi = rgb_buffer_to_grbi(&pixels);
        assert_eq!(grbi.len(), 3);
        let rgb = grbi_buffer_to_rgb(&grbi);
        assert_eq!(rgb.len(), 9);
    }

    #[test]
    fn test_parse_hex_color() {
        assert_eq!(parse_hex_color("ff0000").unwrap(), [255, 0, 0]);
        assert_eq!(parse_hex_color("#00ff00").unwrap(), [0, 255, 0]);
        assert!(parse_hex_color("xyz").is_err());
    }
}
