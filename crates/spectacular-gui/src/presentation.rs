use spectacular_core::ula::{BorderSize, Framebuffer};
use std::{error::Error, fmt};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Crop {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Viewport {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidSurfaceSize;

impl fmt::Display for InvalidSurfaceSize {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("software surface dimensions do not match its pixel buffer")
    }
}

impl Error for InvalidSurfaceSize {}

pub fn render_framebuffer(
    framebuffer: &Framebuffer,
    target: &mut [u32],
    target_width: u32,
    target_height: u32,
    show_border: bool,
    preserve_aspect: bool,
) -> Result<(), InvalidSurfaceSize> {
    let crop = source_crop(framebuffer, show_border);
    render_rgb(
        framebuffer.rgb_bytes(),
        framebuffer.width(),
        crop,
        target,
        target_width,
        target_height,
        preserve_aspect,
    )
}

fn source_crop(framebuffer: &Framebuffer, show_border: bool) -> Crop {
    if show_border {
        return Crop {
            x: 0,
            y: 0,
            width: framebuffer.width(),
            height: framebuffer.height(),
        };
    }

    let border = BorderSize::default();
    Crop {
        x: usize::from(border.left),
        y: usize::from(border.top),
        width: framebuffer.width() - usize::from(border.left) - usize::from(border.right),
        height: framebuffer.height() - usize::from(border.top) - usize::from(border.bottom),
    }
}

fn viewport(
    target_width: u32,
    target_height: u32,
    source_width: usize,
    source_height: usize,
    preserve_aspect: bool,
) -> Viewport {
    if !preserve_aspect {
        return Viewport {
            x: 0,
            y: 0,
            width: target_width,
            height: target_height,
        };
    }

    let width_limited = u64::from(target_width) * source_height as u64
        <= u64::from(target_height) * source_width as u64;
    let (width, height) = if width_limited {
        (
            target_width,
            (u64::from(target_width) * source_height as u64 / source_width as u64) as u32,
        )
    } else {
        (
            (u64::from(target_height) * source_width as u64 / source_height as u64) as u32,
            target_height,
        )
    };
    Viewport {
        x: (target_width - width) / 2,
        y: (target_height - height) / 2,
        width,
        height,
    }
}

fn render_rgb(
    source: &[u8],
    source_width: usize,
    crop: Crop,
    target: &mut [u32],
    target_width: u32,
    target_height: u32,
    preserve_aspect: bool,
) -> Result<(), InvalidSurfaceSize> {
    let expected_len = u64::from(target_width) * u64::from(target_height);
    if target_width == 0
        || target_height == 0
        || expected_len != target.len() as u64
        || crop.width == 0
        || crop.height == 0
    {
        return Err(InvalidSurfaceSize);
    }

    target.fill(0);
    let viewport = viewport(
        target_width,
        target_height,
        crop.width,
        crop.height,
        preserve_aspect,
    );
    if viewport.width == 0 || viewport.height == 0 {
        return Ok(());
    }

    for y in 0..viewport.height {
        let source_y = crop.y + (y as usize * crop.height / viewport.height as usize);
        for x in 0..viewport.width {
            let source_x = crop.x + (x as usize * crop.width / viewport.width as usize);
            let source_offset = (source_y * source_width + source_x) * 3;
            let pixel = (u32::from(source[source_offset]) << 16)
                | (u32::from(source[source_offset + 1]) << 8)
                | u32::from(source[source_offset + 2]);
            let target_offset = ((viewport.y + y) * target_width + viewport.x + x) as usize;
            target[target_offset] = pixel;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use spectacular_core::{machine::Machine, memory::ROM_SIZE};

    #[test]
    fn border_crop_selects_the_central_screen_area() {
        let machine = Machine::new([0; ROM_SIZE]);
        let crop = source_crop(machine.framebuffer(), false);

        assert_eq!(
            crop,
            Crop {
                x: 48,
                y: 48,
                width: 256,
                height: 192
            }
        );
    }

    #[test]
    fn aspect_fit_centers_the_image_without_smoothing() {
        let fitted = viewport(800, 600, 352, 296, true);

        assert_eq!(
            fitted,
            Viewport {
                x: 43,
                y: 0,
                width: 713,
                height: 600
            }
        );
        assert_eq!(
            viewport(800, 600, 352, 296, false),
            Viewport {
                x: 0,
                y: 0,
                width: 800,
                height: 600
            }
        );
    }

    #[test]
    fn software_scaling_uses_nearest_neighbor_pixels() {
        let source = [
            255, 0, 0, 0, 255, 0, //
            0, 0, 255, 255, 255, 255,
        ];
        let mut target = [0; 16];
        render_rgb(
            &source,
            2,
            Crop {
                x: 0,
                y: 0,
                width: 2,
                height: 2,
            },
            &mut target,
            4,
            4,
            true,
        )
        .expect("render software buffer");

        assert_eq!(
            target,
            [
                0xFF0000, 0xFF0000, 0x00FF00, 0x00FF00, //
                0xFF0000, 0xFF0000, 0x00FF00, 0x00FF00, //
                0x0000FF, 0x0000FF, 0xFFFFFF, 0xFFFFFF, //
                0x0000FF, 0x0000FF, 0xFFFFFF, 0xFFFFFF,
            ]
        );
    }
}
