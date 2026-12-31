//! Экраны игры и переходы между ними.

use std::collections::HashMap;

use macroquad::input::utils::{register_input_subscriber, repeat_all_miniquad_input};
use macroquad::miniquad::window::set_fullscreen;
use macroquad::prelude::*;
use zuma_sim::{GameMode, Phase, Progress, Session};

use crate::assets::{LEVELS_PER_RANK, Library, RANKS, Textures, greeting};
use crate::audio::{Audio, Music};
use crate::fx::{Fx, Snow};
use crate::game::{Control, Game, Player};
use crate::save::{CampaignId, Play, Profile, SavedGame, Storage, today};
use crate::ui::{Align, CREAM, DIM, Face, GOLD, H, Ui, W, clock, fade, image, number, scatter, sprite};

const MAPS_PER_PAGE: usize = 12;
const AUTOSAVE_EVERY: f32 = 20.0;
const NAME_LIMIT: usize = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Greeting,
    Menu,
    Levels(CampaignId),
    Gauntlet,
    Records,
    Settings,
    Help,
    Play,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    NewYear,
    Classic,
    Practice,
    Survival,
}

/// Что показано поверх игрового поля.
pub enum Overlay {
    None,
    Pause,
    PauseSettings,
    LifeLost,
    Report(Report),
}

/// Итоги уровня или партии.
pub struct Report {
    title: String,
    lines: Vec<(String, String)>,
    /// Место в таблице рекордов, если партия окончена и результат попал в неё.
    place: Option<usize>,
    /// До этого таблица была пуста: побеждать было некого.
    first: bool,
    next: Next,
    age: f32,
    festive: bool,
}

/// Что показать на карточке карты.
struct Card<'a> {
    id: &'a str,
    title: &'a str,
    /// Подпись в правом верхнем углу.
    corner: &'a str,
    open: bool,
    chosen: bool,
}

enum Next {
    /// Следующий уровень кампании.
    Level(Play, Session),
    /// Партия закончена, можно сыграть ещё раз.
    Again(Play),
}

/// Следит, не переключились ли на другое окно.
struct FocusWatch {
    subscriber: usize,
    lost: bool,
}

impl FocusWatch {
    fn new() -> Self {
        Self { subscriber: register_input_subscriber(), lost: false }
    }

    /// Был ли потерян фокус с прошлого вызова.
    fn take_lost(&mut self) -> bool {
        let subscriber = self.subscriber;
        repeat_all_miniquad_input(self, subscriber);
        std::mem::take(&mut self.lost)
    }
}

impl miniquad::EventHandler for FocusWatch {
    fn update(&mut self) {}

    fn draw(&mut self) {}

    // На Windows это же событие приходит и при переключении на другую программу.
    fn window_minimized_event(&mut self) {
        self.lost = true;
    }
}

pub struct App {
    focus: FocusWatch,
    pub lib: Library,
    tex: Textures,
    pub ui: Ui,
    audio: Audio,
    storage: Storage,
    pub profile: Profile,
    snow: Snow,
    fx: Fx,
    thumbs: HashMap<String, Option<Texture2D>>,
    greeting: String,
    pub screen: Screen,
    pub overlay: Overlay,
    pub game: Option<Game>,
    pub saved: Option<SavedGame>,
    /// Партия, которую хотят начать поверх незаконченной.
    pending: Option<Play>,
    pub map: usize,
    pub page: usize,
    pub rank: usize,
    pub survival: bool,
    pub tab: Tab,
    /// Куда возвращаться из настроек.
    editing_name: bool,
    time: f32,
    since_save: f32,
    quitting: bool,
}

impl App {
    pub fn new(lib: Library, tex: Textures, ui: Ui, audio: Audio, storage: Storage, profile: Profile) -> Self {
        let screen = if profile.greeted { Screen::Menu } else { Screen::Greeting };
        Self {
            focus: FocusWatch::new(),
            greeting: greeting(&lib.dirs.roots),
            saved: storage.load_game(),
            lib,
            tex,
            ui,
            audio,
            storage,
            profile,
            snow: Snow::new(110),
            fx: Fx::default(),
            thumbs: HashMap::new(),
            screen,
            overlay: Overlay::None,
            game: None,
            pending: None,
            map: 0,
            page: 0,
            rank: 0,
            survival: true,
            tab: Tab::NewYear,
            editing_name: false,
            time: 0.0,
            since_save: 0.0,
            quitting: false,
        }
    }

    // ------------------------------------------------------------ партия

    /// Начинает новую партию; если есть незаконченная, сперва спрашивает.
    fn request(&mut self, play: Play) {
        if self.saved.is_some() {
            self.pending = Some(play);
        } else {
            self.start(play);
        }
    }

    pub fn start(&mut self, play: Play) {
        let mode = match play {
            Play::Campaign { .. } => GameMode::Adventure,
            Play::Practice { .. } => GameMode::Practice,
            Play::Survival { .. } => GameMode::Survival,
        };
        self.launch(play, Session::new(mode), None);
    }

    fn launch(&mut self, play: Play, session: Session, board: Option<zuma_sim::Board>) {
        let record = self.profile.best(&play.table_key());
        let seed = (miniquad::date::now() * 1000.0) as u64;
        self.overlay = Overlay::None;
        match Game::open(&self.lib, play, session, board, record, seed) {
            Ok(game) => {
                self.game = Some(game);
                self.screen = Screen::Play;
                self.save_game();
            }
            Err(e) => {
                eprintln!("{e}");
                self.game = None;
                self.saved = None;
                self.screen = Screen::Menu;
            }
        }
    }

    pub fn resume(&mut self) {
        if let Some(saved) = self.saved.take() {
            self.launch(saved.play, saved.session, Some(saved.board));
            // Возвращаемся на паузу, чтобы не попасть сразу в гущу событий.
            if self.game.is_some() {
                self.overlay = Overlay::Pause;
            }
        }
    }

    fn save_game(&mut self) {
        self.since_save = 0.0;
        if let Some(game) = &self.game {
            let saved = game.snapshot();
            self.storage.store_game(&saved);
            self.saved = Some(saved);
        }
    }

    fn forget_game(&mut self) {
        self.storage.forget_game();
        self.saved = None;
    }

    /// Выходит в меню; партию можно будет продолжить.
    fn leave(&mut self) {
        if matches!(self.overlay, Overlay::None | Overlay::Pause | Overlay::PauseSettings) {
            self.save_game();
        }
        self.audio.stop_rolling();
        self.game = None;
        self.overlay = Overlay::None;
        self.screen = Screen::Menu;
    }

    /// Записывает счёт брошенной партии в таблицу, чтобы он не пропал.
    fn retire_saved(&mut self) {
        if let Some(saved) = self.saved.take() {
            // «На счёт» засчитывается только пройденный уровень.
            if !matches!(saved.play, Play::Practice { .. }) {
                self.record(&saved.play, saved.board.score, saved.board.level);
            }
            self.forget_game();
        }
    }

    fn record(&mut self, play: &Play, score: u32, level: usize) -> Option<usize> {
        let note = match play {
            Play::Campaign { id, index } => {
                // Старая партия могла остаться от другого набора карт.
                match self.lib.campaign(*id).get(*index) {
                    Some(l) if *id == CampaignId::Classic => format!("уровень {}–{}", l.stage + 1, l.step + 1),
                    _ => format!("уровень {}", index + 1),
                }
            }
            Play::Practice { rank, .. } => RANKS[*rank].to_owned(),
            Play::Survival { rank, .. } => format!("ступень {}", rank * LEVELS_PER_RANK + level + 1),
        };
        let place = self.profile.add_score(&play.table_key(), score, today(), note);
        self.storage.store_profile(&self.profile);
        place
    }

