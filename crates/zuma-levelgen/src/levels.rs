//! Двенадцать новогодних уровней — по одному на каждый удар курантов.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3, vec2, vec3};

use crate::canvas::{Canvas, GrooveStyle, Px, fbm, noise, rgb, smoothstep, stars};
use crate::geom::*;

pub type Cover = Box<dyn Fn(Vec2) -> f32 + Send + Sync>;

pub struct Level {
    pub id: &'static str,
    pub name: &'static str,
    /// Атрибуты `<Settings>` этого уровня.
    pub settings: &'static str,
    pub frog: Vec2,
    pub tracks: Vec<Track>,
    /// Монеты: место и минимальный процент заполнения кривых 1 и 2.
    pub coins: Vec<(Vec2, [Option<u32>; 2])>,
    pub paint: fn(&mut Canvas, &Level),
    pub light: Vec3,
    pub ambient: Vec3,
    pub cover: Option<Cover>,
}

const CENTER: Vec2 = vec2(322.0, 248.0);
const GOLD: u32 = 0xe8b84a;

pub fn coin(x: f32, y: f32, percent: u32) -> (Vec2, [Option<u32>; 2]) {
    (vec2(x, y), [Some(percent), None])
}

pub fn all() -> Vec<Level> {
    vec![
        sleigh(),
        fir(),
        candy(),
        bauble(),
        mother_heart(),
        snowflake(),
        garlands(),
        snowman(),
        north_star(),
        gift(),
        year(),
        chimes(),
    ]
}

// ------------------------------------------------------------------ фоны

fn snow(c: &mut Canvas, low: Vec3, high: Vec3, seed: u32) {
    c.fill(|p, px| {
        let dunes = fbm(p / 95.0, 5, seed);
        let grain = noise(p * 1.9, seed + 40);
        px.color = low.lerp(high, dunes) * (0.94 + 0.1 * grain);
        px.height = dunes * 30.0 + fbm(p / 14.0, 3, seed + 9) * 3.0 + grain * 0.35;
        px.gloss = 0.05;
        if noise(p * 2.6, seed + 77) > 0.965 {
            px.glow = Vec3::splat(0.22);
        }
    });
}

fn planks(c: &mut Canvas, dark: Vec3, light: Vec3, seed: u32) {
    c.fill(|p, px| {
        let board = (p.y / 48.0).floor();
        let v = (p.y / 48.0).fract();
        let shift = noise(vec2(board * 7.3, 1.0), seed) * 500.0;
        let grain = fbm(vec2((p.x + shift) / 90.0, p.y / 5.5), 5, seed + board as u32);
        let rings = ((grain * 9.0).fract() - 0.5).abs() * 2.0;
        px.color = dark.lerp(light, grain * 0.75 + rings * 0.2)
            * (0.8 + 0.35 * noise(vec2(board * 3.1, 0.5), seed + 5));
        let seam = smoothstep(0.0, 0.05, v) * smoothstep(1.0, 0.95, v);
        px.color *= 0.35 + 0.65 * seam;
        px.height = seam * 5.0 + rings * 0.9;
        px.gloss = 0.08;
    });
}

fn night_sky(c: &mut Canvas, top: Vec3, bottom: Vec3, seed: u32) {
    c.fill(|p, px| {
        let t = (p.y / 480.0).clamp(0.0, 1.0);
        px.color = top.lerp(bottom, t) * (0.7 + 0.6 * fbm(p / 130.0, 4, seed));
        px.height = 0.0;
        px.glow = Vec3::splat(stars(p, 13.0, seed + 3));
    });
}

/// Вязаное полотно: петли-«косички» и жаккардовый узор рядами.
fn knit(c: &mut Canvas, rows: &[&str], palette: &[(char, Vec3)], seed: u32) {
    const ST: Vec2 = vec2(9.0, 8.0);
    c.fill(|p, px| {
        let col = (p.x / ST.x).floor();
        let u = p.x / ST.x - col - 0.5;
        // Плечи петли расходятся вверх.
        let y = p.y / ST.y + u.abs() * 1.1;
        let row = y.floor();
        let v = y.fract() - 0.5;
        let line = rows[(row as i32).rem_euclid(rows.len() as i32) as usize].as_bytes();
        let ch = line[(col as i32).rem_euclid(line.len() as i32) as usize] as char;
        let base = palette.iter().find(|(k, _)| *k == ch).map_or(Vec3::ONE, |(_, v)| *v);
        let arm = ((u.abs() - 0.25) / 0.25).powi(2) + (v / 0.52).powi(2);
        let yarn = (1.0 - arm).max(0.0).sqrt();
        let fuzz = noise(p * vec2(1.7, 3.0), seed);
        px.color = base * (0.35 + 0.65 * yarn) * (0.85 + 0.25 * fuzz);
        px.height = yarn * 5.0 + fuzz * 0.6;
        px.gloss = 0.0;
    });
}

fn stars_and_flakes(c: &mut Canvas, frog: Vec2, tries: usize, size: (f32, f32), color: Vec3) {
    for p in c.scatter(tries, 26.0 + size.1, size.1 * 2.6, frog) {
        let (r, turn) = (c.random_in(size.0, size.1), c.random_in(0.0, 1.0));
        c.snowflake(p, r, turn, color, 2.0);
    }
}

pub fn soft_shadow(c: &mut Canvas, poly: &[Vec2], center: Vec2, reach: f32, spread: f32, power: f32) {
    let shift = vec2(5.0, 8.0);
    let coarse = closed(poly, 6.0);
    c.near(center, reach + spread * 2.0, |i, q, c| {
        let d = signed_distance(q - shift, &coarse);
        c.px[i].color *= 1.0 - power * smoothstep(spread, -spread, d);
    });
}

pub fn fill_shape(c: &mut Canvas, poly: &[Vec2], center: Vec2, reach: f32, paint: impl Fn(Vec2, f32, &mut Px)) {
    let coarse = closed(poly, 4.0);
    c.shape(center, reach, |q| signed_distance(q + center, &coarse), |q, d, px| {
        paint(q + center, d, px);
    });
}

pub fn rim_line(c: &mut Canvas, poly: &[Vec2], width: f32, color: Vec3, bump: f32) {
    let line = resample(poly, 3.0);
    for s in line.windows(2) {
        c.stroke(s[0], s[1], (width, width), color, bump);
        c.near(s[0], width + 1.0, |i, _, c| c.px[i].gloss = 0.5);
    }
}

