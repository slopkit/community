//! Checking and re-encoding an uploaded image.
//!
//! The type comes from the file's first bytes, never from its name or the
//! browser's MIME type. Every image is decoded and written out again, so
//! EXIF (camera, GPS), XMP, ICC profiles, text chunks and anything appended
//! after the image are gone. A JPEG's EXIF orientation is applied first, so
//! a phone photo still stands the right way up.
//!
//! - **Size:** at most [`MAX_SIDE`] px on the longer side (scaled down,
//!   aspect kept); animated GIFs at most [`MAX_SIDE_ANIMATED`].
//! - **Formats:** PNG stays PNG, JPEG stays JPEG (quality 85), WebP stays
//!   WebP (lossless, the only WebP encoder there is), GIF stays GIF.
//! - **Animation:** a GIF keeps every frame and its timing while it has at
//!   most [`MAX_FRAMES`] frames and [`MAX_ANIMATION_BYTES`] of decoded pixels;
//!   past that, or for an animated PNG or WebP, only the first frame is kept.

use std::io::Cursor;

use image::{
    AnimationDecoder, DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, Limits,
    RgbaImage,
    codecs::{
        gif::{GifDecoder, GifEncoder, Repeat},
        jpeg::JpegEncoder,
        png::PngEncoder,
        webp::WebPEncoder,
    },
    imageops::FilterType,
};

/// The largest file accepted, in bytes.
pub const MAX_BYTES: usize = 5 * 1024 * 1024;
/// The longest side of a stored still image, in px.
pub const MAX_SIDE: u32 = 2560;
/// The longest side of a stored animated GIF, in px.
pub const MAX_SIDE_ANIMATED: u32 = 1280;
/// The most frames an animated GIF keeps.
pub const MAX_FRAMES: usize = 300;
/// The most decoded RGBA bytes across an animation's frames.
pub const MAX_ANIMATION_BYTES: u64 = 256 * 1024 * 1024;
/// Neither side of the decoded image may be longer than this.
const MAX_DECODED_SIDE: u32 = 12_000;
/// What a decoder may allocate for one image.
const MAX_DECODED_BYTES: u64 = 192 * 1024 * 1024;

/// One of the four kinds of image the hub stores.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Png,
    Jpeg,
    Webp,
    Gif,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Png, Self::Jpeg, Self::Webp, Self::Gif];

    /// The kind `bytes` start like, whatever the file is called.
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Self::Jpeg)
        } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            Some(Self::Gif)
        } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            Some(Self::Webp)
        } else {
            None
        }
    }

    pub const fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Gif => "image/gif",
        }
    }

    /// The file extension in the Upload's URL.
    pub const fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Gif => "gif",
        }
    }

    pub fn from_ext(ext: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.ext() == ext)
    }

    pub fn from_mime(mime: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.mime() == mime)
    }

    const fn format(self) -> ImageFormat {
        match self {
            Self::Png => ImageFormat::Png,
            Self::Jpeg => ImageFormat::Jpeg,
            Self::Webp => ImageFormat::WebP,
            Self::Gif => ImageFormat::Gif,
        }
    }
}

/// A re-encoded image, ready to store.
#[derive(Clone, Debug)]
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub kind: Kind,
    pub width: u32,
    pub height: u32,
    /// Whether it kept more than one frame.
    pub animated: bool,
}

/// Why an image was refused. `Display` is the message the Member sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    TooLarge,
    NotAnImage,
    Unreadable,
    TooManyPixels,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "Images can be up to 5 MB.",
            Self::NotAnImage => "Only PNG, JPEG, WebP and GIF images can be uploaded.",
            Self::Unreadable => "This image could not be read. Is the file damaged?",
            Self::TooManyPixels => "This image has too many pixels. Scale it down and try again.",
        })
    }
}

impl std::error::Error for Refused {}

/// Checks `input` and writes it out again without its metadata. CPU-heavy:
/// call it from a blocking task.
pub fn encode(input: &[u8]) -> Result<Encoded, Refused> {
    if input.len() > MAX_BYTES {
        return Err(Refused::TooLarge);
    }
    let kind = Kind::sniff(input).ok_or(Refused::NotAnImage)?;
    if kind == Kind::Gif
        && let Some(encoded) = animated_gif(input)?
    {
        return Ok(encoded);
    }
    let mut image = decode_still(input, kind)?;
    if image.width().max(image.height()) > MAX_SIDE {
        image = image.resize(MAX_SIDE, MAX_SIDE, FilterType::Lanczos3);
    }
    let bytes = write_still(&image, kind).map_err(|_| Refused::Unreadable)?;
    Ok(Encoded {
        bytes,
        kind,
        width: image.width(),
        height: image.height(),
        animated: false,
    })
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DECODED_SIDE);
    limits.max_image_height = Some(MAX_DECODED_SIDE);
    limits.max_alloc = Some(MAX_DECODED_BYTES);
    limits
}

