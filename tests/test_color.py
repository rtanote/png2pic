import numpy as np

from png2pic.color import grbi_to_rgb, rgb_to_grbi, rgb_array_to_grbi, grbi_array_to_rgb


class TestRgbToGrbi:
    def test_black(self):
        grbi = rgb_to_grbi(0, 0, 0)
        assert grbi == 0x0000  # all zeros, I=0

    def test_white(self):
        grbi = rgb_to_grbi(255, 255, 255)
        g5 = (grbi >> 11) & 0x1F
        r5 = (grbi >> 6) & 0x1F
        b5 = (grbi >> 1) & 0x1F
        assert g5 == 31
        assert r5 == 31
        assert b5 == 31

    def test_pure_red(self):
        grbi = rgb_to_grbi(255, 0, 0)
        r5 = (grbi >> 6) & 0x1F
        g5 = (grbi >> 11) & 0x1F
        b5 = (grbi >> 1) & 0x1F
        assert r5 == 31
        assert g5 == 0
        assert b5 == 0

    def test_pure_green(self):
        grbi = rgb_to_grbi(0, 255, 0)
        g5 = (grbi >> 11) & 0x1F
        assert g5 == 31

    def test_pure_blue(self):
        grbi = rgb_to_grbi(0, 0, 255)
        b5 = (grbi >> 1) & 0x1F
        assert b5 == 31

    def test_i_bit_set_for_bright(self):
        # RGB (132, 132, 132) -> 5bit = 16 -> reconstructed 132 (I=0) or 136 (I=1)
        # 132 exactly matches I=0, so I should be 0
        grbi = rgb_to_grbi(132, 132, 132)
        assert (grbi & 1) == 0

    def test_i_bit_optimization(self):
        # RGB (135, 135, 135) -> 5bit = 16 -> I=0: 132, I=1: 136
        # 135 is closer to 136, so I=1 should be preferred
        grbi = rgb_to_grbi(135, 135, 135)
        assert (grbi & 1) == 1


class TestGrbiToRgb:
    def test_black(self):
        assert grbi_to_rgb(0x0000) == (0, 0, 0)

    def test_white_no_i(self):
        # G=31, R=31, B=31, I=0
        grbi = (31 << 11) | (31 << 6) | (31 << 1) | 0
        r, g, b = grbi_to_rgb(grbi)
        assert r == 255
        assert g == 255
        assert b == 255

    def test_white_with_i(self):
        # G=31, R=31, B=31, I=1
        grbi = (31 << 11) | (31 << 6) | (31 << 1) | 1
        r, g, b = grbi_to_rgb(grbi)
        # 255 + 4 clamped to 255
        assert r == 255
        assert g == 255
        assert b == 255

    def test_i_bit_adds_brightness(self):
        # G=16, R=16, B=16, I=0 -> 132
        grbi0 = (16 << 11) | (16 << 6) | (16 << 1) | 0
        r0, g0, b0 = grbi_to_rgb(grbi0)
        # Same but I=1 -> 136
        grbi1 = (16 << 11) | (16 << 6) | (16 << 1) | 1
        r1, g1, b1 = grbi_to_rgb(grbi1)
        assert r1 == r0 + 4
        assert g1 == g0 + 4
        assert b1 == b0 + 4


class TestRoundtrip:
    def test_all_grbi_roundtrip(self):
        """Every GRBI value should survive grbi->rgb->grbi with at most 1 step error."""
        max_diff = 0
        for grbi in range(65536):
            r, g, b = grbi_to_rgb(grbi)
            grbi2 = rgb_to_grbi(r, g, b)
            r2, g2, b2 = grbi_to_rgb(grbi2)
            diff = abs(r - r2) + abs(g - g2) + abs(b - b2)
            max_diff = max(max_diff, diff)
        # Roundtrip through RGB should produce very close results
        # I-bit can flip during roundtrip causing up to ~4 per channel (3*5=15 worst case)
        assert max_diff <= 15


class TestArrayVersions:
    def test_scalar_array_match(self):
        """Vectorized versions should match scalar versions."""
        np.random.seed(42)
        pixels = np.random.randint(0, 256, (8, 8, 3), dtype=np.uint8)

        grbi_array = rgb_array_to_grbi(pixels)
        for y in range(8):
            for x in range(8):
                r, g, b = pixels[y, x]
                expected = rgb_to_grbi(int(r), int(g), int(b))
                assert grbi_array[y, x] == expected, f"Mismatch at ({y},{x})"

    def test_inverse_array_match(self):
        """grbi_array_to_rgb should match grbi_to_rgb for each pixel."""
        np.random.seed(42)
        pixels = np.random.randint(0, 256, (8, 8, 3), dtype=np.uint8)
        grbi_array = rgb_array_to_grbi(pixels)
        rgb_array = grbi_array_to_rgb(grbi_array)

        for y in range(8):
            for x in range(8):
                expected = grbi_to_rgb(int(grbi_array[y, x]))
                actual = tuple(rgb_array[y, x])
                assert actual == expected, f"Mismatch at ({y},{x})"

    def test_shape(self):
        pixels = np.zeros((10, 20, 3), dtype=np.uint8)
        grbi = rgb_array_to_grbi(pixels)
        assert grbi.shape == (10, 20)
        assert grbi.dtype == np.uint16
        rgb = grbi_array_to_rgb(grbi)
        assert rgb.shape == (10, 20, 3)
        assert rgb.dtype == np.uint8
