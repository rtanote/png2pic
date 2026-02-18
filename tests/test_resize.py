"""Tests for PNG loading and resize."""

import numpy as np
from PIL import Image
import tempfile
import os

from png2pic.resize import load_png, resize_image, parse_resize_arg
import pytest


@pytest.fixture
def tmp_png(tmp_path):
    """Create a temporary RGB PNG file."""
    img = Image.new("RGB", (32, 24), (128, 64, 32))
    path = str(tmp_path / "test.png")
    img.save(path)
    return path


@pytest.fixture
def tmp_rgba_png(tmp_path):
    """Create a temporary RGBA PNG file."""
    img = Image.new("RGBA", (32, 24), (128, 64, 32, 200))
    path = str(tmp_path / "test_rgba.png")
    img.save(path)
    return path


@pytest.fixture
def tmp_gray_png(tmp_path):
    """Create a temporary grayscale PNG file."""
    img = Image.new("L", (32, 24), 128)
    path = str(tmp_path / "test_gray.png")
    img.save(path)
    return path


@pytest.fixture
def tmp_palette_png(tmp_path):
    """Create a temporary palette PNG file."""
    img = Image.new("P", (32, 24))
    img.putpalette([i % 256 for i in range(768)])
    path = str(tmp_path / "test_palette.png")
    img.save(path)
    return path


class TestLoadPng:
    def test_load_rgb(self, tmp_png):
        pixels = load_png(tmp_png)
        assert pixels.shape == (24, 32, 3)
        assert pixels.dtype == np.uint8
        assert tuple(pixels[0, 0]) == (128, 64, 32)

    def test_load_rgba(self, tmp_rgba_png):
        pixels = load_png(tmp_rgba_png, background_color=(0, 0, 0))
        assert pixels.shape == (24, 32, 3)
        assert pixels.dtype == np.uint8

    def test_load_grayscale(self, tmp_gray_png):
        pixels = load_png(tmp_gray_png)
        assert pixels.shape == (24, 32, 3)
        assert pixels[0, 0, 0] == pixels[0, 0, 1] == pixels[0, 0, 2]

    def test_load_palette(self, tmp_palette_png):
        pixels = load_png(tmp_palette_png)
        assert pixels.shape == (24, 32, 3)


class TestResize:
    def test_resize_basic(self):
        pixels = np.zeros((100, 200, 3), dtype=np.uint8)
        result = resize_image(pixels, 50, 50, keep_aspect=False)
        assert result.shape == (50, 50, 3)

    def test_resize_keep_aspect(self):
        pixels = np.zeros((100, 200, 3), dtype=np.uint8)
        result = resize_image(pixels, 100, 100, keep_aspect=True)
        assert result.shape == (100, 100, 3)

    def test_resize_lanczos(self):
        pixels = np.random.randint(0, 256, (64, 64, 3), dtype=np.uint8)
        result = resize_image(pixels, 32, 32, method="lanczos")
        assert result.shape == (32, 32, 3)

    def test_resize_bicubic(self):
        pixels = np.random.randint(0, 256, (64, 64, 3), dtype=np.uint8)
        result = resize_image(pixels, 32, 32, method="bicubic")
        assert result.shape == (32, 32, 3)


class TestParseResizeArg:
    def test_preset(self):
        assert parse_resize_arg("512x512") == (512, 512)
        assert parse_resize_arg("768x512") == (768, 512)

    def test_custom(self):
        assert parse_resize_arg("320x240") == (320, 240)

    def test_invalid(self):
        with pytest.raises(ValueError):
            parse_resize_arg("invalid")