pub fn groove(floor: u32, rim: u32) -> GrooveStyle {
    GrooveStyle {
        floor: rgb(floor),
        floor_mix: 0.75,
        rim: rgb(rim),
        rim_mix: 0.85,
        depth: 9.0,
        rim_height: 4.5,
        stripes: None,
    }
}

/// Еловые лапы по углам кадра.
fn corner_branches(c: &mut Canvas, snow: f32) {
    let corners = [
        (vec2(-104.0, 30.0), vec2(1.0, 0.75)),
        (vec2(748.0, 30.0), vec2(-1.0, 0.75)),
        (vec2(-104.0, 470.0), vec2(1.0, -0.75)),
        (vec2(748.0, 470.0), vec2(-1.0, -0.75)),
    ];
    for (at, dir) in corners {
        for k in 0..5 {
            let turn = (k as f32 - 2.0) * 0.36;
            let len = 88.0 - (k as f32 - 2.0).abs() * 14.0;
            let d = Vec2::from_angle(turn).rotate(dir.normalize());
            c.fir_branch(at, at + d * len, 17.0, snow);
        }
    }
}

const BULBS: [u32; 5] = [0xff3b30, 0xffc21a, 0x35d04c, 0x3aa0ff, 0xff5ad0];

// ------------------------------------------------------------------ 1

fn sleigh() -> Level {
    let outline = polar(CENTER, |a| {
        let (x, y) = (355.0, 182.0);
        x * y / ((y * a.cos()).powi(2) + (x * a.sin()).powi(2)).sqrt() + 9.0 * (7.0 * a).sin()
    });
    let s = Spiral { center: CENTER, start: 205.0, turns: 1.55, spacing: 48.0 };
    let path = enter(vec2(-150.0, 250.0), vec2(0.3, -1.0), spiral_in(&outline, &s));
    Level {
        id: "ny01",
        name: "Санный путь",
        settings: r#"speed="0.38" start="26" score="900" colors="4" repeat="58" firespeed="8.5" mergespeed="0.07" powerfreq="1800" slowfactor="4.5" partime="55""#,
        frog: CENTER,
        tracks: vec![Track::new(&path, 14)],
        coins: vec![coin(-52.0, 62.0, 0), coin(700.0, 62.0, 25), coin(700.0, 436.0, 40)],
        paint: |c, l| {
            snow(c, rgb(0x9dbfe6), rgb(0xf4f8ff), 11);
            for p in c.scatter(400, 40.0, 58.0, l.frog) {
                let size = c.random_in(34.0, 52.0);
                c.fir_tree(p + vec2(0.0, size * 0.4), size, 0.45);
            }
            stars_and_flakes(c, l.frog, 160, (5.0, 9.0), rgb(0xffffff));
            c.carve(&l.tracks, &groove(0x7fb0e0, 0xffffff));
        },
        light: vec3(0.80, 0.72, 0.62),
        ambient: vec3(0.20, 0.26, 0.38),
        cover: None,
    }
}

// ------------------------------------------------------------------ 2

fn fir_outline() -> Vec<Vec2> {
    let half = [
        (0.0, 40.0),
        (132.0, 168.0),
        (92.0, 176.0),
        (212.0, 300.0),
        (160.0, 308.0),
        (300.0, 446.0),
    ];
    let mut out: Vec<Vec2> = half.iter().map(|&(x, y)| vec2(322.0 + x, y)).collect();
    out.extend(half.iter().rev().map(|&(x, y)| vec2(322.0 - x, y)));
    out
}

fn fir() -> Level {
    let center = vec2(322.0, 306.0);
    let s = Spiral { center, start: 158.0, turns: 1.27, spacing: 47.0 };
    let path = enter(vec2(-150.0, 380.0), vec2(1.0, 0.4), spiral_in(&fir_outline(), &s));
    Level {
        id: "ny02",
        name: "Ёлочка",
        settings: r#"speed="0.40" start="26" score="1200" colors="4" repeat="56" firespeed="8.5" mergespeed="0.07" powerfreq="1800" slowfactor="4.5" partime="65""#,
        frog: vec2(322.0, 312.0),
        tracks: vec![Track::new(&path, 24)],
        coins: vec![coin(60.0, 120.0, 0), coin(590.0, 120.0, 30), coin(680.0, 330.0, 45)],
        paint: |c, l| {
            snow(c, rgb(0x24386e), rgb(0x7f9fdc), 21);
            for p in c.scatter(300, 34.0, 70.0, l.frog) {
                c.glow(p, 40.0, rgb(0xffd890) * 0.10);
            }
            stars_and_flakes(c, l.frog, 260, (6.0, 13.0), rgb(0xdfeaff));
            let outline = fir_outline();
            soft_shadow(c, &outline, CENTER, 330.0, 30.0, 0.6);
            fill_shape(c, &outline, CENTER, 330.0, |p, d, px| {
                px.color = rgb(0x062414).lerp(rgb(0x12502a), fbm(p / 18.0, 3, 25));
                px.height += (d * 0.4).min(8.0);
            });
            let coarse = closed(&outline, 6.0);
            for _ in 0..15_000 {
                let p = vec2(c.random_in(0.0, 645.0), c.random_in(28.0, 470.0));
                let d = signed_distance(p, &coarse);
                if d > 22.0 {
                    continue;
                }
                let away = (p - vec2(322.0, 20.0)).normalize();
                let turn = c.random_in(-0.7, 0.7);
                let tip = p + Vec2::from_angle(turn).rotate(away) * c.random_in(8.0, 15.0);
                let lit = c.random();
                let color = rgb(0x08301a).lerp(rgb(0x2f8f48), lit * lit * smoothstep(40.0, -60.0, d));
                c.stroke(p, tip, (0.95, 0.35), color, 1.6);
            }
            c.carve(&l.tracks, &groove(0x3a2416, GOLD));
            for (k, p) in c.scatter(1200, 29.0, 24.0, l.frog).into_iter().enumerate() {
                if signed_distance(p, &coarse) < 6.0 {
                    c.bulb(p, 3.6, rgb(BULBS[k % 5]));
                }
            }
        },
        light: vec3(0.72, 0.72, 0.80),
        ambient: vec3(0.22, 0.24, 0.34),
        cover: None,
    }
}

