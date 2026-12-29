//! Виртуальный экран 1280×720, текст, кнопки, панели и ползунки.

use macroquad::prelude::*;

use crate::assets::Textures;
use crate::text::Typeface;

pub const W: f32 = 1280.0;
pub const H: f32 = 720.0;

/// Кегли, в которых реально растеризуются шрифты; остальные размеры получаются
/// небольшим уменьшением ближайшего: на каждый кегль нужна своя текстура.
const LADDER: [f32; 18] = [
    18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 31.0, 34.0, 37.0, 41.0, 48.0, 54.0, 58.0, 64.0, 72.0, 84.0, 96.0, 104.0,
];
/// Кегли всплывающих надписей. Их готовим заранее, чтобы игра не запиналась.
pub const LABEL_SIZES: [f32; 7] = [28.0, 34.0, 41.0, 48.0, 58.0, 72.0, 96.0];

pub const TITLE_FONT: &[u8] = include_bytes!("../../../assets/newyear/fonts/Lobster-Regular.ttf");
pub const BODY_FONT: &[u8] =
    include_bytes!("../../../assets/newyear/fonts/FiraSansCondensed-SemiBold.ttf");

pub const CREAM: Color = Color::new(1.0, 0.96, 0.86, 1.0);
pub const GOLD: Color = Color::new(1.0, 0.82, 0.36, 1.0);
pub const DIM: Color = Color::new(0.74, 0.80, 0.80, 1.0);

#[derive(Clone, Copy)]
pub enum Face {
    /// Праздничный рукописный — заголовки и кнопки.
    Title,
    /// Обычный — цифры и длинный текст.
    Body,
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub fn fade(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, c.a * a)
}

/// Число с разбивкой по разрядам: 12 345.
pub fn number(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(d);
    }
    out
}

