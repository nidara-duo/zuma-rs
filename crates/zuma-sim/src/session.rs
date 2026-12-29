//! Партия из нескольких уровней: жизни, общий счёт, переходы.

use serde::{Deserialize, Serialize};

use crate::scoring;
use crate::types::{GameMode, Stats};

pub const START_LIVES: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub mode: GameMode,
    pub lives: u32,
    /// Счёт на начало текущего уровня; после потери жизни откатываемся к нему.
    pub level_score: u32,
    /// Порог следующей жизни. Не откатывается, иначе жизни можно было бы
    /// «выращивать», проигрывая один и тот же уровень.
    next_life_at: u32,
    pub total: Stats,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// Повторить тот же уровень.
    Retry,
    GameOver,
}

impl Session {
    pub fn new(mode: GameMode) -> Self {
        Self {
            mode,
            lives: if mode == GameMode::Adventure { START_LIVES } else { 1 },
            level_score: 0,
            next_life_at: scoring::EXTRA_LIFE_EVERY,
            total: Stats::default(),
        }
    }

    /// Сколько жизней заработано при таком счёте.
    pub fn award_lives(&mut self, score: u32) -> u32 {
        if self.mode != GameMode::Adventure {
            return 0;
        }
        let mut gained = 0;
        while score >= self.next_life_at {
            self.next_life_at += scoring::EXTRA_LIFE_EVERY;
            gained += 1;
        }
        self.lives += gained;
        gained
    }

    pub fn level_won(&mut self, score: u32, stats: &Stats) {
        self.level_score = score;
        self.total.absorb(stats);
    }

    pub fn level_lost(&mut self, stats: &Stats) -> Progress {
        self.total.absorb(stats);
        self.lives = self.lives.saturating_sub(1);
        if self.lives == 0 { Progress::GameOver } else { Progress::Retry }
    }

    /// Бонус за оставшиеся жизни после последнего уровня.
    pub fn final_bonus(&self) -> u32 {
        self.lives * scoring::LIFE_FINAL_BONUS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lives_are_awarded_once_per_threshold() {
        let mut s = Session::new(GameMode::Adventure);
        assert_eq!(s.award_lives(49_999), 0);
        assert_eq!(s.award_lives(120_000), 2);
        assert_eq!(s.award_lives(120_000), 0);
        assert_eq!(s.lives, 5);
        assert_eq!(s.level_lost(&Stats::default()), Progress::Retry);
        // Счёт откатился ниже порога и снова вырос — вторая жизнь не положена.
        assert_eq!(s.award_lives(60_000), 0);
        assert_eq!(s.award_lives(120_000), 0);
    }

    #[test]
    fn adventure_ends_after_last_life() {
        let mut s = Session::new(GameMode::Adventure);
        assert_eq!(s.level_lost(&Stats::default()), Progress::Retry);
        assert_eq!(s.level_lost(&Stats::default()), Progress::Retry);
        assert_eq!(s.level_lost(&Stats::default()), Progress::GameOver);
        assert_eq!(Session::new(GameMode::Survival).level_lost(&Stats::default()), Progress::GameOver);
    }
}
