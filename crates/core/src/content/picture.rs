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
    if picture.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") {
        let side = |at| Some(u32::from_be_bytes(*picture.get(at..)?.first_chunk()?));
        return Some(("png", side(16)?, side(20)?));
    }
    if picture.starts_with(b"GIF87a") || picture.starts_with(b"GIF89a") {
        let (width, height) = gif(picture)?;
        return Some(("gif", width, height));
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

/// A GIF says the size of its screen, and then where each of its pictures lies. What draws it makes the screen larger
/// for a picture that does not fit, so the size is that of all of them together.
fn gif(picture: &[u8]) -> Option<(u32, u32)> {
    let colours = |flags: u8| match flags & 0x80 {
        0 => 0,
        _ => 6 << (flags & 7),
    };
    let (mut width, mut height) = (small(picture, 6)?, small(picture, 8)?);
    let mut at = 13 + colours(*picture.get(10)?);
    let mut has_picture = false;
    loop {
        match picture.get(at..) {
            // The one that says how long a picture stays has four bytes. Not everybody reads another length alike.
            Some([b'!', 0xf9, length, ..]) if *length != 4 => return None,
            Some([b'!', _, ..]) => at += 2,
            Some([b',', place @ ..]) if place.len() >= 9 => {
                width = width.max(small(place, 0)? + small(place, 4)?);
                height = height.max(small(place, 2)? + small(place, 6)?);
                has_picture = true;
                at += 11 + colours(place[8]);
            }
            _ => return has_picture.then_some((width, height)),
        }
        // What follows is in pieces that each say their length, up to an empty one.
        while let Some(&length) = picture.get(at) {
            at += 1 + usize::from(length);
            if length == 0 {
                break;
            }
        }
    }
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

/// A JPEG is a row of parts with their lengths, and one of the first has the size of the picture. One that says that
/// it holds several pictures is refused, because only the size of the first is looked at.
fn jpeg(picture: &[u8]) -> Option<(u32, u32)> {
    if picture.windows(4).any(|four| four == b"MPF\0") {
        return None;
    }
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
            // Any number of these may stand before the kind.
            0xff => at += 1,
            // Parts without a length, and the picture itself, before anything has said how large it is.
            0x00 | 0x01 | 0xd0..=0xda => return None,
            _ => match two(at + 2)? {
                0 | 1 => return None,
                length => at += 2 + usize::from(length),
            },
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

    /// A GIF with a screen of 96 by 48, a table of two colours, and then this.
    fn gif(rest: &[u8]) -> Vec<u8> {
        [b"GIF89a\x60\0\x30\0\x80\0\0rgbRGB", rest].concat()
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
            ("gif", gif(b"!\xf9\x04\0\0\0\0\0,\0\0\0\0\x60\0\x30\0\0")),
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
    fn a_size_that_is_hidden_is_found() {
        // A picture that is larger than its screen, at once and behind another one with colours of its own.
        let large = b",\x01\0\0\0\0\x10\0\x20\0";
        assert_eq!(look(&gif(large)), Some(("gif", 0x1001, 0x2000)));
        let first = b",\0\0\0\0\x01\0\x01\0\x80rgbRGB\x02\x01,\0";
        let behind = gif(&[&first[..], large].concat());
        assert_eq!(look(&behind), Some(("gif", 0x1001, 0x2000)));
        // Its end, and what is none of its parts.
        for end in [";", "?"] {
            let ended = gif(&[&first[..], end.as_bytes(), large].concat());
            assert_eq!(look(&ended), Some(("gif", 96, 48)));
        }

        let size = b"\xc0\0\x0b\x08\x10\0\x20\0";
        let filled = [b"\xff\xd8\xff\xff\xff\xff", &size[..]].concat();
        assert_eq!(look(&filled), Some(("jpeg", 0x2000, 0x1000)));
    }

    #[test]
    fn what_can_be_read_in_two_ways_is_no_picture() {
        let small = b"\xff\xc0\0\x0b\x08\0\x30\0\x60";
        assert!(address_of(&[b"\xff\xd8", &small[..]].concat()).is_some());
        for before in [
            &b"\xff\0\0\x04ab"[..],
            b"\xff\x01\0\x04ab",
            b"\xff\xd0\0\x04ab",
            b"\xff\xd9\0\x04ab",
            b"\xff\xe0\0\x01a",
            b"\xff\xe2\0\x06MPF\0",
            b"ab",
        ] {
            let jpeg = [b"\xff\xd8", before, small].concat();
            assert_eq!(address_of(&jpeg), None, "{before:?}");
        }
        assert_eq!(address_of(&gif(b"!\xf9\0,\0\0\0\0\x01\0\x01\0\0")), None);
        assert_eq!(address_of(&gif(b";")), None);
        let mut png = png(1, 1);
        png[15] = b'X';
        assert_eq!(address_of(&png), None);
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
