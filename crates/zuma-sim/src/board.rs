//! Уровень целиком: лягушка, пули, монета, очки и фазы игры.

use std::sync::Arc;

use glam::Vec2;
use serde::{Deserialize, Serialize};
use zuma_formats::{CurvePath, Settings, TreasurePoint};

use crate::curve_state::{CurveState, Match, Outcome, Spawner};
use crate::rng::Rng;
use crate::scoring;
use crate::types::*;

pub const INTRO_TICKS: u32 = 95;
/// Минимальная пауза между выстрелами: лягушка подаёт следующий шар.
const RELOAD_TICKS: u32 = 12;
/// Сколько тиков помним клик, сделанный во время перезарядки.
const FIRE_BUFFER: u32 = 14;
const MUZZLE: f32 = 30.0;
const ACCURACY_TICKS: u32 = 2000;
const ACCURACY_SPEED: f32 = 17.0;
const COIN_LIFETIME: u32 = 1000;
const COIN_COOLDOWN: u32 = 1000;
const ANTI_STALL_TICKS: u32 = 3000;
const TRAIL_SPEED: f32 = 8.0;

/// Что нужно знать об уровне, чтобы его начать.
#[derive(Debug, Clone)]
pub struct BoardDef {
    pub curves: Vec<Arc<CurvePath>>,
    pub frog: Vec2,
    pub treasures: Vec<TreasurePoint>,
    pub mode: GameMode,
    /// Профили сложности; в Survival игра идёт по ним вверх.
    pub levels: Vec<Settings>,
    /// Границы видимого поля: за ними пуля считается промахом.
    pub bounds: (Vec2, Vec2),
    /// Внутренняя видимая область поля (внутри рамки и под HUD),
    /// в которой шары доступны для попадания и сборки.
    pub play_bounds: (Vec2, Vec2),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Frog {
    pub pos: Vec2,
    pub dir: Vec2,
    pub current: Color,
    pub next: Color,
    pub cooldown: u32,
    /// Тиков с последнего выстрела — для анимации.
    pub since_fire: u32,
    fire_queued: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bullet {
    pub pos: Vec2,
    pub prev_pos: Vec2,
    pub vel: Vec2,
    pub color: Color,
    gaps: Vec<(BallId, f32)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Coin {
    pub pos: Vec2,
    pub age: u32,
}

impl Coin {
    /// Монета вот-вот исчезнет.
    pub fn is_fading(&self) -> bool {
        self.age > COIN_LIFETIME * 3 / 4
    }
}

/// Финальный огонёк, бегущий от места последнего шара к черепу.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trail {
    pub wp: f32,
    next_pop: f32,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Phase {
    /// Огонёк показывает путь, на экране название карты.
    Intro { tick: u32 },
    Rolling,
    Playing,
    Losing { tick: u32 },
    Lost,
    Outro { trails: Vec<Trail> },
    Won { ace_bonus: u32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Board {
    pub mode: GameMode,
    pub settings: Settings,
    levels: Vec<Settings>,
    /// Номер текущего профиля в `levels` (растёт в Survival).
    pub level: usize,
    pub curves: Vec<CurveState>,
    pub frog: Frog,
    pub bullets: Vec<Bullet>,
    pub coin: Option<Coin>,
    pub phase: Phase,
    pub score: u32,
    /// Счёт, с которого началась текущая шкала Zuma.
    pub gauge_from: u32,
    pub gauge_to: u32,
    pub target_reached: Option<u32>,
    pub accuracy_ticks: u32,
    pub chain: u32,
    pub stats: Stats,
    pub in_danger: bool,
    #[serde(skip)]
    treasures: Vec<TreasurePoint>,
    bounds: (Vec2, Vec2),
    #[serde(skip)]
    play_bounds: Option<(Vec2, Vec2)>,
    last_coin: u32,
    next_warning: u32,
    next_ball_id: u64,
    rng: Rng,
}

impl Board {
    pub fn new(def: &BoardDef, score: u32, seed: u64) -> Self {
        let settings = def.levels.first().cloned().unwrap_or_default();
        let mut rng = Rng::new(seed);
        let survival = def.mode == GameMode::Survival;
        let gauge = if survival { scoring::SURVIVAL_STEP } else { settings.score };
        let current = rng.below(settings.colors) as Color;
        let next = rng.below(settings.colors) as Color;
        Self {
            mode: def.mode,
            curves: def.curves.iter().map(|p| CurveState::new(p.clone(), &settings)).collect(),
            settings,
            levels: def.levels.clone(),
            level: 0,
            frog: Frog {
                pos: def.frog,
                dir: Vec2::Y,
                current,
                next,
                cooldown: 0,
                since_fire: 1000,
                fire_queued: 0,
            },
            bullets: Vec::new(),
            coin: None,
            phase: Phase::Intro { tick: 0 },
            score,
            gauge_from: score,
            gauge_to: score + gauge,
            target_reached: None,
            accuracy_ticks: 0,
            chain: 0,
            stats: Stats::default(),
            in_danger: false,
            treasures: def.treasures.clone(),
            bounds: def.bounds,
            play_bounds: Some(def.play_bounds),
            last_coin: 0,
            next_warning: 0,
            next_ball_id: 0,
            rng,
        }
    }

    /// Возвращает загруженной партии данные карты, которых нет в сохранении.
    /// `false`, если сохранение от другой карты.
    pub fn attach(&mut self, def: &BoardDef) -> bool {
        if def.curves.len() != self.curves.len() {
            return false;
        }
        for (curve, path) in self.curves.iter_mut().zip(&def.curves) {
            curve.path = path.clone();
        }
        self.treasures = def.treasures.clone();
        self.bounds = def.bounds;
        self.play_bounds = Some(def.play_bounds);
        true
    }

    fn active_play_bounds(&self) -> (Vec2, Vec2) {
        self.play_bounds.unwrap_or(self.bounds)
    }

    fn survival(&self) -> bool {
        self.mode == GameMode::Survival
    }

    /// Заполнение шкалы Zuma, 0..1.
    pub fn gauge(&self) -> f32 {
        if self.target_reached.is_some() {
            return 1.0;
        }
        let done = self.score.saturating_sub(self.gauge_from) as f32;
        (done / (self.gauge_to - self.gauge_from).max(1) as f32).min(1.0)
    }

    pub fn ace_time(&self) -> u32 {
        self.settings.ace_time(self.curves.len())
    }

    pub fn tick(&mut self, input: &Input, events: &mut Vec<SimEvent>) {
        self.aim(input.aim);
        self.frog.since_fire = self.frog.since_fire.saturating_add(1);
        match self.phase {
            Phase::Intro { ref mut tick } => {
                *tick += 1;
                if *tick >= INTRO_TICKS || (input.fire && *tick > 10) {
                    self.phase = Phase::Rolling;
                    events.push(SimEvent::RollStarted);
                }
            }
            Phase::Rolling => self.tick_rolling(events),
            Phase::Playing => self.tick_playing(input, events),
            Phase::Losing { ref mut tick } => {
                *tick += 1;
                let speed = (3.0 + *tick as f32 * 0.12).min(16.0);
                for curve in &mut self.curves {
                    curve.drain(speed);
                }
                if self.curves.iter().all(CurveState::is_empty) {
                    self.phase = Phase::Lost;
                    events.push(SimEvent::LevelLost);
                }
            }
            Phase::Outro { .. } => self.tick_outro(events),
            Phase::Lost | Phase::Won { .. } => {}
        }
    }

    fn aim(&mut self, target: Vec2) {
        // Курсор ровно в центре лягушки: сохраняем прежнее направление.
        if let Some(dir) = (target - self.frog.pos).try_normalize() {
            self.frog.dir = dir;
        }
    }

    fn tick_rolling(&mut self, events: &mut Vec<SimEvent>) {
        let mut done = true;
        for curve in &mut self.curves {
            let mut spawner = Spawner { rng: &mut self.rng, next_id: &mut self.next_ball_id };
            done &= curve.roll_in(&self.settings, &mut spawner);
        }
        self.fix_frog_colors();
        if done {
            self.phase = Phase::Playing;
            events.push(SimEvent::RollEnded);
        }
    }

    fn tick_playing(&mut self, input: &Input, events: &mut Vec<SimEvent>) {
        self.stats.ticks += 1;
        self.accuracy_ticks = self.accuracy_ticks.saturating_sub(1);
        self.control_frog(input, events);
        self.advance_curves(events);
        self.advance_bullets(events);
        self.spawn_power_ups();
        self.update_coin(events);
        self.update_gauge(events);
        if self.target_reached.is_some() {
            let play_bounds = self.active_play_bounds();
            for curve in &mut self.curves {
                curve.discard_offscreen(play_bounds);
            }
        }
        self.fix_frog_colors();
        self.update_danger(events);
        self.check_end(events);
    }

    // ---------------------------------------------------------- лягушка

    /// Какие цвета сейчас есть на поле, с учётом встраивающихся пуль.
    pub fn live_colors(&self) -> [bool; MAX_COLORS] {
        let mut live = [false; MAX_COLORS];
        for curve in &self.curves {
            for ball in curve.balls.iter().filter(|b| !b.is_exploding()) {
                live[ball.color as usize] = true;
            }
            for m in &curve.merging {
                live[m.color as usize] = true;
            }
        }
        live
    }

    fn pick_frog_color(&mut self) -> Color {
        let live = self.live_colors();
        let choices: Vec<Color> = (0..MAX_COLORS as Color).filter(|&c| live[c as usize]).collect();
        match self.rng.pick(&choices) {
            Some(&c) => c,
            None => self.rng.below(self.settings.colors) as Color,
        }
    }

    /// Меняет шары, цвета которых на поле больше нет.
    fn fix_frog_colors(&mut self) {
        let live = self.live_colors();
        if !live.contains(&true) {
            return;
        }
        if !live[self.frog.current as usize] {
            self.frog.current = self.pick_frog_color();
        }
        if !live[self.frog.next as usize] {
            self.frog.next = self.pick_frog_color();
        }
    }

    fn control_frog(&mut self, input: &Input, events: &mut Vec<SimEvent>) {
        self.frog.cooldown = self.frog.cooldown.saturating_sub(1);
        self.frog.fire_queued = self.frog.fire_queued.saturating_sub(1);
        if input.swap && self.frog.current != self.frog.next {
            std::mem::swap(&mut self.frog.current, &mut self.frog.next);
            events.push(SimEvent::BallSwapped);
        }
        if input.fire {
            self.frog.fire_queued = FIRE_BUFFER;
        }
        if self.frog.fire_queued == 0 || self.frog.cooldown > 0 {
            return;
        }
        self.frog.fire_queued = 0;
        self.frog.cooldown = RELOAD_TICKS + self.settings.reload_delay;
        self.frog.since_fire = 0;
        let speed =
            if self.accuracy_ticks > 0 { ACCURACY_SPEED } else { self.settings.fire_speed };
        let pos = self.frog.pos + self.frog.dir * MUZZLE;
        let color = self.frog.current;
        self.bullets.push(Bullet {
            pos,
            prev_pos: pos,
            vel: self.frog.dir * speed,
            color,
            gaps: Vec::new(),
        });
        self.frog.current = self.frog.next;
        self.frog.next = self.pick_frog_color();
        events.push(SimEvent::BallFired { pos, color });
    }

    /// Конец прицельной линии: первый шар на пути или край поля.
    pub fn aim_ray(&self, dir: Vec2) -> (Vec2, Option<(usize, usize)>) {
        let mut pos = self.frog.pos + dir * MUZZLE;
        while self.in_bounds(pos) {
            if let Some((c, i)) = self.hit_test(pos) {
                return (pos, Some((c, i)));
            }
            pos += dir * 4.0;
        }
        (pos, None)
    }

    fn in_bounds(&self, p: Vec2) -> bool {
        p.cmpge(self.bounds.0).all() && p.cmple(self.bounds.1).all()
    }

    fn hit_test(&self, pos: Vec2) -> Option<(usize, usize)> {
        let play_bounds = self.active_play_bounds();
        self.curves
            .iter()
            .enumerate()
            .filter_map(|(c, curve)| curve.hit_test(pos, play_bounds).map(|(i, d)| (c, i, d)))
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(c, i, _)| (c, i))
    }

    // ---------------------------------------------------------- цепочки и пули

    fn advance_curves(&mut self, events: &mut Vec<SimEvent>) {
        let survival = self.survival();
        let play_bounds = self.active_play_bounds();
        for c in 0..self.curves.len() {
            let mut out = Vec::new();
            let mut spawner = Spawner { rng: &mut self.rng, next_id: &mut self.next_ball_id };
            self.curves[c].advance(
                &self.settings,
                survival,
                self.stats.ticks,
                play_bounds,
                &mut spawner,
                &mut out,
            );
            for outcome in out {
                match outcome {
                    Outcome::Collided { pos } => events.push(SimEvent::BallsCollided { pos }),
                    Outcome::Missed => self.chain = 0,
                    Outcome::Matched(found) => self.score_match(c, found, events),
                }
            }
        }
    }

    fn score_match(&mut self, curve: usize, found: Match, events: &mut Vec<SimEvent>) {
        if found.combo == 0 {
            self.chain += 1;
            self.stats.max_chain = self.stats.max_chain.max(self.chain);
        } else {
            self.stats.combos += 1;
            self.stats.max_combo = self.stats.max_combo.max(found.combo);
        }
        self.stats.balls += found.count;
        let points = scoring::match_points(found.count, found.combo, found.gap_bonus);
        self.score += points;
        events.push(SimEvent::BallsExploded {
            pos: found.pos,
            color: found.color,
            count: found.count,
            combo: found.combo,
            points,
        });
        if found.gap_bonus > 0 {
            self.stats.gaps += 1;
            events.push(SimEvent::GapBonus {
                pos: found.pos,
                gaps: found.gap_count,
                bonus: found.gap_bonus,
            });
        }
        let bonus = scoring::chain_bonus(self.chain, found.combo);
        if bonus > 0 {
            self.score += bonus;
            events.push(SimEvent::ChainBonus { pos: found.pos, chain: self.chain, bonus });
        }
        let combo = found.combo.min(u32::from(u8::MAX)) as u8;
        for (kind, pos) in found.power_ups {
            self.activate(kind, pos, curve, combo, events);
        }
    }

    fn activate(
        &mut self,
        kind: PowerUpKind,
        pos: Vec2,
        curve: usize,
        combo: u8,
        events: &mut Vec<SimEvent>,
    ) {
        // Бомба может задеть другие бонусы, поэтому обходим их очередью.
        let mut queue = vec![(kind, pos, curve)];
        while let Some((kind, pos, curve)) = queue.pop() {
            events.push(SimEvent::PowerUpActivated { pos, kind });
            match kind {
                PowerUpKind::Slow => {
                    let c = &mut self.curves[curve];
                    if c.slow_ticks < 1000 {
                        c.slow_ticks = c.slow_ticks.max(800);
                    }
                }
                PowerUpKind::Backwards => self.curves[curve].backward_ticks = 300,
                PowerUpKind::Accuracy => self.accuracy_ticks = ACCURACY_TICKS,
                PowerUpKind::Bomb => {
                    let (bmin, bmax) = self.active_play_bounds();
                    for c in 0..self.curves.len() {
                        for i in 0..self.curves[c].balls.len() {
                            let ball = &self.curves[c].balls[i];
                            let at = self.curves[c].ball_pos(ball);
                            let color = ball.color;
                            let visible = at.cmpge(bmin).all() && at.cmple(bmax).all();
                            if ball.is_exploding()
                                || ball.wp < 0.0
                                || !visible
                                || at.distance_squared(pos) >= BOMB_RADIUS * BOMB_RADIUS
                            {
                                continue;
                            }
                            if let Some((kind, at)) = self.curves[c].explode(i, combo) {
                                queue.push((kind, at, c));
                            }
                            self.score += 10;
                            self.stats.balls += 1;
                            events.push(SimEvent::BallPopped { pos: at, color });
                        }
                    }
                }
            }
        }
    }

    fn advance_bullets(&mut self, events: &mut Vec<SimEvent>) {
        let mut i = 0;
        while i < self.bullets.len() {
            let bullet = &mut self.bullets[i];
            bullet.prev_pos = bullet.pos;
            bullet.pos += bullet.vel;
            for curve in &self.curves {
                curve.gaps_at(bullet.pos, &mut bullet.gaps);
            }
            let pos = bullet.pos;

            if self.coin.as_ref().is_some_and(|c| c.pos.distance(pos) < COIN_HIT_RADIUS) {
                self.collect_coin(events);
                self.bullets.remove(i);
            } else if let Some((c, ball)) = self.hit_test(pos) {
                let bullet = self.bullets.remove(i);
                let (bonus, count) = self.gap_bonus(&bullet);
                self.curves[c].attach(ball, pos, bullet.color, bonus, count);
                events.push(SimEvent::BallMerged { pos });
            } else if !self.in_bounds(pos) {
                self.bullets.remove(i);
                self.chain = 0;
            } else {
                i += 1;
            }
        }
    }

    fn gap_bonus(&self, bullet: &Bullet) -> (u32, u8) {
        // Учитываем только просветы, которые ещё существуют: край мог взорваться.
        let alive = |id: &BallId| self.curves.iter().any(|c| c.balls.iter().any(|b| b.id == *id));
        let gaps: Vec<f32> =
            bullet.gaps.iter().filter(|(id, _)| alive(id)).map(|(_, gap)| *gap).collect();
        let Some(narrowest) = gaps.iter().copied().min_by(f32::total_cmp) else {
            return (0, 0);
        };
        let bonus = scoring::gap_bonus(narrowest, gaps.len() as u32, self.survival());
        (bonus, gaps.len() as u8)
    }

    // ---------------------------------------------------------- бонусы и монета

    fn spawn_power_ups(&mut self) {
        let now = self.stats.ticks;
        let (bmin, bmax) = self.active_play_bounds();
        for curve in &mut self.curves {
            for (slot, kind) in PowerUpKind::ALL.into_iter().enumerate() {
                let freq = self.settings.power_freq[slot];
                if freq == 0
                    || self.rng.below(freq) != 0
                    || now.saturating_sub(curve.last_power_up[slot]) <= freq
                {
                    continue;
                }
                let end = curve.path.length();
                let plain: Vec<usize> = (0..curve.balls.len())
                    .filter(|&i| {
                        let b = &curve.balls[i];
                        if b.is_exploding() || b.power_up.is_some() || b.wp <= 0.0 || b.wp >= end {
                            return false;
                        }
                        let p = curve.path.sample(b.wp);
                        !p.in_tunnel && p.pos.cmpge(bmin).all() && p.pos.cmple(bmax).all()
                    })
                    .collect();
                if let Some(&i) = self.rng.pick(&plain) {
                    curve.balls[i].power_up = Some(PowerUpState { kind, timer: 0 });
                    curve.last_power_up[slot] = now;
                }
            }
        }
    }

    fn update_coin(&mut self, events: &mut Vec<SimEvent>) {
        let now = self.stats.ticks;
        if let Some(coin) = &mut self.coin {
            coin.age += 1;
            if coin.age >= COIN_LIFETIME {
                events.push(SimEvent::CoinVanished { pos: coin.pos });
                self.coin = None;
                self.last_coin = now;
            }
            return;
        }
        if now < self.last_coin + COIN_COOLDOWN
            || self.target_reached.is_some()
            || self.settings.treasure_freq == 0
            || self.rng.below(self.settings.treasure_freq) != 0
        {
            return;
        }
        let open: Vec<Vec2> = self
            .treasures
            .iter()
            .filter(|t| {
                // Точка доступна, если хотя бы одна из указанных кривых
                // заполнена на нужный процент.
                self.curves
                    .iter()
                    .zip(&t.dist)
                    .any(|(c, dist)| dist.is_some_and(|d| c.percent_full() as f32 >= d))
            })
            .map(|t| t.pos)
            .collect();
        if let Some(&pos) = self.rng.pick(&open) {
            self.coin = Some(Coin { pos, age: 0 });
            events.push(SimEvent::CoinSpawned { pos });
        }
    }

    fn collect_coin(&mut self, events: &mut Vec<SimEvent>) {
        if let Some(coin) = self.coin.take() {
            let points =
                scoring::coin_points(self.gauge_to - self.gauge_from, self.survival());
            self.score += points;
            self.stats.coins += 1;
            self.last_coin = self.stats.ticks;
            events.push(SimEvent::CoinCollected { pos: coin.pos, points });
        }
    }

    // ---------------------------------------------------------- шкала и конец уровня

    fn update_gauge(&mut self, events: &mut Vec<SimEvent>) {
        let now = self.stats.ticks;
        if let Some(reached) = self.target_reached {
            // Уровень затянулся: частые бомбы и ускорение доводят его до развязки.
            if now == reached + ANTI_STALL_TICKS {
                self.settings.power_freq = [500, 0, 0, 0];
                self.settings.acc_rate = 0.0003;
            }
            return;
        }
        while self.score >= self.gauge_to {
            if self.survival() {
                self.rank_up(events);
                continue;
            }
            self.target_reached = Some(now);
            for curve in &mut self.curves {
                curve.spawning_stopped = true;
                if curve.percent_full() > 35 {
                    curve.backward_ticks = self.settings.zuma_back as u16;
                    curve.slow_ticks = self.settings.zuma_slow as u16;
                }
            }
            events.push(SimEvent::TargetReached);
            return;
        }
    }

    fn rank_up(&mut self, events: &mut Vec<SimEvent>) {
        let bonus =
            self.curves.iter().map(|c| scoring::survival_rank_bonus(c.percent_full())).sum();
        self.level += 1;
        if let Some(next) = self.levels.get(self.level) {
            self.settings = next.clone();
        }
        self.score += bonus;
        self.gauge_from = self.score;
        self.gauge_to = self.score + scoring::SURVIVAL_STEP;
        events.push(SimEvent::RankUp { level: self.level, bonus });
    }

    fn update_danger(&mut self, events: &mut Vec<SimEvent>) {
        // Самый близкий к черепу шар: какая доля опасной зоны ещё впереди.
        let worst = self
            .curves
            .iter()
            .filter(|c| c.lead_wp() >= c.danger_wp(&self.settings))
            .map(|c| {
                let left = (c.path.length() - c.lead_wp()).max(0.0) / self.settings.danger;
                (left, c.path.sample(c.path.length()).pos)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if worst.is_some() != self.in_danger {
            self.in_danger = worst.is_some();
            self.next_warning = self.stats.ticks;
            events.push(SimEvent::DangerChanged { in_danger: self.in_danger });
        }
        if let Some((left, pos)) = worst
            && self.stats.ticks >= self.next_warning
        {
            // Интервал сигнала: от 4.1 с на границе зоны до 0.1 с у черепа.
            self.next_warning = self.stats.ticks + (left * 400.0) as u32 + 10;
            events.push(SimEvent::WarningPulse { pos });
        }
    }

    fn check_end(&mut self, events: &mut Vec<SimEvent>) {
        if let Some(c) = self.curves.iter().find(|c| c.lead_wp() >= c.path.length()) {
            events.push(SimEvent::LoseStarted { pos: c.path.sample(c.path.length()).pos });
            self.bullets.clear();
            self.coin = None;
            self.phase = Phase::Losing { tick: 0 };
        } else if self.target_reached.is_some() && self.curves.iter().all(CurveState::is_empty) {
            self.bullets.clear();
            self.coin = None;
            let trails = self
                .curves
                .iter()
                .map(|c| Trail { wp: c.cleared_wp, next_pop: c.cleared_wp, done: false })
                .collect();
            self.phase = Phase::Outro { trails };
            events.push(SimEvent::LevelCleared);
        }
    }

    fn tick_outro(&mut self, events: &mut Vec<SimEvent>) {
        let Phase::Outro { trails } = &mut self.phase else { return };
        let mut done = true;
        for (trail, curve) in trails.iter_mut().zip(&self.curves) {
            if trail.done {
                continue;
            }
            done = false;
            if trail.wp >= trail.next_pop {
                trail.next_pop += scoring::TRAIL_POP_EVERY;
                self.score += scoring::TRAIL_POP_POINTS;
                let pos = curve.path.sample(trail.wp).pos;
                events.push(SimEvent::TrailPop { pos, points: scoring::TRAIL_POP_POINTS });
            }
            trail.wp += TRAIL_SPEED;
            trail.done = trail.wp >= curve.path.length();
        }
        if done {
            let ace_bonus = scoring::ace_time_bonus(self.stats.seconds(), self.ace_time());
            self.score += ace_bonus;
            self.phase = Phase::Won { ace_bonus };
            events.push(SimEvent::LevelWon { ace_bonus });
        }
    }
}
