"""Tests for PIC decoder components and integration."""

from png2pic.bitstream import BitReader, BitWriter
from png2pic.pic_decoder import (
    read_length,
    RecentColors,
    decode_chain,
    PicDecoder,
)
import numpy as np
import pytest


class TestReadLength:
    """Test variable-length Elias gamma-like length decoding."""

    def _make_reader(self, bits: list[int]) -> BitReader:
        writer = BitWriter()
        for b in bits:
            writer.write_bit(b)
        return BitReader(writer.get_bytes())

    def test_length_1(self):
        # 0 + 0 -> payload=0, result = 0 + (1<<1) - 1 = 1
        reader = self._make_reader([0, 0])
        assert read_length(reader) == 1

    def test_length_2(self):
        # 0 + 1 -> payload=1, result = 1 + 1 = 2
        reader = self._make_reader([0, 1])
        assert read_length(reader) == 2

    def test_length_3(self):
        # 1 + 0 + 00 -> bits=2, payload=0, result = 0 + 3 = 3
        reader = self._make_reader([1, 0, 0, 0])
        assert read_length(reader) == 3

    def test_length_6(self):
        # 1 + 0 + 11 -> bits=2, payload=3, result = 3 + 3 = 6
        reader = self._make_reader([1, 0, 1, 1])
        assert read_length(reader) == 6

    def test_length_7(self):
        # 1 + 1 + 0 + 000 -> bits=3, payload=0, result = 0 + 7 = 7
        reader = self._make_reader([1, 1, 0, 0, 0, 0])
        assert read_length(reader) == 7

    def test_length_14(self):
        # 1 + 1 + 0 + 111 -> bits=3, payload=7, result = 7 + 7 = 14
        reader = self._make_reader([1, 1, 0, 1, 1, 1])
        assert read_length(reader) == 14

    def test_length_15(self):
        # 1+1+1+0 + 0000 -> bits=4, payload=0, result = 0 + 15 = 15
        reader = self._make_reader([1, 1, 1, 0, 0, 0, 0, 0])
        assert read_length(reader) == 15

    def test_sequential_lengths(self):
        """Encode then decode a series of lengths."""
        from png2pic.pic_encoder import write_length
        values = [1, 2, 3, 6, 7, 14, 15, 30, 31, 62, 100, 512]
        writer = BitWriter()
        for v in values:
            write_length(writer, v)
        reader = BitReader(writer.get_bytes())
        for v in values:
            assert read_length(reader) == v


class TestRecentColors:
    """Test 128-entry LRU color cache."""

    def test_add_and_get(self):
        cache = RecentColors()
        cache.add(0xFF0000)
        # After add, head (MRU) should have the value
        assert cache.get(cache._head) == 0xFF0000

    def test_lru_eviction(self):
        """Adding 128+ entries evicts the oldest."""
        cache = RecentColors()
        for i in range(128):
            cache.add(i + 1)
        # Adding one more should evict the first entry (1)
        cache.add(999)
        # The value 1 should no longer be findable easily
        found = False
        for i in range(128):
            if cache._value[i] == 1:
                found = True
        assert not found

    def test_get_promotes_to_mru(self):
        """Getting a value promotes it to most recently used."""
        cache = RecentColors()
        cache.add(100)
        cache.add(200)
        cache.add(300)
        # Get the entry containing 100 (should promote it)
        for i in range(128):
            if cache._value[i] == 100:
                val = cache.get(i)
                assert val == 100
                assert cache._head == i
                break

    def test_matches_encoder_cache(self):
        """Decoder RecentColors and encoder EncoderColorCache should behave identically."""
        from png2pic.pic_encoder import EncoderColorCache
        dec_cache = RecentColors()
        enc_cache = EncoderColorCache()

        # Add same values to both
        for v in [100, 200, 300, 400, 500]:
            dec_cache.add(v)
            enc_cache.add(v)

        # Get same keys from both
        for key in [0, 2, 4]:
            d = dec_cache.get(key)
            e = enc_cache.get(key)
            assert d == e, f"key={key}: dec={d}, enc={e}"