    /// Уровень пройден: считаем итоги и готовим следующий.
    fn level_won(&mut self) {
        let Some(game) = &mut self.game else { return };
        let Phase::Won { ace_bonus } = game.board.phase else { return };
        let (stats, before) = (game.board.stats.clone(), game.session.level_score);
        let mut score = game.board.score;
        let gained = score - before;
        game.session.level_won(score, &stats);
        let session = game.session.clone();
        let play = game.play.clone();
        let map = game.title.clone();
        let level = game.board.level;
        self.audio.music(Music::Win);

        let key = self.lib.map_of(&play).map(|m| m.graphics.id.clone()).unwrap_or_default();
        let fastest = self.profile.add_time(&format!("{}/{key}", play.table_key()), stats.seconds());
        let mut lines = vec![("Очки за уровень".into(), number(gained))];
        let time = clock(stats.seconds()) + if fastest { "  — лучшее время!" } else { "" };
        lines.push(("Время".into(), time));
        if ace_bonus > 0 {
            lines.push(("Бонус за скорость".into(), format!("+{}", number(ace_bonus))));
        }
        lines.push(("Комбо / самое длинное".into(), format!("{} / ×{}", stats.combos, stats.max_combo + 1)));
        lines.push(("Лучшая серия".into(), stats.max_chain.to_string()));
        lines.push(("Просветы / монеты".into(), format!("{} / {}", stats.gaps, stats.coins)));

        let mut report = Report {
            title: format!("{map} — пройдено!"),
            lines,
            place: None,
            first: self.profile.best(&play.table_key()) == 0,
            next: Next::Again(play.clone()),
            age: 0.0,
            festive: false,
        };
        if let Play::Campaign { id, index } = play {
            self.profile.add_level_score(&key, gained);
            let total = self.lib.campaign(id).len();
            self.profile.unlock(id.key(), (index + 2).min(total));
            if index + 1 < total {
                report.lines.push(("Всего очков".into(), number(score)));
                let next = Play::Campaign { id, index: index + 1 };
                self.store_next_level(&next, &session);
                report.next = Next::Level(next, session);
            } else {
                let bonus = session.final_bonus();
                score += bonus;
                report.lines.push((format!("Жизни: {}", session.lives), format!("+{}", number(bonus))));
                report.lines.push(("Итог".into(), number(score)));
                report.title = match id {
                    CampaignId::NewYear => format!("С Новым годом, {}!", self.profile.player),
                    CampaignId::Classic => "Все стадии пройдены!".into(),
                };
                report.festive = true;
                report.next = Next::Again(Play::Campaign { id, index: 0 });
                report.place = self.record(&play, score, level);
                self.forget_game();
            }
        } else {
            report.lines.push(("Итог".into(), number(score)));
            report.place = self.record(&play, score, level);
            self.forget_game();
        }
        self.storage.store_profile(&self.profile);
        self.overlay = Overlay::Report(report);
    }

    /// Сохраняет начало следующего уровня: можно закрыть игру прямо с итогов.
    fn store_next_level(&mut self, play: &Play, session: &Session) {
        if let Ok(def) = self.lib.board_def(play) {
            let seed = (miniquad::date::now() * 1000.0) as u64;
            let board = zuma_sim::Board::new(&def, session.level_score, seed);
            let saved = SavedGame { play: play.clone(), session: session.clone(), board };
            self.storage.store_game(&saved);
            self.saved = Some(saved);
        }
    }

    fn level_lost(&mut self) {
        let Some(game) = &mut self.game else { return };
        let stats = game.board.stats.clone();
        let (score, level) = (game.board.score, game.board.level);
        let play = game.play.clone();
        if game.session.level_lost(&stats) == Progress::Retry {
            let session = game.session.clone();
            self.store_next_level(&play, &session);
            self.overlay = Overlay::LifeLost;
            return;
        }
        let total = game.session.total.clone();
        self.audio.music(Music::GameOver);
        // Как и в оригинале, «На счёт» засчитывается только при победе.
        let counted = !matches!(play, Play::Practice { .. });
        let first = self.profile.best(&play.table_key()) == 0;
        let place = if counted { self.record(&play, score, level) } else { None };
        self.forget_game();
        let mut lines = vec![
            (if counted { "Итог" } else { "Очки (уровень не пройден)" }.into(), number(score)),
            ("Время в игре".into(), clock(total.seconds())),
            ("Шаров взорвано".into(), number(total.balls)),
            ("Самое длинное комбо".into(), format!("×{}", total.max_combo + 1)),
            ("Лучшая серия".into(), total.max_chain.to_string()),
        ];
        if matches!(play, Play::Survival { .. }) {
            lines.insert(1, ("Ступень".into(), (level + 1).to_string()));
        }
        // Кампанию начинаем с того уровня, на котором остановились.
        self.overlay = Overlay::Report(Report {
            title: "Игра окончена".into(),
            lines,
            place,
            first,
            next: Next::Again(play),
            age: 0.0,
            festive: false,
        });
    }

    // ------------------------------------------------------------ кадр

    /// Рисует и обновляет один кадр. `false` — пора закрывать игру.
    pub fn frame(&mut self, dt: f32) -> bool {
        if is_quit_requested() {
            if self.screen == Screen::Play
                && matches!(self.overlay, Overlay::None | Overlay::Pause | Overlay::PauseSettings)
            {
                self.save_game();
            }
            self.quitting = true;
        }
        let away = self.focus.take_lost() || dt > 1.0;
        self.time += dt;
        self.snow.update(dt);
        self.fx.update(dt);
        self.ui.shake = self.game.as_ref().map_or(Vec2::ZERO, |g| g.fx.shake_offset());
        self.ui.begin();
        let alt = is_key_down(KeyCode::LeftAlt) || is_key_down(KeyCode::RightAlt);
        if is_key_pressed(KeyCode::F11) || (alt && is_key_pressed(KeyCode::Enter)) {
            self.profile.options.fullscreen ^= true;
            set_fullscreen(self.profile.options.fullscreen);
            self.storage.store_profile(&self.profile);
        }

        // Пока открыт вопрос поверх экрана, сам экран не кликается.
        let real = (self.ui.mouse, self.ui.clicked, self.ui.down);
        if self.pending.is_some() {
            (self.ui.mouse, self.ui.clicked, self.ui.down) = (Vec2::splat(-1e4), false, false);
        }
        match self.screen {
            Screen::Greeting => self.greeting_screen(),
            Screen::Menu => self.menu_screen(),
            Screen::Levels(id) => self.levels_screen(id),
            Screen::Gauntlet => self.gauntlet_screen(),
            Screen::Records => self.records_screen(),
            Screen::Settings => self.settings_screen(),
            Screen::Help => self.help_screen(),
            Screen::Play => self.play_screen(dt, away),
        }
        if self.pending.is_some() {
            (self.ui.mouse, self.ui.clicked, self.ui.down) = real;
            self.confirm_new_game();
        }
        // На экране поздравления и в итогах салют рисуется под панелью, чтобы не перекрывать текст.
        let fx_behind = self.screen == Screen::Greeting
            || (self.screen == Screen::Play && matches!(self.overlay, Overlay::Report(_)));
        if !fx_behind {
            self.fx.draw(&self.tex);
        }
        for name in self.ui.sounds.drain(..) {
            self.audio.play_ex(name, if name == "button2" { 0.35 } else { 0.8 }, 0.0, 0.0);
        }
        if self.quitting {
            self.storage.store_profile(&self.profile);
        }
        !self.quitting
    }

