"""Tests for color quantization and dithering."""

import numpy as np

from png2pic.quantize import (
    quantize_direct,
    MedianCut,
    FloydSteinbergDitherer,
    BayerDitherer,
)


class TestQuantizeDirect:
    def test_shape_65536(self):
        pixels = np.zeros((8, 8, 3), dtype=np.uint8)
        grbi = quantize_direct(pixels, bit_depth=16)
        assert grbi.shape == (8, 8)
        assert grbi.dtype == np.uint16

    def test_shape_32768(self):
        pixels = np.zeros((8, 8, 3), dtype=np.uint8)
        grbi = quantize_direct(pixels, bit_depth=15)
        assert grbi.shape == (8, 8)
        # I bit should be 0 for 32768 color mode
        assert (grbi & 1).sum() == 0


class TestMedianCut:
    def test_basic_256(self):
        np.random.seed(42)
        pixels = np.random.randint(0, 256, (16, 16, 3), dtype=np.uint8)
        mc = MedianCut()
        palette, indices = mc.quantize(pixels, 256)
        assert palette.shape == (256, 3)
        assert indices.shape == (16, 16)
        assert indices.dtype == np.uint8
        assert indices.max() < 256

    def test_basic_16(self):
        np.random.seed(42)
        pixels = np.random.randint(0, 256, (16, 16, 3), dtype=np.uint8)
        mc = MedianCut()
        palette, indices = mc.quantize(pixels, 16)
        assert palette.shape == (16, 3)
        assert indices.max() < 16

    def test_solid_color(self):
        """A solid color image should produce a palette with that color."""
        pixels = np.full((8, 8, 3), [100, 150, 200], dtype=np.uint8)
        mc = MedianCut()
        palette, indices = mc.quantize(pixels, 16)
        # The dominant color should be very close to the original
        main_color = palette[indices[0, 0]]
        assert abs(int(main_color[0]) - 100) <= 1
        assert abs(int(main_color[1]) - 150) <= 1
        assert abs(int(main_color[2]) - 200) <= 1

    def test_two_colors(self):
        """An image with 2 distinct colors should produce a palette containing both."""
        pixels = np.zeros((8, 8, 3), dtype=np.uint8)
        pixels[:4] = [255, 0, 0]
        pixels[4:] = [0, 0, 255]
        mc = MedianCut()
        palette, indices = mc.quantize(pixels, 16)
        # Both colors should be in the palette
        colors_used = set(indices.flatten())
        assert len(colors_used) >= 2


class TestFloydSteinberg:
    def test_output_shape(self):
        np.random.seed(42)
        pixels = np.random.randint(0, 256, (16, 16, 3), dtype=np.uint8)
        palette = np.array([[0, 0, 0], [255, 255, 255]], dtype=np.uint8)
        ditherer = FloydSteinbergDitherer()
        indices = ditherer.dither(pixels, palette)
        assert indices.shape == (16, 16)
        assert indices.dtype == np.uint8
        assert indices.max() <= 1

    def test_preserves_extremes(self):
        """Pure black and white should map correctly."""
        pixels = np.zeros((4, 4, 3), dtype=np.uint8)
        pixels[:2] = 0
        pixels[2:] = 255
        palette = np.array([[0, 0, 0], [255, 255, 255]], dtype=np.uint8)
        ditherer = FloydSteinbergDitherer()
        indices = ditherer.dither(pixels, palette)
        assert (indices[:2] == 0).all()
        assert (indices[2:] == 1).all()


class TestBayerDither:
    def test_output_shape(self):
        np.random.seed(42)
        pixels = np.random.randint(0, 256, (16, 16, 3), dtype=np.uint8)
        palette = np.array([[0, 0, 0], [255, 255, 255]], dtype=np.uint8)
        ditherer = BayerDitherer()
        indices = ditherer.dither(pixels, palette)
        assert indices.shape == (16, 16)
        assert indices.dtype == np.uint8
        assert indices.max() <= 1

    def test_preserves_extremes(self):
        """Pure black and white should map correctly."""
        pixels = np.zeros((4, 4, 3), dtype=np.uint8)
        pixels[:2] = 0
        pixels[2:] = 255
        palette = np.array([[0, 0, 0], [255, 255, 255]], dtype=np.uint8)
        ditherer = BayerDitherer()
        indices = ditherer.dither(pixels, palette)
        assert (indices[:2] == 0).all()
        assert (indices[2:] == 1).all()
