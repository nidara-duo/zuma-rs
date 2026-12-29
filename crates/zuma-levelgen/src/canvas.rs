//! Холст с картой высот: рисуем цвет и рельеф, а свет считается в конце.

use glam::{Vec2, Vec3, vec2, vec3};
use image::{Rgb, RgbImage, Rgba, RgbaImage};

use crate::geom::{Track, segment_distance};

pub const W: usize = 1920;
pub const H: usize = 1080;
/// Пикселей холста на единицу симуляции (1280×720 — это 1.5, холст в 1.5 раза больше).
pub const SCALE: f32 = 2.25;
pub const OFFSET_X: f32 = 104.0;

const GROOVE: f32 = 17.5;

pub fn rgb(hex: u32) -> Vec3 {
    let c = |s: u32| ((hex >> s) & 255) as f32 / 255.0;
    // Считаем свет в линейном пространстве.
    vec3(c(16).powf(2.2), c(8).powf(2.2), c(0).powf(2.2))
}

pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ seed.wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

/// Гладкий шум 0..1.
pub fn noise(p: Vec2, seed: u32) -> f32 {
    let cell = p.floor();
    let f = p - cell;
    let u = f * f * (3.0 - 2.0 * f);
    let (x, y) = (cell.x as i32, cell.y as i32);
    let top = hash(x, y, seed) + (hash(x + 1, y, seed) - hash(x, y, seed)) * u.x;
    let bottom = hash(x, y + 1, seed) + (hash(x + 1, y + 1, seed) - hash(x, y + 1, seed)) * u.x;
    top + (bottom - top) * u.y
}

/// Россыпь круглых звёзд разной яркости.
pub fn stars(p: Vec2, cell: f32, seed: u32) -> f32 {
    let c = (p / cell).floor();
    let (x, y) = (c.x as i32, c.y as i32);
    let power = hash(x, y, seed).powi(5);
    let r = 0.45 + 0.75 * power;
    let at = (c + 0.15 + 0.7 * vec2(hash(x, y, seed + 1), hash(x, y, seed + 2))) * cell;
    (0.15 + power) * smoothstep(r + 0.35, r * 0.3, p.distance(at))
}

pub fn fbm(p: Vec2, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut p) = (0.0, 0.5, p);
    for o in 0..octaves {
        sum += noise(p, seed + o) * amp;
        amp *= 0.5;
        p = vec2(p.x * 1.6 - p.y * 1.2, p.x * 1.2 + p.y * 1.6);
    }
    sum / (1.0 - 0.5f32.powi(octaves as i32))
}

#[derive(Clone, Copy)]
pub struct Px {
    pub color: Vec3,
    pub height: f32,
    /// Собственное свечение, не зависит от света.
    pub glow: Vec3,
    pub gloss: f32,
}

pub struct Canvas {
    pub px: Vec<Px>,
    /// Расстояние до видимой части пути (в единицах симуляции).
    pub path_dist: Vec<f32>,
    rand: u32,
}

/// Цвета желоба и его бортика.
pub struct GrooveStyle {
    pub floor: Vec3,
    pub floor_mix: f32,
    pub rim: Vec3,
    pub rim_mix: f32,
    pub depth: f32,
    pub rim_height: f32,
    /// Второй цвет бортика — полосы леденца.
    pub stripes: Option<Vec3>,
}

impl Canvas {
    pub fn new(tracks: &[Track]) -> Self {
        let blank = Px { color: Vec3::ONE, height: 0.0, glow: Vec3::ZERO, gloss: 0.0 };
        let mut c = Self { px: vec![blank; W * H], path_dist: vec![1e6; W * H], rand: 12345 };
        for track in tracks {
            let visible = track
                .pts
                .iter()
                .enumerate()
                .filter(|(i, _)| i % 2 == 0 && !track.is_buried(*i))
                .map(|(_, &p)| p);
            for p in visible {
                c.near(p, 60.0, |i, q, c| {
                    c.path_dist[i] = c.path_dist[i].min(q.distance(p));
                });
            }
        }
        c
    }

