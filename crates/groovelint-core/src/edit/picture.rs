//! Embedded pictures as they are stored in each format, byte for byte, so that
//! undoing can restore them even if this program does not understand them.

use super::{Format, Result};
use crate::cover::image_type;
use crate::t;
use lofty::config::ParsingMode;
use lofty::picture::{MimeType, Picture, PictureInformation, PictureType};

/// First byte: the format, then the raw data.
pub type Raw = Vec<u8>;

const ID3: u8 = b'I';
const FLAC: u8 = b'F';
const MP4: u8 = b'M';
const APE: u8 = b'A';
const FRONT: u8 = 3;

/// The picture data of a new front cover.
pub(super) fn front(format: Format, image: &[u8]) -> Result<Raw> {
    let mime = image_type(image).ok_or(t!("not a picture"))?;
    if !matches!(mime, "image/jpeg" | "image/png") {
        return Err(t!("only JPEG and PNG can be embedded").to_owned());
    }
    Ok(match format {
        Format::Ape => {
            // binary data, with the name of a file in front
            let name = match mime {
                "image/png" => &b"cover.png\0"[..],
                _ => b"cover.jpg\0",
            };
            [&[APE, 2, 0, 0, 0], &b"Cover Art (Front)\0"[..], name, image].concat()
        }
        Format::Mp3 | Format::Aac | Format::Wav | Format::Aiff | Format::Dff | Format::Dsf => {
            // no flags, Latin-1, MIME type, front cover, no description
            let mut raw = vec![ID3, 0, 0, 0];
            raw.extend(mime.as_bytes());
            raw.extend([0, FRONT, 0]);
            raw.extend(image);
            raw
        }
        Format::Mp4 => from_mp4(&picture(mime, image)),
        Format::Flac | Format::Opus | Format::Vorbis => {
            let picture = picture(mime, image);
            let info = PictureInformation::from_picture(&picture).unwrap_or_default();
            from_flac(&picture, info)
        }
    })
}

fn picture(mime: &str, image: &[u8]) -> Picture {
    Picture::unchecked(image.to_vec())
        .pic_type(PictureType::CoverFront)
        .mime_type(MimeType::from_str(mime))
        .build()
}

/// Puts the new front cover first and keeps pictures of another kind, such as the
/// back of the album.
pub fn with_front(old: &[Raw], new: Raw) -> Vec<Raw> {
    let kept = old.iter().filter(|r| kind(r).is_some_and(|k| k > FRONT));
    std::iter::once(new).chain(kept.cloned()).collect()
}

/// `None` if unknown.
fn kind(raw: &[u8]) -> Option<u8> {
    match raw.split_first()? {
        (&ID3, frame) => id3(frame).map(|(kind, _)| kind),
        (&FLAC, block) => block.get(3).copied(),
        (&APE, item) => ape(item).map(|(front, _)| if front { FRONT } else { FRONT + 1 }),
        _ => None,
    }
}

/// The image in it.
pub fn image(raw: &[u8]) -> Option<&[u8]> {
    match raw.split_first()? {
        (&ID3, frame) => id3(frame).map(|(_, image)| image),
        (&FLAC, block) => flac(block),
        (&MP4, data) => data.get(1..),
        (&APE, item) => ape(item).map(|(_, image)| image),
        _ => None,
    }
}

/// Kind and image of an ID3v2 frame, which starts with its two flag bytes.
fn id3(frame: &[u8]) -> Option<(u8, &[u8])> {
    let ([_, 0, encoding], rest) = frame.split_first_chunk()? else {
        return None; // compressed, encrypted or unsynchronised
    };
    let mime = rest.iter().position(|b| *b == 0)?;
    let (kind, rest) = rest[mime + 1..].split_first()?;
    let image = match encoding {
        // UTF-16: ends with two zeros at an even position
        1 | 2 => {
            let end = rest.as_chunks::<2>().0.iter().position(|c| *c == [0, 0])?;
            &rest[end * 2 + 2..]
        }
        _ => &rest[rest.iter().position(|b| *b == 0)? + 1..],
    };
    Some((*kind, image))
}

/// Whether it is the front cover, and the image. In front: four bytes and two texts.
fn ape(item: &[u8]) -> Option<(bool, &[u8])> {
    let item = item.get(4..)?;
    let end = item.iter().position(|b| *b == 0)?;
    let data = &item[end + 1..];
    let start = data.iter().position(|b| *b == 0)? + 1;
    let front = item[..end].eq_ignore_ascii_case(b"Cover Art (Front)");
    Some((front, &data[start..]))
}

pub(super) fn from_ape(item: &[u8]) -> Raw {
    [&[APE], item].concat()
}

pub(super) fn to_ape(raw: &[u8]) -> Result<Vec<u8>> {
    let item = raw
        .strip_prefix(&[APE])
        .ok_or(t!("picture of another format"))?;
    Ok(item.to_vec())
}

