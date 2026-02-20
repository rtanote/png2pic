use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use image::RgbImage;
use indicatif::{ProgressBar, ProgressStyle};

use png2pic::color::{grbi_to_rgb, pack_rgb, parse_hex_color};
use png2pic::pic_decoder::decode_pic;
use png2pic::pic_encoder::encode_pic;
use png2pic::pic_header::parse_header;
use png2pic::quantize::{
    dither_bayer, dither_floyd_steinberg, map_to_palette, median_cut, quantize_to_grbi,
    DitherMethod,
};
use png2pic::resize::{
    apply_x68k_par, composite_alpha, image_to_rgb_buffer, load_image, parse_resize_spec,
    resize_letterbox, resize_stretch, ResizeMethod,
};

#[derive(Parser)]
#[command(name = "png2pic", version, about = "PNG to X68000 PIC format converter")]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Verbose output
    #[arg(short, long, global = true)]
    verbose: bool,

    /// Quiet mode (errors only)
    #[arg(short, long, global = true)]
    quiet: bool,
}

#[derive(Subcommand)]
enum Commands {
    /// Encode PNG/JPEG/BMP to PIC format
    Encode(EncodeArgs),

    /// Decode PIC to PNG/JPEG/BMP
    Decode(DecodeArgs),

    /// Show PIC file information
    Info(InfoArgs),

    /// Batch convert multiple files
    Batch(BatchArgs),
}

#[derive(Parser)]
struct EncodeArgs {
    /// Input image file (PNG/JPEG/BMP/GIF)
    input: PathBuf,

    /// Output PIC file (default: <input>.pic)
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// Color count: 16, 256, 32768, 65536 (default: 32768 for X68000)
    #[arg(short, long, default_value = "32768")]
    colors: u32,

    /// Resize specification (e.g., 512x512, 256, 768x512)
    /// Without this option, images larger than 768x512 will trigger a warning.
    #[arg(short, long)]
    resize: Option<String>,

    /// Resize method: lanczos, bicubic, nearest
    #[arg(long, default_value = "lanczos")]
    resize_method: String,

    /// Dithering: none, floyd, bayer
    #[arg(short, long, default_value = "none")]
    dither: String,

    /// PIC comment string
    #[arg(long, default_value = "")]
    comment: String,

    /// Background color for alpha compositing (hex, e.g., 000000)
    #[arg(long, default_value = "000000")]
    background: String,

    /// Padding color for letterbox (hex)
    #[arg(long, default_value = "000000")]
    pad_color: String,

    /// Stretch to exact dimensions (ignore aspect ratio)
    #[arg(long)]
    stretch: bool,

    /// Apply X68000 4:3 pixel aspect ratio correction
    #[arg(long)]
    x68k_aspect: bool,

    /// Overwrite without confirmation
    #[arg(short = 'y', long)]
    force: bool,

    /// Show what would be done without actually doing it
    #[arg(long)]
    dry_run: bool,
}

#[derive(Parser)]
struct DecodeArgs {
    /// Input PIC file
    input: PathBuf,

    /// Output image file (default: <input>.png)
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// Output format: png, jpeg, bmp
    #[arg(long, default_value = "png")]
    format: String,

    /// Apply X68000 4:3 display aspect ratio simulation
    #[arg(long)]
    x68k_aspect: bool,

    /// Overwrite without confirmation
    #[arg(short = 'y', long)]
    force: bool,
}

#[derive(Parser)]
struct InfoArgs {
    /// Input PIC file
    input: PathBuf,

    /// Output as JSON
    #[arg(long)]
    json: bool,

    /// Show palette dump
    #[arg(long)]
    palette: bool,

    /// Show compression statistics
    #[arg(long)]
    stats: bool,
}

#[derive(Parser)]
struct BatchArgs {
    /// Input glob pattern (e.g., "images/*.png")
    #[arg(short, long)]
    input: String,

    /// Output directory
    #[arg(short, long)]
    output: PathBuf,

    /// Color count: 16, 256, 32768, 65536 (default: 32768 for X68000)
    #[arg(short, long, default_value = "32768")]
    colors: u32,

