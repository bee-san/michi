//! Pictures from elsewhere, made into covers: checked, made smaller and
//! written again as JPEG, so nothing of the file itself is kept or sent on.

use std::io::Cursor;
use std::sync::{Mutex, PoisonError};

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, ImageReader, Limits, Rgb, RgbImage};
use sha2::{Digest, Sha256};

use crate::colours::{self, Colours};

/// The most bytes a picture may have.
pub const LARGEST_FILE: usize = 10 << 20;

/// The most pixels: a photo of a phone has 12 million. The service may use 256
/// MB, unpacking takes 3 or 4 bytes for each, and Anki can be read meanwhile.
const MOST_PIXELS: u64 = 16_000_000;
const MOST_MEMORY: u64 = 72 << 20;

/// What the three sizes have to fit in.
const SMALL: (u32, u32) = (200, 300);
const MEDIUM: (u32, u32) = (400, 600);
const LARGE: (u32, u32) = (600, 900);

/// JPEG's scale from 1 to 100.
const QUALITY: u8 = 78;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub tag: String,
    /// Those of the large one.
    pub width: u32,
    pub height: u32,
    pub small: Vec<u8>,
    pub medium: Vec<u8>,
    pub large: Vec<u8>,
    pub colours: Colours,
}

/// All three sizes. An error is a sentence about the picture.
pub fn cover(bytes: &[u8]) -> Result<Picture, String> {
    let whole = open(bytes)?;
    let large = DynamicImage::ImageRgb8(fit(&whole, LARGE));
    drop(whole);
    let small = jpeg(&fit(&large, SMALL))?;
    let medium = jpeg(&fit(&large, MEDIUM))?;
    let (width, height) = (large.width(), large.height());
    let large = jpeg(&large.into_rgb8())?;
    let colours = colours_of(&small).ok_or("The picture’s colours can’t be read. Send another one.")?;
    Ok(Picture { tag: tag(&large), width, height, small, medium, large, colours })
}

/// The colours of a cover, from its small picture as it is stored. So those of
/// an older cover are the same as if it came today.
pub fn colours_of(small: &[u8]) -> Option<Colours> {
    let picture = image::load_from_memory_with_format(small, ImageFormat::Jpeg).ok()?;
    Some(colours::of_picture(&picture.into_rgb8()))
}

/// The middle size of a cover from before there was one, from its large picture
/// as it is stored.
pub fn medium_of(large: &[u8]) -> Option<Vec<u8>> {
    let picture = image::load_from_memory_with_format(large, ImageFormat::Jpeg).ok()?;
    jpeg(&fit(&picture, MEDIUM)).ok()
}

/// Only the small size, for a suggestion.
pub fn small(bytes: &[u8]) -> Result<Vec<u8>, String> {
    jpeg(&fit(&open(bytes)?, SMALL))
}

fn tag(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().take(6).map(|byte| format!("{byte:02x}")).collect()
}