    fn backdrop(&mut self, dim: f32) {
        image(&self.tex.backdrop, Rect::new(0.0, 0.0, W, H), WHITE);
        if dim > 0.0 {
            draw_rectangle(0.0, 0.0, W, H, Color::new(0.01, 0.03, 0.10, dim));
        }
        if self.profile.options.snow {
            self.snow.draw(&self.tex, 0.60);
        }
    }

    fn heading(&self, text: &str) {
        self.ui.banner(text, vec2(W / 2.0, 62.0), 56.0, GOLD);
    }

    /// Кнопка «Назад» у левого края экрана и клавиша Esc.
    fn back_at(&mut self, x: f32) -> bool {
        let hit = self.ui.button(&self.tex, Rect::new(x, 652.0, 190.0, 48.0), "Назад", true);
        hit || is_key_pressed(KeyCode::Escape)
    }

    // ------------------------------------------------------------ поздравление и меню

    fn greeting_screen(&mut self) {
        self.audio.music(Music::NewYear);
        self.backdrop(0.0);
        self.fx.draw(&self.tex);
        let lines: Vec<&str> = self.greeting.lines().collect();
        let step = (380.0 / lines.len().max(1) as f32).min(42.0);
        let height = step * lines.len() as f32 + 200.0;
        let width = lines
            .iter()
            .map(|l| self.ui.measure(l, step * 0.80, Face::Title))
            .fold(520.0f32, f32::max)
            .min(1000.0)
            + 160.0;
        let r = Rect::new((W - width) / 2.0, (H - height) / 2.0, width, height);
        self.ui.panel(&self.tex, r);
        let mut y = r.y + 66.0 + step * 0.72;
        for (i, line) in lines.iter().enumerate() {
            let a = (self.time * 2.2 - i as f32 * 0.45).clamp(0.0, 1.0);
            let color = if i == 0 { GOLD } else { CREAM };
            let size = step * 0.80 * (1000.0 / self.ui.measure(line, step * 0.80, Face::Title).max(1.0)).min(1.0);
            self.ui.text(line, vec2(W / 2.0, y), size, Face::Title, fade(color, a), Align::Center);
            y += step;
        }
        if macroquad::rand::gen_range(0.0, 1.0) < 0.012 {
            self.fx.firework();
        }
        let button = Rect::new(W / 2.0 - 150.0, r.y + r.h - 110.0, 300.0, 62.0);
        let label = if self.profile.greeted { "В меню" } else { "Играть!" };
        if self.ui.button(&self.tex, button, label, true)
            || is_key_pressed(KeyCode::Escape)
            || is_key_pressed(KeyCode::Enter)
        {
            self.profile.greeted = true;
            self.storage.store_profile(&self.profile);
            self.fx = Fx::default();
            self.screen = Screen::Menu;
        }
    }

    fn menu_screen(&mut self) {
        self.audio.music(Music::NewYear);
        self.backdrop(0.0);
        let sway = (self.time * 0.9).sin() * 3.0;
        self.ui.banner("Новогодняя Зума", vec2(W / 2.0, 122.0 + sway), 102.0, GOLD);
        self.ui.banner(&countdown(), vec2(W / 2.0, 180.0), 32.0, CREAM);

        let best = self.profile.best("newyear");
        let count = if self.saved.is_some() { 4 } else { 3 };
        let stack_h = count as f32 * 78.0 - 10.0;
        let bottom_limit = if best > 0 { 566.0 } else { 616.0 };
        let start_y = (204.0 + bottom_limit - stack_h) * 0.5;
        let big = |i: usize| Rect::new(W / 2.0 - 200.0, start_y + 78.0 * i as f32, 400.0, 68.0);
        let mut slot = 0;
        if let Some(saved) = &self.saved {
            let name = self.lib.map_of(&saved.play).map_or("", |m| m.name.as_str()).to_owned();
            let score_line = format!("{} очков", number(saved.board.score));
            let r = big(0);
            if self.ui.button(&self.tex, r, "Продолжить", true) {
                self.resume();
                return;
            }
            let badge_w = self
                .ui
                .measure(&name, 22.0, Face::Title)
                .max(self.ui.measure(&score_line, 19.0, Face::Body))
                .clamp(160.0, 320.0)
                + 32.0;
            let badge = Rect::new(r.x + r.w + 18.0, r.y + 4.0, badge_w, 60.0);
            draw_rectangle(badge.x + 3.0, badge.y + 4.0, badge.w, badge.h, Color::new(0.0, 0.0, 0.0, 0.40));
            draw_rectangle(badge.x, badge.y, badge.w, badge.h, Color::new(0.04, 0.17, 0.19, 0.92));
            draw_rectangle_lines(badge.x - 1.0, badge.y - 1.0, badge.w + 2.0, badge.h + 2.0, 1.5, Color::new(0.10, 0.06, 0.02, 0.85));
            draw_rectangle_lines(badge.x, badge.y, badge.w, badge.h, 2.5, fade(GOLD, 0.88));
            let mut title_size = 22.0;
            title_size *= ((badge.w - 30.0) / self.ui.measure(&name, title_size, Face::Title).max(1.0)).min(1.0);
            self.ui.text(&name, vec2(badge.x + 16.0, badge.y + 27.0), title_size, Face::Title, GOLD, Align::Left);
            self.ui.text(&score_line, vec2(badge.x + 16.0, badge.y + 50.0), 19.0, Face::Body, CREAM, Align::Left);
            slot = 1;
        }
        if self.ui.button(&self.tex, big(slot), "Новогодние уровни", true) {
            self.screen = Screen::Levels(CampaignId::NewYear);
        }
        if self.ui.button(&self.tex, big(slot + 1), "Игра на рекорд", true) {
            self.screen = Screen::Gauntlet;
        }
        if self.ui.button(&self.tex, big(slot + 2), self.lib.classic_title, true) {
            self.screen = Screen::Levels(CampaignId::Classic);
        }
        if best > 0 {
            let text = format!("Рекорд новогодних уровней: {}", number(best));
            self.ui.banner(&text, vec2(W / 2.0, 598.0), 30.0, CREAM);
        }

        let small = [
            ("Рекорды", Screen::Records),
            ("Настройки", Screen::Settings),
            ("Как играть", Screen::Help),
            ("Поздравление", Screen::Greeting),
        ];
        for (i, (label, screen)) in small.into_iter().enumerate() {
            let r = Rect::new(100.0 + 219.0 * i as f32, 642.0, 204.0, 52.0);
            if self.ui.button(&self.tex, r, label, true) {
                self.screen = screen;
                self.time = 0.0;
            }
        }
        let exit = Rect::new(100.0 + 219.0 * 4.0, 642.0, 204.0, 52.0);
        if self.ui.button(&self.tex, exit, "Выход", true) {
            self.quitting = true;
        }
    }

