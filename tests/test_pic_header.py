import struct

from png2pic.pic_header import PicHeader, parse_header, write_header
import pytest


def _make_pic_bytes(comment_sjis: bytes, mode: int, depth: int, w: int, h: int) -> bytes:
    return (
        b"PIC"
        + comment_sjis
        + b"\x1a"
        + b"\x00"
        + struct.pack(">H", mode)
        + struct.pack(">H", depth)
        + struct.pack(">H", w)
        + struct.pack(">H", h)
    )


class TestParseHeader:
    def test_basic_header(self):
        data = _make_pic_bytes(b"test", 0x00, 0x10, 512, 512)
        header, offset = parse_header(data)
        assert header.comment == "test"
        assert header.mode == 0x00
        assert header.bit_depth == 0x10
        assert header.width == 512
        assert header.height == 512
        assert header.num_colors == 65536

    def test_sjis_comment(self):
        sjis_comment = "テスト作品\r\n".encode("shift_jis")
        data = _make_pic_bytes(sjis_comment, 0x00, 0x0F, 256, 256)
        header, _ = parse_header(data)
        assert header.comment == "テスト作品\r\n"
        assert header.bit_depth == 0x0F
        assert header.num_colors == 32768

    def test_16color_mode(self):
        data = _make_pic_bytes(b"", 0x00, 0x04, 128, 128)
        header, _ = parse_header(data)
        assert header.bit_depth == 4
        assert header.num_colors == 16
        assert header.bytes_per_pixel == 1

    def test_256color_mode(self):
        data = _make_pic_bytes(b"", 0x00, 0x08, 320, 240)
        header, _ = parse_header(data)
        assert header.bit_depth == 8
        assert header.num_colors == 256

    def test_65536color_bytes_per_pixel(self):
        data = _make_pic_bytes(b"", 0x00, 0x10, 100, 100)
        header, _ = parse_header(data)
        assert header.bytes_per_pixel == 2

    def test_invalid_magic(self):
        with pytest.raises(ValueError, match="Not a PIC file"):
            parse_header(b"PNG\x1a\x00\x00\x00\x00\x10\x00\x01\x00\x01")

    def test_missing_terminator(self):
        with pytest.raises(ValueError, match="0x1A terminator"):
            parse_header(b"PICno terminator here")

    def test_unsupported_depth(self):
        data = _make_pic_bytes(b"", 0x00, 0x07, 100, 100)
        with pytest.raises(ValueError, match="unsupported bit depth"):
            parse_header(data)

    def test_offset_points_after_header(self):
        data = _make_pic_bytes(b"hello", 0x00, 0x10, 512, 512) + b"\xff" * 100
        _, offset = parse_header(data)
        # After PIC(3) + "hello"(5) + 0x1A(1) + 0x00(1) + mode(2) + depth(2) + w(2) + h(2)
        assert offset == 3 + 5 + 1 + 1 + 2 + 2 + 2 + 2

    def test_empty_comment(self):
        data = _make_pic_bytes(b"", 0x00, 0x10, 100, 100)
        header, _ = parse_header(data)
        assert header.comment == ""


class TestWriteHeader:
    def test_basic_write(self):
        header = PicHeader(comment="png2pic", mode=0, bit_depth=0x10, width=512, height=512)
        data = write_header(header)
        assert data[:3] == b"PIC"
        assert b"png2pic" in data
        assert b"\x1a" in data

    def test_roundtrip(self):
        original = PicHeader(comment="test comment", mode=0, bit_depth=0x10, width=640, height=480)
        data = write_header(original)
        parsed, _ = parse_header(data)
        assert parsed.comment == original.comment
        assert parsed.mode == original.mode
        assert parsed.bit_depth == original.bit_depth
        assert parsed.width == original.width
        assert parsed.height == original.height

    def test_roundtrip_all_depths(self):
        for depth in [0x04, 0x08, 0x0F, 0x10]:
            header = PicHeader(comment="", mode=0, bit_depth=depth, width=100, height=100)
            data = write_header(header)
            parsed, _ = parse_header(data)
            assert parsed.bit_depth == depth

    def test_sjis_roundtrip(self):
        header = PicHeader(comment="テスト画像", mode=0, bit_depth=0x10, width=256, height=256)
        data = write_header(header)
        parsed, _ = parse_header(data)
        assert parsed.comment == "テスト画像"

    def test_override_comment(self):
        header = PicHeader(comment="original", mode=0, bit_depth=0x10, width=100, height=100)
        data = write_header(header, comment="override")
        parsed, _ = parse_header(data)
        assert parsed.comment == "override"

    def test_big_endian_width_height(self):
        header = PicHeader(comment="", mode=0, bit_depth=0x10, width=0x0100, height=0x0200)
        data = write_header(header)
        parsed, _ = parse_header(data)
        assert parsed.width == 0x0100
        assert parsed.height == 0x0200
