"""PIC format encoder (compression engine).

Implements the Yanagisawa PIC compression algorithm:
- Length-coded runs between color change points
- 128-entry LRU color cache for efficient color encoding
- Chain (lightning) encoding for vertical contour compression
- Whole-pixel processing (15/16-bit colors as atomic values)

Reference: RECOIL project, YanagisawaPicLoader.cs
"""

from __future__ import annotations

from png2pic.bitstream import BitWriter
from png2pic.pic_header import PicHeader, write_header
from png2pic.color import rgb_to_grbi, grbi_to_rgb

import numpy as np


# ---------------------------------------------------------------------------
# Length encoder (Elias gamma-like variable-length code)
# ---------------------------------------------------------------------------

def write_length(writer: BitWriter, value: int) -> None:
    """Write a variable-length encoded length value.

    Inverse of read_length in pic_decoder.py.
    Count leading 1-bits to determine payload size.
      0x          -> 1-2
      10xx        -> 3-6
      110xxx      -> 7-14
      1110xxxx    -> 15-30
      ...
    """
    # Find number of payload bits needed
    bits = 1
    while value >= (1 << (bits + 1)) - 1:
        bits += 1
    # Write (bits - 1) ones followed by a zero
    for _ in range(bits - 1):
        writer.write_bit(1)
    writer.write_bit(0)
    # Write payload
    payload = value - ((1 << bits) - 1)
    writer.write_bits(payload, bits)


# ---------------------------------------------------------------------------
# 128-entry LRU color cache for encoding
# ---------------------------------------------------------------------------

class EncoderColorCache:
    """128-entry LRU cache with lookup support for the encoder.

    Same structure as RecentColors in the decoder, but adds a find()
    method to check if a color is already cached.
    """

    COUNT = 128

    def __init__(self) -> None:
        self._value = [0] * self.COUNT
        self._prev = [(i + 1) & (self.COUNT - 1) for i in range(self.COUNT)]
        self._next = [(i - 1) & (self.COUNT - 1) for i in range(self.COUNT)]
        self._head = 0

    def add(self, value: int) -> None:
        """Store a new value, evicting the least recently used entry."""
        self._head = self._prev[self._head]
        self._value[self._head] = value

    def get(self, key: int) -> int:
        """Retrieve value by key and promote to MRU."""
        if key != self._head:
            prev_k = self._prev[key]
            next_k = self._next[key]
            self._next[prev_k] = next_k
            self._prev[next_k] = prev_k
            tail = self._prev[self._head]
            self._next[tail] = key
            self._prev[key] = tail
            self._prev[self._head] = key
            self._next[key] = self._head
            self._head = key
        return self._value[key]

    def find(self, value: int) -> int:
        """Find value in cache, promote to MRU, return key. Returns -1 if not found."""
        for i in range(self.COUNT):
            if self._value[i] == value:
                self.get(i)  # promote to MRU
                return i
        return -1


# ---------------------------------------------------------------------------
# Chain (lightning) encoder
# ---------------------------------------------------------------------------

def encode_chain_end(writer: BitWriter) -> None:
    """Encode 'no chain' (chain_flag = 0)."""
    writer.write_bit(0)


def encode_chain(writer: BitWriter, offsets: list[int]) -> None:
    """Encode a chain with the given horizontal offsets per row.

    Each offset is the horizontal displacement for the next row.
    Chain direction encoding:
      00 + 0      = end chain
      00 + 1 + 0  = left 2
      00 + 1 + 1  = right 2
      01          = left 1
      10          = straight down (offset 0)
      11          = right 1
    """
    writer.write_bit(1)  # chain exists
    for dx in offsets:
        if dx == 0:
            writer.write_bits(0b10, 2)  # straight down
        elif dx == -1:
            writer.write_bits(0b01, 2)  # left 1
        elif dx == 1:
            writer.write_bits(0b11, 2)  # right 1
        elif dx == -2:
            writer.write_bits(0b00, 2)  # extended
            writer.write_bit(1)  # not end
            writer.write_bit(0)  # left 2
        elif dx == 2:
            writer.write_bits(0b00, 2)  # extended
            writer.write_bit(1)  # not end
            writer.write_bit(1)  # right 2
    # End chain
    writer.write_bits(0b00, 2)
    writer.write_bit(0)


# ---------------------------------------------------------------------------
# PIC Encoder
# ---------------------------------------------------------------------------

