//! Image output for headless clients.

use spectacular_core::ula::Framebuffer;
use std::{
    error::Error,
    fmt,
    path::{Path, PathBuf},
};

/// Failure while writing a PNG screenshot.
#[derive(Debug)]
pub struct ScreenshotError {
    path: PathBuf,
    source: image::ImageError,
}

impl fmt::Display for ScreenshotError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "could not write screenshot {}: {}",
            self.path.display(),
            self.source
        )
    }
}

impl Error for ScreenshotError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.source)
    }
}

/// Writes an RGB framebuffer as a PNG file.
pub fn write_png(path: &Path, framebuffer: &Framebuffer) -> Result<(), ScreenshotError> {
    image::save_buffer_with_format(
        path,
        framebuffer.rgb_bytes(),
        u32::try_from(framebuffer.width()).expect("framebuffer width fits in u32"),
        u32::try_from(framebuffer.height()).expect("framebuffer height fits in u32"),
        image::ColorType::Rgb8,
        image::ImageFormat::Png,
    )
    .map_err(|source| ScreenshotError {
        path: path.to_path_buf(),
        source,
    })
}
