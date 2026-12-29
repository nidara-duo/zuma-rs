//! Собственные спрайты: шары, лягушка, монета, череп, рамка экрана и меню.
//! Места кадров в атласах те же, что ждёт игра, а рисунки целиком наши.

use std::f32::consts::{PI, TAU};
use std::fs;
use std::path::Path;

use glam::{Vec2, Vec3, vec2, vec3};
use image::{Rgba, RgbaImage, imageops};

use crate::Result;
use crate::canvas::{Px, fbm, noise, rgb, smoothstep, tone};
use crate::geom::{polyline_distance, segment_distance};
use crate::relief::{Relief, dome, ellipse, round_box};

/// Кадров качения у каждого цвета; столько же ждёт `zuma-app`.
const FRAMES: [u32; 6] = [47, 50, 50, 50, 50, 50];
/// Синий, зелёный, жёлтый, красный, лиловый, костяной.
const PAINT: [u32; 6] = [0x1c62ff, 0x12a832, 0xffbe08, 0xe31c14, 0xb034ea, 0xe6d6bc];
/// Спрайты поворачиваются вместе с лягушкой и шарами, поэтому свет почти лобовой.
const FRONT: Vec3 = vec3(-0.30, -0.42, 0.86);

const STONE_DARK: u32 = 0x6d5638;
const STONE_LIGHT: u32 = 0xd9bf8e;
const GOLD_DARK: u32 = 0x7a4a08;
const GOLD_LIGHT: u32 = 0xffd25e;
const JADE_DARK: u32 = 0x07503f;
const JADE_LIGHT: u32 = 0x2fbf83;

