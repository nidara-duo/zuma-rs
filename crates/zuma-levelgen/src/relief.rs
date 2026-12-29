//! Прозрачный холст с рельефом для спрайтов и рамок. Координаты — в пикселях
//! готовой картинки, внутри всё рисуется крупнее и потом сглаживается.

use glam::{Vec2, Vec3, vec2, vec3};
use image::{Rgba, RgbaImage};

use crate::canvas::{Px, smoothstep, tone};
use crate::geom::polyline_distance;

pub struct Relief {
    w: usize,
    h: usize,
    /// Во сколько раз внутренняя сетка мельче пикселя.
    fine: usize,
    px: Vec<Px>,
    alpha: Vec<f32>,
}

impl Relief {
    pub fn new(w: usize, h: usize, fine: usize) -> Self {
        let blank = Px { color: Vec3::ZERO, height: 0.0, glow: Vec3::ZERO, gloss: 0.0 };
        let n = w * h * fine * fine;
        Self { w, h, fine, px: vec![blank; n], alpha: vec![0.0; n] }
    }

    /// Обходит точки прямоугольника: координата, пиксель, непрозрачность.
    pub fn each(&mut self, lo: Vec2, hi: Vec2, mut f: impl FnMut(Vec2, &mut Px, &mut f32)) {
        let k = self.fine as f32;
        let (w, h) = (self.w * self.fine, self.h * self.fine);
        let clip = |v: f32, max: usize| (v * k).max(0.0).min(max as f32) as usize;
        for y in clip(lo.y, h)..clip(hi.y, h) {
            for x in clip(lo.x, w)..clip(hi.x, w) {
                let i = y * w + x;
                let p = vec2(x as f32 + 0.5, y as f32 + 0.5) / k;
                f(p, &mut self.px[i], &mut self.alpha[i]);
            }
        }
    }

    /// Рисует фигуру по функции расстояния; `paint` получает точку и глубину от края.
    pub fn shape(
        &mut self,
        lo: Vec2,
        hi: Vec2,
        sdf: impl Fn(Vec2) -> f32,
        paint: impl Fn(Vec2, f32, &mut Px),
    ) {
        let soft = 0.6 / self.fine as f32;
        self.each(lo, hi, |p, under, alpha| {
            let d = sdf(p);
            let cover = smoothstep(soft, -soft, d);
            if cover <= 0.0 {
                return;
            }
            let mut over = *under;
            paint(p, -d, &mut over);
            let total = cover + *alpha * (1.0 - cover);
            let t = cover / total;
            under.color = under.color.lerp(over.color, t);
            under.glow = under.glow.lerp(over.glow, t);
            under.height += (over.height - under.height) * t;
            under.gloss += (over.gloss - under.gloss) * t;
            *alpha = total;
        });
    }

    /// Вырезает отверстие.
    pub fn cut(&mut self, lo: Vec2, hi: Vec2, sdf: impl Fn(Vec2) -> f32) {
        let soft = 0.6 / self.fine as f32;
        self.each(lo, hi, |p, _, alpha| *alpha *= smoothstep(-soft, soft, sdf(p)));
    }

    /// Линия постоянной толщины с выпуклым профилем.
    pub fn line(&mut self, points: &[Vec2], r: f32, paint: impl Fn(Vec2, f32, &mut Px)) {
        let lo = points.iter().copied().fold(Vec2::MAX, Vec2::min) - r - 1.0;
        let hi = points.iter().copied().fold(Vec2::MIN, Vec2::max) + r + 1.0;
        self.shape(lo, hi, |p| polyline_distance(p, points) - r, paint);
    }

    /// Считает свет и уменьшает до размера картинки.
    pub fn render(&self, light: Vec3, ambient: f32) -> RgbaImage {
        let dir = light.normalize();
        let half = (dir + Vec3::Z).normalize();
        let (w, h, k) = (self.w * self.fine, self.h * self.fine, self.fine);
        let lit = |x: usize, y: usize| {
            let i = y * w + x;
            let px = &self.px[i];
            // За краем фигуры рельефа нет, перепад там считать нельзя.
            let at = |x: usize, y: usize| {
                let j = y.min(h - 1) * w + x.min(w - 1);
                if self.alpha[j] > 0.0 { self.px[j].height } else { px.height }
            };
            let dx = (at(x + 1, y) - at(x.saturating_sub(1), y)) * k as f32 * 0.5;
            let dy = (at(x, y + 1) - at(x, y.saturating_sub(1))) * k as f32 * 0.5;
            let n = vec3(-dx, -dy, 1.0).normalize();
            let diffuse = n.dot(dir).max(0.0) / dir.z;
            let shine = n.dot(half).max(0.0).powi(36) * px.gloss;
            px.color * (ambient + (1.0 - ambient) * diffuse) + Vec3::splat(shine) + px.glow
        };
        RgbaImage::from_fn(self.w as u32, self.h as u32, |x, y| {
            let (mut sum, mut alpha) = (Vec3::ZERO, 0.0);
            for sy in 0..k {
                for sx in 0..k {
                    let (fx, fy) = (x as usize * k + sx, y as usize * k + sy);
                    let a = self.alpha[fy * w + fx];
                    if a > 0.0 {
                        sum += lit(fx, fy) * a;
                        alpha += a;
                    }
                }
            }
            if alpha <= 0.0 {
                return Rgba([0; 4]);
            }
            let [r, g, b] = tone(sum / alpha);
            Rgba([r, g, b, (alpha / (k * k) as f32 * 255.0 + 0.5) as u8])
        })
    }
}

/// Скруглённый прямоугольник.
pub fn round_box(p: Vec2, lo: Vec2, hi: Vec2, r: f32) -> f32 {
    let q = (p - (lo + hi) * 0.5).abs() - (hi - lo) * 0.5 + r;
    q.max(Vec2::ZERO).length() + q.max_element().min(0.0) - r
}

/// Приближённое расстояние до эллипса; у края достаточно точное.
pub fn ellipse(p: Vec2, center: Vec2, radii: Vec2) -> f32 {
    let q = (p - center) / radii;
    let len = q.length();
    if len < 1e-4 {
        return -radii.min_element();
    }
    let slope = (q / radii).length() / len;
    (len - 1.0) / slope
}

/// Высота круглого валика на глубине `d` при радиусе скругления `r`.
pub fn dome(d: f32, r: f32) -> f32 {
    let t = (r - d.clamp(0.0, r)) / r;
    r * (1.0 - t * t).sqrt()
}