    fn confirm_new_game(&mut self) {
        let Some(saved) = &self.saved else {
            self.pending = None;
            return;
        };
        let name = self.lib.map_of(&saved.play).map_or("", |m| m.name.as_str()).to_owned();
        let score = number(saved.board.score);
        let keep = !matches!(saved.play, Play::Practice { .. });
        draw_rectangle(0.0, 0.0, W, H, Color::new(0.0, 0.0, 0.0, 0.6));
        let r = Rect::new(230.0, 185.0, 820.0, 350.0);
        self.ui.panel(&self.tex, r);
        let mid = W / 2.0;
        self.ui.text("Есть незаконченная партия", vec2(mid, 282.0), 42.0, Face::Title, GOLD, Align::Center);
        let text = format!("«{name}», {score} очков");
        self.ui.text(&text, vec2(mid, 328.0), 26.0, Face::Body, CREAM, Align::Center);
        let text = if keep {
            "Если начать новую, счёт этой попадёт в рекорды."
        } else {
            "Если начать новую, эта не засчитается: уровень не пройден."
        };
        let mut size = 23.0;
        size *= (710.0 / self.ui.measure(text, size, Face::Body).max(1.0)).min(1.0);
        self.ui.text(text, vec2(mid, 364.0), size, Face::Body, CREAM, Align::Center);
        let button = |i: usize| Rect::new(301.0 + 232.0 * i as f32, 410.0, 214.0, 58.0);
        if self.ui.button(&self.tex, button(0), "Продолжить", true) {
            self.pending = None;
            self.resume();
        } else if self.ui.button(&self.tex, button(1), "Новая игра", true) {
            if let Some(play) = self.pending.take() {
                self.retire_saved();
                self.start(play);
            }
        } else if self.ui.button(&self.tex, button(2), "Отмена", true) || is_key_pressed(KeyCode::Escape) {
            self.pending = None;
        }
    }

    // ------------------------------------------------------------ выбор уровня

    /// Миниатюра карты; новые подгружаются не чаще одной за кадр.
    fn thumb(&mut self, id: &str, budget: &mut usize) -> Option<Texture2D> {
        if !self.thumbs.contains_key(id) && *budget > 0 {
            *budget -= 1;
            let tex = self.lib.map(id).and_then(|m| self.lib.thumbnail(m));
            self.thumbs.insert(id.to_owned(), tex);
        }
        self.thumbs.get(id).cloned().flatten()
    }

