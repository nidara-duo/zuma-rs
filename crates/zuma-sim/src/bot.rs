//! Простой автоигрок. Нужен, чтобы проверять проходимость уровней без окна
//! и снимать демонстрацию; в самой игре не участвует.

use glam::Vec2;

use crate::board::{Board, Phase};
use crate::curve_state::InsertSide;
use crate::types::*;

const RAYS: usize = 240;

#[derive(Debug, Clone)]
pub struct Bot {
    /// Пауза между решениями в тиках: чем больше, тем «медленнее» игрок.
    pub think_ticks: u32,
    wait: u32,
    aim: Vec2,
}

struct Shot {
    value: f32,
    aim: Vec2,
    swap: bool,
}

impl Bot {
    pub fn new(think_ticks: u32) -> Self {
        Self { think_ticks, wait: think_ticks, aim: Vec2::ZERO }
    }

    pub fn play(&mut self, board: &Board) -> Input {
        let idle = Input { aim: self.aim, fire: false, swap: false };
        if !matches!(board.phase, Phase::Playing) {
            return idle;
        }
        self.wait = self.wait.saturating_sub(1);
        if self.wait > 0 || !board.bullets.is_empty() {
            return idle;
        }
        self.wait = self.think_ticks;
        let Some(shot) = self.best_shot(board) else { return idle };
        self.aim = shot.aim;
        Input { aim: shot.aim, fire: true, swap: shot.swap }
    }

    fn best_shot(&self, board: &Board) -> Option<Shot> {
        let mut best: Option<Shot> = None;
        for r in 0..RAYS {
            let dir = Vec2::from_angle(r as f32 / RAYS as f32 * std::f32::consts::TAU);
            let (hit, Some((c, i))) = board.aim_ray(dir) else { continue };
            for (color, swap) in [(board.frog.current, false), (board.frog.next, true)] {
                let mut value = Self::value(board, c, i, hit, color);
                if swap {
                    value -= 0.1;
                }
                if best.as_ref().is_none_or(|b| value > b.value) {
                    best = Some(Shot { value, aim: board.frog.pos + dir * 100.0, swap });
                }
            }
        }
        best
    }

    /// Оценка вставки: длина собранной серии, затем близость к черепу.
    fn value(board: &Board, c: usize, i: usize, hit: Vec2, color: Color) -> f32 {
        let curve = &board.curves[c];
        let balls = &curve.balls;
        let slot = match curve.side_for(i, hit) {
            InsertSide::Before => i,
            InsertSide::After => i + 1,
        };
        let near = |a: usize, b: usize| balls[b].wp - balls[a].wp < BALL_DIAMETER * 1.2;
        let mut run = 0;
        let mut lo = slot;
        while lo > 0
            && balls[lo - 1].color == color
            && !balls[lo - 1].is_exploding()
            && (lo == slot || near(lo - 1, lo))
        {
            lo -= 1;
            run += 1;
        }
        let mut hi = slot;
        while hi < balls.len()
            && balls[hi].color == color
            && !balls[hi].is_exploding()
            && (hi == slot || near(hi - 1, hi))
        {
            hi += 1;
            run += 1;
        }
        let mut value = match run {
            0 => 0.0,
            1 => 2.0,
            n => 8.0 + n as f32,
        };
        // Комбо: после взрыва сойдутся одинаковые края.
        if run >= 2 && lo > 0 && hi < balls.len() && balls[lo - 1].color == balls[hi].color {
            value += 5.0;
        }
        value + curve.balls[i].wp / curve.path.length() * 3.0
    }
}
