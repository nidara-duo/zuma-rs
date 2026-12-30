//! «Храм лягушки»: шестнадцать собственных карт в духе каменных храмов
//! и таблица сложности для кампании и «Игры на рекорд».

use std::f32::consts::TAU;
use std::fmt::Write as _;

use glam::{Vec2, Vec3, vec2, vec3};

use crate::Result;
use crate::atlas::carving;
use crate::canvas::{Canvas, GrooveStyle, fbm, noise, rgb, smoothstep, stars};
use crate::geom::*;
use crate::levels::{Level, coin, fill_shape, groove, rim_line, soft_shadow};

const CENTER: Vec2 = vec2(322.0, 248.0);
const GOLD: u32 = 0xe8b84a;
const DAY: (Vec3, Vec3) = (vec3(0.88, 0.80, 0.66), vec3(0.24, 0.23, 0.26));
const SHADE: (Vec3, Vec3) = (vec3(0.80, 0.80, 0.70), vec3(0.22, 0.26, 0.26));
const NIGHT: (Vec3, Vec3) = (vec3(0.62, 0.70, 0.86), vec3(0.20, 0.23, 0.36));

pub fn all() -> Vec<Level> {
    vec![
        snail(),
        horseshoe(),
        stream(),
        eye(),
        steps(),
        petals(),
        vines(),
        lake(),
        pillars(),
        cross(),
        sun_disc(),
        wings(),
        inside_out(),
        pyramid(),
        whirlpool(),
        eclipse(),
    ]
}

fn map(
    id: &'static str,
    name: &'static str,
    frog: Vec2,
    tracks: Vec<Track>,
    coins: Vec<(Vec2, [Option<u32>; 2])>,
    light: (Vec3, Vec3),
    paint: fn(&mut Canvas, &Level),
) -> Level {
    Level { id, name, settings: "", frog, tracks, coins, paint, light: light.0, ambient: light.1, cover: None }
}

// ------------------------------------------------------------------ сложность

const STAGES: usize = 12;
const PER_STAGE: usize = 5;
/// Четыре ранга по семь ступеней.
const LADDER: usize = 28;

fn settings(id: &str, t: f32, dual: bool) -> String {
    let (speed, start, danger) = if dual {
        (0.34 + 0.11 * t, 15.0 + 3.0 * t, 400)
    } else {
        (0.46 + 0.20 * t, 24.0 + 8.0 * t, 480)
    };
    let score = ((900.0 + 2900.0 * t) / 100.0).round() * 100.0;
    format!(
        "<Settings id=\"{id}\" speed=\"{speed:.2}\" start=\"{start:.0}\" score=\"{score:.0}\" repeat=\"{:.0}\" danger=\"{danger}\" slowdistance=\"{danger}\" slowfactor=\"4.5\" firespeed=\"8.5\" mergespeed=\"0.07\" powerfreq=\"1800\" />\n",
        58.0 - 8.0 * t,
    )
}

/// Стадии открывают карты по одной: в каждой четыре знакомые и одна новая.
pub fn tables(levels: &[Level]) -> Result<String> {
    let mut x = String::from("\n");
    let mut stages = String::from("<StageProgression");
    for stage in 0..STAGES {
        let (mut maps, mut diffs) = (Vec::new(), Vec::new());
        for step in 0..PER_STAGE {
            let level = &levels[(stage + step) % levels.len()];
            let id = format!("a{}-{}", stage + 1, step + 1);
            let t = (stage * PER_STAGE + step) as f32 / (STAGES * PER_STAGE - 1) as f32;
            x += &settings(&id, t, level.tracks.len() > 1);
            maps.push(level.id);
            diffs.push(id);
        }
        write!(stages, "\n\tstage{0}=\"{1}\" diffi{0}=\"{2}\"", stage + 1, maps.join(","), diffs.join(","))?;
    }
    for (name, prefix, dual) in [("standard", "s", false), ("dual", "d", true)] {
        let ids: Vec<String> = (1..=LADDER).map(|i| format!("{prefix}{i}")).collect();
        for (i, id) in ids.iter().enumerate() {
            x += &settings(id, i as f32 / (LADDER - 1) as f32, dual);
        }
        writeln!(x, "<LevelProgression id=\"{name}\" settings=\"{}\" />", ids.join(","))?;
    }
    for l in levels {
        let ladder = if l.tracks.len() > 1 { "dual" } else { "standard" };
        writeln!(x, "<Level graphics=\"{}\" progression=\"{ladder}\" />", l.id)?;
    }
    Ok(x + &stages + " />\n")
}

// ------------------------------------------------------------------ материалы

/// Мощение неровными плитами; в швах — мох или песок.
fn flagstones(c: &mut Canvas, dark: u32, light: u32, seam: u32, size: f32, seed: u32) {
    c.fill(|p, px| {
        let wob = vec2(fbm(p / 40.0, 2, seed + 1), fbm(p / 40.0, 2, seed + 2)) * 10.0;
        let q = p + wob;
        let row = (q.y / size).floor();
        let x = q.x / (size * 1.45) + noise(vec2(row * 3.1, 0.5), seed) * 5.0;
        let col = x.floor();
        let (u, v) = (x - col, q.y / size - row);
        let gap = (u.min(1.0 - u) * 1.45).min(v.min(1.0 - v)) * size;
        let body = smoothstep(0.6, 3.6, gap);
        let shade = noise(vec2(col * 4.3 + 0.5, row * 7.7 + 0.5), seed + 3);
        let grain = fbm(p / 5.5, 4, seed + 4);
        let wear = fbm(p / 75.0, 4, seed + 5);
        px.color = rgb(dark).lerp(rgb(light), (0.15 + shade * 0.35 + grain * 0.30 + wear * 0.35).min(1.0));
        px.color = rgb(seam).lerp(px.color, body);
        px.height = body * 5.0 + shade * 2.5 + grain * 2.4 + wear * 9.0;
        px.gloss = 0.04;
    });
}

