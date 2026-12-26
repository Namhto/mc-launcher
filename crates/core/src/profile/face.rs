//! The front of the head, from the picture of a skin.
//!
//! The UI gets the colours and not the picture, so the page may still load pictures from the launcher
//! only.

use std::io::Cursor;

use png::{Decoder, Limits, Transformations};

/// The side of the face, in pixels of the skin.
const SIDE: usize = 8;
/// The width of every skin.
const WIDTH: usize = 64;
/// Where the face is, and the part of the hat that lies over it.
const FACE: (usize, usize) = (8, 8);
const HAT: (usize, usize) = (40, 8);
/// How much memory the reader may take. A skin needs 16 KB.
const LARGEST: usize = 1024 * 1024;

type Colour = [u8; 4];

/// The colours of the face with the hat over it, row by row. An error says what is wrong with the
/// picture.
pub(super) fn of(picture: &[u8]) -> Result<Vec<String>, String> {
    let skin = Skin::read(picture)?;
    let hat_counts = skin.hat_counts();
    let mut colours = Vec::with_capacity(SIDE * SIDE);
    for y in 0..SIDE {
        for x in 0..SIDE {
            // The head itself has no holes, whatever the picture says.
            let [red, green, blue, _] = skin.at(FACE.0 + x, FACE.1 + y);
            let hat = skin.at(HAT.0 + x, HAT.1 + y);
            let cover = if hat_counts { u32::from(hat[3]) } else { 0 };
            let mix = |over: u8, under: u8| {
                (u32::from(over) * cover + u32::from(under) * (255 - cover)) / 255
            };
            colours.push(format!(
                "#{:02x}{:02x}{:02x}",
                mix(hat[0], red),
                mix(hat[1], green),
                mix(hat[2], blue)
            ));
        }
    }
    Ok(colours)
}

struct Skin {
    pixels: Vec<u8>,
    /// Bytes per pixel: grey or three colours, each with or without the alpha.
    channels: usize,
    height: usize,
}

impl Skin {
    fn read(picture: &[u8]) -> Result<Self, String> {
        let mut decoder = Decoder::new_with_limits(Cursor::new(picture), Limits { bytes: LARGEST });
        decoder.set_transformations(Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
        let (width, height) = reader.info().size();
        // Before 2014 a skin was half as high.
        if width as usize != WIDTH || !matches!(height, 32 | 64) {
            return Err(format!("{width} by {height} pixels"));
        }
        let size = reader.output_buffer_size().ok_or("it is too large")?;
        let mut pixels = vec![0; size];
        let frame = reader
            .next_frame(&mut pixels)
            .map_err(|error| error.to_string())?;
        Ok(Self {
            pixels,
            channels: frame.color_type.samples(),
            height: height as usize,
        })
    }

    fn at(&self, x: usize, y: usize) -> Colour {
        let from = (y * WIDTH + x) * self.channels;
        match self.pixels[from..from + self.channels] {
            [grey] => [grey, grey, grey, 255],
            [grey, alpha] => [grey, grey, grey, alpha],
            [red, green, blue] => [red, green, blue, 255],
            [red, green, blue, alpha] => [red, green, blue, alpha],
            _ => unreachable!("a pixel has one to four parts"),
        }
    }

    /// Many old skins have no hat and a plain colour in its place. The game takes the hat of an old skin
    /// only when something in that half of the picture can be seen through, and so does this.
    fn hat_counts(&self) -> bool {
        self.height == 64
            || (0..self.height).any(|y| (WIDTH / 2..WIDTH).any(|x| self.at(x, y)[3] < 128))
    }
}

#[cfg(test)]
mod tests {
    use png::{BitDepth, ColorType, Encoder};

    use super::*;

    const SKIN: Colour = [0xc9, 0x9a, 0x72, 255];
    const RED: Colour = [255, 0, 0, 255];
    const NOTHING: Colour = [0, 0, 0, 0];

