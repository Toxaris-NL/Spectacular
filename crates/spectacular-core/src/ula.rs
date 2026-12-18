//! Deterministic 48K ULA framebuffer rendering.

use crate::memory::Memory;
use crate::TSTATES_PER_FRAME_48K;

const SCREEN_WIDTH: usize = 256;
const SCREEN_HEIGHT: usize = 192;
const TSTATES_PER_LINE: u64 = 224;
const SCREEN_START_LINE: i64 = 64;

/// Visible border dimensions in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BorderSize {
    /// Pixels to the left of the 256-pixel screen.
    pub left: u8,
    /// Pixels to the right of the 256-pixel screen.
    pub right: u8,
    /// Lines above the 192-line screen.
    pub top: u8,
    /// Lines below the 192-line screen.
    pub bottom: u8,
}

impl Default for BorderSize {
    fn default() -> Self {
        Self {
            left: 48,
            right: 48,
            top: 48,
            bottom: 56,
        }
    }
}

/// The 16 normal and bright Spectrum colours as RGB triples.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    /// Colours 0-7 are normal; colours 8-15 are bright.
    pub colors: [[u8; 3]; 16],
}

impl Default for Palette {
    fn default() -> Self {
        let mut colors = [[0; 3]; 16];
        for color in 0..8 {
            for bright in 0..2 {
                let intensity = if bright == 0 { 0xD7 } else { 0xFF };
                let color_index = color + bright * 8;
                colors[color_index] = [
                    if color & 0b010 != 0 { intensity } else { 0 },
                    if color & 0b100 != 0 { intensity } else { 0 },
                    if color & 0b001 != 0 { intensity } else { 0 },
                ];
            }
        }
        Self { colors }
    }
}

/// A packed RGB framebuffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Framebuffer {
    width: usize,
    height: usize,
    rgb: Vec<u8>,
}

impl Framebuffer {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            rgb: vec![0; width * height * 3],
        }
    }

    /// Returns the framebuffer width in pixels.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Returns the framebuffer height in pixels.
    pub fn height(&self) -> usize {
        self.height
    }

    /// Returns packed RGB bytes in row-major order.
    pub fn rgb_bytes(&self) -> &[u8] {
        &self.rgb
    }

    /// Returns a pixel's RGB value, or `None` when the coordinates are outside the image.
    pub fn pixel(&self, x: usize, y: usize) -> Option<[u8; 3]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let offset = (y * self.width + x) * 3;
        Some([self.rgb[offset], self.rgb[offset + 1], self.rgb[offset + 2]])
    }

    fn set_pixel(&mut self, x: usize, y: usize, color: [u8; 3]) {
        let offset = (y * self.width + x) * 3;
        self.rgb[offset..offset + 3].copy_from_slice(&color);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BorderChange {
    tstate: u64,
    color: u8,
}

/// A change in the beeper speaker level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeakerEvent {
    /// T-state position within the frame when the level changed.
    pub frame_tstate: u32,
    /// New speaker level.
    pub level: bool,
}

/// 48K ULA video state and rendered framebuffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ula {
    border_size: BorderSize,
    palette: Palette,
    border_color: u8,
    frame_start_border_color: u8,
    border_changes: Vec<BorderChange>,
    mic_level: bool,
    speaker_level: bool,
    speaker_events: Vec<SpeakerEvent>,
    framebuffer: Framebuffer,
}

impl Default for Ula {
    fn default() -> Self {
        Self::with_border_size(BorderSize::default())
    }
}

impl Ula {
    pub(crate) fn restore_snapshot(&mut self, memory: &Memory, border: u8) {
        let mut restored = Self::with_border_size(self.border_size);
        restored.palette = self.palette.clone();
        restored.border_color = border;
        restored.frame_start_border_color = border;
        restored.render_frame(memory, 0, u64::from(TSTATES_PER_FRAME_48K), 0);
        *self = restored;
    }