// ------------------------------------------------------------------ 3

fn candy() -> Level {
    let mut path = vec![vec2(-45.0, 520.0), vec2(-45.0, 127.0)];
    path.extend(arc(vec2(30.0, 127.0), Vec2::splat(75.0), 180.0, 360.0));
    path.extend(arc(vec2(215.0, 334.0), Vec2::splat(110.0), 180.0, 90.0));
    path.extend(arc(vec2(430.0, 334.0), Vec2::splat(110.0), 90.0, 0.0));
    path.extend(arc(vec2(610.0, 122.0), Vec2::splat(70.0), 180.0, 360.0));
    path.push(vec2(680.0, 340.0));
    Level {
        id: "ny03",
        name: "Леденцовая река",
        settings: r#"speed="0.39" start="24" score="1400" colors="4" repeat="55" danger="480" slowdistance="440" firespeed="8.5" mergespeed="0.07" powerfreq="1800" slowfactor="4.5" partime="75""#,
        frog: vec2(322.0, 230.0),
        tracks: vec![Track::new(&path, 10)],
        coins: vec![coin(30.0, 200.0, 20), coin(610.0, 190.0, 0), coin(322.0, 90.0, 45)],
        paint: |c, l| {
            // Имбирный пряник.
            c.fill(|p, px| {
                let crumb = fbm(p / 7.0, 4, 31);
                let bake = fbm(p / 110.0, 3, 35);
                px.color = rgb(0x7a3f16).lerp(rgb(0xc9843c), bake * 0.7 + crumb * 0.3);
                px.height = crumb * 5.0 + bake * 14.0;
                if noise(p / 3.0, 36) > 0.86 {
                    px.height -= 1.6;
                    px.color *= 0.8;
                }
                px.gloss = 0.05;
            });
            // Глазурь: волны по краям и завитки.
            for (y, dir) in [(38.0, 1.0), (462.0, -1.0)] {
                for k in 0..54 {
                    let p = vec2(-100.0 + k as f32 * 16.0, y);
                    c.shape(p, 16.0, |q| q.length() - 11.0, |_, d, px| {
                        px.color = rgb(0xfff6ee);
                        px.height += (d * 1.4).min(6.0);
                        px.gloss = 0.4;
                    });
                    c.stroke(p, p + vec2(0.0, dir * 4.0), (5.0, 3.0), rgb(0xfff6ee), 3.0);
                }
            }
            for p in c.scatter(200, 46.0, 86.0, l.frog) {
                let turn = c.random() * TAU;
                let curl: Vec<Vec2> = (0..60)
                    .map(|k| {
                        let t = k as f32 / 60.0;
                        p + Vec2::from_angle(turn + t * 11.0) * (3.0 + t * 20.0)
                    })
                    .collect();
                rim_line(c, &curl, 2.2, rgb(0xfff3ea), 3.5);
            }
            let sprinkles = [0xff4d6d, 0xffd23f, 0x3ddc97, 0x4dabf7, 0xffffff];
            for (k, p) in c.scatter(1500, 27.0, 13.0, l.frog).into_iter().enumerate() {
                let d = Vec2::from_angle(c.random() * TAU) * 3.4;
                c.stroke(p - d, p + d, (1.7, 1.7), rgb(sprinkles[k % 5]), 2.4);
            }
            let style = GrooveStyle {
                floor: rgb(0xf6cdd3),
                floor_mix: 0.9,
                rim: rgb(0xffffff),
                rim_mix: 1.0,
                depth: 8.0,
                rim_height: 6.5,
                stripes: Some(rgb(0xd8102a)),
            };
            c.carve(&l.tracks, &style);
        },
        light: vec3(0.86, 0.78, 0.68),
        ambient: vec3(0.26, 0.22, 0.22),
        cover: None,
    }
}

// ------------------------------------------------------------------ 4

fn bauble() -> Level {
    let outline = polar(CENTER, |_| 192.0);
    let s = Spiral { center: CENTER, start: -112.0, turns: 1.98, spacing: 43.0 };
    let path = enter(vec2(60.0, -60.0), vec2(0.6, 1.0), spiral_in(&outline, &s));
    Level {
        id: "ny04",
        name: "Ёлочный шар",
        settings: r#"speed="0.42" start="26" score="1600" colors="4" repeat="54" danger="480" slowdistance="460" firespeed="8.5" mergespeed="0.07" powerfreq="1800" slowfactor="4.5" partime="80""#,
        frog: CENTER,
        tracks: vec![Track::new(&path, 12)],
        coins: vec![coin(40.0, 130.0, 0), coin(620.0, 110.0, 25), coin(610.0, 390.0, 40), coin(30.0, 390.0, 50)],
        paint: |c, l| {
            planks(c, rgb(0x2a1a12), rgb(0x7a5236), 41);
            for p in c.scatter(200, 60.0, 90.0, l.frog) {
                c.glow(p, 60.0, rgb(0xffb050) * 0.16);
            }
            corner_branches(c, 0.12);
            let disc = polar(CENTER, |_| 217.0);
            soft_shadow(c, &disc, CENTER, 230.0, 26.0, 0.75);
            fill_shape(c, &disc, CENTER, 222.0, |p, d, px| {
                let q = (p - CENTER) / 217.0;
                let z = (1.0 - q.length_squared()).max(0.0).sqrt();
                let lit = (vec3(q.x, q.y, z).dot(vec3(-0.45, -0.55, 0.7))).max(0.0);
                px.color = rgb(0x5c0410).lerp(rgb(0xff2a3a), lit.powf(1.3));
                // Золотой пояс с ромбами.
                let band = (p.y - CENTER.y).abs();
                let zig = 38.0 + 9.0 * ((p.x / 17.0).fract() - 0.5).abs() * 2.0;
                if band < zig && band > zig - 4.0 {
                    px.color = rgb(GOLD) * (0.5 + 0.7 * lit);
                }
                px.height = (d * 1.2).min(12.0);
                px.gloss = 0.35;
                let shine = smoothstep(0.34, 0.0, (q - vec2(-0.45, -0.55)).length());
                px.glow = Vec3::splat(0.30 * shine * shine);
            });
            stars_and_flakes(c, l.frog, 90, (7.0, 11.0), rgb(0xffe2b0));
            c.carve(&l.tracks, &groove(0x3c0a10, GOLD));
        },
        light: vec3(0.86, 0.78, 0.66),
        ambient: vec3(0.24, 0.20, 0.22),
        cover: None,
    }
}

