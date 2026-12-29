//! Построение кривых: контуры, спирали внутрь контура, сглаживание.
//! Всё в координатах симуляции; видимая область: x −104..749, y 0..480.

use std::f32::consts::TAU;

use glam::{Vec2, vec2};
use zuma_formats::CurvePath;

/// Путь шаров с шагом 1 px и подземные участки (диапазоны индексов).
#[derive(Clone)]
pub struct Track {
    pub pts: Vec<Vec2>,
    pub tunnels: Vec<(usize, usize)>,
}

impl Track {
    pub fn new(poly: &[Vec2], smoothing: usize) -> Self {
        let mut pts = resample(poly, 1.0);
        for _ in 0..3 {
            pts = smooth(&pts, smoothing);
        }
        Self { pts: resample(&pts, 1.0), tunnels: Vec::new() }
    }

    /// Прячет под землю участки, где выполняется условие.
    pub fn bury(mut self, hidden: impl Fn(usize, Vec2) -> bool) -> Self {
        let mut from = None;
        for (i, &p) in self.pts.iter().enumerate() {
            match (hidden(i, p), from) {
                (true, None) => from = Some(i),
                (false, Some(a)) => {
                    self.tunnels.push((a, i - 1));
                    from = None;
                }
                _ => {}
            }
        }
        if let Some(a) = from {
            self.tunnels.push((a, self.pts.len() - 1));
        }
        self
    }

    pub fn is_buried(&self, i: usize) -> bool {
        self.tunnels.iter().any(|&(a, b)| (a..=b).contains(&i))
    }

    pub fn to_curve(&self) -> CurvePath {
        let raw: Vec<_> = self
            .pts
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                // Шар недоступен, как только его центр ушёл под перекрытие;
                // нижним слоем рисуется чуть раньше, ещё на подходе.
                let hidden = self.tunnels.iter().any(|&(a, b)| i >= a && i <= b);
                let below = self.tunnels.iter().any(|&(a, b)| i + 22 >= a && i <= b + 22);
                (p, hidden, u8::from(!below))
            })
            .collect();
        CurvePath::from_points(&raw).expect("корректная кривая")
    }

    /// Самый крутой поворот: радиус и место. На слишком крутых шары слипаются.
    pub fn tightest(&self) -> (f32, Vec2) {
        let step = 10;
        (step..self.pts.len() - step)
            .map(|i| {
                let a = self.pts[i] - self.pts[i - step];
                let b = self.pts[i + step] - self.pts[i];
                (step as f32 / a.angle_between(b).abs().max(1e-4), self.pts[i])
            })
            .fold((f32::MAX, Vec2::ZERO), |best, r| if r.0 < best.0 { r } else { best })
    }
}

pub fn resample(poly: &[Vec2], step: f32) -> Vec<Vec2> {
    let mut out = vec![poly[0]];
    let mut need = step;
    for pair in poly.windows(2) {
        let (mut a, b) = (pair[0], pair[1]);
        let mut len = a.distance(b);
        while len >= need {
            a = a.lerp(b, need / len);
            out.push(a);
            len -= need;
            need = step;
        }
        need -= len;
    }
    out
}

/// Прореженный контур, который гарантированно замкнут.
pub fn closed(poly: &[Vec2], step: f32) -> Vec<Vec2> {
    let mut out = resample(poly, step);
    out.push(poly[0]);
    out
}

/// Скользящее среднее; у концов окно сужается, поэтому они остаются на месте.
fn smooth(pts: &[Vec2], radius: usize) -> Vec<Vec2> {
    (0..pts.len())
        .map(|i| {
            let r = radius.min(i).min(pts.len() - 1 - i);
            pts[i - r..=i + r].iter().sum::<Vec2>() / (2 * r + 1) as f32
        })
        .collect()
}

/// Сплайн Катмулла — Рома через опорные точки.
pub fn spline(points: &[Vec2]) -> Vec<Vec2> {
    let at = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
    let mut out = Vec::new();
    for i in 0..points.len() as isize - 1 {
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..40 {
            let t = k as f32 / 40.0;
            let (t2, t3) = (t * t, t * t * t);
            out.push(
                0.5 * (2.0 * p1
                    + (p2 - p0) * t
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                    + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3),
            );
        }
    }
    out.push(points[points.len() - 1]);
    out
}