pub fn build(dir: &Path) -> Result<()> {
    let images = dir.join("images");
    fs::create_dir_all(&images)?;
    type Sheet = (&'static str, fn() -> RgbaImage);
    let sheets: [Sheet; 4] =
        [("gameobjects", objects), ("frog", frog), ("gameinterface", hud), ("menu", menu)];
    std::thread::scope(|s| {
        let jobs = sheets.map(|(name, draw)| {
            let path = images.join(format!("{name}.png"));
            s.spawn(move || draw().save(path))
        });
        jobs.into_iter().try_for_each(|j| j.join().map_err(|_| "сбой при рисовании атласа")?.map_err(Into::into))
    })
}

/// Рисует картинку по функции «точка в пикселях → цвет и непрозрачность».
fn plot(w: u32, h: u32, f: impl Fn(Vec2) -> (Vec3, f32)) -> RgbaImage {
    const N: u32 = 4;
    RgbaImage::from_fn(w, h, |x, y| {
        let (mut sum, mut alpha) = (Vec3::ZERO, 0.0);
        for s in 0..N * N {
            let sub = vec2((s % N) as f32 + 0.5, (s / N) as f32 + 0.5) / N as f32;
            let (c, a) = f(vec2(x as f32, y as f32) + sub);
            sum += c * a;
            alpha += a;
        }
        if alpha <= 0.0 {
            return Rgba([0; 4]);
        }
        let [r, g, b] = tone(sum / alpha);
        Rgba([r, g, b, (alpha / (N * N) as f32 * 255.0 + 0.5) as u8])
    })
}

fn put(sheet: &mut RgbaImage, img: &RgbaImage, x: u32, y: u32) {
    imageops::replace(sheet, img, i64::from(x), i64::from(y));
}

// ------------------------------------------------------------------ резьба

/// 0 на линии, 1 вне её.
fn groove(d: f32, width: f32) -> f32 {
    smoothstep(width * 0.45, width, d.abs())
}

/// Резной узор внутри круга радиуса 1: 1 — поверхность, 0 — дно резьбы.
pub fn carving(kind: usize, p: Vec2) -> f32 {
    let r = p.length();
    if r > 1.0 {
        return 1.0;
    }
    let a = p.to_angle();
    let m = vec2(p.x.abs(), p.y);
    match kind {
        // Водоворот.
        0 => {
            let coil = r / 0.30 - a / TAU;
            let line = groove((coil - coil.round()) * 0.30, 0.105);
            if r < 0.86 { line } else { groove(r - 0.90, 0.09) }
        }
        // Лист с прожилками.
        1 => {
            let half = 0.60 * (p.y * PI * 0.5 / 0.96).cos().max(0.0);
            let edge = groove(m.x - half, 0.10);
            let vein = ((p.y + m.x * 0.75) / 0.33).fract();
            let vein = groove((vein - vein.round()) * 0.33, 0.075);
            let inner = groove(m.x, 0.075).min(vein);
            if m.x < half { edge.min(inner) } else { edge }
        }
        // Солнце.
        2 => {
            let sector = (a / TAU * 8.0).rem_euclid(1.0) - 0.5;
            let ray = sector.abs() * 2.0 < (0.98 - r) / 0.42;
            let face = groove(r - 0.40, 0.09).min(groove(r - 0.14, 0.08));
            if r < 0.47 {
                face
            } else {
                let side = (sector.abs() * 2.0 - (0.98 - r) / 0.42) * 0.3;
                if ray { smoothstep(0.0, -0.05, side) } else { 0.0 }
            }
        }
        // След ягуара.
        3 => {
            let pad = ellipse(p, vec2(0.0, 0.30), vec2(0.47, 0.36));
            let inner = ellipse(m, vec2(0.19, -0.52), vec2(0.17, 0.22));
            let outer = ellipse(m, vec2(0.58, -0.20), vec2(0.17, 0.22));
            let paw = pad.min(inner).min(outer);
            if r < 0.93 { smoothstep(0.03, -0.05, paw) } else { 1.0 }
        }
        // Глаз.
        4 => {
            let lid = p.y.abs() - 0.58 * (1.0 - (p.x / 0.97).powi(2)).max(0.0);
            let iris = groove(r - 0.36, 0.09);
            let pupil = smoothstep(0.10, 0.17, r);
            let brow = groove(p.y.abs() - 0.80 + 0.35 * p.x * p.x, 0.08);
            groove(lid * 0.8, 0.10).min(iris).min(pupil).min(brow)
        }
        // Ступенчатый завиток.
        _ => {
            let path = [
                vec2(-0.66, 0.66), vec2(-0.66, -0.62), vec2(0.62, -0.62), vec2(0.62, 0.50),
                vec2(-0.26, 0.50), vec2(-0.26, -0.22), vec2(0.24, -0.22), vec2(0.24, 0.14),
            ];
            groove(polyline_distance(p, &path), 0.125)
        }
    }
}

/// Резьба на поверхности шара: вдоль качения узор повторяется через пол-оборота.
fn ball_carving(color: usize, q: Vec2, phase: f32) -> f32 {
    let z = (1.0 - q.length_squared()).max(0.0).sqrt();
    let along = (q.y.atan2(z) - phase * PI + PI * 0.5).rem_euclid(PI) - PI * 0.5;
    let side = q.x.clamp(-1.0, 1.0).asin();
    let at = vec2(side, along * side.cos());
    let ring = groove(side.abs() - 1.12, 0.10);
    let studs = groove(vec2(at.x.abs() - 0.62, (PI * 0.5 - along.abs()) * side.cos()).length() - 0.15, 0.08);
    carving(color, at).min(ring).min(studs)
}

fn ball(color: usize, phase: f32) -> RgbaImage {
    let base = rgb(PAINT[color]);
    plot(48, 48, |p| {
        let q = (p - 24.0) / 23.5;
        let r2 = q.length_squared();
        if r2 >= 1.0 {
            return (Vec3::ZERO, 0.0);
        }
        let z = (1.0 - r2).sqrt();
        let h = |q: Vec2| ball_carving(color, q, phase);
        const E: f32 = 0.022;
        let slope = vec2(h(q + vec2(E, 0.0)) - h(q - vec2(E, 0.0)), h(q + vec2(0.0, E)) - h(q - vec2(0.0, E)));
        let n = (vec3(q.x, q.y, z) - (slope / (2.0 * E) * 0.055 * z).extend(0.0)).normalize();
        let light = FRONT.normalize();
        let diffuse = n.dot(light).max(0.0);
        let shine = n.dot((light + Vec3::Z).normalize()).max(0.0).powi(34);
        let albedo = (base * 0.13).lerp(base, h(q));
        let edge = 0.30 + 0.70 * z.powf(0.7);
        // Отсвет снизу, чтобы тёмный край не сливался с желобом.
        let bounce = (0.35 - n.dot(light)).max(0.0) * 0.35;
        (albedo * ((0.22 + 1.02 * diffuse) * edge + bounce) + Vec3::splat(shine * 0.55), 1.0)
    })
}

// ------------------------------------------------------------------ бонусы

/// Значок бонуса; отрицательно внутри. Спрайт смотрит вправо — туда катится шар.
fn power_icon(row: usize, p: Vec2) -> f32 {
    match row {
        // Прицел: кольцо, точка и четыре риски.
        0 => {
            let ring = (p.length() - 0.42).abs() - 0.075;
            let q = p.abs();
            let tick = segment_distance(vec2(q.max_element(), q.min_element()), vec2(0.40, 0.0), vec2(0.70, 0.0));
            ring.min(tick - 0.07).min(p.length() - 0.13)
        }
        // Две стрелки.
        1 => {
            let arrow = |c: f32| (p.x - c + p.y.abs() * 0.85).abs() * 0.76 - 0.105;
            arrow(0.02).min(arrow(0.44)).max(p.y.abs() - 0.52)
        }
        // Бомба: колючая звезда.
        2 => p.length() - 0.50 - 0.13 * (p.to_angle() * 8.0).cos(),
        // Песочные часы.
        _ => {
            let glass = (p.x.abs() - 0.07 - p.y.abs() * 0.78).max(p.y.abs() - 0.52);
            let caps = (vec2(p.x.abs() - 0.52, (p.y.abs() - 0.56).abs() - 0.075)).max_element();
            glass.min(caps)
        }
    }
}

fn power_ball(row: usize, color: usize) -> RgbaImage {
    let base = rgb(PAINT[color]);
    plot(48, 48, |p| {
        let q = (p - 24.0) / 23.5;
        let r2 = q.length_squared();
        if r2 >= 1.0 {
            return (Vec3::ZERO, 0.0);
        }
        let z = (1.0 - r2).sqrt();
        let light = FRONT.normalize();
        let n = vec3(q.x, q.y, z);
        let lit = 0.30 + 0.95 * n.dot(light).max(0.0);
        let icon = power_icon(row, q);
        let rim = groove(r2.sqrt() - 0.83, 0.07);
        let mut c = base.lerp(Vec3::ONE, 0.10) * lit * (0.35 + 0.65 * rim);
        if row == 2 {
            c = c.lerp(rgb(0x120c10) * (0.6 + lit), smoothstep(0.03, -0.03, icon));
            let ember = smoothstep(0.30, 0.0, q.length());
            c += rgb(0xffa030) * ember * 1.4;
        } else {
            c *= 0.35 + 0.65 * smoothstep(0.0, 0.14, icon);
            c = c.lerp(Vec3::splat(0.95) * (0.55 + 0.45 * lit), smoothstep(0.03, -0.03, icon));
        }
        let shine = n.dot((light + Vec3::Z).normalize()).max(0.0).powi(40);
        (c + Vec3::splat(shine * 0.5), 1.0)
    })
}

fn power_shine(row: usize) -> RgbaImage {
    plot(48, 48, |p| {
        let q = (p - 24.0) / 23.5;
        let d = if row == 2 { q.length() - 0.22 } else { power_icon(row, q) };
        (Vec3::ONE, smoothstep(0.09, -0.05, d))
    })
}

// ------------------------------------------------------------------ монета, взрывы, череп

/// Монета со спиралью, `turn` — угол поворота вокруг вертикали.
fn coin(turn: f32) -> RgbaImage {
    const R: f32 = 24.0;
    let (wide, edge) = (turn.sin().abs().max(0.02), turn.cos());
    plot(54, 54, |p| {
        let q = p - 27.0;
        // Толщина ребра видна сбоку.
        let shift = 3.2 * edge;
        let face = vec2((q.x - shift) / wide, q.y) / R;
        let back = vec2((q.x + shift) / wide, q.y) / R;
        let gold = |k: f32| rgb(GOLD_DARK).lerp(rgb(GOLD_LIGHT), k);
        if face.length() < 1.0 {
            let h = |v: Vec2| groove(v.length() - 0.84, 0.10).min(if v.length() < 0.74 { carving(0, v / 0.74) } else { 1.0 });
            const E: f32 = 0.03;
            let gx = h(face + vec2(E, 0.0)) - h(face - vec2(E, 0.0));
            let gy = h(face + vec2(0.0, E)) - h(face - vec2(0.0, E));
            let lit = 0.55 - 0.30 * (gx + gy) + 0.45 * h(face) - 0.25 * (face.x + face.y);
            let glint = smoothstep(0.25, 0.0, (face.x + face.y * 0.6 - edge * 2.2).abs());
            return (gold(lit.clamp(0.0, 1.0)) + Vec3::splat(0.25 * glint), 1.0);
        }
        let between = (q.y / R).abs() < 1.0 && {
            let half = (1.0 - (q.y / R).powi(2)).sqrt() * wide * R;
            q.x.abs() < half + shift.abs()
        };
        if back.length() < 1.0 || between {
            let ribs = 0.35 + 0.25 * (q.y * 1.9).sin();
            return (gold(ribs), 1.0);
        }
        (Vec3::ZERO, 0.0)
    })
}

struct Shard {
    dir: Vec2,
    speed: f32,
    size: f32,
    spin: f32,
    shade: f32,
}

/// Осколки лопнувшего шара; белые, игра красит их в цвет шара.
fn shatter(frame: u32) -> RgbaImage {
    let t = (frame as f32 + 1.0) / 16.0;
    let rnd = |i: u32, k: u32| noise(vec2(i as f32 * 3.7 + 0.5, k as f32 * 5.3 + 0.5) * 2.0, 301).clamp(0.0, 1.0);
    let shards: Vec<Shard> = (0..64)
        .map(|i| Shard {
            dir: Vec2::from_angle(i as f32 * 2.399_963),
            speed: 0.22 + 0.78 * ((i as f32 + 0.5) / 64.0).sqrt() * (0.7 + 0.3 * rnd(i, 1)),
            size: 2.2 + 3.4 * rnd(i, 2),
            spin: rnd(i, 3) * 9.0,
            shade: 0.35 + 0.65 * rnd(i, 4),
        })
        .collect();
    let spread = 10.0 + 42.0 * (1.0 - (1.0 - t).powf(2.4));
    let fade = 1.0 - t.powf(1.8);
    plot(105, 120, |p| {
        let q = p - vec2(52.5, 60.0);
        let mut out = (Vec3::ONE, 0.75 * smoothstep(spread * 0.9, 0.0, q.length()) * (1.0 - t * 1.6).max(0.0));
        for s in &shards {
            let local = Vec2::from_angle(-s.spin * (0.4 + t)).rotate(q - s.dir * s.speed * spread);
            let size = s.size * (1.0 - 0.55 * t);
            let d = (local.x.abs() * 0.8 + local.y.abs()).max(local.x.abs()) - size;
            if d < 0.0 {
                let lit = s.shade * (0.75 + 0.25 * smoothstep(-size, size, -local.y - local.x));
                out = (Vec3::splat(lit), fade);
            }
        }
        out
    })
}

fn fireball(frame: u32) -> RgbaImage {
    let t = frame as f32 / 17.0;
    let r = 14.0 + 34.0 * (1.0 - (1.0 - t).powi(3));
    plot(100, 130, |p| {
        let q = p - vec2(50.0, 65.0);
        let swirl = fbm(q / 15.0 + vec2(t * 1.5, -t * 2.6), 4, 311);
        let body = 1.0 - q.length() / r + (swirl - 0.5) * 1.1;
        let edge = smoothstep(48.0, 34.0, q.length());
        let heat = (body * 1.5 + 0.55 - t * 1.25).clamp(0.0, 1.2);
        let fire = if heat > 0.62 {
            rgb(0xffb030).lerp(rgb(0xfff6d0), ((heat - 0.62) / 0.4).min(1.0))
        } else {
            rgb(0x4a1c10).lerp(rgb(0xffb030), heat / 0.62)
        };
        (fire, smoothstep(0.02, 0.38, body) * edge * (1.0 - t).powf(0.7))
    })
}

fn gold_px(p: Vec2, seed: u32, px: &mut Px) {
    px.color = rgb(0x9a6410).lerp(rgb(0xf2bb42), fbm(p / 9.0, 3, seed));
    px.gloss = 0.45;
}

/// Золотое солнце вокруг ямы, в которую скатываются шары.
fn pit() -> RgbaImage {
    let c = Vec2::splat(66.0);
    let mut s = Relief::new(132, 132, 3);
    let (lo, hi) = (Vec2::ZERO, Vec2::splat(132.0));
    let rays = |p: Vec2| {
        let q = p - c;
        let turn = (q.to_angle() / TAU * 12.0).rem_euclid(1.0) - 0.5;
        let long = ((q.to_angle() / TAU * 12.0).floor() as i32).rem_euclid(2) == 0;
        let tip = if long { 64.0 } else { 55.0 };
        // Языки пламени слегка изогнуты.
        let bend = turn + 0.10 * ((q.length() - 40.0) / 10.0).sin();
        (q.length() - tip + bend.abs() * 2.0 * (tip - 38.0)) * 0.62
    };
    s.shape(lo, hi, rays, |p, d, px| {
        gold_px(p, 321, px);
        px.height = 2.0 + (d * 0.9).min(5.0);
    });
    s.shape(lo, hi, |p| p.distance(c) - 43.0, |p, d, px| {
        gold_px(p, 323, px);
        let bead = (((p - c).to_angle() / TAU * 28.0).fract().abs() - 0.5).abs() * 2.0;
        px.height = 7.0 + dome(d, 4.0) + 1.6 * smoothstep(0.7, 0.2, bead) * smoothstep(1.0, 3.0, d);
        px.color *= 0.75 + 0.25 * smoothstep(0.9, 0.3, bead);
    });
    s.shape(lo, hi, |p| p.distance(c) - 34.5, |_, d, px| {
        px.color = rgb(0x1a0d06).lerp(Vec3::ZERO, smoothstep(0.0, 9.0, d));
        px.height = 0.0;
        px.gloss = 0.0;
    });
    s.render(FRONT, 0.35)
}

/// Золотая маска-череп: створки расходятся вверх и вниз.
fn skull(open: f32) -> RgbaImage {
    let c = Vec2::splat(66.0);
    let gap = open * 36.0;
    let mut s = Relief::new(132, 132, 3);
    let (lo, hi) = (Vec2::splat(28.0), Vec2::splat(104.0));
    const SPLIT: f32 = 11.0;
    for upper in [true, false] {
        let shift = vec2(0.0, if upper { -gap } else { gap });
        let sdf = |p: Vec2| {
            let q = p - c - shift;
            // Зубцы двух половин заходят друг за друга.
            let teeth = SPLIT + 2.2 * (q.x * 0.62).cos().signum() * smoothstep(22.0, 20.0, q.x.abs());
            let side = if upper { q.y - teeth } else { teeth - q.y };
            (q.length() - 33.5).max(side + 0.5).max(p.distance(c) - 34.0)
        };
        s.shape(lo, hi, sdf, |p, d, px| {
            let q = p - c - shift;
            let m = vec2(q.x.abs(), q.y);
            gold_px(q, 331, px);
            let eye = ellipse(m, vec2(12.5, -7.0), vec2(8.0, 7.2));
            let pupil = m.distance(vec2(12.5, -7.0)) - 2.6;
            let nose = (m.x * 1.5 - (q.y - 0.5) * 0.9).max(q.y - 6.0);
            let brow = segment_distance(m, vec2(4.0, -17.0), vec2(20.0, -20.0)) - 1.3;
            let mark = ellipse(q, vec2(0.0, -23.0), vec2(4.2, 4.2)).abs() - 1.1;
            let tooth = ((q.x / 6.4).rem_euclid(1.0) - 0.5).abs() * 6.4;
            let jaw = smoothstep(9.0, 7.0, (q.y - SPLIT).abs()) * smoothstep(22.0, 20.0, m.x);
            let dark = smoothstep(0.8, -0.8, eye) * smoothstep(-0.6, 0.6, pupil);
            let dark = dark.max(smoothstep(0.7, -0.7, nose));
            let line = smoothstep(0.7, -0.5, brow.min(mark)).max(jaw * smoothstep(2.4, 3.1, tooth) * 0.9);
            px.height = 6.0 + dome(d, 5.0) + 9.0 * (1.0 - q.length_squared() / 1200.0) - 5.0 * dark - 2.0 * line;
            px.color = px.color.lerp(rgb(0x1c0e04), dark).lerp(rgb(0x5a3508), line * 0.85);
            px.gloss *= 1.0 - dark;
        });
    }
    s.render(FRONT, 0.35)
}

fn objects() -> RgbaImage {
    let mut sheet = RgbaImage::new(762, 2673);
    let columns: Vec<Vec<RgbaImage>> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..6)
            .map(|c| s.spawn(move || (0..FRAMES[c]).map(|f| ball(c, f as f32 / FRAMES[c] as f32)).collect()))
            .collect();
        jobs.into_iter().map(|j| j.join().expect("поток рисования")).collect()
    });
    for (c, frames) in columns.iter().enumerate() {
        for (f, img) in frames.iter().enumerate() {
            put(&mut sheet, img, 48 * c as u32, 48 * f as u32);
        }
    }
    for row in 0..4 {
        let y = 2400 + 48 * row as u32;
        for color in 0..6 {
            put(&mut sheet, &power_ball(row, color), 48 * color as u32, y);
        }
        put(&mut sheet, &power_shine(row), 288, y);
    }
    for f in 0..30 {
        put(&mut sheet, &coin(f as f32 / 30.0 * PI), 340, 54 * f);
    }
    for f in 0..16 {
        put(&mut sheet, &shatter(f), 395, 120 * f);
    }
    for f in 0..18 {
        put(&mut sheet, &fireball(f), 528, 130 * f);
    }
    put(&mut sheet, &pit(), 629, 0);
    for f in 0..12 {
        put(&mut sheet, &skull(f as f32 / 11.0), 629, 132 * (f + 1));
    }
    // Тень шара.
    let shadow = plot(48, 50, |p| (Vec3::ZERO, smoothstep(24.0, 17.0, p.distance(vec2(24.0, 25.0)))));
    put(&mut sheet, &shadow, 134, 2595);
    sheet
}

