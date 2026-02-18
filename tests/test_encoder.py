"""Tests for PIC encoder components."""

from png2pic.bitstream import BitReader, BitWriter
from png2pic.pic_encoder import (
    write_length,
    EncoderColorCache,
    encode_chain,
    encode_chain_end,
    PicEncoder,
)
from png2pic.pic_decoder import read_length, decode_chain

import numpy as np


class TestWriteLength:
    """Test variable-length length encoding."""

    def test_length_roundtrip_small(self):
        """Roundtrip for small values 1-30."""
        for value in range(1, 31):
            writer = BitWriter()
            write_length(writer, value)
            reader = BitReader(writer.get_bytes())
            decoded = read_length(reader)
            assert decoded == value, f"Length {value}: decoded as {decoded}"

    def test_length_roundtrip_large(self):
        """Roundtrip for larger values."""
        for value in [31, 62, 100, 255, 512, 1000, 4096]:
            writer = BitWriter()
            write_length(writer, value)
            reader = BitReader(writer.get_bytes())
            decoded = read_length(reader)
            assert decoded == value

    def test_sequential_roundtrip(self):
        """Encode then decode a series of lengths in sequence."""
        values = [1, 2, 3, 6, 7, 14, 15, 30, 31, 62, 100, 512]
        writer = BitWriter()
        for v in values:
            write_length(writer, v)
        reader = BitReader(writer.get_bytes())
        for v in values:
            assert read_length(reader) == v


class TestEncoderColorCache:
    """Test encoder's LRU color cache."""

    def test_add_and_find(self):
        cache = EncoderColorCache()
        cache.add(0xFF0000)
        idx = cache.find(0xFF0000)
        assert idx >= 0

    def test_find_not_present(self):
        cache = EncoderColorCache()
        cache.add(0xFF0000)
        idx = cache.find(0x00FF00)
        assert idx == -1

    def test_find_promotes(self):
        """Finding a value should promote it to MRU."""
        cache = EncoderColorCache()
        cache.add(100)
        cache.add(200)
        cache.add(300)
        idx = cache.find(100)
        assert idx >= 0
        assert cache._head == idx

    def test_cache_matches_decoder(self):
        """Encoder and decoder caches produce same results for same operations."""
        from png2pic.pic_decoder import RecentColors
        enc = EncoderColorCache()
        dec = RecentColors()
        for v in [10, 20, 30, 40, 50]:
            enc.add(v)
            dec.add(v)
        for k in range(5):
            assert enc.get(k) == dec.get(k)


class TestChainEncoding:
    """Test chain encoding/decoding roundtrip."""

    def test_no_chain(self):
        """No chain flag should be decodable."""
        writer = BitWriter()
        encode_chain_end(writer)
        reader = BitReader(writer.get_bytes())
        flag = reader.read_bit()
        assert flag == 0

    def test_straight_down_chain(self):
        """Chain going straight down."""
        offsets = [0, 0, 0]
        writer = BitWriter()
        encode_chain(writer, offsets)
        reader = BitReader(writer.get_bytes())
        # Read chain flag
        flag = reader.read_bit()
        assert flag == 1
        # Decode and verify
        pixels = [-1] * 50
        decode_chain(reader, pixels, 5, 10, 42)
        assert pixels[15] == 42  # row 1
        assert pixels[25] == 42  # row 2
        assert pixels[35] == 42  # row 3

    def test_mixed_chain(self):
        """Chain with mixed directions."""
        offsets = [1, -1, 0, 2, -2]
        writer = BitWriter()
        encode_chain(writer, offsets)
        reader = BitReader(writer.get_bytes())
        flag = reader.read_bit()
        assert flag == 1
        width = 20
        pixels = [-1] * 200
        start = 25  # row 1, col 5
        decode_chain(reader, pixels, start, width, 99)
        # Verify positions: start=col5, +1=col6, -1=col5, 0=col5, +2=col7, -2=col5
        expected = [
            start + width + 1,        # row 2, col 6
            start + 2*width,           # row 3, col 5
            start + 3*width,           # row 4, col 5
            start + 4*width + 2,       # row 5, col 7
            start + 5*width,           # row 6, col 5
        ]
        for pos in expected:
            assert pixels[pos] == 99, f"Expected pixel at {pos} to be 99"


class TestPicEncoderIntegration:
    """Integration tests for the full PIC encoder."""

    def test_solid_black(self):
        """Solid black image should encode to minimal size."""
        pixels = np.zeros((8, 8, 3), dtype=np.uint8)
        enc = PicEncoder(pixels, bit_depth=16)
        data = enc.encode()
        assert len(data) > 0
        # Decode back
        from png2pic.pic_decoder import PicDecoder
        dec = PicDecoder(data)
        result = dec.decode()
        np.testing.assert_array_equal(result, pixels)

    def test_solid_color(self):
        """Solid non-black color."""
        pixels = np.full((8, 8, 3), [200, 100, 50], dtype=np.uint8)
        enc = PicEncoder(pixels, bit_depth=16)
        data = enc.encode()
        from png2pic.pic_decoder import PicDecoder
        dec = PicDecoder(data)
        result = dec.decode()
        # Check with GRBI roundtrip
        from png2pic.color import rgb_array_to_grbi, grbi_array_to_rgb
        expected = grbi_array_to_rgb(rgb_array_to_grbi(pixels))
        np.testing.assert_array_equal(result, expected)

    def test_15bit_mode(self):
        """15-bit (32768 color) mode encoding."""
        pixels = np.zeros((8, 8, 3), dtype=np.uint8)
        pixels[:4] = [255, 0, 0]
        pixels[4:] = [0, 0, 255]
        enc = PicEncoder(pixels, bit_depth=15)
        data = enc.encode()
        from png2pic.pic_decoder import PicDecoder
        dec = PicDecoder(data)
        result = dec.decode()
        assert result.shape == (8, 8, 3)
        # Should have two distinct color blocks
        assert not np.array_equal(result[:4], result[4:])
