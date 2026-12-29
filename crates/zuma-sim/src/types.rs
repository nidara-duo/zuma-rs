use glam::Vec2;
use serde::{Deserialize, Serialize};

pub const SIM_HZ: u32 = 100;
pub const BALL_RADIUS: f32 = 16.0;
pub const BALL_DIAMETER: f32 = 32.0;
pub const BOMB_RADIUS: f32 = 122.0;
pub const COIN_HIT_RADIUS: f32 = 36.0;
pub const EXPLODE_TICKS: u8 = 40;
pub const MAX_COLORS: usize = 6;

/// Цвет шара: индекс колонки в атласе
/// (синий, зелёный, жёлтый, красный, фиолетовый, белый).
pub type Color = u8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BallId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerUpKind {
    Bomb,
    Slow,
    Accuracy,
    Backwards,
}

impl PowerUpKind {
    pub const ALL: [Self; 4] = [Self::Bomb, Self::Slow, Self::Accuracy, Self::Backwards];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerUpState {
    pub kind: PowerUpKind,
    /// 0..100 — появляется, 100..2100 — активен, 2100..2200 — гаснет.
    pub timer: u16,
}

impl PowerUpState {
    pub const FADE: u16 = 100;
    pub const LIFETIME: u16 = 2200;

    /// Видимость значка от 0 до 1.
    pub fn visibility(&self) -> f32 {
        let edge = self.timer.min(Self::LIFETIME.saturating_sub(self.timer));
        (f32::from(edge) / f32::from(Self::FADE)).min(1.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ball {
    pub id: BallId,
    pub color: Color,
    /// Координата центра вдоль кривой.
    pub wp: f32,
    /// Координата на прошлом тике — для интерполяции в рендере.
    pub prev_wp: f32,
    /// Касается ли соседа сзади.
    pub touching: bool,
    pub power_up: Option<PowerUpState>,
    /// Шаг притяжения = `suck_count / 8`.
    pub suck_count: u16,
    pub combo_count: u8,
    pub explode_ticks: Option<u8>,
    pub gap_bonus: u32,
    pub gap_count: u8,
}

impl Ball {
    pub fn is_exploding(&self) -> bool {
        self.explode_ticks.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameMode {
    Adventure,
    Practice,
    Survival,
}

/// Действия игрока за один тик.
#[derive(Debug, Clone, Copy)]
pub struct Input {
    /// Точка прицеливания в координатах симуляции.
    pub aim: Vec2,
    pub fire: bool,
    pub swap: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stats {
    /// Время уровня в тиках.
    pub ticks: u32,
    pub coins: u32,
    pub gaps: u32,
    pub combos: u32,
    pub max_combo: u32,
    pub max_chain: u32,
    pub balls: u32,
}

impl Stats {
    pub fn seconds(&self) -> u32 {
        self.ticks / SIM_HZ
    }

    pub fn absorb(&mut self, other: &Self) {
        self.ticks += other.ticks;
        self.coins += other.coins;
        self.gaps += other.gaps;
        self.combos += other.combos;
        self.balls += other.balls;
        self.max_combo = self.max_combo.max(other.max_combo);
        self.max_chain = self.max_chain.max(other.max_chain);
    }
}

/// События для звука и эффектов. Симуляция о них ничего не знает.
#[derive(Debug, Clone, PartialEq)]
pub enum SimEvent {
    RollStarted,
    RollEnded,
    BallFired { pos: Vec2, color: Color },
    BallSwapped,
    BallMerged { pos: Vec2 },
    BallsCollided { pos: Vec2 },
    BallsExploded { pos: Vec2, color: Color, count: u32, combo: u32, points: u32 },
    BallPopped { pos: Vec2, color: Color },
    ChainBonus { pos: Vec2, chain: u32, bonus: u32 },
    GapBonus { pos: Vec2, gaps: u32, bonus: u32 },
    PowerUpActivated { pos: Vec2, kind: PowerUpKind },
    CoinSpawned { pos: Vec2 },
    CoinCollected { pos: Vec2, points: u32 },
    CoinVanished { pos: Vec2 },
    TargetReached,
    RankUp { level: usize, bonus: u32 },
    WarningPulse { pos: Vec2 },
    DangerChanged { in_danger: bool },
    LoseStarted { pos: Vec2 },
    LevelLost,
    LevelCleared,
    TrailPop { pos: Vec2, points: u32 },
    LevelWon { ace_bonus: u32 },
}