    /// Карточка карты. Возвращает `true` по клику.
    fn card(&mut self, r: Rect, card: Card, budget: &mut usize) -> bool {
        let Card { id, title, corner, open, chosen } = card;
        let (over, hit) = if open { self.ui.area(r) } else { (false, false) };
        draw_rectangle(r.x + 4.0, r.y + 5.0, r.w, r.h, Color::new(0.0, 0.0, 0.0, 0.45));
        match self.thumb(id, budget) {
            Some(t) => image(&t, r, if open { WHITE } else { Color::new(0.44, 0.48, 0.60, 1.0) }),
            // Миниатюры нет только у «Космоса» из старого набора: рисуем звёзды.
            None => {
                draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.02, 0.03, 0.10, 1.0));
                let light = if open { 1.0 } else { 0.35 };
                for i in 0..46u32 {
                    let at = vec2(r.x + 6.0 + scatter(i, 1) * (r.w - 12.0), r.y + 6.0 + scatter(i, 2) * (r.h - 12.0));
                    let size = Vec2::splat(4.0 + 9.0 * scatter(i, 3));
                    let src = Rect::new(0.0, 0.0, 64.0, 64.0);
                    sprite(&self.tex.glow, src, at, size, 0.0, fade(CREAM, light * (0.4 + 0.6 * scatter(i, 4))));
                }
            }
        }
        let strip = 34.0;
        draw_rectangle(r.x, r.y + r.h - strip, r.w, strip, Color::new(0.03, 0.04, 0.10, 0.82));
        let mut size = 22.0;
        size *= ((r.w - 22.0) / self.ui.measure(title, size, Face::Title).max(1.0)).min(1.0);
        let color = if !open { DIM } else if over || chosen { GOLD } else { CREAM };
        let at = vec2(r.x + r.w / 2.0, r.y + r.h - 12.0);
        self.ui.text(title, at, size, Face::Title, color, Align::Center);
        if !corner.is_empty() {
            let w = self.ui.measure(corner, 18.0, Face::Body) + 16.0;
            let (bx, by) = (r.x + r.w - w - 3.0, r.y + 3.0);
            draw_rectangle(bx, by, w, 24.0, Color::new(0.03, 0.04, 0.10, 0.80));
            self.ui.text(corner, vec2(bx + w - 8.0, by + 18.0), 18.0, Face::Body, CREAM, Align::Right);
        }
        if chosen {
            draw_rectangle_lines(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 4.0, GOLD);
        } else if over {
            draw_rectangle_lines(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0, 3.5, CREAM);
        } else {
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.5, Color::new(0.55, 0.50, 0.42, 1.0));
        }
        hit
    }

    fn levels_screen(&mut self, id: CampaignId) {
        let mut budget = 1;
        let unlocked = self.profile.unlocked(id.key());
        self.backdrop(0.22);
        let mut chosen = None;
        match id {
            CampaignId::NewYear => {
                self.audio.music(Music::NewYear);
                self.heading("Двенадцать ударов курантов");
                for index in 0..self.lib.new_year.len() {
                    let map = self.lib.new_year[index].map.clone();
                    let name = self.lib.map(&map).map_or("", |m| m.name.as_str());
                    let title = format!("{}. {name}", index + 1);
                    let best = self.profile.level_best.get(&map).map(|s| number(*s)).unwrap_or_default();
                    let open = index < unlocked;
                    let corner = if open { best } else { "закрыт".into() };
                    let r = Rect::new(50.0 + 300.0 * (index % 4) as f32, 98.0 + 178.0 * (index / 4) as f32, 280.0, 162.0);
                    if self.card(r, Card { id: &map, title: &title, corner: &corner, open, chosen: false }, &mut budget) {
                        chosen = Some(index);
                    }
                }
            }
            CampaignId::Classic => {
                self.audio.music(Music::Adventure);
                self.heading(self.lib.classic_title);
                let starts: Vec<usize> =
                    (0..self.lib.classic.len()).filter(|&i| self.lib.classic[i].step == 0).collect();
                let total_stages = starts.len();
                let cols = if total_stages <= 12 { 4 } else { 5 };
                let (cw, ch, sx, sy, y0) = if cols == 4 {
                    (280.0, 162.0, 300.0, 178.0, 98.0)
                } else {
                    (220.0, 152.0, 240.0, 176.0, 100.0)
                };
                for (stage, &index) in starts.iter().enumerate() {
                    // Показываем карту, которой в стадии ещё не было раньше.
                    let end = starts.get(stage + 1).copied().unwrap_or(self.lib.classic.len());
                    let fresh = (index..end)
                        .find(|&i| !self.lib.classic[..index].iter().any(|l| l.map == self.lib.classic[i].map))
                        .unwrap_or(index);
                    let map = self.lib.classic[fresh].map.clone();
                    let open = index < unlocked;
                    let corner = if open { format!("уровней: {}", end - index) } else { "закрыта".into() };
                    let title = format!("Стадия {}", stage + 1);
                    let (row, col) = (stage / cols, stage % cols);
                    let in_row = (total_stages - row * cols).min(cols);
                    let row_w = in_row as f32 * sx - (sx - cw);
                    let x0 = (W - row_w) * 0.5;
                    let r = Rect::new(x0 + sx * col as f32, y0 + sy * row as f32, cw, ch);
                    if self.card(r, Card { id: &map, title: &title, corner: &corner, open, chosen: false }, &mut budget) {
                        chosen = Some(index);
                    }
                }
            }
        }
        let best = self.profile.best(id.key());
        if best > 0 {
            let text = format!("Рекорд: {}", number(best));
            self.ui.banner(&text, vec2(W / 2.0, 688.0), 34.0, GOLD);
        }
        if self.ui.button(&self.tex, Rect::new(1040.0, 652.0, 190.0, 48.0), "Рекорды", true) {
            self.tab = if id == CampaignId::NewYear { Tab::NewYear } else { Tab::Classic };
            self.screen = Screen::Records;
        }
        if let Some(index) = chosen {
            self.request(Play::Campaign { id, index });
        } else if self.back_at(50.0) {
            self.screen = Screen::Menu;
        }
    }

    fn gauntlet_play(&self) -> Play {
        let map = self.lib.maps[self.map].graphics.id.clone();
        let rank = self.rank;
        if self.survival { Play::Survival { map, rank } } else { Play::Practice { map, rank } }
    }

    fn gauntlet_screen(&mut self) {
        self.audio.music(Music::Gauntlet);
        self.backdrop(0.30);
        self.heading("Игра на рекорд");
        let mut budget = 1;
        let pages = self.lib.maps.len().div_ceil(MAPS_PER_PAGE);
        let first = self.page * MAPS_PER_PAGE;
        for i in first..(first + MAPS_PER_PAGE).min(self.lib.maps.len()) {
            let (col, row) = ((i - first) % 3, (i - first) / 3);
            let r = Rect::new(40.0 + 252.0 * col as f32, 96.0 + 136.0 * row as f32, 240.0, 124.0);
            let map = &self.lib.maps[i];
            let (id, name) = (map.graphics.id.clone(), map.name.clone());
            let card = Card { id: &id, title: &name, corner: "", open: true, chosen: i == self.map };
            if self.card(r, card, &mut budget) {
                self.map = i;
            }
        }
        // Переключатель страниц по центру оставшегося места под сеткой карт (230..784).
        let (y, pag_mid) = (652.0, 507.0);
        if self.ui.button(&self.tex, Rect::new(pag_mid - 196.0, y, 60.0, 48.0), "<", self.page > 0) {
            self.page -= 1;
        }
        let text = if self.page == 0 { "Новогодние" } else { self.lib.classic_title };
        let label = format!("{text}  {}/{pages}", self.page + 1);
        let mut pag_size = 24.0;
        pag_size *= (248.0 / self.ui.measure(&label, pag_size, Face::Title).max(1.0)).min(1.0);
        self.ui.text(&label, vec2(pag_mid, y + 32.0), pag_size, Face::Title, CREAM, Align::Center);
        if self.ui.button(&self.tex, Rect::new(pag_mid + 136.0, y, 60.0, 48.0), ">", self.page + 1 < pages) {
            self.page += 1;
        }

        let panel = Rect::new(804.0, 92.0, 436.0, 540.0);
        self.ui.panel(&self.tex, panel);
        let mid = panel.x + panel.w / 2.0;
        let name = self.lib.maps[self.map].name.clone();
        let mut title_size = 32.0;
        title_size *= (336.0 / self.ui.measure(&name, title_size, Face::Title).max(1.0)).min(1.0);
        self.ui.text(&name, vec2(mid, 172.0), title_size, Face::Title, GOLD, Align::Center);
        for (i, label) in ["На выживание", "На счёт"].into_iter().enumerate() {
            let r = Rect::new(mid - 168.0 + 174.0 * i as f32, 192.0, 162.0, 40.0);
            if self.choice(r, label, self.survival == (i == 0)) {
                self.survival = i == 0;
            }
        }
        for (i, label) in RANKS.into_iter().enumerate() {
            let at = vec2(mid - 168.0 + 174.0 * (i % 2) as f32, 244.0 + 44.0 * (i / 2) as f32);
            if self.choice(Rect::new(at.x, at.y, 162.0, 38.0), label, self.rank == i) {
                self.rank = i;
            }
        }
        let hint = if self.survival {
            ["Шары не кончаются, скорость растёт.", "Держитесь как можно дольше!"]
        } else {
            ["Один уровень. Чем быстрее пройдёте", "и чем длиннее комбо, тем больше очков."]
        };
        for (i, line) in hint.into_iter().enumerate() {
            let mut size = 19.0;
            size *= (336.0 / self.ui.measure(line, size, Face::Body).max(1.0)).min(1.0);
            let at = vec2(mid, 354.0 + 22.0 * i as f32);
            self.ui.text(line, at, size, Face::Body, CREAM, Align::Center);
        }
        draw_rectangle(mid - 166.0, 392.0, 332.0, 1.5, fade(GOLD, 0.35));
        let play = self.gauntlet_play();
        let table = self.profile.tables.get(&play.table_key()).cloned().unwrap_or_default();
        self.ui.text("Лучшие результаты", vec2(mid, 422.0), 25.0, Face::Title, GOLD, Align::Center);
        if table.is_empty() {
            self.ui.text("Пока пусто — ставьте первый!", vec2(mid, 462.0), 21.0, Face::Body, CREAM, Align::Center);
        }
        for (i, e) in table.iter().take(4).enumerate() {
            let y = 448.0 + 21.0 * i as f32;
            let (l, r) = (mid - 166.0, mid + 166.0);
            self.ui.text(&format!("{}. {}", i + 1, e.name), vec2(l, y), 20.0, Face::Body, CREAM, Align::Left);
            self.ui.text(&number(e.score), vec2(r, y), 20.0, Face::Body, GOLD, Align::Right);
        }
        let go = Rect::new(mid - 125.0, 528.0, 250.0, 56.0);
        if self.ui.button(&self.tex, go, "Играть", true) {
            self.request(play);
        } else if self.back_at(40.0) {
            self.screen = Screen::Menu;
        }
    }

    /// Переключатель из группы: выбранный подсвечен золотом.
    fn choice(&mut self, r: Rect, label: &str, on: bool) -> bool {
        let (over, hit) = self.ui.area(r);
        let fill = if on { Color::new(0.72, 0.42, 0.06, 0.92) } else { Color::new(0.02, 0.08, 0.07, 0.72) };
        draw_rectangle(r.x + 2.0, r.y + 2.0, r.w, r.h, Color::new(0.0, 0.0, 0.0, 0.25));
        draw_rectangle(r.x, r.y, r.w, r.h, fill);
        let edge = if on { GOLD } else if over { CREAM } else { Color::new(0.50, 0.50, 0.42, 0.9) };
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, edge);
        let mut size = r.h * 0.50;
        size *= ((r.w - 18.0) / self.ui.measure(label, size, Face::Title).max(1.0)).min(1.0);
        let at = vec2(r.x + r.w / 2.0, r.y + r.h / 2.0 + size * 0.32);
        self.ui.text(label, at, size, Face::Title, CREAM, Align::Center);
        hit
    }

    // ------------------------------------------------------------ рекорды, настройки, справка

    fn records_screen(&mut self) {
        self.audio.music(Music::Menu);
        self.backdrop(0.30);
        self.heading("Рекорды");
        let tabs = [
            ("Новогодние уровни", Tab::NewYear),
            (self.lib.classic_title, Tab::Classic),
            ("На выживание", Tab::Survival),
            ("На счёт", Tab::Practice),
        ];
        for (i, (label, tab)) in tabs.into_iter().enumerate() {
            if self.choice(Rect::new(90.0 + 278.0 * i as f32, 96.0, 266.0, 44.0), label, self.tab == tab) {
                self.tab = tab;
            }
        }
        let panel = Rect::new(90.0, 152.0, 1100.0, 486.0);
        self.ui.panel(&self.tex, panel);
        let map = self.lib.maps[self.map].graphics.id.clone();
        let mut top = 228.0;
        let key = match self.tab {
            Tab::NewYear => "newyear".to_owned(),
            Tab::Classic => "classic".to_owned(),
            Tab::Survival => Play::Survival { map, rank: 0 }.table_key(),
            Tab::Practice => Play::Practice { map, rank: self.rank }.table_key(),
        };
        if matches!(self.tab, Tab::Survival | Tab::Practice) {
            let count = self.lib.maps.len();
            let (left_x, right_x, name_mid, max_name_w) = if self.tab == Tab::Practice {
                (150.0, 534.0, 369.0, 304.0)
            } else {
                (390.0, 834.0, W / 2.0, 360.0)
            };
            if self.ui.button(&self.tex, Rect::new(left_x, 204.0, 54.0, 42.0), "<", true) {
                self.map = (self.map + count - 1) % count;
            }
            if self.ui.button(&self.tex, Rect::new(right_x, 204.0, 54.0, 42.0), ">", true) {
                self.map = (self.map + 1) % count;
            }
            let name = self.lib.maps[self.map].name.clone();
            let mut name_size = 28.0;
            name_size *= (max_name_w / self.ui.measure(&name, name_size, Face::Title).max(1.0)).min(1.0);
            self.ui.text(&name, vec2(name_mid, 234.0), name_size, Face::Title, GOLD, Align::Center);
            if self.tab == Tab::Practice {
                for (i, label) in RANKS.into_iter().enumerate() {
                    let r = Rect::new(612.0 + 131.0 * i as f32, 204.0, 123.0, 42.0);
                    if self.choice(r, label, self.rank == i) {
                        self.rank = i;
                    }
                }
            }
            top = 284.0;
        }
        let rows = self.profile.tables.get(&key).cloned().unwrap_or_default();
        if rows.is_empty() {
            let at = vec2(W / 2.0, 420.0);
            self.ui.text("Здесь пока пусто. Самое время поставить рекорд!", at, 32.0, Face::Title, CREAM, Align::Center);
        }
        let step = (594.0 - top) / 9.8;
        for (i, e) in rows.iter().enumerate() {
            let y = top + step * i as f32;
            if i % 2 == 0 {
                draw_rectangle(154.0, y - step * 0.68, 972.0, step * 0.90, Color::new(0.0, 0.04, 0.03, 0.28));
            }
            let color = if i == 0 { GOLD } else { CREAM };
            let size = (step * 0.70).min(26.0);
            self.ui.text(&format!("{}.", i + 1), vec2(204.0, y), size, Face::Body, color, Align::Right);
            self.ui.text(&e.name, vec2(224.0, y), size, Face::Body, color, Align::Left);
            self.ui.text(&number(e.score), vec2(660.0, y), size, Face::Body, color, Align::Right);
            self.ui.text(&e.note, vec2(716.0, y), size, Face::Body, DIM, Align::Left);
            self.ui.text(&e.date, vec2(1110.0, y), size, Face::Body, DIM, Align::Right);
        }
        if self.back_at(90.0) {
            self.screen = Screen::Menu;
        }
    }

    /// Общая часть настроек для меню и паузы.
    fn settings_panel(&mut self, r: Rect, top_offset: f32) {
        self.ui.panel(&self.tex, r);
        let x = r.x + 70.0;
        let base_y = r.y + 94.0 + top_offset;
        let mut changed = false;
        for (i, label) in ["Музыка", "Звуки"].into_iter().enumerate() {
            let y = base_y + 60.0 * i as f32;
            self.ui.text(label, vec2(x, y + 9.0), 30.0, Face::Title, CREAM, Align::Left);
            let bar = Rect::new(x + 150.0, y - 19.0, r.w - 332.0, 38.0);
            let o = &mut self.profile.options;
            let value = if i == 0 { &mut o.music } else { &mut o.sound };
            changed |= self.ui.slider(&self.tex, bar, value);
            let percent = format!("{:.0}", *value * 100.0);
            self.ui.text(&percent, vec2(r.x + r.w - 70.0, y + 9.0), 26.0, Face::Body, CREAM, Align::Right);
        }
        if changed {
            self.audio.apply(&self.profile.options);
        }
        let at = vec2(x, base_y + 128.0);
        if self.ui.checkbox(&self.tex, at, "На весь экран (F11)", &mut self.profile.options.fullscreen) {
            set_fullscreen(self.profile.options.fullscreen);
        }
        let at = vec2(x, base_y + 188.0);
        self.ui.checkbox(&self.tex, at, "Падающий снег", &mut self.profile.options.snow);
    }

    fn settings_screen(&mut self) {
        self.audio.music(Music::NewYear);
        self.backdrop(0.22);
        self.heading("Настройки");
        let r = Rect::new(290.0, 108.0, 700.0, 496.0);
        self.settings_panel(r, 0.0);
        let field = Rect::new(r.x + 220.0, r.y + 344.0, r.w - 290.0, 48.0);
        self.ui.text("Имя", vec2(r.x + 70.0, field.y + 34.0), 30.0, Face::Title, CREAM, Align::Left);
        let (over, hit) = self.ui.area(field);
        if hit {
            self.editing_name = true;
        } else if self.ui.clicked {
            self.editing_name = false;
        }
        draw_rectangle(field.x, field.y, field.w, field.h, Color::new(0.03, 0.09, 0.10, 0.88));
        let edge = if self.editing_name { GOLD } else if over { CREAM } else { fade(GOLD, 0.55) };
        draw_rectangle_lines(field.x, field.y, field.w, field.h, 3.0, edge);
        let caret = if self.editing_name && self.time % 1.0 < 0.5 { "|" } else { "" };
        let text = format!("{}{caret}", self.profile.player);
        let mut text_size = 27.0;
        text_size *= ((field.w - 32.0) / self.ui.measure(&text, text_size, Face::Body).max(1.0)).min(1.0);
        self.ui.text(&text, vec2(field.x + 16.0, field.y + 33.0), text_size, Face::Body, CREAM, Align::Left);
        let note = "Под этим именем записываются рекорды";
        self.ui.text(note, vec2(field.x, field.y + 72.0), 19.0, Face::Body, DIM, Align::Left);
        self.edit_name();
        let back = self.ui.button(&self.tex, Rect::new(W / 2.0 - 110.0, 634.0, 220.0, 52.0), "Назад", true);
        if back || is_key_pressed(KeyCode::Escape) {
            self.editing_name = false;
            if self.profile.player.trim().is_empty() {
                self.profile.player = Profile::default().player;
            }
            self.storage.store_profile(&self.profile);
            self.screen = Screen::Menu;
        }
    }

    fn edit_name(&mut self) {
        // Очередь символов вычитываем всегда, иначе старые нажатия попадут в поле.
        while let Some(c) = get_char_pressed() {
            let fits = self.profile.player.chars().count() < NAME_LIMIT;
            if self.editing_name && !c.is_control() && fits {
                self.profile.player.push(c);
            }
        }
        if !self.editing_name {
            return;
        }
        if is_key_pressed(KeyCode::Backspace) {
            self.profile.player.pop();
        }
        if is_key_pressed(KeyCode::Enter) {
            self.editing_name = false;
        }
    }

    fn help_screen(&mut self) {
        self.audio.music(Music::Menu);
        self.backdrop(0.22);
        self.heading("Как играть");
        self.ui.panel(&self.tex, Rect::new(90.0, 98.0, 1100.0, 540.0));
        self.ui.text("Управление", vec2(160.0, 166.0), 28.0, Face::Title, GOLD, Align::Left);
        self.ui.text("Бонусы", vec2(710.0, 166.0), 28.0, Face::Title, GOLD, Align::Left);
        let left = [
            ("Левая кнопка мыши", "выстрелить"),
            ("Правая кнопка", "поменять шары местами"),
            ("Пробел или Esc", "пауза"),
            ("T", "показать или скрыть время"),
            ("F11", "окно / весь экран"),
        ];
        for (i, (key, what)) in left.into_iter().enumerate() {
            let y = 204.0 + 31.0 * i as f32;
            self.ui.text(key, vec2(160.0, y), 23.0, Face::Body, GOLD, Align::Left);
            self.ui.text(what, vec2(382.0, y), 23.0, Face::Body, CREAM, Align::Left);
        }
        let powers = [
            (2496.0, 3, "Бомба", "взрывает всё вокруг"),
            (2544.0, 2, "Замедление", "цепочка ползёт еле-еле"),
            (2448.0, 1, "Назад", "цепочка откатывается"),
            (2400.0, 0, "Прицел", "луч и быстрый выстрел"),
        ];
        for (i, (row, color, name, what)) in powers.into_iter().enumerate() {
            let y = 206.0 + 40.0 * i as f32;
            let at = vec2(730.0, y - 7.0);
            let x = 48.0 * color as f32;
            sprite(&self.tex.objects, Rect::new(x, 0.0, 48.0, 48.0), at, Vec2::splat(40.0), 0.0, WHITE);
            sprite(&self.tex.objects, Rect::new(x, row, 48.0, 48.0), at, Vec2::splat(40.0), 0.0, WHITE);
            self.ui.text(name, vec2(764.0, y), 23.0, Face::Body, GOLD, Align::Left);
            self.ui.text(what, vec2(900.0, y), 23.0, Face::Body, CREAM, Align::Left);
        }
        draw_rectangle(160.0, 358.0, 960.0, 1.5, fade(GOLD, 0.35));
        self.ui.text("Как набрать больше очков", vec2(W / 2.0, 394.0), 32.0, Face::Title, GOLD, Align::Center);
        let tips = [
            "Собирайте три и больше шаров одного цвета. Заполните шкалу — новые шары перестанут выкатываться.",
            "Комбо: если после взрыва сошлись одинаковые шары, взорвутся и они. Каждая ступень комбо — ещё +100.",
            "Серия: пять удачных выстрелов подряд и дальше дают от +100 за каждый. Промах обнуляет серию.",
            "Просвет: выстрел сквозь щель в цепочке приносит до +500, а сквозь две — вдвое больше.",
            "Монета: попадите в неё шаром. Ещё есть бонус за скорость — срок виден внизу справа.",
            "Каждые 50 000 очков — новая жизнь. Жизни в конце кампании превращаются в очки: 50 000 за каждую.",
        ];
        for (i, tip) in tips.into_iter().enumerate() {
            let y = 428.0 + 27.0 * i as f32;
            self.ui.text(tip, vec2(W / 2.0, y), 20.0, Face::Body, CREAM, Align::Center);
        }
        if self.back_at(90.0) {
            self.screen = Screen::Menu;
        }
    }

    // ------------------------------------------------------------ игра

    fn play_screen(&mut self, dt: f32, away: bool) {
        let Some(game) = &mut self.game else {
            self.screen = Screen::Menu;
            return;
        };
        // Отвлеклись на другое окно или компьютер засыпал — ставим паузу.
        if away && matches!(self.overlay, Overlay::None) {
            self.audio.stop_rolling();
            self.overlay = Overlay::Pause;
        }
        let playing = matches!(self.overlay, Overlay::None);
        if playing {
            let player = Player {
                aim: self.ui.mouse,
                fire: self.ui.clicked && Game::accepts_click(self.ui.mouse),
                swap: is_mouse_button_pressed(MouseButton::Right),
            };
            game.update(dt, Control::Player(player), &mut self.audio);
            if is_key_pressed(KeyCode::T) {
                game.show_clock ^= true;
            }
            if is_key_pressed(KeyCode::S) {
                game.toggle_stars();
            }
        } else {
            game.animate(dt, &mut self.audio);
        }
        self.draw_field(playing);

        if playing {
            self.since_save += dt;
            match self.game.as_ref().map(|g| &g.board.phase) {
                Some(Phase::Won { .. }) => self.level_won(),
                Some(Phase::Lost) => self.level_lost(),
                Some(Phase::Playing) if self.since_save > AUTOSAVE_EVERY => self.save_game(),
                _ => {}
            }
            return;
        }
        match &mut self.overlay {
            Overlay::None => {}
            Overlay::Pause => self.pause_overlay(),
            Overlay::PauseSettings => {
                self.shade();
                let r = Rect::new(290.0, 118.0, 700.0, 484.0);
                self.settings_panel(r, 40.0);
                self.ui.text("Настройки", vec2(W / 2.0, r.y + 84.0), 44.0, Face::Title, GOLD, Align::Center);
                let ok = Rect::new(W / 2.0 - 120.0, r.y + r.h - 110.0, 240.0, 56.0);
                if self.ui.button(&self.tex, ok, "Готово", true) || is_key_pressed(KeyCode::Escape) {
                    self.storage.store_profile(&self.profile);
                    self.overlay = Overlay::Pause;
                }
            }
            Overlay::LifeLost => self.life_lost_overlay(),
            Overlay::Report(report) => {
                report.age += dt;
                self.report_overlay();
            }
        }
    }

    /// Поле с HUD. Отдельно, чтобы демо-режим рисовал то же самое.
    pub fn draw_field(&mut self, playing: bool) {
        let Some(game) = &self.game else { return };
        // Под открытой панелью кнопка «Меню» не должна реагировать на мышь.
        let mouse = self.ui.mouse;
        if !playing {
            self.ui.mouse = Vec2::splat(-1e4);
        }
        let snow = (self.profile.options.snow && game.newyear).then_some(&self.snow);
        let menu = game.draw(&mut self.ui, &self.tex, playing, snow);
        self.ui.mouse = mouse;
        let pause = is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Space);
        if playing && (menu || pause) {
            self.audio.stop_rolling();
            self.overlay = Overlay::Pause;
            self.save_game();
        }
    }

    fn shade(&self) {
        draw_rectangle(0.0, 0.0, W, H, Color::new(0.0, 0.01, 0.05, 0.55));
    }

    fn pause_overlay(&mut self) {
        self.shade();
        let campaign = self.game.as_ref().is_some_and(|g| g.board.mode == GameMode::Adventure);
        let r = Rect::new(W / 2.0 - 230.0, 134.0, 460.0, 452.0);
        self.ui.panel(&self.tex, r);
        self.ui.text("Пауза", vec2(W / 2.0, r.y + 88.0), 52.0, Face::Title, GOLD, Align::Center);
        let row = |i: usize| Rect::new(W / 2.0 - 150.0, r.y + 116.0 + 68.0 * i as f32, 300.0, 58.0);
        let resume = self.ui.button(&self.tex, row(0), "Продолжить", true);
        if resume || is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Space) {
            self.overlay = Overlay::None;
        } else if self.ui.button(&self.tex, row(1), "Настройки", true) {
            self.overlay = Overlay::PauseSettings;
        } else if self.ui.button(&self.tex, row(2), "Начать заново", !campaign) {
            // В кампании перезапуск уровня обходил бы потерю жизни.
            if let Some(play) = self.game.as_ref().map(|g| g.play.clone()) {
                self.start(play);
            }
        } else if self.ui.button(&self.tex, row(3), "В меню", true) {
            self.leave();
        }
    }

    fn life_lost_overlay(&mut self) {
        self.shade();
        let Some(game) = &self.game else { return };
        let (play, session) = (game.play.clone(), game.session.clone());
        let r = Rect::new(W / 2.0 - 280.0, 206.0, 560.0, 308.0);
        self.ui.panel(&self.tex, r);
        self.ui.text("Ничего страшного!", vec2(W / 2.0, r.y + 92.0), 44.0, Face::Title, GOLD, Align::Center);
        let left = if session.lives == 1 { "Осталась последняя жизнь".into() } else { format!("Осталось жизней: {}", session.lives) };
        self.ui.text(&left, vec2(W / 2.0, r.y + 142.0), 28.0, Face::Body, CREAM, Align::Center);
        let button = |i: usize| Rect::new(W / 2.0 - 226.0 + 232.0 * i as f32, r.y + 188.0, 220.0, 60.0);
        if self.ui.button(&self.tex, button(0), "Ещё раз", true) || is_key_pressed(KeyCode::Enter) {
            self.launch(play, session, None);
        } else if self.ui.button(&self.tex, button(1), "В меню", true) {
            self.leave();
        }
    }

    fn report_overlay(&mut self) {
        self.shade();
        self.fx.draw(&self.tex);
        let Overlay::Report(report) = &self.overlay else { return };
        let (festive, age) = (report.festive || (report.place == Some(0) && !report.first), report.age);
        let dense = report.lines.len() >= 7;
        let step = if dense { 34.0 } else { 38.0 };
        let line_size = if dense { 25.0 } else { 27.0 };
        let extra = if report.place.is_some() { 76.0 } else { 14.0 };
        let height = 248.0 + step * report.lines.len() as f32 + extra;
        let r = Rect::new(W / 2.0 - 360.0, (H - height) / 2.0, 720.0, height);
        self.ui.panel(&self.tex, r);
        let mut size = 46.0;
        size *= (590.0 / self.ui.measure(&report.title, size, Face::Title).max(1.0)).min(1.0);
        self.ui.text(&report.title, vec2(W / 2.0, r.y + 94.0), size, Face::Title, GOLD, Align::Center);
        let mut y = r.y + 142.0;
        for (i, (name, value)) in report.lines.iter().enumerate() {
            let a = (age * 4.0 - i as f32 * 0.7).clamp(0.0, 1.0);
            let color = if i + 1 == report.lines.len() { GOLD } else { CREAM };
            self.ui.text(name, vec2(r.x + 76.0, y), line_size, Face::Body, fade(CREAM, a), Align::Left);
            self.ui.text(value, vec2(r.x + r.w - 76.0, y), line_size, Face::Body, fade(color, a), Align::Right);
            y += step;
        }
        if let Some(place) = report.place {
            let text = if report.first {
                "Начало положено!".into()
            } else if place == 0 {
                "Новый рекорд!".into()
            } else { format!("{}-е место в рекордах", place + 1) };
            let pulse = 1.0 + 0.04 * (age * 5.0).sin();
            self.ui.zoomed_banner(&text, vec2(W / 2.0, y + 34.0), 46.0, pulse, GOLD);
        }
        let label = match &report.next {
            Next::Level(..) => "Дальше",
            Next::Again(_) => "Ещё раз",
        };
        if festive && macroquad::rand::gen_range(0.0, 1.0) < 0.04 {
            self.fx.firework();
        }
        let button = |i: usize| Rect::new(W / 2.0 - 246.0 + 252.0 * i as f32, r.y + r.h - 114.0, 240.0, 60.0);
        let go = self.ui.button(&self.tex, button(0), label, true);
        // Полсекунды защиты: последний выстрел не должен закрыть итоги.
        if age < 0.5 {
            return;
        }
        if go || is_key_pressed(KeyCode::Enter) {
            let Overlay::Report(report) = std::mem::replace(&mut self.overlay, Overlay::None) else { return };
            match report.next {
                Next::Level(play, session) => self.launch(play, session, None),
                Next::Again(play) => self.start(play),
            }
        } else if self.ui.button(&self.tex, button(1), "В меню", true) {
            self.leave();
        }
    }

    pub fn audio(&mut self) -> &mut Audio {
        &mut self.audio
    }

    pub fn finish_for_demo(&mut self) {
        match self.game.as_ref().map(|g| &g.board.phase) {
            Some(Phase::Won { .. }) => self.level_won(),
            Some(Phase::Lost) => self.level_lost(),
            _ => {}
        }
        if let Overlay::Report(r) = &mut self.overlay {
            r.age = 5.0;
        }
    }
}

