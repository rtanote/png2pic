use crate::error::{PicError, Result};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct PicHeader {
    pub comment: String,
    pub mode: u16,
    pub bit_depth: u16,
    pub width: u16,
    pub height: u16,
}

impl PicHeader {
    pub fn num_colors(&self) -> u32 {
        match self.bit_depth {
            4 => 16,
            8 => 256,
            15 => 32768,
            16 => 65536,
            _ => 0,
        }
    }

    pub fn bytes_per_pixel(&self) -> u8 {
        if self.bit_depth >= 15 {
            2
        } else {
            1
        }
    }

    pub fn is_paletted(&self) -> bool {
        self.bit_depth <= 8
    }
}

/// Parse PIC header from raw bytes.
/// Returns (header, data_offset) where data_offset points to compressed data.
pub fn parse_header(data: &[u8]) -> Result<(PicHeader, usize)> {
    if data.len() < 3 || &data[0..3] != b"PIC" {
        return Err(PicError::InvalidMagic);
    }

    // Read comment (SJIS, terminated by 0x1A)
    let mut pos = 3;
    let comment_start = pos;
    while pos < data.len() {
        if data[pos] == 0x1A {
            break;
        }
        pos += 1;
    }
    if pos >= data.len() {
        return Err(PicError::MissingTerminator);
    }

    let comment_bytes = &data[comment_start..pos];
    let (comment, _, _) = encoding_rs::SHIFT_JIS.decode(comment_bytes);
    let comment = comment.into_owned();

    pos += 1; // skip 0x1A

    // 0x00 start marker
    if pos >= data.len() || data[pos] != 0x00 {
        return Err(PicError::MissingStartMarker(pos));
    }
    pos += 1;

    // Mode (uint16 BE)
    if pos + 2 > data.len() {
        return Err(PicError::TruncatedHeader { field: "mode" });
    }
    let mode = u16::from_be_bytes([data[pos], data[pos + 1]]);
    pos += 2;

    // Bit depth (uint16 BE)
    if pos + 2 > data.len() {
        return Err(PicError::TruncatedHeader { field: "bit_depth" });
    }
    let bit_depth = u16::from_be_bytes([data[pos], data[pos + 1]]);
    pos += 2;

    if !matches!(bit_depth, 4 | 8 | 15 | 16) {
        return Err(PicError::UnsupportedBitDepth(bit_depth));
    }

    // Width and height (uint16 BE)
    if pos + 4 > data.len() {
        return Err(PicError::TruncatedHeader {
            field: "width/height",
        });
    }
    let width = u16::from_be_bytes([data[pos], data[pos + 1]]);
    pos += 2;
    let height = u16::from_be_bytes([data[pos], data[pos + 1]]);
    pos += 2;

    Ok((
        PicHeader {
            comment,
            mode,
            bit_depth,
            width,
            height,
        },
        pos,
    ))
}

/// Generate PIC header bytes.
pub fn write_header(header: &PicHeader) -> Result<Vec<u8>> {
    let mut buf = Vec::new();

    // "PIC" identifier
    buf.extend_from_slice(b"PIC");

    // Comment (SJIS) + 0x1A terminator
    let (encoded, _, had_unmappable) = encoding_rs::SHIFT_JIS.encode(&header.comment);
    if had_unmappable {
        return Err(PicError::SjisEncoding(header.comment.clone()));
    }
    buf.extend_from_slice(&encoded);
    buf.push(0x1A);

    // 0x00 start marker
    buf.push(0x00);

    // Mode, bit_depth, width, height (all uint16 BE)
    buf.extend_from_slice(&header.mode.to_be_bytes());
    buf.extend_from_slice(&header.bit_depth.to_be_bytes());
    buf.extend_from_slice(&header.width.to_be_bytes());
    buf.extend_from_slice(&header.height.to_be_bytes());

    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_pic_bytes(comment: &[u8], mode: u16, depth: u16, w: u16, h: u16) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(b"PIC");
        data.extend_from_slice(comment);
        data.push(0x1A);
        data.push(0x00);
        data.extend_from_slice(&mode.to_be_bytes());
        data.extend_from_slice(&depth.to_be_bytes());
        data.extend_from_slice(&w.to_be_bytes());
        data.extend_from_slice(&h.to_be_bytes());
        data
    }

    #[test]
    fn test_basic_header() {
        let data = make_pic_bytes(b"", 0, 16, 512, 512);
        let (h, offset) = parse_header(&data).unwrap();
        assert_eq!(h.comment, "");
        assert_eq!(h.mode, 0);
        assert_eq!(h.bit_depth, 16);
        assert_eq!(h.width, 512);
        assert_eq!(h.height, 512);
        assert_eq!(offset, data.len());
    }

    #[test]
    fn test_15bit_header() {
        let data = make_pic_bytes(b"", 0, 15, 512, 512);
        let (h, _) = parse_header(&data).unwrap();
        assert_eq!(h.bit_depth, 15);
        assert_eq!(h.num_colors(), 32768);
    }

    #[test]
    fn test_roundtrip() {
        let header = PicHeader {
            comment: "test".to_string(),
            mode: 0,
            bit_depth: 16,
            width: 320,
            height: 240,
        };
        let data = write_header(&header).unwrap();
        let (h2, _) = parse_header(&data).unwrap();
        assert_eq!(h2.comment, "test");
        assert_eq!(h2.mode, 0);
        assert_eq!(h2.bit_depth, 16);
        assert_eq!(h2.width, 320);
        assert_eq!(h2.height, 240);
    }

    #[test]
    fn test_invalid_magic() {
        let data = b"NOT_PIC";
        assert!(parse_header(data).is_err());
    }

    #[test]
    fn test_unsupported_depth() {
        let data = make_pic_bytes(b"", 0, 12, 64, 64);
        assert!(parse_header(&data).is_err());
    }
}
