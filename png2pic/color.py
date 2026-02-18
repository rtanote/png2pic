"""GRBI <-> RGB color space conversion for X68000.

X68000 16-bit color format (GRBI):
  Bit 15..11 = Green (5-bit)
  Bit 10..6  = Red   (5-bit)
  Bit 5..1   = Blue  (5-bit)
  Bit 0      = Intensity (1-bit)
"""

from __future__ import annotations

import numpy as np


def rgb_to_grbi(r: int, g: int, b: int) -> int:
    """Convert RGB888 to GRBI16 using error minimization for I-bit."""
    r5 = (r >> 3) & 0x1F
    g5 = (g >> 3) & 0x1F
    b5 = (b >> 3) & 0x1F

    # Reconstruct RGB for I=0
    r0 = (r5 << 3) | (r5 >> 2)
    g0 = (g5 << 3) | (g5 >> 2)
    b0 = (b5 << 3) | (b5 >> 2)
    err0 = (r - r0) ** 2 + (g - g0) ** 2 + (b - b0) ** 2

    # Reconstruct RGB for I=1 (half-step brighter)
    r1 = min(255, r0 + 4)
    g1 = min(255, g0 + 4)
    b1 = min(255, b0 + 4)
    err1 = (r - r1) ** 2 + (g - g1) ** 2 + (b - b1) ** 2

    i = 1 if err1 < err0 else 0
    return (g5 << 11) | (r5 << 6) | (b5 << 1) | i


def grbi_to_rgb(grbi: int) -> tuple[int, int, int]:
    """Convert GRBI16 to RGB888."""
    g5 = (grbi >> 11) & 0x1F
    r5 = (grbi >> 6) & 0x1F
    b5 = (grbi >> 1) & 0x1F
    i = grbi & 1

    r8 = min(255, ((r5 << 3) | (r5 >> 2)) + i * 4)
    g8 = min(255, ((g5 << 3) | (g5 >> 2)) + i * 4)
    b8 = min(255, ((b5 << 3) | (b5 >> 2)) + i * 4)
    return (r8, g8, b8)


def rgb_array_to_grbi(pixels: np.ndarray) -> np.ndarray:
    """Convert (H, W, 3) uint8 RGB array to (H, W) uint16 GRBI array.

    Uses error minimization for I-bit (Method B).
    """
    r = pixels[:, :, 0].astype(np.int32)
    g = pixels[:, :, 1].astype(np.int32)
    b = pixels[:, :, 2].astype(np.int32)

    r5 = (r >> 3) & 0x1F
    g5 = (g >> 3) & 0x1F
    b5 = (b >> 3) & 0x1F

    # Reconstruct for I=0
    r0 = (r5 << 3) | (r5 >> 2)
    g0 = (g5 << 3) | (g5 >> 2)
    b0 = (b5 << 3) | (b5 >> 2)
    err0 = (r - r0) ** 2 + (g - g0) ** 2 + (b - b0) ** 2

    # Reconstruct for I=1
    r1 = np.minimum(255, r0 + 4)
    g1 = np.minimum(255, g0 + 4)
    b1 = np.minimum(255, b0 + 4)
    err1 = (r - r1) ** 2 + (g - g1) ** 2 + (b - b1) ** 2

    i_bit = (err1 < err0).astype(np.uint16)

    grbi = (g5.astype(np.uint16) << 11) | (r5.astype(np.uint16) << 6) | (b5.astype(np.uint16) << 1) | i_bit
    return grbi


def grbi_array_to_rgb(grbi: np.ndarray) -> np.ndarray:
    """Convert (H, W) uint16 GRBI array to (H, W, 3) uint8 RGB array."""
    g5 = ((grbi >> 11) & 0x1F).astype(np.int32)
    r5 = ((grbi >> 6) & 0x1F).astype(np.int32)
    b5 = ((grbi >> 1) & 0x1F).astype(np.int32)
    i = (grbi & 1).astype(np.int32)

    r8 = np.minimum(255, ((r5 << 3) | (r5 >> 2)) + i * 4).astype(np.uint8)
    g8 = np.minimum(255, ((g5 << 3) | (g5 >> 2)) + i * 4).astype(np.uint8)
    b8 = np.minimum(255, ((b5 << 3) | (b5 >> 2)) + i * 4).astype(np.uint8)

    return np.stack([r8, g8, b8], axis=-1)