/// Строка под заголовком: обратный отсчёт до Нового года.
fn countdown() -> String {
    let now = chrono::Local::now().naive_local();
    countdown_at(now)
}

fn countdown_at(now: chrono::NaiveDateTime) -> String {
    use chrono::{Datelike, NaiveDate};
    let year = now.year();
    if now.month() == 1 && now.day() <= 14 {
        return format!("С Новым {year} годом!");
    }
    let Some(next) = NaiveDate::from_ymd_opt(year + 1, 1, 1).and_then(|d| d.and_hms_opt(0, 0, 0)) else {
        return String::new();
    };
    let left = next - now;
    let days = left.num_days();
    let word = |n: i64, one: &'static str, few: &'static str, many: &'static str| match (n % 10, n % 100) {
        (_, 11..=14) => many,
        (1, _) => one,
        (2..=4, _) => few,
        _ => many,
    };
    if days > 0 {
        format!("До Нового года {days} {}", word(days, "день", "дня", "дней"))
    } else if left.num_hours() > 0 {
        let h = left.num_hours();
        format!("До Нового года {h} {}", word(h, "час", "часа", "часов"))
    } else {
        let m = left.num_minutes().max(1);
        format!("До Нового года {m} {}!", word(m, "минута", "минуты", "минут"))
    }
}

#[cfg(test)]
mod tests {
    use super::countdown_at;
    use chrono::NaiveDate;

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> String {
        countdown_at(NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, min, 0).unwrap())
    }

    #[test]
    fn countdown_wording() {
        assert_eq!(at(2026, 12, 29, 12, 0), "До Нового года 2 дня");
        assert_eq!(at(2026, 12, 30, 23, 0), "До Нового года 1 день");
        assert_eq!(at(2026, 12, 20, 0, 0), "До Нового года 12 дней");
        assert_eq!(at(2026, 12, 31, 2, 30), "До Нового года 21 час");
        assert_eq!(at(2026, 12, 31, 23, 58), "До Нового года 2 минуты!");
        assert_eq!(at(2027, 1, 1, 0, 0), "С Новым 2027 годом!");
        assert_eq!(at(2027, 1, 15, 0, 0), "До Нового года 351 день");
    }
}
