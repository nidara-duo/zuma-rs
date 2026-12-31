//! Игровой экран: крутит симуляцию с шагом 100 Гц, рисует поле
//! и превращает события ядра в звук и эффекты.

use std::f32::consts::{FRAC_PI_2, TAU};

use macroquad::prelude::*;
use zuma_sim::bot::Bot;
use zuma_sim::{
    Ball, Board, CurveState, GameMode, INTRO_TICKS, Input, Phase, PowerUpKind, SIM_HZ, Session,
    SimEvent,
};

use crate::assets::{LEVELS_PER_RANK, Library, RANKS, Textures, to_screen, to_sim};
use crate::audio::{Audio, Music};
use crate::fx::{Fx, Snow, TINTS};
use crate::save::{Play, SavedGame};
use crate::ui::{Align, CREAM, Face, GOLD, H, Ui, W, clock, fade, image, number, scatter, sprite};

/// Чаще этого тревожная музыка не переключается.
const MUSIC_COOLDOWN: f32 = 5.0;
/// Длина отдачи лягушки в тиках.
const RECOIL: f32 = 18.0;
/// Кадров анимации качения у каждого цвета.
const FRAMES: [f32; 6] = [47.0, 50.0, 50.0, 50.0, 50.0, 50.0];
const MENU_BUTTON: Rect = Rect::new(1122.0, 2.0, 128.0, 38.0);

pub struct Player {
    pub aim: Vec2,
    pub fire: bool,
    pub swap: bool,
}

pub enum Control<'a> {
    Player(Player),
    Bot(&'a mut Bot),
}

pub struct Game {
    pub play: Play,
    pub board: Board,
    pub session: Session,
    pub title: String,
    subtitle: String,
    pub newyear: bool,
   background: Option<Texture2D>,
    top: Option<Texture2D>,
    pub fx: Fx,
    /// Недоигранная часть тика; она же — доля интерполяции при рисовании.
    acc: f32,
    time: f32,
    fire: bool,
    swap: bool,
    shown_score: f32,
    record: u32,
    beaten: bool,
    /// Звуки, которые нужно сыграть чуть позже.
    later: Vec<(f32, &'static str)>,
    music: Music,
    music_age: f32,
    /// Насколько открыта пасть черепа на каждой кривой.
    jaws: Vec<f32>,
    pub show_clock: bool,
    stars_move: bool,
    stars_shift: f32,
}

fn pan(pos: Vec2) -> f32 {
    (to_screen(pos).x / W * 2.0 - 1.0) * 0.6
}

impl Game {
    /// Начинает уровень или, если передана `board`, продолжает сохранённый.
    pub fn open(
        lib: &Library,
        play: Play,
        session: Session,
        board: Option<Board>,
        record: u32,
        seed: u64,
    ) -> Result<Self, String> {
        let def = lib.board_def(&play)?;
        let map = lib.map_of(&play).ok_or("Карта не найдена")?;
        let board = match board {
            Some(mut board) => {
                if !board.attach(&def) {
                    return Err("Сохранённая партия не подходит к карте".into());
                }
                board
            }
            None => Board::new(&def, session.level_score, seed),
        };
        let subtitle = match &play {
            Play::Campaign { id, index } => {
                let levels = lib.campaign(*id);
                let level = &levels[*index];
                if map.newyear {
                    format!("Уровень {} из {}", index + 1, levels.len())
                } else {
                    format!("Стадия {}, уровень {}", level.stage + 1, level.step + 1)
                }
            }
            Play::Practice { rank, .. } => format!("На счёт — {}", RANKS[*rank]),
            Play::Survival { rank, .. } => format!("На выживание — {}", RANKS[*rank]),
        };
        let (background, top) = lib.backdrop(map);
        Ok(Self {
            title: map.name.clone(),
            subtitle,
            newyear: map.newyear,
            background,
            top,
            fx: Fx::default(),
            acc: 0.0,
            time: 0.0,
            fire: false,
            swap: false,
            shown_score: board.score as f32,
            record,
            beaten: record > 0 && board.score > record,
            later: Vec::new(),
            music: Music::Game,
            music_age: MUSIC_COOLDOWN,
            jaws: vec![0.0; board.curves.len()],
            show_clock: true,
            stars_move: true,
            stars_shift: 0.0,
            play,
            board,
            session,
        })
    }

