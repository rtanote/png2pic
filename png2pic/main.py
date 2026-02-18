"""CLI entry point for png2pic - PNG to X68000 PIC format converter."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

import numpy as np
from PIL import Image

from png2pic import __version__
from png2pic.pic_header import parse_header
from png2pic.pic_decoder import PicDecoder
from png2pic.pic_encoder import PicEncoder
from png2pic.color import grbi_array_to_rgb, rgb_array_to_grbi
from png2pic.resize import load_png, resize_image, parse_resize_arg
from png2pic.quantize import quantize_direct, MedianCut, FloydSteinbergDitherer, BayerDitherer


def cmd_encode(args: argparse.Namespace) -> int:
    """PNG -> PIC conversion."""
    pixels = load_png(args.input)
    print(f"Loaded: {args.input} ({pixels.shape[1]}x{pixels.shape[0]}, RGB)")

    if args.resize:
        w, h = parse_resize_arg(args.resize)
        pixels = resize_image(pixels, w, h, keep_aspect=True)
        print(f"Resized to: {pixels.shape[1]}x{pixels.shape[0]}")

    colors = args.colors
    dither = args.dither
    comment = args.comment or "png2pic"

    if colors in (65536, 32768):
        bit_depth = 16 if colors == 65536 else 15
        encoder = PicEncoder(pixels, bit_depth=bit_depth, comment=comment)
    elif colors in (256, 16):
        mc = MedianCut()
        palette, indices = mc.quantize(pixels, colors)

        if dither == "floyd":
            indices = FloydSteinbergDitherer().dither(pixels, palette)
        elif dither == "bayer":
            indices = BayerDitherer().dither(pixels, palette)

        bit_depth = 8 if colors == 256 else 4
        encoder = PicEncoder(indices, bit_depth=bit_depth, comment=comment)
    else:
        print(f"Error: unsupported color count {colors}", file=sys.stderr)
        return 1

    data = encoder.encode()

    output = args.output
    if not output:
        output = Path(args.input).stem + ".pic"

    Path(output).write_bytes(data)
    print(f"Output: {output} ({len(data)} bytes, {colors} colors)")
    return 0


def cmd_decode(args: argparse.Namespace) -> int:
    """PIC -> PNG conversion."""
    data = Path(args.input).read_bytes()
    decoder = PicDecoder(data)
    print(f"PIC: {args.input} ({decoder.header.width}x{decoder.header.height}, "
          f"{decoder.header.num_colors} colors)")

    pixels = decoder.decode()

    output = args.output
    if not output:
        output = Path(args.input).stem + ".png"

    img = Image.fromarray(pixels)
    img.save(output)
    print(f"Output: {output}")
    return 0


def cmd_info(args: argparse.Namespace) -> int:
    """Display PIC file header information."""
    data = Path(args.input).read_bytes()
    header, data_offset = parse_header(data)

    print(f"File:       {args.input}")
    print(f"File size:  {len(data)} bytes")
    print(f"Comment:    {header.comment!r}")
    print(f"Mode:       0x{header.mode:02X}")
    print(f"Bit depth:  {header.bit_depth} ({header.num_colors} colors)")
    print(f"Dimensions: {header.width} x {header.height}")
    print(f"Data offset: {data_offset}")

    total_pixels = header.width * header.height
    raw_size = total_pixels * header.bytes_per_pixel
    compressed_size = len(data) - data_offset
    if raw_size > 0:
        ratio = compressed_size / raw_size * 100
        print(f"Raw size:   {raw_size} bytes")
        print(f"Compressed: {compressed_size} bytes ({ratio:.1f}%)")

    return 0


def _add_encode_args(parser: argparse.ArgumentParser) -> None:
    """Add common encode arguments to a parser."""
    parser.add_argument("--colors", type=int, choices=[16, 256, 32768, 65536],
                        default=65536, help="Number of colors (default: 65536)")
    parser.add_argument("--resize", help="Resize to WxH (e.g. 512x512)")
    parser.add_argument("--dither", choices=["none", "floyd", "bayer"],
                        default="none", help="Dithering method (default: none)")
    parser.add_argument("--comment", default="png2pic", help="PIC comment field")


def main() -> int:
    # Check if first arg is a known subcommand
    subcommands = {"encode", "decode", "info"}
    argv = sys.argv[1:]
    use_subcommand = len(argv) > 0 and argv[0] in subcommands

    if use_subcommand:
        parser = argparse.ArgumentParser(
            prog="png2pic",
            description="PNG to X68000 PIC format converter",
        )
        parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
        sub = parser.add_subparsers(dest="command")

        enc = sub.add_parser("encode", help="Convert PNG to PIC")
        enc.add_argument("input", help="Input PNG file")
        enc.add_argument("-o", "--output", help="Output PIC file")
        _add_encode_args(enc)

        dec = sub.add_parser("decode", help="Convert PIC to PNG")
        dec.add_argument("input", help="Input PIC file")
        dec.add_argument("-o", "--output", help="Output PNG file")

        info_parser = sub.add_parser("info", help="Show PIC file header info")
        info_parser.add_argument("input", help="Input PIC file")

        args = parser.parse_args()
        if args.command == "encode":
            return cmd_encode(args)
        elif args.command == "decode":
            return cmd_decode(args)
        elif args.command == "info":
            return cmd_info(args)
        parser.print_help()
        return 1

    # Direct mode: png2pic input.png -o output.pic [options]
    parser = argparse.ArgumentParser(
        prog="png2pic",
        description="PNG to X68000 PIC format converter\n\n"
                    "Usage:\n"
                    "  png2pic encode input.png -o output.pic [options]\n"
                    "  png2pic decode input.pic -o output.png\n"
                    "  png2pic info input.pic\n"
                    "  png2pic input.png -o output.pic  (direct mode)",
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    parser.add_argument("input", nargs="?", help="Input file")
    parser.add_argument("-o", "--output", help="Output file")
    parser.add_argument("--info", action="store_true", help="Show PIC file info")
    _add_encode_args(parser)

    args = parser.parse_args()

    if not args.input:
        parser.print_help()
        return 1

    if args.info:
        return cmd_info(args)

    input_lower = args.input.lower()
    if input_lower.endswith((".png", ".jpg", ".jpeg", ".bmp", ".gif")):
        return cmd_encode(args)
    elif input_lower.endswith(".pic"):
        if args.output:
            return cmd_decode(args)
        else:
            return cmd_info(args)

    print(f"Error: unknown file type: {args.input}", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
