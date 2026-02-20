use std::collections::HashSet;

use crate::bitstream::BitWriter;
use crate::color::{grbi_to_rgb, pack_rgb, rgb_to_grbi};
use crate::error::Result;
use crate::lru_cache::LruColorCache;
use crate::pic_header::{write_header, PicHeader};

/// Write variable-length encoded length (inverse of read_length).
pub fn write_length(writer: &mut BitWriter, value: u32) {
    // Find number of payload bits needed
    let mut bits: u32 = 1;
    while value >= (1u32 << (bits + 1)) - 1 {
        bits += 1;
    }
    // Write (bits - 1) ones followed by a zero
    for _ in 0..bits - 1 {
        writer.write_bit(1);
    }
    writer.write_bit(0);
    // Write payload
    let payload = value - ((1u32 << bits) - 1);
    writer.write_bits(payload, bits);
}

/// Encode "no chain" (chain_flag = 0).
fn encode_chain_end(writer: &mut BitWriter) {
    writer.write_bit(0);
}

/// Encode a chain with the given horizontal offsets per row.
///
/// Each offset is the horizontal displacement for the next row.
/// Chain direction encoding:
///   00 + 0      = end chain
///   00 + 1 + 0  = left 2
///   00 + 1 + 1  = right 2
///   01          = left 1
///   10          = straight down (offset 0)
///   11          = right 1
fn encode_chain(writer: &mut BitWriter, offsets: &[i32]) {
    writer.write_bit(1); // chain exists
    for &dx in offsets {
        match dx {
            0 => writer.write_bits(0b10, 2),    // straight down
            -1 => writer.write_bits(0b01, 2),   // left 1
            1 => writer.write_bits(0b11, 2),    // right 1
            -2 => {
                writer.write_bits(0b00, 2); // extended
                writer.write_bit(1);        // not end
                writer.write_bit(0);        // left 2
            }
            2 => {
                writer.write_bits(0b00, 2); // extended
                writer.write_bit(1);        // not end
                writer.write_bit(1);        // right 2
            }
            _ => {} // should not happen
        }
    }
    // End chain
    writer.write_bits(0b00, 2);
    writer.write_bit(0);
}

/// Full PIC encoder.
pub struct PicEncoder<'a> {
    pixels: &'a [u8], // RGB buffer (H*W*3)
    width: usize,
    height: usize,
    bit_depth: u16,
    comment: String,
}

impl<'a> PicEncoder<'a> {
    pub fn new(
        pixels: &'a [u8],
        width: usize,
        height: usize,
        bit_depth: u16,
        comment: &str,
    ) -> Self {
        Self {
            pixels,
            width,
            height,
            bit_depth,
            comment: comment.to_string(),
        }
    }