/// Лесная подстилка: мох и трава.
fn moss(c: &mut Canvas, dark: u32, light: u32, seed: u32) {
    c.fill(|p, px| {
        let soft = fbm(p / 80.0, 5, seed);
        let tuft = fbm(p / 6.0, 4, seed + 11);
        px.color = rgb(dark).lerp(rgb(light), soft * 0.65 + tuft * 0.45);
        px.height = soft * 22.0 + tuft * 6.0;
        px.gloss = 0.03;
    });
}

/// Мелководье с солнечной сеткой.
fn water(c: &mut Canvas, deep: u32, shallow: u32, seed: u32) {
    c.fill(|p, px| {
        let bed = fbm(p / 105.0, 5, seed);
        let q = p / 34.0 + vec2(fbm(p / 45.0, 3, seed + 5), fbm(p / 45.0, 3, seed + 6)) * 3.0;
        let net = (fbm(q, 2, seed + 7) - 0.5).abs();
        px.color = rgb(deep).lerp(rgb(shallow), bed);
        px.glow = rgb(shallow) * smoothstep(0.05, 0.0, net) * 0.30;
        px.height = bed * 8.0 + fbm(p / 22.0, 3, seed + 8) * 3.0;
        px.gloss = 0.5;
    });
}

/// Чёрный базальт с лавой в трещинах.
fn basalt(c: &mut Canvas, seed: u32) {
    c.fill(|p, px| {
        let rock = fbm(p / 24.0, 5, seed);
        let crack = (fbm(p / 88.0, 4, seed + 3) - 0.5).abs();
        let hot = smoothstep(0.020, 0.0, crack);
        let halo = smoothstep(0.085, 0.0, crack);
        px.color = rgb(0x17120f).lerp(rgb(0x5c4c44), rock);
        px.height = rock * 15.0 - hot * 5.0;
        px.glow = rgb(0xff5a10) * hot * 0.95 + rgb(0xffd060) * hot * hot * 0.5 + rgb(0xa02000) * halo * 0.22;
        px.gloss = 0.12;
    });
}

/// Мозаика из мелкой смальты; `tone` выбирает цвет по месту.
fn mosaic(c: &mut Canvas, palette: &[u32], tone: impl Fn(Vec2) -> f32, seed: u32) {
    c.fill(|p, px| {
        const S: f32 = 8.5;
        let cell = (p / S).floor();
        let f = p / S - cell;
        let jitter = noise(cell * 1.7 + 0.5, seed);
        let k = ((tone((cell + 0.5) * S) + (jitter - 0.5) * 0.10).clamp(0.0, 0.999) * palette.len() as f32) as usize;
        let gap = f.min(1.0 - f).min_element();
        let tile = smoothstep(0.02, 0.14, gap);
        px.color = rgb(palette[k]) * (0.70 + 0.55 * noise(cell * 2.3 + 0.5, seed + 1));
        px.color = rgb(0x2b241c).lerp(px.color, tile);
        px.height = tile * 2.6 + jitter * 1.6;
        px.gloss = 0.28 * tile;
    });
}

// ------------------------------------------------------------------ украшения

/// Каменный медальон с резьбой — той же, что на шарах.
fn medallion(c: &mut Canvas, at: Vec2, r: f32, kind: usize, stone: u32, inlay: u32) {
    let ring = polar(at, |_| r);
    soft_shadow(c, &ring, at, r, 7.0, 0.55);
    c.shape(at, r + 1.5, |q| q.length() - r, |q, d, px| {
        let grain = fbm((q + at) / 5.0, 3, 401);
        let h = carving(kind, q / (r * 0.80)).min(smoothstep(0.4, 1.5, (d - r * 0.10).abs()));
        px.color = rgb(stone) * (0.70 + 0.55 * grain);
        px.color = px.color.lerp(rgb(inlay), (1.0 - h) * 0.85);
        px.height += 3.0 + d.min(3.0) * 1.3 + 2.4 * h + grain * 1.5;
        px.glow = Vec3::ZERO;
        px.gloss = 0.08;
    });
}

fn medallions(c: &mut Canvas, l: &Level, r: (f32, f32), apart: f32, stone: u32, inlay: u32) {
    medallions_in(c, l, r, apart, (stone, inlay), |_| true);
}

/// Медальоны только там, где подходит место.
fn medallions_in(c: &mut Canvas, l: &Level, r: (f32, f32), apart: f32, (stone, inlay): (u32, u32), fits: impl Fn(Vec2) -> bool) {
    let mut places = c.scatter(900, r.1 + 26.0, apart, l.frog);
    places.retain(|p| fits(*p));
    for (k, p) in places.into_iter().enumerate() {
        let size = c.random_in(r.0, r.1);
        medallion(c, p, size, k % 6, stone, inlay);
    }
}

/// Лист папоротника.
fn fern(c: &mut Canvas, at: Vec2, dir: Vec2, len: f32, color: (u32, u32)) {
    let bend = c.random_in(-0.7, 0.7);
    let steps = (len / 3.2) as usize;
    let mut p = at;
    for k in 0..steps {
        let t = k as f32 / steps as f32;
        let d = Vec2::from_angle(bend * t).rotate(dir);
        let next = p + d * 3.2;
        let leaf = len * 0.30 * (t * 3.0 + 0.25).min(1.0) * (1.0 - t).powf(0.7);
        for side in [-1.0, 1.0] {
            let tip = p + Vec2::from_angle(side * 0.95).rotate(d) * leaf;
            let shade = c.random_in(0.15, 1.0) * if side > 0.0 { 0.65 } else { 1.0 };
            c.stroke(p, tip, (1.9, 0.5), rgb(color.0).lerp(rgb(color.1), shade), 1.6);
        }
        c.stroke(p, next, (1.1, 1.0), rgb(color.1), 1.4);
        p = next;
    }
}

const GREEN: (u32, u32) = (0x0b3a16, 0x59b03c);

