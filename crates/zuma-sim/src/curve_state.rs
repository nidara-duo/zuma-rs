//! Цепочка шаров на одной кривой: движение, вставка, притяжение, откат.

use std::sync::Arc;

use glam::Vec2;
use serde::{Deserialize, Serialize};
use zuma_formats::{CurvePath, Settings};

use crate::rng::Rng;
use crate::types::*;

/// Допуск, при котором соседние шары считаются касающимися.
const TOUCH_EPS: f32 = 0.5;
const SUCK_START: u16 = 10;
const RECOIL_TICKS: u16 = 30;
const STOP_AFTER_BACK: u16 = 20;
const ROLL_MAX_SPEED: f32 = 12.0;
/// Насколько близко к траектории должна пройти пуля, чтобы засчитать просвет.
const GAP_SCAN_RADIUS: f32 = 8.0;
/// Просвет шире этого очков не приносит (см. `scoring::gap_bonus`).
const MAX_GAP: f32 = 364.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InsertSide {
    /// Ближе ко входу.
    Before,
    /// Ближе к черепу.
    After,
}

/// Пуля, которая уже попала в цепочку и плавно встраивается в неё.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MergingBullet {
    pub color: Color,
    pub target: BallId,
    pub side: InsertSide,
    pub hit_pos: Vec2,
    pub hit_percent: f32,
    pub prev_percent: f32,
    /// Последняя известная координата цели: по ней ищется новая цель,
    /// если старую уничтожила бомба.
    wp_hint: f32,
    pub gap_bonus: u32,
    pub gap_count: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub pos: Vec2,
    pub color: Color,
    pub count: u32,
    pub combo: u32,
    pub gap_bonus: u32,
    pub gap_count: u32,
    pub power_ups: Vec<(PowerUpKind, Vec2)>,
}

/// Что произошло на кривой за тик; очки начисляет `Board`.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Collided { pos: Vec2 },
    Matched(Match),
    /// Пуля встала в цепочку и ничего не собрала (серия прервана).
    Missed,
}

/// Всё, что нужно для рождения нового шара.
pub struct Spawner<'a> {
    pub rng: &'a mut Rng,
    pub next_id: &'a mut u64,
}

impl Spawner<'_> {
    fn id(&mut self) -> BallId {
        *self.next_id += 1;
        BallId(*self.next_id)
    }
}

fn missing_path() -> Arc<CurvePath> {
    let raw = [(Vec2::ZERO, false, 0), (Vec2::X, false, 0)];
    Arc::new(CurvePath::from_points(&raw).expect("две конечные точки"))
}