    pub fn snapshot(&self) -> SavedGame {
        SavedGame {
            play: self.play.clone(),
            session: self.session.clone(),
            board: self.board.clone(),
        }
    }

    pub fn toggle_stars(&mut self) {
        self.stars_move = !self.stars_move;
    }

    // ------------------------------------------------------------ обновление

    pub fn update(&mut self, dt: f32, mut control: Control, audio: &mut Audio) {
        if let Control::Player(p) = &control {
            // Клик мог прийтись на кадр без единого тика — запоминаем его.
            self.fire |= p.fire;
            self.swap |= p.swap;
        }
        self.acc += dt.min(0.1) * SIM_HZ as f32;
        let mut events = Vec::new();
        while self.acc >= 1.0 {
            self.acc -= 1.0;
            let input = match &mut control {
                Control::Player(p) => Input {
                    aim: to_sim(p.aim),
                    fire: std::mem::take(&mut self.fire),
                    swap: std::mem::take(&mut self.swap),
                },
                Control::Bot(bot) => bot.play(&self.board),
            };
            self.board.tick(&input, &mut events);
            self.trails(audio);
            for event in events.drain(..) {
                self.react(&event, audio);
            }
        }
        self.milestones(audio);
        self.animate(dt, audio);
    }

    /// Плавные вещи, которые живут и на паузе между уровнями.
    pub fn animate(&mut self, dt: f32, audio: &mut Audio) {
        self.time += dt;
        self.music_age += dt;
        if self.stars_move {
            self.stars_shift += dt * 14.0;
        }
        self.fx.update(dt);
        let gap = self.board.score as f32 - self.shown_score;
        self.shown_score += gap * (dt * 7.0).min(1.0);
        if gap.abs() < 1.0 {
            self.shown_score = self.board.score as f32;
        }
        for (jaw, curve) in self.jaws.iter_mut().zip(&self.board.curves) {
            let danger = curve.danger_wp(&self.board.settings);
            let end = curve.path.length();
            let losing = matches!(self.board.phase, Phase::Losing { .. });
            let open = if losing {
                1.0
            } else {
                ((curve.lead_wp() - danger) / (end - danger)).clamp(0.0, 1.0)
            };
            *jaw += (open - *jaw) * (dt * 8.0).min(1.0);
        }
        self.later.retain_mut(|(wait, name)| {
            *wait -= dt;
            if *wait <= 0.0 {
                audio.play(name);
            }
            *wait > 0.0
        });
    }

    fn milestones(&mut self, audio: &mut Audio) {
        let gained = self.session.award_lives(self.board.score);
        if gained > 0 {
            self.fx.label("Дополнительная жизнь!", vec2(W / 2.0, 200.0), 54.0, TINTS[1]);
            self.later.extend([(0.0, "extralife"), (0.3, "extralife"), (0.6, "extralife")]);
        }
        if !self.beaten && self.record > 0 && self.board.score > self.record {
            self.beaten = true;
            self.fx.label("Новый рекорд!", vec2(W / 2.0, 150.0), 64.0, GOLD);
            for _ in 0..2 {
                self.fx.firework();
            }
            audio.play("choral1");
        }
        let wanted = if self.board.in_danger { Music::Danger } else { Music::Game };
        if wanted != self.music && self.music_age >= MUSIC_COOLDOWN {
            self.music = wanted;
            self.music_age = 0.0;
        }
        if matches!(self.board.phase, Phase::Intro { .. } | Phase::Rolling | Phase::Playing) {
            audio.music(self.music);
        }
    }

