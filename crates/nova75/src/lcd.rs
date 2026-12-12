//! The 240×135 screen.
//!
//! Sequence: `04 18` → `04 72` (byte 2 = slot, bytes 8–9 = page count `u16` LE) → 4096-byte pages
//! as **interrupt OUT** on interface 2, each answered by a 64-byte ACK → `04 02`.
//! Sending pages as `SET_REPORT` control transfers crashes the firmware.
//!
//! Buffer: 256-byte header (byte 0 = frame count, bytes 1.. = per-frame delay in 20 ms units, the
//! rest `FF`), then 240×135 RGB565 little-endian frames, padded with `FF` to whole pages.

use std::fmt;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use image::codecs::gif::GifDecoder;
use image::imageops::{self, FilterType};
use image::{AnimationDecoder, DynamicImage, ImageFormat, ImageReader, RgbImage};

use crate::device::Device;
use crate::packet::{command, op};
use crate::transport::Transport;
use crate::{Error, Result};

/// Screen width in pixels.
pub const WIDTH: u32 = 240;
/// Screen height in pixels.
pub const HEIGHT: u32 = 135;
/// Most frames the official driver uploads (`gif_maxframes`). The firmware doesn't check, and
/// larger uploads overwrote the menu graphics on the related F108 Pro.
pub const MAX_FRAMES: usize = 107;
/// Bytes per LCD page.
pub const PAGE_SIZE: usize = 4096;
const HEADER_LEN: usize = 256;
const DEFAULT_DELAY_MS: u32 = 100;
const ACK_TIMEOUT: Duration = Duration::from_millis(300);

/// How to fit an image to the 240×135 screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Fit {
    /// Scale and crop to fill the screen.
    #[default]
    Fill,
    /// Scale to fit inside the screen, with black bars.
    Pad,
}

impl FromStr for Fit {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.to_ascii_lowercase().as_str() {
            "fill" => Ok(Self::Fill),
            "pad" => Ok(Self::Pad),
            _ => Err(Error::invalid(format!("fit must be fill or pad, got {s:?}"))),
        }
    }
}

impl fmt::Display for Fit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Fill => "fill",
            Self::Pad => "pad",
        })
    }
}

/// Frames ready for the screen: resized to 240×135, at most [`MAX_FRAMES`].
#[derive(Clone, Debug, PartialEq)]
pub struct Frames {
    frames: Vec<(RgbImage, u32)>,
    truncated: bool,
}

impl Frames {
    /// Load a PNG, JPEG or GIF (GIFs keep their frames and timing).
    ///
    /// # Errors
    /// The file can't be read or decoded.
    pub fn open(path: impl AsRef<Path>, fit: Fit) -> Result<Self> {
        let path = path.as_ref();
        let reader = ImageReader::open(path)?.with_guessed_format()?;
        if reader.format() == Some(ImageFormat::Gif) {
            let decoder = GifDecoder::new(BufReader::new(File::open(path)?))?;
            let mut frames = Vec::new();
            for frame in decoder.into_frames().take(MAX_FRAMES + 1) {
                let frame = frame?;
                let (num, den) = frame.delay().numer_denom_ms();
                let ms = if num == 0 { DEFAULT_DELAY_MS } else { num / den.max(1) };
                frames.push((DynamicImage::ImageRgba8(frame.into_buffer()), ms));
            }
            Ok(Self::from_images(frames, fit))
        } else {
            Ok(Self::from_image(&reader.decode()?, fit))
        }
    }

    /// A single still image.
    #[must_use]
    pub fn from_image(image: &DynamicImage, fit: Fit) -> Self {
        Self { frames: vec![(fit_image(image, fit), DEFAULT_DELAY_MS)], truncated: false }
    }

    /// Animation frames with per-frame delays in milliseconds; extra frames are dropped.
    #[must_use]
    pub fn from_images(images: impl IntoIterator<Item = (DynamicImage, u32)>, fit: Fit) -> Self {
        let mut frames: Vec<_> = images.into_iter().map(|(img, ms)| (fit_image(&img, fit), ms)).collect();
        let truncated = frames.len() > MAX_FRAMES;
        frames.truncate(MAX_FRAMES);
        Self { frames, truncated }
    }

    /// Number of frames.
    #[must_use]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Whether there are no frames.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Whether frames beyond [`MAX_FRAMES`] were dropped.
    #[must_use]
    pub const fn truncated(&self) -> bool {
        self.truncated
    }

    /// The resized frames and their delays.
    pub fn iter(&self) -> impl Iterator<Item = (&RgbImage, u32)> {
        self.frames.iter().map(|(img, ms)| (img, *ms))
    }