fn ferns(c: &mut Canvas, l: &Level, tries: usize, size: (f32, f32), color: (u32, u32)) {
    for p in c.scatter(tries, size.1 + 12.0, size.1 * 1.5, l.frog) {
        let turn = c.random() * TAU;
        for k in 0..7 {
            let len = c.random_in(size.0, size.1);
            fern(c, p, Vec2::from_angle(turn + k as f32 * TAU / 7.0), len, color);
        }
    }
}

/// Густая зелень в углах кадра.
fn thicket(c: &mut Canvas, color: (u32, u32)) {
    for (at, dir) in [
        (vec2(-104.0, 24.0), vec2(1.0, 0.7)),
        (vec2(748.0, 24.0), vec2(-1.0, 0.7)),
        (vec2(-104.0, 474.0), vec2(1.0, -0.7)),
        (vec2(748.0, 474.0), vec2(-1.0, -0.7)),
    ] {
        for k in 0..7 {
            let turn = (k as f32 - 3.0) * 0.27;
            let len = 78.0 - (k as f32 - 3.0).abs() * 9.0 + c.random_in(-8.0, 8.0);
            fern(c, at, Vec2::from_angle(turn).rotate(dir.normalize()), len, color);
        }
    }
}

fn pebbles(c: &mut Canvas, l: &Level, tries: usize, color: (u32, u32)) {
    for p in c.scatter(tries, 26.0, 11.0, l.frog) {
        let (r, turn, tint) = (c.random_in(2.2, 6.0), c.random() * TAU, c.random());
        c.shape(p, r * 1.6, |q| {
            let q = Vec2::from_angle(turn).rotate(q) * vec2(0.8, 1.15);
            q.length() - r
        }, |_, d, px| {
            px.color = rgb(color.0).lerp(rgb(color.1), tint);
            px.height += (d * 1.8).min(r);
            px.glow = Vec3::ZERO;
            px.gloss = 0.12;
        });
    }
}

/// Горящая чаша.
fn brazier(c: &mut Canvas, p: Vec2) {
    c.glow(p, 95.0, rgb(0xff8a20) * 0.42);
    c.shape(p, 13.0, |q| q.length() - 11.0, |_, d, px| {
        px.color = rgb(0x8a6434);
        px.height += 3.0 + (d * 1.6).min(5.0);
        px.gloss = 0.3;
    });
    c.shape(p, 9.0, |q| q.length() - 7.5, |q, d, px| {
        let flame = fbm((q + p) / 2.6, 3, 411);
        px.color = Vec3::ZERO;
        px.glow = rgb(0xff5a08).lerp(rgb(0xfff0a0), (d / 7.5 * 0.8 + flame * 0.5).min(1.0));
    });
}

/// Приподнятая каменная площадка с золотым кантом.
fn platform(c: &mut Canvas, poly: &[Vec2], center: Vec2, reach: f32, dark: u32, light: u32, seed: u32) {
    soft_shadow(c, poly, center, reach, 24.0, 0.6);
    fill_shape(c, poly, center, reach + 4.0, |p, d, px| {
        let grain = fbm(p / 8.0, 4, seed);
        let wear = fbm(p / 60.0, 3, seed + 3);
        px.color = rgb(dark).lerp(rgb(light), 0.2 + grain * 0.4 + wear * 0.45);
        px.height = 6.0 + (d * 1.1).min(9.0) + grain * 2.6 + wear * 6.0;
        px.glow = Vec3::ZERO;
        px.gloss = 0.05;
    });
    rim_line(c, poly, 2.4, rgb(GOLD), 2.4);
}

fn carved(floor: u32, rim: u32) -> GrooveStyle {
    GrooveStyle { rim_mix: 0.9, rim_height: 5.0, ..groove(floor, rim) }
}

/// Контур, растянутый по ширине.
fn wide(r: f32, stretch: f32, wave: impl Fn(f32) -> f32) -> Vec<Vec2> {
    polar(Vec2::ZERO, |a| r + wave(a)).into_iter().map(|p| CENTER + p * vec2(stretch, 1.0)).collect()
}

/// Контур, отодвинутый наружу от центра.
fn grown(outline: &[Vec2], center: Vec2, by: f32) -> Vec<Vec2> {
    outline.iter().map(|p| *p + (*p - center).normalize_or_zero() * by).collect()
}

// ------------------------------------------------------------------ карты

fn snail() -> Level {
    let outline = wide(186.0, 1.85, |a| 5.0 * (5.0 * a).sin());
    let s = Spiral { center: CENTER, start: 170.0, turns: 1.55, spacing: 48.0 };
    let path = enter(vec2(-150.0, 420.0), vec2(0.5, -1.0), spiral_in(&outline, &s));
    map(
        "t01", "Тропа улитки", CENTER, vec![Track::new(&path, 14)],
        vec![coin(-55.0, 62.0, 0), coin(700.0, 62.0, 25), coin(700.0, 436.0, 45)],
        DAY,
        |c, l| {
            flagstones(c, 0x8a6a3c, 0xe6c890, 0x5a6a2c, 44.0, 501);
            thicket(c, GREEN);
            medallions(c, l, (17.0, 21.0), 66.0, 0xcda66a, 0x7a3a18);
            pebbles(c, l, 260, (0x8a7450, 0xe8d8b0));
            c.carve(&l.tracks, &carved(0x7a4e28, 0xf0dcae));
        },
    )
}

fn horseshoe() -> Level {
    let mut path = enter(vec2(110.0, 560.0), vec2(-0.5, -1.0), arc(CENTER, vec2(368.0, 186.0), 156.0, 360.0));
    path.extend(arc(vec2(652.0, 256.0), vec2(38.0, 44.0), 0.0, 180.0));
    path.extend(arc(CENTER, vec2(292.0, 119.0), 360.0, 160.0));
    map(
        "t02", "Подкова", vec2(322.0, 290.0), vec![Track::new(&path, 18)],
        vec![coin(170.0, 420.0, 0), coin(365.0, 420.0, 25), coin(560.0, 420.0, 45)],
        SHADE,
        |c, l| {
            moss(c, 0x173a16, 0x86a848, 511);
            thicket(c, GREEN);
            ferns(c, l, 200, (18.0, 28.0), GREEN);
            medallions(c, l, (18.0, 23.0), 90.0, 0xa8a488, 0x3a4a30);
            pebbles(c, l, 200, (0x6a6a58, 0xc8c8b0));
            c.carve(&l.tracks, &carved(0x5a4028, 0xc9c3a4));
        },
    )
}

