//! Фон меню и мелкие спрайты: снежинка, свечение, шапка для лягушки, иконка.

use std::f32::consts::TAU;
use std::fs;
use std::path::Path;

use glam::{Vec2, Vec3, vec2, vec3};
use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};

use crate::canvas::{Canvas, fbm, noise, rgb, smoothstep, stars};
use crate::geom::segment_distance;
use crate::{Result, save_jpeg};

pub fn build(dir: &Path) -> Result<()> {
    let images = dir.join("images");
    fs::create_dir_all(&images)?;
    save_jpeg(&menu(), &images.join("menu.jpg"), 92)?;
    flake().save(images.join("flake.png"))?;
    glow().save(images.join("glow.png"))?;
    hat().save(images.join("hat.png"))?;
    let icon = icon();
    icon.save(images.join("icon.png"))?;
    fs::write(images.join("icon.ico"), ico(&icon)?)?;
    Ok(())
}

/// Зимняя деревня ночью: небо, луна, холмы, ёлки и тёплые окна.
fn menu() -> image::RgbImage {
    let mut c = Canvas::new(&[]);
    let moon = vec2(610.0, 86.0);
    c.fill(|p, px| {
        let t = (p.y / 330.0).clamp(0.0, 1.0);
        let haze = fbm(vec2(p.x / 150.0, p.y / 60.0), 5, 201);
        px.color = Vec3::ZERO;
        px.glow = rgb(0x070f33).lerp(rgb(0x3a4f9a), t * t) + rgb(0x8a78c8) * haze * haze * 0.20 * t;
        px.glow += Vec3::splat(stars(p, 12.0, 203) * (1.0 - t));
        let d = p.distance(moon);
        px.glow += rgb(0xcfdcff) * (0.35 * (-d / 70.0).exp());
        let face = smoothstep(34.0, 33.0, d);
        let craters = 0.82 + 0.25 * fbm(p / 13.0, 3, 207);
        px.glow = px.glow.lerp(rgb(0xf7f3dc) * craters, face);
    });
    // Холмы от дальних к ближним.
    let hills = [
        (268.0, 26.0, 170.0, 0x4c63ac, 0x6f86cc),
        (318.0, 24.0, 120.0, 0x6d86c8, 0xa3b8ec),
        (376.0, 20.0, 150.0, 0x93aade, 0xdbe6ff),
    ];
    for (n, (base, amp, wave, low, high)) in hills.into_iter().enumerate() {
        let seed = 211 + n as u32 * 10;
        let ridge = move |x: f32| base - amp * (x / wave + n as f32 * 1.7).sin() - 16.0 * fbm(vec2(x / 60.0, 0.0), 3, seed);
        c.fill(|p, px| {
            let d = p.y - ridge(p.x);
            let cover = smoothstep(-0.4, 0.4, d);
            let soft = fbm(p / vec2(60.0, 24.0), 4, seed + 3);
            let lit = smoothstep(90.0, 0.0, d) * 0.6 + soft * 0.4;
            px.glow = px.glow.lerp(rgb(low).lerp(rgb(high), lit) * 0.62, cover);
            px.height = px.height * (1.0 - cover) + soft * 6.0 * cover;
        });
        let count = 26 - n * 8;
        for k in 0..count {
            let x = -104.0 + 853.0 * (k as f32 + c.random()) / count as f32;
            let size = (20.0 + 22.0 * n as f32) * c.random_in(0.75, 1.25);
            let middle = (150.0..500.0).contains(&x) && n == 2;
            if !middle {
                night_tree(&mut c, vec2(x, ridge(x) + 6.0), size, 0.35 + 0.22 * n as f32);
            }
        }
        if n == 1 {
            for (x, s) in [(40.0, 1.0), (118.0, 0.8), (520.0, 0.9), (596.0, 1.1), (668.0, 0.8)] {
                house(&mut c, vec2(x, ridge(x) + 8.0), s);
            }
        }
    }
    c.render(Vec3::ONE, Vec3::ONE, 0.0)
}

