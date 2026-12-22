//! A capture made small enough to send: scaled down and packed as a JPEG.

use base64::Engine;

use super::CaptureError;

/// The longest side sent, in pixels. The game's smallest text is still
/// readable on a screen of 2560, and most models scale larger pictures down
/// themselves.
const LONGEST: usize = 2048;
const QUALITY: u8 = 82;

/// The pixels of a capture, four bytes each.
pub struct Pixels<'a> {
    pub bytes: &'a [u8],
    pub width: usize,
    pub height: usize,
    pub bytes_per_row: usize,
    /// Where red, green and blue are in a pixel's four bytes.
    pub rgb: [usize; 3],
}

/// The capture as a JPEG in base64, as the AI services take it.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
pub fn pack(pixels: &Pixels<'_>) -> Result<String, CaptureError> {
    let (rgb, width, height) = shrink(pixels, LONGEST);
    let mut jpeg = Vec::with_capacity(width * height / 4);
    jpeg_encoder::Encoder::new(&mut jpeg, QUALITY)
        .encode(&rgb, width as u16, height as u16, jpeg_encoder::ColorType::Rgb)
        .map_err(|e| CaptureError::Failed(format!("截图没存成：{e}")))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(jpeg))
}

/// One pixel of a side made shorter: which ones it is made of, and how much
/// of each (of 256).
struct Share {
    first: usize,
    weights: Vec<u32>,
}

fn shares(from: usize, to: usize) -> Vec<Share> {
    (0..to)
        .map(|i| {
            // In units of 1/to of a source pixel, to stay exact.
            let (start, end) = (i * from, (i + 1) * from);
            let first = start / to;
            let last = end.div_ceil(to).min(from);
            let mut weights: Vec<u32> = (first..last)
                .map(|p| ((((p + 1) * to).min(end) - (p * to).max(start)) * 256 / from) as u32)
                .collect();
            // What rounding lost goes to the first, so that white stays white.
            weights[0] += 256 - weights.iter().sum::<u32>();
            Share { first, weights }
        })
        .collect()
}

/// As RGB, with neither side longer than `longest`. Every pixel counts for
/// as much of it as falls on the new one, so that thin letters stay whole.
fn shrink(from: &Pixels<'_>, longest: usize) -> (Vec<u8>, usize, usize) {
    let side = from.width.max(from.height);
    let scaled = |v: usize| if side > longest { (v * longest / side).max(1) } else { v };
    let (width, height) = (scaled(from.width), scaled(from.height));
    let (across, down) = (shares(from.width, width), shares(from.height, height));
    let mut rgb = Vec::with_capacity(width * height * 3);
    let mut sums = vec![0u32; width * 3];
    for row in &down {
        sums.fill(0);
        for (y, down) in (row.first..).zip(&row.weights) {
            let line = &from.bytes[y * from.bytes_per_row..][..from.width * 4];
            for (sum, share) in sums.chunks_exact_mut(3).zip(&across) {
                for (pixel, across) in line[share.first * 4..].chunks_exact(4).zip(&share.weights) {
                    for (sum, at) in sum.iter_mut().zip(from.rgb) {
                        *sum += pixel[at] as u32 * across * down;
                    }
                }
            }
        }
        rgb.extend(sums.iter().map(|sum| ((sum + (1 << 15)) >> 16) as u8));
    }
    (rgb, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(bytes: &[u8], width: usize, height: usize) -> Pixels<'_> {
        Pixels { bytes, width, height, bytes_per_row: width * 4, rgb: [2, 1, 0] }
    }

    #[test]
    fn a_small_capture_keeps_its_pixels() {
        // BGRA: a red, a green and a blue one.
        let bytes = [0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255];
        let (rgb, width, height) = shrink(&pixels(&bytes, 3, 1), 100);
        assert_eq!((width, height), (3, 1));
        assert_eq!(rgb, [255, 0, 0, 0, 255, 0, 0, 0, 255]);
    }

    #[test]
    fn a_large_one_is_averaged() {
        // Three gray columns into two: the middle one is shared.
        let bytes: Vec<u8> = [0u8, 90, 240].iter().flat_map(|v| [*v, *v, *v, 255]).collect();
        let two_rows = [bytes.clone(), bytes].concat();
        let (rgb, width, height) = shrink(&pixels(&two_rows, 3, 2), 2);
        assert_eq!((width, height), (2, 1));
        assert!(rgb[0].abs_diff(30) <= 1 && rgb[3].abs_diff(190) <= 1, "{rgb:?}");
        // White stays white, whatever the sizes.
        for (from, to) in [(2560, 2048), (3840, 2048), (3440, 2048), (7, 3)] {
            let white = vec![255u8; from * 4];
            assert!(shrink(&pixels(&white, from, 1), to).0.iter().all(|v| *v == 255));
        }
    }

    #[test]
    fn packs_a_jpeg() {
        let bytes = vec![128u8; 2560 * 1440 * 4];
        let packed = pack(&pixels(&bytes, 2560, 1440)).unwrap();
        let jpeg = base64::engine::general_purpose::STANDARD.decode(packed).unwrap();
        assert_eq!(jpeg[..2], [0xff, 0xd8]);
        // Its size is in the frame header.
        let at = jpeg.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
        assert_eq!(jpeg[at + 5..at + 9], [(1152 >> 8) as u8, 1152u32 as u8, (2048 >> 8) as u8, 2048u32 as u8]);
    }
}
