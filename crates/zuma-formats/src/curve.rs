//! Бинарный формат кривых `CURV` v1/v2 (docs/01, раздел 2).

use glam::Vec2;
use thiserror::Error;

const MAGIC: &[u8; 4] = b"CURV";
const MAX_EDITOR_BLOB: u32 = 1_000_000;
const MAX_POINTS: i32 = 200_000;
/// Цена единицы дельты `dx/dy` в пикселях.
const DELTA_SCALE: f32 = 0.01;
/// Полуширина окна (в точках) для сглаженной касательной.
const TANGENT_WINDOW: usize = 4;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CurveError {
    #[error("нет сигнатуры CURV")]
    BadMagic,
    #[error("неподдерживаемая версия кривой: {0}")]
    BadVersion(u32),
    #[error("блок редактора слишком велик: {0} байт")]
    EditorBlobTooLarge(u32),
    #[error("недопустимое число точек: {0}")]
    BadPointCount(i32),
    #[error("файл кривой обрывается раньше времени")]
    Truncated,
    #[error("в кривой есть нечисловые координаты")]
    NotFinite,
    #[error("шаг между точками {0} не помещается в формат v2")]
    StepTooLarge(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WayPoint {
    /// Координаты в каноническом пространстве 640×480.
    pub pos: Vec2,
    /// Единичная касательная вдоль пути.
    pub tangent: Vec2,
    /// Шар в туннеле: пули его игнорируют.
    pub in_tunnel: bool,
    /// 0 — рисуется под перекрытием, 1 — поверх.
    pub priority: u8,
}

/// Предвычисленная кривая: выборка по координате пути за O(1).
#[derive(Debug, Clone, PartialEq)]
pub struct CurvePath {
    points: Vec<WayPoint>,
}

/// Исходная точка кривой: позиция, туннель, приоритет.
pub type RawPoint = (Vec2, bool, u8);

struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], CurveError> {
        let (head, tail) = self.data.split_at_checked(n).ok_or(CurveError::Truncated)?;
        self.data = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], CurveError> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn u32(&mut self) -> Result<u32, CurveError> {
        self.array().map(u32::from_le_bytes)
    }

    fn f32(&mut self) -> Result<f32, CurveError> {
        self.array().map(f32::from_le_bytes)
    }

    fn full_point(&mut self) -> Result<RawPoint, CurveError> {
        let pos = Vec2::new(self.f32()?, self.f32()?);
        let [tunnel, priority] = self.array()?;
        Ok((pos, tunnel != 0, priority))
    }
}

impl CurvePath {
    pub fn parse(data: &[u8]) -> Result<Self, CurveError> {
        let mut r = Reader { data };
        if &r.array::<4>()? != MAGIC {
            return Err(CurveError::BadMagic);
        }
        let version = r.u32()?;
        if !(1..=2).contains(&version) {
            return Err(CurveError::BadVersion(version));
        }
        let _is_linear = r.u32()?;
        let blob = r.u32()?;
        if blob > MAX_EDITOR_BLOB {
            return Err(CurveError::EditorBlobTooLarge(blob));
        }
        r.take(blob as usize)?;
        let count = i32::from_le_bytes(r.array()?);
        if !(2..=MAX_POINTS).contains(&count) {
            return Err(CurveError::BadPointCount(count));
        }

        let mut raw = Vec::with_capacity(count as usize);
        raw.push(r.full_point()?);
        let mut pos = raw[0].0;
        for _ in 1..count {
            if version == 1 {
                raw.push(r.full_point()?);
            } else {
                // Дельты строго знаковые (на ARM `char` из C-версии ломал кривые).
                let [dx, dy, tunnel, priority] = r.array()?;
                pos += Vec2::new(f32::from(dx as i8), f32::from(dy as i8)) * DELTA_SCALE;
                raw.push((pos, tunnel != 0, priority));
            }
        }
        Self::from_points(&raw)
    }

    /// Строит кривую из точек, идущих с шагом около 1 px.
    pub fn from_points(raw: &[RawPoint]) -> Result<Self, CurveError> {
        if raw.len() < 2 {
            return Err(CurveError::BadPointCount(raw.len() as i32));
        }
        if raw.iter().any(|(p, ..)| !p.is_finite()) {
            return Err(CurveError::NotFinite);
        }
        let last = raw.len() - 1;
        let points = raw
            .iter()
            .enumerate()
            .map(|(i, &(pos, in_tunnel, priority))| {
                let from = raw[i.saturating_sub(TANGENT_WINDOW)].0;
                let to = raw[(i + TANGENT_WINDOW).min(last)].0;
                WayPoint { pos, tangent: (to - from).normalize_or_zero(), in_tunnel, priority }
            })
            .collect();
        Ok(Self { points })
    }