/// Плавный подъезд: кубическая кривая Безье с заданными направлениями концов.
pub fn approach(from: Vec2, from_dir: Vec2, to: Vec2, to_dir: Vec2) -> Vec<Vec2> {
    let k = from.distance(to) * 0.4;
    let (c1, c2) = (from + from_dir.normalize() * k, to - to_dir.normalize() * k);
    (0..=60)
        .map(|i| {
            let t = i as f32 / 60.0;
            let u = 1.0 - t;
            from * (u * u * u) + c1 * (3.0 * u * u * t) + c2 * (3.0 * u * t * t) + to * (t * t * t)
        })
        .collect()
}

pub fn arc(center: Vec2, radius: Vec2, from_deg: f32, to_deg: f32) -> Vec<Vec2> {
    (0..=80)
        .map(|i| {
            let a = (from_deg + (to_deg - from_deg) * i as f32 / 80.0).to_radians();
            center + Vec2::from_angle(a) * radius
        })
        .collect()
}

/// Замкнутый контур, заданный радиусом от угла.
pub fn polar(center: Vec2, r: impl Fn(f32) -> f32) -> Vec<Vec2> {
    (0..=720)
        .map(|i| {
            let a = i as f32 / 720.0 * TAU;
            center + Vec2::from_angle(a) * r(a)
        })
        .collect()
}

pub fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

pub fn polyline_distance(p: Vec2, poly: &[Vec2]) -> f32 {
    poly.windows(2).map(|s| segment_distance(p, s[0], s[1])).fold(f32::MAX, f32::min)
}

pub fn inside(p: Vec2, poly: &[Vec2]) -> bool {
    let mut odd = false;
    for s in poly.windows(2) {
        if (s[0].y > p.y) != (s[1].y > p.y)
            && p.x < s[0].x + (p.y - s[0].y) / (s[1].y - s[0].y) * (s[1].x - s[0].x)
        {
            odd = !odd;
        }
    }
    odd
}

/// Расстояние до контура: отрицательное внутри.
pub fn signed_distance(p: Vec2, poly: &[Vec2]) -> f32 {
    let d = polyline_distance(p, poly);
    if inside(p, poly) { -d } else { d }
}

pub struct Spiral {
    pub center: Vec2,
    /// Угол начала в градусах (0 — вправо, 90 — вниз).
    pub start: f32,
    /// Число оборотов; отрицательное — против часовой стрелки.
    pub turns: f32,
    pub spacing: f32,
}

/// Спираль вдоль контура внутрь. Соседние витки разделяет постоянный отступ
/// от контура, а не масштаб, поэтому они не слипаются во впадинах фигуры.
pub fn spiral_in(outline: &[Vec2], s: &Spiral) -> Vec<Vec2> {
    let outline = closed(outline, 3.0);
    let steps = (s.turns.abs() * 480.0) as usize;
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32 * s.turns.abs();
            let dir = Vec2::from_angle((s.start + 360.0 * t * s.turns.signum()).to_radians());
            let inset = t * s.spacing;
            let (mut lo, mut hi) = (0.0f32, 420.0f32);
            for _ in 0..22 {
                let mid = (lo + hi) * 0.5;
                if -signed_distance(s.center + dir * mid, &outline) > inset {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            s.center + dir * lo
        })
        .collect()
}

/// Склеивает подъезд из-за края экрана с готовой фигурой.
pub fn enter(from: Vec2, from_dir: Vec2, mut figure: Vec<Vec2>) -> Vec<Vec2> {
    let dir = figure[3.min(figure.len() - 1)] - figure[0];
    let mut path = approach(from, from_dir, figure[0], dir);
    path.pop();
    path.append(&mut figure);
    path
}

pub fn heart(center: Vec2, size: f32) -> Vec<Vec2> {
    (0..=360)
        .map(|i| {
            let t = (i as f32).to_radians();
            let x = 16.0 * t.sin().powi(3);
            let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
            center + vec2(x, -y) * size / 16.0
        })
        .collect()
}

pub fn star(center: Vec2, points: usize, outer: f32, inner: f32) -> Vec<Vec2> {
    (0..=points * 2)
        .map(|i| {
            let a = (i as f32 / (points * 2) as f32 - 0.25) * TAU;
            center + Vec2::from_angle(a) * if i % 2 == 0 { outer } else { inner }
        })
        .collect()
}

pub fn round_rect(center: Vec2, half: Vec2, r: f32) -> Vec<Vec2> {
    let mut out = Vec::new();
    for (k, corner) in [vec2(1.0, 1.0), vec2(-1.0, 1.0), vec2(-1.0, -1.0), vec2(1.0, -1.0)]
        .into_iter()
        .enumerate()
    {
        let c = center + corner * (half - Vec2::splat(r));
        out.extend(arc(c, Vec2::splat(r), k as f32 * 90.0, (k + 1) as f32 * 90.0));
    }
    out.push(out[0]);
    out
}