fn refusal(error: &image::ImageError) -> Refused {
    match error {
        image::ImageError::Limits(_) => Refused::TooManyPixels,
        _ => Refused::Unreadable,
    }
}

/// The first (or only) frame, turned the way its EXIF orientation says.
fn decode_still(input: &[u8], kind: Kind) -> Result<DynamicImage, Refused> {
    let mut reader = ImageReader::with_format(Cursor::new(input), kind.format());
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(|e| refusal(&e))?;
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| refusal(&e))?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    Ok(image)
}

fn write_still(image: &DynamicImage, kind: Kind) -> image::ImageResult<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    match kind {
        Kind::Png => image.write_with_encoder(PngEncoder::new(&mut out))?,
        Kind::Jpeg => {
            DynamicImage::ImageRgb8(image.to_rgb8())
                .write_with_encoder(JpegEncoder::new_with_quality(&mut out, 85))?;
        }
        Kind::Webp => {
            let image = if image.has_alpha() {
                DynamicImage::ImageRgba8(image.to_rgba8())
            } else {
                DynamicImage::ImageRgb8(image.to_rgb8())
            };
            image.write_with_encoder(WebPEncoder::new_lossless(&mut out))?;
        }
        Kind::Gif => {
            let rgba = image.to_rgba8();
            let mut encoder = GifEncoder::new_with_speed(&mut out, 10);
            encoder.encode(
                rgba.as_raw(),
                rgba.width(),
                rgba.height(),
                image::ExtendedColorType::Rgba8,
            )?;
        }
    }
    Ok(out.into_inner())
}

/// Every frame of an animated GIF, re-encoded, or `None` when it has one
/// frame or is too long to keep animated (the caller keeps the first frame).
fn animated_gif(input: &[u8]) -> Result<Option<Encoded>, Refused> {
    let mut decoder = GifDecoder::new(Cursor::new(input)).map_err(|e| refusal(&e))?;
    decoder.set_limits(limits()).map_err(|e| refusal(&e))?;
    let (width, height) = decoder.dimensions();
    let frame_bytes = u64::from(width) * u64::from(height) * 4;
    let mut frames = Vec::new();
    for frame in decoder.into_frames() {
        let frame = frame.map_err(|e| refusal(&e))?;
        frames.push(frame);
        let too_long =
            frames.len() > MAX_FRAMES || frame_bytes * frames.len() as u64 > MAX_ANIMATION_BYTES;
        if too_long {
            return Ok(None);
        }
    }
    if frames.len() < 2 {
        return Ok(None);
    }
    let (out_w, out_h) = fit(width, height, MAX_SIDE_ANIMATED);
    let mut out = Cursor::new(Vec::new());
    {
        let mut encoder = GifEncoder::new_with_speed(&mut out, 10);
        encoder
            .set_repeat(Repeat::Infinite)
            .map_err(|_| Refused::Unreadable)?;
        for frame in frames {
            let delay = frame.delay();
            let buffer: RgbaImage = if (out_w, out_h) == (width, height) {
                frame.into_buffer()
            } else {
                image::imageops::resize(&frame.into_buffer(), out_w, out_h, FilterType::Triangle)
            };
            encoder
                .encode_frame(Frame::from_parts(buffer, 0, 0, delay))
                .map_err(|_| Refused::Unreadable)?;
        }
    }
    Ok(Some(Encoded {
        bytes: out.into_inner(),
        kind: Kind::Gif,
        width: out_w,
        height: out_h,
        animated: true,
    }))
}

/// `(width, height)` scaled down so neither side is over `max`.
fn fit(width: u32, height: u32, max: u32) -> (u32, u32) {
    let long = width.max(height);
    if long <= max {
        return (width, height);
    }
    let scale = |side: u32| {
        u32::try_from((u64::from(side) * u64::from(max) / u64::from(long)).max(1)).unwrap_or(1)
    };
    (scale(width), scale(height))
}

#[cfg(test)]
#[allow(clippy::cast_possible_truncation)]
pub(crate) mod tests {
    use image::{Delay, ImageEncoder, Rgb, RgbImage, Rgba};

    use super::*;

    /// A `w`×`h` picture with a gradient, so encoders have something to do.
    pub(crate) fn picture(w: u32, h: u32) -> RgbImage {
        RgbImage::from_fn(w, h, |x, y| {
            Rgb([(x * 255 / w.max(1)) as u8, (y * 255 / h.max(1)) as u8, 90])
        })
    }