fn stream() -> Level {
    let mut path = vec![vec2(-52.0, -60.0), vec2(-52.0, 372.0)];
    path.extend(arc(vec2(-2.0, 382.0), Vec2::splat(50.0), 180.0, 0.0));
    path.push(vec2(48.0, 144.0));
    path.extend(arc(vec2(130.0, 144.0), Vec2::splat(82.0), 180.0, 270.0));
    path.push(vec2(520.0, 62.0));
    path.extend(arc(vec2(516.0, 144.0), Vec2::splat(82.0), -90.0, 0.0));
    path.push(vec2(598.0, 382.0));
    path.extend(arc(vec2(648.0, 382.0), Vec2::splat(50.0), 180.0, 0.0));
    path.push(vec2(698.0, 130.0));
    map(
        "t03", "Змеиный ручей", vec2(322.0, 262.0), vec![Track::new(&path, 12)],
        vec![coin(140.0, 400.0, 0), coin(505.0, 400.0, 30), coin(322.0, 130.0, 50)],
        SHADE,
        |c, l| {
            water(c, 0x0a4a5a, 0x58c8b0, 521);
            for p in c.scatter(400, 44.0, 74.0, l.frog) {
                // Листья кувшинок с вырезом.
                let (r, turn) = (c.random_in(14.0, 24.0), c.random() * TAU);
                c.shape(p + vec2(3.0, 5.0), r + 2.0, |q| q.length() - r, |_, _, px| px.color *= 0.55);
                c.shape(p, r + 2.0, |q| (q.length() - r).max(0.22 * q.length() - q.angle_to_dir(turn)), |q, d, px| {
                    let vein = ((q.to_angle() * 9.0 / TAU).fract().abs() - 0.5).abs();
                    px.color = rgb(0x1d6a2a).lerp(rgb(0x8fd050), 0.25 + 0.5 * fbm((q + p) / 9.0, 3, 525) + 0.2 * vein);
                    px.height += 1.5 + d.min(2.0);
                    px.glow = Vec3::ZERO;
                    px.gloss = 0.15;
                });
            }
            pebbles(c, l, 260, (0x5a7068, 0xcfe0d0));
            c.carve(&l.tracks, &carved(0x1a4a50, 0xd8e4c8));
        },
    )
}

fn eye() -> Level {
    let half = |sign: f32| (0..=60).map(move |k| {
        let x = (k as f32 / 30.0 - 1.0) * sign;
        vec2(322.0 + 366.0 * x, 248.0 - sign * 194.0 * (1.0 - x * x).max(0.0).powf(0.72))
    });
    let outline: Vec<Vec2> = half(1.0).chain(half(-1.0)).collect();
    let s = Spiral { center: CENTER, start: -140.0, turns: 1.62, spacing: 45.0 };
    let path = enter(vec2(-60.0, -60.0), vec2(0.3, 1.0), spiral_in(&outline, &s));
    map(
        "t04", "Каменный глаз", CENTER, vec![Track::new(&path, 24)],
        vec![coin(-40.0, 430.0, 0), coin(690.0, 430.0, 25), coin(690.0, 66.0, 45)],
        DAY,
        |c, l| {
            flagstones(c, 0x6e4a34, 0xd09a6c, 0x3a2a20, 36.0, 531);
            medallions(c, l, (18.0, 24.0), 80.0, 0xd8a878, 0x1a5a5a);
            for k in 0..28 {
                let a = k as f32 / 28.0 * TAU;
                let d = Vec2::from_angle(a);
                c.stroke(l.frog + d * 66.0, l.frog + d * 84.0, (2.6, 1.2), rgb(GOLD), 2.5);
            }
            pebbles(c, l, 160, (0x7a5a40, 0xe0b890));
            c.carve(&l.tracks, &carved(0x4a2418, 0xf2cc94));
        },
    )
}

fn steps() -> Level {
    let outline = round_rect(CENTER, vec2(352.0, 194.0), 46.0);
    let s = Spiral { center: CENTER, start: 215.0, turns: 1.68, spacing: 46.0 };
    let path = enter(vec2(-150.0, 40.0), vec2(1.0, 0.0), spiral_in(&outline, &s));
    map(
        "t05", "Ступени храма", CENTER, vec![Track::new(&path, 28)],
        vec![coin(120.0, 178.0, 0), coin(525.0, 178.0, 30), coin(120.0, 318.0, 50)],
        DAY,
        |c, l| {
            flagstones(c, 0x59563f, 0xb6ae84, 0x33401e, 40.0, 541);
            thicket(c, GREEN);
            for (k, half) in [(376.0, 218.0), (232.0, 92.0)].into_iter().enumerate() {
                let sheet = round_rect(CENTER, vec2(half.0, half.1), 26.0);
                let (dark, light) = [(0x7a6a48, 0xd8c594), (0x8a5a34, 0xe2ac70)][k];
                platform(c, &sheet, CENTER, half.0 * 1.25, dark, light, 545 + k as u32);
            }
            medallions_in(c, l, (13.0, 16.0), 58.0, (0xd8b080, 0x6a2c14), |p| {
                let q = (p - CENTER).abs();
                q.x < 208.0 && q.y < 70.0
            });
            c.carve(&l.tracks, &carved(0x4e3a20, 0xf0e0b0));
        },
    )
}