/// Looks at the type and the size before anything is unpacked.
fn open(bytes: &[u8]) -> Result<DynamicImage, String> {
    // One at a time, so that two large ones don't need the memory together.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);

    if bytes.len() > LARGEST_FILE {
        return Err("The picture is larger than 10 MB. Send a smaller one.".into());
    }
    let format = match image::guess_format(bytes) {
        Ok(format @ (ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)) => format,
        _ => return Err("This isn’t a JPEG, PNG or WebP picture. Send one of those.".into()),
    };
    let reader = || ImageReader::with_format(Cursor::new(bytes), format);
    let broken = |_| "The picture is damaged and can’t be read. Send another one.".to_owned();
    let (width, height) = reader().into_dimensions().map_err(broken)?;
    if u64::from(width) * u64::from(height) > MOST_PIXELS {
        return Err(format!(
            "The picture has {width} × {height} pixels. Send one with at most 16 million, such as 3200 × 4800."
        ));
    }
    if width < 16 || height < 16 {
        return Err(format!("The picture has only {width} × {height} pixels. Send a larger one."));
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(MOST_MEMORY);
    let mut reader = reader();
    reader.limits(limits);
    reader.decode().map_err(broken)
}

/// As large as fits, never larger than it was, on white where it was see-through.
fn fit(picture: &DynamicImage, (width, height): (u32, u32)) -> RgbImage {
    let fits = picture.width() <= width && picture.height() <= height;
    // A quick step to twice the size first: the good filter needs 16 bytes a pixel.
    let rough;
    let picture = if picture.width() > width * 4 || picture.height() > height * 4 {
        rough = picture.thumbnail(width * 2, height * 2);
        &rough
    } else {
        picture
    };
    let sized = if fits { picture.clone() } else { picture.resize(width, height, FilterType::Lanczos3) };
    if !sized.color().has_alpha() {
        return sized.into_rgb8();
    }
    let sized = sized.into_rgba8();
    RgbImage::from_fn(sized.width(), sized.height(), |x, y| {
        let [r, g, b, a] = sized.get_pixel(x, y).0;
        let on_white = |v: u8| ((u32::from(v) * u32::from(a) + 255 * (255 - u32::from(a))) / 255) as u8;
        Rgb([on_white(r), on_white(g), on_white(b)])
    })
}

fn jpeg(picture: &RgbImage) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, QUALITY)
        .encode_image(picture)
        .map_err(|error| format!("The picture couldn’t be saved: {error}. Send another one."))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn file(picture: DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        picture.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    fn size(bytes: &[u8]) -> (u32, u32) {
        assert_eq!(image::guess_format(bytes).unwrap(), ImageFormat::Jpeg);
        ImageReader::with_format(Cursor::new(bytes), ImageFormat::Jpeg).into_dimensions().unwrap()
    }

    #[test]
    fn a_cover_has_three_sizes_and_keeps_its_shape() {
        for format in [ImageFormat::Jpeg, ImageFormat::Png, ImageFormat::WebP] {
            let picture = DynamicImage::ImageRgb8(RgbImage::from_pixel(1400, 2100, Rgb([10, 90, 200])));
            let cover = cover(&file(picture, format)).unwrap();
            assert_eq!((cover.width, cover.height), (600, 900));
            assert_eq!((size(&cover.large), size(&cover.small)), ((600, 900), (200, 300)));
            assert_eq!(size(&cover.medium), (400, 600));
            assert_eq!(size(&medium_of(&cover.large).unwrap()), (400, 600));
        }
        let wide = DynamicImage::ImageRgb8(RgbImage::new(4000, 1000));
        let cover = cover(&file(wide, ImageFormat::Png)).unwrap();
        assert_eq!((size(&cover.large), size(&cover.small)), ((600, 150), (200, 50)));
    }

    #[test]
    fn a_small_picture_isnt_blown_up_and_see_through_is_white() {
        let clear = DynamicImage::ImageRgba8(RgbaImage::from_pixel(120, 160, Rgba([0, 0, 0, 0])));
        let cover = cover(&file(clear, ImageFormat::Png)).unwrap();
        assert_eq!((size(&cover.large), size(&cover.medium)), ((120, 160), (120, 160)));
        let pixels = image::load_from_memory(&cover.large).unwrap().into_rgb8();
        assert!(pixels.pixels().all(|pixel| pixel.0.iter().all(|value| *value > 250)));
    }

    #[test]
    fn what_isnt_a_good_picture_is_refused() {
        let good = file(DynamicImage::ImageRgb8(RgbImage::new(300, 300)), ImageFormat::Png);
        for (bytes, says) in [
            (b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec(), "isn’t a JPEG"),
            (b"GIF89a\x01\x00\x01\x00".to_vec(), "isn’t a JPEG"),
            (Vec::new(), "isn’t a JPEG"),
            (good[..60].to_vec(), "damaged"),
            (vec![0; LARGEST_FILE + 1], "larger than 10 MB"),
            (file(DynamicImage::ImageRgb8(RgbImage::new(8, 8)), ImageFormat::Png), "only 8 × 8"),
        ] {
            let error = cover(&bytes).unwrap_err();
            assert!(error.contains(says), "{error}");
        }
        // The size is read from the start of the file, before it is unpacked.
        let mut huge = good;
        huge[16..24].copy_from_slice(&[0, 0, 0x75, 0x30, 0, 0, 0x75, 0x30]);
        let crc = crc(&huge[12..29]);
        huge[29..33].copy_from_slice(&crc.to_be_bytes());
        let error = cover(&huge).unwrap_err();
        assert!(error.contains("30000 × 30000"), "{error}");
    }

    /// The checksum PNG has after each part.
    fn crc(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(u32::MAX, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |crc, _| (crc >> 1) ^ (0xedb8_8320 * (crc & 1)))
        })
    }
}
