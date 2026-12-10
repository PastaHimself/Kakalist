use super::Result;
use std::path::Path;
use std::process::Command;
use swash::{
    scale::{Render, ScaleContext, Source},
    zeno::Format,
    CacheKey, FontRef,
};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};
use x11rb::rust_connection::RustConnection;

pub const BG: u32 = 0x101b21;
pub const PANEL: u32 = 0x192a30;
pub const SELECT: u32 = 0x205648;
pub const ACCENT: u32 = 0x97e5b1;
pub const TEXT: u32 = 0xe0eee9;
pub const MUTED: u32 = 0xa8bcb5;
pub const ERROR: u32 = 0xffb59f;
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pixels: Vec<u8>,
    bytes: Vec<u8>,
    offset: u32,
    key: CacheKey,
    scale: ScaleContext,
    big_endian: bool,
}
impl Canvas {
    pub fn new(big_endian: bool) -> Result<Self> {
        let font_path = Command::new("fc-match")
            .args(["-f", "%{file}", "sans"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .filter(|s| Path::new(s).is_file())
            .ok_or("no system sans font: install fontconfig and a TrueType font")?;
        let bytes = std::fs::read(font_path)?;
        let face = FontRef::from_index(&bytes, 0).ok_or("unable to load the system font")?;
        let (offset, key) = (face.offset, face.key);
        Ok(Self {
            w: 0,
            h: 0,
            pixels: Vec::new(),
            bytes,
            offset,
            key,
            scale: ScaleContext::new(),
            big_endian,
        })
    }
    pub fn size(&mut self, w: u16, h: u16) {
        self.w = usize::from(w).min(2400);
        self.h = usize::from(h).min(1800);
        self.pixels.resize(self.w * self.h * 4, 0);
    }
    fn pixel(&self, color: u32) -> [u8; 4] {
        if self.big_endian {
            color.to_be_bytes()
        } else {
            color.to_le_bytes()
        }
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let b = self.pixel(color);
        let hi = (x + w).clamp(0, self.w as i32) as usize;
        let lo = x.clamp(0, self.w as i32) as usize;
        if lo >= hi {
            return;
        }
        for row in y.clamp(0, self.h as i32)..(y + h).clamp(0, self.h as i32) {
            let start = (row as usize * self.w + lo) * 4;
            let end = (row as usize * self.w + hi) * 4;
            for px in self.pixels[start..end].chunks_exact_mut(4) {
                px.copy_from_slice(&b);
            }
        }
    }
    pub fn label(&mut self, x: i32, y: i32, right: i32, size: f32, color: u32, text: &str) {
        let mut pen = x as f32;
        let fg = self.pixel(color);
        let baseline = y + size.ceil() as i32;
        let face = FontRef {
            data: &self.bytes,
            offset: self.offset,
            key: self.key,
        };
        let charmap = face.charmap();
        let metrics = face.glyph_metrics(&[]).scale(size);
        let mut scaler = self.scale.builder(face).size(size).hint(true).build();
        let mut raster = Render::new(&[Source::Outline]);
        raster.format(Format::Alpha);
        for ch in text.chars().take(600) {
            let ch = if ch.is_control() { ' ' } else { ch };
            let glyph = charmap.map(ch);
            let advance = metrics.advance_width(glyph);
            if pen + advance > right as f32 {
                break;
            }
            let start = pen.round() as i32;
            pen += advance;
            let Some(mask) = raster.render(&mut scaler, glyph) else {
                continue;
            };
            let left = start + mask.placement.left;
            let top = baseline - mask.placement.top;
            let width = mask.placement.width as usize;
            if width == 0 {
                continue;
            }
            for (b, a) in mask.data.iter().copied().enumerate() {
                if a == 0 {
                    continue;
                }
                let px = left + (b % width) as i32;
                let py = top + (b / width) as i32;
                if px < 0 || py < 0 || px >= self.w as i32 || py >= self.h as i32 {
                    continue;
                }
                let off = (py as usize * self.w + px as usize) * 4;
                for (dst, src) in self.pixels[off..off + 4].iter_mut().zip(fg) {
                    *dst = ((u16::from(*dst) * (255 - u16::from(a))
                        + u16::from(src) * u16::from(a))
                        / 255) as u8;
                }
            }
        }
    }
    pub fn flush(&self, conn: &RustConnection, win: u32, gc: u32, depth: u8) -> Result<()> {
        if self.w == 0 || self.h == 0 {
            return Ok(());
        }
        let stride = self.w * 4;
        let rows = ((conn.maximum_request_bytes().saturating_sub(48)) / stride).clamp(1, 128);
        for (y, data) in self.pixels.chunks(rows * stride).enumerate() {
            conn.put_image(
                ImageFormat::Z_PIXMAP,
                win,
                gc,
                self.w as u16,
                (data.len() / stride) as u16,
                0,
                (y * rows) as i16,
                0,
                depth,
                data,
            )?;
        }
        conn.flush()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn system_font_draws_readable_distinct_masks_and_honors_right_edge() {
        let mut c = Canvas::new(false).unwrap();
        c.size(160, 42);
        c.label(6, 3, 130, 22.0, TEXT, "Play");
        assert!(
            c.pixels
                .chunks_exact(4)
                .filter(|p| p.iter().any(|&v| v != 0))
                .count()
                > 50
        );
        let first = c.pixels.clone();
        c.pixels.fill(0);
        c.label(6, 3, 130, 22.0, TEXT, "Stop");
        assert_ne!(c.pixels, first);
        c.pixels.fill(0);
        c.label(6, 3, 6, 22.0, TEXT, "Play");
        assert!(c.pixels.iter().all(|&v| v == 0));
    }
}