    /// Кодирует кривую в формат v2, не накапливая ошибку округления.
    pub fn encode_v2(&self) -> Result<Vec<u8>, CurveError> {
        let first = self.points[0];
        let mut out = Vec::with_capacity(30 + self.points.len() * 4);
        out.extend_from_slice(MAGIC);
        for v in [2u32, 1, 0, self.points.len() as u32] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&first.pos.x.to_le_bytes());
        out.extend_from_slice(&first.pos.y.to_le_bytes());
        out.extend_from_slice(&[u8::from(first.in_tunnel), first.priority]);

        let mut decoded = first.pos;
        for (i, p) in self.points.iter().enumerate().skip(1) {
            let step = ((p.pos - decoded) / DELTA_SCALE).round();
            if step.abs().max_element() > 127.0 {
                return Err(CurveError::StepTooLarge(i));
            }
            decoded += step * DELTA_SCALE;
            out.extend_from_slice(&[
                step.x as i8 as u8,
                step.y as i8 as u8,
                u8::from(p.in_tunnel),
                p.priority,
            ]);
        }
        Ok(out)
    }

    pub fn points(&self) -> &[WayPoint] {
        &self.points
    }

    /// Длина пути в waypoint'ах.
    pub fn length(&self) -> f32 {
        (self.points.len() - 1) as f32
    }

    /// Выборка по дробной координате. До начала пути точка продолжается
    /// по касательной, чтобы шары плавно выезжали из-за края экрана.
    pub fn sample(&self, wp: f32) -> WayPoint {
        let last = self.points.len() - 1;
        if wp <= 0.0 {
            let mut p = self.points[0];
            p.pos += p.tangent * wp;
            return p;
        }
        let clamped = wp.min(last as f32);
        let i = clamped as usize;
        let (a, b) = (self.points[i], self.points[(i + 1).min(last)]);
        let t = clamped - i as f32;
        WayPoint {
            pos: a.pos.lerp(b.pos, t),
            tangent: a.tangent.lerp(b.tangent, t).normalize_or_zero(),
            ..a
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave() -> Vec<RawPoint> {
        // Синусоида с шагом по дуге около 1 px.
        let mut pos = Vec2::new(-20.0, 100.0);
        (0..600)
            .map(|i| {
                let out = (pos, (200..240).contains(&i), u8::from(i >= 240));
                pos += Vec2::from_angle((i as f32 * 0.02).sin());
                out
            })
            .collect()
    }

    #[test]
    fn v2_roundtrip_keeps_points_and_flags() {
        let path = CurvePath::from_points(&wave()).unwrap();
        let back = CurvePath::parse(&path.encode_v2().unwrap()).unwrap();
        assert_eq!(back.points().len(), path.points().len());
        for (a, b) in path.points().iter().zip(back.points()) {
            assert!(a.pos.distance(b.pos) < 0.02, "{a:?} {b:?}");
            assert_eq!((a.in_tunnel, a.priority), (b.in_tunnel, b.priority));
        }
    }

    #[test]
    fn negative_deltas_are_signed() {
        let raw: Vec<RawPoint> =
            (0..50).map(|i| (Vec2::new(-(i as f32), -(i as f32) * 0.5), false, 0)).collect();
        let back =
            CurvePath::parse(&CurvePath::from_points(&raw).unwrap().encode_v2().unwrap()).unwrap();
        assert!(back.points()[49].pos.distance(Vec2::new(-49.0, -24.5)) < 0.02);
    }

    #[test]
    fn sample_extends_before_start_and_clamps_at_end() {
        let raw: Vec<RawPoint> = (0..100).map(|i| (Vec2::new(i as f32, 5.0), false, 0)).collect();
        let path = CurvePath::from_points(&raw).unwrap();
        assert_eq!(path.sample(-32.0).pos, Vec2::new(-32.0, 5.0));
        assert_eq!(path.sample(10.5).pos, Vec2::new(10.5, 5.0));
        assert_eq!(path.sample(1e6).pos, Vec2::new(99.0, 5.0));
    }

    #[test]
    fn broken_files_are_errors_not_panics() {
        let good = CurvePath::from_points(&wave()).unwrap().encode_v2().unwrap();
        assert_eq!(CurvePath::parse(b"JUNKJUNK"), Err(CurveError::BadMagic));
        for cut in [0, 3, 10, 20, 27, good.len() - 1] {
            assert!(CurvePath::parse(&good[..cut]).is_err(), "cut {cut}");
        }
        let mut bad = good.clone();
        bad[4] = 9;
        assert_eq!(CurvePath::parse(&bad), Err(CurveError::BadVersion(9)));
        bad = good;
        bad[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(CurvePath::parse(&bad), Err(CurveError::EditorBlobTooLarge(u32::MAX)));
    }
}