// ------------------------------------------------------------------ 5

fn heart_outline() -> Vec<Vec2> {
    heart(Vec2::ZERO, 211.0).into_iter().map(|p| vec2(322.0 + p.x * 1.36, 213.0 + p.y)).collect()
}

fn mother_heart() -> Level {
    let center = vec2(322.0, 272.0);
    let s = Spiral { center, start: -58.0, turns: 1.72, spacing: 46.0 };
    let path = enter(vec2(330.0, -70.0), vec2(0.35, 1.0), spiral_in(&heart_outline(), &s));
    Level {
        id: "ny05",
        name: "Сердце для мамы",
        settings: r#"speed="0.42" start="30" score="2000" colors="5" repeat="54" firespeed="8.5" mergespeed="0.07" powerfreq="1800" slowfactor="4.5" partime="100""#,
        frog: center,
        tracks: vec![Track::new(&path, 16)],
        coins: vec![coin(-30.0, 400.0, 0), coin(675.0, 400.0, 25), coin(322.0, 82.0, 40)],
        paint: |c, l| {
            let rows = [
                "rrrrrrrrrrrr",
                "rrrwrrrrrwrr",
                "rrwwwrrrwwwr",
                "rwwwwwrwwwww",
                "rrwwwrrrwwwr",
                "rrrwrrrrrwrr",
                "rrrrrrrrrrrr",
                "gwgwgwgwgwgw",
                "wgwgwgwgwgwg",
                "rrrrrrrrrrrr",
                "rrwwrwwrrrrr",
                "rwwwwwwwrrrr",
                "rwwwwwwwrrrr",
                "rrwwwwwrrrrr",
                "rrrwwwrrrrrr",
                "rrrrwrrrrrrr",
                "rrrrrrrrrrrr",
                "wgwgwgwgwgwg",
                "gwgwgwgwgwgw",
            ];
            let palette = [('r', rgb(0xa81624)), ('w', rgb(0xf3e9dc)), ('g', rgb(0x1f6b3a))];
            knit(c, &rows, &palette, 51);
            let outline = heart_outline();
            let grown: Vec<Vec2> = outline
                .iter()
                .map(|p| *p + (*p - vec2(322.0, 230.0)).normalize_or_zero() * 25.0)
                .collect();
            soft_shadow(c, &grown, CENTER, 340.0, 22.0, 0.65);
            fill_shape(c, &grown, CENTER, 345.0, |p, d, px| {
                let nap = fbm(p / 60.0, 4, 55);
                px.color = rgb(0x6d0a24).lerp(rgb(0xe23a5e), nap) * (0.9 + 0.2 * noise(p * 2.0, 56));
                px.height = (d * 0.9).min(14.0) + nap * 6.0;
                px.gloss = 0.08;
            });
            rim_line(c, &grown, 3.2, rgb(GOLD), 3.0);
            for p in c.scatter(500, 32.0, 36.0, l.frog) {
                let (size, tilt) = (c.random_in(6.0, 9.0), c.random_in(-0.4, 0.4));
                let small: Vec<Vec2> = heart(Vec2::ZERO, size)
                    .into_iter()
                    .map(|q| p + Vec2::from_angle(tilt).rotate(q))
                    .collect();
                if signed_distance(p, &grown) < -14.0 {
                    fill_shape(c, &small, p, size * 1.3, |_, d, px| {
                        px.color = rgb(0xffc2cf);
                        px.height += (d * 1.5).min(4.0);
                        px.gloss = 0.4;
                    });
                }
            }
            c.carve(&l.tracks, &groove(0x3b0514, GOLD));
        },
        light: vec3(0.86, 0.78, 0.72),
        ambient: vec3(0.26, 0.21, 0.24),
        cover: None,
    }
}

// ------------------------------------------------------------------ 6

fn snowflake() -> Level {
    let outline = polar(CENTER, |a| 192.0 + 19.0 * (6.0 * a).cos());
    let s = Spiral { center: CENTER, start: 2.0, turns: 2.0, spacing: 43.0 };
    let path = enter(vec2(640.0, -60.0), vec2(0.0, 1.0), spiral_in(&outline, &s));
    Level {
        id: "ny06",
        name: "Снежинка",
        settings: r#"speed="0.44" start="28" score="2200" colors="5" repeat="53" danger="500" slowdistance="460" firespeed="8.5" mergespeed="0.07" powerfreq="1800" slowfactor="4.5" partime="110""#,
        frog: CENTER,
        tracks: vec![Track::new(&path, 20)],
        coins: vec![coin(20.0, 90.0, 0), coin(-20.0, 400.0, 25), coin(650.0, 400.0, 40)],
        paint: |c, l| {
            c.fill(|p, px| {
                let deep = fbm(p / 120.0, 5, 61);
                let crack = (fbm(p / 70.0, 5, 65) - 0.5).abs();
                let vein = smoothstep(0.022, 0.0, crack);
                let frost = fbm(p / 9.0, 3, 67);
                px.color = rgb(0x0b3a78).lerp(rgb(0x6cc4f0), deep * 0.9 + frost * 0.12)
                    .lerp(rgb(0xe6f6ff), vein * 0.65);
                px.height = deep * 12.0 - vein * 2.0 + frost * 0.8;
                px.gloss = 0.55;
            });
            c.snowflake(l.frog, 236.0, TAU / 12.0, rgb(0xbfe6ff), 4.0);
            stars_and_flakes(c, l.frog, 300, (10.0, 24.0), rgb(0xe9f8ff));
            c.carve(&l.tracks, &groove(0x0a2b5c, 0xe6f6ff));
        },
        light: vec3(0.76, 0.80, 0.86),
        ambient: vec3(0.22, 0.26, 0.34),
        cover: None,
    }
}

// ------------------------------------------------------------------ 7