    /// Creates a ULA with the requested visible border dimensions.
    pub fn with_border_size(border_size: BorderSize) -> Self {
        let width = usize::from(border_size.left) + SCREEN_WIDTH + usize::from(border_size.right);
        let height = usize::from(border_size.top) + SCREEN_HEIGHT + usize::from(border_size.bottom);
        Self {
            border_size,
            palette: Palette::default(),
            border_color: 0,
            frame_start_border_color: 0,
            border_changes: Vec::new(),
            mic_level: false,
            speaker_level: false,
            speaker_events: Vec::new(),
            framebuffer: Framebuffer::new(width, height),
        }
    }

    /// Replaces the RGB palette used by subsequent frames.
    pub fn set_palette(&mut self, palette: Palette) {
        self.palette = palette;
    }

    /// Returns the current border colour.
    pub fn border_color(&self) -> u8 {
        self.border_color
    }

    /// Returns the current MIC output level.
    pub fn mic_level(&self) -> bool {
        self.mic_level
    }

    /// Returns the current speaker output level.
    pub fn speaker_level(&self) -> bool {
        self.speaker_level
    }

    /// Removes and returns recorded speaker transitions.
    pub fn take_speaker_events(&mut self) -> Vec<SpeakerEvent> {
        std::mem::take(&mut self.speaker_events)
    }

    pub(crate) fn write_port(&mut self, port: u16, tstate: u64, value: u8) {
        if port & 1 != 0 {
            return;
        }

        self.write_border(tstate, value & 0b111);
        self.mic_level = value & 0b1000 != 0;
        let speaker_level = value & 0b1_0000 != 0;
        if speaker_level != self.speaker_level {
            self.speaker_level = speaker_level;
            self.speaker_events.push(SpeakerEvent {
                frame_tstate: (tstate % u64::from(TSTATES_PER_FRAME_48K)) as u32,
                level: speaker_level,
            });
        }
    }

    /// Records a border colour write at an absolute machine T-state.
    pub fn write_border(&mut self, tstate: u64, color: u8) {
        let color = color & 0b111;
        if color != self.border_color {
            self.border_color = color;
            self.border_changes.push(BorderChange { tstate, color });
        }
    }

    /// Renders the completed frame from current screen memory and recorded border writes.
    pub fn render_frame(
        &mut self,
        memory: &Memory,
        frame_start_tstate: u64,
        frame_end_tstate: u64,
        frame_number: u64,
    ) {
        let flash = !(frame_number / 16).is_multiple_of(2);
        let mut framebuffer = Framebuffer::new(self.framebuffer.width, self.framebuffer.height);
        let mut border_color = self.frame_start_border_color;
        let mut border_change_index = 0;

        for output_y in 0..framebuffer.height {
            let frame_line = (SCREEN_START_LINE - i64::from(self.border_size.top) + output_y as i64)
                .clamp(0, 311) as u64;
            for output_x in 0..framebuffer.width {
                let line_tstate = (output_x as i64 / 2 + 24 - i64::from(self.border_size.left) / 2)
                    .clamp(0, 223) as u64;
                let pixel_tstate = frame_start_tstate + frame_line * TSTATES_PER_LINE + line_tstate;
                while let Some(change) = self.border_changes.get(border_change_index) {
                    if change.tstate > pixel_tstate {
                        break;
                    }
                    border_color = change.color;
                    border_change_index += 1;
                }

                let screen_x = output_x.checked_sub(usize::from(self.border_size.left));
                let screen_y = output_y.checked_sub(usize::from(self.border_size.top));
                let color = match (screen_x, screen_y) {
                    (Some(x), Some(y)) if x < SCREEN_WIDTH && y < SCREEN_HEIGHT => {
                        screen_pixel(memory, x, y, flash, &self.palette)
                    }
                    _ => self.palette.colors[usize::from(border_color)],
                };
                framebuffer.set_pixel(output_x, output_y, color);
            }
        }

        let consumed = self
            .border_changes
            .partition_point(|change| change.tstate < frame_end_tstate);
        if consumed > 0 {
            self.frame_start_border_color = self.border_changes[consumed - 1].color;
            self.border_changes.drain(..consumed);
        }
        self.framebuffer = framebuffer;
    }

    /// Returns the most recently rendered framebuffer.
    pub fn framebuffer(&self) -> &Framebuffer {
        &self.framebuffer
    }
}

