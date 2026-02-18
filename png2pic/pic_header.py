"""PIC file header parsing and generation."""

from __future__ import annotations

import struct
from dataclasses import dataclass


@dataclass
class PicHeader:
    comment: str
    mode: int  # usually 0x00
    bit_depth: int  # 4=16colors, 8=256colors, 15=32768colors, 16=65536colors
    width: int
    height: int

    @property
    def num_colors(self) -> int:
        return {4: 16, 8: 256, 15: 32768, 16: 65536}[self.bit_depth]

    @property
    def bytes_per_pixel(self) -> int:
        if self.bit_depth in (15, 16):
            return 2
        return 1


def parse_header(data: bytes) -> tuple[PicHeader, int]:
    """Parse PIC header from raw bytes.

    Returns (header, offset) where offset points to the start of compressed data.
    """
    if len(data) < 3 or data[:3] != b"PIC":
        raise ValueError("Not a PIC file: missing 'PIC' identifier")

    # Read comment (SJIS, terminated by 0x1A)
    pos = 3
    comment_start = pos
    while pos < len(data):
        if data[pos] == 0x1A:
            break
        pos += 1
    else:
        raise ValueError("PIC header: 0x1A terminator not found")

    comment_bytes = data[comment_start:pos]
    try:
        comment = comment_bytes.decode("shift_jis")
    except UnicodeDecodeError:
        comment = comment_bytes.decode("shift_jis", errors="replace")

    pos += 1  # skip 0x1A

    # Header start marker: 0x00
    if pos >= len(data) or data[pos] != 0x00:
        raise ValueError(f"PIC header: expected 0x00 start marker at offset {pos}")
    pos += 1

    # Mode (uint16 Big-Endian)
    if pos + 2 > len(data):
        raise ValueError("PIC header: truncated at mode")
    mode = struct.unpack(">H", data[pos : pos + 2])[0]
    pos += 2

    # Bit depth (uint16 Big-Endian)
    if pos + 2 > len(data):
        raise ValueError("PIC header: truncated at bit depth")
    bit_depth = struct.unpack(">H", data[pos : pos + 2])[0]
    pos += 2

    if bit_depth not in (0x04, 0x08, 0x0F, 0x10):
        raise ValueError(f"PIC header: unsupported bit depth 0x{bit_depth:02X}")

    # Width and height (Big-Endian)
    if pos + 4 > len(data):
        raise ValueError("PIC header: truncated at width/height")
    width = struct.unpack(">H", data[pos : pos + 2])[0]
    pos += 2
    height = struct.unpack(">H", data[pos : pos + 2])[0]
    pos += 2

    # For paletted modes (4-bit, 8-bit), palette follows the header
    # We don't parse the palette here; that's handled by the decoder

    header = PicHeader(
        comment=comment,
        mode=mode,
        bit_depth=bit_depth,
        width=width,
        height=height,
    )
    return header, pos


def write_header(header: PicHeader, comment: str | None = None) -> bytes:
    """Generate PIC header bytes.

    Args:
        header: Header fields to write.
        comment: Override comment text. If None, uses header.comment.
    """
    parts = []

    # "PIC" identifier
    parts.append(b"PIC")

    # Comment (SJIS) + 0x1A terminator
    comment_text = comment if comment is not None else header.comment
    parts.append(comment_text.encode("shift_jis"))
    parts.append(b"\x1a")

    # 0x00 start marker
    parts.append(b"\x00")

    # Mode (uint16 Big-Endian)
    parts.append(struct.pack(">H", header.mode))

    # Bit depth (uint16 Big-Endian)
    parts.append(struct.pack(">H", header.bit_depth))

    # Width and height (Big-Endian)
    parts.append(struct.pack(">H", header.width))
    parts.append(struct.pack(">H", header.height))

    return b"".join(parts)