fn garlands() -> Level {
    let mut one = Vec::new();
    for k in 0..=80 {
        let x = -150.0 + k as f32 * 10.0;
        one.push(vec2(x, 86.0 + 15.0 * (x / 46.0).sin() * smoothstep(660.0, 580.0, x)));
    }
    one.extend(arc(vec2(650.0, 128.0), Vec2::splat(42.0), -90.0, 90.0));
    for k in 0..=61 {
        let x = 650.0 - k as f32 * 10.0;
        one.push(vec2(x, 170.0 + 6.0 * (x / 40.0).sin() * smoothstep(640.0, 560.0, x)));
    }
    let two: Vec<Vec2> = one.iter().map(|p| vec2(644.0, 496.0) - *p).collect();
    Level {
        id: "ny07",
        name: "Две гирлянды",
        settings: r#"speed="0.32" start="16" score="2400" colors="5" repeat="54" danger="400" slowdistance="380" firespeed="8.5" mergespeed="0.07" powerfreq="1800" slowfactor="4.5" partime="125""#,
        frog: CENTER,
        tracks: vec![Track::new(&one, 10), Track::new(&two, 10)],
        coins: vec![
            (vec2(-50.0, 248.0), [Some(0), None]),
            (vec2(695.0, 248.0), [None, Some(0)]),
            (vec2(140.0, 248.0), [Some(40), Some(40)]),
        ],
        paint: |c, l| {
            planks(c, rgb(0x10283a), rgb(0x3f6f8c), 71);
            corner_branches(c, 0.3);
            for k in 0..22 {
                let x = -104.0 + k as f32 * 40.0;
                for (y, d) in [(36.0, 1.0), (460.0, -1.0)] {
                    c.fir_branch(vec2(x, y), vec2(x + 46.0, y + d * c_wave(k)), 13.0, 0.15);
                }
            }
            stars_and_flakes(c, l.frog, 60, (8.0, 14.0), rgb(0xcfe8ff));
            c.carve(&l.tracks, &groove(0x14202c, 0xc8d8e4));
            for (t, track) in l.tracks.iter().enumerate() {
                let mut k = 60;
                while k + 40 < track.pts.len() {
                    let dir = (track.pts[k + 3] - track.pts[k]).normalize();
                    let side = if (k / 34) % 2 == 0 { 1.0 } else { -1.0 };
                    let p = track.pts[k] + dir.perp() * side * 27.0;
                    let color = rgb(BULBS[(k / 34 + t * 2) % 5]);
                    if p.y < 440.0 && p.y > 56.0 {
                        c.bulb(p, 4.4, color);
                    }
                    k += 34;
                }
            }
        },
        light: vec3(0.68, 0.70, 0.78),
        ambient: vec3(0.20, 0.21, 0.28),
        cover: None,
    }
}

fn c_wave(k: i32) -> f32 {
    6.0 + 5.0 * (k as f32 * 1.7).sin()
}

// ------------------------------------------------------------------ 8

const SCARF_X: f32 = 384.0;

fn scarf(p: Vec2) -> f32 {
    let bend = 7.0 * (p.y / 60.0).sin();
    let side = (p.x - SCARF_X - bend).abs() - 30.0;
    let ends = (p.y - CENTER.y).abs() - 158.0;
    side.max(ends)
}

fn snowman() -> Level {
    let (big, small) = (vec2(168.0, 248.0), vec2(556.0, 248.0));
    let ring = |c: Vec2, a: f32, r: f32| c + Vec2::from_angle(a.to_radians()) * r;
    let mut p = vec![vec2(-150.0, 190.0), vec2(-60.0, 90.0)];
    for a in [-110.0, -90.0, -70.0, -48.0] {
        p.push(ring(big, a, 190.0));
    }
    // Через «шею» к маленькому кому и вокруг него против часовой стрелки.
    for a in [118.0, 90.0, 60.0, 30.0, 0.0, -30.0, -60.0, -90.0, -118.0] {
        p.push(ring(small, a, 137.0));
    }
    // Обратно через «шею» и внутрь большого кома.
    let mut a = 48.0;
    while a <= 505.0 {
        let t = (a - 48.0) / 457.0;
        p.push(ring(big, a, 190.0 - 44.0 * smoothstep(0.0, 0.42, t) - 34.0 * smoothstep(0.42, 1.0, t)));
        a += 22.0;
    }
    let track = Track::new(&spline(&p), 14).bury(|_, q| scarf(q) < -1.0);
    Level {
        id: "ny08",
        name: "Снеговик прилёг",
        settings: r#"speed="0.46" start="32" score="2600" colors="5" repeat="52" firespeed="8.5" mergespeed="0.07" powerfreq="1800" slowfactor="4.5" partime="125""#,
        frog: big,
        tracks: vec![track],
        coins: vec![coin(-45.0, 420.0, 0), coin(556.0, 330.0, 25), coin(700.0, 90.0, 50)],
        paint: |c, l| {
            snow(c, rgb(0x5a4f96), rgb(0xe0b8d8), 81);
            let (big, small) = (vec2(168.0, 248.0), vec2(556.0, 248.0));
            for (at, r) in [(big, 214.0), (small, 161.0)] {
                let disc = polar(at, |a| r + 2.5 * (9.0 * a).sin());
                soft_shadow(c, &disc, at, r, 26.0, 0.5);
                fill_shape(c, &disc, at, r + 6.0, |p, d, px| {
                    let q = (p - at) / r;
                    let lit = 0.75 - 0.35 * (q.x * 0.5 + q.y * 0.7) - 0.25 * q.length_squared();
                    let rough = fbm(p / 26.0, 4, 85);
                    px.color = rgb(0x8f9fd6).lerp(rgb(0xffffff), (lit + rough * 0.3).clamp(0.0, 1.0));
                    px.height = (d * 0.9).min(16.0) + rough * 9.0;
                });
            }
            for p in c.scatter(200, 34.0, 60.0, l.frog) {
                if p.distance(big) > 235.0 && p.distance(small) > 185.0 {
                    let size = c.random_in(30.0, 44.0);
                    c.fir_tree(p + vec2(0.0, size * 0.4), size, 0.5);
                }
            }
            // Лицо: угольки и морковка.
            for (dx, dy, r) in [(-34.0, -42.0, 9.0), (30.0, -42.0, 9.0)] {
                c.shape(small + vec2(dx, dy), r + 2.0, |q| q.length() - r, |q, d, px| {
                    px.color = rgb(0x14141c);
                    px.height += d * 1.5;
                    px.glow = Vec3::splat(0.5 * smoothstep(3.0, 0.0, (q + vec2(3.0, 3.0)).length()));
                });
            }
            for k in 0..5 {
                let a = (40.0 + k as f32 * 25.0).to_radians();
                let at = small + vec2(-2.0, -2.0) + Vec2::from_angle(a) * 46.0;
                c.shape(at, 7.0, |q| q.length() - 4.6, |_, d, px| {
                    px.color = rgb(0x14141c);
                    px.height += d * 1.6;
                });
            }
            c.stroke(small + vec2(-6.0, -8.0), small + vec2(52.0, 2.0), (10.0, 1.5), rgb(0xff7a1a), 7.0);
            c.carve(&l.tracks, &groove(0x7088c0, 0xffffff));
            // Шарф закрывает перекрёсток на «шее».
            c.near(vec2(SCARF_X, CENTER.y), 175.0, |i, p, c| {
                let shadow = smoothstep(16.0, -4.0, scarf(p - vec2(5.0, 6.0)));
                c.px[i].color *= 1.0 - 0.5 * shadow;
            });
            c.shape(vec2(SCARF_X, CENTER.y), 175.0, |q| scarf(q + vec2(SCARF_X, CENTER.y)), |q, d, px| {
                let stripe = ((q.y + 200.0) / 26.0) as i32 % 2 == 0;
                let u = (q.x / 5.0).fract().abs() - 0.5;
                let v = (q.y / 5.0 + u.abs() * 1.4).rem_euclid(1.0) - 0.5;
                let yarn = (1.0 - 3.0 * v * v).max(0.0);
                let base = if stripe { rgb(0xd01830) } else { rgb(0xf6efe2) };
                px.color = base * (0.45 + 0.6 * yarn);
                px.height = 13.0 + (d * 1.4).min(9.0) + yarn * 2.2;
                px.glow = Vec3::ZERO;
                px.gloss = 0.0;
            });
        },
        light: vec3(0.84, 0.72, 0.66),
        ambient: vec3(0.22, 0.24, 0.38),
        cover: Some(Box::new(|p| smoothstep(0.35, -0.35, scarf(p)))),
    }
}