// ------------------------------------------------------------------ лягушка

/// Кожа: нефрит с пятнами.
fn skin(q: Vec2, lift: f32, px: &mut Px) {
    let spots = smoothstep(0.56, 0.64, fbm(q / 11.0 + 7.0, 3, 341));
    px.color = rgb(JADE_DARK).lerp(rgb(JADE_LIGHT), lift).lerp(rgb(0x0b6a52), spots * 0.55);
    px.gloss = 0.22;
}

fn limb(s: &mut Relief, o: Vec2, bones: &[Vec2], toes: &[Vec2], r: f32) {
    for side in [1.0, -1.0] {
        let at = |v: &Vec2| o + vec2(v.x * side, v.y);
        let ankle = at(&bones[bones.len() - 1]);
        for t in toes {
            let tip = at(t);
            s.line(&[ankle, tip], 2.9, |p, d, px| {
                skin(p - o, 0.75, px);
                px.height = dome(d, 2.9);
            });
            s.shape(tip - 5.0, tip + 5.0, |p| p.distance(tip) - 4.0, |p, d, px| {
                skin(p - o, 0.95, px);
                px.height = 1.0 + dome(d, 4.0);
            });
        }
        let line: Vec<Vec2> = bones.iter().map(at).collect();
        s.line(&line, r, |p, d, px| {
            skin(p - o, 0.35 + 0.4 * d / r, px);
            px.height = 2.0 + dome(d, r);
        });
    }
}