fn petals() -> Level {
    let outline = outline_of_petals();
    let s = Spiral { center: CENTER, start: 45.0, turns: -1.75, spacing: 43.0 };
    let path = enter(vec2(380.0, 560.0), vec2(0.1, -1.0), spiral_in(&outline, &s));
    map(
        "t06", "Четыре лепестка", CENTER, vec![Track::new(&path, 34)],
        vec![coin(40.0, 66.0, 0), coin(605.0, 66.0, 25), coin(40.0, 432.0, 45)],
        SHADE,
        |c, l| {
            moss(c, 0x20401a, 0xa0a848, 551);
            let flowers = [0xff5a7a, 0xffd040, 0xffffff, 0xc070ff, 0xff8a30];
            for (k, p) in c.scatter(900, 32.0, 25.0, l.frog).into_iter().enumerate() {
                let (r, turn) = (c.random_in(6.0, 10.0), c.random());
                c.shape(p, r * 1.5, |q| q.length() - r * (0.78 + 0.22 * (5.0 * (q.to_angle() + turn)).cos()), |q, d, px| {
                    px.color = rgb(flowers[k % 5]).lerp(rgb(0xffe890), smoothstep(r * 0.42, r * 0.3, q.length()));
                    px.height += 1.5 + d.min(2.5);
                    px.gloss = 0.05;
                });
            }
            thicket(c, GREEN);
            let sheet = grown(&outline_of_petals(), CENTER, 25.0);
            platform(c, &sheet, CENTER, 340.0, 0x70604a, 0xd6bf94, 555);
            c.carve(&l.tracks, &carved(0x5a2a34, 0xf6dcb4));
        },
    )
}

fn outline_of_petals() -> Vec<Vec2> {
    wide(184.0, 1.62, |a| 11.0 * (4.0 * a).cos())
}

fn vines() -> Level {
    let mut left = vec![vec2(-58.0, -60.0), vec2(-58.0, 384.0)];
    left.extend(arc(vec2(-10.0, 392.0), Vec2::splat(48.0), 180.0, 0.0));
    left.push(vec2(38.0, 94.0));
    left.extend(arc(vec2(86.0, 88.0), Vec2::splat(48.0), 180.0, 360.0));
    left.push(vec2(134.0, 380.0));
    left.extend(arc(vec2(170.0, 402.0), Vec2::splat(36.0), 180.0, 90.0));
    left.push(vec2(260.0, 438.0));
    let right: Vec<Vec2> = left.iter().map(|p| vec2(644.0 - p.x, p.y)).collect();
    map(
        "t07", "Две лозы", vec2(322.0, 252.0), vec![Track::new(&left, 12), Track::new(&right, 12)],
        vec![
            (vec2(322.0, 100.0), [Some(0), None]),
            (vec2(322.0, 410.0), [None, Some(25)]),
            (vec2(230.0, 160.0), [Some(45), Some(45)]),
        ],
        SHADE,
        |c, l| {
            flagstones(c, 0x3c4a3a, 0x9aa884, 0x1c3414, 46.0, 561);
            ferns(c, l, 260, (14.0, 22.0), GREEN);
            medallions(c, l, (20.0, 26.0), 96.0, 0xaab090, 0x7a2430);
            // Лоза с листьями вдоль желобов.
            for track in &l.tracks {
                for k in (30..track.pts.len().saturating_sub(30)).step_by(17) {
                    let p = track.pts[k];
                    let dir = (track.pts[k + 4] - p).normalize_or_zero();
                    let side = if (k / 17) % 2 == 0 { 1.0 } else { -1.0 };
                    let from = p + dir.perp() * side * 21.0;
                    fern(c, from, (dir + dir.perp() * side * 0.9).normalize(), 13.0, (0x14501c, 0x86d048));
                }
            }
            c.carve(&l.tracks, &carved(0x3a2a1c, 0xb7c490));
        },
    )
}

fn lake() -> Level {
    let outline = wide(180.0, 1.72, |a| 18.0 * (2.0 * a + 0.7).sin() + 11.0 * (3.0 * a).sin());
    let s = Spiral { center: CENTER, start: -100.0, turns: 1.62, spacing: 45.0 };
    let path = enter(vec2(150.0, -60.0), vec2(0.6, 1.0), spiral_in(&outline, &s));
    map(
        "t08", "Лесное озеро", CENTER, vec![Track::new(&path, 20)],
        vec![coin(-60.0, 70.0, 0), coin(700.0, 66.0, 25), coin(-62.0, 430.0, 45)],
        NIGHT,
        |c, l| {
            moss(c, 0x0c2a24, 0x4a8a5a, 571);
            ferns(c, l, 220, (18.0, 28.0), (0x08301c, 0x3f9a58));
            let pool = grown(&wide(180.0, 1.72, |a| 18.0 * (2.0 * a + 0.7).sin() + 11.0 * (3.0 * a).sin()), CENTER, 25.0);
            fill_shape(c, &pool, CENTER, 385.0, |p, d, px| {
                let bed = fbm(p / 60.0, 4, 575);
                px.color = rgb(0x0a3550).lerp(rgb(0x2a90a8), bed * 0.8);
                px.height = 2.0 + fbm(p / 18.0, 3, 577) * 3.0 - (d * 0.3).min(4.0);
                px.glow = rgb(0x90d8ff) * smoothstep(0.045, 0.0, (fbm(p / 30.0, 3, 579) - 0.5).abs()) * 0.16;
                px.gloss = 0.5;
            });
            // Светлячки.
            for _ in 0..90 {
                let p = vec2(c.random_in(-95.0, 740.0), c.random_in(35.0, 465.0));
                c.glow(p, 9.0, rgb(0xd8ff70) * 0.55);
                c.glow(p, 2.4, Vec3::splat(0.9));
            }
            thicket(c, (0x062418, 0x2f8a4a));
            c.carve(&l.tracks, &carved(0x10303c, 0xa8c8b8));
        },
    )
}

const SLAB: f32 = 30.0;

/// Две каменные балки, под которыми проходит путь.
fn slabs(p: Vec2) -> f32 {
    let x = ((p.x - CENTER.x).abs() - 205.0).abs() - SLAB;
    x.max((p.y - CENTER.y).abs() - 214.0)
}