    /// Бегущие огоньки: в начале уровня по всему пути, в конце — к черепу.
    fn trails(&mut self, audio: &mut Audio) {
        let color = Color::new(1.0, 0.85, 0.45, 1.0);
        match &self.board.phase {
            Phase::Intro { tick } => {
                if tick % 12 == 1 {
                    audio.play_ex("lighttrail2", 0.5, -(*tick as f32) / 12.0, 0.0);
                }
                let part = *tick as f32 / INTRO_TICKS as f32;
                for curve in &self.board.curves {
                    let at = curve.path.sample(part * curve.path.length()).pos;
                    self.fx.trail(to_screen(at), color);
                }
            }
            Phase::Outro { trails } => {
                for (trail, curve) in trails.iter().zip(&self.board.curves) {
                    if !trail.done {
                        self.fx.trail(to_screen(curve.path.sample(trail.wp).pos), color);
                    }
                }
            }
            _ => {}
        }
    }

    fn react(&mut self, event: &SimEvent, audio: &mut Audio) {
        match *event {
            SimEvent::RollStarted => {
                audio.play("chant1");
                audio.start_rolling();
            }
            SimEvent::RollEnded => audio.stop_rolling(),
            SimEvent::BallFired { pos, .. } => {
                audio.play_ex("fireball1", 0.8, 0.0, pan(pos));
            }
            SimEvent::BallSwapped => audio.play("frogland2"),
            SimEvent::BallMerged { pos } => {
                audio.play_ex("ballclick2", 0.9, 0.0, pan(pos));
            }
            SimEvent::BallsCollided { pos } => {
                audio.play_ex("ballclick1", 0.8, 0.0, pan(pos));
            }
            SimEvent::BallsExploded { pos, color, count, combo, points } => {
                let name = ["ballsdestroyed1", "ballsdestroyed2", "ballsdestroyed3", "ballsdestroyed4", "ballsdestroyed5"]
                    [combo.min(4) as usize];
                audio.play_ex(name, 1.0, 0.0, pan(pos));
                let volume = (combo as f32 * 0.2 + 0.4).min(1.0);
                audio.play_ex("chime1", volume, combo.min(12) as f32 * 2.0, pan(pos));
                let tint = TINTS[color as usize];
                let at = to_screen(pos);
                self.fx.burst(at, tint, 6 + 4 * count as usize, 260.0);
                self.fx.label(format!("+{points}"), at, 32.0 + 3.0 * combo.min(6) as f32, tint);
                if combo > 0 {
                    let size = 34.0 + 4.0 * combo.min(6) as f32;
                    self.fx.label(format!("Комбо ×{}", combo + 1), at + vec2(0.0, 34.0), size, tint);
                }
            }
            SimEvent::BallPopped { pos, color } => {
                self.fx.burst(to_screen(pos), TINTS[color as usize], 8, 320.0);
            }
            SimEvent::ChainBonus { pos, chain, bonus } => {
                audio.play_ex("chain1", 1.0, (chain as f32 - 5.0).min(14.0), pan(pos));
                let text = format!("Серия ×{chain}  +{bonus}");
                self.fx.label(text, to_screen(pos) - vec2(0.0, 40.0), 36.0, GOLD);
            }
            SimEvent::GapBonus { pos, gaps, bonus } => {
                audio.play("gapbonus1");
                let what = match gaps {
                    0 | 1 => "Сквозь просвет!",
                    2 => "Сквозь два просвета!",
                    _ => "Сквозь три просвета!",
                };
                let text = format!("{what}  +{bonus}");
                self.fx.label(text, to_screen(pos) - vec2(0.0, 76.0), 40.0, CREAM);
            }
            SimEvent::PowerUpActivated { pos, kind } => self.power_up(pos, kind, audio),
            SimEvent::CoinSpawned { pos } => {
                audio.play_ex("jewelappear", 0.4, 0.0, pan(pos));
            }
            SimEvent::CoinCollected { pos, points } => {
                audio.play("coingrab");
                let at = to_screen(pos);
                self.fx.burst(at, GOLD, 40, 330.0);
                self.fx.label(format!("+{points}"), at, 46.0, GOLD);
            }
            SimEvent::CoinVanished { pos } => {
                audio.play_ex("gemvanishes", 0.6, 0.0, pan(pos));
                self.fx.burst(to_screen(pos), GOLD, 8, 90.0);
            }
            SimEvent::TargetReached => {
                audio.play("chant4");
                self.fx.label("Зума!", vec2(W / 2.0, 230.0), 96.0, GOLD);
            }
            SimEvent::RankUp { level, bonus } => {
                audio.play("chant5");
                let text = format!("Ступень {}  +{bonus}", level + 1);
                self.fx.label(text, vec2(W / 2.0, 230.0), 58.0, GOLD);
            }
            SimEvent::WarningPulse { pos } => {
                audio.play_ex("warning1", 0.7, 0.0, pan(pos));
                self.fx.burst(to_screen(pos), TINTS[3], 6, 150.0);
            }
            SimEvent::DangerChanged { .. } => {}
            SimEvent::LoseStarted { pos } => {
                audio.start_rolling();
                audio.play("earthquake");
                self.fx.shake(9.0);
                self.fx.burst(to_screen(pos), TINTS[3], 50, 380.0);
            }
            SimEvent::LevelLost => {
                audio.stop_rolling();
                audio.play(if self.session.lives > 1 { "chant14" } else { "chant8" });
            }
            SimEvent::LevelCleared => audio.play("chant2"),
            SimEvent::TrailPop { pos, points } => {
                audio.play_ex("endoflevelpop1", 0.8, 0.0, pan(pos));
                let at = to_screen(pos);
                self.fx.burst(at, GOLD, 12, 200.0);
                self.fx.label(format!("+{points}"), at, 28.0, GOLD);
            }
            SimEvent::LevelWon { .. } => audio.play("chant3"),
        }
    }

