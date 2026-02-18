from png2pic.bitstream import BitReader, BitWriter
import pytest


class TestBitReader:
    def test_single_bit_reads(self):
        reader = BitReader(b"\xa5")  # 10100101
        bits = [reader.read_bit() for _ in range(8)]
        assert bits == [1, 0, 1, 0, 0, 1, 0, 1]

    def test_multi_bit_reads(self):
        reader = BitReader(b"\xa5\x3c")
        assert reader.read_bits(4) == 0xA  # 1010
        assert reader.read_bits(4) == 0x5  # 0101
        assert reader.read_bits(8) == 0x3C

    def test_cross_byte_boundary(self):
        reader = BitReader(b"\xff\x00")
        reader.read_bits(3)  # consume 111
        val = reader.read_bits(6)  # 11111 0 -> crosses boundary
        assert val == 0b111110

    def test_remaining_bits(self):
        reader = BitReader(b"\xff\x00")
        assert reader.remaining_bits() == 16
        reader.read_bits(5)
        assert reader.remaining_bits() == 11

    def test_eof_raises(self):
        reader = BitReader(b"\xff")
        reader.read_bits(8)
        with pytest.raises(EOFError):
            reader.read_bit()

    def test_read_single_bit_values(self):
        reader = BitReader(b"\x80")  # 10000000
        assert reader.read_bits(1) == 1
        assert reader.read_bits(1) == 0

    def test_position(self):
        reader = BitReader(b"\xff\x00")
        assert reader.position == (0, 0)
        reader.read_bits(3)
        assert reader.position == (0, 3)
        reader.read_bits(5)
        assert reader.position == (1, 0)


class TestBitWriter:
    def test_single_bit_writes(self):
        writer = BitWriter()
        for b in [1, 0, 1, 0, 0, 1, 0, 1]:
            writer.write_bit(b)
        assert writer.get_bytes() == b"\xa5"

    def test_multi_bit_writes(self):
        writer = BitWriter()
        writer.write_bits(0xA, 4)
        writer.write_bits(0x5, 4)
        writer.write_bits(0x3C, 8)
        assert writer.get_bytes() == b"\xa5\x3c"

    def test_partial_byte_flush(self):
        writer = BitWriter()
        writer.write_bits(0b101, 3)
        data = writer.get_bytes()
        assert data == bytes([0b10100000])

    def test_bit_count(self):
        writer = BitWriter()
        writer.write_bits(0xFF, 8)
        assert writer.bit_count == 8
        writer.write_bits(0b11, 2)
        assert writer.bit_count == 10


class TestRoundtrip:
    def test_basic_roundtrip(self):
        writer = BitWriter()
        values = [(5, 3), (0xAB, 8), (1, 1), (0x1F, 5)]
        for val, bits in values:
            writer.write_bits(val, bits)
        reader = BitReader(writer.get_bytes())
        for val, bits in values:
            assert reader.read_bits(bits) == val

    def test_single_bits_roundtrip(self):
        pattern = [1, 0, 1, 1, 0, 0, 1, 0, 1, 1, 1, 0]
        writer = BitWriter()
        for b in pattern:
            writer.write_bit(b)
        reader = BitReader(writer.get_bytes())
        for b in pattern:
            assert reader.read_bit() == b

    def test_large_values_roundtrip(self):
        writer = BitWriter()
        writer.write_bits(0xFFFF, 16)
        writer.write_bits(0x0000, 16)
        writer.write_bits(0xAAAA, 16)
        reader = BitReader(writer.get_bytes())
        assert reader.read_bits(16) == 0xFFFF
        assert reader.read_bits(16) == 0x0000
        assert reader.read_bits(16) == 0xAAAA

    def test_odd_bit_widths_roundtrip(self):
        writer = BitWriter()
        writer.write_bits(0b1, 1)
        writer.write_bits(0b11, 2)
        writer.write_bits(0b111, 3)
        writer.write_bits(0b10101, 5)
        writer.write_bits(0b1100110, 7)
        reader = BitReader(writer.get_bytes())
        assert reader.read_bits(1) == 0b1
        assert reader.read_bits(2) == 0b11
        assert reader.read_bits(3) == 0b111
        assert reader.read_bits(5) == 0b10101
        assert reader.read_bits(7) == 0b1100110
