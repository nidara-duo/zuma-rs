//! Вывод текста. Встроенный в macroquad держит все кегли в одном атласе и при
//! каждом новом символе отправляет его в видеопамять целиком: у нас это
//! занимало до гигабайта и на кадр стирало надписи. Здесь у каждого кегля своя
//! небольшая текстура, которая готовится один раз сразу со всем алфавитом.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use macroquad::prelude::*;

/// Крупнее этого кегля (в пикселях) бывают только заголовки:
/// им хватает кириллицы, цифр и знаков.
const LARGE: u16 = 90;

struct Glyph {
    src: Rect,
    /// Смещение левого верхнего угла от точки на базовой линии.
    offset: Vec2,
    advance: f32,
}

struct Sheet {
    texture: Texture2D,
    glyphs: HashMap<char, Glyph>,
}

pub struct Typeface {
    font: fontdue::Font,
    sheets: RefCell<HashMap<u16, Sheet>>,
    /// Редкие символы, которые встретились в тексте помимо алфавита.
    extra: RefCell<BTreeSet<char>>,
}

fn alphabet(px: u16) -> BTreeSet<char> {
    let mut set: BTreeSet<char> = ('А'..='я').chain("Ёё0123456789 .,:;!?+-–—×()«»|<>/№…•".chars()).collect();
    if px <= LARGE {
        set.extend(' '..='~');
        set.extend("ЄєІіЇїҐґЎў\u{a0}“”„’°".chars());
    }
    set
}

/// Раскладывает прямоугольники строками. Возвращает их углы и размер листа.
fn pack(sizes: &[(usize, usize)]) -> (Vec<(usize, usize)>, usize, usize) {
    const GAP: usize = 2;
    let area: usize = sizes.iter().map(|(w, h)| (w + GAP) * (h + GAP)).sum();
    let widest = sizes.iter().map(|s| s.0).max().unwrap_or(0);
    let width = ((area as f32).sqrt() as usize + widest).max(64).next_multiple_of(4);
    let (mut x, mut y, mut row) = (GAP, GAP, 0);
    let mut at = Vec::with_capacity(sizes.len());
    for &(w, h) in sizes {
        if x + w + GAP > width {
            x = GAP;
            y += row + GAP;
            row = 0;
        }
        at.push((x, y));
        x += w + GAP;
        row = row.max(h);
    }
    (at, width, y + row + GAP)
}