    fn power_up(&mut self, pos: Vec2, kind: PowerUpKind, audio: &mut Audio) {
        let (sound, text) = match kind {
            PowerUpKind::Bomb => ("bombexplode", "Взрыв!"),
            PowerUpKind::Slow => ("slowdown1", "Замедление"),
            PowerUpKind::Accuracy => ("accuracy3", "Точный прицел"),
            PowerUpKind::Backwards => ("reverse1", "Назад!"),
        };
        audio.play_ex(sound, 1.0, 0.0, pan(pos));
        let at = to_screen(pos);
        self.fx.label(text, at - vec2(0.0, 44.0), 38.0, CREAM);
        if kind == PowerUpKind::Bomb {
            self.fx.shake(6.0);
            self.fx.blast(at);
        }
    }

    // ------------------------------------------------------------ рисование

    /// Рисует поле и HUD. Возвращает `true`, если нажата кнопка «Меню».
    pub fn draw(&self, ui: &mut Ui, tex: &Textures, live_aim: bool, snow: Option<&Snow>) -> bool {
        // На паузе показываем последнее состояние без дрожания.
        let alpha = self.acc.clamp(0.0, 1.0);
        match &self.background {
            Some(bg) => image(bg, Rect::new(0.0, 0.0, W, H), WHITE),
            None => self.draw_stars(tex),
        }
        for (curve, jaw) in self.board.curves.iter().zip(&self.jaws) {
            self.draw_skull(tex, curve, *jaw);
        }
        self.draw_balls(tex, 0, alpha);
        if let Some(top) = &self.top {
            image(top, Rect::new(0.0, 0.0, W, H), WHITE);
        }
        self.draw_balls(tex, 1, alpha);
        self.draw_coin(tex);

        let frog = to_screen(self.board.frog.pos);
        let dir = if live_aim {
            (ui.mouse - frog).try_normalize().unwrap_or(self.board.frog.dir)
        } else {
            self.board.frog.dir
        };
        if matches!(self.board.phase, Phase::Playing) {
            if self.board.accuracy_ticks > 0 {
                self.draw_laser(tex, dir);
            } else {
                self.draw_aim_dots(tex, dir);
            }
        }
        self.draw_frog(tex, frog, dir);
        for b in &self.board.bullets {
            let pos = to_screen(b.prev_pos.lerp(b.pos, alpha));
            let angle = b.vel.to_angle() - FRAC_PI_2;
            draw_ball(tex, b.color, 24.0, pos, angle);
        }
        self.fx.draw(tex);
        if let Some(snow) = snow {
            snow.draw(tex, 0.22);
        }
        let menu = self.draw_hud(ui, tex);
        self.draw_intro(ui);
        self.fx.draw_labels(ui);
        menu
    }