fn frog_body(s: &mut Relief, o: Vec2) {
    let (lo, hi) = (o - 81.0, o + 81.0);
    let hind = [vec2(28.0, -34.0), vec2(56.0, -48.0), vec2(66.0, -28.0)];
    limb(s, o, &hind, &[vec2(76.0, -20.0), vec2(69.0, -13.0), vec2(59.0, -15.0)], 11.5);
    let front = [vec2(32.0, 12.0), vec2(56.0, 24.0), vec2(56.0, 42.0)];
    limb(s, o, &front, &[vec2(67.0, 49.0), vec2(58.0, 57.0), vec2(48.0, 52.0)], 10.0);
    s.shape(lo, hi, |p| ellipse(p - o, vec2(0.0, -14.0), vec2(47.0, 53.0)), |p, d, px| {
        skin(p - o, 0.3, px);
        px.height = 4.0 + dome(d, 20.0);
    });
    // Нижняя челюсть со светлой губой и открытая пасть.
    s.shape(lo, hi, |p| ellipse(p - o, vec2(0.0, 23.0), vec2(47.0, 36.0)), |p, d, px| {
        skin(p - o, 0.9, px);
        px.color = px.color.lerp(rgb(0xd8e8a0), smoothstep(9.0, 4.0, d) * 0.75);
        px.height = 6.0 + dome(d, 8.0);
    });
    s.shape(lo, hi, |p| ellipse(p - o, vec2(0.0, 25.0), vec2(37.0, 26.5)), |p, d, px| {
        let deep = smoothstep(0.0, 14.0, d);
        px.color = rgb(0x8a2030).lerp(rgb(0x1c0408), deep) * (0.8 + 0.3 * noise((p - o) / 4.0, 343));
        px.height = 6.0 - 5.0 * deep;
        px.gloss = 0.0;
    });
}

