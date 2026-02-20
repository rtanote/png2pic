# png2pic

PNG/JPEG/BMP to X68000 PIC format converter.

Converts modern image formats to the [Yanagisawa PIC format](https://en.wikipedia.org/wiki/Sharp_X68000) used by the Sharp X68000 series of personal computers. Also decodes PIC files back to PNG/JPEG/BMP.

Two implementations are provided:

- **Python** — reference implementation (`png2pic/`)
- **Rust** — full-featured CLI with batch processing, JSON output, and more (`rust/`)

## Features

| Feature | Python | Rust |
|---|:---:|:---:|
| Encode to PIC | Yes | Yes |
| Decode PIC | Yes | Yes |
| File info | Yes | Yes |
| Input formats | PNG, JPEG, BMP, GIF | PNG, JPEG, BMP, GIF |
| Output formats (decode) | PNG | PNG, JPEG, BMP |
| Color modes | 16 / 256 / 32768 / 65536 | 16 / 256 / 32768 / 65536 |
| Dithering | Floyd-Steinberg, Bayer | Floyd-Steinberg, Bayer |
| Resize with aspect ratio | Yes | Yes |
| X68000 PAR correction | — | `--x68k-aspect` |
| Batch conversion | — | `batch` command (parallel) |
| JSON info output | — | `--json` |
| Palette dump | — | `--palette` |
| Dry run | — | `--dry-run` |
| Progress bar | — | Yes |

## Quick Start

### Rust (recommended)

```bash
cd rust
cargo build --release
```

The binary will be at `rust/target/release/png2pic` (or `png2pic.exe` on Windows).

#### Encode an image to PIC

```bash
png2pic encode photo.png -o photo.pic
```

#### Encode with resize for X68000

```bash
# Resize to 512x512 (preserves aspect ratio with letterboxing)
png2pic encode photo.jpg -o photo.pic -r 512x512

# With X68000 4:3 CRT pixel aspect ratio correction
png2pic encode photo.jpg -o photo.pic -r 512x512 --x68k-aspect

# 256-color mode with Floyd-Steinberg dithering
png2pic encode photo.png -o photo.pic -c 256 -d floyd -r 512x512
```

#### Decode PIC to PNG

```bash
png2pic decode image.pic -o image.png
```

#### View PIC file info

```bash
png2pic info image.pic
png2pic info image.pic --json
```

#### Batch convert

```bash
png2pic batch -i "photos/*.jpg" -o output_dir/ -r 512x512 -c 32768
```

### Python

```bash
pip install -e .

# Encode
png2pic encode input.png -o output.pic --colors 32768 --resize 512x512

# Decode
png2pic decode input.pic -o output.png

# Info
png2pic info input.pic
```

## Rust CLI Reference

### `png2pic encode`

```
png2pic encode <INPUT> [OPTIONS]

Options:
  -o, --output <PATH>         Output PIC file (default: <input>.pic)
  -c, --colors <N>            Color count: 16, 256, 32768, 65536 (default: 32768)
  -r, --resize <WxH>          Resize (e.g., 512x512, 768x512)
      --resize-method <M>     lanczos / bicubic / nearest (default: lanczos)
  -d, --dither <METHOD>       none / floyd / bayer (default: none)
      --comment <TEXT>         PIC comment field (SJIS)
      --background <HEX>      Alpha compositing background (default: 000000)
      --pad-color <HEX>       Letterbox padding color (default: 000000)
      --stretch               Ignore aspect ratio
      --x68k-aspect           X68000 4:3 pixel aspect ratio correction
  -y, --force                 Overwrite without confirmation
      --dry-run               Show what would be done
```

### `png2pic decode`

```
png2pic decode <INPUT> [OPTIONS]

Options:
  -o, --output <PATH>         Output file (default: <input>.png)
      --format <FMT>          png / jpeg / bmp (default: png)
      --x68k-aspect           Simulate 4:3 display
  -y, --force                 Overwrite without confirmation
```

### `png2pic info`

```
png2pic info <INPUT> [OPTIONS]

Options:
      --json                  JSON output
      --palette               Dump palette
      --stats                 Compression statistics
```

### `png2pic batch`

```
png2pic batch [OPTIONS]

Options:
  -i, --input <PATTERN>       Glob pattern (e.g., "images/*.png")
  -o, --output <DIR>          Output directory
  -c, --colors <N>            Color count (default: 32768)
  -r, --resize <WxH>          Resize
  -d, --dither <METHOD>       Dithering method
  -j, --jobs <N>              Parallel workers (0 = auto)
      --keep-going            Continue on error
  -y, --force                 Overwrite without confirmation
```

### Global Options

```
  -v, --verbose               Verbose output
  -q, --quiet                 Errors only
```

## PIC Format

The Yanagisawa PIC format is a lossless compressed image format native to the Sharp X68000. Key characteristics:

- **Header**: `"PIC"` magic + SJIS comment + mode/depth/dimensions (Big-Endian)
- **Color space**: GRBI (G5 R5 B5 I1) — 16-bit with intensity bit
- **Compression**: Run-length + vertical chain coding + 128-entry LRU color cache
- **Bit depths**: 4-bit (16 colors), 8-bit (256 colors), 15-bit (32768), 16-bit (65536)

See [docs/design.md](docs/design.md) for the full format specification.

## X68000 Display Modes

| Mode | Resolution | Notes |
|---|---|---|
| Standard | 512 x 512 | Most common, displayed on 4:3 CRT |
| Wide | 768 x 512 | Square pixels on 4:3 CRT |
| Low-res | 256 x 256 | Doubled pixels |

The `--x68k-aspect` flag corrects for the non-square pixel aspect ratio of 512x512 mode (PAR 4:3). Without this flag, images designed for square-pixel displays will appear horizontally stretched on an X68000 CRT.

## Cross-Compiling for Windows

A Dockerfile is provided for building Windows executables on Linux:

```bash
cd rust
docker build -t png2pic-builder .
docker run --rm -v $(pwd):/output png2pic-builder
```

This produces `png2pic.exe` (x86_64 Windows).

## Project Structure

```
png2pic/
├── png2pic/              # Python implementation
│   ├── main.py           # CLI entry point
│   ├── pic_encoder.py    # PIC encoder
│   ├── pic_decoder.py    # PIC decoder
│   ├── pic_header.py     # Header parse/write
│   ├── bitstream.py      # Bit-level I/O
│   ├── color.py          # GRBI <-> RGB conversion
│   ├── quantize.py       # Median-cut, dithering
│   └── resize.py         # Image resize/crop
├── rust/                 # Rust implementation
│   ├── Cargo.toml
│   ├── Dockerfile        # Windows cross-compile
│   └── src/
│       ├── main.rs       # CLI (clap)
│       ├── lib.rs
│       ├── pic_encoder.rs
│       ├── pic_decoder.rs
│       ├── pic_header.rs
│       ├── bitstream.rs
│       ├── color.rs
│       ├── lru_cache.rs
│       ├── quantize.rs
│       ├── resize.rs
│       └── error.rs
├── tests/                # Python tests
├── docs/                 # Format specification
├── pyproject.toml
└── README.md
```

## License

MIT
