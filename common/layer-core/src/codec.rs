//! PNG and `data:` URL coding of layer pixels (the `data` / `mask_data` of the layer tree).

use std::fmt;
use std::io::Cursor;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;

use crate::bitmap::Bitmap;

/// What went wrong reading or writing pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    /// The text is not a base64 `data:` URL.
    NotADataUrl,
    Base64(String),
    Png(String),
    /// A size the codec refuses (zero, or absurd).
    Size(u32, u32),
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CodecError::NotADataUrl => write!(f, "not a base64 data URL"),
            CodecError::Base64(e) => write!(f, "invalid base64: {e}"),
            CodecError::Png(e) => write!(f, "invalid PNG: {e}"),
            CodecError::Size(w, h) => write!(f, "unsupported image size {w}x{h}"),
        }
    }
}

impl std::error::Error for CodecError {}

/// The largest side the engine opens (the web editor's `MAX_SIDE`).
pub const MAX_SIDE: u32 = 30_000;
/// The largest pixel count the engine opens (the web editor's `MAX_PIXELS`).
pub const MAX_PIXELS: u64 = 300_000_000;

/// Decodes PNG bytes (any colour type and depth) to straight RGBA8.
pub fn decode_png(bytes: &[u8]) -> Result<Bitmap, CodecError> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| CodecError::Png(e.to_string()))?;
    let (w, h) = {
        let i = reader.info();
        (i.width, i.height)
    };
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE || w as u64 * h as u64 > MAX_PIXELS {
        return Err(CodecError::Size(w, h));
    }
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| CodecError::Png(e.to_string()))?;
    let data = &buf[..info.buffer_size()];
    let n = w as usize * h as usize;
    let mut px = Vec::with_capacity(n * 4);
    match info.color_type {
        png::ColorType::Rgba => px.extend_from_slice(data),
        png::ColorType::Rgb => {
            for c in data.chunks_exact(3) {
                px.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for c in data.chunks_exact(2) {
                px.extend_from_slice(&[c[0], c[0], c[0], c[1]]);
            }
        }
        png::ColorType::Grayscale => {
            for &g in data {
                px.extend_from_slice(&[g, g, g, 255]);
            }
        }
        png::ColorType::Indexed => return Err(CodecError::Png("indexed colours were not expanded".into())),
    }
    Bitmap::from_raw(w, h, px).ok_or_else(|| CodecError::Png("the pixel count does not match the size".into()))
}

/// Encodes straight RGBA8 to PNG bytes.
pub fn encode_png(bm: &Bitmap) -> Result<Vec<u8>, CodecError> {
    if bm.w == 0 || bm.h == 0 {
        return Err(CodecError::Size(bm.w, bm.h));
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, bm.w, bm.h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut w = enc.write_header().map_err(|e| CodecError::Png(e.to_string()))?;
        w.write_image_data(&bm.px).map_err(|e| CodecError::Png(e.to_string()))?;
    }
    Ok(out)
}

/// The bytes of a base64 `data:` URL.
pub fn data_url_bytes(url: &str) -> Result<Vec<u8>, CodecError> {
    let rest = url.strip_prefix("data:").ok_or(CodecError::NotADataUrl)?;
    let (head, body) = rest.split_once(',').ok_or(CodecError::NotADataUrl)?;
    if !head.ends_with(";base64") {
        return Err(CodecError::NotADataUrl);
    }
    STANDARD.decode(body.trim()).map_err(|e| CodecError::Base64(e.to_string()))
}

/// Decodes a `data:image/png;base64,...` URL.
pub fn decode_data_url(url: &str) -> Result<Bitmap, CodecError> {
    decode_png(&data_url_bytes(url)?)
}

/// Encodes a bitmap as a `data:image/png;base64,...` URL.
pub fn encode_data_url(bm: &Bitmap) -> Result<String, CodecError> {
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(encode_png(bm)?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bitmap_survives_png_and_data_url() {
        let mut bm = Bitmap::new(5, 3);
        bm.set(1, 1, [10, 20, 30, 40]);
        bm.set(4, 2, [255, 128, 0, 255]);
        let url = encode_data_url(&bm).expect("encode");
        assert!(url.starts_with("data:image/png;base64,"));
        assert_eq!(decode_data_url(&url).expect("decode"), bm);
    }

    #[test]
    fn rubbish_is_refused_not_panicked_on() {
        assert_eq!(decode_data_url("hello"), Err(CodecError::NotADataUrl));
        assert!(matches!(decode_data_url("data:image/png;base64,@@@"), Err(CodecError::Base64(_))));
        assert!(matches!(decode_png(b"not a png"), Err(CodecError::Png(_))));
    }
}