/// Верх головы, под который уходит заряженный шар. `lid`: 0 — глаза открыты, 1 — закрыты.
fn frog_top(s: &mut Relief, o: Vec2, lid: f32) {
    let (lo, hi) = (o - 81.0, o + 81.0);
    let gem = vec2(0.0, -40.0);
    let spiral: Vec<Vec2> = (0..60)
        .map(|k| {
            let t = k as f32 / 59.0;
            vec2(25.0, -28.0) + Vec2::from_angle(-2.4 + t * 9.5) * (15.0 * (1.0 - t * 0.85))
        })
        .collect();
    let head = |p: Vec2| {
        let q = p - o;
        let back = ellipse(q, vec2(0.0, -14.0), vec2(48.0, 54.0));
        let brow = ellipse(vec2(q.x.abs(), q.y), vec2(27.0, 3.0), vec2(21.0, 19.0));
        let snout = ellipse(q, vec2(0.0, 6.0), vec2(43.0, 21.0));
        back.max(q.y - 14.0).min(brow).min(snout)
    };
    s.shape(lo, hi, head, |p, d, px| {
        let q = p - o;
        let m = vec2(q.x.abs(), q.y);
        skin(q, 0.35 + 0.45 * smoothstep(0.0, 26.0, d), px);
        px.color = px.color.lerp(rgb(0xd8e8a0), smoothstep(12.0, 26.0, q.y) * 0.65);
        px.height = 12.0 + dome(d, 24.0) * 0.8;
        // Золотая инкрустация: завитки, хребет и точки.
        let spine = segment_distance(q, vec2(0.0, -22.0), vec2(0.0, 2.0)) - 1.5;
        let curl = polyline_distance(m, &spiral) - 1.55;
        let dots = (0..5)
            .map(|k| m.distance(vec2(9.0 + 3.0 * k as f32, -58.0 + 2.2 * (k * k) as f32 * 0.6)) - 1.7)
            .fold(f32::MAX, f32::min);
        let inlay = smoothstep(0.6, -0.4, spine.min(curl).min(dots)) * smoothstep(2.0, 4.0, d);
        px.color = px.color.lerp(rgb(0xf0b83c), inlay);
        px.height += 1.4 * inlay;
        px.gloss += 0.35 * inlay;
        // Ноздри и складка губы.
        let nostril = smoothstep(2.0, 0.8, m.distance(vec2(6.5, 17.5)));
        px.color *= 1.0 - 0.85 * nostril;
        px.height -= 2.0 * nostril;
        px.color *= 0.62 + 0.38 * smoothstep(0.0, 3.0, d);
    });
    // Оправа самоцвета и отверстие под него.
    let g = o + gem;
    s.shape(g - 18.0, g + 18.0, |p| p.distance(g) - 16.0, |p, d, px| {
        gold_px(p - o, 345, px);
        px.height = 30.0 + dome(d, 2.8);
    });
    s.cut(g - 13.0, g + 13.0, |p| p.distance(g) - 11.0);
    for side in [-1.0, 1.0] {
        let eye = o + vec2(27.0 * side, 3.0);
        s.shape(eye - 18.0, eye + 18.0, |p| p.distance(eye) - 15.5, |p, d, px| {
            skin(p - o, 0.55, px);
            px.height = 32.0 + dome(d, 5.0);
        });
        s.shape(eye - 14.0, eye + 14.0, |p| p.distance(eye) - 12.0, |p, d, px| {
            let q = p - eye;
            let pupil = ellipse(q, vec2(0.0, 2.6), vec2(6.6, 4.0));
            let ring = smoothstep(1.0, 11.0, d);
            px.color = rgb(0xb85c08).lerp(rgb(0xffe060), ring);
            px.color = px.color.lerp(rgb(0x080604), smoothstep(0.5, -0.5, pupil));
            px.height = 34.0 + dome(d, 11.0) * 0.7;
            px.gloss = 0.6;
            px.glow = Vec3::splat(0.85 * smoothstep(2.8, 1.4, q.distance(vec2(-3.6, -3.4))));
        });
        if lid > 0.0 {
            let edge = -12.0 + 24.0 * lid;
            let sdf = |p: Vec2| (p.distance(eye) - 12.6).max((p.y - eye.y - edge) * 0.9 - (p.x - eye.x).powi(2) * 0.012);
            s.shape(eye - 14.0, eye + 14.0, sdf, |p, d, px| {
                skin(p - o, 0.8, px);
                px.color *= 0.55 + 0.45 * smoothstep(0.0, 2.0, d);
                px.height = 38.0 + dome(p.distance(eye).mul_add(-1.0, 12.6), 9.0) * 0.8;
                px.glow = Vec3::ZERO;
            });
        }
    }
}

