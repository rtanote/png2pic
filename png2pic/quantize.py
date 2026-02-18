"""Color quantization and dithering for X68000 color modes."""

from __future__ import annotations

import numpy as np
from png2pic.color import rgb_array_to_grbi


# ---------------------------------------------------------------------------
# 65536/32768 color quantization (direct RGB->GRBI)
# ---------------------------------------------------------------------------

def quantize_direct(pixels: np.ndarray, bit_depth: int = 16) -> np.ndarray:
    """Convert RGB888 to GRBI array (for 65536/32768 color modes).

    Returns (H, W) uint16 GRBI array.
    """
    grbi = rgb_array_to_grbi(pixels)
    if bit_depth == 15:
        grbi = grbi & np.uint16(0xFFFE)  # clear I bit
    return grbi


# ---------------------------------------------------------------------------
# Median Cut color quantization
# ---------------------------------------------------------------------------

class MedianCut:
    """Median cut color quantization for palette generation."""

    def quantize(self, pixels: np.ndarray, num_colors: int) -> tuple[np.ndarray, np.ndarray]:
        """Generate palette and map pixels to palette indices.

        Args:
            pixels: (H, W, 3) uint8 RGB array.
            num_colors: Target number of colors (16 or 256).

        Returns:
            (palette, indices) where:
              palette: (num_colors, 3) uint8 RGB array
              indices: (H, W) uint8 index array
        """
        h, w = pixels.shape[:2]
        flat = pixels.reshape(-1, 3).astype(np.float64)

        # Build initial box with all pixels
        boxes = [flat.copy()]

        # Split boxes until we have enough colors
        while len(boxes) < num_colors:
            # Find box with largest range in any channel
            best_idx = 0
            best_range = 0
            for i, box in enumerate(boxes):
                if len(box) < 2:
                    continue
                ranges = box.max(axis=0) - box.min(axis=0)
                max_range = ranges.max()
                if max_range > best_range:
                    best_range = max_range
                    best_idx = i

            if best_range == 0:
                break

            box = boxes.pop(best_idx)
            ranges = box.max(axis=0) - box.min(axis=0)
            split_channel = int(ranges.argmax())

            # Sort by the channel with largest range and split at median
            sorted_idx = box[:, split_channel].argsort()
            box = box[sorted_idx]
            mid = len(box) // 2

            boxes.append(box[:mid])
            boxes.append(box[mid:])

        # Compute palette as mean of each box
        palette = np.zeros((num_colors, 3), dtype=np.uint8)
        for i, box in enumerate(boxes):
            if len(box) > 0:
                palette[i] = np.clip(box.mean(axis=0), 0, 255).astype(np.uint8)

        # Map each pixel to nearest palette color
        indices = self._map_to_palette(flat, palette).reshape(h, w)
        return palette, indices.astype(np.uint8)

    def _map_to_palette(self, flat_pixels: np.ndarray, palette: np.ndarray) -> np.ndarray:
        """Map each pixel to the nearest palette color."""
        # Compute distances: (N, 1, 3) - (1, P, 3) -> (N, P)
        diff = flat_pixels[:, np.newaxis, :] - palette[np.newaxis, :, :].astype(np.float64)
        distances = (diff ** 2).sum(axis=2)
        return distances.argmin(axis=1)


# ---------------------------------------------------------------------------
# Dithering
# ---------------------------------------------------------------------------

class FloydSteinbergDitherer:
    """Floyd-Steinberg error diffusion dithering."""

    def dither(self, pixels: np.ndarray, palette: np.ndarray) -> np.ndarray:
        """Apply Floyd-Steinberg error diffusion.

        Args:
            pixels: (H, W, 3) uint8 RGB array.
            palette: (N, 3) uint8 palette array.

        Returns:
            (H, W) uint8 index array.
        """
        h, w = pixels.shape[:2]
        work = pixels.astype(np.float64).copy()
        indices = np.zeros((h, w), dtype=np.uint8)
        palette_f = palette.astype(np.float64)

        for y in range(h):
            for x in range(w):
                old_pixel = work[y, x].copy()
                # Find nearest palette color
                diff = palette_f - old_pixel
                distances = (diff ** 2).sum(axis=1)
                idx = int(distances.argmin())
                indices[y, x] = idx
                new_pixel = palette_f[idx]
                error = old_pixel - new_pixel

                # Distribute error: 7/16, 3/16, 5/16, 1/16
                if x + 1 < w:
                    work[y, x + 1] += error * (7 / 16)
                if y + 1 < h:
                    if x > 0:
                        work[y + 1, x - 1] += error * (3 / 16)
                    work[y + 1, x] += error * (5 / 16)
                    if x + 1 < w:
                        work[y + 1, x + 1] += error * (1 / 16)

        return indices


class BayerDitherer:
    """Bayer 4x4 ordered dithering."""

    BAYER_4X4 = np.array([
        [0, 8, 2, 10],
        [12, 4, 14, 6],
        [3, 11, 1, 9],
        [15, 7, 13, 5],
    ], dtype=np.float64) / 16.0 - 0.5

    def dither(self, pixels: np.ndarray, palette: np.ndarray) -> np.ndarray:
        """Apply Bayer 4x4 ordered dithering.

        Args:
            pixels: (H, W, 3) uint8 RGB array.
            palette: (N, 3) uint8 palette array.

        Returns:
            (H, W) uint8 index array.
        """
        h, w = pixels.shape[:2]
        palette_f = palette.astype(np.float64)

        # Compute threshold map tiled to image size
        threshold = np.tile(self.BAYER_4X4, (h // 4 + 1, w // 4 + 1))[:h, :w]

        # Scale threshold by color step size
        num_colors = len(palette)
        spread = 256.0 / max(num_colors, 1)

        # Apply dithering offset per pixel
        work = pixels.astype(np.float64).copy()
        for c in range(3):
            work[:, :, c] += threshold * spread

        work = np.clip(work, 0, 255)

        # Map each pixel to nearest palette color
        flat = work.reshape(-1, 3)
        diff = flat[:, np.newaxis, :] - palette_f[np.newaxis, :, :]
        distances = (diff ** 2).sum(axis=2)
        indices = distances.argmin(axis=1).reshape(h, w)

        return indices.astype(np.uint8)