    /// Resize specification
    #[arg(short, long)]
    resize: Option<String>,

    /// Dithering: none, floyd, bayer
    #[arg(short, long, default_value = "none")]
    dither: String,

    /// Parallel workers (0 = auto)
    #[arg(short, long, default_value = "0")]
    jobs: usize,

    /// Continue on error
    #[arg(long)]
    keep_going: bool,

    /// Overwrite without confirmation
    #[arg(short = 'y', long)]
    force: bool,
}

fn bit_depth_from_colors(colors: u32) -> Result<u16> {
    match colors {
        16 => Ok(4),
        256 => Ok(8),
        32768 => Ok(15),
        65536 => Ok(16),
        _ => bail!(
            "Unsupported color count: {}. Use 16, 256, 32768, or 65536",
            colors
        ),
    }
}

fn default_output(input: &Path, ext: &str) -> PathBuf {
    input.with_extension(ext)
}

fn check_overwrite(path: &Path, force: bool) -> Result<()> {
    if path.exists() && !force {
        bail!(
            "Output file '{}' already exists. Use -y/--force to overwrite.",
            path.display()
        );
    }
    Ok(())
}

fn cmd_encode(args: &EncodeArgs, verbose: bool, quiet: bool) -> Result<()> {
    let bit_depth = bit_depth_from_colors(args.colors)?;
    let output = args
        .output
        .clone()
        .unwrap_or_else(|| default_output(&args.input, "pic"));
    let bg = parse_hex_color(&args.background)
        .map_err(|e| anyhow::anyhow!("Invalid background color: {}", e))?;
    let pad_color = parse_hex_color(&args.pad_color)
        .map_err(|e| anyhow::anyhow!("Invalid pad color: {}", e))?;
    let resize_method: ResizeMethod = args
        .resize_method
        .parse()
        .map_err(|e: String| anyhow::anyhow!(e))?;
    let dither_method: DitherMethod = args
        .dither
        .parse()
        .map_err(|e: String| anyhow::anyhow!(e))?;

    if args.dry_run {
        println!(
            "Would encode: {} -> {}",
            args.input.display(),
            output.display()
        );
        println!("  Colors: {} (bit_depth: {})", args.colors, bit_depth);
        if let Some(ref spec) = args.resize {
            let (w, h) = parse_resize_spec(spec)?;
            println!("  Resize: {}x{} ({})", w, h, args.resize_method);
        }
        println!("  Dither: {}", args.dither);
        println!("  Comment: {}", args.comment);
        return Ok(());
    }

    check_overwrite(&output, args.force)?;

    if !quiet {
        println!("Loading {}...", args.input.display());
    }
    let img = load_image(&args.input)
        .with_context(|| format!("Failed to load image: {}", args.input.display()))?;

    // Alpha compositing
    let rgb = if img.color().has_alpha() {
        if verbose {
            println!(
                "  Compositing alpha over #{:02x}{:02x}{:02x}",
                bg[0], bg[1], bg[2]
            );
        }
        composite_alpha(&img, bg)
    } else {
        img.to_rgb8()
    };

    // Resize (with X68000 PAR correction integrated)
    let rgb = if let Some(ref spec) = args.resize {
        let (tw, th) = parse_resize_spec(spec)?;

        // When --x68k-aspect is active, resize into a shorter frame first,
        // then stretch to the full target height. This compensates for the
        // 4:3 pixel aspect ratio on X68000's 512x512 CRT mode.
        let (resize_w, resize_h, final_h) = if args.x68k_aspect {
            let effective_h = ((th as f64) * 3.0 / 4.0).round() as u32;
            (tw, effective_h, Some(th))
        } else {
            (tw, th, None)
        };

        if verbose {
            let (sw, sh) = rgb.dimensions();
            if args.x68k_aspect {
                println!(
                    "  Resizing {}x{} -> {}x{} (PAR-aware, effective {}x{}) ({})",
                    sw, sh, tw, th, resize_w, resize_h, args.resize_method
                );
            } else {
                println!(
                    "  Resizing {}x{} -> {}x{} ({})",
                    sw, sh, tw, th, args.resize_method
                );
            }
        }

        let resized = if args.stretch {
            resize_stretch(&rgb, resize_w, resize_h, resize_method)
        } else {
            resize_letterbox(&rgb, resize_w, resize_h, resize_method, pad_color)
        };

        // Stretch to final target height for X68000 PAR
        if let Some(fh) = final_h {
            resize_stretch(&resized, tw, fh, resize_method)
        } else {
            resized
        }
    } else if args.x68k_aspect {
        // No resize specified, just apply PAR correction
        let (w, h) = rgb.dimensions();
        let corrected = apply_x68k_par(&rgb, resize_method);
        if verbose {
            let (_, ch) = corrected.dimensions();
            println!("  X68k PAR correction: {}x{} -> {}x{}", w, h, w, ch);
        }
        corrected
    } else {
        rgb
    };

    let (width, height) = rgb.dimensions();

    // X68000 compatibility warning
    if !quiet && args.resize.is_none() && (width > 768 || height > 512) {
        eprintln!(
            "Warning: Image {}x{} exceeds X68000 display limits (max 768x512).",
            width, height
        );
        eprintln!(
            "  Consider using -r 512x512 or -r 768x512 to resize for X68000."
        );
    }

    let mut pixels = image_to_rgb_buffer(&rgb);

    // Quantization & dithering
    if bit_depth <= 8 {
        let num_colors = args.colors as usize;
        if verbose {
            println!("  Quantizing to {} colors (median cut)", num_colors);
        }
        let palette = median_cut(&pixels, num_colors);

        match dither_method {
            DitherMethod::FloydSteinberg => {
                if verbose {
                    println!("  Applying Floyd-Steinberg dithering");
                }
                dither_floyd_steinberg(&mut pixels, width as usize, height as usize, &palette);
            }
            DitherMethod::Bayer => {
                if verbose {
                    println!("  Applying Bayer dithering");
                }
                dither_bayer(&mut pixels, width as usize, height as usize, &palette);
            }
            DitherMethod::None => {}
        }

        let indices = map_to_palette(&pixels, &palette);
        for (i, &idx) in indices.iter().enumerate() {
            let c = palette[idx as usize];
            pixels[i * 3] = c[0];
            pixels[i * 3 + 1] = c[1];
            pixels[i * 3 + 2] = c[2];
        }
    } else {
        pixels = quantize_to_grbi(&pixels, bit_depth);
    }

    if verbose {
        println!(
            "  Encoding {}x{} @ {} colors...",
            width, height, args.colors
        );
    }

    let pic_data = encode_pic(
        &pixels,
        width as usize,
        height as usize,
        bit_depth,
        &args.comment,
    )?;

    fs::write(&output, &pic_data)
        .with_context(|| format!("Failed to write: {}", output.display()))?;

    if !quiet {
        println!(
            "Encoded: {} -> {} ({} bytes, {}x{}, {} colors)",
            args.input.display(),
            output.display(),
            pic_data.len(),
            width,
            height,
            args.colors
        );
    }

    Ok(())
}