    fn draw_stars(&self, tex: &Textures) {
        draw_rectangle(0.0, 0.0, W, H, Color::from_hex(0x050615));
        let glow = Rect::new(0.0, 0.0, 64.0, 64.0);
        for i in 0..260u32 {
            let h = |k: u32| scatter(i, k);
            let depth = 0.2 + h(3);
            let x = (h(1) * W + self.stars_shift * depth) % W;
            let size = 3.0 + 9.0 * h(4) * depth;
            let twinkle = 0.35 + 0.25 * (self.time * (1.0 + h(5)) + h(6) * TAU).sin();
            let color = Color::new(0.70 + 0.20 * h(7), 0.78, 0.92, twinkle);
            sprite(&tex.glow, glow, vec2(x, h(2) * H), Vec2::splat(size), 0.0, color);
        }
    }

    fn draw_skull(&self, tex: &Textures, curve: &CurveState, jaw: f32) {
        let at = to_screen(curve.path.sample(curve.path.length()).pos);
        let size = Vec2::splat(132.0);
        sprite(&tex.objects, Rect::new(629.0, 0.0, 132.0, 132.0), at, size, 0.0, WHITE);
        let frame = (jaw * 11.0).round();
        let src = Rect::new(629.0, 132.0 + 132.0 * frame, 132.0, 132.0);
        sprite(&tex.objects, src, at, size, 0.0, WHITE);
    }

    /// Шары одного слоя: 0 — под накладкой туннелей, 1 — над ней.
    fn draw_balls(&self, tex: &Textures, layer: u8, alpha: f32) {
        let shadow = Rect::new(134.0, 2595.0, 48.0, 50.0);
        let spot = |curve: &CurveState, ball: &Ball| {
            let wp = ball.prev_wp + (ball.wp - ball.prev_wp) * alpha;
            let point = curve.path.sample(wp);
            let shown = (point.priority > 0) == (layer > 0) && wp < curve.path.length();
            shown.then(|| (wp, to_screen(point.pos), point.tangent.to_angle() - FRAC_PI_2))
        };
        let visible = |p: Vec2| p.x > -30.0 && p.x < W + 30.0 && p.y > -30.0 && p.y < H + 30.0;
        for curve in &self.board.curves {
            for ball in curve.balls.iter().filter(|b| !b.is_exploding()) {
                if let Some((wp, at, _)) = spot(curve, ball).filter(|s| visible(s.1)) {
                    let a = ((wp + 32.0) / 32.0).clamp(0.0, 1.0);
                    let color = Color::new(1.0, 1.0, 1.0, 0.5 * a);
                    sprite(&tex.objects, shadow, at + vec2(-4.0, 6.0), vec2(48.0, 50.0), 0.0, color);
                }
            }
        }
        for curve in &self.board.curves {
            for ball in &curve.balls {
                let Some((wp, at, angle)) = spot(curve, ball).filter(|s| visible(s.1)) else {
                    continue;
                };
                if let Some(t) = ball.explode_ticks {
                    let frame = (f32::from(t) / 40.0 * 16.0).floor().min(15.0);
                    let src = Rect::new(395.0, 120.0 * frame, 105.0, 120.0);
                    let turn = ball.id.0 as f32 * 2.4;
                    sprite(&tex.objects, src, at, vec2(105.0, 120.0), turn, TINTS[ball.color as usize]);
                    continue;
                }
                let a = ((wp + 32.0) / 32.0).clamp(0.0, 1.0);
                draw_ball_tinted(tex, ball.color, wp, at, angle, fade(WHITE, a));
                if let Some(power) = ball.power_up {
                    let row = match power.kind {
                        PowerUpKind::Accuracy => 2400.0,
                        PowerUpKind::Backwards => 2448.0,
                        PowerUpKind::Bomb => 2496.0,
                        PowerUpKind::Slow => 2544.0,
                    };
                    let size = Vec2::splat(48.0);
                    let src = Rect::new(48.0 * f32::from(ball.color), row, 48.0, 48.0);
                    // Стрелка в атласе смотрит вправо, а откат идёт к началу пути.
                    let turn = angle + FRAC_PI_2 + if power.kind == PowerUpKind::Backwards { TAU / 2.0 } else { 0.0 };
                    let see = power.visibility();
                    sprite(&tex.objects, src, at, size, turn, Color::new(1.0, 1.0, 1.0, see));
                    let pulse = (0.5 + 0.5 * (self.time * 5.0).sin()) * 0.55 * see;
                    let shine = Rect::new(288.0, row, 48.0, 48.0);
                    sprite(&tex.objects, shine, at, size, turn, Color::new(1.0, 1.0, 1.0, pulse));
                }
            }
            for m in &curve.merging {
                // Встраивающийся шар рисуем в слое его соседа по цепочке.
                let target = curve.balls.iter().find(|b| b.id == m.target);
                let point = curve.path.sample(target.map_or(0.0, |b| b.wp));
                if (point.priority > 0) == (layer > 0) {
                    let at = to_screen(curve.merging_pos(m, alpha));
                    draw_ball(tex, m.color, 24.0, at, point.tangent.to_angle() - FRAC_PI_2);
                }
            }
        }
    }