class PicEncoder:
    """Encode raw pixel data to PIC format."""

    def __init__(self, pixels: np.ndarray, bit_depth: int = 16,
                 comment: str = "png2pic") -> None:
        self.pixels = pixels
        self.bit_depth = bit_depth
        self.comment = comment
        self.height, self.width = pixels.shape[:2]

    def encode(self) -> bytes:
        """Encode the image to PIC format bytes."""
        header = PicHeader(
            comment=self.comment,
            mode=0,
            bit_depth=self.bit_depth,
            width=self.width,
            height=self.height,
        )
        header_bytes = write_header(header)

        # Convert RGB pixels to GRBI and packed RGB
        grbi_values, packed_rgb = self._prepare_pixels()

        # Build palette for paletted modes
        palette_bytes = b""
        if self.bit_depth in (4, 8):
            palette_bytes = self._build_palette_bytes()

        # Find change points and chains
        total_pixels = self.width * self.height
        change_points = self._find_change_points(packed_rgb, total_pixels)
        chains = self._build_chains(packed_rgb, change_points)

        # Encode compressed data
        writer = BitWriter()
        self._encode_stream(writer, grbi_values, packed_rgb, change_points,
                            chains, total_pixels)

        return header_bytes + palette_bytes + writer.get_bytes()

    def _prepare_pixels(self) -> tuple[list[int], list[int]]:
        """Convert RGB pixel array to GRBI values and packed RGB.

        Returns (grbi_values, packed_rgb) where each is a flat list
        of length width*height.
        """
        h, w = self.height, self.width
        grbi_values = []
        packed_rgb = []

        if self.pixels.ndim == 2:
            # Already quantized indices - need palette info
            # This case handles paletted modes from quantizer
            flat = self.pixels.flatten()
            for idx in flat:
                idx = int(idx)
                grbi_values.append(idx)
                packed_rgb.append(idx)  # For paletted, index IS the color identity
            return grbi_values, packed_rgb

        for y in range(h):
            for x in range(w):
                r, g, b = int(self.pixels[y, x, 0]), int(self.pixels[y, x, 1]), int(self.pixels[y, x, 2])
                grbi = rgb_to_grbi(r, g, b)
                if self.bit_depth == 15:
                    grbi &= 0xFFFE  # clear I bit
                # Compute packed RGB from GRBI roundtrip (to match decoder)
                rr, gg, bb = grbi_to_rgb(grbi)
                packed = (rr << 16) | (gg << 8) | bb
                grbi_values.append(grbi)
                packed_rgb.append(packed)

        return grbi_values, packed_rgb

    def _build_palette_bytes(self) -> bytes:
        """Build palette data for paletted modes from quantizer output."""
        # For paletted modes, the pixels array contains indices
        # We need to write the GRBI palette
        # This is a placeholder - paletted encoding needs palette from quantizer
        num_colors = 1 << self.bit_depth
        result = bytearray(num_colors * 2)
        # Fill with identity mapping for now
        for i in range(num_colors):
            result[i * 2] = (i >> 8) & 0xFF
            result[i * 2 + 1] = i & 0xFF
        return bytes(result)

    def _find_change_points(self, packed_rgb: list[int],
                            total_pixels: int) -> list[int]:
        """Find positions where color changes.

        Returns sorted list of pixel positions where a new color begins.
        Initial color is 0 (black).
        """
        changes = []
        current = 0  # initial color (black, matches decoder)
        for pos in range(total_pixels):
            if packed_rgb[pos] != current:
                changes.append(pos)
                current = packed_rgb[pos]
        return changes

    def _build_chains(self, packed_rgb: list[int],
                      change_points: list[int]) -> dict[int, list[int]]:
        """Build chain data for each change point.

        A chain projects a color boundary downward. For each change point,
        check if the same color boundary exists on subsequent rows with
        small horizontal offset.

        Returns dict: change_point_pos -> list of horizontal offsets
        """
        w = self.width
        h = self.height
        chains: dict[int, list[int]] = {}

        # Set of positions already claimed by chains
        claimed: set[int] = set()

        for cp in change_points:
            if cp in claimed:
                continue

            y = cp // w
            x = cp % w
            color = packed_rgb[cp]

            offsets = []
            cx = x
            for row in range(y + 1, h):
                # Look for the same color appearing near cx on this row
                best_dx = None
                for dx in [0, -1, 1, -2, 2]:
                    nx = cx + dx
                    if nx < 0 or nx >= w:
                        continue
                    npos = row * w + nx
                    if packed_rgb[npos] == color and npos not in claimed:
                        # Check it's actually a change point (different from left neighbor)
                        left_color = packed_rgb[npos - 1] if nx > 0 else -1
                        if left_color != color:
                            best_dx = dx
                            break

                if best_dx is None:
                    break

                cx += best_dx
                npos = row * w + cx
                offsets.append(best_dx)
                claimed.add(npos)

            if offsets:
                chains[cp] = offsets

        return chains

    def _encode_stream(self, writer: BitWriter, grbi_values: list[int],
                       packed_rgb: list[int], change_points: list[int],
                       chains: dict[int, list[int]],
                       total_pixels: int) -> None:
        """Encode the compressed pixel data stream."""
        cache = EncoderColorCache()
        is_paletted = self.bit_depth <= 8

        prev_pos = -1  # virtual start position

        for cp_pos in change_points:
            # Length from previous position to this change point
            length = cp_pos - prev_pos
            write_length(writer, length)

            # Encode color
            if is_paletted:
                writer.write_bits(grbi_values[cp_pos], self.bit_depth)
            else:
                color_packed = packed_rgb[cp_pos]
                cache_idx = cache.find(color_packed)
                if cache_idx >= 0:
                    writer.write_bit(1)  # cached
                    writer.write_bits(cache_idx, 7)
                else:
                    writer.write_bit(0)  # raw color
                    grbi = grbi_values[cp_pos]
                    if self.bit_depth == 15:
                        writer.write_bits(grbi >> 1, 15)
                    else:
                        writer.write_bits(grbi, 16)
                    cache.add(color_packed)

            # Encode chain
            if cp_pos in chains:
                encode_chain(writer, chains[cp_pos])
            else:
                encode_chain_end(writer)

            prev_pos = cp_pos

        # Write trailing length for remaining pixels
        remaining_length = total_pixels - prev_pos
        if remaining_length > 0:
            write_length(writer, remaining_length)


def encode_pic(pixels: np.ndarray, bit_depth: int = 16,
               comment: str = "png2pic") -> bytes:
    """Convenience function: encode RGB array to PIC bytes."""
    encoder = PicEncoder(pixels, bit_depth=bit_depth, comment=comment)
    return encoder.encode()
