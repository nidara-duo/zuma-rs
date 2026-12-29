//! Все формулы очков в одном месте (docs/02, раздел 7).

pub const EXTRA_LIFE_EVERY: u32 = 50_000;
pub const LIFE_FINAL_BONUS: u32 = 50_000;
pub const SURVIVAL_STEP: u32 = 1250;
pub const TRAIL_POP_POINTS: u32 = 100;
pub const TRAIL_POP_EVERY: f32 = 60.0;
/// С какой серии начисляется Chain Bonus.
pub const CHAIN_MIN: u32 = 5;

/// Очки за собранную группу.
pub fn match_points(count: u32, combo: u32, gap_bonus: u32) -> u32 {
    gap_bonus + (count + combo * 10) * 10
}

/// Бонус за серию точных выстрелов подряд.
pub fn chain_bonus(chain: u32, combo: u32) -> u32 {
    if chain >= CHAIN_MIN && combo == 0 { chain * 10 + 50 } else { 0 }
}

/// Бонус за выстрел через просвет; `gap` — расстояние между центрами
/// шаров по краям просвета. Слишком широкий просвет ничего не даёт.
pub fn gap_bonus(gap: f32, gaps: u32, survival: bool) -> u32 {
    let effective = (gap - 64.0).max(0.0) as u32;
    if gaps == 0 || effective >= 300 {
        return 0;
    }
    let base = if survival { 250 } else { 500 };
    (base * (300 - effective) / 3000 * 10).max(10) * gaps
}

pub fn coin_points(target: u32, survival: bool) -> u32 {
    (target / 600 * 100).max(if survival { 200 } else { 500 })
}

/// От +25 000 за мгновенную победу до +100 ровно в Ace Time.
pub fn ace_time_bonus(seconds: u32, par: u32) -> u32 {
    if par == 0 || seconds > par {
        return 0;
    }
    let value = ((1.0 - f64::from(seconds) / f64::from(par)) * -25_000.0) as i32;
    ((1 - value / 100) * 100).clamp(0, 25_000) as u32
}

pub fn survival_rank_bonus(percent_full: u32) -> u32 {
    (100 - percent_full.min(100)) * 100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_and_combos() {
        assert_eq!(match_points(3, 0, 0), 30);
        assert_eq!(match_points(4, 2, 0), 240);
        assert_eq!(match_points(3, 0, 250), 280);
    }

    #[test]
    fn chains() {
        assert_eq!(chain_bonus(4, 0), 0);
        assert_eq!(chain_bonus(5, 0), 100);
        assert_eq!(chain_bonus(7, 0), 120);
        assert_eq!(chain_bonus(7, 1), 0);
    }

    #[test]
    fn gaps() {
        assert_eq!(gap_bonus(64.0, 1, false), 500);
        assert_eq!(gap_bonus(64.0, 2, false), 1000);
        assert_eq!(gap_bonus(214.0, 1, false), 250);
        assert_eq!(gap_bonus(214.0, 1, true), 120);
        assert_eq!(gap_bonus(363.0, 1, false), 10);
        assert_eq!(gap_bonus(1000.0, 1, false), 0);
    }

    #[test]
    fn ace_time() {
        assert_eq!(ace_time_bonus(61, 60), 0);
        assert_eq!(ace_time_bonus(60, 60), 100);
        assert_eq!(ace_time_bonus(30, 60), 12_600);
        assert_eq!(ace_time_bonus(0, 60), 25_000);
    }

    #[test]
    fn coins_and_survival() {
        assert_eq!(coin_points(1000, false), 500);
        assert_eq!(coin_points(5000, false), 800);
        assert_eq!(coin_points(1250, true), 200);
        assert_eq!(survival_rank_bonus(35), 6500);
        assert_eq!(survival_rank_bonus(400), 0);
    }
}