    pub(crate) fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        PngEncoder::new(&mut out)
            .write_image(picture(w, h).as_raw(), w, h, image::ExtendedColorType::Rgb8)
            .unwrap();
        out
    }

    pub(crate) fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(&mut out, 90)
            .write_image(picture(w, h).as_raw(), w, h, image::ExtendedColorType::Rgb8)
            .unwrap();
        out
    }

    fn gif(frames: usize, w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = GifEncoder::new_with_speed(&mut out, 30);
            encoder.set_repeat(Repeat::Infinite).unwrap();
            for i in 0..frames {
                let buffer = RgbaImage::from_pixel(w, h, Rgba([(i * 40) as u8, 0, 200, 255]));
                encoder
                    .encode_frame(Frame::from_parts(
                        buffer,
                        0,
                        0,
                        Delay::from_numer_denom_ms(70, 1),
                    ))
                    .unwrap();
            }
        }
        out
    }

    /// The marker the metadata tests hide in EXIF, XMP and text chunks.
    const SECRET: &[u8] = b"GPS 52.2297N 21.0122E SecretCam";

    /// A JPEG with an APP1 EXIF segment: orientation 6 (turn 90° clockwise)
    /// and the secret as a trailing string.
    fn jpeg_with_exif(w: u32, h: u32) -> Vec<u8> {
        let plain = jpeg(w, h);
        let mut tiff = b"MM\x00\x2a\x00\x00\x00\x08".to_vec();
        tiff.extend_from_slice(&[0x00, 0x01]); // one entry
        tiff.extend_from_slice(&[
            0x01, 0x12, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01, 0x00, 0x06, 0x00, 0x00,
        ]);
        tiff.extend_from_slice(&[0, 0, 0, 0]); // no next IFD
        tiff.extend_from_slice(SECRET);
        let mut app1 = b"Exif\x00\x00".to_vec();
        app1.extend_from_slice(&tiff);
        let len = u16::try_from(app1.len() + 2).unwrap().to_be_bytes();
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1, len[0], len[1]];
        out.extend_from_slice(&app1);
        out.extend_from_slice(&plain[2..]); // after its SOI
        out
    }

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    /// A PNG with `eXIf` and `tEXt` chunks carrying the secret.
    fn png_with_metadata(w: u32, h: u32) -> Vec<u8> {
        let plain = png(w, h);
        let chunk = |kind: &[u8], data: &[u8]| {
            let mut c = u32::try_from(data.len()).unwrap().to_be_bytes().to_vec();
            let mut body = kind.to_vec();
            body.extend_from_slice(data);
            c.extend_from_slice(&body);
            c.extend_from_slice(&crc32(&body).to_be_bytes());
            c
        };
        // After the signature (8) and IHDR (25).
        let mut out = plain[..33].to_vec();
        let mut text = b"Comment\x00".to_vec();
        text.extend_from_slice(SECRET);
        out.extend(chunk(b"tEXt", &text));
        let mut exif = b"MM\x00\x2a\x00\x00\x00\x08\x00\x00\x00\x00\x00\x00".to_vec();
        exif.extend_from_slice(SECRET);
        out.extend(chunk(b"eXIf", &exif));
        out.extend_from_slice(&plain[33..]);
        out
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|w| w == needle)
    }

    #[test]
    fn the_type_comes_from_the_content() {
        assert_eq!(Kind::sniff(&png(2, 2)), Some(Kind::Png));
        assert_eq!(Kind::sniff(&jpeg(2, 2)), Some(Kind::Jpeg));
        assert_eq!(Kind::sniff(&gif(1, 2, 2)), Some(Kind::Gif));
        assert_eq!(
            Kind::sniff(b"RIFF\x00\x00\x00\x00WEBPVP8 "),
            Some(Kind::Webp)
        );
        assert_eq!(
            Kind::sniff(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
            None
        );
        assert_eq!(Kind::sniff(b"BM\x00\x00"), None, "BMP");
        assert_eq!(Kind::sniff(b""), None);
    }

    #[test]
    fn anything_else_is_refused_whatever_it_is_called() {
        assert_eq!(
            encode(b"<svg onload=alert(1)>").unwrap_err(),
            Refused::NotAnImage
        );
        assert_eq!(encode(b"%PDF-1.7").unwrap_err(), Refused::NotAnImage);
    }

    #[test]
    fn a_truncated_image_is_unreadable() {
        let png = png(64, 64);
        assert_eq!(encode(&png[..60]).unwrap_err(), Refused::Unreadable);
    }

    #[test]
    fn over_five_megabytes_is_refused() {
        let mut big = png(4, 4);
        big.resize(MAX_BYTES + 1, 0);
        assert_eq!(encode(&big).unwrap_err(), Refused::TooLarge);
        assert_eq!(Refused::TooLarge.to_string(), "Images can be up to 5 MB.");
    }

    #[test]
    fn exif_is_gone_from_a_jpeg_and_its_orientation_applied() {
        let input = jpeg_with_exif(40, 20);
        assert!(contains(&input, b"Exif") && contains(&input, SECRET));
        let out = encode(&input).unwrap();
        assert_eq!(out.kind, Kind::Jpeg);
        assert!(!contains(&out.bytes, b"Exif"), "EXIF segment kept");
        assert!(!contains(&out.bytes, SECRET), "secret kept");
        assert_eq!((out.width, out.height), (20, 40), "turned upright");
        let back = image::load_from_memory(&out.bytes).unwrap();
        assert_eq!((back.width(), back.height()), (20, 40));
    }

    #[test]
    fn exif_and_text_chunks_are_gone_from_a_png() {
        let input = png_with_metadata(30, 30);
        assert!(
            image::load_from_memory(&input).is_ok(),
            "the fixture is valid"
        );
        let out = encode(&input).unwrap();
        assert_eq!(out.kind, Kind::Png);
        assert!(!contains(&out.bytes, b"eXIf"));
        assert!(!contains(&out.bytes, b"tEXt"));
        assert!(!contains(&out.bytes, SECRET));
    }

    #[test]
    fn bytes_after_the_image_are_dropped() {
        let mut input = png(10, 10);
        input.extend_from_slice(b"<script>alert(1)</script>");
        let out = encode(&input).unwrap();
        assert!(!contains(&out.bytes, b"<script>"));
    }

    #[test]
    fn large_images_are_scaled_down_keeping_the_aspect() {
        let out = encode(&png(3000, 1500)).unwrap();
        assert_eq!((out.width, out.height), (2560, 1280));
        let out = encode(&png(800, 600)).unwrap();
        assert_eq!(
            (out.width, out.height),
            (800, 600),
            "small ones keep their size"
        );
    }

    #[test]
    fn webp_stays_webp() {
        let mut webp = Vec::new();
        WebPEncoder::new_lossless(&mut webp)
            .write_image(
                picture(16, 8).as_raw(),
                16,
                8,
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        let out = encode(&webp).unwrap();
        assert_eq!((out.kind, out.width, out.height), (Kind::Webp, 16, 8));
        assert_eq!(Kind::sniff(&out.bytes), Some(Kind::Webp));
    }

    #[test]
    fn an_animated_gif_keeps_its_frames_and_timing() {
        let out = encode(&gif(3, 20, 10)).unwrap();
        assert!(out.animated);
        assert_eq!((out.kind, out.width, out.height), (Kind::Gif, 20, 10));
        let decoder = GifDecoder::new(Cursor::new(&out.bytes)).unwrap();
        let frames = decoder.into_frames().collect_frames().unwrap();
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[1].delay().numer_denom_ms(), (70, 1));
    }

    #[test]
    fn a_large_animated_gif_is_scaled_down() {
        let out = encode(&gif(2, 2000, 100)).unwrap();
        assert!(out.animated);
        assert_eq!((out.width, out.height), (MAX_SIDE_ANIMATED, 64));
    }

    #[test]
    fn a_still_gif_is_a_still() {
        let out = encode(&gif(1, 8, 8)).unwrap();
        assert!(!out.animated);
        assert_eq!(out.kind, Kind::Gif);
    }

    #[test]
    fn a_gif_with_too_many_frames_keeps_the_first() {
        let out = encode(&gif(MAX_FRAMES + 1, 4, 4)).unwrap();
        assert!(!out.animated);
        let decoder = GifDecoder::new(Cursor::new(&out.bytes)).unwrap();
        assert_eq!(decoder.into_frames().count(), 1);
    }

    #[test]
    fn huge_dimensions_are_refused_before_decoding() {
        // A valid header claiming 20000×20000 px.
        let mut header = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
        header.extend_from_slice(&20_000u32.to_be_bytes());
        header.extend_from_slice(&20_000u32.to_be_bytes());
        header.extend_from_slice(&[8, 2, 0, 0, 0]);
        let crc = crc32(&header[12..]);
        header.extend_from_slice(&crc.to_be_bytes());
        assert_eq!(encode(&header).unwrap_err(), Refused::TooManyPixels);
    }

    #[test]
    fn fit_keeps_the_aspect() {
        assert_eq!(fit(100, 50, 200), (100, 50));
        assert_eq!(fit(400, 100, 200), (200, 50));
        assert_eq!(fit(1, 10_000, 100), (1, 100));
    }
}
