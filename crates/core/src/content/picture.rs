//! The pictures that come from anybody: which of them the UI may draw.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

/// The most bytes that a picture has. One of the largest icons on Modrinth has some 500 kB.
pub(crate) const LARGEST: usize = 1024 * 1024;

/// The most pixels on each side. The largest icons on Modrinth have some 1,200. A small file can hold a huge picture,
/// which would fill the memory when it is drawn.
const LONGEST_SIDE: u32 = 2048;

/// The picture as an address that holds all of it, or nothing when it is none that the UI may draw. What it is
/// is seen in its first bytes, and never taken from whoever sent it. A drawing (SVG) is none of them, because it is
/// a document that can hold more than a picture.
pub(crate) fn address_of(picture: &[u8]) -> Option<String> {
    if picture.len() > LARGEST {
        return None;
    }
    let (kind, width, height) = look(picture)?;
    let fits = |side: u32| (1..=LONGEST_SIDE).contains(&side);
    let content = || STANDARD.encode(picture);
    (fits(width) && fits(height)).then(|| format!("data:image/{kind};base64,{}", content()))
}

/// What kind of picture it is, its width and its height.
fn look(picture: &[u8]) -> Option<(&'static str, u32, u32)> {
    if picture.starts_with(b"\x89PNG\r\n\x1a\n") {
        let side = |at| Some(u32::from_be_bytes(*picture.get(at..)?.first_chunk()?));
        return Some(("png", side(16)?, side(20)?));
    }
    if picture.starts_with(b"GIF87a") || picture.starts_with(b"GIF89a") {
        return Some(("gif", small(picture, 6)?, small(picture, 8)?));
    }
    if picture.starts_with(b"\xff\xd8\xff") {
        let (width, height) = jpeg(picture)?;
        return Some(("jpeg", width, height));
    }
    if picture.starts_with(b"RIFF") && picture.get(8..12)? == b"WEBP" {
        let (width, height) = webp(picture)?;
        return Some(("webp", width, height));
    }
    None
}

/// Two bytes, the small one first.
fn small(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u16::from_le_bytes(*bytes.get(at..)?.first_chunk()?).into())
}

fn webp(picture: &[u8]) -> Option<(u32, u32)> {
    let side = |at| Some(small(picture, at)? | u32::from(*picture.get(at + 2)?) << 16);
    match picture.get(12..16)? {
        // The upper two bits say how it is scaled.
        b"VP8 " => Some((small(picture, 26)? & 0x3fff, small(picture, 28)? & 0x3fff)),
        b"VP8L" => {
            let both = u32::from_le_bytes(*picture.get(21..)?.first_chunk()?);
            Some(((both & 0x3fff) + 1, (both >> 14 & 0x3fff) + 1))
        }
        b"VP8X" => Some((side(24)? + 1, side(27)? + 1)),
        _ => None,
    }
}

/// A JPEG is a row of parts with their lengths, and one of the first has the size of the picture.
fn jpeg(picture: &[u8]) -> Option<(u32, u32)> {
    let two = |at: usize| Some(u16::from_be_bytes(*picture.get(at..)?.first_chunk()?));
    let mut at = 2;
    loop {
        let [0xff, kind] = *picture.get(at..)?.first_chunk()? else {
            return None;
        };
        match kind {
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                return Some((two(at + 7)?.into(), two(at + 5)?.into()));
            }
            // The picture itself, before anything has said how large it is.
            0xda => return None,
            _ => at += 2 + usize::from(two(at + 2)?),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The beginning of a PNG of this size, which is all that is looked at.
    pub(crate) fn png(width: u32, height: u32) -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend(width.to_be_bytes());
        png.extend(height.to_be_bytes());
        png
    }

    fn webp(kind: &[u8], rest: &[u8]) -> Vec<u8> {
        [b"RIFF\0\0\0\0WEBP", kind, b"\0\0\0\0", rest].concat()
    }

    #[test]
    fn the_size_of_each_kind_is_found() {
        let jpeg = b"\xff\xd8\xff\xe0\0\x04ab\xff\xc2\0\x0b\x08\0\x30\0\x60";
        let lossless: u32 = 95 | 47 << 14;
        let pictures = [
            ("png", png(96, 48)),
            ("gif", b"GIF89a\x60\0\x30\0".to_vec()),
            ("jpeg", jpeg.to_vec()),
            ("webp", webp(b"VP8 ", b"\0\0\0\x9d\x01\x2a\x60\x40\x30\0")),
            (
                "webp",
                webp(b"VP8L", &[&[0x2f], &lossless.to_le_bytes()[..]].concat()),
            ),
            ("webp", webp(b"VP8X", &[0, 0, 0, 0, 95, 0, 0, 47, 0, 0])),
        ];
        for (kind, picture) in pictures {
            assert_eq!(look(&picture), Some((kind, 96, 48)), "{kind}");
            let address = address_of(&picture).unwrap();
            assert!(address.starts_with(&format!("data:image/{kind};base64,")));
            // Cut off anywhere it is no picture, or the same one.
            for end in 0..picture.len() {
                let cut = look(&picture[..end]);
                assert!(cut.is_none(), "{kind} cut at {end}: {cut:?}");
            }
        }
    }

    #[test]
    fn the_address_holds_the_whole_picture() {
        let picture = png(1, 1);
        let address = address_of(&picture).unwrap();
        let content = address.strip_prefix("data:image/png;base64,").unwrap();
        assert_eq!(STANDARD.decode(content).unwrap(), picture);
    }

    #[test]
    fn what_is_too_large_or_no_picture_is_not_drawn() {
        assert!(address_of(&png(LONGEST_SIDE, LONGEST_SIDE)).is_some());
        assert_eq!(address_of(&png(LONGEST_SIDE + 1, 1)), None);
        assert_eq!(address_of(&png(1, LONGEST_SIDE + 1)), None);
        assert_eq!(address_of(&png(0, 1)), None);
        let mut heavy = png(1, 1);
        heavy.resize(LARGEST, 0);
        assert!(address_of(&heavy).is_some());
        heavy.push(0);
        assert_eq!(address_of(&heavy), None);
        for other in [
            &b""[..],
            b"<svg xmlns='http://www.w3.org/2000/svg'/>",
            b"<html>",
            b"\xff\xd8\xff\xda\0\x02",
            b"RIFF\0\0\0\0WAVE",
        ] {
            assert_eq!(address_of(other), None);
        }
    }
}