fn frog() -> RgbaImage {
    let mut s = Relief::new(324, 648, 3);
    let cell = |x: f32, y: f32| vec2(81.0 + 162.0 * x, 81.0 + 162.0 * y);
    frog_body(&mut s, cell(0.0, 0.0));
    for (row, lid) in [(1.0, 0.0), (2.0, 0.5), (3.0, 1.0)] {
        frog_top(&mut s, cell(0.0, row), lid);
    }
    let t = cell(1.0, 0.0);
    s.line(&[t + vec2(0.0, -26.0), t + vec2(0.0, 31.0)], 15.0, |p, d, px| {
        let q = p - t;
        let mid = smoothstep(2.4, 0.4, q.x.abs()) * smoothstep(34.0, 20.0, q.y);
        px.color = rgb(0xa02848).lerp(rgb(0xff8a9a), smoothstep(0.0, 9.0, d));
        px.color *= (1.0 - 0.4 * mid) * (0.9 + 0.2 * noise(q / 2.2, 347));
        px.height = dome(d, 12.0) - 2.0 * mid;
        px.gloss = 0.35;
    });
    // Каменный круг, на котором сидит лягушка.
    let c = cell(1.0, 1.0);
    s.shape(c - 81.0, c + 81.0, |p| p.distance(c) - 79.0, |p, d, px| {
        let q = p - c;
        let r = q.length();
        let grain = fbm(q / 9.0, 4, 349);
        px.color = rgb(STONE_DARK).lerp(rgb(STONE_LIGHT), 0.25 + 0.6 * grain);
        let turn = (q.to_angle() / TAU * 20.0).rem_euclid(1.0) - 0.5;
        let tooth = (r - 73.0 + turn.abs() * 2.0 * 13.0).max(60.0 - r);
        let carved = smoothstep(0.7, -0.7, tooth).max(1.0 - groove(r - 56.5, 2.4)).max(1.0 - groove(r - 75.0, 1.8));
        px.color = px.color.lerp(rgb(0x0d5a54), smoothstep(0.7, -0.7, tooth) * 0.85);
        px.color *= 1.0 - 0.35 * carved;
        px.height = dome(d, 5.0) - 2.2 * carved + grain * 1.6;
        px.color *= 0.55 + 0.45 * smoothstep(20.0, 62.0, r);
        px.gloss = 0.06;
    });
    let mut sheet = s.render(FRONT, 0.34);
    for (i, paint) in PAINT.into_iter().enumerate() {
        let gem = plot(15, 15, |p| {
            let q = (p - 7.5) / 7.5;
            let lit = 1.05 - 0.45 * q.length();
            let shine = smoothstep(0.42, 0.0, q.distance(vec2(-0.32, -0.36)));
            (rgb(paint) * lit + Vec3::splat(shine * 0.8), 1.0)
        });
        put(&mut sheet, &gem, 234 + 15 * i as u32, 633);
    }
    sheet
}

// ------------------------------------------------------------------ рамка экрана

fn sandstone(p: Vec2, seed: u32, px: &mut Px) -> f32 {
    let grain = fbm(p / 7.0, 4, seed);
    let tint = fbm(p / 70.0, 3, seed + 7);
    px.color = rgb(STONE_DARK).lerp(rgb(STONE_LIGHT), 0.15 + 0.55 * tint + 0.30 * grain);
    px.gloss = 0.05;
    grain
}

/// Окошко, утопленное в камень.
struct Well {
    lo: Vec2,
    hi: Vec2,
    r: f32,
    /// Толщина оправы.
    rim: f32,
    color: u32,
}

fn hud() -> RgbaImage {
    const TOP: f32 = 56.0;
    let well = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32, rim: f32, color: u32| Well {
        lo: vec2(x0, y0 + TOP),
        hi: vec2(x1, y1 + TOP),
        r,
        rim,
        color,
    };
    let wells = [
        well(36.0, 3.0, 158.0, 41.0, 7.0, 8.0, 0x06302c),
        well(411.0, 2.0, 507.0, 31.0, 14.0, 7.0, 0x5a1408),
        well(568.0, 2.0, 712.0, 31.0, 6.0, 7.0, 0x070a12),
        well(771.0, 2.0, 869.0, 30.0, 13.0, 7.0, 0x2a0c06),
        well(1122.0, 2.0, 1250.0, 40.0, 9.0, 8.0, 0x06302c),
    ];
    let boxes = |p: Vec2| {
        wells.iter().map(|w| round_box(p, w.lo - w.rim, w.hi + w.rim, w.r + w.rim)).fold(f32::MAX, f32::min)
    };
    let window = |p: Vec2| -round_box(p, vec2(18.0, 24.0 + TOP), vec2(1262.0, 703.0 + TOP), 20.0);
    let (lo, hi) = (vec2(0.0, TOP), vec2(1280.0, 720.0 + TOP));
    let mut s = Relief::new(1280, 776, 2);
    s.shape(lo, hi, |p| window(p).min(boxes(p)), |p, d, px| {
        let grain = sandstone(p, 351, px);
        let q = p - vec2(0.0, TOP);
        // Орнамент: треугольники на балке, бусины с чёрточками по остальным сторонам.
        let clear = smoothstep(2.0, 6.0, boxes(p));
        let (mark, jade) = if q.y < 24.0 {
            let u = ((q.x - 20.0) / 26.0).rem_euclid(1.0) - 0.5;
            let flip = if ((q.x - 20.0) / 26.0).floor() as i32 % 2 == 0 { 1.0 } else { -1.0 };
            let v = (q.y - 11.5) * flip;
            let tri = (u.abs() * 26.0 * 0.85 + v * 0.6 - 4.6).max(-v - 6.5);
            (smoothstep(0.7, -0.7, tri), flip > 0.0)
        } else {
            let (along, across) = if q.y > 703.0 {
                (q.x, q.y - 711.5)
            } else {
                (q.y, if q.x < 640.0 { q.x - 9.0 } else { q.x - 1271.0 })
            };
            let u = ((along / 24.0).rem_euclid(1.0) - 0.5) * 24.0;
            let bead = vec2(u, across).length() - 3.9;
            let dash = (12.0 - u.abs() - 1.1).max(across.abs() - 4.6);
            (smoothstep(0.6, -0.6, bead.min(dash)), bead < dash)
        };
        let mark = mark * clear;
        px.color = px.color.lerp(if jade { rgb(0x0f6e62) } else { rgb(0x4a3620) }, mark * 0.85);
        px.height = 1.5 * d.clamp(0.0, 3.0) + grain * 1.2 - 1.6 * mark;
        px.color *= 0.72 + 0.28 * smoothstep(0.0, 3.0, d);
    });
    // Угловые камни с завитками.
    for (i, at) in [(17.0, 17.0), (1263.0, 17.0), (17.0, 703.0), (1263.0, 703.0)].into_iter().enumerate() {
        let c = vec2(at.0, at.1 + TOP);
        s.shape(c - 18.0, c + 18.0, |p| round_box(p, c - 17.0, c + 17.0, 5.0), |p, d, px| {
            sandstone(p, 355, px);
            let q = (p - c) / 13.0 * vec2(if i % 2 == 0 { 1.0 } else { -1.0 }, 1.0);
            let h = carving(0, q);
            px.color = px.color.lerp(rgb(0x4a3620), (1.0 - h) * 0.8);
            px.height = 4.0 + 1.4 * d.min(3.0) + 1.6 * h;
        });
    }
    for w in &wells {
        // Выше рамки в атласе лежат полоски шкалы, на них оправа заходить не должна.
        s.shape((w.lo - w.rim).max(lo), w.hi + w.rim, |p| round_box(p, w.lo - w.rim, w.hi + w.rim, w.r + w.rim), |p, d, px| {
            sandstone(p, 357, px);
            px.color *= 1.12;
            px.height = 4.0 + dome(d, w.rim * 0.6) * 1.1;
            // Золотая кромка вокруг окошка.
            let lip = smoothstep(1.4, 0.6, (d - w.rim + 1.4).abs());
            px.color = px.color.lerp(rgb(0xe0a93a), lip * 0.9);
            px.gloss = 0.05 + 0.4 * lip;
        });
        s.shape(w.lo, w.hi, |p| round_box(p, w.lo, w.hi, w.r), |_, d, px| {
            px.color = rgb(w.color) * (0.45 + 0.75 * smoothstep(0.0, 9.0, d));
            px.height = 0.0;
            px.gloss = 0.0;
        });
    }
    // Мягкая тень рамки на поле.
    s.each(lo, hi, |p, px, alpha| {
        let d = window(p).min(boxes(p - vec2(0.0, 3.0)) * 1.2).max(0.0);
        let shade = 0.62 * (-d / 9.0).exp();
        if *alpha < 1.0 && shade > 0.004 {
            let total = *alpha + shade * (1.0 - *alpha);
            px.color *= *alpha / total;
            *alpha = total;
        }
    });
    // Полоски шкалы: зелёная — цель достигнута, золотая — ещё нет.
    for (y, dark, light) in [(1.0, 0x04603c, 0x3cf0a0), (28.0, 0x9a5200, 0xffc52e)] {
        let (a, b) = (vec2(774.0, y), vec2(866.0, y + 25.0));
        s.shape(a, b, |p| round_box(p, a, b, 12.0), |p, d, px| {
            let v = (p.y - y) / 25.0;
            px.color = rgb(dark).lerp(rgb(light), smoothstep(0.0, 9.0, d));
            px.glow = Vec3::splat(0.40 * smoothstep(0.13, 0.0, (v - 0.26).abs()) * smoothstep(5.0, 10.0, d));
            px.height = dome(d, 12.0) * 0.4;
        });
    }
    // Значок жизни.
    let c = vec2(60.5, 36.0);
    let parts = |p: Vec2| {
        let m = vec2((p.x - c.x).abs(), p.y - c.y);
        let body = ellipse(m, vec2(0.0, 2.0), vec2(9.5, 11.0));
        let eye = m.distance(vec2(6.5, -9.0)) - 4.4;
        let hind = polyline_distance(m, &[vec2(5.0, 8.0), vec2(14.0, 5.0), vec2(15.5, 13.5)]) - 2.5;
        let front = polyline_distance(m, &[vec2(6.0, -2.0), vec2(14.0, -5.0), vec2(15.5, -11.0)]) - 2.2;
        body.min(eye).min(hind).min(front)
    };
    s.shape(c - 20.0, c + 20.0, parts, |p, d, px| {
        let m = vec2((p.x - c.x).abs(), p.y - c.y);
        px.color = rgb(0x0b7a48).lerp(rgb(0x7dff9a), smoothstep(0.0, 6.0, d));
        px.color = px.color.lerp(rgb(0x04180c), smoothstep(2.2, 1.4, m.distance(vec2(6.8, -9.6))));
        px.height = dome(d, 6.0);
    });
    s.render(vec3(-0.45, -0.60, 0.70), 0.42)
}