// ------------------------------------------------------------------ 9

fn star_outline(grow: f32) -> Vec<Vec2> {
    star(Vec2::ZERO, 5, 238.0 + grow, 152.0 + grow * 0.8)
        .into_iter()
        .map(|p| vec2(322.0 + p.x * 1.28, 262.0 + p.y))
        .collect()
}

fn north_star() -> Level {
    let center = vec2(322.0, 256.0);
    let s = Spiral { center, start: -88.0, turns: 1.58, spacing: 45.0 };
    let path = enter(vec2(290.0, -80.0), vec2(0.15, 1.0), spiral_in(&star_outline(0.0), &s));
    Level {
        id: "ny09",
        name: "Полярная звезда",
        settings: r#"speed="0.46" start="32" score="2800" colors="6" repeat="52" firespeed="8.5" mergespeed="0.07" powerfreq="1800" slowfactor="4.5" partime="145""#,
        frog: center,
        tracks: vec![Track::new(&path, 25)],
        coins: vec![coin(130.0, 90.0, 0), coin(520.0, 90.0, 25), coin(-20.0, 390.0, 40), coin(660.0, 390.0, 50)],
        paint: |c, l| {
            night_sky(c, rgb(0x0a1440), rgb(0x1c2f6e), 91);
            // Северное сияние.
            c.fill(|p, px| {
                let wave = 150.0 + 70.0 * (p.x / 170.0).sin() + 60.0 * fbm(vec2(p.x / 90.0, 3.0), 3, 95);
                let h = p.y - wave;
                let ray = 0.55 + 0.45 * noise(vec2(p.x / 9.0, 0.0), 97);
                let k = smoothstep(26.0, 0.0, h) * smoothstep(-190.0, 0.0, h) * ray;
                px.glow += rgb(0x1fe0a0).lerp(rgb(0x8a4dff), (-h / 170.0).clamp(0.0, 1.0)) * k * 0.42;
            });
            stars_and_flakes(c, l.frog, 120, (5.0, 10.0), rgb(0xbcd4ff));
            let outline = star_outline(30.0);
            soft_shadow(c, &outline, CENTER, 380.0, 24.0, 0.5);
            let hub = vec2(322.0, 262.0);
            fill_shape(c, &outline, hub, 380.0, |p, d, px| {
                // Гранёная звезда: соседние грани освещены по-разному.
                let q = (p - hub) / vec2(1.28, 1.0);
                let sector = ((q.to_angle() / TAU + 0.25).rem_euclid(1.0) * 10.0) as i32;
                let facet = if sector % 2 == 0 { 1.0 } else { 0.55 };
                let brush = fbm(vec2(q.length() / 4.0, q.to_angle() * 9.0), 3, 99);
                px.color = rgb(0x8a5a10).lerp(rgb(0xffd76a), facet * 0.65 + brush * 0.3);
                px.height = 6.0 + (d * 1.2).min(9.0) + brush * 1.2;
                px.gloss = 0.35;
                px.glow = Vec3::ZERO;
            });
            c.carve(&l.tracks, &groove(0x2a1a52, 0xfff0c0));
        },
        light: vec3(0.78, 0.74, 0.70),
        ambient: vec3(0.22, 0.22, 0.32),
        cover: None,
    }
}

// ------------------------------------------------------------------ 10

const RIBBON: f32 = 27.0;

fn ribbon(p: Vec2) -> f32 {
    let q = (p - CENTER).abs();
    let cross = (q.x - RIBBON).min(q.y - RIBBON);
    let box_edge = (q - vec2(352.0, 214.0)).max_element();
    cross.max(box_edge)
}

