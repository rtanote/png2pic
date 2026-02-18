"""PIC format decoder (decompression engine).

Implements the Yanagisawa PIC decompression algorithm:
- Length-coded run fills between color change points
- 128-entry LRU color cache for efficient color encoding
- Chain (lightning) encoding for vertical contour compression
- Whole-pixel processing (15/16-bit colors as atomic values)

Reference: RECOIL project (DecodeX68KPicScreen), YanagisawaPicLoader.cs
"""

from __future__ import annotations

from png2pic.bitstream import BitReader
from png2pic.pic_header import PicHeader, parse_header
from png2pic.color import grbi_to_rgb

import numpy as np


# ---------------------------------------------------------------------------
# Length decoder (Elias gamma-like variable-length code)
# ---------------------------------------------------------------------------

def read_length(reader: BitReader) -> int:
    """Read a variable-length encoded length value.

    Encoding: count leading 1-bits to determine payload size.
      0x          -> 1-2
      10xx        -> 3-6
      110xxx      -> 7-14
      1110xxxx    -> 15-30
      ...
    """
    bits = 1
    while bits < 21:
        b = reader.read_bit()
        if b == 0:
            payload = reader.read_bits(bits)
            return payload + (1 << bits) - 1
        bits += 1
    raise ValueError("read_length: exceeded maximum bit count")


# ---------------------------------------------------------------------------
# 128-entry LRU color cache (doubly-linked ring buffer)
# ---------------------------------------------------------------------------

class RecentColors:
    """128-entry LRU cache for recently used colors.

    Uses a doubly-linked ring buffer with array-based indices.
    Matches RECOIL's RecentInts implementation.
    """

    COUNT = 128

    def __init__(self) -> None:
        self._value = [0] * self.COUNT
        self._prev = [(i + 1) & (self.COUNT - 1) for i in range(self.COUNT)]
        self._next = [(i - 1) & (self.COUNT - 1) for i in range(self.COUNT)]
        self._head = 0  # most recently used

    def add(self, value: int) -> None:
        """Store a new value, evicting the least recently used entry."""
        # Make LRU the MRU
        self._head = self._prev[self._head]
        # Store MRU value
        self._value[self._head] = value

    def get(self, key: int) -> int:
        """Retrieve value by key and promote to most recently used."""
        if key != self._head:
            # Disconnect key from list
            prev_k = self._prev[key]
            next_k = self._next[key]
            self._next[prev_k] = next_k
            self._prev[next_k] = prev_k

            # Insert key as MRU (before current head)
            tail = self._prev[self._head]
            self._next[tail] = key
            self._prev[key] = tail
            self._prev[self._head] = key
            self._next[key] = self._head
            self._head = key

        return self._value[key]


# ---------------------------------------------------------------------------
# Chain (lightning) decoder
# ---------------------------------------------------------------------------

def decode_chain(reader: BitReader, pixels: list[int],
                 offset: int, width: int, color: int) -> None:
    """Decode a vertical chain and place pixels downward.

    Chain direction encoding:
      00 + 0      = end chain
      00 + 1 + 0  = left 2
      00 + 1 + 1  = right 2
      01          = left 1
      10          = straight down
      11          = right 1

    After each direction, advance one row and place the color.
    """
    pixels_length = len(pixels)
    while True:
        code = reader.read_bits(2)
        if code == 0:
            # 00: end chain or extended move
            ext = reader.read_bit()
            if ext == 0:
                return  # end chain
            # Extended: read direction
            direction = reader.read_bit()
            if direction == 0:
                offset -= 2  # left 2
            else:
                offset += 2  # right 2
        elif code == 1:
            offset -= 1  # left 1
        elif code == 2:
            pass  # straight down
        elif code == 3:
            offset += 1  # right 1

        offset += width  # advance one row
        if offset >= pixels_length:
            return
        pixels[offset] = color


# ---------------------------------------------------------------------------
# PIC Decoder
# ---------------------------------------------------------------------------