class TestDecodeChain:
    """Test chain (lightning) decoding."""

    def _make_reader(self, bits: list[int]) -> BitReader:
        writer = BitWriter()
        for b in bits:
            writer.write_bit(b)
        return BitReader(writer.get_bytes())

    def test_immediate_end(self):
        """Chain that ends immediately (000)."""
        pixels = [-1] * 100
        reader = self._make_reader([0, 0, 0])  # code=00, ext=0 -> end
        decode_chain(reader, pixels, 5, 10, 42)
        # No pixels should be set (chain ended immediately)
        assert pixels[15] == -1  # one row below offset 5

    def test_straight_down(self):
        """Chain going straight down for 3 rows."""
        width = 10
        pixels = [-1] * 50
        # 10 (straight), 10 (straight), 10 (straight), 000 (end)
        bits = [1, 0, 1, 0, 1, 0, 0, 0, 0]
        reader = self._make_reader(bits)
        decode_chain(reader, pixels, 5, width, 99)
        assert pixels[15] == 99  # row 1, col 5
        assert pixels[25] == 99  # row 2, col 5
        assert pixels[35] == 99  # row 3, col 5
        assert pixels[45] == -1  # row 4, not reached

    def test_right_shift(self):
        """Chain shifting right by 1 each row."""
        width = 10
        pixels = [-1] * 40
        # 11 (right 1), 11 (right 1), 000 (end)
        bits = [1, 1, 1, 1, 0, 0, 0]
        reader = self._make_reader(bits)
        decode_chain(reader, pixels, 3, width, 77)
        assert pixels[14] == 77  # row 1, col 3+1=4
        assert pixels[25] == 77  # row 2, col 4+1=5

    def test_left_shift(self):
        """Chain shifting left by 1."""
        width = 10
        pixels = [-1] * 30
        # 01 (left 1), 000 (end)
        bits = [0, 1, 0, 0, 0]
        reader = self._make_reader(bits)
        decode_chain(reader, pixels, 5, width, 88)
        assert pixels[14] == 88  # row 1, col 5-1=4

    def test_extended_left2(self):
        """Chain with left 2 (0010)."""
        width = 10
        pixels = [-1] * 30
        # 00 + 1 + 0 (left 2), 000 (end)
        bits = [0, 0, 1, 0, 0, 0, 0]
        reader = self._make_reader(bits)
        decode_chain(reader, pixels, 5, width, 66)
        assert pixels[13] == 66  # row 1, col 5-2=3

    def test_extended_right2(self):
        """Chain with right 2 (0011)."""
        width = 10
        pixels = [-1] * 30
        # 00 + 1 + 1 (right 2), 000 (end)
        bits = [0, 0, 1, 1, 0, 0, 0]
        reader = self._make_reader(bits)
        decode_chain(reader, pixels, 3, width, 55)
        assert pixels[15] == 55  # row 1, col 3+2=5


class TestPicDecoderIntegration:
    """Integration tests for the full PIC decoder."""

    def test_decode_real_pic_files(self):
        """Test decoding real PIC files from dennou directory."""
        from pathlib import Path
        dennou = Path("tests/fixtures/dennou")
        if not dennou.exists():
            pytest.skip("dennou fixtures not available")
        for pic_file in sorted(dennou.glob("*.PIC")):
            data = pic_file.read_bytes()
            decoder = PicDecoder(data)
            pixels = decoder.decode()
            assert pixels.shape == (512, 512, 3)
            assert pixels.dtype == np.uint8
            # Basic sanity: not all zeros (images have content)
            assert pixels.sum() > 0

    def test_roundtrip_encode_decode(self):
        """Basic encode -> decode roundtrip."""
        from png2pic.pic_encoder import PicEncoder
        pixels = np.zeros((8, 8, 3), dtype=np.uint8)
        pixels[:4] = [200, 100, 50]
        pixels[4:] = [50, 100, 200]
        encoder = PicEncoder(pixels, bit_depth=16)
        data = encoder.encode()
        decoder = PicDecoder(data)
        result = decoder.decode()
        # Compare with GRBI-roundtripped expected values
        from png2pic.color import rgb_array_to_grbi, grbi_array_to_rgb
        grbi = rgb_array_to_grbi(pixels)
        expected = grbi_array_to_rgb(grbi)
        np.testing.assert_array_equal(result, expected)
