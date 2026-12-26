//! Cover images: what they are, how large they get, and where they belong.

use crate::db::Cover;
use crate::edit;
use crate::journal::{Plan, Values};
use crate::t;
use image::codecs::jpeg::JpegEncoder;
use image::{imageops::FilterType, DynamicImage, ImageDecoder, ImageReader, Limits};
use std::ffi::OsStr;
use std::io::Cursor;
use std::path::{Path, PathBuf};

/// Larger files are refused: tag parsers have limits, too.
pub const MAX_BYTES: usize = 12 << 20;

/// MIME type, judged by the first bytes.
pub fn image_type(data: &[u8]) -> Option<&'static str> {
    match data {
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// Shorter side in pixels, 0 if unknown.
pub fn shorter_side(data: &[u8]) -> i64 {
    imagesize::blob_size(data).map_or(0, |s| s.width.min(s.height) as i64)
}

/// Checks a picture for use as a cover file.
pub fn check(data: &[u8]) -> Result<(), String> {
    if data.len() > MAX_BYTES {
        return Err(t!("the picture is larger than {} MB", MAX_BYTES >> 20));
    }
    match image_type(data) {
        Some("image/jpeg" | "image/png" | "image/webp") => decode(data).map(|_| ()),
        _ => Err(t!("only JPEG, PNG and WebP pictures are supported").to_owned()),
    }
}

fn decode(data: &[u8]) -> Result<DynamicImage, String> {
    let read = || -> image::ImageResult<DynamicImage> {
        let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format()?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(12_000);
        limits.max_image_height = Some(12_000);
        limits.max_alloc = Some(256 << 20);
        reader.limits(limits);
        let mut decoder = reader.into_decoder()?;
        let orientation = decoder.orientation()?;
        let mut picture = DynamicImage::from_decoder(decoder)?;
        picture.apply_orientation(orientation);
        Ok(picture)
    };
    std::panic::catch_unwind(read)
        .map_err(|_| t!("the picture is damaged").to_owned())?
        .map_err(|e| t!("the picture cannot be read: {}", e))
}

/// The picture for the tags: unchanged if possible, otherwise a JPEG whose longer
/// side has at most `max` pixels.
pub fn for_tags(data: &[u8], max: Option<u32>) -> Result<Vec<u8>, String> {
    check(data)?;
    let size = imagesize::blob_size(data).map_err(|e| t!("the picture: {}", e))?;
    let max = max.unwrap_or(u32::MAX);
    let fits = size.width.max(size.height) <= max as usize;
    if fits && matches!(image_type(data), Some("image/jpeg" | "image/png")) {
        return Ok(data.to_vec());
    }
    let mut picture = decode(data)?;
    if !fits {
        picture = picture.resize(max, max, FilterType::Lanczos3);
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 90)
        .encode_image(&on_white(picture))
        .map_err(|e| t!("converting the picture: {}", e))?;
    Ok(out)
}

/// A small square JPEG for lists.
pub fn thumbnail(data: &[u8], side: u32) -> Result<Vec<u8>, String> {
    let picture = decode(data)?;
    // the fast way first: photos of a cover can have many megapixels
    let picture = match picture.width().min(picture.height()) > side * 4 {
        true => picture.thumbnail(side * 4, side * 4),
        false => picture,
    };
    let picture = picture.resize_to_fill(side, side, FilterType::Triangle);
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 82)
        .encode_image(&on_white(picture))
        .map_err(|e| t!("converting the picture: {}", e))?;
    Ok(out)
}

/// JPEG knows no transparency; without this, transparent parts would turn black.
fn on_white(picture: DynamicImage) -> image::RgbImage {
    if !picture.color().has_alpha() {
        return picture.into_rgb8();
    }
    let rgba = picture.into_rgba8();
    image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let mix = |c: u8| {
            let (c, a) = (u32::from(c), u32::from(a));
            ((c * a + 255 * (255 - a)) / 255) as u8
        };
        image::Rgb([mix(r), mix(g), mix(b)])
    })
}

/// The best cover file in one of these folders; the first folder wins.
pub fn best<'a>(covers: &'a [Cover], folders: &[&Path]) -> Option<&'a Cover> {
    folders.iter().find_map(|folder| {
        let here = covers.iter().filter(|c| c.path.parent() == Some(folder));
        here.max_by_key(|c| c.pixels)
    })
}

/// Where a new cover file goes: over an existing one of the same type, so that no
/// second one appears. The others would contradict it and are to be removed.
pub fn place(folder: &Path, existing: &[&Path], image: &[u8]) -> (PathBuf, Vec<PathBuf>) {
    let extensions: &[&str] = match image_type(image) {
        Some("image/png") => &["png"],
        Some("image/webp") => &["webp"],
        _ => &["jpg", "jpeg"],
    };
    let is = |part: Option<&OsStr>, list: &[&str]| {
        let part = part.and_then(OsStr::to_str);
        part.is_some_and(|p| list.iter().any(|l| p.eq_ignore_ascii_case(l)))
    };
    let mut same = existing.iter().filter(|p| is(p.extension(), extensions));
    let first = same.clone().next();
    let named = same.find(|p| is(p.file_stem(), &["cover"]));
    let target = match named.or(first) {
        Some(p) => p.to_path_buf(),
        None => folder.join(format!("cover.{}", extensions[0])),
    };
    let others = existing.iter().filter(|p| **p != target);
    let others = others.map(|p| p.to_path_buf()).collect();
    (target, others)
}