fn cmd_decode(args: &DecodeArgs, verbose: bool, quiet: bool) -> Result<()> {
    let output = args
        .output
        .clone()
        .unwrap_or_else(|| default_output(&args.input, &args.format));

    check_overwrite(&output, args.force)?;

    if !quiet {
        println!("Decoding {}...", args.input.display());
    }

    let data = fs::read(&args.input)
        .with_context(|| format!("Failed to read: {}", args.input.display()))?;

    let (header, rgb) = decode_pic(&data)?;

    if verbose {
        println!(
            "  Size: {}x{}, Depth: {}, Comment: '{}'",
            header.width, header.height, header.bit_depth, header.comment
        );
    }

    let img = RgbImage::from_raw(header.width as u32, header.height as u32, rgb)
        .context("Failed to create image from decoded data")?;

    // Optional X68000 aspect ratio simulation
    let img = if args.x68k_aspect {
        let (w, h) = img.dimensions();
        let display_h = ((h as f64) * 3.0 / 4.0).round() as u32;
        if verbose {
            println!(
                "  X68k display simulation: {}x{} -> {}x{}",
                w, h, w, display_h
            );
        }
        image::imageops::resize(&img, w, display_h, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };

    let dyn_img = image::DynamicImage::ImageRgb8(img);
    dyn_img
        .save(&output)
        .with_context(|| format!("Failed to save: {}", output.display()))?;

    if !quiet {
        println!(
            "Decoded: {} -> {} ({}x{}, {} colors)",
            args.input.display(),
            output.display(),
            header.width,
            header.height,
            header.num_colors()
        );
    }

    Ok(())
}

fn cmd_info(args: &InfoArgs) -> Result<()> {
    let data = fs::read(&args.input)
        .with_context(|| format!("Failed to read: {}", args.input.display()))?;

    let (header, data_offset) = parse_header(&data)?;
    let file_size = data.len();
    let pixel_count = header.width as u64 * header.height as u64;
    let raw_size = pixel_count * 2;
    let compressed_size = (file_size - data_offset) as u64;
    let ratio = if raw_size > 0 {
        compressed_size as f64 / raw_size as f64
    } else {
        0.0
    };

    if args.json {
        #[derive(serde::Serialize)]
        struct InfoJson {
            file: String,
            file_size: usize,
            #[serde(flatten)]
            header: png2pic::pic_header::PicHeader,
            num_colors: u32,
            data_offset: usize,
            compressed_size: u64,
            raw_size: u64,
            compression_ratio: f64,
        }

        let info = InfoJson {
            file: args.input.display().to_string(),
            file_size,
            header: header.clone(),
            num_colors: header.num_colors(),
            data_offset,
            compressed_size,
            raw_size,
            compression_ratio: ratio,
        };

        println!("{}", serde_json::to_string_pretty(&info)?);
    } else {
        println!("File:        {}", args.input.display());
        println!("Size:        {} bytes", file_size);
        println!("Comment:     '{}'", header.comment);
        println!("Mode:        0x{:04X}", header.mode);
        println!("Bit Depth:   {}", header.bit_depth);
        println!("Colors:      {}", header.num_colors());
        println!("Dimensions:  {}x{}", header.width, header.height);
        println!("Data Offset: {}", data_offset);
        println!(
            "Compression: {}/{} bytes ({:.1}%)",
            compressed_size,
            raw_size,
            ratio * 100.0
        );
    }

    if args.palette && header.is_paletted() {
        let num_colors = 1usize << header.bit_depth;
        println!("\nPalette ({} colors):", num_colors);
        for i in 0..num_colors {
            let pos = data_offset + i * 2;
            if pos + 1 >= data.len() {
                break;
            }
            let grbi = ((data[pos] as u16) << 8) | (data[pos + 1] as u16);
            let (r, g, b) = grbi_to_rgb(grbi);
            println!(
                "  [{:3}] GRBI=0x{:04X} -> RGB({:3}, {:3}, {:3})",
                i, grbi, r, g, b
            );
        }
    }

    if args.stats {
        let (_, rgb) = decode_pic(&data)?;
        let total = header.width as usize * header.height as usize;
        let mut unique_colors = std::collections::HashSet::new();
        for i in 0..total {
            let packed = pack_rgb(rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]);
            unique_colors.insert(packed);
        }
        println!("\nStatistics:");
        println!("  Total pixels:  {}", total);
        println!("  Unique colors: {}", unique_colors.len());
        println!(
            "  Bits/pixel:    {:.2}",
            compressed_size as f64 * 8.0 / total as f64
        );
    }

    Ok(())
}