// ------------------------------------------------------------------ меню

/// Кнопка-самоцвет в золотой оправе; середина одинакова по ширине, её растягивают.
fn gem_button(s: &mut Relief, x: f32, dark: u32, light: u32, sunk: bool) {
    let (a, b) = (vec2(x, 532.0), vec2(x + 160.0, 590.0));
    s.shape(a, b, |p| round_box(p, a, b, 17.0), |p, d, px| {
        let v = (p.y - a.y) / 58.0;
        px.color = rgb(0xa8741c).lerp(rgb(0xf6cf6a), 0.75 - 0.6 * v);
        px.height = dome(d, 4.0) * 1.2 - 1.6 * smoothstep(5.0, 8.0, d);
        px.color *= 0.55 + 0.45 * smoothstep(0.0, 1.6, d);
        px.gloss = 0.35;
    });
    let (a, b) = (a + 8.0, b - 8.0);
    s.shape(a, b, |p| round_box(p, a, b, 11.0), |p, d, px| {
        let v = (p.y - a.y) / 42.0;
        let body = smoothstep(0.0, 11.0, d);
        px.color = rgb(dark).lerp(rgb(light), body * (0.55 + 0.45 * (1.0 - v)));
        px.color *= if sunk { 0.72 } else { 0.35 + 0.65 * smoothstep(0.0, 2.0, d) };
        let shine = smoothstep(0.30, 0.10, v) * smoothstep(3.0, 6.0, d);
        px.glow = Vec3::splat(if sunk { 0.05 } else { 0.16 } * shine);
        px.height = 0.0;
        px.gloss = 0.0;
    });
}

