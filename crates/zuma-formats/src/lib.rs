//! Форматы данных: кривые `CURV` (.dat) и `levels.xml`.
//! Без графики, звука и `unsafe`.
#![forbid(unsafe_code)]

pub mod curve;
pub mod levels_xml;

pub use curve::{CurveError, CurvePath, WayPoint};
pub use levels_xml::{LevelGraphics, LevelsFile, Settings, TreasurePoint, XmlError};