fn pillars() -> Level {
    let outline = wide(188.0, 1.80, |a| 5.0 * (6.0 * a).cos());
    let s = Spiral { center: CENTER, start: 188.0, turns: 1.72, spacing: 45.0 };
    let path = enter(vec2(-90.0, 560.0), vec2(0.0, -1.0), spiral_in(&outline, &s));
    let track = Track::new(&path, 24).bury(|_, q| slabs(q) < -1.0);
    let mut level = map(
        "t09", "Подземный ход", CENTER, vec![track],
        vec![coin(-60.0, 66.0, 0), coin(322.0, 150.0, 25), coin(700.0, 432.0, 45)],
        DAY,
        |c, l| {
            flagstones(c, 0x5a4a50, 0xb8a49c, 0x2a2024, 42.0, 581);
            medallions(c, l, (15.0, 19.0), 70.0, 0xb89c8c, 0x203a5a);
            pebbles(c, l, 200, (0x605458, 0xc8b8b0));
            c.carve(&l.tracks, &carved(0x32222c, 0xe4cdb8));
            c.near(CENTER, 420.0, |i, p, c| {
                let shadow = smoothstep(14.0, -3.0, slabs(p - vec2(4.0, 6.0)));
                c.px[i].color *= 1.0 - 0.55 * shadow;
            });
            c.shape(CENTER, 420.0, |q| slabs(q + CENTER), |q, d, px| {
                let p = q + CENTER;
                let block = ((p.y - 34.0) / 42.8).fract();
                let seam = smoothstep(0.0, 0.05, block) * smoothstep(1.0, 0.95, block);
                let grain = fbm(p / 7.0, 4, 585);
                let u = (q.x.abs() - 205.0) / 19.0;
                let v = (block - 0.5) * 42.8 / 19.0;
                let row = ((p.y - 34.0) / 42.8) as usize;
                let h = carving((row + usize::from(q.x > 0.0) * 3) % 6, vec2(u, v));
                px.color = rgb(0x7a5a3a).lerp(rgb(0xe0b884), 0.25 + 0.6 * grain) * (0.4 + 0.6 * seam);
                px.color = px.color.lerp(rgb(0x204a5a), (1.0 - h) * 0.85);
                px.height = 14.0 + (d * 1.6).min(6.0) + seam * 3.0 + 2.2 * h + grain * 1.5;
                px.gloss = 0.06;
                px.glow = Vec3::ZERO;
            });
        },
    );
    level.cover = Some(Box::new(|p| smoothstep(0.35, -0.35, slabs(p))));
    level
}

fn cross_outline(grow: f32) -> Vec<Vec2> {
    let (x0, x1, y0, y1) = (205.0 + grow, 356.0 + grow, 118.0 + grow, 196.0 + grow);
    let quarter = [vec2(x1, y0), vec2(x0, y0), vec2(x0, y1)];
    let mut out = Vec::new();
    for (sx, sy, flip) in [(1.0, 1.0, false), (-1.0, 1.0, true), (-1.0, -1.0, false), (1.0, -1.0, true)] {
        let mut q: Vec<Vec2> = quarter.iter().map(|p| CENTER + *p * vec2(sx, sy)).collect();
        if flip {
            q.reverse();
        }
        out.extend(q);
    }
    out.push(out[0]);
    out
}

fn cross() -> Level {
    let s = Spiral { center: CENTER, start: 180.0, turns: 1.55, spacing: 44.0 };
    let path = enter(vec2(-160.0, 330.0), vec2(1.0, -0.4), spiral_in(&cross_outline(0.0), &s));
    map(
        "t10", "Каменный крест", CENTER, vec![Track::new(&path, 28)],
        vec![coin(-20.0, 72.0, 0), coin(664.0, 72.0, 25), coin(664.0, 424.0, 45)],
        DAY,
        |c, l| {
            let palette = [0x0f4a5a, 0x1a7a80, 0x58b8a0, 0xe0c890, 0xc0583a, 0x7a2a28];
            mosaic(c, &palette, |p| {
                let q = (p - CENTER).abs();
                ((q.x + q.y) / 150.0).fract()
            }, 591);
            platform(c, &cross_outline(25.0), CENTER, 390.0, 0x8a7a5c, 0xe8d8b0, 595);
            let edge = closed(&cross_outline(25.0), 60.0);
            medallions_in(c, l, (20.0, 24.0), 70.0, (0xd8c498, 0xa03a20), |p| polyline_distance(p, &edge) > 28.0);
            c.carve(&l.tracks, &carved(0x5a3a24, 0xfaecc8));
        },
    )
}

fn sun_disc() -> Level {
    let outline = wide(186.0, 1.42, |a| 5.0 * (10.0 * a).cos());
    let s = Spiral { center: CENTER, start: -90.0, turns: 1.95, spacing: 42.0 };
    let path = enter(vec2(40.0, -70.0), vec2(1.0, 0.5), spiral_in(&outline, &s));
    map(
        "t11", "Солнечный диск", CENTER, vec![Track::new(&path, 12)],
        vec![coin(-20.0, 70.0, 0), coin(664.0, 70.0, 20), coin(-20.0, 428.0, 40), coin(664.0, 428.0, 55)],
        DAY,
        |c, l| {
            flagstones(c, 0x7a3a24, 0xd8804a, 0x3a1a14, 38.0, 601);
            for k in 0..24 {
                let d = Vec2::from_angle(k as f32 / 24.0 * TAU) * vec2(1.42, 1.0);
                let long = if k % 2 == 0 { 268.0 } else { 246.0 };
                c.stroke(l.frog + d * 205.0, l.frog + d * long, (13.0, 1.0), rgb(0xf0b440), 5.0);
            }
            let disc = wide(212.0, 1.38, |_| 0.0);
            platform(c, &disc, CENTER, 310.0, 0xa86a1c, 0xffd878, 605);
            pebbles(c, l, 160, (0x8a4a30, 0xf0b080));
            c.carve(&l.tracks, &carved(0x6a2410, 0xfff0b8));
        },
    )
}

