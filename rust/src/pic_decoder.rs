use crate::bitstream::BitReader;
use crate::color::{grbi_to_rgb, pack_rgb};
use crate::error::{PicError, Result};
use crate::lru_cache::LruColorCache;
use crate::pic_header::{parse_header, PicHeader};

const UNFILLED: i64 = -1;

/// Read variable-length encoded length (Elias gamma-like).
pub fn read_length(reader: &mut BitReader) -> Result<u32> {
    let mut bits: u32 = 1;
    while bits < 21 {
        let b = reader.read_bit()?;
        if b == 0 {
            let payload = reader.read_bits(bits)?;
            return Ok(payload + (1u32 << bits) - 1);
        }
        bits += 1;
    }
    Err(PicError::LengthOverflow)
}

/// Decode a vertical chain and place pixels downward.
fn decode_chain(
    reader: &mut BitReader,
    pixels: &mut [i64],
    mut offset: usize,
    width: usize,
    color: u32,
) -> Result<()> {
    let pixels_len = pixels.len();
    loop {
        let code = reader.read_bits(2)?;
        match code {
            0 => {
                let ext = reader.read_bit()?;
                if ext == 0 {
                    return Ok(()); // end chain
                }
                let direction = reader.read_bit()?;
                if direction == 0 {
                    if offset < 2 {
                        return Ok(());
                    }
                    offset -= 2; // left 2
                } else {
                    offset += 2; // right 2
                }
            }
            1 => {
                if offset < 1 {
                    return Ok(());
                }
                offset -= 1; // left 1
            }
            2 => {} // straight down
            3 => {
                offset += 1; // right 1
            }
            _ => unreachable!(),
        }

        offset += width; // advance one row
        if offset >= pixels_len {
            return Ok(());
        }
        pixels[offset] = color as i64;
    }
}

fn grbi_to_packed_rgb(grbi: u16) -> u32 {
    let (r, g, b) = grbi_to_rgb(grbi);
    pack_rgb(r, g, b)
}

/// Full PIC decoder.
pub struct PicDecoder<'a> {
    pub header: PicHeader,
    data: &'a [u8],
    data_offset: usize,
}

impl<'a> PicDecoder<'a> {
    pub fn new(data: &'a [u8]) -> Result<Self> {
        let (header, data_offset) = parse_header(data)?;
        Ok(Self {
            header,
            data,
            data_offset,
        })
    }

    /// Decode PIC data to RGB pixel buffer (H*W*3 bytes).
    pub fn decode(&self) -> Result<Vec<u8>> {
        let h = &self.header;
        let mut offset = self.data_offset;
        let width = h.width as usize;
        let height = h.height as usize;

        // Parse palette for paletted modes
        let palette: Option<Vec<u32>> = if h.bit_depth <= 8 {
            let num_colors = 1usize << h.bit_depth;
            let mut pal = Vec::with_capacity(num_colors);
            for i in 0..num_colors {
                let pos = offset + i * 2;
                let grbi = ((self.data[pos] as u16) << 8) | (self.data[pos + 1] as u16);
                pal.push(grbi_to_packed_rgb(grbi));
            }
            offset += num_colors * 2;
            Some(pal)
        } else {
            None
        };

        let mut reader = BitReader::new(&self.data[offset..]);
        let pixels_length = width * height;
        let mut pixels = vec![UNFILLED; pixels_length];
        let mut colors_cache = LruColorCache::new();
        let mut color: u32 = 0;
        let mut pixels_offset: isize = -1;

        loop {
            let length = read_length(&mut reader)?;
            let mut count = length as isize - 1;

            while count > 0 {
                pixels_offset += 1;
                if pixels_offset >= pixels_length as isize {
                    break;
                }
                let po = pixels_offset as usize;
                let got = pixels[po];
                if got < 0 {
                    pixels[po] = color as i64;
                } else {
                    color = got as u32;
                }
                count -= 1;
            }

            if pixels_offset >= pixels_length as isize - 1 {
                break;
            }

            // Read new color
            if let Some(ref pal) = palette {
                let idx = reader.read_bits(h.bit_depth as u32)? as usize;
                color = pal[idx];
            } else {
                let flag = reader.read_bit()?;
                if flag == 0 {
                    let raw = reader.read_bits(h.bit_depth as u32)?;
                    let grbi = if h.bit_depth == 15 {
                        (raw << 1) as u16
                    } else {
                        raw as u16
                    };
                    color = grbi_to_packed_rgb(grbi);
                    colors_cache.add(color);
                } else {
                    let cache_idx = reader.read_bits(7)? as u8;
                    color = colors_cache.get(cache_idx);
                }
            }

            // Place color at change point
            pixels_offset += 1;
            if pixels_offset >= pixels_length as isize {
                break;
            }
            pixels[pixels_offset as usize] = color as i64;

            if pixels_offset >= pixels_length as isize - 1 {
                break;
            }

            // Read chain flag
            let chain_flag = reader.read_bit()?;
            if chain_flag == 1 {
                decode_chain(&mut reader, &mut pixels, pixels_offset as usize, width, color)?;
            }
        }

        // Fill remaining unfilled pixels
        for p in pixels.iter_mut() {
            if *p < 0 {
                *p = color as i64;
            }
        }

        // Convert to RGB buffer
        let mut rgb = vec![0u8; pixels_length * 3];
        for (i, &packed) in pixels.iter().enumerate() {
            let packed = packed as u32;
            rgb[i * 3] = ((packed >> 16) & 0xFF) as u8;
            rgb[i * 3 + 1] = ((packed >> 8) & 0xFF) as u8;
            rgb[i * 3 + 2] = (packed & 0xFF) as u8;
        }

        Ok(rgb)
    }
}