    pub fn pos(i: usize) -> Vec2 {
        vec2((i % W) as f32 + 0.5, (i / W) as f32 + 0.5) / SCALE - vec2(OFFSET_X, 0.0)
    }

    /// Обходит пиксели рядом с точкой: (индекс, координата, холст).
    pub fn near(&mut self, p: Vec2, r: f32, mut f: impl FnMut(usize, Vec2, &mut Self)) {
        let lo = ((p - r + vec2(OFFSET_X, 0.0)) * SCALE).max(Vec2::ZERO);
        let hi = ((p + r + vec2(OFFSET_X, 0.0)) * SCALE).min(vec2(W as f32, H as f32));
        for y in lo.y as usize..hi.y.max(0.0) as usize {
            for x in lo.x as usize..hi.x.max(0.0) as usize {
                let i = y * W + x;
                f(i, Self::pos(i), self);
            }
        }
    }

    pub fn fill(&mut self, f: impl Fn(Vec2, &mut Px)) {
        for (i, px) in self.px.iter_mut().enumerate() {
            f(Self::pos(i), px);
        }
    }

    pub fn random(&mut self) -> f32 {
        self.rand = self.rand.wrapping_add(1);
        hash(self.rand as i32, 77, 5)
    }

    pub fn random_in(&mut self, lo: f32, hi: f32) -> f32 {
        lo + self.random() * (hi - lo)
    }

    /// Случайные места не ближе `clear` к пути, лягушке и друг к другу.
    pub fn scatter(&mut self, tries: usize, clear: f32, apart: f32, frog: Vec2) -> Vec<Vec2> {
        let mut out: Vec<Vec2> = Vec::new();
        for _ in 0..tries {
            let p = vec2(self.random_in(-100.0, 745.0), self.random_in(30.0, 470.0));
            let i = ((p.y * SCALE) as usize).min(H - 1) * W
                + (((p.x + OFFSET_X) * SCALE) as usize).min(W - 1);
            if self.path_dist[i] > clear
                && p.distance(frog) > 62.0 + clear * 0.5
                && out.iter().all(|q| q.distance(p) > apart)
            {
                out.push(p);
            }
        }
        out
    }

    /// Закрашивает фигуру, заданную функцией расстояния (отрицательно внутри).
    pub fn shape(
        &mut self,
        center: Vec2,
        reach: f32,
        sdf: impl Fn(Vec2) -> f32,
        paint: impl Fn(Vec2, f32, &mut Px),
    ) {
        self.near(center, reach, |i, q, c| {
            let d = sdf(q - center);
            let cover = smoothstep(0.35, -0.35, d);
            if cover > 0.0 {
                let mut over = c.px[i];
                paint(q - center, -d, &mut over);
                let under = &mut c.px[i];
                under.color = under.color.lerp(over.color, cover);
                under.height += (over.height - under.height) * cover;
                under.glow = under.glow.lerp(over.glow, cover);
                under.gloss += (over.gloss - under.gloss) * cover;
            }
        });
    }