    /// Encode the image to PIC format bytes.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let header = PicHeader {
            comment: self.comment.clone(),
            mode: 0,
            bit_depth: self.bit_depth,
            width: self.width as u16,
            height: self.height as u16,
        };
        let header_bytes = write_header(&header)?;

        // Convert RGB pixels to GRBI and packed RGB
        let (grbi_values, packed_rgb) = self.prepare_pixels();

        // Build palette for paletted modes
        let palette_bytes = if self.bit_depth <= 8 {
            self.build_palette_bytes(&grbi_values)
        } else {
            Vec::new()
        };

        // Find change points and chains
        let total_pixels = self.width * self.height;
        let change_points = Self::find_change_points(&packed_rgb, total_pixels);
        let chains = self.build_chains(&packed_rgb, &change_points);

        // Encode compressed data
        let mut writer = BitWriter::new();
        self.encode_stream(
            &mut writer,
            &grbi_values,
            &packed_rgb,
            &change_points,
            &chains,
            total_pixels,
        );

        let mut result = header_bytes;
        result.extend_from_slice(&palette_bytes);
        result.extend_from_slice(&writer.into_bytes());
        Ok(result)
    }

    /// Convert RGB pixel buffer to GRBI values and packed RGB.
    fn prepare_pixels(&self) -> (Vec<u16>, Vec<u32>) {
        let total = self.width * self.height;
        let mut grbi_values = Vec::with_capacity(total);
        let mut packed_rgb = Vec::with_capacity(total);

        for i in 0..total {
            let r = self.pixels[i * 3];
            let g = self.pixels[i * 3 + 1];
            let b = self.pixels[i * 3 + 2];
            let mut grbi = rgb_to_grbi(r, g, b);
            if self.bit_depth == 15 {
                grbi &= 0xFFFE; // clear I bit
            }
            // Compute packed RGB from GRBI roundtrip (to match decoder)
            let (rr, gg, bb) = grbi_to_rgb(grbi);
            let packed = pack_rgb(rr, gg, bb);
            grbi_values.push(grbi);
            packed_rgb.push(packed);
        }

        (grbi_values, packed_rgb)
    }

    /// Build palette data for paletted modes.
    fn build_palette_bytes(&self, _grbi_values: &[u16]) -> Vec<u8> {
        let num_colors = 1usize << self.bit_depth;
        let mut result = vec![0u8; num_colors * 2];
        // Identity mapping placeholder (real palette from quantizer)
        for i in 0..num_colors {
            result[i * 2] = ((i >> 8) & 0xFF) as u8;
            result[i * 2 + 1] = (i & 0xFF) as u8;
        }
        result
    }

    /// Find positions where color changes. Initial color is black.
    fn find_change_points(packed_rgb: &[u32], total_pixels: usize) -> Vec<usize> {
        let mut changes = Vec::new();
        let mut current: u32 = 0; // initial color (black)
        for pos in 0..total_pixels {
            if packed_rgb[pos] != current {
                changes.push(pos);
                current = packed_rgb[pos];
            }
        }
        changes
    }

    /// Build chain data for each change point.
    ///
    /// A chain projects a color boundary downward. For each change point,
    /// check if the same color boundary exists on subsequent rows with
    /// small horizontal offset (±2).
    fn build_chains(
        &self,
        packed_rgb: &[u32],
        change_points: &[usize],
    ) -> Vec<(usize, Vec<i32>)> {
        let w = self.width;
        let h = self.height;
        let mut chains: Vec<(usize, Vec<i32>)> = Vec::new();
        let mut claimed: HashSet<usize> = HashSet::new();

        for &cp in change_points {
            if claimed.contains(&cp) {
                continue;
            }

            let y = cp / w;
            let x = cp % w;
            let color = packed_rgb[cp];

            let mut offsets = Vec::new();
            let mut cx = x as i32;
            for row in (y + 1)..h {
                // Look for the same color appearing near cx on this row
                let mut best_dx: Option<i32> = None;
                for &dx in &[0i32, -1, 1, -2, 2] {
                    let nx = cx + dx;
                    if nx < 0 || nx >= w as i32 {
                        continue;
                    }
                    let npos = row * w + nx as usize;
                    if packed_rgb[npos] == color && !claimed.contains(&npos) {
                        // Check it's actually a change point (different from left neighbor)
                        let left_color = if nx > 0 {
                            packed_rgb[npos - 1]
                        } else {
                            u32::MAX // sentinel
                        };
                        if left_color != color {
                            best_dx = Some(dx);
                            break;
                        }
                    }
                }

                match best_dx {
                    Some(dx) => {
                        cx += dx;
                        let npos = row * w + cx as usize;
                        offsets.push(dx);
                        claimed.insert(npos);
                    }
                    None => break,
                }
            }

            if !offsets.is_empty() {
                chains.push((cp, offsets));
            }
        }

        chains
    }

    /// Encode the compressed pixel data stream.
    fn encode_stream(
        &self,
        writer: &mut BitWriter,
        grbi_values: &[u16],
        packed_rgb: &[u32],
        change_points: &[usize],
        chains: &[(usize, Vec<i32>)],
        total_pixels: usize,
    ) {
        let mut cache = LruColorCache::new();
        let is_paletted = self.bit_depth <= 8;

        // Build lookup from change point position to chain offsets
        let chain_map: std::collections::HashMap<usize, &[i32]> = chains
            .iter()
            .map(|(pos, offsets)| (*pos, offsets.as_slice()))
            .collect();

        let mut prev_pos: isize = -1;

        for &cp_pos in change_points {
            // Length from previous position to this change point
            let length = cp_pos as isize - prev_pos;
            write_length(writer, length as u32);

            // Encode color
            if is_paletted {
                writer.write_bits(grbi_values[cp_pos] as u32, self.bit_depth as u32);
            } else {
                let color_packed = packed_rgb[cp_pos];
                if let Some(cache_idx) = cache.find(color_packed) {
                    writer.write_bit(1); // cached
                    writer.write_bits(cache_idx as u32, 7);
                } else {
                    writer.write_bit(0); // raw color
                    let grbi = grbi_values[cp_pos];
                    if self.bit_depth == 15 {
                        writer.write_bits((grbi >> 1) as u32, 15);
                    } else {
                        writer.write_bits(grbi as u32, 16);
                    }
                    cache.add(color_packed);
                }
            }

            // Encode chain
            if let Some(offsets) = chain_map.get(&cp_pos) {
                encode_chain(writer, offsets);
            } else {
                encode_chain_end(writer);
            }

            prev_pos = cp_pos as isize;
        }

        // Write trailing length for remaining pixels
        let remaining = total_pixels as isize - prev_pos;
        if remaining > 0 {
            write_length(writer, remaining as u32);
        }
    }
}