fn wings() -> Level {
    let mut left = vec![vec2(250.0, -70.0), vec2(236.0, 10.0)];
    left.extend(arc(CENTER, vec2(376.0, 194.0), -108.0, -260.0));
    left.extend(arc(vec2(262.0, 405.0), vec2(30.0, 33.0), 80.0, -80.0));
    left.extend(arc(CENTER, vec2(300.0, 128.0), -262.0, -106.0).into_iter().skip(4));
    let right: Vec<Vec2> = left.iter().map(|p| vec2(644.0 - p.x, p.y)).collect();
    map(
        "t12", "Крылья", CENTER, vec![Track::new(&left, 16), Track::new(&right, 16)],
        vec![
            (vec2(-62.0, 66.0), [Some(0), None]),
            (vec2(706.0, 66.0), [None, Some(0)]),
            (vec2(322.0, 340.0), [Some(45), Some(45)]),
        ],
        NIGHT,
        |c, l| {
            flagstones(c, 0x2c3050, 0x8088b8, 0x181a30, 44.0, 611);
            // Перья расходятся от лягушки в обе стороны.
            for (reach, len, color) in [(1.35, 178.0, (0x0c3a5c, 0x48b8d0)), (0.62, 150.0, (0x145a5a, 0x8af0c8))] {
                for k in 0..11 {
                    let a = (k as f32 - 5.0) * 0.21;
                    for side in [-1.0, 1.0] {
                        let d = vec2(a.cos() * side, a.sin());
                        fern(c, l.frog + d * vec2(150.0, 86.0) * reach, d, len, color);
                    }
                }
            }
            for x in [-70.0, 714.0] {
                for y in [52.0, 444.0] {
                    brazier(c, vec2(x, y));
                }
            }
            c.carve(&l.tracks, &carved(0x1a1c38, 0xd8dcf4));
        },
    )
}

fn inside_out() -> Level {
    // Шары входят под камнями в самую середину и раскручиваются наружу.
    let outline = wide(190.0, 1.72, |_| 0.0);
    let s = Spiral { center: CENTER, start: 180.0, turns: -1.62, spacing: 45.0 };
    let mut ring = spiral_in(&outline, &s);
    ring.reverse();
    let first = ring[0];
    let dir = ring[4] - ring[0];
    let from = vec2(322.0, 560.0);
    let mut path = approach(from, vec2(0.0, -1.0), first, dir);
    path.pop();
    let entry = resample(&path, 1.0).len();
    path.append(&mut ring);
    let track = Track::new(&path, 14).bury(|i, _| i + 14 < entry);
    map(
        "t13", "Наизнанку", CENTER, vec![track],
        vec![coin(-62.0, 66.0, 0), coin(706.0, 66.0, 25), coin(706.0, 430.0, 45)],
        DAY,
        |c, l| {
            basalt(c, 621);
            medallions(c, l, (16.0, 21.0), 84.0, 0x6a5a50, 0xd04a10);
            pebbles(c, l, 260, (0x2a2220, 0x7a6a60));
            c.carve(&l.tracks, &carved(0x2a100a, 0xc89058));
        },
    )
}

fn pyramid_outline(grow: f32) -> Vec<Vec2> {
    let hub = vec2(322.0, 300.0);
    [vec2(322.0, 18.0), vec2(704.0, 440.0), vec2(-60.0, 440.0), vec2(322.0, 18.0)]
        .into_iter()
        .map(|p| p + (p - hub).normalize() * grow * 1.5)
        .collect()
}

fn pyramid() -> Level {
    let center = vec2(322.0, 306.0);
    // Острые нижние углы срезаны: иначе внутренний виток переломится.
    let slope = [(322.0, 18.0), (614.0, 341.0), (569.0, 440.0), (75.0, 440.0), (30.0, 341.0), (322.0, 18.0)]
        .map(|(x, y)| vec2(x, y));
    let s = Spiral { center, start: 180.0, turns: 1.42, spacing: 44.0 };
    let path = enter(vec2(-170.0, 420.0), vec2(1.0, -0.3), spiral_in(&slope, &s));
    map(
        "t14", "Пирамида", center, vec![Track::new(&path, 40)],
        vec![coin(40.0, 110.0, 0), coin(604.0, 110.0, 25), coin(690.0, 210.0, 45)],
        DAY,
        |c, l| {
            c.fill(|p, px| {
                let dune = fbm(p / 120.0, 4, 631);
                let ripple = (p.y / 5.0 + 9.0 * fbm(p / 70.0, 3, 633)).sin();
                px.color = rgb(0xb87a38).lerp(rgb(0xffdc98), 0.2 + dune * 0.7 + ripple * 0.06);
                px.height = dune * 34.0 + ripple * 1.1 + noise(p * 2.0, 635) * 0.5;
                px.gloss = 0.03;
            });
            platform(c, &pyramid_outline(26.0), vec2(322.0, 250.0), 470.0, 0x8a5c30, 0xe8bc78, 637);
            // Ряды кладки на склонах.
            c.near(vec2(322.0, 250.0), 470.0, |i, p, c| {
                if signed_distance(p, &closed(&pyramid_outline(20.0), 60.0)) < 0.0 {
                    let row = (p.y / 21.0).fract();
                    let shift = if (p.y / 21.0) as i32 % 2 == 0 { 0.5 } else { 0.0 };
                    let col = (p.x / 42.0 + 10.0 + shift).fract();
                    let seam = smoothstep(0.0, 0.10, row.min(1.0 - row)) * smoothstep(0.0, 0.05, col.min(1.0 - col));
                    c.px[i].color *= 0.62 + 0.38 * seam;
                    c.px[i].height += seam * 2.0;
                }
            });
            medallions(c, l, (18.0, 22.0), 110.0, 0xe0b878, 0x1a5a6a);
            c.carve(&l.tracks, &carved(0x5a3214, 0xfff0c0));
        },
    )
}