fn gift() -> Level {
    let outline = round_rect(CENTER, vec2(326.0, 190.0), 60.0);
    let s = Spiral { center: CENTER, start: 203.0, turns: 1.6, spacing: 46.0 };
    let path = enter(vec2(-150.0, 250.0), vec2(0.4, -1.0), spiral_in(&outline, &s));
    let track = Track::new(&path, 14).bury(|_, q| ribbon(q) < -1.0);
    Level {
        id: "ny10",
        name: "Подарок под ёлкой",
        settings: r#"speed="0.48" start="34" score="3100" colors="6" repeat="51" firespeed="8.5" mergespeed="0.07" powerfreq="1800" slowfactor="4.5" partime="155""#,
        frog: CENTER,
        tracks: vec![track],
        coins: vec![coin(-58.0, 445.0, 0), coin(180.0, 170.0, 30), coin(480.0, 170.0, 45), coin(170.0, 330.0, 55)],
        paint: |c, l| {
            planks(c, rgb(0x3a2214), rgb(0x9a6a42), 101);
            corner_branches(c, 0.2);
            let sheet = round_rect(CENTER, vec2(352.0, 214.0), 14.0);
            soft_shadow(c, &sheet, CENTER, 380.0, 26.0, 0.7);
            fill_shape(c, &sheet, CENTER, 420.0, |p, d, px| {
                // Обёрточная бумага: косая клетка и золотые звёздочки.
                let q = vec2(p.x + p.y, p.x - p.y) / 46.0;
                let cell = q.floor();
                let f = q - cell - 0.5;
                let even = (cell.x + cell.y) as i32 % 2 == 0;
                let paper = if even { rgb(0x0e6b5c) } else { rgb(0x0a5a4e) };
                let a = f.to_angle();
                let r = f.length() * (1.0 + 0.45 * (a * 5.0).cos());
                let gold = smoothstep(0.24, 0.20, r);
                let crease = fbm(p / 80.0, 3, 105);
                px.color = paper.lerp(rgb(GOLD), gold) * (0.8 + 0.4 * crease);
                px.height = (d * 1.5).min(10.0) + crease * 10.0 + gold * 0.8;
                px.gloss = 0.25;
            });
            c.carve(&l.tracks, &groove(0x04302a, GOLD));
            c.near(CENTER, 420.0, |i, p, c| {
                let shadow = smoothstep(12.0, -3.0, ribbon(p - vec2(3.0, 5.0)));
                c.px[i].color *= 1.0 - 0.5 * shadow;
            });
            c.shape(CENTER, 420.0, |q| ribbon(q + CENTER), |q, d, px| {
                let along = if q.x.abs() < RIBBON { q.y } else { q.x };
                let across = if q.x.abs() < RIBBON { q.x } else { q.y };
                let satin = 0.5 + 0.5 * (across / RIBBON * 2.6 + (along / 70.0).sin() * 0.8).sin();
                px.color = rgb(0x8a0616).lerp(rgb(0xff3448), satin * 0.85);
                if (3.0..5.5).contains(&d) {
                    px.color = rgb(GOLD);
                }
                px.height = 13.0 + (d * 1.5).min(6.0) + satin * 1.5;
                px.glow = Vec3::ZERO;
                px.gloss = 0.4;
            });
        },
        light: vec3(0.86, 0.80, 0.72),
        ambient: vec3(0.24, 0.22, 0.24),
        cover: Some(Box::new(|p| smoothstep(0.35, -0.35, ribbon(p)))),
    }
}

// ------------------------------------------------------------------ 11

/// Кусочки пути: видимые штрихи цифр и подземные переходы между ними.
fn year_track() -> Track {
    let two = |x: f32| {
        let mut p = vec![vec2(x, 150.0)];
        p.extend(arc(vec2(x + 65.0, 127.0), Vec2::splat(65.0), 180.0, 385.0));
        p.extend(arc(vec2(x + 24.0, 281.0), Vec2::splat(24.0), 215.0, 90.0));
        p.push(vec2(x + 135.0, 305.0));
        p
    };
    let zero = arc(vec2(216.0, 184.0), vec2(68.0, 122.0), 72.0, -252.0);
    let seven = {
        let mut p = vec![vec2(545.0, 64.0)];
        p.extend(arc(vec2(652.0, 94.0), Vec2::splat(30.0), -90.0, 25.0));
        p.push(vec2(592.0, 300.0));
        p
    };
    let first = |v: &[Vec2]| v[0];
    let last = |v: &[Vec2]| v[v.len() - 1];
    let (a, b) = (two(-48.0), two(352.0));
    let pieces = [
        (spline(&[vec2(-170.0, 250.0), vec2(-110.0, 245.0), vec2(-62.0, 200.0), first(&a)]), true),
        (a.clone(), false),
        (spline(&[last(&a), vec2(150.0, 318.0), vec2(200.0, 316.0), first(&zero)]), true),
        (zero.clone(), false),
        (spline(&[last(&zero), vec2(262.0, 326.0), vec2(325.0, 270.0), first(&b)]), true),
        (b.clone(), false),
        (spline(&[last(&b), vec2(522.0, 250.0), vec2(514.0, 130.0), first(&seven)]), true),
        (seven, false),
    ];
    let mut poly = Vec::new();
    let mut hidden = Vec::new();
    for (points, buried) in &pieces {
        let fine = resample(points, 1.0);
        hidden.extend(std::iter::repeat_n(*buried, fine.len()));
        poly.extend(fine);
    }
    let track = Track::new(&poly, 9);
    // Сглаживание чуть укорачивает путь, поэтому индексы пересчитываем.
    let ratio = (hidden.len() - 1) as f32 / (track.pts.len() - 1) as f32;
    track.bury(|i, _| hidden[(i as f32 * ratio) as usize])
}

