use super::Result;
use fontdue::{Font, FontSettings};
use std::path::Path;
use std::process::Command;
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
    font: Font,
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
        let font = Font::from_bytes(std::fs::read(font_path)?, FontSettings::default())
            .map_err(|_| "unable to load the system font")?;
        Ok(Self {
            w: 0,
            h: 0,
            pixels: Vec::new(),
            font,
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
        for ch in text.chars().take(600) {
            let ch = if ch.is_control() { ' ' } else { ch };
            let (m, bits) = self.font.rasterize(ch, size);
            if pen + m.advance_width > right as f32 {
                break;
            }
            let left = pen.round() as i32 + m.xmin;
            let top = baseline - m.ymin - m.height as i32;
            for (b, a) in bits.iter().copied().enumerate() {
                if a == 0 {
                    continue;
                }
                let px = left + (b % m.width) as i32;
                let py = top + (b / m.width) as i32;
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
            pen += m.advance_width;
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