    /// The upload buffer (a whole number of pages).
    ///
    /// # Errors
    /// No frames.
    pub fn to_buffer(&self) -> Result<Vec<u8>> {
        if self.frames.is_empty() {
            return Err(Error::invalid("no frames to upload"));
        }
        let pixels = (WIDTH * HEIGHT) as usize;
        let mut buf = vec![0xFF; HEADER_LEN];
        buf.reserve(self.frames.len() * pixels * 2);
        buf[0] = u8::try_from(self.frames.len()).map_err(|_| Error::invalid("too many frames"))?;
        for (i, (_, ms)) in self.frames.iter().enumerate() {
            buf[1 + i] = u8::try_from((ms / 20).clamp(1, 255)).unwrap_or(u8::MAX);
        }
        for (img, _) in &self.frames {
            for px in img.pixels() {
                let [r, g, b] = px.0;
                let v = (u16::from(r >> 3) << 11) | (u16::from(g >> 2) << 5) | u16::from(b >> 3);
                buf.extend_from_slice(&v.to_le_bytes());
            }
        }
        buf.resize(buf.len().div_ceil(PAGE_SIZE) * PAGE_SIZE, 0xFF);
        Ok(buf)
    }
}

fn fit_image(img: &DynamicImage, fit: Fit) -> RgbImage {
    match fit {
        Fit::Fill => img.resize_to_fill(WIDTH, HEIGHT, FilterType::Lanczos3).to_rgb8(),
        Fit::Pad => {
            let scaled = img.resize(WIDTH, HEIGHT, FilterType::Lanczos3).to_rgb8();
            let mut canvas = RgbImage::new(WIDTH, HEIGHT);
            let x = (WIDTH - scaled.width()) / 2;
            let y = (HEIGHT - scaled.height()) / 2;
            imageops::overlay(&mut canvas, &scaled, x.into(), y.into());
            canvas
        }
    }
}

/// Result of an upload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UploadReport {
    /// Pages sent.
    pub pages: u16,
    /// Pages the keyboard didn't acknowledge within 300 ms (normally 0).
    pub unacknowledged: u16,
}

pub(crate) fn send<T: Transport>(
    dev: &mut Device<T>,
    buffer: &[u8],
    slot: u8,
    mut progress: impl FnMut(u16, u16),
) -> Result<UploadReport> {
    let pages = u16::try_from(buffer.len() / PAGE_SIZE).map_err(|_| Error::invalid("image too large"))?;
    let mut header = command(op::LCD, slot, 0);
    header[8..10].copy_from_slice(&pages.to_le_bytes());
    dev.begin()?;
    dev.command(&header)?;
    let mut unacknowledged = 0;
    for (page, sent) in buffer.as_chunks::<PAGE_SIZE>().0.iter().zip(1..) {
        dev.transport_mut().write_lcd(page)?;
        if !dev.transport_mut().read_lcd_ack(ACK_TIMEOUT)? {
            unacknowledged += 1;
        }
        progress(sent, pages);
    }
    dev.apply()?;
    Ok(UploadReport { pages, unacknowledged })
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;

    #[test]
    fn single_red_frame() {
        let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(480, 270, Rgb([255, 0, 0])));
        let buf = Frames::from_image(&img, Fit::Fill).to_buffer().unwrap();
        assert_eq!(buf.len(), 16 * PAGE_SIZE);
        assert_eq!(&buf[..2], &[1, 5]);
        assert!(buf[2..HEADER_LEN].iter().all(|&b| b == 0xFF));
        assert_eq!(&buf[HEADER_LEN..HEADER_LEN + 2], &[0x00, 0xF8]);
    }

    #[test]
    fn pad_letterboxes() {
        let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(100, 100, Rgb([255, 255, 255])));
        let frames = Frames::from_image(&img, Fit::Pad);
        let (frame, _) = frames.iter().next().unwrap();
        assert_eq!(frame.dimensions(), (WIDTH, HEIGHT));
        assert_eq!(frame.get_pixel(0, 0).0, [0, 0, 0]);
        assert_eq!(frame.get_pixel(WIDTH / 2, HEIGHT / 2).0, [255, 255, 255]);
    }

    #[test]
    fn caps_frames() {
        let img = DynamicImage::new_rgb8(8, 8);
        let frames = Frames::from_images((0..200).map(|_| (img.clone(), 40)), Fit::Fill);
        assert_eq!(frames.len(), MAX_FRAMES);
        assert!(frames.truncated());
        assert_eq!(frames.to_buffer().unwrap()[1], 2);
    }
}