fn menu() -> RgbaImage {
    let mut s = Relief::new(544, 600, 3);
    // Панель: каменный бордюр и тёмное сукно. Прямые участки повторяются с шагом
    // 95 (по ширине) и 96 (по высоте), поэтому рисунок подогнан под этот период.
    let (a, b) = (vec2(17.0, 0.0), vec2(359.0, 347.0));
    let edge = |p: Vec2| (p - a).min(b - p);
    s.shape(a, b, |p| round_box(p, a, b, 6.0), |p, d, px| {
        let e = edge(p);
        // Вдоль какой стороны идём и где стык плит.
        let across = e.min_element();
        let along = if e.y < e.x { (p.x - 101.0) / 23.75 } else { (p.y - 119.0) / 24.0 };
        let u = (along.rem_euclid(1.0) - 0.5).abs() * 24.0;
        let period = if e.y < e.x { vec2(along.rem_euclid(4.0) * 24.0, across) } else { vec2(across, along.rem_euclid(4.0) * 24.0) };
        let grain = fbm(period / 6.0, 3, 361) * smoothstep(0.0, 6.0, (period.max_element() - 48.0).abs().min(40.0));
        px.color = rgb(STONE_DARK).lerp(rgb(STONE_LIGHT), 0.55 + 0.30 * grain);
        let seam = smoothstep(12.0, 10.6, u);
        px.height = 1.3 * d.min(3.0) + 2.4 * seam + grain;
        px.color *= 0.55 + 0.45 * seam;
        // Нефритовая вставка в каждой плите.
        let stud = vec2((along.rem_euclid(1.0) - 0.5) * 24.0, across - 12.5);
        let stud = stud.x.abs() + stud.y.abs() - 5.0;
        px.color = px.color.lerp(rgb(0x118070), smoothstep(0.6, -0.6, stud) * 0.9);
        px.height -= 1.2 * smoothstep(0.8, -0.8, stud);
        px.gloss = 0.05;
    });
    let (ia, ib) = (a + 26.0, b - 26.0);
    s.shape(ia, ib, |p| round_box(p, ia, ib, 7.0), |p, d, px| {
        let weave = 0.5 + 0.5 * (p.x * 2.1).sin() * (p.y * 2.1).sin();
        let shade = smoothstep(-2.0, 24.0, d);
        px.color = rgb(0x0b2c33).lerp(rgb(0x1a5a60), shade * 0.85) * (0.96 + 0.08 * weave * smoothstep(24.0, 20.0, d));
        px.color = px.color.lerp(rgb(0xe0a93a), smoothstep(1.2, 0.5, (d - 4.5).abs()) * 0.8);
        px.height = 0.0;
        px.gloss = 0.0;
    });
    // Угловые медальоны ровно 52×52 — совпадают с угловой нарезкой 9-slice,
    // поэтому рядом с углами не остаётся обрезанных долек кирпичей.
    for corner in [vec2(17.0, 0.0), vec2(307.0, 0.0), vec2(17.0, 295.0), vec2(307.0, 295.0)] {
        let (a, b) = (corner, corner + 52.0);
        let c = (a + b) * 0.5;
        s.shape(a, b, |p| round_box(p, a, b, 8.0), |p, d, px| {
            sandstone(p, 363, px);
            px.color *= 1.08;
            let q = (p - c) / 19.0;
            let h = carving(2, q).min(groove(q.length() - 1.08, 0.10));
            px.color = px.color.lerp(rgb(0x3a2810), (1.0 - h) * 0.8);
            px.height = 5.0 + 1.5 * d.min(4.0) + 2.0 * h;
            px.color *= 0.6 + 0.4 * smoothstep(0.0, 2.0, d);
        });
    }
    // Ползунок: каменный желоб и нефритовый жук-бегунок.
    let (a, b) = (vec2(7.0, 366.0), vec2(305.0, 404.0));
    s.shape(a, b, |p| round_box(p, a, b, 10.0), |p, d, px| {
        let v = (p.y - a.y) / 38.0;
        px.color = rgb(STONE_DARK).lerp(rgb(STONE_LIGHT), 0.8 - 0.4 * v) * (0.6 + 0.4 * smoothstep(0.0, 2.0, d));
        px.height = dome(d, 4.0);
    });
    let (a, b) = (vec2(18.0, 378.0), vec2(294.0, 392.0));
    s.shape(a, b, |p| round_box(p, a, b, 7.0), |_, d, px| {
        px.color = rgb(0x061416) * (0.5 + 0.5 * smoothstep(0.0, 4.0, d));
        px.height = 0.0;
    });
    let c = vec2(36.0, 435.0);
    s.shape(c - 26.0, c + 26.0, |p| ellipse(p, c, vec2(23.0, 16.5)), |p, d, px| {
        let q = p - c;
        px.color = rgb(0xa8741c).lerp(rgb(0xffdc7a), 0.6 - q.y / 34.0);
        px.height = dome(d, 5.0);
        px.gloss = 0.4;
    });
    s.shape(c - 26.0, c + 26.0, |p| ellipse(p, c, vec2(17.5, 11.5)), |p, d, px| {
        let q = p - c;
        let wing = groove(q.x, 1.2).min(groove(q.y + 5.0 - q.x.abs() * 0.12, 1.2));
        px.color = rgb(0x04604e).lerp(rgb(0x3ce0b0), smoothstep(0.0, 9.0, d)) * (0.4 + 0.6 * wing);
        px.height = 2.0 + dome(d, 10.0) * 0.6;
        px.gloss = 0.4;
    });
    // Флажки: включён и выключен.
    for (x, on) in [(9.0, true), (84.0, false)] {
        let c = vec2(x + 31.0, 491.0);
        s.shape(c - 28.0, c + 28.0, |p| p.distance(c) - 25.0, |p, d, px| {
            px.color = rgb(0xa8741c).lerp(rgb(0xf6cf6a), 0.55 - (p.y - c.y) / 60.0);
            px.height = dome(d, 4.0);
            px.gloss = 0.35;
        });
        s.shape(c - 28.0, c + 28.0, |p| p.distance(c) - 17.5, |_, d, px| {
            let (dark, light) = if on { (0x9a4a00, 0xffb62e) } else { (0x052a26, 0x0e5a50) };
            px.color = rgb(dark).lerp(rgb(light), smoothstep(0.0, 12.0, d));
            px.height = 0.0;
            px.gloss = 0.1;
        });
        if on {
            let tick = [c + vec2(-8.0, 0.0), c + vec2(-2.0, 7.0), c + vec2(9.0, -8.0)];
            s.line(&tick, 3.2, |_, d, px| {
                px.color = rgb(0xfff8e0);
                px.height = 3.0 + dome(d, 3.2);
            });
        }
    }
    gem_button(&mut s, 17.0, 0x044a3c, 0x1fae7e, false);
    gem_button(&mut s, 197.0, 0x8a3a00, 0xf59a1e, false);
    gem_button(&mut s, 377.0, 0x7a3200, 0xe08a18, true);
    s.render(vec3(-0.45, -0.60, 0.70), 0.42)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Узор обязан сойтись через полный цикл кадров, иначе шар при качении дёрнется.
    #[test]
    fn rolling_pattern_is_seamless() {
        for color in 0..6 {
            for q in [vec2(0.1, 0.2), vec2(-0.5, 0.4), vec2(0.3, -0.7), vec2(0.8, 0.0)] {
                let gap = ball_carving(color, q, 0.0) - ball_carving(color, q, 1.0);
                assert!(gap.abs() < 1e-2, "цвет {color}, точка {q}: {gap}");
            }
        }
    }

    #[test]
    fn icons_fit_inside_the_ball() {
        for row in 0..4 {
            for k in 0..64 {
                let p = Vec2::from_angle(k as f32 / 64.0 * TAU) * 0.86;
                assert!(power_icon(row, p) > 0.0, "значок {row} вылезает за шар");
            }
        }
    }
}