    fn draw_coin(&self, tex: &Textures) {
        let Some(coin) = &self.board.coin else { return };
        let grow = (coin.age as f32 / 20.0).min(1.0);
        let blink = if coin.is_fading() { 0.55 + 0.45 * (self.time * 12.0).sin() } else { 1.0 };
        let at = to_screen(coin.pos);
        let halo = 95.0 + 10.0 * (self.time * 3.0).sin();
        let light = fade(GOLD, 0.45 * blink);
        sprite(&tex.glow, Rect::new(0.0, 0.0, 64.0, 64.0), at, Vec2::splat(halo * grow), 0.0, light);
        let frame = (self.time * 24.0).floor() % 30.0;
        let src = Rect::new(340.0, 54.0 * frame, 54.0, 54.0);
        sprite(&tex.objects, src, at, Vec2::splat(54.0 * grow), 0.0, fade(WHITE, blink));
    }

    fn draw_laser(&self, tex: &Textures, dir: Vec2) {
        let (end, _) = self.board.aim_ray(dir);
        let color = TINTS[self.board.frog.current as usize];
        let from = to_screen(self.board.frog.pos + dir * 40.0);
        let to = to_screen(end);
        // Последние секунды луч мигает, предупреждая, что скоро погаснет.
        let left = self.board.accuracy_ticks as f32;
        let a = if left < 300.0 { 0.5 + 0.5 * (left * 0.1).sin() } else { 1.0 };
        draw_line(from.x, from.y, to.x, to.y, 7.0, fade(color, 0.22 * a));
        draw_line(from.x, from.y, to.x, to.y, 2.0, fade(color, 0.9 * a));
        sprite(&tex.glow, Rect::new(0.0, 0.0, 64.0, 64.0), to, Vec2::splat(34.0), 0.0, fade(color, a));
    }

    /// Мягкий пунктир направления выстрела: помогает целиться без бонуса точности.
    fn draw_aim_dots(&self, tex: &Textures, dir: Vec2) {
        let (end, _) = self.board.aim_ray(dir);
        let from = to_screen(self.board.frog.pos + dir * 48.0);
        let to = to_screen(end);
        let dist = from.distance(to).min(230.0);
        if dist < 24.0 {
            return;
        }
        let color = TINTS[self.board.frog.current as usize];
        let glow = Rect::new(0.0, 0.0, 64.0, 64.0);
        let step = 30.0;
        let mut d = 22.0;
        while d < dist {
            let t = d / dist;
            let a = (1.0 - t) * 0.42 + 0.08;
            let at = from + dir * d;
            sprite(&tex.glow, glow, at, Vec2::splat(16.0), 0.0, fade(color, a * 0.65));
            draw_circle(at.x, at.y, 3.0 * (1.0 - 0.3 * t), fade(CREAM, a));
            d += step;
        }
    }