fn cmd_batch(args: &BatchArgs, verbose: bool, quiet: bool) -> Result<()> {
    let entries: Vec<PathBuf> = glob::glob(&args.input)
        .map_err(|e| anyhow::anyhow!("Invalid glob pattern: {}", e))?
        .filter_map(|r| r.ok())
        .collect();

    if entries.is_empty() {
        bail!("No files matched pattern: {}", args.input);
    }

    fs::create_dir_all(&args.output)
        .with_context(|| format!("Failed to create output dir: {}", args.output.display()))?;

    if !quiet {
        println!("Found {} files to convert", entries.len());
    }

    let pb = if !quiet {
        let pb = ProgressBar::new(entries.len() as u64);
        pb.set_style(
            ProgressStyle::default_bar()
                .template("[{elapsed_precise}] {bar:40} {pos}/{len} {msg}")
                .unwrap(),
        );
        Some(pb)
    } else {
        None
    };

    let bit_depth = bit_depth_from_colors(args.colors)?;
    let dither_method: DitherMethod = args
        .dither
        .parse()
        .map_err(|e: String| anyhow::anyhow!(e))?;

    let mut errors = Vec::new();

    for entry in &entries {
        let filename = entry
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();

        if let Some(ref pb) = pb {
            pb.set_message(filename.clone());
        }

        let output_path = args.output.join(format!("{}.pic", filename));

        if output_path.exists() && !args.force {
            let msg = format!(
                "Skipping {} (exists, use -y to overwrite)",
                output_path.display()
            );
            if args.keep_going {
                errors.push(msg);
                if let Some(ref pb) = pb {
                    pb.inc(1);
                }
                continue;
            } else {
                bail!("{}", msg);
            }
        }

        match process_single_encode(
            entry,
            &output_path,
            bit_depth,
            args.resize.as_deref(),
            dither_method,
            verbose,
        ) {
            Ok(()) => {}
            Err(e) => {
                let msg = format!("{}: {}", entry.display(), e);
                if args.keep_going {
                    errors.push(msg);
                } else {
                    bail!("{}", msg);
                }
            }
        }

        if let Some(ref pb) = pb {
            pb.inc(1);
        }
    }

    if let Some(ref pb) = pb {
        pb.finish_with_message("Done");
    }

    if !errors.is_empty() {
        eprintln!("\n{} errors:", errors.len());
        for e in &errors {
            eprintln!("  {}", e);
        }
    }

    if !quiet {
        println!(
            "Batch complete: {}/{} files converted",
            entries.len() - errors.len(),
            entries.len()
        );
    }

    Ok(())
}