fn night_tree(c: &mut Canvas, base: Vec2, size: f32, light: f32) {
    c.shape(
        base - vec2(0.0, size * 0.5),
        size * 0.7,
        |q| {
            // Три яруса треугольников.
            let y = q.y + size * 0.5;
            let mut d = f32::MAX;
            for (top, bottom, half) in [(0.0, 0.42, 0.18), (0.2, 0.7, 0.27), (0.42, 1.0, 0.36)] {
                let t = (y / size - top) / (bottom - top);
                let edge = q.x.abs() - half * size * t.clamp(0.0, 1.0);
                d = d.min(edge.max((y / size - bottom) * size).max((top - y / size) * size));
            }
            d
        },
        |q, d, px| {
            let snow = noise((q + base) / vec2(size * 0.13, size * 0.05), 231);
            let side = smoothstep(0.2, -0.3, q.x / size);
            let color = rgb(0x0b2a33).lerp(rgb(0x2f6b66), side * 0.7);
            let white = smoothstep(0.55, 0.75, snow + side * 0.12) * smoothstep(0.0, 2.0, d + 1.0);
            px.glow = color.lerp(rgb(0xdfeaff), white) * light;
            px.color = Vec3::ZERO;
        },
    );
}

fn house(c: &mut Canvas, base: Vec2, s: f32) {
    let wall = vec2(17.0, 10.0) * s;
    let mid = base - vec2(0.0, wall.y);
    c.shape(mid, 40.0 * s, |q| (q.abs() - wall).max_element(), |_, _, px| {
        px.glow = rgb(0x3a2430) * 0.5;
        px.color = Vec3::ZERO;
    });
    let eave = mid - vec2(0.0, wall.y);
    c.shape(
        eave,
        40.0 * s,
        |q| (q.x.abs() * 0.62 - q.y - 14.0 * s).max(q.y - 1.0 * s) * 0.8,
        |_, _, px| {
            px.glow = rgb(0xdde8ff) * 0.62;
            px.color = Vec3::ZERO;
        },
    );
    for x in [-8.0, 7.0] {
        let w = mid + vec2(x * s, 0.5 * s);
        c.glow(w, 34.0 * s, rgb(0xffa040) * 0.55);
        c.shape(w, 8.0 * s, |q| (q.abs() - vec2(3.4, 4.0) * s).max_element(), |q, _, px| {
            let frame = q.x.abs() < 0.5 * s || q.y.abs() < 0.5 * s;
            px.glow = if frame { rgb(0x6a3a10) } else { rgb(0xffd070) };
            px.color = Vec3::ZERO;
        });
    }
}

/// Рисует спрайт с четырёхкратным сглаживанием; координаты −1..1.
fn sprite(size: u32, f: impl Fn(Vec2) -> (Vec3, f32)) -> RgbaImage {
    let big = size * 4;
    RgbaImage::from_fn(size, size, |x, y| {
        let mut sum = Vec3::ZERO;
        let mut alpha = 0.0;
        for sy in 0..4 {
            for sx in 0..4 {
                let p = vec2((x * 4 + sx) as f32 + 0.5, (y * 4 + sy) as f32 + 0.5);
                let (c, a) = f(p / big as f32 * 2.0 - 1.0);
                sum += c * a;
                alpha += a;
            }
        }
        let c = if alpha > 0.0 { sum / alpha } else { Vec3::ZERO };
        let to8 = |v: f32| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
        Rgba([to8(c.x), to8(c.y), to8(c.z), (alpha / 16.0 * 255.0) as u8])
    })
}

fn flake() -> RgbaImage {
    sprite(64, |p| {
        let mut d = f32::MAX;
        for k in 0..6 {
            let dir = Vec2::from_angle(k as f32 / 6.0 * TAU + TAU / 12.0);
            d = d.min(segment_distance(p, Vec2::ZERO, dir * 0.9) - 0.05);
            for (at, len) in [(0.42, 0.3), (0.66, 0.2)] {
                for side in [-1.0, 1.0] {
                    let to = dir * at + Vec2::from_angle(side * 0.95).rotate(dir) * len;
                    d = d.min(segment_distance(p, dir * at, to) - 0.045);
                }
            }
        }
        (Vec3::ONE, smoothstep(0.03, -0.03, d))
    })
}