    fn draw_frog(&self, tex: &Textures, at: Vec2, dir: Vec2) {
        let frog = &self.board.frog;
        let kick = (1.0 - frog.since_fire as f32 / RECOIL).max(0.0);
        let angle = dir.to_angle() - FRAC_PI_2;
        let size = Vec2::splat(162.0);
        let cell = |x: f32, y: f32| Rect::new(x, y, 162.0, 162.0);
        let body = at - dir * 10.0 * kick;
        sprite(&tex.frog, cell(162.0, 162.0), at, size, angle, WHITE);
        sprite(&tex.frog, cell(0.0, 0.0), body, size, angle, WHITE);
        // Шар подаётся на язык, как только первые шары выкатились на поле;
        // во время короткой заставки язык спрятан, чтобы рот не пустовал.
        let armed = matches!(self.board.phase, Phase::Playing)
            || (matches!(self.board.phase, Phase::Rolling)
                && self.board.curves.iter().any(|c| c.balls.len() >= 4));
        if armed {
            let tongue = body + dir * (25.0 - 40.0 * kick);
            sprite(&tex.frog, cell(162.0, 0.0), tongue, size, angle, WHITE);
            draw_ball(tex, frog.current, 24.0, body + dir * (35.0 - 40.0 * kick), angle);
            // Самоцвет на спине виден сквозь отверстие в верхнем слое.
            let src = Rect::new(234.0 + 15.0 * f32::from(frog.next), 633.0, 15.0, 15.0);
            sprite(&tex.frog, src, body - dir * 40.0, Vec2::splat(24.0), angle, WHITE);
        }
        let blink = self.time % 4.3;
        let eye = if blink < 0.06 || (0.12..0.18).contains(&blink) {
            1.0
        } else if blink < 0.12 {
            2.0
        } else {
            0.0
        };
        sprite(&tex.frog, cell(0.0, 162.0 + 162.0 * eye), body, size, angle, WHITE);
        if self.newyear {
            let hat = Rect::new(0.0, 0.0, tex.hat.width(), tex.hat.height());
            let size = hat.size() * (74.0 / hat.w.max(hat.h));
            sprite(&tex.hat, hat, body - dir * 30.0, size, angle, WHITE);
            if armed {
                // Колпак закрывает самоцвет, поэтому следующий шар лежит на колпаке.
                let at = body - dir * 40.0;
                draw_circle(at.x, at.y, 15.5, Color::new(0.10, 0.03, 0.05, 0.9));
                draw_circle(at.x, at.y, 14.5, CREAM);
                let src = Rect::new(48.0 * f32::from(frog.next), 48.0 * 24.0, 48.0, 48.0);
                sprite(&tex.objects, src, at, Vec2::splat(26.0), angle, WHITE);
            }
        }
    }