fn process_single_encode(
    input: &Path,
    output: &Path,
    bit_depth: u16,
    resize_spec: Option<&str>,
    dither_method: DitherMethod,
    verbose: bool,
) -> Result<()> {
    let img = load_image(input)?;
    let rgb = if img.color().has_alpha() {
        composite_alpha(&img, [0, 0, 0])
    } else {
        img.to_rgb8()
    };

    let rgb = if let Some(spec) = resize_spec {
        let (tw, th) = parse_resize_spec(spec)?;
        resize_letterbox(&rgb, tw, th, ResizeMethod::Lanczos, [0, 0, 0])
    } else {
        rgb
    };

    let (width, height) = rgb.dimensions();
    let mut pixels = image_to_rgb_buffer(&rgb);

    if bit_depth <= 8 {
        let num_colors = 1usize << bit_depth;
        let palette = median_cut(&pixels, num_colors);
        match dither_method {
            DitherMethod::FloydSteinberg => {
                dither_floyd_steinberg(&mut pixels, width as usize, height as usize, &palette);
            }
            DitherMethod::Bayer => {
                dither_bayer(&mut pixels, width as usize, height as usize, &palette);
            }
            DitherMethod::None => {}
        }
        let indices = map_to_palette(&pixels, &palette);
        for (i, &idx) in indices.iter().enumerate() {
            let c = palette[idx as usize];
            pixels[i * 3] = c[0];
            pixels[i * 3 + 1] = c[1];
            pixels[i * 3 + 2] = c[2];
        }
    } else {
        pixels = quantize_to_grbi(&pixels, bit_depth);
    }

    let pic_data = encode_pic(
        &pixels,
        width as usize,
        height as usize,
        bit_depth,
        "png2pic",
    )?;

    fs::write(output, &pic_data)?;

    if verbose {
        println!(
            "  {} -> {} ({} bytes)",
            input.display(),
            output.display(),
            pic_data.len()
        );
    }

    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match &cli.command {
        Commands::Encode(args) => cmd_encode(args, cli.verbose, cli.quiet),
        Commands::Decode(args) => cmd_decode(args, cli.verbose, cli.quiet),
        Commands::Info(args) => cmd_info(args),
        Commands::Batch(args) => cmd_batch(args, cli.verbose, cli.quiet),
    }
}