/// Changes for a preview, with the pictures they need.
#[derive(Debug, Default)]
pub struct Plans {
    pub plans: Vec<Plan>,
    pub pictures: Vec<Vec<u8>>,
    /// Files that cannot be changed, and why.
    pub refused: Vec<(PathBuf, String)>,
}

impl Plans {
    /// Embeds `image` as the front cover into `file`. `empty`: the file is known to
    /// have no picture, which spares reading it.
    pub fn embed(&mut self, library: &Path, file: &Path, empty: bool, image: &[u8]) {
        let path = library.join(file);
        let plan = || -> Result<_, String> {
            let front = edit::front(&path, image)?;
            let old = match empty {
                true => Vec::new(),
                false => edit::read_pictures(&path)?.raw,
            };
            let new = edit::with_front(&old, front);
            Ok((old, new))
        };
        match plan() {
            Err(e) => self.refused.push((file.to_path_buf(), e)),
            Ok((old, new)) if old == new => {}
            Ok((old, new)) => {
                self.plans.push(Plan {
                    library: library.to_path_buf(),
                    path: file.to_path_buf(),
                    before: Values::embedded(&old),
                    after: Values::embedded(&new),
                });
                // the old ones for showing them in the preview
                for picture in old.into_iter().chain(new) {
                    if !self.pictures.contains(&picture) {
                        self.pictures.push(picture);
                    }
                }
            }
        }
    }

    /// Makes `image` the only cover file in `folder`.
    pub fn save(&mut self, library: &Path, folder: &Path, existing: &[&Path], image: &[u8]) {
        let (target, others) = place(folder, existing, image);
        self.file(library, target, Some(image));
        for other in others {
            self.file(library, other, None);
        }
    }

    fn file(&mut self, library: &Path, path: PathBuf, new: Option<&[u8]>) {
        match edit::read_file(&library.join(&path)) {
            Err(e) => self.refused.push((path, e)),
            Ok(old) if old.as_deref() == new => {}
            Ok(old) => {
                self.plans.push(Plan {
                    library: library.to_path_buf(),
                    path,
                    before: Values::file(old.as_deref()),
                    after: Values::file(new),
                });
                self.pictures.extend(old);
                self.pictures.extend(new.map(<[u8]>::to_vec));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32, format: image::ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let p = image::RgbaImage::from_pixel(width, height, image::Rgba([200, 0, 0, 0]));
        let p = DynamicImage::from(p);
        let p = match format {
            image::ImageFormat::Jpeg => p.into_rgb8().into(),
            _ => p,
        };
        p.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    #[test]
    fn only_converted_if_necessary() {
        let jpeg = picture(300, 200, image::ImageFormat::Jpeg);
        for data in [&jpeg, &picture(9, 1000, image::ImageFormat::Png)] {
            let small = thumbnail(data, 96).unwrap();
            let size = imagesize::blob_size(&small).unwrap();
            assert_eq!((size.width, size.height), (96, 96));
        }
        assert!(thumbnail(b"nothing", 96).is_err());
        assert_eq!(for_tags(&jpeg, Some(300)).unwrap(), jpeg);
        assert_eq!(for_tags(&jpeg, None).unwrap(), jpeg);
        let small = for_tags(&jpeg, Some(150)).unwrap();
        let size = imagesize::blob_size(&small).unwrap();
        assert_eq!((size.width, size.height), (150, 100));

        let webp = picture(40, 40, image::ImageFormat::WebP);
        let converted = for_tags(&webp, None).unwrap();
        assert_eq!(image_type(&converted), Some("image/jpeg"));
        let pixel = decode(&converted).unwrap().into_rgb8().get_pixel(5, 5).0;
        assert!(pixel.iter().all(|c| *c > 250), "{pixel:?}");
    }

    #[test]
    fn damaged_pictures_are_refused() {
        let mut png = picture(50, 50, image::ImageFormat::Png);
        assert!(check(&png).is_ok());
        png.truncate(60);
        assert!(check(&png).is_err());
        assert!(check(b"<svg>").is_err());
    }

    #[test]
    fn place_of_the_file() {
        let jpeg = [0xff, 0xd8, 0xff];
        let at = |existing: &[&str]| {
            let existing: Vec<&Path> = existing.iter().map(Path::new).collect();
            let (target, others) = place(Path::new("a"), &existing, &jpeg);
            (target.to_str().unwrap().to_owned(), others.len())
        };
        assert_eq!(at(&[]), ("a/cover.jpg".to_owned(), 0));
        assert_eq!(at(&["a/Folder.JPG"]), ("a/Folder.JPG".to_owned(), 0));
        let three = ["a/folder.jpg", "a/Cover.jpeg", "a/cover.png"];
        assert_eq!(at(&three), ("a/Cover.jpeg".to_owned(), 2));
    }
}
