use thiserror::Error;

#[derive(Error, Debug)]
pub enum PicError {
    #[error("Not a PIC file: missing 'PIC' identifier")]
    InvalidMagic,

    #[error("PIC header: 0x1A terminator not found")]
    MissingTerminator,

    #[error("PIC header: expected 0x00 start marker at offset {0}")]
    MissingStartMarker(usize),

    #[error("PIC header: unsupported bit depth 0x{0:04X}")]
    UnsupportedBitDepth(u16),

    #[error("PIC header: truncated at {field}")]
    TruncatedHeader { field: &'static str },

    #[error("BitReader: no more data")]
    BitReaderEof,

    #[error("Length decoder: exceeded maximum bit count")]
    LengthOverflow,

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Image error: {0}")]
    Image(#[from] image::ImageError),

    #[error("SJIS encoding error: {0}")]
    SjisEncoding(String),

    #[error("Invalid resize specification: {0}")]
    InvalidResize(String),

    #[error("Unsupported color count: {0}")]
    UnsupportedColorCount(u32),

    #[error("Invalid hex color: {0}")]
    InvalidHexColor(String),
}

pub type Result<T> = std::result::Result<T, PicError>;
