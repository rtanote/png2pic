"""Roundtrip tests: encode -> decode -> compare pixels."""

import numpy as np

from png2pic.pic_encoder import encode_pic
from png2pic.pic_decoder import decode_pic


def _assert_pixel_match(original_grbi: np.ndarray, decoded_rgb: np.ndarray,
                        msg: str = "") -> None:
    """Compare original GRBI buffer with decoded RGB result.

    Since we're checking the byte-level roundtrip, we convert the original
    GRBI to RGB for comparison.
    """
    from png2pic.color import grbi_array_to_rgb
    expected_rgb = grbi_array_to_rgb(original_grbi)
    np.testing.assert_array_equal(decoded_rgb, expected_rgb,
                                  err_msg=f"Pixel mismatch {msg}")


class TestRoundtripSimple:
    """Test encode -> decode roundtrip with simple patterns."""

    def test_solid_black(self):
        """Solid black 4x4 image."""
        pixels = np.zeros((4, 4, 3), dtype=np.uint8)
        data = encode_pic(pixels, bit_depth=16)
        header, decoded = decode_pic(data)
        assert header.width == 4
        assert header.height == 4
        np.testing.assert_array_equal(decoded, pixels)

    def test_solid_color(self):
        """Solid red 8x8 image."""
        pixels = np.full((8, 8, 3), [255, 0, 0], dtype=np.uint8)
        data = encode_pic(pixels, bit_depth=16)
        header, decoded = decode_pic(data)
        # After GRBI roundtrip, colors may shift slightly
        from png2pic.color import rgb_array_to_grbi, grbi_array_to_rgb
        grbi = rgb_array_to_grbi(pixels)
        expected = grbi_array_to_rgb(grbi)
        np.testing.assert_array_equal(decoded, expected)

    def test_two_colors_horizontal(self):
        """Horizontal two-color stripe: left half red, right half blue."""
        pixels = np.zeros((4, 8, 3), dtype=np.uint8)
        pixels[:, :4] = [255, 0, 0]
        pixels[:, 4:] = [0, 0, 255]
        data = encode_pic(pixels, bit_depth=16)
        header, decoded = decode_pic(data)
        from png2pic.color import rgb_array_to_grbi, grbi_array_to_rgb
        grbi = rgb_array_to_grbi(pixels)
        expected = grbi_array_to_rgb(grbi)
        np.testing.assert_array_equal(decoded, expected)

    def test_vertical_stripes(self):
        """Vertical stripes: alternating columns of black and white."""
        pixels = np.zeros((4, 8, 3), dtype=np.uint8)
        for x in range(0, 8, 2):
            pixels[:, x] = [255, 255, 255]
        data = encode_pic(pixels, bit_depth=16)
        header, decoded = decode_pic(data)
        from png2pic.color import rgb_array_to_grbi, grbi_array_to_rgb
        grbi = rgb_array_to_grbi(pixels)
        expected = grbi_array_to_rgb(grbi)
        np.testing.assert_array_equal(decoded, expected)

    def test_gradient(self):
        """Horizontal gradient from black to white."""
        pixels = np.zeros((4, 16, 3), dtype=np.uint8)
        for x in range(16):
            v = x * 17  # 0, 17, 34, ..., 255
            pixels[:, x] = [v, v, v]
        data = encode_pic(pixels, bit_depth=16)
        header, decoded = decode_pic(data)
        from png2pic.color import rgb_array_to_grbi, grbi_array_to_rgb
        grbi = rgb_array_to_grbi(pixels)
        expected = grbi_array_to_rgb(grbi)
        np.testing.assert_array_equal(decoded, expected)

    def test_checkerboard(self):
        """2x2 checkerboard pattern."""
        pixels = np.zeros((8, 8, 3), dtype=np.uint8)
        for y in range(8):
            for x in range(8):
                if (x + y) % 2 == 0:
                    pixels[y, x] = [255, 255, 255]
        data = encode_pic(pixels, bit_depth=16)
        header, decoded = decode_pic(data)
        from png2pic.color import rgb_array_to_grbi, grbi_array_to_rgb
        grbi = rgb_array_to_grbi(pixels)
        expected = grbi_array_to_rgb(grbi)
        np.testing.assert_array_equal(decoded, expected)
