//! Real image downsampling with EXIF orientation, dimension/byte caps, and
//! cooperative cancellation checkpoints.

use {
    image::{
        ColorType, DynamicImage, ImageDecoder, ImageEncoder, ImageReader,
        codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder},
        imageops::FilterType,
        metadata::Orientation,
    },
    std::{
        fs::File,
        io::{BufReader, Seek},
        path::Path,
    },
};

/// Upper bound on either image axis before decoding to prevent decompression bombs.
const MAX_AXIS_DIM: u32 = 16_384;

/// Output of a successful thumbnail decode + downsample + PNG encode.
pub(super) struct DecodedThumb {
    pub(super) png_bytes: Vec<u8>,
    pub(super) decoded_bytes: usize,
}

#[derive(Debug)]
pub(super) enum DecodeError {
    Canceled,
    Unsupported,
    Failed,
}

/// Fast extension check for formats supported by the built-in decoder.
pub fn is_supported_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "bmp" | "gif" | "jpeg" | "jpg" | "png" | "tif" | "tiff" | "webp"
    )
}

/// Decode, orient, downsample to fit inside `bucket x bucket` (preserving aspect
/// ratio without upscaling), and encode as fast PNG.
///
/// `reserve_bytes` is invoked with the estimated RGBA decode buffer size before
/// pixel allocation so the scheduler can enforce its in-flight byte budget.
pub(super) fn decode_and_downsample<G>(
    mut file: File,
    bucket: u32,
    max_source_pixels: u64,
    is_canceled: &dyn Fn() -> bool,
    reserve_bytes: impl FnOnce(usize) -> Option<G>,
) -> Result<DecodedThumb, DecodeError> {
    if is_canceled() {
        return Err(DecodeError::Canceled);
    }

    let reader = ImageReader::new(BufReader::new(&mut file))
        .with_guessed_format()
        .map_err(|_| DecodeError::Failed)?;
    let Some(format) = reader.format() else {
        return Err(DecodeError::Unsupported);
    };

    let (width, height) = reader
        .into_dimensions()
        .map_err(|_| DecodeError::Unsupported)?;
    if width == 0
        || height == 0
        || width > MAX_AXIS_DIM
        || height > MAX_AXIS_DIM
        || (width as u64).saturating_mul(height as u64) > max_source_pixels
    {
        return Err(DecodeError::Unsupported);
    }

    if is_canceled() {
        return Err(DecodeError::Canceled);
    }

    // Reserve decoded RGBA footprint before allocating full pixel buffers.
    let estimated_rgba = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    let _budget_guard = reserve_bytes(estimated_rgba).ok_or(DecodeError::Canceled)?;

    if is_canceled() {
        return Err(DecodeError::Canceled);
    }

    file.rewind().map_err(|_| DecodeError::Failed)?;
    let mut decoder = ImageReader::with_format(BufReader::new(file), format)
        .into_decoder()
        .map_err(|_| DecodeError::Unsupported)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(|_| DecodeError::Failed)?;

    if is_canceled() {
        return Err(DecodeError::Canceled);
    }

    if orientation != Orientation::NoTransforms {
        img.apply_orientation(orientation);
    }

    if is_canceled() {
        return Err(DecodeError::Canceled);
    }

    let target = bucket.max(16);
    let resized = if img.width() > target || img.height() > target {
        img.resize(target, target, FilterType::Triangle)
    } else {
        img
    };

    if is_canceled() {
        return Err(DecodeError::Canceled);
    }

    let (out_w, out_h) = (resized.width(), resized.height());
    let decoded_bytes = (out_w as usize)
        .saturating_mul(out_h as usize)
        .saturating_mul(4);

    let png_bytes = encode_fast_png(&resized)?;
    Ok(DecodedThumb {
        png_bytes,
        decoded_bytes,
    })
}

fn encode_fast_png(img: &DynamicImage) -> Result<Vec<u8>, DecodeError> {
    let mut out = Vec::with_capacity(16 * 1024);
    let encoder = PngEncoder::new_with_quality(&mut out, CompressionType::Fast, PngFilter::Sub);
    if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        encoder
            .write_image(
                rgba.as_raw(),
                rgba.width(),
                rgba.height(),
                ColorType::Rgba8.into(),
            )
            .map_err(|_| DecodeError::Failed)?;
    } else {
        let rgb = img.to_rgb8();
        encoder
            .write_image(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                ColorType::Rgb8.into(),
            )
            .map_err(|_| DecodeError::Failed)?;
    }
    Ok(out)
}
