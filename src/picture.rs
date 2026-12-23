//! Converts copied images between Windows' clipboard format and PNG.

use std::io::Cursor;

use image::codecs::bmp::BmpDecoder;
use image::codecs::png::{CompressionType, FilterType, PngDecoder, PngEncoder};
use image::{DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, RgbaImage};

/// Larger images are refused, so a broken header can't use up the memory.
const MAX_PIXELS: u64 = 100_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    /// Four bytes per pixel, top row first.
    pub rgba: Vec<u8>,
}

/// Reads the bitmap format apps put on the clipboard (`CF_DIB`).
pub fn from_dib(dib: &[u8]) -> Option<Pixels> {
    let mut pixels = decode(BmpDecoder::new_without_file_header(Cursor::new(dib)).ok()?)?;
    // Many apps leave the transparency bytes at zero when they mean "solid".
    if pixels
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .all(|pixel| pixel[3] == 0)
    {
        for pixel in pixels.rgba.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
    }
    Some(pixels)
}

/// Writes a bitmap that any app can paste (`CF_DIB`).
pub fn to_dib(pixels: &Pixels) -> Vec<u8> {
    let mut dib = Vec::with_capacity(40 + pixels.rgba.len());
    dib.extend(40u32.to_le_bytes());
    dib.extend(pixels.width.to_le_bytes());
    dib.extend(pixels.height.to_le_bytes());
    dib.extend(1u16.to_le_bytes());
    dib.extend(32u16.to_le_bytes());
    // Uncompressed, with every optional field left at zero.
    dib.extend([0; 24]);
    let row_length = pixels.width as usize * 4;
    for row in pixels.rgba.chunks_exact(row_length.max(1)).rev() {
        for pixel in row.as_chunks::<4>().0 {
            dib.extend([pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    dib
}

pub fn from_png(png: &[u8]) -> Option<Pixels> {
    decode(PngDecoder::new(Cursor::new(png)).ok()?)
}

pub fn to_png(pixels: &Pixels) -> Vec<u8> {
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Adaptive)
        .write_image(
            &pixels.rgba,
            pixels.width,
            pixels.height,
            ExtendedColorType::Rgba8,
        )
        .expect("the pixel data matches its size");
    png
}

/// A copy that fits in a square of `size` pixels. Small images stay as they are.
pub fn thumbnail(pixels: &Pixels, size: u32) -> Pixels {
    let longest = pixels.width.max(pixels.height);
    if longest <= size {
        return pixels.clone();
    }
    let scale = |side: u32| (u64::from(side) * u64::from(size) / u64::from(longest)).max(1) as u32;
    let Some(image) = RgbaImage::from_raw(pixels.width, pixels.height, pixels.rgba.clone()) else {
        return pixels.clone();
    };
    let small = image::imageops::thumbnail(&image, scale(pixels.width), scale(pixels.height));
    Pixels {
        width: small.width(),
        height: small.height(),
        rgba: small.into_raw(),
    }
}

fn decode(decoder: impl ImageDecoder) -> Option<Pixels> {
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return None;
    }
    let image = DynamicImage::from_decoder(decoder).ok()?.into_rgba8();
    Some(Pixels {
        width,
        height,
        rgba: image.into_raw(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Top row red, green. Bottom row blue, white.
    fn sample() -> Pixels {
        Pixels {
            width: 2,
            height: 2,
            rgba: vec![
                255, 0, 0, 255, 0, 255, 0, 255, //
                0, 0, 255, 255, 255, 255, 255, 255,
            ],
        }
    }

    fn header(width: i32, height: i32, bits: u16) -> Vec<u8> {
        let mut dib = Vec::new();
        dib.extend(40u32.to_le_bytes());
        dib.extend(width.to_le_bytes());
        dib.extend(height.to_le_bytes());
        dib.extend(1u16.to_le_bytes());
        dib.extend(bits.to_le_bytes());
        dib.extend([0; 24]);
        dib
    }

    #[test]
    fn reads_a_24_bit_bitmap_stored_bottom_row_first() {
        let mut dib = header(2, 2, 24);
        dib.extend([255, 0, 0, 255, 255, 255, 0, 0]);
        dib.extend([0, 0, 255, 0, 255, 0, 0, 0]);
        assert_eq!(from_dib(&dib), Some(sample()));
    }

    #[test]
    fn a_32_bit_bitmap_with_empty_transparency_is_shown_as_solid() {
        let mut dib = header(1, 1, 32);
        dib.extend([1, 2, 3, 0]);
        assert_eq!(from_dib(&dib).unwrap().rgba, [3, 2, 1, 255]);
    }

    #[test]
    fn bitmaps_survive_a_round_trip() {
        assert_eq!(from_dib(&to_dib(&sample())), Some(sample()));
    }

    #[test]
    fn pngs_survive_a_round_trip_with_transparency() {
        let mut pixels = sample();
        pixels.rgba[3] = 100;
        assert_eq!(from_png(&to_png(&pixels)), Some(pixels));
    }

    #[test]
    fn broken_or_absurd_images_are_refused() {
        assert_eq!(from_dib(&[]), None);
        assert_eq!(from_dib(&header(2, 2, 24)), None);
        assert_eq!(from_dib(&header(1_000_000, 1_000_000, 32)), None);
        assert_eq!(from_png(b"not a png"), None);
    }

    #[test]
    fn thumbnails_keep_their_shape_and_never_grow() {
        let wide = Pixels {
            width: 400,
            height: 100,
            rgba: vec![9; 400 * 100 * 4],
        };
        let small = thumbnail(&wide, 100);
        assert_eq!((small.width, small.height), (100, 25));
        assert_eq!(small.rgba.len(), 100 * 25 * 4);
        assert_eq!(thumbnail(&sample(), 100), sample());
    }

    #[test]
    fn extremely_thin_images_still_get_a_thumbnail() {
        let line = Pixels {
            width: 5000,
            height: 1,
            rgba: vec![9; 5000 * 4],
        };
        let small = thumbnail(&line, 100);
        assert_eq!((small.width, small.height), (100, 1));
    }
}