    /// Мазок: отрезок переменной толщины с выпуклым рельефом.
    pub fn stroke(&mut self, a: Vec2, b: Vec2, r: (f32, f32), color: Vec3, bump: f32) {
        let reach = a.distance(b) * 0.5 + r.0.max(r.1) + 1.0;
        let mid = (a + b) * 0.5;
        self.shape(
            mid,
            reach,
            |q| {
                let p = q + mid;
                let t = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-6)).clamp(0.0, 1.0);
                segment_distance(p, a, b) - (r.0 + (r.1 - r.0) * t)
            },
            |_, depth, px| {
                px.color = color;
                px.height += bump * (1.0 - (-depth * 1.2).exp());
            },
        );
    }

    /// Мягкое свечение.
    pub fn glow(&mut self, p: Vec2, radius: f32, color: Vec3) {
        self.near(p, radius, |i, q, c| {
            let t = (1.0 - q.distance(p) / radius).max(0.0);
            c.px[i].glow += color * t * t * t;
        });
    }

    /// Лампочка гирлянды.
    pub fn bulb(&mut self, p: Vec2, r: f32, color: Vec3) {
        self.glow(p, r * 7.0, color * 0.55);
        self.shape(p, r + 1.0, |q| q.length() - r, |q, depth, px| {
            px.color = color;
            px.glow = color * (0.5 + 0.5 * (depth / r))
                + Vec3::splat(0.9) * smoothstep(r * 0.5, 0.0, (q + r * 0.35).length());
            px.height += depth;
        });
    }

    /// Еловая лапа вдоль отрезка.
    pub fn fir_branch(&mut self, a: Vec2, b: Vec2, needle: f32, snow: f32) {
        let dir = (b - a).normalize_or_zero();
        let count = (a.distance(b) * 1.6) as usize;
        self.stroke(a, b, (1.6, 0.8), rgb(0x4a3322), 1.5);
        for k in 0..count * 2 {
            let t = k as f32 / (count * 2) as f32;
            let base = a.lerp(b, t);
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let angle = side * self.random_in(0.45, 0.95);
            let len = needle * self.random_in(0.7, 1.1) * (1.0 - t * 0.45);
            let tip = base + Vec2::from_angle(angle).rotate(dir) * len;
            let shade = self.random();
            let green = rgb(0x0d3b1e).lerp(rgb(0x3f8a45), shade * shade);
            let color = if self.random() < snow { rgb(0xe8f2ff) } else { green };
            self.stroke(base, tip, (0.75, 0.3), color, 1.2);
        }
    }

    /// Снежинка из лучей с веточками.
    pub fn snowflake(&mut self, c: Vec2, r: f32, turn: f32, color: Vec3, bump: f32) {
        let w = (r * 0.055).max(0.5);
        for k in 0..6 {
            let d = Vec2::from_angle(turn + k as f32 * std::f32::consts::TAU / 6.0);
            self.stroke(c, c + d * r, (w, w * 0.7), color, bump);
            for (at, len) in [(0.45, 0.32), (0.7, 0.22)] {
                for side in [-1.0, 1.0] {
                    let from = c + d * r * at;
                    let to = from + Vec2::from_angle(side * 0.95).rotate(d) * r * len;
                    self.stroke(from, to, (w * 0.85, w * 0.6), color, bump);
                }
            }
        }
    }

    /// Нарисованная сбоку ёлочка.
    pub fn fir_tree(&mut self, base: Vec2, size: f32, snow: f32) {
        self.near(base, size * 0.7, |i, q, c| {
            // Мягкая тень на снегу.
            let d = (q - base - vec2(size * 0.12, 0.0)) / vec2(0.55, 0.2);
            c.px[i].color *= 1.0 - 0.45 * (1.0 - d.length() / size).max(0.0);
        });
        self.stroke(base, base - vec2(0.0, size * 0.3), (size * 0.06, size * 0.05), rgb(0x3b2618), 2.0);
        for tier in 0..5 {
            let t = tier as f32 / 5.0;
            let y = base.y - size * (0.18 + t * 0.78);
            let half = size * 0.44 * (1.0 - t * 0.82);
            let rows = (half * 2.2) as i32 + 5;
            for k in -rows..=rows {
                let x = k as f32 / rows as f32;
                let from = vec2(base.x + x * half * 0.35, y - size * 0.13);
                let droop = size * (0.10 + 0.05 * (1.0 - x * x));
                let to = vec2(base.x + x * half, y + droop - size * 0.05 + self.random() * 2.0);
                let lit = 0.35 - x * 0.35 + self.random() * 0.4;
                let green = rgb(0x0a2f1c).lerp(rgb(0x3d8a4e), lit.clamp(0.0, 1.0));
                self.stroke(from, to, (size * 0.018 + 0.4, 0.5), green, 0.8);
                if self.random() < snow {
                    let tip = from.lerp(to, 0.55);
                    self.stroke(tip, to, (size * 0.014 + 0.4, 0.5), rgb(0xeef6ff), 1.0);
                }
            }
        }
    }

    /// Вырезает желоб вдоль путей.
    pub fn carve(&mut self, tracks: &[Track], style: &GrooveStyle) {
        let mut nearest = vec![(1e6f32, 0u32, 0u8); W * H];
        for (t, track) in tracks.iter().enumerate() {
            for (k, &p) in track.pts.iter().enumerate() {
                if track.is_buried(k) {
                    continue;
                }
                self.near(p, 32.0, |i, q, _| {
                    let d = q.distance(p);
                    if d < nearest[i].0 {
                        nearest[i] = (d, k as u32, t as u8);
                    }
                });
            }
        }
        for (i, &(d, k, t)) in nearest.iter().enumerate() {
            if d > 31.0 {
                continue;
            }
            let track = &tracks[t as usize];
            let px = &mut self.px[i];
            let trough = 1.0 - smoothstep(GROOVE - 7.0, GROOVE, d);
            let rim = (-((d - GROOVE - 3.0) / 2.4).powi(2)).exp();
            // Перед устьем туннеля желоб темнеет.
            let mouth = track
                .tunnels
                .iter()
                .map(|&(a, b)| {
                    let k = k as f32;
                    (a as f32 - k).max(k - b as f32)
                })
                .fold(1e6, f32::min);
            let dark = smoothstep(26.0, 2.0, mouth) * smoothstep(GROOVE + 1.0, GROOVE - 3.0, d);
            let mut rim_color = style.rim;
            if let Some(second) = style.stripes {
                let q = Self::pos(i);
                let side = (q - track.pts[k as usize])
                    .perp_dot(track.pts[(k as usize + 1).min(track.pts.len() - 1)] - track.pts[k as usize]);
                let phase = (k as f32 + side.signum() * d * 0.9) / 15.0;
                let s = smoothstep(0.42, 0.5, (phase.fract() - 0.5).abs() * 2.0 * 0.5 + 0.25);
                rim_color = rim_color.lerp(second, s);
            }
            let rim_cover = smoothstep(GROOVE - 1.0, GROOVE + 0.6, d)
                * smoothstep(GROOVE + 6.4, GROOVE + 5.2, d);
            px.color = px.color.lerp(style.floor, trough * style.floor_mix);
            px.color = px.color.lerp(rim_color, rim_cover * style.rim_mix);
            px.color *= 1.0 - 0.92 * dark;
            px.glow *= (1.0 - trough * 0.9) * (1.0 - dark);
            // Рельеф фона внутри желоба сглаживаем.
            px.height = px.height * (1.0 - trough * 0.85) - style.depth * trough
                + style.rim_height * rim;
            px.gloss = px.gloss.max(rim_cover * 0.35) * (1.0 - trough * 0.6);
        }
    }

    /// Освещение и перевод в обычную картинку.
    pub fn render(&self, light: Vec3, ambient: Vec3, vignette: f32) -> RgbImage {
        let blurred = blur(&self.px.iter().map(|p| p.height).collect::<Vec<_>>(), 14);
        let dir = vec3(-0.5, -0.62, 0.6).normalize();
        let half = (dir + Vec3::Z).normalize();
        RgbImage::from_fn(W as u32, H as u32, |x, y| {
            let (x, y) = (x as usize, y as usize);
            let at = |x: usize, y: usize| self.px[y.min(H - 1) * W + x.min(W - 1)].height;
            let i = y * W + x;
            let px = &self.px[i];
            let dx = at(x + 1, y) - at(x.saturating_sub(1), y);
            let dy = at(x, y + 1) - at(x, y.saturating_sub(1));
            let n = vec3(-dx, -dy, 1.6).normalize();
            let diffuse = n.dot(dir).max(0.0) / dir.z;
            let occlusion = (1.0 - (blurred[i] - px.height).max(0.0) * 0.075).clamp(0.3, 1.0);
            let spec = n.dot(half).max(0.0).powi(40) * px.gloss;
            let d = (Self::pos(i) - vec2(322.0, 240.0)) / vec2(427.0, 240.0);
            let edge = 1.0 - vignette * smoothstep(0.55, 1.5, d.length());
            let c = (px.color * (ambient + light * diffuse) * occlusion + Vec3::splat(spec)) * edge
                + px.glow;
            Rgb(tone(c))
        })
    }
}

