use std::collections::HashMap;
use std::sync::OnceLock;

use fontdue::{Font, FontSettings};

use crate::render::{Rect, Target, blend_linear};

static REGULAR: &[u8] = include_bytes!("../assets/fonts/mononoki-Regular.ttf");
static BOLD: &[u8] = include_bytes!("../assets/fonts/mononoki-Bold.ttf");

/// refid: 145
const ADVANCE_UNITS: f32 = 575.0;
const UNITS_PER_EM: f32 = 1024.0;

struct Fonts {
    regular: Font,
    bold: Font,
}

fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let load = |data: &'static [u8]| Font::from_bytes(data, FontSettings::default()).expect("embedded font");
        Fonts { regular: load(REGULAR), bold: load(BOLD) }
    })
}

/// refid: 146
pub fn warm() {
    std::thread::spawn(|| {
        fonts();
    });
}

struct Glyph {
    width: usize,
    height: usize,
    left: i32,
    top: i32,
    coverage: Vec<u8>,
}

/// refid: 147
#[derive(Default)]
pub struct Text {
    glyphs: HashMap<(char, u32, bool), Glyph>,
}

pub fn width(text: &str, advance: i32) -> i32 {
    text.chars().count() as i32 * advance
}

pub fn cap_height(advance: i32) -> i32 {
    (advance as f32 * 700.0 / ADVANCE_UNITS).round() as i32
}

impl Text {
    fn glyph(&mut self, character: char, advance: i32, bold: bool) -> &Glyph {
        self.glyphs.entry((character, advance as u32, bold)).or_insert_with(|| {
            let fonts = fonts();
            let font = if bold { &fonts.bold } else { &fonts.regular };
            let size = advance as f32 * UNITS_PER_EM / ADVANCE_UNITS;
            let (metrics, coverage) = font.rasterize(character, size);
            Glyph {
                width: metrics.width,
                height: metrics.height,
                left: metrics.xmin,
                top: -(metrics.ymin + metrics.height as i32),
                coverage,
            }
        })
    }

    #[expect(clippy::too_many_arguments, reason = "the position, the text and its style of one call; a struct would only move them into a literal at every caller")]
    pub fn draw(&mut self, target: &mut Target, clip: Rect, x: i32, baseline: i32, text: &str, advance: i32, bold: bool, colour: u32) {
        let clip = clip.intersect(target.bounds());
        let mut pen = x;
        for character in text.chars() {
            if character != ' ' && pen + advance * 2 > clip.x0 && pen - advance < clip.x1 {
                let width = target.width;
                let glyph = self.glyph(character, advance, bold);
                for row in 0..glyph.height {
                    let y = baseline + glyph.top + row as i32;
                    if y < clip.y0 || y >= clip.y1 {
                        continue;
                    }
                    for column in 0..glyph.width {
                        let px = pen + glyph.left + column as i32;
                        let coverage = glyph.coverage[row * glyph.width + column];
                        if coverage == 0 || px < clip.x0 || px >= clip.x1 {
                            continue;
                        }
                        let index = y as usize * width + px as usize;
                        target.pixels[index] = blend_linear(target.pixels[index], colour, u32::from(coverage));
                    }
                }
            }
            pen += advance;
        }
    }

    #[expect(clippy::too_many_arguments, reason = "the same arguments as draw, with a rectangle for the position")]
    pub fn draw_centred(&mut self, target: &mut Target, clip: Rect, rect: Rect, text: &str, advance: i32, bold: bool, colour: u32) {
        let x = rect.x0 + (rect.width() - width(text, advance)) / 2;
        let baseline = rect.y0 + (rect.height() + cap_height(advance)) / 2;
        self.draw(target, clip, x, baseline, text, advance, bold, colour);
    }
}

/// refid: 148
pub fn keep_end(text: &str, columns: usize) -> String {
    let count = text.chars().count();
    if count <= columns {
        return text.to_string();
    }
    let kept: String = text.chars().skip(count - columns.saturating_sub(1)).collect();
    format!("\u{2026}{kept}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_give_whole_pixel_advances() {
        for advance in [6, 7, 8, 9, 14] {
            let size = advance as f32 * UNITS_PER_EM / ADVANCE_UNITS;
            for font in [&fonts().regular, &fonts().bold] {
                let measured = font.metrics('M', size).advance_width;
                assert!((measured - advance as f32).abs() < 0.001, "{measured} for {advance}");
            }
        }
    }

    #[test]
    fn text_marks_pixels_inside_the_clip_only() {
        let mut pixels = vec![0u32; 80 * 20];
        let mut target = Target { pixels: &mut pixels, width: 80, height: 20 };
        let clip = Rect::new(0, 0, 40, 20);
        Text::default().draw(&mut target, clip, 2, 14, "Hello World", 7, false, 0x00FF_FFFF);
        let lit = |from: usize, to: usize| (0..20).any(|y| (from..to).any(|x| pixels[y * 80 + x] != 0));
        assert!(lit(0, 40));
        assert!(!lit(40, 80));
    }

    #[test]
    fn keep_end_keeps_the_file_name() {
        assert_eq!(keep_end("/a/b/c.png", 20), "/a/b/c.png");
        assert_eq!(keep_end("/a/b/c.png", 6), "\u{2026}c.png");
    }
}