    fn draw_hud(&self, ui: &mut Ui, tex: &Textures) -> bool {
        let src = Rect::new(0.0, 56.0, W, H);
        sprite(&tex.hud, src, vec2(W / 2.0, H / 2.0), vec2(W, H), 0.0, WHITE);

        let lives = self.session.lives;
        let icon = Rect::new(41.0, 18.0, 39.0, 36.0);
        if self.board.mode == GameMode::Adventure {
            let shown = if lives > 3 { 1 } else { lives };
            for i in 0..shown {
                let x = if lives > 3 { 64.0 } else { 60.0 + 37.0 * i as f32 };
                sprite(&tex.hud, icon, vec2(x, 22.0), vec2(33.0, 30.0), 0.0, WHITE);
            }
            if lives > 3 {
                ui.text(&format!("× {lives}"), vec2(88.0, 30.0), 24.0, Face::Title, CREAM, Align::Left);
            }
        }
        let badge = match &self.play {
            Play::Campaign { index, .. } if self.newyear => format!("ур. {}", index + 1),
            Play::Campaign { .. } => {
                let digits: Vec<&str> = self
                    .subtitle
                    .split(|c: char| !c.is_ascii_digit())
                    .filter(|s| !s.is_empty())
                    .collect();
                digits.join("–")
            }
            Play::Practice { rank, .. } => RANKS[*rank].split(' ').next().unwrap_or("").into(),
            Play::Survival { rank, .. } => format!("ст. {}", rank * LEVELS_PER_RANK + self.board.level + 1),
        };
        let mut badge_size = 20.0;
        badge_size *= (78.0 / ui.measure(&badge, badge_size, Face::Title).max(1.0)).min(1.0);
        ui.text(&badge, vec2(459.0, 16.5 + badge_size * 0.31), badge_size, Face::Title, CREAM, Align::Center);

        let color = if self.beaten { GOLD } else { CREAM };
        let score = number(self.shown_score.round() as u32);
        let mut score_size = 24.0;
        score_size *= (130.0 / ui.measure(&score, score_size, Face::Body).max(1.0)).min(1.0);
        ui.text(&score, vec2(640.0, 16.5 + score_size * 0.34), score_size, Face::Body, color, Align::Center);

        let full = self.board.target_reached.is_some();
        let part = self.board.gauge();
        let (y, len) = if full { (1.0, 92.0) } else { (28.0, 92.0 * part) };
        if len >= 2.0 {
            let src = Rect::new(774.0, y, len, 25.0);
            sprite(&tex.hud, src, vec2(774.0 + len / 2.0, 16.0), vec2(len, 24.0), 0.0, WHITE);
        }

        // Рекорд и время — в нижних углах, строго над полосой рамки.
        let goal = if self.beaten {
            Some("Это новый рекорд!".to_owned())
        } else {
            (self.record > 0).then(|| format!("Рекорд: {}", number(self.record)))
        };
        if let Some(text) = goal {
            plate(ui, &text, 34.0, true);
        }
        if self.show_clock {
            let spent = self.board.stats.seconds();
            let ace = self.board.ace_time();
            let text = if self.board.mode == GameMode::Survival || ace <= spent {
                format!("Время {}", clock(spent))
            } else {
                format!("Время {}   бонус до {}", clock(spent), clock(ace))
            };
            plate(ui, &text, W - 34.0, false);
        }
        ui.button(tex, MENU_BUTTON, "Меню", true)
    }

    fn draw_intro(&self, ui: &Ui) {
        let Phase::Intro { tick } = self.board.phase else { return };
        let t = tick as f32 / INTRO_TICKS as f32;
        let a = (t * 6.0).min((1.0 - t) * 6.0).clamp(0.0, 1.0);
        ui.banner(&self.title, vec2(W / 2.0, 150.0), 84.0, fade(GOLD, a));
        ui.banner(&self.subtitle, vec2(W / 2.0, 205.0), 36.0, fade(CREAM, a));
    }

    /// Можно ли сейчас стрелять в эту точку экрана (не по кнопке меню).
    pub fn accepts_click(point: Vec2) -> bool {
        !MENU_BUTTON.contains(point)
    }
}

/// Подпись на полупрозрачной плашке у нижнего края.
fn plate(ui: &Ui, text: &str, x: f32, left: bool) {
    let size = 20.0;
    let w = ui.measure(text, size, Face::Body) + 24.0;
    let from = if left { x } else { x - w };
    draw_rectangle(from, 668.0, w, 28.0, Color::new(0.03, 0.05, 0.10, 0.72));
    draw_rectangle_lines(from, 668.0, w, 28.0, 1.5, fade(GOLD, 0.55));
    ui.text(text, vec2(from + 12.0, 689.0), size, Face::Body, CREAM, Align::Left);
}

fn draw_ball(tex: &Textures, color: u8, wp: f32, at: Vec2, angle: f32) {
    draw_ball_tinted(tex, color, wp, at, angle, WHITE);
}

fn draw_ball_tinted(tex: &Textures, color: u8, wp: f32, at: Vec2, angle: f32, tint: Color) {
    let frame = wp.rem_euclid(FRAMES[color as usize]).floor();
    let src = Rect::new(48.0 * f32::from(color), 48.0 * frame, 48.0, 48.0);
    sprite(&tex.objects, src, at, Vec2::splat(48.0), angle, tint);
}