class PicDecoder:
    """Decode a PIC file to raw pixel data."""

    def __init__(self, data: bytes) -> None:
        self.header, self._data_offset = parse_header(data)
        self._raw_data = data

    def decode(self) -> np.ndarray:
        """Decode PIC file and return (H, W, 3) uint8 RGB array."""
        h = self.header
        offset = self._data_offset

        # Parse palette for paletted modes
        palette = None
        if h.bit_depth in (4, 8):
            num_colors = 1 << h.bit_depth
            palette = []
            for i in range(num_colors):
                pos = offset + i * 2
                grbi = (self._raw_data[pos] << 8) | self._raw_data[pos + 1]
                palette.append(self._grbi_to_packed_rgb(grbi))
            offset += num_colors * 2

        reader = BitReader(self._raw_data[offset:])
        pixels_length = h.width * h.height

        # Initialize all pixels to -1 (unfilled marker)
        pixels = [-1] * pixels_length

        # LRU color cache (128 entries)
        colors_cache = RecentColors()

        # Current color (packed RGB as int: 0x00RRGGBB)
        color = 0
        pixels_offset = -1

        while True:
            # Read length (distance to next color change point)
            length = read_length(reader)

            # Fill (length - 1) pixels with current color
            count = length - 1
            while count > 0:
                pixels_offset += 1
                if pixels_offset >= pixels_length:
                    break
                got = pixels[pixels_offset]
                if got < 0:
                    # Unfilled: set to current color
                    pixels[pixels_offset] = color
                else:
                    # Chain-placed: adopt as current color
                    color = got
                count -= 1

            if pixels_offset >= pixels_length - 1:
                break

            # Read new color at change point
            if h.bit_depth <= 8:
                # Paletted mode: read palette index
                idx = reader.read_bits(h.bit_depth)
                color = palette[idx]
            else:
                # High-color mode: raw color or cached
                flag = reader.read_bit()
                if flag == 0:
                    # Raw color
                    raw = reader.read_bits(h.bit_depth)
                    if h.bit_depth == 15:
                        raw <<= 1  # shift to 16-bit GRBI with I=0
                    color = self._grbi_to_packed_rgb(raw)
                    colors_cache.add(color)
                else:
                    # Cached color (7-bit index)
                    cache_idx = reader.read_bits(7)
                    color = colors_cache.get(cache_idx)

            # Place color at the change point
            pixels_offset += 1
            if pixels_offset >= pixels_length:
                break
            pixels[pixels_offset] = color

            if pixels_offset >= pixels_length - 1:
                break

            # Read chain flag
            chain_flag = reader.read_bit()
            if chain_flag == 1:
                decode_chain(reader, pixels, pixels_offset, h.width, color)

        # Fill any remaining unfilled pixels with the last color
        for i in range(pixels_length):
            if pixels[i] < 0:
                pixels[i] = color

        return self._pixels_to_array(pixels, h.width, h.height)

    @staticmethod
    def _grbi_to_packed_rgb(grbi: int) -> int:
        """Convert 16-bit GRBI to packed RGB int (0x00RRGGBB).

        Matches RECOIL's GetX68KColor for compatibility.
        """
        r, g, b = grbi_to_rgb(grbi)
        return (r << 16) | (g << 8) | b

    @staticmethod
    def _pixels_to_array(pixels: list[int], width: int, height: int) -> np.ndarray:
        """Convert packed RGB pixel list to (H, W, 3) uint8 numpy array."""
        result = np.zeros((height, width, 3), dtype=np.uint8)
        for i, packed in enumerate(pixels):
            y = i // width
            x = i % width
            result[y, x, 0] = (packed >> 16) & 0xFF
            result[y, x, 1] = (packed >> 8) & 0xFF
            result[y, x, 2] = packed & 0xFF
        return result


def decode_pic(data: bytes) -> tuple[PicHeader, np.ndarray]:
    """Convenience function: decode PIC data to header + RGB array."""
    decoder = PicDecoder(data)
    pixels = decoder.decode()
    return decoder.header, pixels