fn whirlpool() -> Level {
    let outline = wide(193.0, 1.55, |_| 0.0);
    let s = Spiral { center: CENTER, start: 0.0, turns: -2.12, spacing: 41.0 };
    let path = enter(vec2(790.0, 410.0), vec2(-0.6, -0.6), spiral_in(&outline, &s));
    map(
        "t15", "Водоворот", CENTER, vec![Track::new(&path, 12)],
        vec![coin(-40.0, 66.0, 0), coin(684.0, 62.0, 25), coin(-40.0, 432.0, 40), coin(560.0, 440.0, 55)],
        NIGHT,
        |c, l| {
            c.fill(|p, px| {
                let q = (p - CENTER) / vec2(1.55, 1.0);
                let r = q.length();
                let swirl = q.to_angle() * 3.0 / TAU + r / 74.0 + fbm(p / 50.0, 3, 641) * 0.7;
                let band = 0.5 + 0.5 * (swirl * TAU).sin();
                px.color = rgb(0x062848).lerp(rgb(0x2a9ac8), band * 0.6 + 0.25 * fbm(p / 14.0, 3, 643));
                px.glow = rgb(0xc8f4ff) * smoothstep(0.90, 1.0, band) * (0.10 + 0.25 * noise(p / 3.0, 645));
                px.height = band * 7.0 + fbm(p / 16.0, 3, 647) * 3.0;
                px.gloss = 0.55;
            });
            pebbles(c, l, 120, (0x3a5a70, 0xb0d0e0));
            c.carve(&l.tracks, &carved(0x08203c, 0xd0ecf4));
        },
    )
}

fn eclipse() -> Level {
    // Два рукава одной спирали, сдвинутые на пол-оборота.
    let arm = |start: f32, from: Vec2, dir: Vec2| {
        let outline = wide(190.0, 1.72, |_| 0.0);
        let s = Spiral { center: CENTER, start, turns: 1.0, spacing: 90.0 };
        Track::new(&enter(from, dir, spiral_in(&outline, &s)), 14)
    };
    let tracks = vec![
        arm(180.0, vec2(-150.0, 400.0), vec2(0.6, -0.6)),
        arm(0.0, vec2(794.0, 96.0), vec2(-0.6, 0.6)),
    ];
    map(
        "t16", "Затмение", CENTER, tracks,
        vec![
            (vec2(-62.0, 60.0), [Some(0), None]),
            (vec2(706.0, 436.0), [None, Some(0)]),
            (vec2(-62.0, 440.0), [Some(35), Some(35)]),
        ],
        NIGHT,
        |c, l| {
            c.fill(|p, px| {
                let q = (p - CENTER) / vec2(1.5, 1.0);
                let r = q.length();
                px.color = rgb(0x0a0818).lerp(rgb(0x2a1c4c), fbm(p / 90.0, 4, 651));
                px.height = 0.0;
                // Корона вокруг чёрного солнца.
                let ray = 0.55 + 0.45 * fbm(vec2(q.to_angle() * 6.0, r / 60.0), 3, 653);
                let corona = (-((r - 92.0).max(0.0)) / 62.0).exp() * smoothstep(84.0, 96.0, r);
                px.glow = rgb(0xffa040).lerp(rgb(0xfff0c8), corona) * corona * ray * 0.75;
                px.glow += Vec3::splat(stars(p, 14.0, 655)) * (1.0 - corona);
            });
            for p in [vec2(-70.0, 250.0), vec2(714.0, 250.0)] {
                brazier(c, p);
            }
            c.carve(&l.tracks, &carved(0x1a0c20, 0xf0c468));
        },
    )
}

trait Notch {
    fn angle_to_dir(self, turn: f32) -> f32;
}

impl Notch for Vec2 {
    /// Поперечное расстояние до луча под углом `turn` (сзади — большое).
    fn angle_to_dir(self, turn: f32) -> f32 {
        let d = Vec2::from_angle(turn);
        if self.dot(d) > 0.0 { self.perp_dot(d).abs() } else { 1e3 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zuma_formats::LevelsFile;

    #[test]
    fn tables_cover_every_map_and_rank() {
        let levels = all();
        let file = LevelsFile::parse(&crate::levels_xml(&levels, &tables(&levels).unwrap()).unwrap()).unwrap();
        assert_eq!(file.stages.len(), STAGES);
        assert_eq!(file.progressions["standard"].len(), LADDER);
        assert_eq!(file.progressions["dual"].len(), LADDER);
        for g in &file.graphics {
            assert!(file.stages.iter().flatten().any(|(m, _)| *m == g.id), "{} не встречается в кампании", g.id);
        }
    }

    /// Витки не должны налезать друг на друга, а шары — на лягушку.
    #[test]
    fn tracks_are_playable_shapes() {
        let mut faults = Vec::new();
        for l in all() {
            for (n, t) in l.tracks.iter().enumerate() {
                let (r, at) = t.tightest();
                if r < 24.0 {
                    faults.push(format!("{} кривая {}: крутой поворот, радиус {r:.0} у {at}", l.id, n + 1));
                }
                let near = t.pts.iter().enumerate().filter(|(i, _)| !t.is_buried(*i));
                let frog = near.map(|(_, p)| p.distance(l.frog)).fold(f32::MAX, f32::min);
                if frog < 70.0 {
                    faults.push(format!("{} кривая {}: путь в {frog:.0} от лягушки", l.id, n + 1));
                }
            }
            let open: Vec<(usize, usize, Vec2)> = l
                .tracks
                .iter()
                .enumerate()
                .flat_map(|(n, t)| {
                    (0..t.pts.len()).step_by(6).filter(|i| !t.is_buried(*i)).map(move |i| (n, i, t.pts[i]))
                })
                .collect();
            let mut worst = (f32::MAX, Vec2::ZERO);
            for (k, a) in open.iter().enumerate() {
                for b in &open[k + 1..] {
                    let d = a.2.distance(b.2);
                    if (a.0 != b.0 || b.1 - a.1 > 110) && d < worst.0 {
                        worst = (d, a.2);
                    }
                }
            }
            if worst.0 < 37.0 {
                faults.push(format!("{}: витки сошлись до {:.0} у {}", l.id, worst.0, worst.1));
            }
        }
        assert!(faults.is_empty(), "\n{}", faults.join("\n"));
    }
}
