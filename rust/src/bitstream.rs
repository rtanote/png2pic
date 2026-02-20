use crate::error::{PicError, Result};

/// Read bits from a byte buffer, MSB first.
pub struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_pos: u8, // 0=MSB(bit7) .. 7=LSB(bit0)
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_pos: 0,
        }
    }

    pub fn read_bit(&mut self) -> Result<u32> {
        if self.byte_pos >= self.data.len() {
            return Err(PicError::BitReaderEof);
        }
        let bit = (self.data[self.byte_pos] >> (7 - self.bit_pos)) & 1;
        self.bit_pos += 1;
        if self.bit_pos >= 8 {
            self.bit_pos = 0;
            self.byte_pos += 1;
        }
        Ok(bit as u32)
    }

    pub fn read_bits(&mut self, n: u32) -> Result<u32> {
        let mut value: u32 = 0;
        for _ in 0..n {
            value = (value << 1) | self.read_bit()?;
        }
        Ok(value)
    }

    pub fn remaining_bits(&self) -> usize {
        if self.byte_pos >= self.data.len() {
            return 0;
        }
        (self.data.len() - self.byte_pos) * 8 - self.bit_pos as usize
    }

    pub fn position(&self) -> (usize, u8) {
        (self.byte_pos, self.bit_pos)
    }
}

/// Write bits to a byte buffer, MSB first.
pub struct BitWriter {
    buffer: Vec<u8>,
    current_byte: u8,
    bit_pos: u8, // 0=MSB(bit7) .. 7=LSB(bit0)
}

impl BitWriter {
    pub fn new() -> Self {
        Self {
            buffer: Vec::new(),
            current_byte: 0,
            bit_pos: 0,
        }
    }

    pub fn write_bit(&mut self, value: u32) {
        if value != 0 {
            self.current_byte |= 1 << (7 - self.bit_pos);
        }
        self.bit_pos += 1;
        if self.bit_pos >= 8 {
            self.buffer.push(self.current_byte);
            self.current_byte = 0;
            self.bit_pos = 0;
        }
    }

    pub fn write_bits(&mut self, value: u32, n: u32) {
        for i in (0..n).rev() {
            self.write_bit((value >> i) & 1);
        }
    }

    pub fn into_bytes(mut self) -> Vec<u8> {
        if self.bit_pos > 0 {
            self.buffer.push(self.current_byte);
        }
        self.buffer
    }

    pub fn bit_count(&self) -> usize {
        self.buffer.len() * 8 + self.bit_pos as usize
    }
}

impl Default for BitWriter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_single_bit_reads() {
        let data = [0b10110100u8];
        let mut reader = BitReader::new(&data);
        assert_eq!(reader.read_bit().unwrap(), 1);
        assert_eq!(reader.read_bit().unwrap(), 0);
        assert_eq!(reader.read_bit().unwrap(), 1);
        assert_eq!(reader.read_bit().unwrap(), 1);
        assert_eq!(reader.read_bit().unwrap(), 0);
        assert_eq!(reader.read_bit().unwrap(), 1);
        assert_eq!(reader.read_bit().unwrap(), 0);
        assert_eq!(reader.read_bit().unwrap(), 0);
    }

    #[test]
    fn test_multi_bit_reads() {
        let data = [0xAB, 0xCD];
        let mut reader = BitReader::new(&data);
        assert_eq!(reader.read_bits(4).unwrap(), 0xA);
        assert_eq!(reader.read_bits(4).unwrap(), 0xB);
        assert_eq!(reader.read_bits(8).unwrap(), 0xCD);
    }

    #[test]
    fn test_cross_byte_boundary() {
        let data = [0xFF, 0x00];
        let mut reader = BitReader::new(&data);
        reader.read_bits(4).unwrap();
        let val = reader.read_bits(8).unwrap();
        assert_eq!(val, 0xF0);
    }

    #[test]
    fn test_eof_error() {
        let data = [0xFF];
        let mut reader = BitReader::new(&data);
        reader.read_bits(8).unwrap();
        assert!(reader.read_bit().is_err());
    }

    #[test]
    fn test_remaining_bits() {
        let data = [0xFF, 0x00];
        let mut reader = BitReader::new(&data);
        assert_eq!(reader.remaining_bits(), 16);
        reader.read_bits(5).unwrap();
        assert_eq!(reader.remaining_bits(), 11);
    }

    #[test]
    fn test_write_single_bits() {
        let mut writer = BitWriter::new();
        writer.write_bit(1);
        writer.write_bit(0);
        writer.write_bit(1);
        writer.write_bit(1);
        writer.write_bit(0);
        writer.write_bit(1);
        writer.write_bit(0);
        writer.write_bit(0);
        let bytes = writer.into_bytes();
        assert_eq!(bytes, vec![0b10110100]);
    }

    #[test]
    fn test_write_multi_bits() {
        let mut writer = BitWriter::new();
        writer.write_bits(0xA, 4);
        writer.write_bits(0xB, 4);
        writer.write_bits(0xCD, 8);
        let bytes = writer.into_bytes();
        assert_eq!(bytes, vec![0xAB, 0xCD]);
    }

    #[test]
    fn test_partial_byte_flush() {
        let mut writer = BitWriter::new();
        writer.write_bits(0b101, 3);
        let bytes = writer.into_bytes();
        assert_eq!(bytes, vec![0b10100000]);
    }

    #[test]
    fn test_roundtrip() {
        let values = [(0xABCD, 16), (0x7, 3), (0x1F, 5), (0xFF, 8)];
        let mut writer = BitWriter::new();
        for &(val, bits) in &values {
            writer.write_bits(val, bits);
        }
        let data = writer.into_bytes();
        let mut reader = BitReader::new(&data);
        for &(val, bits) in &values {
            assert_eq!(reader.read_bits(bits).unwrap(), val);
        }
    }
}