fn year() -> Level {
    Level {
        id: "ny11",
        name: "2027",
        settings: r#"speed="0.44" start="24" score="3200" colors="6" repeat="56" firespeed="8.5" mergespeed="0.07" powerfreq="1800" slowfactor="4.5" partime="175""#,
        frog: vec2(322.0, 396.0),
        tracks: vec![year_track()],
        coins: vec![coin(20.0, 400.0, 0), coin(660.0, 400.0, 25), coin(216.0, 184.0, 50)],
        paint: |c, l| {
            night_sky(c, rgb(0x120a34), rgb(0x3a1450), 111);
            let shows = [
                (vec2(-40.0, 380.0), 78.0, 0xffc24a),
                (vec2(120.0, 420.0), 52.0, 0xff5a7a),
                (vec2(520.0, 412.0), 62.0, 0x5ad0ff),
                (vec2(690.0, 370.0), 84.0, 0xffd76a),
                (vec2(120.0, 90.0), 46.0, 0x8aff9a),
                (vec2(505.0, 120.0), 44.0, 0xff8ae0),
                (vec2(716.0, 130.0), 50.0, 0x9ab0ff),
            ];
            for (at, r, color) in shows {
                let color = rgb(color);
                c.glow(at, r * 1.5, color * 0.28);
                for k in 0..46 {
                    let d = Vec2::from_angle(k as f32 / 46.0 * TAU + c.random() * 0.1);
                    let len = r * c.random_in(0.72, 1.0);
                    let sag = vec2(0.0, len * 0.09);
                    for s in 0..9 {
                        let t = 0.2 + 0.8 * s as f32 / 9.0;
                        let p = at + d * len * t + sag * t * t;
                        c.glow(p, 1.5 + 1.8 * t, color * (0.3 + 0.9 * t));
                    }
                }
            }
            for _ in 0..900 {
                let p = vec2(c.random_in(-100.0, 745.0), c.random_in(30.0, 475.0));
                let size = c.random_in(0.8, 2.2);
                c.glow(p, size, rgb(0xffdf90) * 0.8);
            }
            let mut style = groove(0x4a1030, 0xffcf55);
            style.rim_mix = 1.0;
            style.rim_height = 6.0;
            c.carve(&l.tracks, &style);
        },
        light: vec3(0.90, 0.82, 0.72),
        ambient: vec3(0.26, 0.22, 0.34),
        cover: None,
    }
}

// ------------------------------------------------------------------ 12

fn roman(c: &mut Canvas, at: Vec2, up: Vec2, text: &str) {
    let right = vec2(-up.y, up.x);
    let widths: Vec<f32> = text.chars().map(|g| if g == 'I' { 5.5 } else { 11.0 }).collect();
    let mut x = -widths.iter().sum::<f32>() / 2.0;
    for (glyph, w) in text.chars().zip(widths) {
        let place = |u: f32, v: f32| at + right * (x + u) + up * v;
        let m = w / 2.0;
        let strokes: &[(f32, f32, f32, f32)] = match glyph {
            'I' => &[(0.0, -10.0, 0.0, 10.0)],
            'V' => &[(-4.0, 10.0, 0.0, -10.0), (4.0, 10.0, 0.0, -10.0)],
            _ => &[(-4.0, 10.0, 4.0, -10.0), (4.0, 10.0, -4.0, -10.0)],
        };
        for &(x0, y0, x1, y1) in strokes {
            c.stroke(place(m + x0, y0), place(m + x1, y1), (1.5, 1.5), rgb(0xffd873), 3.0);
        }
        x += w;
    }
}

fn chimes() -> Level {
    let start = 100.0f32;
    let mut ring = Vec::new();
    for k in 0..=1000 {
        let a = 692.0 * k as f32 / 1000.0;
        let r = 192.0 - 83.0 * smoothstep(290.0, 415.0, a);
        ring.push(CENTER + Vec2::from_angle((start + a).to_radians()) * r);
    }
    let path = enter(vec2(560.0, 540.0), vec2(-0.7, -1.0), ring);
    Level {
        id: "ny12",
        name: "Двенадцать ударов",
        settings: r#"speed="0.52" start="28" score="3800" colors="6" repeat="50" danger="480" slowdistance="460" slowfactor="4.5" firespeed="8.5" mergespeed="0.07" powerfreq="1800" partime="195""#,
        frog: CENTER,
        tracks: vec![Track::new(&path, 10)],
        coins: vec![coin(30.0, 100.0, 0), coin(615.0, 100.0, 25), coin(10.0, 400.0, 40), coin(655.0, 330.0, 55)],
        paint: |c, l| {
            // Кирпичная кладка со снегом в швах.
            c.fill(|p, px| {
                let row = (p.y / 17.0).floor();
                let x = p.x / 38.0 + if row as i32 % 2 == 0 { 0.5 } else { 0.0 };
                let (u, v) = (x.fract().abs(), (p.y / 17.0).fract());
                let brick = noise(vec2(x.floor() * 5.1, row * 3.7), 121);
                let seam = smoothstep(0.0, 0.06, u.min(1.0 - u)) * smoothstep(0.0, 0.13, v.min(1.0 - v));
                let rough = fbm(p / 6.0, 3, 125);
                px.color = rgb(0x5a1410).lerp(rgb(0xa8382a), brick * 0.7 + rough * 0.3);
                px.color = rgb(0x2c1a1c).lerp(px.color, seam);
                let frost = smoothstep(0.56, 0.74, fbm(p / 44.0, 4, 127) + (0.35 - v) * 0.28);
                px.color = px.color.lerp(rgb(0xeaf2ff), frost);
                px.height = seam * 5.0 + rough * 2.0 + frost * 3.0;
                px.gloss = 0.03;
            });
            let dial = polar(CENTER, |_| 217.0);
            soft_shadow(c, &dial, CENTER, 225.0, 26.0, 0.75);
            fill_shape(c, &dial, CENTER, 224.0, |p, d, px| {
                let brush = fbm(vec2(p.distance(CENTER) / 3.0, (p - CENTER).to_angle() * 14.0), 3, 129);
                px.color = rgb(0x070b16).lerp(rgb(0x22304e), brush);
                px.height = 10.0 + brush * 0.8;
                px.gloss = 0.3;
                if d < 5.0 {
                    px.color = rgb(GOLD);
                    px.height = 10.0 + (d * 2.0).min(5.0);
                    px.gloss = 0.5;
                }
            });
            let names = [
                (8, "VIII"), (9, "IX"), (10, "X"), (11, "XI"), (12, "XII"),
                (1, "I"), (2, "II"), (3, "III"), (4, "IV"),
            ];
            for (hour, text) in names {
                let up = Vec2::from_angle((hour as f32 / 12.0 - 0.25) * TAU);
                roman(c, l.frog + up * 151.0, up, text);
            }
            // Обе стрелки на двенадцати.
            for (len, w, dx) in [(84.0, 4.6, -1.5), (74.0, 6.0, 1.5)] {
                let at = l.frog + vec2(dx, 0.0);
                c.stroke(at, at - vec2(0.0, len), (w, 1.2), rgb(0xffd873), 5.0);
            }
            c.carve(&l.tracks, &groove(0x0a1226, 0xffcf60));
        },
        light: vec3(0.86, 0.80, 0.74),
        ambient: vec3(0.24, 0.22, 0.28),
        cover: None,
    }
}