    fn picture(width: u32, height: u32, kind: ColorType, pixels: &[u8]) -> Vec<u8> {
        let mut file = Vec::new();
        let mut encoder = Encoder::new(&mut file, width, height);
        encoder.set_color(kind);
        encoder.set_depth(BitDepth::Eight);
        if kind == ColorType::Indexed {
            encoder.set_palette([0xc9, 0x9a, 0x72, 255, 0, 0].as_slice());
            encoder.set_trns([255, 0].as_slice());
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
        file
    }

    /// A skin whose pixels are what this says for each place.
    fn skin(height: u32, colour: impl Fn(usize, usize) -> Colour) -> Vec<u8> {
        let pixels: Vec<u8> = (0..height as usize)
            .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
            .flat_map(|(x, y)| colour(x, y))
            .collect();
        picture(WIDTH as u32, height, ColorType::Rgba, &pixels)
    }

    #[test]
    fn the_face_is_read_row_by_row_and_nothing_beside_it() {
        let picture = skin(64, |x, y| match (x, y) {
            (8..16, 8..16) => [x as u8, y as u8, 0, 255],
            (32.., _) => NOTHING,
            _ => RED,
        });

        let face = of(&picture).unwrap();

        assert_eq!(face.len(), 64);
        assert_eq!(face[0], "#080800");
        assert_eq!(face[1], "#090800");
        assert_eq!(face[8], "#080900");
        assert_eq!(face[63], "#0f0f00");
    }

    #[test]
    fn the_hat_lies_over_the_face_as_far_as_it_can_be_seen() {
        let picture = skin(64, |x, y| match (x, y) {
            (40, 8) => RED,
            (41, 8) => [255, 0, 0, 51],
            (32.., _) => NOTHING,
            // The head has no holes.
            _ => [100, 100, 100, 0],
        });

        let face = of(&picture).unwrap();

        assert_eq!(face[..3], ["#ff0000", "#835050", "#646464"]);
    }

    #[test]
    fn the_hat_of_an_old_skin_counts_only_when_it_can_be_seen_through_somewhere() {
        let plain = |x: usize, _: usize| if x < 32 { SKIN } else { RED };

        assert_eq!(of(&skin(32, plain)).unwrap()[0], "#c99a72");
        assert_eq!(of(&skin(64, plain)).unwrap()[0], "#ff0000");
        let with_a_hole = skin(32, |x, y| {
            if (x, y) == (63, 31) {
                NOTHING
            } else {
                plain(x, y)
            }
        });
        assert_eq!(of(&with_a_hole).unwrap()[0], "#ff0000");
    }

    #[test]
    fn a_picture_with_other_kinds_of_colours_is_read_as_well() {
        let all = 64 * 64;
        for (kind, pixels, colour) in [
            (ColorType::Rgb, [1, 2, 3].repeat(all), "#010203"),
            (ColorType::Grayscale, vec![7; all], "#070707"),
            (ColorType::GrayscaleAlpha, [7, 0].repeat(all), "#070707"),
            // The first colour of the palette is the skin.
            (ColorType::Indexed, vec![0; all], "#c99a72"),
        ] {
            let face = of(&picture(64, 64, kind, &pixels)).unwrap();
            assert_eq!(face, vec![colour; 64], "{kind:?}");
        }
    }

    #[test]
    fn what_is_no_skin_is_refused() {
        let whole = skin(64, |_, _| SKIN);
        for (wrong, reason) in [
            (picture(1, 1, ColorType::Grayscale, &[0]), "1 by 1"),
            (
                picture(64, 65, ColorType::Grayscale, &[0; 64 * 65]),
                "64 by 65",
            ),
            (b"<html>".to_vec(), "signature"),
            (Vec::new(), ""),
            (whole[..whole.len() / 2].to_vec(), ""),
        ] {
            let refused = of(&wrong).unwrap_err();
            assert!(refused.to_lowercase().contains(reason), "{refused}");
        }
    }
}
