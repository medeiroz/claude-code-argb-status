//! Writes `assets/app.ico`, the icon of the .exe and of the installer, from the drawing in `icon.rs`.
//! After changing the drawing, regenerate the file with `cargo test write_app_icon -- --ignored`.

/// The sizes Windows picks from, in pixels.
pub const SIZES: [u32; 7] = [16, 20, 24, 32, 48, 64, 256];

/// Bytes of the bitmap header that precedes each image.
const HEADER: u32 = 40;

/// An `.ico` file holding square RGBA images, each as a 32-bit bitmap.
pub fn encode(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut file = vec![0, 0, 1, 0];
    file.extend((images.len() as u16).to_le_bytes());
    let mut start = 6 + 16 * images.len() as u32;
    let mut bitmaps = Vec::new();
    for (size, rgba) in images {
        // One bit per pixel, each row padded to four bytes. All zero: the alpha channel does the masking.
        let mask = size.div_ceil(32) * 4 * size;
        let length = HEADER + size * size * 4 + mask;
        let side = if *size >= 256 { 0 } else { *size as u8 };
        file.extend([side, side, 0, 0, 1, 0, 32, 0]);
        file.extend(length.to_le_bytes());
        file.extend(start.to_le_bytes());
        start += length;

        // The height counts the pixels and the mask.
        for field in [HEADER, *size, size * 2] {
            bitmaps.extend(field.to_le_bytes());
        }
        bitmaps.extend([1, 0, 32, 0]); // one plane, 32 bits per pixel
        bitmaps.extend([0; 24]); // uncompressed; the rest is optional
        for row in rgba.chunks(*size as usize * 4).rev() {
            for pixel in row.chunks(4) {
                bitmaps.extend([pixel[2], pixel[1], pixel[0], pixel[3]]);
            }
        }
        bitmaps.resize(bitmaps.len() + mask as usize, 0);
    }
    file.extend(bitmaps);
    file
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icon;

    const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/app.ico");

    fn drawn() -> Vec<u8> {
        encode(&SIZES.map(|size| (size, icon::rgba(size))))
    }

    #[test]
    fn writes_an_icon_directory() {
        let small: Vec<u8> = (1..=16).collect(); // 2×2 pixels
        let file = encode(&[(2, small), (256, vec![0; 256 * 256 * 4])]);
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());

        assert_eq!(file[..6], [0, 0, 1, 0, 2, 0]);
        assert_eq!(file[6..14], [2, 2, 0, 0, 1, 0, 32, 0]);
        assert_eq!(file[22..24], [0, 0], "256 is written as 0");
        let (length, start) = (number(14), number(18));
        // header, pixels, two rows of one-bit mask padded to four bytes
        assert_eq!((start, length), (6 + 16 * 2, 40 + 16 + 8));
        assert_eq!(number(34), start + length);
        assert_eq!(file.len() as u32, start + length + number(30));
        let image = start as usize;
        assert_eq!((number(image), number(image + 4), number(image + 8)), (40, 2, 4));
        // bottom row first, blue channel first
        assert_eq!(file[image + 40..image + 48], [11, 10, 9, 12, 15, 14, 13, 16]);
    }

    #[test]
    fn the_committed_icon_matches_the_drawing() {
        let (committed, drawn) = (std::fs::read(PATH).expect(PATH), drawn());
        assert_eq!(committed.len(), drawn.len());
        // Rounding of the smoothed edges may differ a little between toolchains and machines.
        assert!(committed.iter().zip(&drawn).all(|(a, b)| a.abs_diff(*b) <= 2));
    }

    #[test]
    #[ignore = "rewrites assets/app.ico"]
    fn write_app_icon() {
        std::fs::create_dir_all(std::path::Path::new(PATH).parent().unwrap()).unwrap();
        std::fs::write(PATH, drawn()).unwrap();
    }
}