fn path_in_play(path: &CurvePath, ball: &Ball, play_bounds: (Vec2, Vec2)) -> bool {
    if ball.wp < 0.0 {
        return false;
    }
    let pos = path.sample(ball.wp).pos;
    pos.cmpge(play_bounds.0).all() && pos.cmple(play_bounds.1).all()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurveState {
    /// В сохранение не пишется: восстанавливается из файла карты.
    #[serde(skip, default = "missing_path")]
    pub path: Arc<CurvePath>,
    /// По возрастанию `wp`: первый — хвост у входа, последний — у черепа.
    pub balls: Vec<Ball>,
    pub merging: Vec<MergingBullet>,
    pub cur_speed: f32,
    acc_accum: f32,
    /// Сколько ещё пикселей длится быстрый стартовый выкат.
    roll_left: f32,
    pub stop_ticks: u16,
    pub slow_ticks: u16,
    pub backward_ticks: u16,
    recoil_ticks: u16,
    recoil_speed: f32,
    recoil_end: Option<BallId>,
    pub last_power_up: [u32; 4],
    pub total_spawned: u32,
    /// Новые шары больше не появляются.
    pub spawning_stopped: bool,
    /// Где погас последний шар — отсюда побежит финальный огонёк.
    pub cleared_wp: f32,
    single_run: u32,
}

impl CurveState {
    pub fn new(path: Arc<CurvePath>, settings: &Settings) -> Self {
        // Стартовый выкат не должен доставать до опасной зоны на коротких картах.
        let room = (path.length() - settings.danger).max(0.0) * 0.85;
        let roll_left = (settings.start as f32 * BALL_DIAMETER).min(room);
        Self {
            path,
            balls: Vec::new(),
            merging: Vec::new(),
            cur_speed: settings.speed,
            acc_accum: 0.0,
            roll_left,
            stop_ticks: 0,
            slow_ticks: 0,
            backward_ticks: 0,
            recoil_ticks: 0,
            recoil_speed: 0.0,
            recoil_end: None,
            last_power_up: [0; 4],
            total_spawned: 0,
            spawning_stopped: false,
            cleared_wp: 0.0,
            single_run: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.balls.is_empty() && self.merging.is_empty()
    }

    /// Удаляет шары, оказавшиеся за пределами видимого поля.
    /// Используется после заполнения шкалы Zuma, чтобы не ждать возвращения
    /// откатившихся или ещё не вышедших шаров.
    pub fn discard_offscreen(&mut self, play_bounds: (Vec2, Vec2)) {
        let before = self.balls.len();
        self.balls.retain(|b| path_in_play(&self.path, b, play_bounds));
        if self.balls.len() == before {
            return;
        }
        match self.balls.first_mut() {
            Some(first) => first.touching = false,
            None => self.merging.clear(),
        }
    }

    pub fn is_rolling(&self) -> bool {
        self.roll_left > 0.0
    }

    pub fn is_moving_back(&self) -> bool {
        self.backward_ticks > 0 || self.recoil_ticks > 0
    }

    pub fn lead_wp(&self) -> f32 {
        self.balls.last().map_or(0.0, |b| b.wp.max(0.0))
    }

    pub fn percent_full(&self) -> u32 {
        (self.lead_wp() * 100.0 / self.path.length()) as u32
    }

    pub fn danger_wp(&self, settings: &Settings) -> f32 {
        self.path.length() - settings.danger
    }

    pub fn ball_pos(&self, ball: &Ball) -> Vec2 {
        self.path.sample(ball.wp).pos
    }

    fn index_of(&self, id: BallId) -> Option<usize> {
        self.balls.iter().position(|b| b.id == id)
    }

    /// Касается ли шар `i` шара `i - 1`.
    fn touches(&self, i: usize) -> bool {
        self.balls[i].wp - self.balls[i - 1].wp <= BALL_DIAMETER + TOUCH_EPS
    }

    // ---------------------------------------------------------- скорость

    pub fn target_speed(&self, s: &Settings, survival: bool, ticks: u32) -> f32 {
        let mut target = s.speed;
        if s.acc_rate != 0.0 {
            target = (target + self.acc_accum).min(s.max_speed);
        }
        if self.slow_ticks > 0 {
            target *= 0.25;
        }
        let lead = self.lead_wp();
        let danger = self.danger_wp(s);
        if lead >= danger {
            target /= s.slow_factor;
        } else if lead >= danger - s.slow_distance {
            let t = (lead - (danger - s.slow_distance)) / s.slow_distance;
            target *= (1.0 - t) + t / s.slow_factor;
        }
        if survival && ticks > 300 && self.percent_full() < 30 {
            target *= 1.0 + (30 - self.percent_full()) as f32 * 0.1;
        }
        target
    }

    fn update_speed(&mut self, s: &Settings, survival: bool, ticks: u32) {
        self.acc_accum += s.acc_rate;
        let target = self.target_speed(s, survival, ticks);
        if self.cur_speed > target {
            self.cur_speed = (self.cur_speed - 0.1).max(target);
        } else {
            let hurry = survival && ticks > 300 && self.percent_full() < 30;
            let step = if hurry { 0.03 } else { 0.005 };
            self.cur_speed = (self.cur_speed + step).min(target);
        }
    }

    // ---------------------------------------------------------- рождение шаров

    /// Цвет нового шара (docs/02, 2.1). `repeat` и `single` не дают
    /// цепочке превратиться в «шахматку».
    fn next_color(&mut self, s: &Settings, rng: &mut Rng) -> Color {
        let Some(prev) = self.balls.first().map(|b| b.color) else {
            return rng.below(s.colors) as Color;
        };
        let run = self.balls.iter().take_while(|b| b.color == prev).count();
        let repeat = rng.below(100) <= s.repeat
            || (s.single < 10 && run == 1 && self.single_run > s.single)
            || s.colors < 2;
        if repeat {
            self.single_run = 0;
            return prev;
        }
        self.single_run = if run == 1 { self.single_run + 1 } else { 0 };
        let other = rng.below(s.colors - 1) as Color;
        if other >= prev { other + 1 } else { other }
    }

    fn spawn(&mut self, s: &Settings, spawner: &mut Spawner) {
        while !self.spawning_stopped
            && (s.balls == 0 || self.total_spawned < s.balls)
            && self.balls.first().is_none_or(|b| b.wp > 0.0)
        {
            let color = self.next_color(s, spawner.rng);
            let wp = self.balls.first().map_or(0.0, |b| b.wp) - BALL_DIAMETER;
            // Бывший хвост (теперь `balls[1]`) уже касается нового шара сзади:
            // иначе `push_forward` принял бы рождение шара за столкновение сегментов.
            if let Some(prev) = self.balls.first_mut() {
                prev.touching = true;
            }
            let ball = Ball {
                id: spawner.id(),
                color,
                wp,
                prev_wp: wp,
                touching: false,
                power_up: None,
                suck_count: 0,
                combo_count: 0,
                explode_ticks: None,
                gap_bonus: 0,
                gap_count: 0,
            };
            self.balls.insert(0, ball);
            self.total_spawned += 1;
        }
    }

    // ---------------------------------------------------------- тик

    /// Быстрый выкат в начале уровня. Возвращает `true`, когда закончен.
    pub fn roll_in(&mut self, s: &Settings, spawner: &mut Spawner) -> bool {
        self.remember_positions();
        if self.roll_left <= 0.0 {
            return true;
        }
        let v = (self.roll_left * 0.045).clamp(s.speed.max(2.5), ROLL_MAX_SPEED);
        self.roll_left -= v;
        self.spawn(s, spawner);
        for ball in &mut self.balls {
            ball.wp += v;
        }
        self.cur_speed = s.speed;
        self.roll_left <= 0.0
    }

    /// Обычный тик цепочки.
    pub fn advance(
        &mut self,
        s: &Settings,
        survival: bool,
        ticks: u32,
        play_bounds: (Vec2, Vec2),
        spawner: &mut Spawner,
        out: &mut Vec<Outcome>,
    ) {
        self.remember_positions();
        self.age_power_ups();
        self.remove_exploded(play_bounds);
        self.update_speed(s, survival, ticks);
        self.spawn(s, spawner);
        self.merge_bullets(s, play_bounds, spawner, out);
        self.pull_together(play_bounds);
        self.move_chain();
        self.push_forward(play_bounds, out);
        self.slow_ticks = self.slow_ticks.saturating_sub(1);
        if let Some(b) = self.balls.last() {
            self.cleared_wp = b.wp.max(0.0);
        }
    }

    fn ball_in_play(&self, ball: &Ball, play_bounds: (Vec2, Vec2)) -> bool {
        path_in_play(&self.path, ball, play_bounds)
    }

    /// Затягивание в череп после поражения.
    pub fn drain(&mut self, speed: f32) {
        self.remember_positions();
        self.merging.clear();
        for ball in &mut self.balls {
            ball.wp += speed;
        }
        let end = self.path.length();
        self.balls.retain(|b| b.wp < end);
    }

    fn remember_positions(&mut self) {
        for ball in &mut self.balls {
            ball.prev_wp = ball.wp;
        }
        for m in &mut self.merging {
            m.prev_percent = m.hit_percent;
        }
    }

    fn age_power_ups(&mut self) {
        for ball in &mut self.balls {
            if let Some(p) = &mut ball.power_up {
                p.timer += 1;
                if p.timer >= PowerUpState::LIFETIME {
                    ball.power_up = None;
                }
            }
        }
    }

    fn remove_exploded(&mut self, play_bounds: (Vec2, Vec2)) {
        let mut kept: Vec<Ball> = Vec::with_capacity(self.balls.len());
        let mut removed_combo = None;
        for mut ball in self.balls.drain(..) {
            if let Some(t) = &mut ball.explode_ticks {
                *t += 1;
                if *t >= EXPLODE_TICKS {
                    let combo = removed_combo.unwrap_or(0).max(ball.combo_count);
                    removed_combo = Some(combo);
                    continue;
                }
            }
            if let Some(combo) = removed_combo.take() {
                ball.touching = false;
                if let Some(prev) = kept.last()
                    && !ball.is_exploding()
                    && !prev.is_exploding()
                    && ball.color == prev.color
                    && path_in_play(&self.path, prev, play_bounds)
                {
                    ball.suck_count = SUCK_START;
                    ball.combo_count = combo.saturating_add(1);
                }
            }
            kept.push(ball);
        }
        self.balls = kept;
    }

    /// Дополнительное место, которое пули раздвигают перед шаром `i`.
    fn merge_room(&self, i: usize) -> f32 {
        self.merging
            .iter()
            .filter(|m| self.slot_of(m) == Some(i))
            .map(|m| BALL_DIAMETER * m.hit_percent * m.hit_percent)
            .sum()
    }

    /// Индекс, на который встанет пуля после встраивания.
    fn slot_of(&self, m: &MergingBullet) -> Option<usize> {
        let i = self.index_of(m.target)?;
        Some(match m.side {
            InsertSide::Before => i,
            InsertSide::After => i + 1,
        })
    }

    /// Куда встанет пуля. Сзади вплотную стоящий шар важнее цели:
    /// цель сдвигается вперёд, а он остаётся на месте.
    fn landing_wp(&self, slot: usize, side: InsertSide) -> f32 {
        match side {
            InsertSide::After => self.balls[slot - 1].wp + BALL_DIAMETER,
            InsertSide::Before => {
                let own = self.balls[slot].wp - BALL_DIAMETER;
                match slot.checked_sub(1).map(|p| self.balls[p].wp + BALL_DIAMETER) {
                    Some(behind) if behind > own => behind,
                    _ => own,
                }
            }
        }
    }

    /// Позиция встраивающейся пули для рендера.
    pub fn merging_pos(&self, m: &MergingBullet, alpha: f32) -> Vec2 {
        let t = m.prev_percent + (m.hit_percent - m.prev_percent) * alpha;
        match self.slot_of(m) {
            Some(slot) => m.hit_pos.lerp(self.path.sample(self.landing_wp(slot, m.side)).pos, t),
            None => m.hit_pos,
        }
    }

    fn merge_bullets(
        &mut self,
        s: &Settings,
        play_bounds: (Vec2, Vec2),
        spawner: &mut Spawner,
        out: &mut Vec<Outcome>,
    ) {
        for i in 0..self.merging.len() {
            match self.index_of(self.merging[i].target) {
                Some(t) => self.merging[i].wp_hint = self.balls[t].wp,
                None => self.retarget(i),
            }
            self.merging[i].hit_percent = (self.merging[i].hit_percent + s.merge_speed).min(1.0);
        }
        while let Some(i) = self.merging.iter().position(|m| m.hit_percent >= 1.0) {
            let m = self.merging.remove(i);
            self.finish_merge(m, play_bounds, spawner, out);
        }
    }

    /// Цель уничтожена — цепляемся к ближайшему живому шару.
    fn retarget(&mut self, i: usize) {
        let hint = self.merging[i].wp_hint;
        let nearest = self
            .balls
            .iter()
            .min_by(|a, b| (a.wp - hint).abs().total_cmp(&(b.wp - hint).abs()));
        if let Some(ball) = nearest {
            let side = if hint >= ball.wp { InsertSide::After } else { InsertSide::Before };
            (self.merging[i].target, self.merging[i].side) = (ball.id, side);
            self.merging[i].wp_hint = ball.wp;
        }
    }

    fn finish_merge(
        &mut self,
        m: MergingBullet,
        play_bounds: (Vec2, Vec2),
        spawner: &mut Spawner,
        out: &mut Vec<Outcome>,
    ) {
        let slot = self.slot_of(&m);
        let wp = slot.map_or(m.wp_hint, |slot| self.landing_wp(slot, m.side));
        let slot = slot.unwrap_or(0);
        let id = spawner.id();
        self.balls.insert(
            slot,
            Ball {
                id,
                color: m.color,
                wp,
                prev_wp: wp,
                touching: false,
                power_up: None,
                suck_count: 0,
                combo_count: 0,
                explode_ticks: None,
                gap_bonus: m.gap_bonus,
                gap_count: m.gap_count,
            },
        );
        // Другие пули, летевшие в ту же щель, встанут следом за этой.
        for other in &mut self.merging {
            if other.target == m.target && other.side == m.side {
                other.target = id;
            }
        }
        self.settle_positions();
        self.balls[slot].touching = slot > 0 && self.touches(slot);
        if slot + 1 < self.balls.len() && self.touches(slot + 1) {
            self.balls[slot + 1].touching = true;
            self.balls[slot + 1].suck_count = 0;
            self.balls[slot + 1].combo_count = 0;
        }
        match self.check_set(slot, 0, play_bounds) {
            Some(found) => out.push(Outcome::Matched(found)),
            None => {
                self.balls[slot].gap_bonus = 0;
                self.balls[slot].gap_count = 0;
                if !self.attracts_across_gap(slot, play_bounds) {
                    out.push(Outcome::Missed);
                }
            }
        }
    }

    /// Стянется ли шар с одноцветным соседом через просвет: такая вставка —
    /// заготовка для сбора и серию не прерывает.
    fn attracts_across_gap(&self, i: usize, play_bounds: (Vec2, Vec2)) -> bool {
        let linked = |a: usize, b: usize| {
            !self.touches(b)
                && self.balls[a].color == self.balls[b].color
                && !self.balls[a].is_exploding()
                && !self.balls[b].is_exploding()
                && self.ball_in_play(&self.balls[a], play_bounds)
                && self.ball_in_play(&self.balls[b], play_bounds)
        };
        (i > 0 && linked(i - 1, i)) || (i + 1 < self.balls.len() && linked(i, i + 1))
    }

    /// Проверка «три в ряд» вокруг шара `i`; найденная группа взрывается.
    /// Шары, ещё не вышедшие на видимое поле, в сборке не участвуют.
    fn check_set(&mut self, i: usize, combo: u8, play_bounds: (Vec2, Vec2)) -> Option<Match> {
        if self.balls[i].is_exploding() || !self.ball_in_play(&self.balls[i], play_bounds) {
            return None;
        }
        let same = |a: usize, b: usize| {
            self.touches(b.max(a))
                && self.balls[a].color == self.balls[b].color
                && !self.balls[a].is_exploding()
                && self.ball_in_play(&self.balls[a], play_bounds)
        };
        let (mut lo, mut hi) = (i, i);
        while lo > 0 && same(lo - 1, lo) {
            lo -= 1;
        }
        while hi + 1 < self.balls.len() && same(hi + 1, hi) {
            hi += 1;
        }
        if hi - lo + 1 < 3 {
            return None;
        }
        let group = &self.balls[lo..=hi];
        let mut found = Match {
            pos: self.path.sample((group[0].wp + group[hi - lo].wp) * 0.5).pos,
            color: group[0].color,
            count: (hi - lo + 1) as u32,
            combo: u32::from(combo),
            gap_bonus: group.iter().map(|b| b.gap_bonus).sum(),
            gap_count: group.iter().map(|b| u32::from(b.gap_count)).sum(),
            power_ups: Vec::new(),
        };
        for j in lo..=hi {
            found.power_ups.extend(self.explode(j, combo));
        }
        Some(found)
    }

    /// Взрывает шар и возвращает бонус, который в нём был.
    pub fn explode(&mut self, i: usize, combo: u8) -> Option<(PowerUpKind, Vec2)> {
        let pos = self.ball_pos(&self.balls[i]);
        let ball = &mut self.balls[i];
        ball.explode_ticks = Some(0);
        ball.combo_count = combo;
        ball.suck_count = 0;
        ball.power_up.take().map(|p| (p.kind, pos))
    }

    /// Притяжение одноцветных краёв просвета. Сама встреча обрабатывается
    /// в `push_forward`: куски могут сойтись и от обычного толчка.
    fn pull_together(&mut self, play_bounds: (Vec2, Vec2)) {
        let mut i = 1;
        while i < self.balls.len() {
            let (a, b) = (&self.balls[i - 1], &self.balls[i]);
            let room = BALL_DIAMETER + self.merge_room(i);
            let apart = b.wp - a.wp > room + TOUCH_EPS;
            let attracted = a.color == b.color
                && !a.is_exploding()
                && !b.is_exploding()
                && self.ball_in_play(a, play_bounds)
                && self.ball_in_play(b, play_bounds);
            if !apart {
                i += 1;
                continue;
            }
            if !attracted {
                self.balls[i].suck_count = 0;
                if !self.balls[i].is_exploding() && !self.balls[i - 1].is_exploding() {
                    self.balls[i].combo_count = 0;
                }
                i += 1;
                continue;
            }
            let count = self.balls[i].suck_count.max(SUCK_START);
            let contact = self.balls[i - 1].wp + room;
            let shift = f32::from(count >> 3).min(self.balls[i].wp - contact);
            let mut end = i + 1;
            while end < self.balls.len() && self.touches_with_room(end) {
                end += 1;
            }
            for ball in &mut self.balls[i..end] {
                ball.wp -= shift;
            }
            self.balls[i].suck_count = count + 1;
            i = end;
        }
    }

    fn touches_with_room(&self, i: usize) -> bool {
        self.balls[i].wp - self.balls[i - 1].wp
            <= BALL_DIAMETER + self.merge_room(i) + TOUCH_EPS
    }

    fn collide_segments(&mut self, i: usize, play_bounds: (Vec2, Vec2), out: &mut Vec<Outcome>) {
        let combo = self.balls[i].combo_count;
        self.balls[i].suck_count = 0;
        self.balls[i].combo_count = 0;
        out.push(Outcome::Collided { pos: self.ball_pos(&self.balls[i]) });
        if let Some(found) = self.check_set(i, combo, play_bounds) {
            if combo > 0 {
                let mut end = i;
                while end + 1 < self.balls.len() && self.touches(end + 1) {
                    end += 1;
                }
                self.recoil_ticks = RECOIL_TICKS;
                self.recoil_speed = (f32::from(combo) * 1.5).max(0.5);
                self.recoil_end = Some(self.balls[end].id);
            }
            out.push(Outcome::Matched(found));
        }
    }

    fn move_chain(&mut self) {
        if self.backward_ticks > 0 {
            self.backward_ticks -= 1;
            self.stop_ticks = self.stop_ticks.max(STOP_AFTER_BACK);
            for ball in &mut self.balls {
                ball.wp -= 1.0;
            }
        } else if self.recoil_ticks > 0 {
            self.recoil_ticks -= 1;
            self.stop_ticks = self.stop_ticks.max(STOP_AFTER_BACK);
            let end = self
                .recoil_end
                .and_then(|id| self.index_of(id))
                .unwrap_or_else(|| self.tail_segment_end());
            let speed = self.recoil_speed;
            for ball in self.balls.iter_mut().take(end + 1) {
                ball.wp -= speed;
            }
        } else if self.stop_ticks > 0 {
            self.stop_ticks -= 1;
        } else if let Some(tail) = self.balls.first_mut() {
            tail.wp += self.cur_speed;
        }
    }

    fn tail_segment_end(&self) -> usize {
        (1..self.balls.len()).find(|&i| !self.touches(i)).unwrap_or(self.balls.len()) - 1
    }

    /// Минимальная дистанция между соседями: задние толкают передних.
    fn settle_positions(&mut self) {
        for i in 1..self.balls.len() {
            let min = self.balls[i - 1].wp + BALL_DIAMETER + self.merge_room(i);
            if self.balls[i].wp < min {
                self.balls[i].wp = min;
            }
        }
    }

    fn push_forward(&mut self, play_bounds: (Vec2, Vec2), out: &mut Vec<Outcome>) {
        self.settle_positions();
        for i in 1..self.balls.len() {
            let touching = self.touches_with_room(i);
            if touching && !self.balls[i].touching {
                self.collide_segments(i, play_bounds, out);
            }
            self.balls[i].touching = touching;
        }
        if let Some(b) = self.balls.first_mut() {
            b.touching = false;
        }
    }

    // ---------------------------------------------------------- пули

    /// Ближайший видимый шар, в который попала пуля: (индекс, квадрат расстояния).
    pub fn hit_test(&self, pos: Vec2, play_bounds: (Vec2, Vec2)) -> Option<(usize, f32)> {
        self.balls
            .iter()
            .enumerate()
            .filter(|(_, b)| !b.is_exploding() && b.wp >= 0.0)
            .filter_map(|(i, b)| {
                let p = self.path.sample(b.wp);
                let visible = p.pos.cmpge(play_bounds.0).all() && p.pos.cmple(play_bounds.1).all();
                let d = p.pos.distance_squared(pos);
                (!p.in_tunnel && visible && d < BALL_DIAMETER * BALL_DIAMETER).then_some((i, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// С какой стороны от шара встанет пуля.
    pub fn side_for(&self, i: usize, pos: Vec2) -> InsertSide {
        let p = self.path.sample(self.balls[i].wp);
        if p.tangent.dot(pos - p.pos) > 0.0 { InsertSide::After } else { InsertSide::Before }
    }

    pub fn attach(&mut self, i: usize, pos: Vec2, color: Color, gap_bonus: u32, gap_count: u8) {
        self.merging.push(MergingBullet {
            color,
            target: self.balls[i].id,
            side: self.side_for(i, pos),
            hit_pos: pos,
            hit_percent: 0.0,
            prev_percent: 0.0,
            wp_hint: self.balls[i].wp,
            gap_bonus,
            gap_count,
        });
    }

    /// Просветы, через которые сейчас пролетает точка:
    /// (шар за просветом, расстояние между центрами его краёв).
    pub fn gaps_at(&self, pos: Vec2, out: &mut Vec<(BallId, f32)>) {
        for (wp, p) in self.path.points().iter().enumerate().step_by(3) {
            if p.in_tunnel || p.pos.distance_squared(pos) > GAP_SCAN_RADIUS * GAP_SCAN_RADIUS {
                continue;
            }
            let front = self.balls.partition_point(|b| b.wp < wp as f32);
            if front == 0 || front == self.balls.len() {
                continue;
            }
            let (a, b) = (&self.balls[front - 1], &self.balls[front]);
            let gap = b.wp - a.wp;
            if (BALL_DIAMETER * 2.0..MAX_GAP).contains(&gap)
                && !a.is_exploding()
                && !b.is_exploding()
                && !out.iter().any(|(id, _)| *id == b.id)
            {
                out.push((b.id, gap));
            }
        }
    }
}