impl Typeface {
    pub fn new(bytes: &[u8]) -> Result<Self, &'static str> {
        let font = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())?;
        Ok(Self { font, sheets: RefCell::default(), extra: RefCell::default() })
    }

    /// Забывает готовые листы: размер окна изменился, нужны другие кегли.
    pub fn reset(&self) {
        self.sheets.borrow_mut().clear();
    }

    fn build(&self, px: u16) -> Sheet {
        let mut chars = alphabet(px);
        chars.extend(self.extra.borrow().iter());
        chars.retain(|c| self.font.has_glyph(*c));
        let images: Vec<_> = chars.iter().map(|c| self.font.rasterize(*c, f32::from(px))).collect();
        let sizes: Vec<_> = images.iter().map(|(m, _)| (m.width, m.height)).collect();
        let (places, width, height) = pack(&sizes);
        let mut rgba = [255u8, 255, 255, 0].repeat(width * height);
        let mut glyphs = HashMap::with_capacity(chars.len());
        for ((c, (m, coverage)), (x, y)) in chars.iter().zip(&images).zip(places) {
            for (i, a) in coverage.iter().enumerate() {
                let (dx, dy) = (i % m.width, i / m.width);
                rgba[((y + dy) * width + x + dx) * 4 + 3] = *a;
            }
            let glyph = Glyph {
                src: Rect::new(x as f32, y as f32, m.width as f32, m.height as f32),
                offset: vec2(m.xmin as f32, -(m.ymin as f32) - m.height as f32),
                advance: m.advance_width,
            };
            glyphs.insert(*c, glyph);
        }
        let texture = Texture2D::from_rgba8(width as u16, height as u16, &rgba);
        texture.set_filter(FilterMode::Linear);
        Sheet { texture, glyphs }
    }

    /// Готовит лист кегля, а если в тексте есть новый символ — пересобирает.
    /// Старая текстура живёт до конца кадра, так что уже нарисованное цело.
    pub fn prepare(&self, text: &str, px: u16) {
        let mut sheets = self.sheets.borrow_mut();
        if let Some(sheet) = sheets.get(&px) {
            let missing: Vec<char> = text
                .chars()
                .filter(|c| !sheet.glyphs.contains_key(c) && self.font.has_glyph(*c))
                .collect();
            if missing.is_empty() {
                return;
            }
            self.extra.borrow_mut().extend(missing);
        }
        sheets.insert(px, self.build(px));
    }

    /// Обходит символы строки: `each` получает символ и его место на базовой линии.
    fn walk(&self, sheet: &Sheet, text: &str, px: u16, mut each: impl FnMut(&Glyph, f32)) -> f32 {
        let mut x = 0.0;
        let mut last = None;
        for c in text.chars() {
            // Чего нет в шрифте (например, эмодзи), то показываем вопросом.
            let c = if sheet.glyphs.contains_key(&c) { c } else { '?' };
            let Some(glyph) = sheet.glyphs.get(&c) else { continue };
            if let Some(kern) = last.and_then(|l| self.font.horizontal_kern(l, c, f32::from(px))) {
                x += kern;
            }
            each(glyph, x);
            x += glyph.advance;
            last = Some(c);
        }
        x
    }

    /// Готовый лист, в котором есть все символы строки.
    fn with_sheet<T>(&self, text: &str, px: u16, f: impl FnOnce(&Sheet) -> T) -> T {
        if !self.sheets.borrow().contains_key(&px) {
            self.prepare("", px);
        }
        self.prepare(text, px);
        f(&self.sheets.borrow()[&px])
    }

    /// Ширина строки в пикселях кегля.
    pub fn measure(&self, text: &str, px: u16) -> f32 {
        self.with_sheet(text, px, |sheet| self.walk(sheet, text, px, |_, _| {}))
    }

    /// Рисует строку; `at` — начало базовой линии, `scale` — единиц камеры в пикселе кегля.
    pub fn draw(&self, text: &str, at: Vec2, px: u16, scale: f32, color: Color) {
        self.with_sheet(text, px, |sheet| {
            self.walk(sheet, text, px, |glyph, x| {
                let g = glyph.src;
                if g.w == 0.0 {
                    return;
                }
                // Захватываем прозрачный пиксель вокруг, чтобы края сглаживались.
                let src = Rect::new(g.x - 1.0, g.y - 1.0, g.w + 2.0, g.h + 2.0);
                let pos = at + (vec2(x - 1.0, -1.0) + glyph.offset) * scale;
                let params = DrawTextureParams {
                    dest_size: Some(src.size() * scale),
                    source: Some(src),
                    ..Default::default()
                };
                draw_texture_ex(&sheet.texture, pos.x, pos.y, color, params);
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_glyphs_do_not_overlap() {
        let sizes: Vec<(usize, usize)> = (0..120).map(|i| (3 + i * 7 % 40, 5 + i * 11 % 50)).collect();
        let (at, width, height) = pack(&sizes);
        for (i, (&(x, y), &(w, h))) in at.iter().zip(&sizes).enumerate() {
            assert!(x + w < width && y + h < height);
            for (&(x2, y2), &(w2, h2)) in at.iter().zip(&sizes).skip(i + 1) {
                assert!(x + w < x2 || x2 + w2 < x || y + h < y2 || y2 + h2 < y);
            }
        }
    }

    #[test]
    fn both_fonts_cover_the_russian_alphabet() {
        for bytes in [crate::ui::TITLE_FONT, crate::ui::BODY_FONT] {
            let face = Typeface::new(bytes).unwrap();
            for c in ('А'..='я').chain("Ёё0123456789+-—×«»!?.,:|".chars()) {
                assert!(face.font.has_glyph(c), "нет символа {c}");
            }
        }
    }
}