/// Convenience function: decode PIC data to header + RGB buffer.
pub fn decode_pic(data: &[u8]) -> Result<(PicHeader, Vec<u8>)> {
    let decoder = PicDecoder::new(data)?;
    let header = decoder.header.clone();
    let pixels = decoder.decode()?;
    Ok((header, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitstream::BitWriter;

    fn make_reader(bits: &[u32]) -> Vec<u8> {
        let mut writer = BitWriter::new();
        for &b in bits {
            writer.write_bit(b);
        }
        writer.into_bytes()
    }

    #[test]
    fn test_length_1() {
        let data = make_reader(&[0, 0]);
        let mut reader = BitReader::new(&data);
        assert_eq!(read_length(&mut reader).unwrap(), 1);
    }

    #[test]
    fn test_length_2() {
        let data = make_reader(&[0, 1]);
        let mut reader = BitReader::new(&data);
        assert_eq!(read_length(&mut reader).unwrap(), 2);
    }

    #[test]
    fn test_length_3() {
        let data = make_reader(&[1, 0, 0, 0]);
        let mut reader = BitReader::new(&data);
        assert_eq!(read_length(&mut reader).unwrap(), 3);
    }

    #[test]
    fn test_length_7() {
        let data = make_reader(&[1, 1, 0, 0, 0, 0]);
        let mut reader = BitReader::new(&data);
        assert_eq!(read_length(&mut reader).unwrap(), 7);
    }

    #[test]
    fn test_length_15() {
        let data = make_reader(&[1, 1, 1, 0, 0, 0, 0, 0]);
        let mut reader = BitReader::new(&data);
        assert_eq!(read_length(&mut reader).unwrap(), 15);
    }

    #[test]
    fn test_chain_straight_down() {
        let data = make_reader(&[1, 0, 1, 0, 1, 0, 0, 0, 0]);
        let mut reader = BitReader::new(&data);
        let mut pixels = vec![UNFILLED; 50];
        decode_chain(&mut reader, &mut pixels, 5, 10, 99).unwrap();
        assert_eq!(pixels[15], 99);
        assert_eq!(pixels[25], 99);
        assert_eq!(pixels[35], 99);
        assert_eq!(pixels[45], UNFILLED);
    }

    #[test]
    fn test_chain_immediate_end() {
        let data = make_reader(&[0, 0, 0]);
        let mut reader = BitReader::new(&data);
        let mut pixels = vec![UNFILLED; 100];
        decode_chain(&mut reader, &mut pixels, 5, 10, 42).unwrap();
        assert_eq!(pixels[15], UNFILLED);
    }
}
