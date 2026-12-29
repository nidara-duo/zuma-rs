//! Детерминированное ядро игры: 100 тиков в секунду, пространство 640×480.
//! Не знает про окно, звук и файлы; наружу отдаёт только состояние и события.
#![forbid(unsafe_code)]

pub mod board;
pub mod bot;
pub mod curve_state;
pub mod rng;
pub mod scoring;
pub mod session;
pub mod types;

pub use board::{Board, BoardDef, Bullet, Coin, Frog, INTRO_TICKS, Phase};
pub use curve_state::{CurveState, InsertSide, MergingBullet};
pub use session::{Progress, Session};
pub use types::*;
