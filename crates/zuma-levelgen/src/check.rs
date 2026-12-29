//! Проверка проходимости: автоигрок с человеческой скоростью реакции
//! играет каждый уровень кампании несколько раз.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use glam::vec2;
use zuma_formats::{CurvePath, LevelsFile};
use zuma_sim::bot::Bot;
use zuma_sim::{Board, BoardDef, GameMode, Phase};

use crate::Result;

const GAMES: u64 = 8;
/// Потолок на партию: 15 игровых минут.
const MAX_TICKS: u32 = 90_000;

struct Outcome {
    won: bool,
    seconds: u32,
    score: u32,
}

fn play(def: &BoardDef, seed: u64, think: u32) -> Outcome {
    let mut board = Board::new(def, 0, seed);
    let mut bot = Bot::new(think);
    let mut events = Vec::new();
    for _ in 0..MAX_TICKS {
        let input = bot.play(&board);
        board.tick(&input, &mut events);
        events.clear();
        if matches!(board.phase, Phase::Won { .. } | Phase::Lost) {
            break;
        }
    }
    Outcome {
        won: matches!(board.phase, Phase::Won { .. }),
        seconds: board.stats.seconds(),
        score: board.score,
    }
}

pub fn run(dir: &Path) -> Result<()> {
    let levels = dir.join("levels");
    let file = LevelsFile::parse(&fs::read_to_string(levels.join("levels.xml"))?)?;
    println!("уровень                победы (быстрый / обычный / медленный)   время  ace   счёт");
    let mut lines = Vec::new();
    std::thread::scope(|s| {
        let mut handles = Vec::new();
        let campaign = file.stages.iter().enumerate().flat_map(|(n, s)| s.iter().map(move |l| (n, l)));
        for (stage, (map, id)) in campaign {
            let g = file.graphics(map).expect("ссылки проверены при разборе");
            let mut settings = file.settings[id].clone();
            if !settings.colors_explicit {
                settings.colors = (stage as u32 / 3 + 4).min(6);
            }
            let curves: Result<Vec<_>> = g
                .curves
                .iter()
                .map(|c| {
                    let data = fs::read(levels.join(&g.id).join(format!("{c}.dat")))?;
                    Ok(Arc::new(CurvePath::parse(&data)?))
                })
                .collect();
            handles.push(s.spawn(move || -> Result<String> {
                let def = BoardDef {
                    curves: curves?,
                    frog: g.frog,
                    treasures: g.treasures.clone(),
                    mode: GameMode::Practice,
                    levels: vec![settings.clone()],
                    bounds: (vec2(-124.0, -20.0), vec2(769.0, 500.0)),
                    play_bounds: (vec2(-92.0, 24.0), vec2(737.0, 467.0)),
                };
                let results: Vec<Vec<Outcome>> = [45, 75, 110]
                    .into_iter()
                    .map(|think| (0..GAMES).map(|seed| play(&def, seed, think)).collect())
                    .collect();
                let wins = |r: &[Outcome]| r.iter().filter(|o| o.won).count();
                let normal: Vec<&Outcome> = results[1].iter().filter(|o| o.won).collect();
                let mean = |f: fn(&Outcome) -> u32| {
                    normal.iter().map(|o| f(o)).sum::<u32>() / normal.len().max(1) as u32
                };
                Ok(format!(
                    "{id:<5} {:<22} {}/{GAMES}  {}/{GAMES}  {}/{GAMES} {:>24} с {:>4} {:>6}",
                    g.name,
                    wins(&results[0]),
                    wins(&results[1]),
                    wins(&results[2]),
                    mean(|o| o.seconds),
                    settings.ace_time(g.curves.len()),
                    mean(|o| o.score),
                ))
            }));
        }
        for h in handles {
            lines.push(h.join().expect("поток автоигрока"));
        }
    });
    for line in lines {
        println!("{}", line?);
    }
    Ok(())
}
