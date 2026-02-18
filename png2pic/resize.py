"""PNG loading and image resize processing."""

from __future__ import annotations

import numpy as np
from PIL import Image


def load_png(path: str, background_color: tuple[int, int, int] = (0, 0, 0)) -> np.ndarray:
    """Load a PNG file and return (H, W, 3) uint8 RGB array.

    Handles RGB, RGBA, grayscale, palette, and 16-bit PNGs.
    Alpha channels are composited over the background color.
    """
    img = Image.open(path)

    if img.mode == "RGBA":
        bg = Image.new("RGB", img.size, background_color)
        bg.paste(img, mask=img.split()[3])
        img = bg
    elif img.mode == "LA":
        # Grayscale + alpha
        rgb = img.convert("RGBA")
        bg = Image.new("RGB", img.size, background_color)
        bg.paste(rgb, mask=rgb.split()[3])
        img = bg
    elif img.mode == "I;16":
        # 16-bit grayscale -> 8-bit
        arr = np.array(img, dtype=np.uint16)
        arr = (arr >> 8).astype(np.uint8)
        img = Image.fromarray(arr, mode="L")
        img = img.convert("RGB")
    elif img.mode != "RGB":
        img = img.convert("RGB")

    return np.array(img, dtype=np.uint8)


# Preset resolutions for X68000
PRESETS = {
    "512x512": (512, 512),
    "256x256": (256, 256),
    "768x512": (768, 512),
    "1024x1024": (1024, 1024),
}


def resize_image(
    pixels: np.ndarray,
    width: int,
    height: int,
    method: str = "lanczos",
    keep_aspect: bool = True,
    pad_color: tuple[int, int, int] = (0, 0, 0),
) -> np.ndarray:
    """Resize image to target dimensions.

    Args:
        pixels: (H, W, 3) uint8 RGB array.
        width: Target width.
        height: Target height.
        method: "lanczos" or "bicubic".
        keep_aspect: If True, maintain aspect ratio with letterbox/pillarbox.
        pad_color: Background color for padding when keeping aspect ratio.

    Returns:
        (height, width, 3) uint8 RGB array.
    """
    img = Image.fromarray(pixels)
    resample = Image.LANCZOS if method == "lanczos" else Image.BICUBIC

    if keep_aspect:
        img.thumbnail((width, height), resample=resample)
        result = Image.new("RGB", (width, height), pad_color)
        offset = ((width - img.width) // 2, (height - img.height) // 2)
        result.paste(img, offset)
        return np.array(result, dtype=np.uint8)
    else:
        return np.array(img.resize((width, height), resample=resample), dtype=np.uint8)


def parse_resize_arg(arg: str) -> tuple[int, int]:
    """Parse a resize argument like '512x512' or a preset name."""
    if arg in PRESETS:
        return PRESETS[arg]
    parts = arg.lower().split("x")
    if len(parts) == 2:
        return (int(parts[0]), int(parts[1]))
    raise ValueError(f"Invalid resize format: {arg}. Use WxH or a preset name.")