fn flac(block: &[u8]) -> Option<&[u8]> {
    let take = |at: usize| -> Option<(usize, usize)> {
        let length = u32::from_be_bytes(block.get(at..at + 4)?.try_into().ok()?) as usize;
        Some((at + 4, (at + 4).checked_add(length)?))
    };
    let (_, mime) = take(4)?;
    let (_, description) = take(mime)?;
    // width, height, depth, colours
    let (start, end) = take(description + 16)?;
    block.get(start..end)
}

pub(super) fn from_flac(picture: &Picture, info: PictureInformation) -> Raw {
    let mut raw = vec![FLAC];
    raw.extend(picture.as_flac_bytes(info, false));
    raw
}

pub(super) fn to_flac(raw: &[u8]) -> Result<(Picture, PictureInformation)> {
    let block = raw
        .strip_prefix(&[FLAC])
        .ok_or(t!("picture of another format"))?;
    Picture::from_flac_bytes(block, false, ParsingMode::Strict)
        .map_err(|e| t!("the picture: {}", e))
}

pub(super) fn from_mp4(picture: &Picture) -> Raw {
    let mime = match picture.mime_type() {
        Some(MimeType::Jpeg) => 13,
        Some(MimeType::Png) => 14,
        Some(MimeType::Bmp) => 27,
        Some(MimeType::Gif) => 12,
        _ => 0,
    };
    [&[MP4, mime], picture.data()].concat()
}

pub(super) fn to_mp4(raw: &[u8]) -> Result<Picture> {
    let [MP4, mime, data @ ..] = raw else {
        return Err(t!("picture of another format").to_owned());
    };
    let picture = Picture::unchecked(data.to_vec());
    let mime = match mime {
        13 => MimeType::Jpeg,
        14 => MimeType::Png,
        27 => MimeType::Bmp,
        12 => MimeType::Gif,
        _ => return Ok(picture.build()),
    };
    Ok(picture.mime_type(mime).build())
}

pub(super) fn from_id3(flags: [u8; 2], data: &[u8]) -> Raw {
    [&[ID3], &flags[..], data].concat()
}

pub(super) fn to_id3(raw: &[u8]) -> Result<([u8; 2], Vec<u8>)> {
    match raw {
        [ID3, a, b, data @ ..] => Ok(([*a, *b], data.to_vec())),
        _ => Err(t!("picture of another format").to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 1, 2, 3];

    #[test]
    fn the_image_is_found_in_every_format() {
        for f in [
            Format::Mp3,
            Format::Flac,
            Format::Mp4,
            Format::Opus,
            Format::Ape,
        ] {
            let raw = front(f, JPEG).unwrap();
            assert_eq!(image(&raw), Some(JPEG));
        }
        // "UTF-16, description "ab"
        let frame = b"I\0\0\x01image/png\0\x04\xff\xfea\0b\0\0\0\x89PNG";
        assert_eq!(image(frame), Some(&b"\x89PNG"[..]));
        assert_eq!(kind(frame), Some(4));
        for broken in [
            &b""[..],
            b"I",
            b"I\0\0\0image",
            b"F\0\0\0\x03\xff\xff\xff\xff",
            b"M",
        ] {
            assert_eq!(image(broken), None);
        }
    }

    #[test]
    fn only_the_front_is_replaced() {
        let new = front(Format::Mp3, JPEG).unwrap();
        let mut back = new.clone();
        back[15] = 4;
        assert_eq!(kind(&back), Some(4));
        let old = [new.clone(), back.clone()];
        assert_eq!(with_front(&old, new.clone()), [new, back]);
    }

    /// Beat grids and cue points stay, and undoing restores the same bytes, for
    /// larger and for smaller pictures.
    #[test]
    fn data_of_dj_software_survives() {
        let silence = include_bytes!("../../../testlib/fixtures/silence.mp3");
        let start = super::super::id3v2::area(silence).unwrap().unwrap_or(0);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mp3");
        for version in [3, 4] {
            for padding in [0, 500, 200_000] {
                let mut original = super::super::id3v2::tests::dj_tag(version, padding);
                original.extend(&silence[start..]);
                std::fs::write(&path, &original).unwrap();
                let old = super::super::read_pictures(&path).unwrap();
                assert_eq!(old.raw.len(), 1);
                for size in [10, 900, 300_000] {
                    let image = [JPEG, &vec![7; size]].concat();
                    let new = super::super::Pictures {
                        raw: with_front(&old.raw, front(Format::Mp3, &image).unwrap()),
                        area: None,
                    };
                    super::super::write_pictures(&path, 1, &new).unwrap();
                    let changed = std::fs::read(&path).unwrap();
                    let has = |what: &[u8]| changed.windows(what.len()).any(|w| w == what);
                    assert!(has(b"TRAKTOR4") && has(b"Serato Markers_") && has(&image));
                    assert!(changed.ends_with(&silence[start..]));
                    super::super::write_pictures(&path, 1, &old).unwrap();
                    assert!(std::fs::read(&path).unwrap() == original);
                }
            }
        }
    }
}