fn screen_pixel(memory: &Memory, x: usize, y: usize, flash: bool, palette: &Palette) -> [u8; 3] {
    let screen_y = y as u16;
    let byte_x = (x / 8) as u16;
    let bitmap_address = 0x4000
        | ((screen_y & 0xC0) << 5)
        | ((screen_y & 0x07) << 8)
        | ((screen_y & 0x38) << 2)
        | byte_x;
    let attribute_address = 0x5800 + (screen_y / 8) * 32 + byte_x;
    let bitmap = memory.read(bitmap_address);
    let attribute = memory.read(attribute_address);
    let bit = 7 - (x % 8) as u8;
    let pixel_is_ink = bitmap & (1 << bit) != 0;
    let flash_swaps = flash && attribute & 0x80 != 0;
    let use_ink = pixel_is_ink != flash_swaps;
    let color = if use_ink {
        attribute & 0x07
    } else {
        (attribute >> 3) & 0x07
    };
    let bright = (attribute >> 3) & 0x08;
    palette.colors[usize::from(color | bright)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::ROM_SIZE;

    const FRAME_TSTATES: u64 = 69_888;

    fn screen_memory() -> Memory {
        Memory::new([0; ROM_SIZE])
    }

    #[test]
    fn renders_spectrum_bitmap_addressing_and_attributes() {
        let mut memory = screen_memory();
        memory.write(0x4000, 0b1000_0001);
        memory.write(0x5800, 0b0001_1010);
        memory.write(0x4020, 0b1000_0000);
        memory.write(0x5820, 0b0100_0100);
        let mut ula = Ula::default();

        ula.render_frame(&memory, 0, FRAME_TSTATES, 0);

        let frame = ula.framebuffer();
        assert_eq!(frame.width(), 352);
        assert_eq!(frame.height(), 296);
        assert_eq!(frame.pixel(48, 48), Some([0xD7, 0, 0]));
        assert_eq!(frame.pixel(49, 48), Some([0xD7, 0, 0xD7]));
        assert_eq!(frame.pixel(55, 48), Some([0xD7, 0, 0]));
        assert_eq!(frame.pixel(48, 56), Some([0, 0xFF, 0]));
        assert_eq!(frame.pixel(352, 0), None);
    }

    #[test]
    fn flash_swaps_ink_and_paper_every_sixteen_frames() {
        let mut memory = screen_memory();
        memory.write(0x4000, 0x80);
        memory.write(0x5800, 0x81);
        let mut ula = Ula::default();

        ula.render_frame(&memory, 15 * FRAME_TSTATES, 16 * FRAME_TSTATES, 15);
        assert_eq!(ula.framebuffer().pixel(48, 48), Some([0, 0, 0xD7]));

        ula.render_frame(&memory, 16 * FRAME_TSTATES, 17 * FRAME_TSTATES, 16);
        assert_eq!(ula.framebuffer().pixel(48, 48), Some([0, 0, 0]));
    }

    #[test]
    fn border_writes_change_pixels_at_the_recorded_raster_position() {
        let memory = screen_memory();
        let mut ula = Ula::default();
        ula.write_border(16 * 224 + 4, 3);

        ula.render_frame(&memory, 0, FRAME_TSTATES, 0);

        assert_eq!(ula.framebuffer().pixel(7, 0), Some([0, 0, 0]));
        assert_eq!(ula.framebuffer().pixel(8, 0), Some([0xD7, 0, 0xD7]));
        assert_eq!(ula.border_color(), 3);
    }

    #[test]
    fn border_size_and_palette_are_configurable() {
        let mut palette = Palette::default();
        palette.colors[1] = [1, 2, 3];
        let mut ula = Ula::with_border_size(BorderSize {
            left: 32,
            right: 16,
            top: 24,
            bottom: 32,
        });
        ula.set_palette(palette);
        let mut memory = screen_memory();
        memory.write(0x4000, 0x80);
        memory.write(0x5800, 1);

        ula.render_frame(&memory, 0, FRAME_TSTATES, 0);

        assert_eq!(ula.framebuffer().width(), 304);
        assert_eq!(ula.framebuffer().height(), 248);
        assert_eq!(ula.framebuffer().pixel(32, 24), Some([1, 2, 3]));
    }
}