pub fn clock(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Постоянное «случайное» число 0..1 для пары (номер, признак).
pub fn scatter(i: u32, k: u32) -> f32 {
    let mut h = i.wrapping_mul(0x9E37_79B9) ^ k.wrapping_mul(0x85EB_CA6B);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

/// Рисует часть текстуры; `center` — центр спрайта, `angle` — в радианах.
pub fn sprite(tex: &Texture2D, src: Rect, center: Vec2, size: Vec2, angle: f32, color: Color) {
    // Полпикселя внутрь, чтобы не подмешивались соседние кадры атласа.
    let inner = Rect::new(src.x + 0.5, src.y + 0.5, src.w - 1.0, src.h - 1.0);
    draw_texture_ex(
        tex,
        center.x - size.x / 2.0,
        center.y - size.y / 2.0,
        color,
        DrawTextureParams {
            dest_size: Some(size),
            source: Some(inner),
            rotation: angle,
            ..Default::default()
        },
    );
}

pub fn image(tex: &Texture2D, r: Rect, color: Color) {
    let params = DrawTextureParams { dest_size: Some(r.size()), ..Default::default() };
    draw_texture_ex(tex, r.x, r.y, color, params);
}

pub struct Ui {
    title: Typeface,
    body: Typeface,
    /// Физических пикселей в одной виртуальной единице.
    scale: f32,
    pub mouse: Vec2,
    pub clicked: bool,
    pub down: bool,
    /// Смещение всей картинки при тряске.
    pub shake: Vec2,
    /// Звуки, накопленные за кадр: их проигрывает приложение.
    pub sounds: Vec<&'static str>,
    hovered: Option<(i32, i32)>,
    was_hovered: Option<(i32, i32)>,
}

impl Ui {
    pub fn new() -> Self {
        let load = |bytes: &[u8]| Typeface::new(bytes).expect("встроенный шрифт");
        Self {
            title: load(TITLE_FONT),
            body: load(BODY_FONT),
            scale: 0.0,
            mouse: Vec2::ZERO,
            clicked: false,
            down: false,
            shake: Vec2::ZERO,
            sounds: Vec::new(),
            hovered: None,
            was_hovered: None,
        }
    }

    /// Начинает кадр: вписывает 1280×720 в окно и пересчитывает мышь.
    pub fn begin(&mut self) {
        let dpi = screen_dpi_scale();
        let (sw, sh) = (screen_width() * dpi, screen_height() * dpi);
        let scale = (sw / W).min(sh / H).max(0.1);
        let resized = scale != self.scale;
        self.scale = scale;
        let (vw, vh) = (W * self.scale, H * self.scale);
        let (ox, oy) = ((sw - vw) / 2.0, (sh - vh) / 2.0);
        clear_background(BLACK);
        set_camera(&Camera2D {
            target: vec2(W / 2.0, H / 2.0) + self.shake,
            zoom: vec2(2.0 / W, 2.0 / H),
            viewport: Some((ox as i32, oy as i32, vw as i32, vh as i32)),
            ..Default::default()
        });
        if resized {
            self.title.reset();
            self.body.reset();
            for size in LABEL_SIZES {
                self.title.prepare("", self.raster(size).0);
            }
        }
        let m = Vec2::from(mouse_position()) * dpi;
        self.mouse = (m - vec2(ox, oy)) / self.scale;
        self.clicked = is_mouse_button_pressed(MouseButton::Left);
        self.down = is_mouse_button_down(MouseButton::Left);
        self.was_hovered = self.hovered.take();
    }

    fn font(&self, face: Face) -> &Typeface {
        match face {
            Face::Title => &self.title,
            Face::Body => &self.body,
        }
    }

    /// Кегль из лесенки не меньше нужного, в пикселях, и поправка масштаба к нему.
    fn raster(&self, size: f32) -> (u16, f32) {
        let step = LADDER.into_iter().find(|s| *s >= size).unwrap_or(size);
        let px = (step * self.scale).round().max(4.0);
        (px as u16, size * self.scale / px)
    }

    pub fn measure(&self, text: &str, size: f32, face: Face) -> f32 {
        let (px, fit) = self.raster(size);
        self.font(face).measure(text, px) * fit / self.scale
    }

    /// `at.y` — базовая линия; `zoom` растягивает символы для анимации.
    fn draw(&self, text: &str, at: Vec2, size: f32, zoom: f32, face: Face, color: Color) {
        let (px, fit) = self.raster(size);
        // Неподвижный текст ставим точно на пиксели экрана: так он резче.
        let at = if zoom == 1.0 { (at * self.scale).round() / self.scale } else { at };
        self.font(face).draw(text, at, px, zoom * fit / self.scale, color);
    }

    /// Строка с тенью; `at.y` — базовая линия.
    pub fn text(&self, text: &str, at: Vec2, size: f32, face: Face, color: Color, align: Align) {
        let x = match align {
            Align::Left => at.x,
            Align::Center => at.x - self.measure(text, size, face) / 2.0,
            Align::Right => at.x - self.measure(text, size, face),
        };
        let drop = (size * 0.06).max(1.0);
        self.draw(text, vec2(x + drop, at.y + drop), size, 1.0, face, Color::new(0.0, 0.0, 0.0, 0.65 * color.a));
        self.draw(text, vec2(x, at.y), size, 1.0, face, color);
    }

    /// Заголовок с тёмной обводкой — читается на любом фоне.
    pub fn banner(&self, text: &str, center: Vec2, size: f32, color: Color) {
        self.zoomed_banner(text, center, size, 1.0, color);
    }

    pub fn zoomed_banner(&self, text: &str, center: Vec2, size: f32, zoom: f32, color: Color) {
        let x = center.x - self.measure(text, size, Face::Title) * zoom / 2.0;
        let w = (size * zoom * 0.045).max(1.2);
        let edge = Color::new(0.10, 0.02, 0.06, color.a);
        for k in 0..12 {
            let d = Vec2::from_angle(k as f32 / 12.0 * std::f32::consts::TAU) * w;
            let at = vec2(x, center.y) + d + vec2(0.0, w * 0.6);
            self.draw(text, at, size, zoom, Face::Title, edge);
        }
        self.draw(text, vec2(x, center.y), size, zoom, Face::Title, color);
    }

    fn hover(&mut self, r: Rect) -> bool {
        let over = r.contains(self.mouse);
        if over {
            let key = (r.x as i32, r.y as i32);
            self.hovered = Some(key);
            if self.was_hovered != Some(key) {
                self.sounds.push("button2");
            }
        }
        over
    }

    /// Каменная кнопка из атласа меню; тянется по ширине.
    pub fn button(&mut self, tex: &Textures, r: Rect, label: &str, enabled: bool) -> bool {
        let over = enabled && self.hover(r);
        let pressed = over && self.down;
        let x = if pressed { 377.0 } else if over { 197.0 } else { 17.0 };
        let tint = if enabled { WHITE } else { Color::new(0.50, 0.54, 0.56, 1.0) };
        three_slice(&tex.menu, Rect::new(x, 532.0, 160.0, 58.0), 26.0, r, tint);
        let arrow = matches!(label, "<" | ">");
        let face = if arrow { Face::Body } else { Face::Title };
        let ratio = if arrow { 0.56 } else if r.h <= 42.0 { 0.50 } else { 0.46 };
        let mut size = r.h * ratio;
        let width = self.measure(label, size, face).max(1.0);
        let pad = (r.h * 0.62).min(r.w * 0.34);
        size *= ((r.w - pad) / width).min(1.0);
        let color = if enabled { CREAM } else { DIM };
        let y = r.y + r.h * 0.5 + size * if arrow { 0.32 } else { 0.28 } - r.h * 0.01;
        self.text(label, vec2(r.x + r.w / 2.0, y), size, face, color, Align::Center);
        let hit = over && self.clicked;
        if hit {
            self.sounds.push("button1");
        }
        hit
    }

    /// Невидимая область с подсветкой: карточки уровней, строки списков.
    pub fn area(&mut self, r: Rect) -> (bool, bool) {
        let over = self.hover(r);
        if over && self.clicked {
            self.sounds.push("button1");
        }
        (over, over && self.clicked)
    }

    /// Каменная панель с зелёным сукном.
    pub fn panel(&self, tex: &Textures, r: Rect) {
        // Углы 52×52 и ровные участки из 4 кирпичиков без швов (x=101..196, y=119..215).
        let (cap_src, cap_dst) = (52.0, 42.0);
        let scale = cap_dst / cap_src;
        let xs = [
            (17.0, cap_src, r.x, cap_dst),
            (101.0, 95.0, r.x + cap_dst, (r.w - 2.0 * cap_dst).max(0.0)),
            (307.0, cap_src, r.x + r.w - cap_dst, cap_dst),
        ];
        let ys = [
            (0.0, cap_src, r.y, cap_dst),
            (119.0, 96.0, r.y + cap_dst, (r.h - 2.0 * cap_dst).max(0.0)),
            (295.0, cap_src, r.y + r.h - cap_dst, cap_dst),
        ];
        for (j, &(sy, sh, dy, dh)) in ys.iter().enumerate() {
            if dh <= 0.0 {
                continue;
            }
            for (i, &(sx, sw, dx, dw)) in xs.iter().enumerate() {
                if dw <= 0.0 {
                    continue;
                }
                // Кирпичики по краям повторяем, а не растягиваем.
                let repeat = |len: f32, unit: f32| (len / unit).round().max(1.0) as usize;
                let nx = if i == 1 && j != 1 { repeat(dw, sw * scale) } else { 1 };
                let ny = if j == 1 && i != 1 { repeat(dh, sh * scale) } else { 1 };
                let part = vec2(dw / nx as f32, dh / ny as f32);
                for ty in 0..ny {
                    for tx in 0..nx {
                        let at = vec2(dx + part.x * (tx as f32 + 0.5), dy + part.y * (ty as f32 + 0.5));
                        sprite(&tex.menu, Rect::new(sx, sy, sw, sh), at, part + 0.6, 0.0, WHITE);
                    }
                }
            }
        }
    }

    /// Ползунок 0..1. Возвращает `true`, пока его двигают.
    pub fn slider(&mut self, tex: &Textures, r: Rect, value: &mut f32) -> bool {
        three_slice(&tex.menu, Rect::new(7.0, 366.0, 298.0, 38.0), 22.0, r, WHITE);
        let (from, to) = (r.x + 18.0, r.x + r.w - 18.0);
        let knob = vec2(from + (to - from) * *value, r.y + r.h / 2.0);
        sprite(&tex.menu, Rect::new(10.0, 417.0, 52.0, 36.0), knob, vec2(52.0, 36.0), 0.0, WHITE);
        let grab = Rect::new(r.x - 10.0, r.y - 8.0, r.w + 20.0, r.h + 16.0);
        if self.down && grab.contains(self.mouse) {
            *value = ((self.mouse.x - from) / (to - from)).clamp(0.0, 1.0);
            return true;
        }
        false
    }

    /// Флажок с подписью. Возвращает `true` при переключении.
    pub fn checkbox(&mut self, tex: &Textures, at: Vec2, label: &str, value: &mut bool) -> bool {
        let width = 70.0 + self.measure(label, 26.0, Face::Body);
        let (_, hit) = self.area(Rect::new(at.x, at.y - 26.0, width, 52.0));
        *value ^= hit;
        let x = if *value { 9.0 } else { 84.0 };
        sprite(&tex.menu, Rect::new(x, 462.0, 62.0, 58.0), at + vec2(26.0, 0.0), vec2(52.0, 52.0 * 58.0 / 62.0), 0.0, WHITE);
        self.text(label, at + vec2(66.0, 8.0), 26.0, Face::Body, CREAM, Align::Left);
        hit
    }
}

/// Растягивает середину, сохраняя края.
fn three_slice(tex: &Texture2D, src: Rect, cap: f32, r: Rect, tint: Color) {
    let k = r.h / src.h;
    let side = (cap * k).min(r.w * 0.5);
    let src_cap = side / k;
    let mid = r.w - 2.0 * side;
    let cy = r.y + r.h / 2.0;
    sprite(tex, Rect::new(src.x, src.y, src_cap, src.h), vec2(r.x + side / 2.0, cy), vec2(side, r.h), 0.0, tint);
    if mid > 0.5 {
        sprite(
            tex,
            Rect::new(src.x + cap, src.y, src.w - 2.0 * cap, src.h),
            vec2(r.x + r.w / 2.0, cy),
            vec2(mid + 0.6, r.h),
            0.0,
            tint,
        );
    }
    sprite(
        tex,
        Rect::new(src.x + src.w - src_cap, src.y, src_cap, src.h),
        vec2(r.x + r.w - side / 2.0, cy),
        vec2(side, r.h),
        0.0,
        tint,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_clock() {
        assert_eq!(number(0), "0");
        assert_eq!(number(999), "999");
        assert_eq!(number(1000), "1 000");
        assert_eq!(number(1_234_567), "1 234 567");
        assert_eq!(clock(65), "1:05");
    }
}