/// Мягкое ограничение ярких мест и гамма.
pub fn tone(c: Vec3) -> [u8; 3] {
    let soft = |v: f32| if v > 0.8 { 0.8 + 0.2 * (1.0 - (-(v - 0.8) / 0.2).exp()) } else { v };
    [c.x, c.y, c.z].map(|v| (soft(v.max(0.0)).powf(1.0 / 2.2) * 255.0 + 0.5) as u8)
}

/// Быстрое размытие: два прохода скользящего среднего по каждой оси.
fn blur(src: &[f32], r: usize) -> Vec<f32> {
    let mut data = src.to_vec();
    let mut line = Vec::new();
    for _ in 0..2 {
        for (count, len, step, stride) in [(H, W, W, 1), (W, H, 1, W)] {
            for l in 0..count {
                line.clear();
                line.extend((0..len).map(|k| data[l * step + k * stride]));
                let get = |k: isize| line[k.clamp(0, len as isize - 1) as usize];
                let mut sum: f32 = (-(r as isize)..=r as isize).map(get).sum();
                for k in 0..len {
                    data[l * step + k * stride] = sum / (2 * r + 1) as f32;
                    sum += get((k + r + 1) as isize) - get(k as isize - r as isize);
                }
            }
        }
    }
    data
}

/// Слой перекрытий: куски готового фона поверх подземных участков пути.
/// `cover` задаёт точную форму перекрытия (лента, шарф), если она есть.
pub fn top_layer(
    bg: &RgbImage,
    tracks: &[Track],
    cover: Option<&dyn Fn(Vec2) -> f32>,
) -> RgbaImage {
    let mut alpha = vec![0.0f32; W * H];
    let mut scratch = Canvas { px: Vec::new(), path_dist: Vec::new(), rand: 0 };
    for track in tracks {
        for &(a, b) in &track.tunnels {
            let (start, end) = (track.pts[a], track.pts[b]);
            let start_dir = track.pts[(a + 3).min(b)] - start;
            let end_dir = end - track.pts[b.saturating_sub(3).max(a)];
            for k in (a..=b).step_by(2) {
                let p = track.pts[k];
                scratch.near(p, 22.0, |i, q, _| {
                    // Устья срезаем ровно поперёк пути.
                    let before = (q - start).dot(start_dir) < 0.0 && q.distance(start) < 24.0;
                    let after = (q - end).dot(end_dir) > 0.0 && q.distance(end) < 24.0;
                    if !before && !after {
                        alpha[i] = alpha[i].max(smoothstep(20.5, 19.0, q.distance(p)));
                    }
                });
            }
        }
    }
    if let Some(cover) = cover {
        for (i, a) in alpha.iter_mut().enumerate() {
            *a = cover(Canvas::pos(i));
        }
    }
    RgbaImage::from_fn(W as u32, H as u32, |x, y| {
        let a = alpha[y as usize * W + x as usize];
        let c = bg.get_pixel(x, y).0;
        if a <= 0.0 { Rgba([0; 4]) } else { Rgba([c[0], c[1], c[2], (a * 255.0) as u8]) }
    })
}
