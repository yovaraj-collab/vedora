//! Pictures no browser draws, TIFF above all, turned into PNG on the way to the viewer.

use std::io::Cursor;

use image::{ImageFormat, ImageReader, Limits};

use crate::{Error, Result};

/// The longest side handed to the viewer, inside every engine's limit for one picture.
const MOST_SIDE: u32 = 8192;

pub fn to_png(bytes: Vec<u8>, ext: &str) -> Result<Vec<u8>> {
    let bad = |e: image::ImageError| Error::Picture(e.to_string());
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    // TGA has no signature, so its name is all there is to go by
    if reader.format().is_none() {
        if let Some(f) = ImageFormat::from_extension(ext) {
            reader.set_format(f);
        }
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(1 << 30);
    reader.limits(limits);
    let mut picture = reader.decode().map_err(bad)?;
    if picture.width().max(picture.height()) > MOST_SIDE {
        picture = picture.thumbnail(MOST_SIDE, MOST_SIDE);
    }
    // High dynamic range has no place in a PNG of eight bits a channel
    let picture = match picture {
        image::DynamicImage::ImageRgb32F(_) => image::DynamicImage::ImageRgb8(picture.to_rgb8()),
        image::DynamicImage::ImageRgba32F(_) => image::DynamicImage::ImageRgba8(picture.to_rgba8()),
        other => other,
    };
    let mut out = Cursor::new(Vec::new());
    picture.write_to(&mut out, ImageFormat::Png).map_err(bad)?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tiff_and_a_tga_become_png() {
        let made = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(7, 5, image::Rgb([18, 99, 241])));
        for (format, ext) in [(ImageFormat::Tiff, "tif"), (ImageFormat::Tga, "tga"), (ImageFormat::Qoi, "qoi")] {
            let mut bytes = Cursor::new(Vec::new());
            made.write_to(&mut bytes, format).unwrap();
            let png = to_png(bytes.into_inner(), ext).unwrap();
            let back = image::load_from_memory(&png).unwrap().to_rgb8();
            assert_eq!((back.width(), back.height()), (7, 5));
            assert_eq!(back.get_pixel(3, 3).0, [18, 99, 241]);
        }
        assert!(to_png(b"nonsense".to_vec(), "tif").is_err());
    }
}
