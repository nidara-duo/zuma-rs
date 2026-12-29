//! Проверочный режим `--shots ПАПКА`: автоигрок проходит по экранам,
//! а мы сохраняем снимки. Нужен разработчику, игроку не виден.

use std::path::Path;

use macroquad::prelude::*;
use zuma_sim::bot::Bot;
use zuma_sim::{Phase, SIM_HZ};

use crate::app::{App, Overlay, Screen, Tab};
use crate::game::Control;
use crate::save::{CampaignId, Play};

const DT: f32 = 1.0 / 60.0;

async fn shot(app: &mut App, dir: &Path, name: &str) {
    // Несколько кадров, чтобы успели загрузиться миниатюры и шрифт.
    for _ in 0..14 {
        app.frame(DT);
        next_frame().await;
    }
    save(app, dir, name).await;
}

async fn save(app: &mut App, dir: &Path, name: &str) {
    app.frame(DT);
    let path = dir.join(format!("{name}.png"));
    get_screen_data().export_png(&path.to_string_lossy());
    next_frame().await;
}

/// Прокручивает партию автоигроком до конца или на `seconds` вперёд.
fn advance(app: &mut App, seconds: f32) {
    let Some(mut game) = app.game.take() else { return };
    let mut bot = Bot::new(60);
    for _ in 0..(seconds * SIM_HZ as f32) as usize {
        game.update(1.0 / SIM_HZ as f32, Control::Bot(&mut bot), app.audio());
        if matches!(game.board.phase, Phase::Won { .. } | Phase::Lost) {
            break;
        }
    }
    app.game = Some(game);
}

pub async fn run(app: &mut App, dir: &Path, only: &[String]) {
    let wanted = |name: &str| only.is_empty() || only.iter().any(|o| name.starts_with(o.as_str()));
    if let Err(e) = std::fs::create_dir_all(dir) {
        eprintln!("{}: {e}", dir.display());
        return;
    }
    if wanted("menu") {
        for _ in 0..240 {
            app.frame(DT);
        }
        app.screen = Screen::Greeting;
        shot(app, dir, "menu-greeting").await;
        app.screen = Screen::Menu;
        shot(app, dir, "menu-main").await;
        app.profile.unlock("newyear", 9);
        app.profile.unlock("classic", 30);
        for (i, score) in [48_210, 45_900, 31_000, 12_345].into_iter().enumerate() {
            app.profile.add_score("newyear", score, "31.12.2026".into(), format!("уровень {}", 9 - i));
            app.profile.add_score("survival/ny01", score / 3, "31.12.2026".into(), "ступень 4".into());
        }
        app.profile.add_level_score("ny01", 12_690);
        app.screen = Screen::Levels(CampaignId::NewYear);
        shot(app, dir, "menu-newyear").await;
        app.screen = Screen::Levels(CampaignId::Classic);
        shot(app, dir, "menu-classic").await;
        app.screen = Screen::Gauntlet;
        shot(app, dir, "menu-gauntlet").await;
        app.page = 2;
        app.map = app.lib.maps.len() - 1;
        app.survival = false;
        shot(app, dir, "menu-gauntlet2").await;
        app.screen = Screen::Records;
        shot(app, dir, "menu-records").await;
        app.tab = Tab::Practice;
        shot(app, dir, "menu-records2").await;
        app.screen = Screen::Settings;
        shot(app, dir, "menu-settings").await;
        app.screen = Screen::Help;
        shot(app, dir, "menu-help").await;
    }
    for index in 0..app.lib.new_year.len() {
        let name = format!("ny{:02}", index + 1);
        if wanted(&name) {
            app.start(Play::Campaign { id: CampaignId::NewYear, index });
            advance(app, 9.0 + 3.0 * index as f32);
            save_field(app, dir, &name).await;
        }
    }
    let classic: Vec<String> =
        app.lib.maps.iter().filter(|m| !m.newyear).map(|m| m.graphics.id.clone()).collect();
    for map in classic {
        if wanted(&map) || wanted("classic") {
            app.start(Play::Survival { map: map.clone(), rank: 0 });
            advance(app, 22.0);
            save_field(app, dir, &format!("classic-{map}")).await;
        }
    }
    if wanted("flow") {
        flow(app, dir).await;
    }
}

async fn save_field(app: &mut App, dir: &Path, name: &str) {
    app.ui.begin();
    app.draw_field(false);
    let path = dir.join(format!("{name}.png"));
    get_screen_data().export_png(&path.to_string_lossy());
    next_frame().await;
}

/// Полный путь: заставка, пауза, победа, поражение, финал.
async fn flow(app: &mut App, dir: &Path) {
    let new_year = |index| Play::Campaign { id: CampaignId::NewYear, index };
    app.start(new_year(0));
    advance(app, 0.45);
    save_field(app, dir, "flow-intro").await;
    advance(app, 12.0);
    app.overlay = Overlay::Pause;
    shot(app, dir, "flow-pause").await;
    app.overlay = Overlay::PauseSettings;
    shot(app, dir, "flow-pause-settings").await;
    app.overlay = Overlay::None;
    advance(app, 600.0);
    app.finish_for_demo();
    shot(app, dir, "flow-won").await;
    // Сдаёмся: без выстрелов цепочка доходит до черепа.
    app.start(Play::Survival { map: "ny03".into(), rank: 3 });
    for _ in 0..2 {
        if let Some(game) = &mut app.game {
            let mut silent = crate::audio::Audio::silent();
            let mut lazy = Bot::new(u32::MAX);
            let danger = |g: &crate::game::Game| g.board.in_danger;
            let was = danger(game);
            for _ in 0..60_000 {
                game.update(0.01, Control::Bot(&mut lazy), &mut silent);
                if danger(game) != was || matches!(game.board.phase, Phase::Lost) {
                    break;
                }
            }
        }
        let lost = app.game.as_ref().is_some_and(|g| matches!(g.board.phase, Phase::Lost));
        save_field(app, dir, if lost { "flow-lost" } else { "flow-danger" }).await;
    }
    advance(app, 60.0);
    app.finish_for_demo();
    shot(app, dir, "flow-gameover").await;
    // Финал кампании: повторяем последний уровень, пока автоигрок не победит.
    for _ in 0..20 {
        app.start(new_year(app.lib.new_year.len() - 1));
        advance(app, 900.0);
        if app.game.as_ref().is_some_and(|g| matches!(g.board.phase, Phase::Won { .. })) {
            break;
        }
    }
    app.finish_for_demo();
    for _ in 0..90 {
        app.frame(DT);
        next_frame().await;
    }
    shot(app, dir, "flow-final").await;
    app.screen = Screen::Menu;
    app.overlay = Overlay::None;
    app.start(new_year(3));
    advance(app, 14.0);
    app.saved = app.game.as_ref().map(|g| g.snapshot());
    app.screen = Screen::Menu;
    shot(app, dir, "flow-menu-saved").await;
}