/// Convenience function: encode RGB buffer to PIC bytes.
pub fn encode_pic(
    pixels: &[u8],
    width: usize,
    height: usize,
    bit_depth: u16,
    comment: &str,
) -> Result<Vec<u8>> {
    let encoder = PicEncoder::new(pixels, width, height, bit_depth, comment);
    encoder.encode()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitstream::BitReader;
    use crate::pic_decoder::read_length;

    #[allow(dead_code)]
    fn make_reader(bits: &[u32]) -> Vec<u8> {
        let mut writer = BitWriter::new();
        for &b in bits {
            writer.write_bit(b);
        }
        writer.into_bytes()
    }

    #[test]
    fn test_write_length_1() {
        let mut writer = BitWriter::new();
        write_length(&mut writer, 1);
        let data = writer.into_bytes();
        let mut reader = BitReader::new(&data);
        assert_eq!(read_length(&mut reader).unwrap(), 1);
    }

    #[test]
    fn test_write_length_roundtrip() {
        // Test a range of values
        for value in [1, 2, 3, 5, 7, 10, 15, 30, 50, 100, 255, 1000] {
            let mut writer = BitWriter::new();
            write_length(&mut writer, value);
            let data = writer.into_bytes();
            let mut reader = BitReader::new(&data);
            assert_eq!(
                read_length(&mut reader).unwrap(),
                value,
                "roundtrip failed for {}",
                value
            );
        }
    }

    #[test]
    fn test_encode_chain_roundtrip() {
        let offsets = vec![0i32, -1, 1, -2, 2, 0];
        let mut writer = BitWriter::new();
        encode_chain(&mut writer, &offsets);
        let data = writer.into_bytes();

        // Verify chain starts with bit=1
        let mut reader = BitReader::new(&data);
        assert_eq!(reader.read_bit().unwrap(), 1); // chain exists

        // Decode offsets
        let mut decoded_offsets = Vec::new();
        loop {
            let code = reader.read_bits(2).unwrap();
            match code {
                0 => {
                    let ext = reader.read_bit().unwrap();
                    if ext == 0 {
                        break; // end chain
                    }
                    let direction = reader.read_bit().unwrap();
                    if direction == 0 {
                        decoded_offsets.push(-2);
                    } else {
                        decoded_offsets.push(2);
                    }
                }
                1 => decoded_offsets.push(-1),
                2 => decoded_offsets.push(0),
                3 => decoded_offsets.push(1),
                _ => unreachable!(),
            }
        }
        assert_eq!(decoded_offsets, offsets);
    }

    #[test]
    fn test_encode_chain_end() {
        let mut writer = BitWriter::new();
        encode_chain_end(&mut writer);
        let data = writer.into_bytes();
        let mut reader = BitReader::new(&data);
        assert_eq!(reader.read_bit().unwrap(), 0); // no chain
    }

    #[test]
    fn test_find_change_points() {
        // 3 pixels: black, red, red -> change at pos 1
        let packed = vec![0u32, 0xFF0000, 0xFF0000];
        let changes = PicEncoder::find_change_points(&packed, 3);
        assert_eq!(changes, vec![1]);
    }

    #[test]
    fn test_find_change_points_all_same() {
        // All black -> no changes (first pixel matches initial color)
        let packed = vec![0u32; 10];
        let changes = PicEncoder::find_change_points(&packed, 10);
        assert!(changes.is_empty());
    }

    #[test]
    fn test_find_change_points_alternating() {
        let packed = vec![0u32, 1, 0, 1, 0];
        let changes = PicEncoder::find_change_points(&packed, 5);
        assert_eq!(changes, vec![1, 2, 3, 4]);
    }

    #[test]
    fn test_encode_solid_black() {
        // 4x4 solid black image -> no change points, one trailing length
        let pixels = vec![0u8; 4 * 4 * 3];
        let data = encode_pic(&pixels, 4, 4, 16, "test").unwrap();
        assert!(!data.is_empty());
    }

    #[test]
    fn test_encode_solid_red() {
        // 4x4 solid red image -> one change point at pos 0
        let mut pixels = vec![0u8; 4 * 4 * 3];
        for i in 0..16 {
            pixels[i * 3] = 255; // R
        }
        let data = encode_pic(&pixels, 4, 4, 16, "test").unwrap();
        assert!(!data.is_empty());
    }
}