fn glow() -> RgbaImage {
    sprite(64, |p| {
        let t = (1.0 - p.length()).max(0.0);
        (Vec3::ONE, t * t)
    })
}

/// Шапка Деда Мороза, вид сверху; мех внизу, помпон свешивается вправо.
fn hat() -> RgbaImage {
    sprite(192, |p| {
        let pom = p - vec2(0.62, -0.42);
        if pom.length() < 0.2 {
            let lit = 1.0 - 0.45 * (pom + 0.08).length() / 0.2;
            let fluff = noise(p * 22.0, 243);
            return (Vec3::splat(0.75 + 0.3 * fluff) * lit, 1.0);
        }
        let brim = vec2(p.x * 0.95, (p.y - 0.42 - 0.12 * p.x * p.x) * 3.4);
        if brim.length() < 0.8 + 0.03 * noise(p * 16.0, 245) {
            let fluff = noise(p * 18.0, 241);
            let shade = 0.95 - 0.35 * smoothstep(-0.4, 0.8, brim.y);
            return (Vec3::splat(0.72 + 0.3 * fluff) * shade, 1.0);
        }
        // Колпак: дуга от меха к помпону, сужается к концу.
        let mut best = (f32::MAX, 0.0);
        for k in 0..40 {
            let t = k as f32 / 39.0;
            let (a, b, c) = (vec2(-0.02, 0.36), vec2(-0.12, -0.95), vec2(0.62, -0.42));
            let q = a.lerp(b, t).lerp(b.lerp(c, t), t);
            let d = p.distance(q) - (0.66 - 0.54 * t.powf(0.8));
            if d < best.0 {
                best = (d, t);
            }
        }
        if best.0 < 0.0 && p.y < 0.5 {
            let fold = 0.85 + 0.15 * (best.1 * 14.0 + p.x * 5.0).sin();
            let lit = smoothstep(0.0, -0.3, best.0) * fold;
            return (rgb(0x6a0410).lerp(rgb(0xf0243a), lit), 1.0);
        }
        (Vec3::ZERO, 0.0)
    })
}

/// Красный ёлочный шар с золотой шапочкой.
fn icon() -> RgbaImage {
    sprite(256, |p| {
        let q = p - vec2(0.0, 0.14);
        let r = 0.8;
        if q.length() < r {
            let n = q / r;
            let z = (1.0 - n.length_squared()).sqrt();
            let lit = vec3(n.x, n.y, z).dot(vec3(-0.45, -0.5, 0.74)).max(0.0);
            let mut color = rgb(0x4a0210).lerp(rgb(0xff2d40), lit);
            let zig = 0.2 + 0.1 * (((n.x + 1.0) * 4.0).fract() - 0.5).abs() * 2.0;
            if n.y.abs() < zig && n.y.abs() > zig - 0.06 {
                color = rgb(0xffcf55) * (0.4 + 0.8 * lit);
            }
            let shine = smoothstep(0.3, 0.0, (n - vec2(-0.42, -0.45)).length());
            return (color + Vec3::splat(shine * 0.75), 1.0);
        }
        if p.x.abs() < 0.16 && (-0.82..-0.6).contains(&p.y) {
            return (rgb(0xffcf55) * (1.0 - 2.5 * (p.x + 0.05).abs()), 1.0);
        }
        let ring = ((p - vec2(0.0, -0.87)).length() - 0.09).abs();
        (rgb(0xe0a830), if ring < 0.028 { 1.0 } else { 0.0 })
    })
}

/// Контейнер ICO с PNG внутри: Windows понимает его начиная с Vista.
fn ico(icon: &RgbaImage) -> Result<Vec<u8>> {
    let sizes = [16u32, 32, 48, 256];
    let mut images = Vec::new();
    for size in sizes {
        let small = imageops::resize(icon, size, size, FilterType::Lanczos3);
        let mut png = std::io::Cursor::new(Vec::new());
        small.write_to(&mut png, image::ImageFormat::Png)?;
        images.push(png.into_inner());
    }
    let mut out = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (size, png) in sizes.iter().zip(&images) {
        // 256 записывается нулём.
        out.extend_from_slice(&[*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    out.extend(images.into_iter().flatten());
    Ok(out)
}
